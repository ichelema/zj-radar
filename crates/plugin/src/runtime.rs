//! Deep runtime module: repo-owned events in, ordered host effects out.
//! No zellij-tile dependency.
//!
//! [`PluginRuntime`] is the pure state machine behind the wasm glue in
//! `lib.rs`. The glue translates each Zellij host event into one method call
//! here, and every mutating call returns an [`Outcome`] (a render flag plus an
//! ordered list of [`Effect`]s the glue replays against the host). Because the
//! mapping is total and side-effect-free, host tests drive these entry points
//! directly and assert on the returned `Outcome` — no Zellij needed.
//!
//! # Event entry points
//! - [`load`](PluginRuntime::load) — first run: seed config, request
//!   permissions.
//! - [`tabs_changed`](PluginRuntime::tabs_changed) /
//!   [`panes_changed`](PluginRuntime::panes_changed) /
//!   [`cwd_changed`](PluginRuntime::cwd_changed) — Zellij topology updates.
//! - [`attention_changed`](PluginRuntime::attention_changed) — one pane's
//!   native attention moved (`PaneAttentionChanged`); the manifest in
//!   `panes_changed` carries the rest.
//! - [`config_pipe`](PluginRuntime::config_pipe) /
//!   [`control`](PluginRuntime::control) /
//!   [`control_pipe`](PluginRuntime::control_pipe) — runtime config + remote
//!   commands; [`keybind_control_pipe`](PluginRuntime::keybind_control_pipe)
//!   with [`input_received`](PluginRuntime::input_received) runs a keybind's
//!   command on the pressing client's instances only.
//! - [`mode_changed`](PluginRuntime::mode_changed) —
//!   `Event::ModeUpdate`'s input mode (the `show_mode` footer label), its
//!   theme colors (`theme::ThemePalette`), and its
//!   `session_name`, the push-style source that
//!   replaced `SessionUpdate` for learning this session's own name
//!   (`SessionUpdate`'s peer list never populates without a plugin calling
//!   the blocking `get_session_list()`, which stock zj-radar never does —
//!   see `docs/design.md`, "Why not SessionUpdate").
//! - [`global_attention_with_current`](PluginRuntime::global_attention_with_current) —
//!   every other session, from Zellij's `GlobalAttentionUpdate`, and the
//!   current session's name until a `ModeUpdate` gives it.
//! - [`timer`](PluginRuntime::timer) — periodic tick (animation +
//!   needs-permission repaint + cross-session cycle commit).
//! - [`mouse_click`](PluginRuntime::mouse_click) — resolved against the cached
//!   [`RenderedRail`] for click-to-switch.
//! - [`mouse_right_click`](PluginRuntime::mouse_right_click) — the
//!   acknowledge verb, resolved against the same cached rail.
//! - [`permission_result`](PluginRuntime::permission_result) — Zellij's grant /
//!   deny verdict.

use crate::config;
use crate::config::{Border, Density};
use crate::control::Verb;
use crate::radar_state::{Direction, PaneUpdate, RadarChange, RadarState, RadarTab, TabId};
use crate::render::{self, PeerSpin, RenderedRail};
use crate::rollup::TabRow;
use crate::sessions::SessionSummary;
use crate::sessions::{BadgeEntry, CommitTarget, PreviewTab, PreviewTrigger, Sessions};
use crate::status::Status;
use crate::tab_namer::TabRename;
use crate::theme;

/// How urgently the one-shot timer should re-fire. `Fast` is the 1 Hz tick
/// that drives animation and debounce/TTL bookkeeping; `Slow` backs off to a
/// once-a-minute heartbeat when nothing needs per-second resolution but a
/// `· Nm` tag (a pending row's wait, a running task's age) is still changing. `Frame(fps)` is `Fast` subdivided for the
/// spinner: armed only while this rail is visible and something spins faster
/// than the tick (`PluginRuntime::spinner_rate`), it fires `fps` times a
/// second, and `timer` still runs the full tick only once per real second —
/// the in-between fires just advance the spinner and repaint.
/// `desired_cadence` selects among them (or `None` to fully disarm).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cadence {
    Fast,
    Frame(u32),
    Slow,
}

impl Cadence {
    pub(crate) fn seconds(self) -> f64 {
        match self {
            Cadence::Fast => 1.0,
            Cadence::Frame(fps) => 1.0 / f64::from(fps.max(1)),
            Cadence::Slow => 60.0,
        }
    }
}

/// Slack for "a full second has accumulated" in `timer`'s frame math: four
/// 0.25s fires must sum to a tick despite float rounding and scheduler
/// jitter, and a frame fire that lands a hair early must not be mistaken for
/// a tick's worth.
const SUBTICK_SLACK_S: f64 = 0.05;

/// A `Timer` fire whose reported elapsed exceeds this came from a Slow (60s)
/// arm. Fast fires report ~1s and Slow ~60s, so any threshold safely between
/// the two works; 5s tolerates heavy scheduler delay on a fast fire (a fast
/// fire arriving >5s late is pathological) while never mistaking a slow fire
/// for fast. Used only to decide which of two in-flight fires is the stale
/// one — see [`PluginRuntime::timer`].
const STALE_FIRE_ELAPSED_S: f64 = 5.0;

/// How fresh this client's `InputReceived` must be for a keybind's `cmd.v1`
/// press to count as its own ([`PluginRuntime::keybind_control_pipe`]). The
/// presser's mark is normally a few ms old: Zellij sends it just before the
/// pipe, down the same queue. Wider tolerates a loaded server; narrower
/// moves a client that is typing at the moment someone else presses less often.
const KEYBIND_INPUT_WINDOW_MS: u64 = 100;

/// Our permission request: a full rail requests at `load`, and Zellij
/// answers `Granted` from its cache when `zj-radar setup` pre-wrote the grant
/// (`setup/preseed.rs`), so only an ungranted first run shows a prompt. A mini
/// requests on its full rail's `grant-ready`, once the grant is cached
/// (`PluginRuntime::grant_ready`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PermissionState {
    /// Not granted, not requesting: before `load`, and a mini until
    /// `grant-ready`.
    #[default]
    Unprompted,
    /// Our request is in flight; the pane is selectable and each tick
    /// repaints the rail until Zellij answers (see
    /// `PluginRuntime::shows_needs_permission`).
    Requesting,
    /// Terminal: Zellij (or the user) answered.
    Resolved { granted: bool },
}

impl PermissionState {
    /// True once permission is granted (gates clicks, pipes, and the live rail).
    pub(crate) fn granted(&self) -> bool {
        matches!(self, PermissionState::Resolved { granted: true })
    }

    /// True once permission is definitively denied: the rail is a static
    /// needs-permission face and the events that clear domain work never
    /// arrive, so the cadence disarms fully (see `desired_cadence`).
    pub(crate) fn denied(&self) -> bool {
        matches!(self, PermissionState::Resolved { granted: false })
    }

    /// True only while our request is in flight: the tick repaints the
    /// rail, holds Fast cadence, and keeps the pane selectable (the user must
    /// be able to reach Zellij's y/n prompt).
    pub(crate) fn is_requesting(&self) -> bool {
        matches!(self, PermissionState::Requesting)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    RequestPermission,
    SetSelectable(bool),
    SetTimeout(Cadence),
    RenameTab {
        tab_id: TabId,
        name: String,
    },
    SwitchTab {
        position: usize,
    },
    ShowPane {
        pane_id: u32,
    },
    /// Read these panes' working directories once (blocking `get_pane_cwd`) to
    /// bootstrap a name for a freshly-opened tab before it emits `CwdChanged`.
    ///
    /// Unlike the other (fire-and-forget) effects, this one is a *request*: the
    /// glue feeds each result back through `cwd_changed`, which re-enters the
    /// runtime and may itself emit `RenameTab`. The recursion is bounded —
    /// `cwd_changed` never emits another `ResolveCwd` — but note that this
    /// effect's full consequences are realized in that second pass, not in the
    /// `Outcome` that carried it.
    ResolveCwd {
        pane_ids: Vec<u32>,
    },
    /// Read `cwd`'s git `origin` remote URL with an async `run_command`; the
    /// `RunCommandResult` comes back as `repo_resolved`. Once per cwd and
    /// instance (`RadarState::repo_names`) — the second exception to the
    /// push-driven rule, after `ResolveCwd`.
    ResolveRepo {
        cwd: String,
    },
    /// Ask Zellij for peer `name`'s tab list (`get_session_preview`, async:
    /// the `SessionPreview` event comes back as `session_preview`), so an
    /// expanded peer lists the tabs `GlobalAttentionUpdate` never reports.
    /// The fourth exception to the push-driven rule: only on an expand, a
    /// reveal (also a rail's first manifest, its grant, and a `config.v1`
    /// that expands peers) or a push the cached list cannot explain (or, for
    /// a peer expanded by `autocompact false`, a push before any list; or,
    /// after a failed answer, a push at least 2 s later, twice at most until
    /// a good answer, an expand or a reveal), never from the timer or a
    /// hidden or unplaced rail, one in flight per peer
    /// (`Sessions::preview_requests`).
    RequestSessionPreview {
        name: String,
    },
    /// Commit a cross-session cycle selection: switch to `name` and, once
    /// there, jump straight to the tab (or pane) that needs attention, if any.
    /// Emitted by `timer` when `Sessions::tick` reports an idle commit, and
    /// by a click on a peer line. `tab_position` is 0-based.
    SwitchSession {
        name: String,
        tab_position: Option<usize>,
        pane_id: Option<u32>,
    },
    /// Mark a pane seen in Zellij's own attention state
    /// (`mark_session_pane_seen`). Emitted by `mouse_right_click`'s
    /// pending-pane acknowledge and the `✓` hotspot: Zellij clears the pane's
    /// attention and every rail converges on the resulting `PaneUpdate`, so
    /// the click mutates nothing here.
    MarkSeen {
        session: String,
        pane_id: u32,
    },
    /// Collapse (`true`) or expand this rail's own pane (`set_self_collapsed`):
    /// the column goes back to the neighbours, and expanding restores the
    /// layout width. Needs no permission.
    SetCollapsed(bool),
    /// Broadcast `sidebar-toggle` on `zj_radar.cmd.v1` to every rail of the
    /// session (`zellij pipe` through `run_command`). A `«`/`»` click reaches
    /// only the clicked instance; every instance, this one included, toggles
    /// when the broadcast comes back.
    BroadcastSidebarToggle,
    /// Broadcast `session-expand <at_ms> <name>` / `session-collapse <at_ms>
    /// <name>` on `zj_radar.cmd.v1` the same way, after a `▸`/`▾` click at
    /// `at_ms`: every rail of the session, the hidden ones included, takes
    /// the same fold.
    BroadcastSessionFold {
        name: String,
        expanded: bool,
        at_ms: u64,
    },
    /// Broadcast `grant-ready` on `zj_radar.cmd.v1` the same way: this full
    /// rail holds the grant, so every mini that has not asked yet asks and
    /// Zellij answers it from its cache. `now`: every other tab shows its
    /// ready mini, so the verb is `grant-ready-now` and the mini skips its
    /// wait (`PluginRuntime::grant_ready`).
    BroadcastGrantReady {
        now: bool,
    },
    /// One `set_timeout` of this many milliseconds: a mini's wait between
    /// `grant-ready` and its request (`PluginRuntime::grant_ready`).
    ArmGrantWait(u64),
    /// Ask for one `SessionUpdate`: the session's manifest, and the only one
    /// that reaches a rail whose tab is in the background. The glue
    /// subscribes, re-declares `selectable` (Zellij answers every such
    /// declaration with a state report) and unsubscribes at the first one
    /// that has this rail's pane. A subscription, not a read: nothing blocks.
    WatchSession {
        selectable: bool,
    },
    /// Subscribe to `GlobalAttentionUpdate` again, at a granted answer:
    /// Zellij sends its snapshot to every `subscribe` that names the event,
    /// but drops the one of `load` for an instance without the grant (a mini
    /// asks late, on `grant-ready`), and a grant replays no lost event. A
    /// subscription, not a read: nothing blocks, one per granted answer.
    ReplayGlobalAttention,
    /// Name this mini rail's pane (`rename_plugin_pane`, [`MINI_PANE_TITLE`]
    /// and the server's pid): the full rail's only way to tell a ready mini
    /// sibling from any other plugin pane, since `PaneInfo` carries no alias
    /// options.
    NameMiniPane,
}

/// The pane title a mini rail gives itself (`Effect::NameMiniPane`), followed
/// by the Zellij server's pid: a resurrected session's layout carries the old
/// name over, and that pane is not ready until its new instance says so.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // read by the wasm glue only
pub(crate) const MINI_PANE_TITLE: &str = "zj-radar mini";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub render: bool,
    pub effects: Vec<Effect>,
}

impl Outcome {
    fn none() -> Self {
        Self::default()
    }

    fn with_effects(render: bool, effects: Vec<Effect>) -> Self {
        Self { render, effects }
    }
}

/// The one-shot timer chain. Zellij's `set_timeout` is non-cancellable, so a
/// cadence change can leave TWO fires in flight; the pairing "arming grows the
/// in-flight count exactly where a `SetTimeout` is emitted, a fire retires
/// exactly one, a stale fire is swallowed whole" is a single invariant — held
/// structurally: the fields are private, so [`TimerChain::arm`] and
/// [`TimerChain::on_fire`] are the only ways to move them.
#[derive(Default)]
struct TimerChain {
    /// The cadence the last-scheduled `SetTimeout` was armed with, or `None`
    /// if the timer is fully disarmed.
    armed: Option<Cadence>,
    /// How many `SetTimeout` fires are still in flight. The Slow→Fast top-up
    /// leaves two; the slow-armed one is stale and must be swallowed by
    /// `on_fire` — ticking on it would re-arm a second persistent chain
    /// (N chains → N Hz, every tick-window elapsing N× too fast).
    pending_fires: u32,
}

/// What a `Timer` event means for the runtime — see [`TimerChain::on_fire`].
enum Fire {
    /// The live chain: process the tick and re-arm.
    Live,
    /// A stale leftover from before a cadence top-up: swallow it whole —
    /// no tick, no re-arm, the live arm untouched.
    Stale,
}

impl TimerChain {
    /// Arm (or re-arm) toward `desired`. `Some(c)` means the caller MUST emit
    /// `Effect::SetTimeout(c)` — returning the cadence from the same place
    /// the count grows is what keeps them paired. Compares the *cadence* the
    /// previous arm used, not just "is anything armed": a Slow-armed timer
    /// that should now be Fast gets a fresh fast arm immediately, rather than
    /// waiting for the (harmless, spurious) slow fire to notice. Every other
    /// transition — first arm, already-correct cadence, nothing desired — is
    /// a no-op.
    ///
    /// Only a Slow arm is ever topped up — to `Fast` or `Frame` alike. Two
    /// sub-second-to-1s fires in flight could never be told apart (staleness
    /// is read off a fire's elapsed, and only a Slow fire's is distinctive),
    /// so a `Fast`↔`Frame` switch waits for the in-flight fire (≤1s) to
    /// re-arm at the new cadence instead.
    fn arm(&mut self, desired: Option<Cadence>) -> Option<Cadence> {
        let arm = match (self.armed, desired) {
            (Some(Cadence::Slow), Some(c @ (Cadence::Fast | Cadence::Frame(_)))) => Some(c),
            (None, Some(cadence)) => Some(cadence),
            _ => None,
        };
        if let Some(cadence) = arm {
            self.armed = Some(cadence);
            self.pending_fires += 1;
        }
        arm
    }

    /// Retire one in-flight fire, pairing the count with the fire's reported
    /// `elapsed_s` to identify a stale one: swallow ([`Fire::Stale`]) only
    /// when BOTH hold — its elapsed marks it slow-armed
    /// (> `STALE_FIRE_ELAPSED_S`) and another fire is still out
    /// (post-decrement count > 0). A fast fire always processes: swallowing
    /// by count alone would freeze the tick clock in the common order, where
    /// the live fast fire lands first and the stale slow fire lands up to 59s
    /// later. A slow fire with nothing else in flight IS the live chain.
    ///
    /// Convergence, common order: fast fire lands (2→1), processes, re-arms
    /// (→2); each following fast fire repeats that; the stale slow finally
    /// lands (2→1), swallowed → steady single chain. Rare order (a top-up in
    /// the slow window's final second): the stale slow lands first (2→1),
    /// swallowed; the fast fire then processes (1→0) and re-arms (→1). The
    /// Fast→Slow wind-down converges too: an older slow always lands before a
    /// newer slow, so the older one still sees a fire in flight and is the one
    /// swallowed. `saturating_sub` keeps a direct `timer()` call with nothing
    /// armed (tests drive the entry point that way) counting as a live fire.
    fn on_fire(&mut self, elapsed_s: f64) -> Fire {
        self.pending_fires = self.pending_fires.saturating_sub(1);
        if elapsed_s > STALE_FIRE_ELAPSED_S && self.pending_fires > 0 {
            return Fire::Stale;
        }
        self.armed = None;
        Fire::Live
    }

    /// No fire in flight: a timer armed now outside the chain (a mini's
    /// `grant-ready` wait) is the only one that can fire.
    fn idle(&self) -> bool {
        self.pending_fires == 0
    }

    /// The currently armed cadence (`None` = fully disarmed). Read-only —
    /// the battery-property tests assert arm/disarm through this.
    #[cfg(test)]
    fn armed(&self) -> Option<Cadence> {
        self.armed
    }

    /// Test-only escape hatch: force the disarmed state so a test can watch
    /// an arm happen in isolation. Explicit and greppable, unlike the raw
    /// field write it replaced — production code has no way to do this.
    #[cfg(test)]
    fn disarm_for_test(&mut self) {
        self.armed = None;
    }
}

#[derive(Default)]
pub(crate) struct PluginRuntime {
    pub(crate) radar: RadarState,
    pub(crate) tick: u64,
    /// The spinner's animation clock: +1 on EVERY live timer fire, ticks and
    /// sub-second frame fires alike (`Cadence::Frame`). At 1 Hz it moves in
    /// step with `tick`; at `Frame(N)` it moves N× per tick. Render-only
    /// — nothing but the spinner glyph reads it, so `tick` keeps meaning
    /// "seconds" for every grace/TTL/interval clock.
    frame: u64,
    /// Real seconds accumulated by frame fires since the last tick. A frame
    /// fire whose total reaches a second runs the full tick instead — so the
    /// tick rate stays ~1 Hz no matter the frame rate (see `timer`).
    subtick_elapsed_s: f64,
    /// The one-shot `SetTimeout` chain — see [`TimerChain`]. Every arm goes
    /// through `arm_timer_if_needed` (`load` and `project`
    /// both arm through it); every fire retires through `timer`.
    timer_chain: TimerChain,
    pub(crate) last_render_height: usize,
    pub(crate) config: config::Config,
    pub(crate) permission: PermissionState,
    /// The colors the renderer uses: always [`resolve_theme`](Self::resolve_theme)'s
    /// pick of `palette_theme` > `pane_theme` > the neutral fallback.
    pub(crate) theme: theme::DerivedColors,
    /// Colors from a pane's reported `default_bg`/`default_fg`. Sticky: a
    /// manifest with no reporting pane leaves the last one in place.
    pane_theme: Option<theme::DerivedColors>,
    /// Colors from the Zellij theme palette on the latest `ModeUpdate`
    /// (`None` = no usable truecolor palette). Each `ModeUpdate` replaces it,
    /// so a switch to an 8-bit theme drops back to the next source.
    palette_theme: Option<theme::DerivedColors>,
    /// The status hues from the latest `ModeUpdate`'s theme; ANSI-16
    /// (`Hues::default`) until the first one. Shared with every frame's
    /// `RenderOpts` and the render key.
    hues: std::rc::Rc<theme::Hues>,
    last_rendered: RenderedRail,
    /// Cross-session peer state + the Alt+[/] cycle selection machine.
    sessions: Sessions,
    /// This session's own name, learned from `learn_session_name`
    /// (`Event::ModeUpdate`'s `ModeInfo.session_name`). Empty until Zellij's
    /// first `ModeUpdate` lands — `project` withholds the own badge row
    /// while empty.
    own_session_name: String,
    /// The latest `ModeUpdate` named the session (a non-empty name). Until
    /// then `GlobalAttention.current_session` stands in for the name: an
    /// instance granted late never got a `ModeUpdate`, and the snapshot it
    /// got at its grant may still carry the name from before a rename.
    session_name_confirmed: bool,
    /// The Zellij input mode from the latest `ModeUpdate` (`mode_changed`);
    /// `None` until the first one lands. Tracked whether or not `show_mode`
    /// is on, so a live toggle shows the current mode at once — but it reaches
    /// the render key and the footer only through [`shown_mode`](Self::shown_mode).
    mode: Option<crate::mode::Mode>,
    /// The most recent `now_epoch_s` any entry point has captured. Reused
    /// (never re-read from the clock) by call paths that have no epoch of
    /// their own to work with — `learn_session_name`,
    /// `global_attention_changed` — so a single event's "now" never forks in two
    /// directions.
    last_now_epoch_s: u64,
    /// The `radar.generation()` the own badge counts were derived at. They
    /// are a pure function of radar state, so an event that didn't advance
    /// the generation can skip the whole derive — under interpreted wasm that
    /// derive (a full `rows()` pass) was the bulk of `project`'s per-event
    /// cost. `None` forces a recompute (start-up, or a session-name change,
    /// which alters the counts' identity without touching radar state).
    summary_gen: Option<u64>,
    /// Everything content-derived the last actual `render()` drew: rows,
    /// badge, theme, hues, shown mode. Stamped by `render`, consulted by
    /// `project`'s render gate — a change whose re-derived key equals what is
    /// already on screen requests no repaint (`RadarChange::force_render`
    /// bypasses, for tick-driven frames). Zellij delivers every broadcast
    /// and every `PaneAttentionChanged` to EVERY tab's instance, so vetoing
    /// identical repaints here is one of the two big levers on session-wide
    /// plugin CPU; the other is `hidden`.
    last_render_key: Option<RenderKey>,
    /// Zellij told this instance its tab is off-screen (`Event::Visible(false)`
    /// — sent on tab switch, tab close, layout apply, and client detach;
    /// never at load, so a fresh instance counts as visible). Hidden gates
    /// two things: the paint (>95% of a tick's interpreter cost, and nobody
    /// sees it), and the `cmd.v1` verbs (see `control`: every tab's rail
    /// receives each command, and a hidden rail's frozen `tabs` still mark
    /// its own tab active, so letting it act would race the visible rail's
    /// `SwitchTab` with a wrong one). State keeps ticking at full cadence, so a slowed
    /// instance would drift from its siblings until reveal. `Visible(true)` repaints the skipped frame.
    /// Zellij 0.44 routes `TabUpdate`/`PaneUpdate` to the plugins in a
    /// client's *active* tab only, so receiving one proves this instance
    /// visible and clears the flag even if a `Visible(true)` was lost — a
    /// wrongly-hidden rail would be a stale screen, so the bias is toward
    /// visible.
    hidden: bool,
    /// Latched by the first manifest, the proof this rail reached a screen:
    /// a fresh instance in a background tab is never `hidden`. Only a placed
    /// rail asks for peer previews, and its first manifest asks like a reveal.
    placed: bool,
    /// A mini held back a preview request while the manifest showed its full
    /// rail expanded (`ask_previews`): the next manifest asks like a reveal,
    /// so a mini a lagging manifest revealed early still asks once its full
    /// rail is down.
    previews_owed: bool,
    /// When this instance's client last sent input (`Event::InputReceived`,
    /// wall-clock ms), until a keybind's `cmd.v1` press consumes it. See
    /// [`keybind_control_pipe`](Self::keybind_control_pipe).
    input_at_ms: Option<u64>,
    /// Reads the tab id this instance's client has active: a blocking host
    /// round-trip (`get_focused_pane_info`), set by the wasm glue at load and
    /// asked only by [`control`](Self::control), once per verb that passed
    /// every cheaper gate. Unset (host tests), or a failed read, is unknown.
    pub(crate) client_tab: Option<fn() -> Option<usize>>,
    /// This pane's plugin id (`get_plugin_ids`), set by the wasm glue at
    /// load: a mini's slot in the `grant-ready` wait ([`grant_wait_ms`]).
    pub(crate) plugin_id: u32,
    /// This instance's client id (`get_plugin_ids`), set by the wasm glue at
    /// load: its offset inside a grant slot ([`client_offset_ms`]).
    pub(crate) client_id: u32,
    /// The tab position the latest manifest located this plugin's own pane
    /// in (`None` until one has). Refreshed by `own_plugin_tab_changed` on
    /// every `PaneUpdate`, so — unlike `RadarState`'s naming ownership, which
    /// freezes to a `TabId` — it tracks the tab as positions shift.
    own_tab_position: Option<usize>,
    /// Latched once any manifest has shown a terminal pane sharing the rail's
    /// tab; never cleared. The evidence
    /// [`desired_selectable`](Self::desired_selectable) needs: Zellij closes a
    /// tab whose tiled panes are all non-selectable, so a rail that goes
    /// passive with no terminal neighbor closes its own tab — and, as the last
    /// tab, the session (issue #46). A LATCH, not a level, on purpose: when the
    /// tab's last shell exits, Zellij's `ClosePane` arm reports the new
    /// manifest to plugins synchronously and defers the tab-closing render
    /// (debounced), so a rail that flipped back to selectable on "no terminals
    /// left" would beat that render and keep a dead tab alive — verified
    /// live: `exit` in the only shell left a rail-only session running.
    /// Once a terminal has lived here, the tab's fate on emptying is Zellij's.
    own_tab_saw_terminal: bool,
    /// The last `SetSelectable` value emitted (`None` = never). `sync_selectable`
    /// emits on change only — the first sync always emits, declaring the
    /// initial state explicitly rather than trusting the host's default.
    selectable_sent: Option<bool>,
    /// This rail's own pane is collapsed, as the host has it: what this
    /// instance last asked for (`SetCollapsed`), corrected by every manifest
    /// (`pair_changed`). Zellij runs one instance per pane and client, and
    /// another client's may have moved the pane. A collapsed rail paints
    /// nothing, like a hidden one (see [`paints`](Self::paints)).
    collapsed: bool,
    /// The other rail of this tab in the latest manifest, as
    /// `Some(collapsed)`: a full rail's ready mini (`None` = none, as in a
    /// layout that predates the mini rail), a mini's full rail. A full rail
    /// only collapses while a ready mini is known, so it can never leave its
    /// tab with no rail at all.
    sibling: Option<bool>,
    /// Full rail: the latest manifest shows no other rail pane in its tab, so
    /// there is no mini to look for.
    alone: bool,
    /// Full rail: a manifest has shown another rail pane in its tab.
    rail_in_tab: bool,
    /// Full rail: the latest manifest shows every other tab's ready mini
    /// (`Pair::peers_ready`).
    peers_ready: bool,
    /// Full rail: the pane id of its mini, last seen (`Pair::other_rail`).
    other_rail: Option<u32>,
    /// Full rail: it has broadcast `grant-ready` (`Effect::BroadcastGrantReady`).
    grant_ready_sent: bool,
    /// Mini only: `grant-ready` came and its wait is armed
    /// (`Effect::ArmGrantWait`); the next fire asks for the grant.
    grant_wait: bool,
    /// Live ticks spent in `Requesting` since the last ask, and how many asks
    /// were repeated ([`PERMISSION_RETRY_TICKS`]).
    requesting_ticks: u32,
    permission_retries: usize,
    /// Mini only: it has taken its place from a manifest (see
    /// [`settle`](Self::settle)).
    settled: bool,
    /// Mini only: the last side this instance chose for its pane, shown or
    /// not: collapsed at `load`, then `settle`, a toggle, the edge or a
    /// repair. No manifest overwrites it, unlike `collapsed`: a manifest
    /// older than the choice must not pass for another client's collapse
    /// (see [`pair_changed`](Self::pair_changed)).
    chose_shown: bool,
    /// One `SessionUpdate` is asked for and not here yet (`Effect::WatchSession`).
    session_look: bool,
    /// Ticks until this rail asks for one (0 = none due): a toggle that found
    /// it without its pair is looked up once it has landed everywhere (see
    /// [`sidebar_toggle`](Self::sidebar_toggle)).
    look_in: u8,
}

/// How many ticks a toggle's look waits ([`PluginRuntime::look_in`]): two, so
/// at least one whole second passes and the manifest shows every rail's flip.
const LOOK_TICKS: u8 = 2;

/// How long a mini waits after `grant-ready` before it asks for its grant,
/// spread by plugin id. Zellij rewrites `permissions.kdl` on every grant,
/// truncating it first, and a request that reads it in that instant finds no
/// grant, so the mini parks at a prompt nobody sees (ICH-522). Asking all at
/// once, minis hit that while the session's other grants are being written;
/// the base lets that burst pass and the slots keep minis from asking
/// together. 17 slots, a prime: plugin ids step by a fixed amount per tab,
/// so 17 consecutive tabs never share one. A session at rest has no burst:
/// there `grant-ready-now` skips the wait (`Pair::peers_ready`). Inside the
/// slot each client takes its own offset ([`client_offset_ms`]).
/// ponytail: rarer collisions, not none (Zellij's write is not atomic); upgrade when Zellij writes the cache atomically.
fn grant_wait_ms(plugin_id: u32, client_id: u32) -> u64 {
    500 + u64::from(plugin_id % 17) * 100 + client_offset_ms(client_id)
}

/// How far after the instance of client 0 this client's instance of a mini
/// asks for its grant. Zellij runs one instance per pane and client, and a
/// `grant-ready` reaches all of them in the same instant: asked together,
/// one instance's grant rewrites `permissions.kdl` while its twin reads it,
/// and the twin parks at a prompt nobody sees, which freezes the pane for
/// every client. Steps of 37 ms never land on a 100 ms plugin slot, so no two
/// (plugin slot, client slot) pairs coincide. The full rail gets no offset:
/// it asks at load, ahead of the grants the other plugins of a new client
/// write, and a delay would move it into them.
fn client_offset_ms(client_id: u32) -> u64 {
    u64::from(client_id % CLIENT_SLOTS) * CLIENT_STEP_MS
}

const CLIENT_SLOTS: u32 = 8;
const CLIENT_STEP_MS: u64 = 37;

/// Live ticks a request may stay unanswered before it is asked again, one
/// entry per repeat. A prompt freezes the pane for every client (no ticks),
/// so a live tick while `Requesting` means another instance's answer thawed
/// the pane and this instance's own ask was lost; Zellij answers a repeat
/// from its cache. Bounded: a pane answered "no" re-prompts three times at
/// most.
const PERMISSION_RETRY_TICKS: [u32; 3] = [3, 10, 30];

/// A rail's pair as a manifest has it (see [`PluginRuntime::pair_changed`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Pair {
    /// This rail's own pane is collapsed.
    pub collapsed: bool,
    /// Mini only: its pane already carries the mini title, so an instance has
    /// settled it since the server started.
    pub named: bool,
    /// The other rail of the tab, as `Some(collapsed)`: a full rail's ready
    /// mini, a mini's full rail.
    pub sibling: Option<bool>,
    /// The tab holds no other rail pane, ready or not.
    pub alone: bool,
    /// Another tab shows its ready mini: the session is in mini mode.
    pub peer_mini_shown: bool,
    /// Every other tab shows its ready mini (see
    /// [`PluginRuntime::send_grant_ready`]).
    pub peers_ready: bool,
    /// The pane id of the tab's other rail pane, ready or not: a full rail's
    /// mini.
    pub other_rail: Option<u32>,
}

/// See [`PluginRuntime::last_render_key`].
/// The last field is the *shown* mode (`shown_mode`): `None` whenever
/// `show_mode` is off, so mode changes never move the key then.
type RenderKey = (
    std::rc::Rc<Vec<TabRow>>,
    Vec<BadgeEntry>,
    theme::DerivedColors,
    std::rc::Rc<theme::Hues>,
    Option<crate::mode::Mode>,
);

/// The ONE derivation of the own badge row's counts. They are deliberately pane-level
/// while the rail itself remains tab-rolled-up. `rows()` is already
/// constrained by the current pane topology, so a stale pane id cannot
/// inflate cross-session counts. Panes count by the rule peers count by
/// (`sessions::reported`): a running command is left out, a failed one waits.
/// `attention_tab_position` is the first (lowest-position) row that
/// `needs_you()`.
/// Narrowest pane that draws a border: the face keeps 3 columns, the mini
/// rail's `NN●` and `+NN` lines. Zellij can hand a `size=N` pane N-1
/// columns (the boundary to its sibling), so a `size=4` mini from an older
/// layout may get 3 and then stays borderless rather than wrapping.
const MIN_BORDERED_COLS: usize = 4;

/// The columns a face is rendered at: one fewer when a border takes the edge.
fn content_cols(cols: usize, border: Border) -> usize {
    if border == Border::None {
        cols
    } else {
        cols - 1
    }
}

fn summary_counts(rows: &[TabRow]) -> (usize, usize, Option<usize>) {
    let mut running = 0usize;
    let mut attention = 0usize;
    let mut attention_tab_position = None;
    for r in rows {
        let mut tab_attention = 0usize;
        for p in &r.display.panes {
            let Some(st) = p.status() else { continue };
            let command = !p.is_status_origin();
            if !crate::sessions::reported(st, command) {
                continue;
            }
            let (r, w) = crate::sessions::counts(st, command);
            (running, tab_attention) = (running + r, tab_attention + w);
        }
        if tab_attention > 0 {
            attention += tab_attention;
            attention_tab_position.get_or_insert(r.tab_position());
        }
    }
    (running, attention, attention_tab_position)
}

impl PluginRuntime {
    pub(crate) fn load(&mut self, config: config::Config) -> Outcome {
        self.config = config;
        self.sessions.set_show_trees(self.peer_trees());
        self.sessions.set_autocompact(self.config.autocompact);
        // Load's single clock capture, stored eagerly (and reused by the arm
        // below, keeping one "now" per event).
        self.last_now_epoch_s = crate::clock::now_epoch_s();
        // A mini waits for `grant-ready`: asked now, before any grant is
        // cached, its prompt would sit in a collapsed pane nobody can answer,
        // and Zellij would hold every CLI pipe for it (ICH-522).
        let mut effects = Vec::new();
        if !self.config.mini {
            self.ask(&mut effects);
        }
        // Pre-grant Zellij withholds the state events that would otherwise
        // trigger a paint (they need ReadApplicationState), so this timer is
        // the only thing that gets the needs_permission screen onto the rail
        // once the request is overdue (`shows_needs_permission`).
        self.arm_timer_if_needed(self.last_now_epoch_s, &mut effects);
        // Load always declares the sidebar's selectability — and before any
        // manifest it can only be *selectable*: going passive here is what
        // closed a rail-only tab (`desired_selectable`).
        self.sync_selectable(&mut effects);
        // The mini rail starts collapsed, granted or not. Blind, since no
        // state reaches a plugin before its grant: `settle` brings it back up
        // where the session shows its minis, or, if this client leaves
        // first, another client's settled instance does (`pair_changed`).
        if self.config.mini {
            (self.collapsed, self.hidden) = (true, true);
            effects.push(Effect::SetCollapsed(true));
        }
        Outcome::with_effects(false, effects)
    }

    pub(crate) fn build_rows(&self) -> std::rc::Rc<Vec<TabRow>> {
        self.radar.rows(self.tick)
    }

    pub(crate) fn own_plugin_tab_changed(&mut self, position: Option<usize>) {
        self.own_tab_position = position;
        self.radar.own_plugin_tab_changed(position);
    }

    /// Whether the rail pane should be selectable right now — THE rule, as a
    /// pure function of state. Selectable while our own permission request is
    /// in flight (Zellij's y/n prompt is tied to the requesting pane) and
    /// until a manifest proves a terminal pane shares the tab: a passive pane
    /// is one Zellij won't focus, and a tab with nothing focusable is a tab
    /// Zellij closes (`Screen::render` → `tabs_to_close`). A `children`
    /// placeholder nested in a split spawns no terminal when the tab body is
    /// empty (zellij#5618, #3247) — the rail must never be what turns that
    /// layout quirk into a dead session. Once a terminal neighbor has been
    /// seen the rail goes passive so it never steals focus from the shell,
    /// and stays passive (see `own_tab_saw_terminal` for why it must not come
    /// back when the neighbors vanish). Rails that never see a manifest —
    /// denied permission, a tab never activated — simply stay selectable,
    /// the harmless side.
    fn desired_selectable(&self) -> bool {
        self.permission.is_requesting() || !self.own_tab_saw_terminal
    }

    /// Emit `SetSelectable` when [`desired_selectable`](Self::desired_selectable)
    /// differs from the last value sent (always on the first call). Called
    /// from exactly the entry points that can move the rule's inputs — the
    /// permission transitions and `panes_changed` — not from `project`, so an
    /// unrelated broadcast never grows a spurious host call.
    fn sync_selectable(&mut self, effects: &mut Vec<Effect>) {
        let want = self.desired_selectable();
        if self.selectable_sent != Some(want) {
            self.selectable_sent = Some(want);
            effects.push(Effect::SetSelectable(want));
        }
    }

    pub(crate) fn tabs_changed(&mut self, tabs: Vec<RadarTab>) -> Outcome {
        let mut effects = Vec::new();
        let revealed = self.manifest_reveals(&mut effects);
        let had_naming_tab = self.radar.has_naming_tab();
        let mut change = self.radar.tabs_changed(tabs);
        change.force_render |= revealed;
        change.render |= revealed;
        // Ownership just resolved: a cwd that arrived before it (bootstrap
        // fires from the PaneUpdate that precedes this TabUpdate) computed no
        // rename, so re-run naming now rather than waiting for an unrelated
        // event to leave the tab on `Tab #N`.
        if !had_naming_tab && self.radar.has_naming_tab() {
            change.renames = self.radar.recompute_renames(self.config.naming);
        }
        self.project(effects, change, crate::clock::now_epoch_s())
    }

    pub(crate) fn panes_changed(&mut self, update: PaneUpdate) -> Outcome {
        let mut effects = Vec::new();
        let revealed = self.manifest_reveals(&mut effects);
        let now = crate::clock::now_epoch_s();
        if let Some(theme) = update.theme.clone() {
            self.pane_theme = Some(theme);
        }
        self.resolve_theme();
        // `PaneUpdate::from_raw` already dropped plugin panes, so a non-empty
        // entry for our own tab position IS a terminal neighbor. Latch only.
        self.own_tab_saw_terminal |=
            self.own_tab_position.is_some_and(|pos| update.tab_panes.get(&pos).is_some_and(|panes| !panes.is_empty()));
        self.sync_selectable(&mut effects);
        let mut change = self.radar.panes_changed(update, self.tick, self.config.naming);
        change.force_render |= revealed;
        change.render |= revealed;
        self.project(effects, change, now)
    }

    /// A manifest's word on visibility: it reaches the active tab's plugins
    /// only (see `hidden`), so it shows this rail unless the rail is collapsed
    /// (see `set_collapsed`). `true` when that reveals a hidden rail, which
    /// then repaints like a `Visible(true)` (the rail expanded in its own tab),
    /// and asks for its expanded peers' previews. The first manifest asks too
    /// (`placed`), and so does the one after a mini held a request back
    /// (`previews_owed`).
    fn manifest_reveals(&mut self, effects: &mut Vec<Effect>) -> bool {
        let first = !std::mem::replace(&mut self.placed, true);
        let revealed = self.hidden && !self.collapsed;
        self.hidden &= self.collapsed;
        if revealed || first || std::mem::take(&mut self.previews_owed) {
            self.ask_previews(PreviewTrigger::Reveal, effects);
        }
        revealed
    }

    /// Whether `Sessions` keeps peer trees: the full rail and the mini both
    /// draw them (ICH-752).
    fn peer_trees(&self) -> bool {
        self.config.session_tree
    }

    /// Ask for the peer previews `trigger` calls for (ICH-649). Only a rail
    /// on screen, placed and granted asks: a hidden one asks on its reveal.
    /// A mini whose full rail the manifest shows expanded waits: after a
    /// toggle, only the rail left on screen asks (ICH-752). The manifest that
    /// shows both expanded is a lagging one, older than the collapse of one
    /// of them; the next manifest settles which (`previews_owed`).
    fn ask_previews(&mut self, trigger: PreviewTrigger<'_>, effects: &mut Vec<Effect>) {
        if self.config.mini && self.sibling == Some(false) {
            self.previews_owed |= !self.collapsed;
            return;
        }
        if !self.permission.granted() || !self.paints() || !self.placed {
            return;
        }
        // A reveal asks for every expanded peer: nothing held back is owed.
        self.previews_owed &= !matches!(trigger, PreviewTrigger::Reveal);
        let names = self.sessions.preview_requests(trigger, crate::clock::now_ms());
        effects.extend(names.into_iter().map(|name| Effect::RequestSessionPreview { name }));
    }

    /// `elapsed_s` is the duration Zellij reports on `Event::Timer` — the
    /// seconds the fired `set_timeout` was armed with, i.e. which cadence
    /// scheduled this fire. `now_epoch_s` is the event's single clock
    /// capture, taken by the caller —
    /// lib.rs passes `clock::now_epoch_s()`; the virtual-time harness
    /// (`runtime/tests.rs`'s `FireSim`) passes its own advancing epoch, so
    /// the wall-clock-keyed gates in here move in lockstep with simulated
    /// fires without any clock to mock.
    pub(crate) fn timer(&mut self, elapsed_s: f64, now_epoch_s: u64) -> Outcome {
        // A waiting mini's fire is its `grant-ready` wait: the wait is armed
        // only with no chain fire in flight, and no cadence arms while it is
        // out (`ask_after`, `desired_cadence`). It ticks after asking, for the
        // repeat (`PERMISSION_RETRY_TICKS`).
        if std::mem::take(&mut self.grant_wait) {
            let mut effects = Vec::new();
            self.ask(&mut effects);
            self.arm_timer_if_needed(now_epoch_s, &mut effects);
            return Outcome::with_effects(false, effects);
        }
        // Retire one in-flight fire; a stale one (see `TimerChain::on_fire`)
        // is swallowed whole.
        if let Fire::Stale = self.timer_chain.on_fire(elapsed_s) {
            return Outcome::none();
        }
        // Every live fire advances the spinner. A sub-second fire (a
        // `Cadence::Frame` arm) is frame-only until the real time it and its
        // predecessors reported adds up to a second; that fire runs the full
        // tick below. Summing reported elapsed (not counting fires) keeps
        // `tick` at ~1 Hz through late fires and Frame↔Fast switches. Not
        // exactly 1 Hz: Zellij's elapsed is the timer's sleep alone, so each
        // fire's processing and re-arm go uncounted — a tick costs
        // `1s + fires × overhead`. At ~1ms per frame (measured with the former wasm-fuel bench) that is a
        // few ms per tick more than the plain Fast chain's one fire, a
        // sub-percent skew against hidden siblings that the grace/TTL windows
        // (seconds wide) absorb.
        self.frame += 1;
        if elapsed_s + SUBTICK_SLACK_S < Cadence::Fast.seconds() {
            self.subtick_elapsed_s += elapsed_s;
            if self.subtick_elapsed_s + SUBTICK_SLACK_S < Cadence::Fast.seconds() {
                return self.frame_fire(now_epoch_s);
            }
        }
        self.subtick_elapsed_s = 0.0;
        // Which arm produced this live fire. `elapsed_s` is the same signal
        // `TimerChain::on_fire` just consumed for staleness: Fast fires
        // report ~1s, Slow ~60s, and `STALE_FIRE_ELAPSED_S` sits safely
        // between the two — reused here (rather than inventing parallel
        // state) as the cadence discrimination for the gates below.
        let is_slow_fire = elapsed_s > STALE_FIRE_ELAPSED_S;
        // One clock capture per event (the caller's): every consumer below
        // (cadence decision, re-arm via project) sees the same "now".
        let now = now_epoch_s;
        let mut effects = Vec::new();
        self.tick += 1;
        self.radar.timer(self.tick);
        if self.look_in > 0 {
            self.look_in -= 1;
            if self.look_in == 0 {
                self.watch_session(&mut effects);
            }
        }
        // BEFORE re-arming below, commit an idle cycle selection if one is
        // pending. Committing here — not after `project` re-arms — matters:
        // a commit clears `Sessions::wants_fast_cadence`, and the chain must
        // be free to decay to Slow on this same pass rather than one fire
        // late.
        let had_selection = self.sessions.wants_fast_cadence();
        let session_commit = self.sessions.tick();
        // A selection dropped without a commit (the cancel gesture, or a
        // vanished session) leaves its bold on screen unless this fire
        // repaints: nothing else may be ticking. A commit needs no repaint —
        // the client leaves the session.
        let selection_dropped = had_selection && !self.sessions.wants_fast_cadence() && session_commit.is_none();
        if let Some(CommitTarget { name, attention_tab_position, attention_pane_id }) = session_commit {
            effects.push(Effect::SwitchSession {
                name,
                tab_position: attention_tab_position,
                pane_id: attention_pane_id,
            });
        }
        let warned = self.shows_needs_permission();
        if self.permission.is_requesting() {
            self.requesting_ticks += 1;
            if PERMISSION_RETRY_TICKS.get(self.permission_retries).is_some_and(|due| self.requesting_ticks >= *due) {
                self.permission_retries += 1;
                self.ask(&mut effects);
            }
        }
        // Capture before re-arming: an in-flight permission request repaints
        // each tick until the user answers, so the needs_permission screen
        // shows on the tick after its first repeat went out.
        let awaiting_permission = self.permission.is_requesting();
        let render = awaiting_permission
            || selection_dropped
            || self.timer_should_continue()
            // A Slow fire exists to repaint `· Nm` tags — even when nothing
            // else changed, a `· Nm` tag may have moved.
            // Keyed on the fire that actually landed, not `desired_cadence`:
            // the desire can have moved on (in either direction) between the
            // arm and the fire.
            || is_slow_fire;
        let change = RadarChange {
            render,
            // Tick-driven frames (spinner, ages) redraw identical rows —
            // exempt from the rows-diff render gate by definition.
            force_render: true,
            ..RadarChange::default()
        };
        let mut outcome = self.project(effects, change, now);
        // The tick the warning starts repaints past the visibility gate: before
        // its grant a mini's `collapsed` is `load`'s blind guess (no manifest
        // corrects it), and another client may have shown its pane.
        outcome.render |= !warned && self.shows_needs_permission();
        outcome
    }

    /// A frame-only fire: nothing changed but the spinner's frame, so skip
    /// every per-tick duty
    /// and just re-arm and repaint. The repaint bypasses `project`'s rows-diff
    /// gate by construction — the rows are identical, the frame is not — and
    /// honors the visibility gate (a rail that went hidden mid-frame paints
    /// nothing; its re-arm then falls back to `Fast`). A fire that lands
    /// after the last spinner with a frame rate stopped or left the screen has no
    /// frame to draw: it paints nothing either. It skips `project`, so it
    /// keeps that pass's two books itself: the event's clock, and the peer
    /// spinner mark a rail off screen must not carry to its reveal.
    fn frame_fire(&mut self, now_epoch_s: u64) -> Outcome {
        self.last_now_epoch_s = now_epoch_s;
        if !self.paints() {
            self.last_rendered.clear_peer_spin();
        }
        let mut effects = Vec::new();
        self.arm_timer_if_needed(now_epoch_s, &mut effects);
        Outcome::with_effects(self.paints() && self.spinner_rate().is_some(), effects)
    }

    /// Whether a paint would reach anyone: this rail is on screen (`hidden`)
    /// and its pane is not collapsed (`collapsed`). Both pairs of a tab run
    /// the full state machine; only the expanded one draws.
    fn paints(&self) -> bool {
        !self.hidden && !self.collapsed
    }

    pub(crate) fn mouse_click(&mut self, line: isize, col: usize) -> Outcome {
        if !self.permission.granted() {
            return Outcome::none();
        }
        if let Some(action) = self.last_rendered.hotspot_at(line, col) {
            // A hotspot whose action raced away deliberately consumes the
            // click instead of falling through to row navigation: the user
            // aimed at an action, not at the row behind it.
            return match action {
                render::HotspotAction::Acknowledge { target } => {
                    Outcome::with_effects(false, self.acknowledge_pending_targets(&target))
                }
                render::HotspotAction::ToggleSidebar => {
                    Outcome::with_effects(false, vec![Effect::BroadcastSidebarToggle])
                }
                // Folds here at once, then tells the session's other rails;
                // the echo of the broadcast is a no-op on this one.
                render::HotspotAction::ToggleSession { name, expand } => {
                    let at_ms = crate::clock::now_ms();
                    let mut outcome = self.session_fold(&name, expand, at_ms);
                    outcome.effects.push(Effect::BroadcastSessionFold { name, expanded: expand, at_ms });
                    outcome
                }
            };
        }
        let Some(target) = self.last_rendered.target_at_line(line) else {
            return Outcome::none();
        };
        // A cross-session badge line (`session: Some(name)`) always wins the
        // match — those targets never carry a `pane_id`, but checking
        // `session` first (rather than falling into the `pane_id`/`tab_position`
        // arms below) keeps the three cases visibly mutually exclusive rather
        // than relying on that absence. `tab_position` is read through
        // `session_tab_position` (not the raw field), which undoes the
        // `RailTarget::for_session` sentinel encoding back into the
        // `Option<usize>` the effect needs — see both docs.
        let effect = if let Some(name) = target.session.clone() {
            Effect::SwitchSession { name, tab_position: target.session_tab_position(), pane_id: target.pane_id }
        } else if let Some(pane_id) = target.pane_id {
            Effect::ShowPane { pane_id }
        } else {
            Effect::SwitchTab { position: target.tab_position }
        };
        Outcome::with_effects(false, vec![effect])
    }

    /// Right-click: the rail's acknowledge verb (left-click stays pure
    /// navigation). Resolves the clicked line exactly like `mouse_click`
    /// (same cached `RenderedRail`, same permission gate), then acknowledges
    /// a pending pane or tab row: see `acknowledge_pending_targets`. This is
    /// issue #5's fix for the completed-turn-ending-in-a-courtesy-question
    /// trap: a click that means "I saw it, stop asking" marks the pane seen in
    /// Zellij. A peer-session badge line
    /// (`session: Some(_)`) is not a pane or tab: a no-op.
    pub(crate) fn mouse_right_click(&mut self, line: isize, _col: usize) -> Outcome {
        if !self.permission.granted() {
            return Outcome::none();
        }
        let Some(target) = self.last_rendered.target_at_line(line) else {
            return Outcome::none();
        };
        if target.session.is_some() {
            return Outcome::none();
        }
        Outcome::with_effects(false, self.acknowledge_pending_targets(&target))
    }

    /// The pane-or-tab half of `mouse_right_click`: every pane a click on
    /// `target` should check for a dismissible `Pending` — one pane for a
    /// pane row (`target.pane_id: Some(p)`), every pane in the tab for a tab
    /// row (`target.pane_id: None` — a tab's header line, or a plain tab with
    /// no per-pane detail line at all) — turned into one `Effect::MarkSeen`
    /// per pane whose native observation currently reads `Pending`. A target
    /// with nothing Pending on it produces no effects, and so does a session
    /// whose name is not known yet (`MarkSeen` addresses a pane by session).
    /// Deliberately returns `render: false` from the caller regardless: this
    /// gesture never mutates `radar` — Zellij's own seen mark comes back as
    /// the next `PaneUpdate`.
    fn acknowledge_pending_targets(&self, target: &render::RailTarget) -> Vec<Effect> {
        if self.own_session_name.is_empty() {
            return Vec::new();
        }
        let pane_ids = match target.pane_id {
            Some(pane_id) => vec![pane_id],
            None => self.radar.pane_ids_for_tab(target.tab_position),
        };
        pane_ids
            .into_iter()
            .filter(|&pane_id| self.radar.observation(pane_id).is_some_and(|o| o.status == Status::Pending))
            .map(|pane_id| Effect::MarkSeen { session: self.own_session_name.clone(), pane_id })
            .collect()
    }

    /// Run an imperative command verb. `AttentionNext/Prev` resolve a
    /// deterministic target tab and emit `SwitchTab`; `SessionNext/Prev`
    /// advance the cross-session cycle selection (`Sessions::cycle`) and
    /// render the highlight move — the actual switch is a *later* idle-commit
    /// (see `timer`), not an immediate effect here. Inert until permission is
    /// granted, mirroring `mouse_click`: session switching is
    /// `ChangeApplicationState` territory, same as `SwitchTab`.
    ///
    /// Also inert on a hidden rail. A keybind's `MessagePlugin` and
    /// `zellij action pipe` reach EVERY tab's rail instance, but only the
    /// visible one's view is current: `TabUpdate` reaches the active tab's
    /// plugins only, so a hidden rail's `tabs` still mark its own tab active
    /// and it would vote for the attention tab after *its* tab — Zellij
    /// applies each `SwitchTab` in arrival order, the last one wins (#89).
    /// The session verbs are gated the same way so one press moves one
    /// cycle selection and commits one `SwitchSession`, not one per tab.
    /// Zellij runs one instance per pane and client, and the broadcast
    /// reaches every client's instances; a keybind press is narrowed to the
    /// presser's instances by [`keybind_control_pipe`](Self::keybind_control_pipe).
    ///
    /// `Visible` is per pane, not per client: a tab this client left while
    /// another client still views it stays visible to this client's
    /// instance, its view frozen, and no event tells that instance its
    /// client moved on. So the last gate asks Zellij which tab the client has
    /// active ([`client_tab`](Self::client_tab)) and acts only on its own.
    /// A rail that never resolved its own tab (a later client's instance on
    /// a tab it never activated) fails it too. An unknown answer acts, as
    /// before the gate existed.
    /// ponytail: the read is at handling time, not at the press; a frozen rail on the tab the first `SwitchTab` lands on can still step again (ICH-479, design.md §5).
    pub(crate) fn control(&mut self, verb: Verb) -> Outcome {
        let dir = match &verb {
            // Session-wide, so none of the gates below apply (see `sidebar_toggle`).
            Verb::SidebarToggle => return self.sidebar_toggle(),
            // Session-wide too: a hidden rail keeps the fold for when its tab shows.
            Verb::SessionFold { name, expanded, at_ms } => return self.session_fold(name, *expanded, *at_ms),
            // Reaches a mini before its grant, so no gate applies either.
            Verb::GrantReady => return self.grant_ready(false),
            Verb::GrantReadyNow => return self.grant_ready(true),
            Verb::AttentionNext | Verb::SessionNext => Direction::Next,
            Verb::AttentionPrev | Verb::SessionPrev => Direction::Prev,
        };
        // `paints`, not `hidden`: a tab's collapsed rail is not on screen either.
        if !self.permission.granted() || !self.paints() || !self.on_clients_tab() {
            return Outcome::none();
        }
        if matches!(verb, Verb::AttentionNext | Verb::AttentionPrev) {
            match self.radar.next_attention_tab(dir) {
                Some(position) => Outcome::with_effects(false, vec![Effect::SwitchTab { position }]),
                None => Outcome::none(),
            }
        } else {
            let render = self.sessions.cycle(dir);
            // A fresh tap must arm Fast immediately (not wait for the next
            // domain change to pass through `project`), so the idle-commit
            // in `timer` fires promptly rather than stalling behind a Slow
            // or fully-disarmed chain.
            let mut effects = Vec::new();
            self.arm_timer_if_needed(self.last_now_epoch_s, &mut effects);
            Outcome::with_effects(render, effects)
        }
    }

    /// `session-expand`/`session-collapse`: set one session's `▸`/`▾` fold.
    /// Like `sidebar-toggle` it acts on every instance, hidden or not, so a
    /// tab switch shows the same fold. Inert until granted. A rail off screen
    /// only records it: its reveal repaints. A fold older than the last one
    /// applied (a reordered broadcast) changes nothing. An expand asks for
    /// the peer's preview on a rail on screen; the clicked rail's own echo
    /// changes nothing, so it does not ask twice.
    fn session_fold(&mut self, name: &str, expanded: bool, at_ms: u64) -> Outcome {
        if !self.permission.granted() {
            return Outcome::none();
        }
        let changed = self.sessions.set_expanded(name, expanded, at_ms);
        let mut effects = Vec::new();
        if changed && expanded {
            self.ask_previews(PreviewTrigger::Expand(name), &mut effects);
        }
        Outcome::with_effects(changed && self.paints(), effects)
    }

    /// `sidebar-toggle`: flip this rail between collapsed and expanded. Unlike
    /// the other verbs it acts on EVERY instance, hidden or not and whatever
    /// the client's tab, with no `client_tab` read: collapse is pane-level,
    /// so each tab's pair must flip together for the next tab switch to show
    /// the same width. Within a tab exactly one of the pair is expanded, and
    /// both receive the same broadcast. Inert until granted.
    ///
    /// Only a rail that knows its pair flips: a full rail with a ready mini,
    /// a settled mini. Any other cannot tell which way the session went (its
    /// pane may have been moved already by another client's instance), so it
    /// waits [`LOOK_TICKS`] and looks: by then the pair shows where the toggle
    /// left it, and `pair_changed` follows. A full rail alone in its tab does
    /// nothing, so a layout without the mini never loses its rail.
    fn sidebar_toggle(&mut self) -> Outcome {
        if !self.permission.granted() {
            return Outcome::none();
        }
        // A manifest already asked for is older than this toggle.
        self.session_look = false;
        let mut effects = Vec::new();
        let knows_its_pair = if self.config.mini { self.settled } else { self.sibling.is_some() };
        if knows_its_pair {
            self.set_collapsed(!self.collapsed, &mut effects);
            return self.collapse_outcome(effects);
        }
        if !self.alone {
            self.look_in = LOOK_TICKS;
            self.arm_timer_if_needed(self.last_now_epoch_s, &mut effects);
        }
        Outcome::with_effects(false, effects)
    }

    /// `grant-ready`: a full rail holds the grant, so Zellij has it cached
    /// and answers this mini's request with no prompt. Only a mini that has
    /// not asked yet acts (see `load`): it arms its wait ([`grant_wait_ms`])
    /// and the fire asks (`timer`), or on `grant-ready-now` (`now`) it asks at
    /// once. A mini already waiting keeps its slot. Any other instance ignores it.
    fn grant_ready(&mut self, now: bool) -> Outcome {
        if !self.config.mini || self.permission != PermissionState::Unprompted || self.grant_wait {
            return Outcome::none();
        }
        let wait_ms =
            if now { client_offset_ms(self.client_id) } else { grant_wait_ms(self.plugin_id, self.client_id) };
        let mut effects = Vec::new();
        self.ask_after(wait_ms, &mut effects);
        if self.permission.is_requesting() {
            self.arm_timer_if_needed(self.last_now_epoch_s, &mut effects);
        }
        Outcome::with_effects(false, effects)
    }

    /// Ask Zellij for the grant now. The retry clock starts again
    /// ([`PERMISSION_RETRY_TICKS`]).
    fn ask(&mut self, effects: &mut Vec<Effect>) {
        self.permission = PermissionState::Requesting;
        self.requesting_ticks = 0;
        effects.push(Effect::RequestPermission);
    }

    /// Ask after a grant wait of `wait_ms`. With no wait, or with a chain fire
    /// in flight (a wait's fire could not be told from it), ask now.
    fn ask_after(&mut self, wait_ms: u64, effects: &mut Vec<Effect>) {
        if wait_ms == 0 || !self.timer_chain.idle() {
            self.ask(effects);
        } else {
            self.grant_wait = true;
            effects.push(Effect::ArmGrantWait(wait_ms));
        }
    }

    /// A granted full rail tells the minis once that the grant is cached,
    /// from whichever comes last of its grant and a manifest with another
    /// rail in its tab: Zellij can deliver a manifest before the grant's own
    /// event, and a quiet tab may send no other.
    ///
    /// `now` when every other tab shows its ready mini and this tab's is not
    /// ready: a tab opened in a session at rest, where only its mini asks and
    /// no burst of grants is being written, so it need not wait its slot. At
    /// startup the other minis are not ready; on attach this tab's is.
    fn send_grant_ready(&mut self, effects: &mut Vec<Effect>) {
        if !self.config.mini && self.permission.granted() && self.rail_in_tab && !self.grant_ready_sent {
            self.grant_ready_sent = true;
            effects.push(Effect::BroadcastGrantReady { now: self.peers_ready && self.sibling.is_none() });
        }
    }

    /// A manifest's word on this rail's pair (see [`Pair`]).
    ///
    /// Each rail follows the other into mini mode only, on the edge: the mini
    /// coming up collapses the full rail, the full rail going away brings the
    /// mini up. Nothing but a toggle leaves mini mode, so the collapse every
    /// new mini instance does at `load` moves no full rail, and a stale
    /// manifest racing a toggle repeats a state and moves nothing either.
    ///
    /// A settled mini that chose to be shown comes back up whenever its full
    /// rail is collapsed: its pane can only have gone down by another
    /// client's new instance, collapsing blind at `load`. That instance's
    /// `settle` would bring it back, but its client may leave first and
    /// leave the tab with no rail (ICH-776). A toggle is no such collapse:
    /// it reaches every instance of the pane before any manifest it causes,
    /// and changes the choice.
    pub(crate) fn pair_changed(&mut self, pair: Pair) -> Outcome {
        let mut effects = Vec::new();
        let was = std::mem::replace(&mut self.sibling, pair.sibling);
        self.alone = pair.alone;
        self.collapsed = pair.collapsed;
        self.hidden |= pair.collapsed;
        if self.config.mini {
            if !self.settled {
                self.settle(pair, &mut effects);
            } else if pair.sibling == Some(true) && (was != pair.sibling || self.chose_shown) {
                self.set_collapsed(false, &mut effects);
            }
            return self.collapse_outcome(effects);
        }
        if pair.sibling == Some(false) && was != pair.sibling {
            self.set_collapsed(true, &mut effects);
        } else if pair.sibling.is_none() && self.collapsed {
            self.set_collapsed(false, &mut effects); // never a tab with no rail
        }
        let mut outcome = if was.is_some() != pair.sibling.is_some() && !self.collapsed {
            // The header's `«` comes or goes: repaint past the rows-diff gate.
            let change = RadarChange { render: true, force_render: true, ..RadarChange::default() };
            self.project(effects, change, self.last_now_epoch_s)
        } else {
            self.collapse_outcome(effects)
        };
        // Whether or not the mini looks ready: another client's instance may
        // have named the pane, while this client's mini instance still waits.
        self.rail_in_tab |= !pair.alone;
        self.peers_ready = pair.peers_ready;
        // A mini pane opened again has a new id, and an instance that never
        // asked: tell it too. A reloaded mini keeps its id and is not seen.
        if let Some(id) = pair.other_rail {
            if self.other_rail.is_some_and(|seen| seen != id) {
                self.grant_ready_sent = false;
            }
            self.other_rail = Some(id);
        }
        self.send_grant_ready(&mut outcome.effects);
        outcome
    }

    /// A mini takes its place from its first manifest, once: shown while its
    /// full rail is collapsed, or in a tab opened while the session shows its
    /// minis. The expand goes out whatever the manifest says of this pane:
    /// `load` collapsed it blind, and the manifest may be older than that.
    /// Naming the pane is what tells the full rail this mini is ready.
    fn settle(&mut self, pair: Pair, effects: &mut Vec<Effect>) {
        self.settled = true;
        let shown = pair.sibling == Some(true) || (!pair.named && pair.peer_mini_shown);
        self.chose_shown = shown;
        self.collapsed = !shown;
        self.hidden |= !shown;
        if shown {
            effects.push(Effect::SetCollapsed(false));
        }
        if !pair.named {
            effects.push(Effect::NameMiniPane);
        }
    }

    /// The session's manifest, asked for once (`Effect::WatchSession`): how a
    /// rail whose tab is in the background learns its pair. One that nobody
    /// is waiting for any more is older than what the rail did since, and is
    /// dropped: no later one would correct it.
    pub(crate) fn session_pair_changed(&mut self, pair: Pair) -> Outcome {
        if !std::mem::take(&mut self.session_look) {
            return Outcome::none();
        }
        self.pair_changed(pair)
    }

    fn watch_session(&mut self, effects: &mut Vec<Effect>) {
        self.session_look = true;
        effects.push(Effect::WatchSession { selectable: self.desired_selectable() });
    }

    /// Record and emit a collapse change; `false` when already in that state.
    /// Collapsing also marks the rail hidden: Zellij never sends a collapsed
    /// pane `Visible(false)` when its tab leaves the screen, so a rail that is
    /// later expanded in a background tab would otherwise act and paint with a
    /// frozen view. `Visible(true)` or the next manifest clears it once shown.
    fn set_collapsed(&mut self, collapsed: bool, effects: &mut Vec<Effect>) -> bool {
        self.chose_shown = !collapsed;
        if self.collapsed == collapsed {
            return false;
        }
        self.collapsed = collapsed;
        self.hidden |= collapsed;
        effects.push(Effect::SetCollapsed(collapsed));
        true
    }

    /// The outcome of a collapse change: an expanded rail repaints at once,
    /// forced past the rows-diff gate (the frames it skipped while collapsed
    /// were never drawn), and re-arms its cadence for the spinner.
    fn collapse_outcome(&mut self, effects: Vec<Effect>) -> Outcome {
        if self.collapsed || effects.is_empty() {
            return Outcome::with_effects(false, effects);
        }
        let change = RadarChange { render: true, force_render: true, ..RadarChange::default() };
        self.project(effects, change, self.last_now_epoch_s)
    }

    /// Whether this instance's client has this rail's tab active (see `control`).
    /// The rail's tab is where the latest manifest put it, not the naming
    /// owner, which never moves: a rail moved to another tab follows it.
    fn on_clients_tab(&self) -> bool {
        match self.client_tab.and_then(|read| read()) {
            Some(active) => self.own_tab_position.and_then(|p| self.radar.tab_id_at(p)) == Some(TabId::new(active)),
            None => true,
        }
    }

    /// Parse a `cmd.v1` payload and dispatch it. Unknown verbs are a no-op.
    pub(crate) fn control_pipe(&mut self, payload: &str) -> Outcome {
        match crate::control::parse(payload) {
            Some(verb) => self.control(verb),
            None => Outcome::none(),
        }
    }

    /// `Event::InputReceived`: Zellij attributed an action to this
    /// instance's client: a key, a mouse action, a plugin command routed as
    /// an action, or a CLI action while this client was the last to press a
    /// key. It goes to that
    /// client's instances only, before Zellij routes the action, so a
    /// keybind's `InputReceived` reaches each instance ahead of its pipe.
    pub(crate) fn input_received(&mut self, now_ms: u64) {
        self.input_at_ms = Some(now_ms);
    }

    /// A `cmd.v1` payload from a keybind (`PipeSource::Keybind`). Zellij
    /// delivers it to every client's instances and names no client, so only
    /// an instance whose own client sent input within
    /// [`KEYBIND_INPUT_WINDOW_MS`] runs it; the others leave their client
    /// where it is. The mark is consumed either way; a mark newer than
    /// `now_ms` (the clock stepped back) does not count.
    /// ponytail: another client that acted inside the window acts too; exact match is ICH-477 (design.md §5).
    pub(crate) fn keybind_control_pipe(&mut self, payload: &str, now_ms: u64) -> Outcome {
        let pressed_here = self
            .input_at_ms
            .take()
            .is_some_and(|at| now_ms.checked_sub(at).is_some_and(|age| age <= KEYBIND_INPUT_WINDOW_MS));
        // `sidebar-toggle` is session-wide: every client's instances must flip.
        if !pressed_here && crate::control::parse(payload) != Some(Verb::SidebarToggle) {
            return Outcome::none();
        }
        self.control_pipe(payload)
    }

    /// Test-only: a `ModeUpdate` reduced to its session name — what most
    /// tests drive, with no input mode in play.
    #[cfg(test)]
    pub(crate) fn session_name_changed(&mut self, name: Option<String>) -> Outcome {
        self.learn_session_name(name, RadarChange::default())
    }

    /// `Event::ModeUpdate`: the session name (`learn_session_name`) and the
    /// current input mode, in one pass. A new mode requests a repaint only
    /// while `show_mode` is on, and the render gate drops even that when the
    /// label on screen already matches (the shown mode is in the render key),
    /// so with the option off, or on a repeat, a mode change costs nothing.
    ///
    /// `palette` is `ModeInfo.style.colors`. It replaces both the status hues
    /// and the theme surface source; a change in either repaints.
    pub(crate) fn mode_changed(
        &mut self,
        name: Option<String>,
        mode: crate::mode::Mode,
        palette: theme::ThemePalette,
    ) -> Outcome {
        let moved = self.mode.replace(mode) != Some(mode);
        let hues = palette.hues();
        let rehued = *self.hues != hues;
        if rehued {
            self.hues = std::rc::Rc::new(hues);
        }
        self.palette_theme = palette.surfaces();
        let recolored = self.resolve_theme();
        let change =
            RadarChange { render: (moved && self.config.show_mode) || recolored || rehued, ..RadarChange::default() };
        self.learn_session_name(name, change)
    }

    /// Recompute [`theme`](Self::theme) from its sources: the Zellij theme
    /// palette wins, then pane-reported colors (issue #85: Zellij leaves them
    /// `null` unless a program sends OSC 10/11), then the neutral fallback.
    /// Returns whether the colors changed.
    fn resolve_theme(&mut self) -> bool {
        let next = self.palette_theme.clone().or_else(|| self.pane_theme.clone()).unwrap_or_default();
        let moved = next != self.theme;
        self.theme = next;
        moved
    }

    /// The mode the footer draws: the latest one, only while `show_mode` is
    /// on. The render key and `RenderOpts` both read it, so a mode change
    /// with the option off never differs from what is on screen.
    fn shown_mode(&self) -> Option<crate::mode::Mode> {
        self.mode.filter(|_| self.config.show_mode)
    }

    /// Learn (or relearn) this session's own name — the push-style source
    /// that replaced `SessionUpdate` (see `docs/design.md`, "Why not
    /// SessionUpdate"): `Event::ModeUpdate`'s
    /// `ModeInfo.session_name`. `None` is a no-op unless `change` asks for a
    /// repaint (a shown mode moved): Zellij can in principle fire
    /// `ModeUpdate` before the session has a name, and there is nothing to
    /// learn from that — re-projecting on every such event would waste a
    /// `project()` pass for nothing new to report. A `Some`
    /// always re-projects, even a repeat of the already-known name:
    /// `ModeUpdate` fires on far more than name changes (any mode/keybind/
    /// pane-group change too), and letting `project`'s own idempotent
    /// content-compare (`Sessions::set_own`'s badge diff) absorb the repeats is simpler, and no less correct, than
    /// hand-rolling an equality check here.
    fn learn_session_name(&mut self, name: Option<String>, change: RadarChange) -> Outcome {
        let Some(name) = name else {
            // Nameless: nothing to learn, but a shown mode may still repaint.
            return if change.render { self.project(vec![], change, self.last_now_epoch_s) } else { Outcome::none() };
        };
        // A rename's draft erased to nothing names no session: the snapshot
        // fills the name until the next keystroke, as before ICH-777.
        self.session_name_confirmed = !name.is_empty();
        if name != self.own_session_name {
            // The name is the own row's identity, which no radar mutation
            // tracks — drop the cached generation so `project` re-derives it
            // even though `radar.generation()` hasn't moved.
            self.summary_gen = None;
        }
        self.own_session_name = name;
        self.project(vec![], change, self.last_now_epoch_s)
    }

    /// `Event::Visible`: Zellij's word on whether this instance's tab is on
    /// some client's screen. See the `hidden` field for what a hidden rail
    /// skips. A reveal repaints once, force-rendered: the rows-diff gate
    /// would otherwise veto it (the key may equal what was drawn before the
    /// tab went dark, while the frames in between were never painted).
    pub(crate) fn visibility_changed(&mut self, visible: bool) -> Outcome {
        let was_hidden = std::mem::replace(&mut self.hidden, !visible);
        if !(was_hidden && visible) {
            return Outcome::none(); // going dark, or already in that state
        }
        let change = RadarChange { render: true, force_render: true, ..RadarChange::default() };
        let mut effects = Vec::new();
        self.ask_previews(PreviewTrigger::Reveal, &mut effects);
        self.project(effects, change, self.last_now_epoch_s)
    }

    /// Test-only: a `GlobalAttentionUpdate` that names no current session,
    /// what most tests drive.
    #[cfg(test)]
    pub(crate) fn global_attention_changed(&mut self, peers: Vec<SessionSummary>) -> Outcome {
        self.global_attention_with_current(String::new(), peers)
    }

    /// `GlobalAttentionUpdate`: every other session on this Zellij server,
    /// already converted to the badge's `SessionSummary` shape. Asks again
    /// for an expanded peer whose cached preview these items contradict.
    ///
    /// `current` is the session's own name (`GlobalAttention.current_session`).
    /// It stands in for the name until a `ModeUpdate` gives one
    /// (`session_name_confirmed`): an instance without the grant missed that
    /// first `ModeUpdate`, and the next comes only with a mode or tab change.
    /// Each snapshot replaces the name it stands in for, since the one a late
    /// grant replays can predate a rename (ICH-777). `ModeUpdate` stays the
    /// authority: it carries a rename's draft and a rename at once, while
    /// this name lags a rename by up to a peer scan.
    pub(crate) fn global_attention_with_current(&mut self, current: String, peers: Vec<SessionSummary>) -> Outcome {
        let mut renamed = false;
        if !current.is_empty() && !self.session_name_confirmed && current != self.own_session_name {
            self.own_session_name = current;
            // Own row first: `update_global` and the preview requests below
            // must already treat a peer that took the old name as a peer.
            self.summary_gen = Some(self.radar.generation());
            renamed = self.sessions.set_own(self.own_counts());
        }
        self.sessions.set_show_trees(self.peer_trees());
        let change = RadarChange { render: self.sessions.update_global(peers) | renamed, ..RadarChange::default() };
        let mut effects = Vec::new();
        self.ask_previews(PreviewTrigger::Push, &mut effects);
        self.project(effects, change, self.last_now_epoch_s)
    }

    /// `SessionPreview`: peer `name`'s tabs in Zellij's order, or `None`
    /// when Zellij could not get them. Repaints when the tree changed, and
    /// asks once more when a push overtook the answer and still disagrees.
    pub(crate) fn session_preview(&mut self, name: &str, tabs: Option<Vec<PreviewTab>>) -> Outcome {
        let changed = self.sessions.preview_arrived(name, tabs, crate::clock::now_ms());
        let mut effects = Vec::new();
        self.ask_previews(PreviewTrigger::Recheck, &mut effects);
        Outcome::with_effects(changed && self.paints(), effects)
    }

    /// The own badge row's counts, derived from the same rows the rail
    /// renders (`radar.rows`) — never a separately-tracked count that could
    /// drift from what's on screen. `attention_tab_position` is the first
    /// (lowest-position) row that `needs_you()`, matching the position
    /// `Sessions`/`BadgeEntry` expect for a same-repo jump-on-arrival. Counts
    /// only (empty `tabs`): the current session's own tree is never rendered.
    fn own_counts(&self) -> SessionSummary {
        let (running, attention, attention_tab_position) = summary_counts(&self.radar.rows(self.tick));
        SessionSummary {
            session_name: self.own_session_name.clone(),
            running,
            attention,
            attention_tab_position,
            ..SessionSummary::default()
        }
    }

    pub(crate) fn permission_result(&mut self, granted: bool) -> Outcome {
        self.record_permission_result(granted);
        let mut effects = Vec::new();
        // The prompt just resolved, so the rail may go passive — IF a
        // terminal neighbor is known (`desired_selectable`); a rail-only tab
        // keeps it reachable.
        self.sync_selectable(&mut effects);
        // No manifest found this rail's pane, so its tab is in the background
        // and none will: look at the session once, for its pair. An ungranted
        // mini (its prompt answered nowhere) never settles, so it never gets
        // a full rail to collapse in its favour.
        if granted && self.own_tab_position.is_none() {
            self.watch_session(&mut effects);
        }
        // A placed rail's first manifest asked before it could: ask now.
        if granted {
            self.ask_previews(PreviewTrigger::Reveal, &mut effects);
            effects.push(Effect::ReplayGlobalAttention);
        }
        self.send_grant_ready(&mut effects);
        Outcome::with_effects(true, effects)
    }

    pub(crate) fn cwd_changed(&mut self, pane_id: u32, path: String) -> Outcome {
        let change = self.radar.cwd_changed(pane_id, path, self.config.naming);
        self.project(vec![], change, crate::clock::now_epoch_s())
    }

    /// A `ResolveRepo` read came back: `url` is the remote URL on success.
    pub(crate) fn repo_resolved(&mut self, cwd: String, url: Option<&str>) -> Outcome {
        let name = url.and_then(crate::tab_namer::repo_from_remote);
        let change = self.radar.repo_resolved(cwd, name, self.config.naming);
        self.project(vec![], change, crate::clock::now_epoch_s())
    }

    /// `PaneAttentionChanged` — see `RadarState::attention_changed`.
    pub(crate) fn attention_changed(&mut self, pane_id: u32, attention: crate::attention::PaneAttention) -> Outcome {
        let render = self.radar.attention_changed(pane_id, attention, self.tick);
        self.project(vec![], RadarChange { render, ..RadarChange::default() }, crate::clock::now_epoch_s())
    }

    pub(crate) fn config_pipe(&mut self, raw: &str) -> Outcome {
        let Some(kv) = crate::config::overrides_from_json(raw) else {
            return Outcome::none();
        };
        self.config.apply_overrides(&kv);
        // Display-only now (peers always publish trees): just re-derive the
        // badge; `force_render` below repaints.
        let trees = self.sessions.set_show_trees(self.peer_trees());
        // Peers this change just expanded ask like a reveal of them.
        let mut effects = Vec::new();
        if self.sessions.set_autocompact(self.config.autocompact) | trees {
            self.ask_previews(PreviewTrigger::Reveal, &mut effects);
        }
        let renames = self.radar.recompute_renames(self.config.naming);
        let change = RadarChange {
            render: true,
            renames,
            // A config override (density, glyphs, header…) redraws identical
            // rows differently — bypass the rows-diff render gate.
            force_render: true,
            ..RadarChange::default()
        };
        self.project(effects, change, crate::clock::now_epoch_s())
    }

    /// The content-derived inputs a `render()` at this instant would draw
    /// from — everything except geometry and the wall-clock animation frame.
    /// `rows()` is memoized on the radar generation, so
    /// consulting this per event costs a compare, not a rollup.
    fn current_render_key(&self) -> RenderKey {
        (self.radar.rows(self.tick), self.sessions.badge(), self.theme.clone(), self.hues.clone(), self.shown_mode())
    }

    /// The `RenderOpts` a paint at `width`×`height` would use right now — the
    /// single derivation shared by [`render`](Self::render) and the test-only
    /// [`natural_height`](Self::natural_height), so the two can never disagree
    /// on which config/theme/clock inputs a frame is built from.
    fn render_opts(&self, width: usize, height: usize) -> render::RenderOpts {
        render::RenderOpts {
            width: width.max(1),
            height,
            now_tick: self.tick,
            now_frame: self.frame,
            eased_frame: self.eased_frame(),
            glyphs: self.config.glyphs,
            header: self.config.header,
            density: self.config.density,
            theme: self.theme.clone(),
            hues: self.hues.clone(),
            now_epoch_s: crate::clock::now_epoch_s(),
            jump_hint: self.config.jump_hint.shows(),
            badge: self.sessions.badge(),
            task_lines: self.config.task_lines,
            session_tree: self.config.session_tree,
            tab_separator: self.config.tab_separator,
            mode: self.shown_mode(),
            mini: self.config.mini,
            sidebar_toggle: !self.config.mini && self.sibling.is_some(),
        }
    }

    /// The spinner frame of an eased row, or `None` for the tick-paced blink.
    /// Read off the seconds clock (`tick` plus the frame fires' share of the
    /// second under way), not off `frame`, whose pace is whichever cadence is
    /// armed: the row makes its `eased_fps` steps a second whether it has the
    /// timer to itself or a faster row drives it, and also when the one rate
    /// does not divide the other. The slack keeps a fire that lands a hair
    /// early on its own step, and the last step below the next tick's first.
    /// At `spinner_fps` an eased row is no slower than any other, so it
    /// shares their clock and shows their glyph.
    fn eased_frame(&self) -> Option<u64> {
        let fps = self.config.eased_fps()?;
        Some(if fps == self.config.spinner_fps {
            self.frame
        } else {
            self.tick * u64::from(fps) + ((self.subtick_elapsed_s + SUBTICK_SLACK_S) * f64::from(fps)) as u64
        })
    }

    /// The configured border, or none below [`MIN_BORDERED_COLS`].
    fn border(&self, cols: usize) -> Border {
        if cols >= MIN_BORDERED_COLS {
            self.config.border
        } else {
            Border::None
        }
    }

    pub(crate) fn render(&mut self, rows: usize, cols: usize) -> String {
        self.last_render_height = rows;
        let tabrows = self.build_rows();
        let border = self.border(cols);
        let opts = self.render_opts(content_cols(cols, border), rows);
        // Stamp the render gate's baseline from the very values this pass
        // draws — the key IS what's on screen, by construction (`project`
        // compares `current_render_key` against it).
        self.last_render_key =
            Some((tabrows.clone(), opts.badge.clone(), self.theme.clone(), opts.hues.clone(), opts.mode));
        let (rail, painted) = if self.shows_needs_permission() {
            (render::needs_permission(&opts), false)
        } else if !self.permission.granted() {
            (render::awaiting_permission(&opts), false)
        } else if tabrows.is_empty() && !opts.shows_peer_tree() {
            (render::onboarding(&opts), false)
        } else {
            (render::render_rail(&tabrows, &opts), opts.density == Density::Cards && !opts.mini)
        };
        let rail = rail.with_border(border, &opts, painted);
        let ansi = rail.ansi.clone();
        self.last_rendered = rail;
        ansi
    }

    /// Whether the rail asks the user to act on the grant: at once on a
    /// denial, and for a request in flight only once its first repeat
    /// (`PERMISSION_RETRY_TICKS`) is still unanswered a live tick later. The
    /// repeat's own tick is too early: Zellij answers it from its cache in a
    /// moment. Later repeats keep the warning (`ask` restarts
    /// `requesting_ticks`). A grant Zellij answers from its cache lands before
    /// any of this, so an attach or a session switch shows no warning
    /// (ICH-670). A mini that has not asked yet (`Unprompted`) has nothing to
    /// answer and never warns.
    fn shows_needs_permission(&self) -> bool {
        let repeat_unanswered =
            self.permission_retries > 1 || (self.permission_retries == 1 && self.requesting_ticks > 0);
        self.permission.denied() || (self.permission.is_requesting() && repeat_unanswered)
    }

    /// Test-only: this session's natural content height at `cols` — enough to
    /// show every row with no overflow folding and no bottom-region padding
    /// (spec §9). Click-mapping tests want a "big enough, no overflow" height
    /// without hard-coding one; passing a merely-large sentinel (the old
    /// `usize::MAX / 2` convention) now lands in the bottom region's
    /// unbounded-filler branch, so this asks `render::body_line_count` for the
    /// real number instead.
    #[cfg(test)]
    pub(crate) fn natural_height(&self, cols: usize) -> usize {
        let tabrows = self.build_rows();
        let opts = self.render_opts(content_cols(cols, self.border(cols)), usize::MAX / 2);
        render::body_line_count(&tabrows, &opts)
    }

    /// Test-only: force the in-flight `Requesting` state without a `load`.
    #[cfg(test)]
    pub(crate) fn record_permission_request_started(&mut self) {
        self.permission = PermissionState::Requesting;
    }

    pub(crate) fn record_permission_result(&mut self, granted: bool) {
        self.permission = PermissionState::Resolved { granted };
    }

    #[cfg(test)]
    pub(crate) fn target_at_line(&self, line: isize) -> Option<(usize, Option<u32>)> {
        let t = self.last_rendered.target_at_line(line)?;
        Some((t.tab_position, t.pane_id))
    }

    #[cfg(test)]
    pub(crate) fn tab_position_at_line(&self, line: isize) -> Option<usize> {
        self.target_at_line(line).map(|(pos, _)| pos)
    }

    /// Spec §10 cadence function. Fast (1s) while anything tick-windowed is
    /// live; Slow (60s) while wait or task-age tags are still changing; None — the
    /// battery property's full-disarm state — otherwise. A *denied* rail
    /// disarms unconditionally: without
    /// `ReadApplicationState` none of the events that clear domain work ever
    /// arrive, so a stale `Running` would otherwise
    /// pin Fast ticks and repaints forever behind a static needs-permission
    /// face.
    /// `now_epoch_s` is the event's single clock capture, so one event never
    /// sees two different "now"s.
    fn desired_cadence(&self, now_epoch_s: u64) -> Option<Cadence> {
        // A mini's `grant-ready` wait is a timer the chain does not count:
        // while it is out, no arm, so its fire is the only one (`timer`).
        if self.permission.denied() || self.grant_wait {
            return None;
        }
        if self.permission.is_requesting()
            || self.timer_should_continue()
            // A look is due in a tick or two (`look_in`).
            || self.look_in > 0
            // A pending cross-session cycle selection needs the idle-commit
            // in `timer` to fire promptly, not wait out a Slow (or fully
            // disarmed) chain.
            || self.sessions.wants_fast_cadence()
        {
            Some(self.fast_cadence())
        } else if self.radar.pending_wait_unsaturated(now_epoch_s)
            // Task ages show only as `┊` task lines, which a mini never draws.
            || (!self.config.mini
                && self.config.task_lines == config::TaskLines::Lines
                && self.radar.running_task_unsaturated(now_epoch_s))
        {
            // Slow ticks advance the minute-granular `· Nm` tags of pending
            // rows and running tasks — they freeze at 1h+ saturation, which
            // is what lets the timer disarm fully.
            Some(Cadence::Slow)
        } else {
            None
        }
    }

    /// The fast cadence to arm: `Frame` at the [`spinner_rate`](Self::spinner_rate)
    /// when sub-second spinner frames would actually show — a rate above 1,
    /// this rail on screen (a hidden rail paints nothing, so it stays on the
    /// plain 1 Hz tick its grace clocks need), and granted (the
    /// needs-permission face has no spinner) — else plain `Fast`.
    fn fast_cadence(&self) -> Cadence {
        match self.spinner_rate() {
            Some(fps) if fps > 1 && self.paints() && self.permission.granted() => Cadence::Frame(fps),
            _ => Cadence::Fast,
        }
    }

    /// Frames per second of the fastest spinner on this rail: `spinner_fps`
    /// with one at full speed, `min_spinner_fps` with eased ones alone.
    /// `None` with nothing that moves between ticks: no spinner, or eased
    /// ones on the tick-paced blink. A local row counts even when the height
    /// cut dropped it, as in `timer_should_continue`.
    fn spinner_rate(&self) -> Option<u32> {
        if self.full_speed_spinner() {
            Some(self.config.spinner_fps)
        } else if self.radar.needs_fast_ticks() || self.peer_spin() == PeerSpin::Eased {
            self.config.eased_fps()
        } else {
            None
        }
    }

    /// Something spins at full speed: a local spinner not yet eased, or a
    /// peer's on screen.
    fn full_speed_spinner(&self) -> bool {
        self.radar.has_full_speed_spinner(self.tick) || self.peer_spin() == PeerSpin::Full
    }

    /// How the lines on screen animate for peers (tree lines, and the header
    /// rule a peer's agent beats): what the last paint drew
    /// (`RenderedRail::peer_spin`), so a tree line the height cut dropped or a
    /// fold hid adds nothing, and neither does the rule Cards does not draw;
    /// `session_tree` off reads `Still`. So does a rail
    /// that does not paint, or that no manifest has placed on a screen yet
    /// (`placed`): its last paint reached no one.
    fn peer_spin(&self) -> PeerSpin {
        if self.paints() && self.placed {
            self.last_rendered.peer_spin()
        } else {
            PeerSpin::Still
        }
    }

    /// Arm the timer for what [`render`](Self::render) just drew. Only the
    /// paint knows whether a peer's spinner is on screen, and it comes after
    /// the event's `project` pass chose the cadence: a peer line that starts
    /// to spin arms here. A no-op while the chain is already armed
    /// (`TimerChain::arm`).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // production caller: the wasm glue's `render`
    pub(crate) fn arm_after_render(&mut self) -> Vec<Effect> {
        let mut effects = Vec::new();
        self.arm_timer_if_needed(self.last_now_epoch_s, &mut effects);
        effects
    }

    /// Arm (or re-arm) the one-shot timer at `desired_cadence()` — a thin
    /// bridge from [`TimerChain::arm`]'s decision to the effect vec, so the
    /// "arm returned ⇒ SetTimeout emitted" pairing has exactly one home.
    fn arm_timer_if_needed(&mut self, now_epoch_s: u64, effects: &mut Vec<Effect>) {
        if let Some(cadence) = self.timer_chain.arm(self.desired_cadence(now_epoch_s)) {
            effects.push(Effect::SetTimeout(cadence));
        }
    }

    /// Whether the one-shot timer should (re-)arm for *domain* reasons — the
    /// "tick only while there's something to do" rule that keeps an idle rail from
    /// waking every second. Three triggers:
    ///
    /// - **animating work** — a `Running` agent/command whose glyph spins each
    ///   tick (`RadarState::needs_fast_ticks`);
    /// - **an active ping flash** (`RadarState::has_active_flash`) — the
    ///   flip-to-pending glance-catcher is a two-tick visual, not a card fact,
    ///   so nothing else here would otherwise keep the timer awake for it;
    /// - **a peer's spinner or header heartbeat on screen**
    ///   ([`peer_spin`](Self::peer_spin)) — a peer's work is no state of this
    ///   session, so it ticks only for the lines the rail drew.
    fn timer_should_continue(&self) -> bool {
        self.radar.needs_fast_ticks() || self.radar.has_active_flash(self.tick) || self.peer_spin() != PeerSpin::Still
    }

    fn effects_from_renames(&self, renames: Vec<TabRename>) -> Vec<Effect> {
        renames.into_iter().map(|TabRename { id, name }| Effect::RenameTab { tab_id: id, name }).collect()
    }

    /// The sole projection from a domain [`RadarChange`] to host [`Effect`]s.
    /// `fx` is a caller-supplied seed so the `timer` handler's session-switch
    /// effects come first, without a post-hoc splice. Canonical order: renames
    /// → cwd → `SetTimeout` (pinned by
    /// `project_emits_effects_in_canonical_order`). This is the only
    /// *domain-change* path that arms the timer
    /// (`load` arms it separately).
    /// `TimerChain::arm` self-guards on the armed cadence and on whether
    /// there's anything to arm for, so calling it unconditionally here is a
    /// no-op wherever a handler has no pending work to arm for.
    ///
    /// Every domain-change entry point funnels through here with its
    /// `now_epoch_s`, which this stores (`last_now_epoch_s`) for the call
    /// paths that have no epoch of their own — `learn_session_name`,
    /// `global_attention_changed`.
    ///
    /// Also feeds `Sessions::set_own` — the single path for own counts into
    /// the OWN badge row (nothing else calls it), once the name is known.
    /// `Sessions::set_own` does its own badge-derived content-compare and
    /// reports whether the badge actually changed, so calling it every pass
    /// the radar generation moved is what keeps the own row live as
    /// running/attention move.
    fn project(&mut self, mut fx: Vec<Effect>, c: RadarChange, now_epoch_s: u64) -> Outcome {
        self.last_now_epoch_s = now_epoch_s;
        fx.extend(self.effects_from_renames(c.renames));
        let mut render = c.render;
        // The own badge counts are a pure function of radar state (plus the
        // session name, handled in `learn_session_name`), so re-derive them
        // only when the radar generation moved — the derive is a full
        // `rows()` pass, which every broadcast in an 8-tab session used to
        // pay twice.
        if !self.own_session_name.is_empty() && self.summary_gen != Some(self.radar.generation()) {
            self.summary_gen = Some(self.radar.generation());
            render |= self.sessions.set_own(self.own_counts());
        }
        // Rows-diff render gate: Zellij delivers every
        // `PaneAttentionChanged` to every tab's instance, and most deliveries
        // change nothing this instance would DRAW differently. When the
        // content-derived render inputs match what the last `render()`
        // actually drew (`last_render_key`), drop the repaint request.
        // `force_render` bypasses — tick-driven frames and config overrides
        // change the drawing without changing the key's content. Gate only
        // ever downgrades a requested render; it never invents one.
        if render && !c.force_render {
            if let Some(last) = &self.last_render_key {
                if *last == self.current_render_key() {
                    render = false;
                }
            }
        }
        // Visibility gate, after the rows-diff gate and above `force_render`:
        // a hidden tab's rail paints nothing, ticks included — the paint is
        // the bulk of a tick's interpreter cost and no one can see it.
        // `visibility_changed(true)` repaints on reveal.
        if !self.paints() {
            render = false;
            // What the last paint drew is off screen. The next paint says
            // anew whether a peer's spinner shows (`arm_after_render`), so a
            // reveal never arms for one that stopped while the rail was dark.
            self.last_rendered.clear_peer_spin();
        }
        if !c.cwd_bootstrap.is_empty() {
            fx.push(Effect::ResolveCwd { pane_ids: c.cwd_bootstrap });
        }
        fx.extend(self.radar.take_repo_lookups().into_iter().map(|cwd| Effect::ResolveRepo { cwd }));
        self.arm_timer_if_needed(now_epoch_s, &mut fx);
        Outcome::with_effects(render, fx)
    }
}

#[cfg(test)]
mod tests;
