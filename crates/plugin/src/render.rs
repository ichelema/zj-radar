//! Pure renderer: per-tab rows → ANSI string. No zellij-tile dependency.
//!
//! Reading order — the file is five stages, top to bottom:
//! 1. **Primitives** — `Seg` (colored ⇒ RESET-terminated), `LineBg`, `Line`
//!    (the lockstep unit: one text line + its click target + surface class),
//!    and `RenderedRail::from_lines`, the single derive point where ansi,
//!    targets, and footprint all come from one `Vec<Line>`.
//! 2. **Row emission** — `render_row` and the pane line emitters, each
//!    producing `Line`s through `prefixed_line`'s narrow-width guard.
//! 3. **Layout planning** — delegated to `layout.rs` (pure, no ANSI, no
//!    targets): overflow folding, card spacing, per-row line budgets.
//! 4. **Assembly & paint** — body assembly (header, cross-session badge,
//!    cards), `paint_card_line`/`LineBg` tinting.
//! 5. **Bottom region** — footer (rule + tally + hint), filler.

use crate::config::{Border, Density};
use crate::kind::Kind;
use crate::rollup::{ExitOutcome, PaneDisplay, TabRow, MAX_PANE_LINES};
use crate::sessions::{BadgeEntry, SummaryPane, SummaryTab};
pub use crate::status::GlyphSet;
use crate::status::{Role, Status};
use crate::task::{BgTask, BgTasks, TaskState};
use crate::theme::{DerivedColors, Hues, Rgb};
use std::rc::Rc;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

mod layout;
// Layout planning (overflow folding, card spacing, multi-pane expansion) is
// implementation *behind* the rail seam — only `render.rs` drives it. Import it
// privately here rather than re-exporting crate-wide so the planning
// intermediates (`RowMeta`, `plan_layout`, …) can't leak into new callers.
use layout::*;

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";

/// Ticks a Running pane/tab must sit at the SAME `since_tick` before its
/// spinner eases from full speed to a slow two-frame blink, or to
/// `min_spinner_fps` when that is set (see `spin_glyph`). 600 ticks — the
/// tick-driven render clock isn't wall-clock 1:1, but at typical UI tick rates
/// this reads as "on the order of minutes".
/// Honest only because `since_tick` is honest: `NativePane::observation`
/// preserves `last_change_tick` across a same-status manifest — so a
/// long-runner's `since_tick` reflects when the work truly started, not the
/// last time Zellij happened to re-report it.
pub const EASE_AFTER_TICKS: u64 = 600;

/// Columns of the shared tree prefix every child line starts with:
/// spine-or-space (1) + connector `├`/`└` (1) + separating space (1) —
/// exactly what [`child_prefix`] emits. Holding this fixed keeps the glyph
/// aligned across all child lines (see `child_prefix`'s doc). Under the
/// current session's heading of the session tree the cards indent one more
/// column (`render_body`'s `indent`), which every width budget adds on top.
const TREE_PREFIX_COLS: usize = 3;

/// The steady mark for a Running *steady* row (`Kind::is_steady` — a service
/// or a connected remote session) — a dev server is up, an ssh session is
/// connected, neither is progressing, so nothing animates
/// (`docs/activity-model.md` §3: a spinner promises bounded work). The
/// steadiness is also what lets the timer stand down around an all-steady
/// rail (to Slow, or fully disarmed once nothing ages — see
/// `desired_cadence`): identical rows across ticks fall to
/// the render gate, and the cadence predicates count only
/// `TrackedObservation::animating` rows (for a peer's tree, lines that are
/// not `PeerSpin::Still`). A filled square, so it never reads as the session
/// tree's `▸`/`▾` fold button.
const SERVICE_GLYPH: char = '■';

/// The dashed guide at the head of every background-task line — dashed
/// because the work is detached from the agent, where the solid `│├└` tree
/// marks panes.
const TASK_GUIDE: char = '┊';

/// At most this many background-task lines under one pane; past it, the
/// first `MAX_TASK_LINES - 1` render and a `┊ +N more` line closes the list.
const MAX_TASK_LINES: usize = 3;

/// Below this width task lines are dropped for the agent line's `+N` tag:
/// the 5-col prefix + glyph + space leaves too little for a readable label.
const TASK_LINES_MIN_WIDTH: usize = 20;

/// Status glyph for a Running row: steady rows (services, remote sessions)
/// hold [`SERVICE_GLYPH`], jobs spin (easing after a long run — see
/// [`spin_glyph`]). The single owner of the steady/job glyph split, shared by
/// the tab header and the pane lines.
fn running_glyph(kind: Kind, opts: &RenderOpts, since_tick: u64) -> char {
    if kind.is_steady() {
        SERVICE_GLYPH
    } else {
        spin_glyph(opts, since_tick)
    }
}

/// Spinner frame for a Running glyph: full speed normally — one braille
/// frame per `now_frame` step, i.e. `spinner_fps` frames a second; after
/// EASE_AFTER_TICKS a slow two-frame blink (advances every 4th *tick*, so
/// its calm pace ignores the frame rate) — a long-runner signals "still
/// going, nothing new" instead of anxiety. With `min_spinner_fps` set, the
/// same ten frames at that pace instead (`RenderOpts::eased_frame`).
fn spin_glyph(opts: &RenderOpts, since_tick: u64) -> char {
    spin_face(opts, opts.now_tick.saturating_sub(since_tick) > EASE_AFTER_TICKS)
}

/// The two faces behind [`spin_glyph`], for a caller that times the ease on
/// another clock (`peer_face`).
fn spin_face(opts: &RenderOpts, eased: bool) -> char {
    let frame = if eased { opts.eased_frame.unwrap_or((opts.now_tick / 4) % 2) } else { opts.now_frame };
    crate::status::working_spin(frame as usize)
}

/// A colored (optionally bold) text run that terminates its own SGR with RESET.
///
/// Every colored token in the rail is built through `Seg`, so "colored ⇒
/// RESET-terminated" is structural rather than reviewer-enforced —
/// `paint_card_line` re-arms the card background after each RESET, and a run that
/// forgot its RESET would bleed the foreground color across the rest of the band.
/// `Display` emits `{color}{BOLD?}{text}{RESET}`; a run groups *all* text that
/// shares one color (e.g. line 1's glyph+number+name) so the byte stream matches
/// the hand-built `format!`s it replaces.
struct Seg<'a> {
    color: &'a str,
    bold: bool,
    text: std::borrow::Cow<'a, str>,
}

impl<'a> Seg<'a> {
    fn new(color: &'a str, text: impl Into<std::borrow::Cow<'a, str>>) -> Self {
        Self { color, bold: false, text: text.into() }
    }

    fn bold(color: &'a str, text: impl Into<std::borrow::Cow<'a, str>>) -> Self {
        Self { color, bold: true, text: text.into() }
    }
}

impl std::fmt::Display for Seg<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.color)?;
        if self.bold {
            f.write_str(BOLD)?;
        }
        f.write_str(&self.text)?;
        f.write_str(RESET)
    }
}

#[derive(Clone)]
pub struct RenderOpts {
    pub width: usize,
    pub height: usize,
    pub now_tick: u64,
    /// The spinner's animation clock (`PluginRuntime::frame`): advances on
    /// every timer fire, so `spinner_fps` times a second while frames are
    /// armed. Only the full-speed spinner reads it; everything time-shaped
    /// (eased blink, header sweep, run tags) stays on `now_tick`, and an
    /// eased spinner with a rate of its own on `eased_frame`.
    pub now_frame: u64,
    /// The spinner frame of a row past [`EASE_AFTER_TICKS`]
    /// (`PluginRuntime::eased_frame`), or `None` for the tick-paced blink:
    /// `min_spinner_fps` is not set.
    pub eased_frame: Option<u64>,
    pub glyphs: GlyphSet,
    /// Whether to render the " RADAR" identity header block.
    pub header: bool,
    /// Vertical density between tabs.
    pub density: Density,
    /// Theme-derived colors for card surfaces and readable dim text (sources
    /// and precedence: `theme.rs`). Defaults to a neutral-dark fallback.
    pub theme: DerivedColors,
    /// The status hues, one SGR per `Role`: the Zellij theme's colors, or
    /// ANSI-16 before the first `ModeUpdate` (`Hues::default`). Every
    /// role-colored token reads them here, never `Role::ansi` directly. An
    /// `Rc` because the runtime builds `RenderOpts` every frame.
    pub hues: Rc<Hues>,
    /// Wall-clock epoch seconds "now", for the wait and task-run tags
    /// (`minute_tag`). Distinct from `now_tick` (the per-instance
    /// seconds clock) and `now_frame` (the spinner's animation clock) — ages
    /// are wall-clock, not tick-relative.
    pub now_epoch_s: u64,
    /// Whether the footer may advertise the `alt-[n] jump` chord. Zellij owns
    /// keybinds, not the plugin, so this is config-driven honesty — and
    /// strictly opt-in: NO in-tree config sets it.
    /// Even the `run`-owned config, which bakes the Alt-1..9 → GoToTab binds,
    /// deliberately omits it (`run.rs` pins that): Alt+digit is commonly
    /// claimed upstream of Zellij (WM hotkeys, macOS Option typing `¡`) and
    /// the rail can't detect interception. Only a config whose environment
    /// truly delivers the chord may claim it; everything else omits the hint
    /// line rather than promising a chord that does nothing.
    pub jump_hint: bool,
    /// The cross-session badge, every session by name with the current one
    /// in its place (`Sessions::badge()`'s contract). Its headings come from
    /// [`render_session_badge`] and, with `session_tree` on, each peer's tab
    /// tree from [`render_peer_children`]; `render_body` places both. Zero
    /// lines whenever `len() <= 1` (only this session, or no other session
    /// reported by Zellij yet), so every caller that never
    /// populates this renders byte-identical to before this field existed.
    pub badge: Vec<BadgeEntry>,
    /// `task_lines` config: full `┊` task lines, only the compact `+N` count,
    /// or nothing.
    pub task_lines: crate::config::TaskLines,
    /// `session_tree` config: expand the badge into a session tree in badge
    /// order — peers sorting before the current session above its heading,
    /// the current heading above its cards, later peers below them, each
    /// peer with its read-only tab/agent tree. Off (the default) keeps the
    /// compact badge block above the cards.
    pub session_tree: bool,
    /// `tab_separator` config: a `tab_rule` line between two tabs of the
    /// local cards and of an expanded peer's tree, paid only from rows no
    /// content needs (`render_body`). Off renders exactly as before the line.
    pub tab_separator: bool,
    /// The Zellij input mode the footer shows flush right on the tally line
    /// (`footer_tally`). `None` draws no label: `show_mode` is off, or no
    /// `ModeUpdate` has arrived yet.
    pub mode: Option<crate::mode::Mode>,
    /// Draw the 4-column mini face (`render_mini`) instead of the full rail.
    pub mini: bool,
    /// Draw the `«` toggle cell in the full rail's header: on only while the
    /// runtime knows a ready mini rail shares this tab, so an old layout
    /// never shows a button that does nothing.
    pub sidebar_toggle: bool,
}

impl RenderOpts {
    /// There is a peer tree to draw: the tree is on and a peer exists. Alone
    /// it justifies a rail (`render_rail`/`onboarding`'s "nothing to show"
    /// gates), since a session with no local tabs can still navigate peers.
    pub(crate) fn shows_peer_tree(&self) -> bool {
        self.session_tree && self.badge.len() > 1
    }
}

/// Presentation for the roll-up's `ExitOutcome` tag. The enum itself lives in
/// `rollup` (pure semantics); these methods encode the glyphs and the
/// width-driven roomy/tight forms, which are the renderer's concern.
impl ExitOutcome {
    /// The roomy form. `Ok` is EMPTY — the line-1 status glyph (green ●) is the
    /// one done signal; a tag would double-mark it. Errors carry the info the
    /// line-1 `✗` can't: the exit code.
    fn full(self) -> String {
        match self {
            ExitOutcome::Ok => String::new(),
            ExitOutcome::Failed(Some(code)) => format!("exit {}", code),
            ExitOutcome::Failed(None) => "✗".to_string(),
        }
    }

    /// Whether this outcome renders a visible tag at all — `Ok`'s tag is
    /// empty by design (the line-1 status glyph is the one done signal), so
    /// only failures do. Lets callers ask "is there a tag?" without building
    /// the `full()` string just to test it for emptiness.
    fn renders_tag(self) -> bool {
        !matches!(self, ExitOutcome::Ok)
    }

    /// The irreducible short form, shown when width is too tight for `full`.
    fn minimal(self) -> &'static str {
        match self {
            ExitOutcome::Ok => "",
            ExitOutcome::Failed(_) => "✗",
        }
    }

    /// The hue the tag reads in: success (green) / error (red).
    fn role(self) -> Role {
        match self {
            ExitOutcome::Ok => Role::Success,
            ExitOutcome::Failed(_) => Role::Error,
        }
    }
}

/// Clamp `s` to `max` columns with a trailing `…`. Borrowed when it already
/// fits — the common case for every label, name, and tag on the rail, and
/// this runs dozens of times per frame.
fn truncate(s: &str, max: usize) -> std::borrow::Cow<'_, str> {
    use std::borrow::Cow;
    if UnicodeWidthStr::width(s) <= max {
        Cow::Borrowed(s)
    } else if max == 0 {
        Cow::Borrowed("")
    } else {
        // Reserve 1 column for '…' (which itself has display width 1).
        let mut kept = cut_to(s, max - 1);
        kept.push('…');
        Cow::Owned(kept)
    }
}

/// `s` cut to `max` columns, with no `…` (the mini's titles are too narrow
/// to spend a column on it; `truncate` adds its own).
fn cut_to(s: &str, max: usize) -> String {
    let mut kept = String::new();
    let mut used = 0usize;
    for c in s.chars() {
        let w = UnicodeWidthChar::width(c).unwrap_or(0);
        if used + w > max {
            break;
        }
        kept.push(c);
        used += w;
    }
    // A cut mid-cluster can strand a trailing zero-width joiner, which would
    // try to fuse with what follows ('…', a glyph) into mojibake. Drop
    // trailing ZWJs. (Combining marks on the last kept base char are
    // harmless and left in place.)
    while kept.ends_with('\u{200d}') {
        kept.pop();
    }
    kept
}

/// A click target. `session: None` (the vast majority — tabs and panes in
/// THIS session) behaves exactly as before this field existed: `pane_id`
/// present ⇒ `ShowPane`, else `SwitchTab { position: tab_position }` (see
/// `mouse_click`). `session: Some(name)` marks a cross-session badge line
/// (peer, never the current session — see `render_session_badge`) and routes
/// to `Effect::SwitchSession` instead; its `tab_position` is then read
/// through `session_tab_position`, not directly, because a session target
/// needs to carry "no attention tab" (`Option::None`) losslessly through a
/// field that stays a plain `usize` for every other target — see that
/// method's doc. `session: Option<String>` (owned: a peer's name, read off
/// its `SessionSummary`, isn't a value this module can borrow from) is why
/// the struct can no longer derive `Copy`; every call site that used to rely
/// on implicit-copy semantics now clones explicitly at its last use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RailTarget {
    pub tab_position: usize,
    pub pane_id: Option<u32>,
    pub session: Option<String>,
}

/// The one action a glyph hotspot performs. Kept on [`Line`] rather than
/// reconstructed from its target: a navigation target is deliberately broader
/// than the small set of physical cells that are actionable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HotspotAction {
    Acknowledge {
        target: RailTarget,
    },
    /// Switch every rail of the session between full and mini: the full
    /// rail's header `«` and the mini rail's top `»`.
    ToggleSidebar,
    /// Fold or unfold one session's entry with `session_tree` on: the `▸`/`▾`
    /// at the start of its heading. `expand` is the state the click sets.
    ToggleSession {
        name: String,
        expand: bool,
    },
}

impl HotspotAction {
    fn glyph(&self) -> &'static str {
        match self {
            Self::Acknowledge { .. } => "✓",
            // `«` (full) and `»` (mini) are both one cell; `width` is all that reads this.
            Self::ToggleSidebar => "«",
            // `▸` and `▾` are both one cell.
            Self::ToggleSession { .. } => "▸",
        }
    }

    fn width(&self) -> usize {
        // Frozen vocabulary: the glyph is exactly one display cell.
        UnicodeWidthStr::width(self.glyph())
    }
}

impl RailTarget {
    /// Sentinel `tab_position` for a session target (`session: Some(_)`)
    /// whose peer has nothing needing attention. Never a legitimate tab
    /// index in practice (`RadarTab` positions come from real tab counts,
    /// nowhere near `usize::MAX`), so it can share the plain `usize` field
    /// every other target already uses instead of growing a 4th field just
    /// for this one case.
    const NO_ATTENTION: usize = usize::MAX;

    /// Build a peer-session click target. `tab_position` is baked in NOW, at
    /// line-build time, from the badge entry's `attention_tab_position` — by
    /// the time a click lands the badge may have moved on, so the target
    /// must carry everything `mouse_click` needs rather than re-deriving it.
    /// Encodes `None` (no attention tab) as [`Self::NO_ATTENTION`] rather
    /// than `unwrap_or(0)`: the latter would collide with a peer whose
    /// attention IS at tab 0, and `mouse_click` would then force-focus that
    /// tab for a peer that has nothing to focus — a silent behavior bug the
    /// plain-`usize` field shape could otherwise hide. See
    /// [`Self::session_tab_position`] for the inverse.
    fn for_session(name: String, attention_tab_position: Option<usize>) -> Self {
        RailTarget {
            tab_position: attention_tab_position.unwrap_or(Self::NO_ATTENTION),
            pane_id: None,
            session: Some(name),
        }
    }

    /// The inverse of [`Self::for_session`]'s sentinel encoding —
    /// `mouse_click` calls this once it has confirmed `session.is_some()`,
    /// to get the `Option<usize>` `Effect::SwitchSession` actually needs.
    /// `None` ⇒ switch session, keep its own last-focused tab (`lib.rs`'s
    /// plain `switch_session`); `Some(pos)` ⇒ switch AND focus
    /// (`switch_session_with_focus`) — mirrors `Sessions::tick`'s
    /// idle-commit `CommitTarget.attention_tab_position` exactly, so
    /// Alt+[/] cycling and a badge click land identically for the same
    /// peer state. Meaningless (and never called) on a target whose
    /// `session` is `None` — those read `tab_position` directly.
    pub(crate) fn session_tab_position(&self) -> Option<usize> {
        (self.tab_position != Self::NO_ATTENTION).then_some(self.tab_position)
    }
}

/// Surface class a line sits on (Cards density only); resolved to a concrete
/// bg escape during assembly using the owning row. `None` = never painted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LineBg {
    None,
    Rail,         // dark panel base (rail_bg): header, gaps, idle strip
    Card,         // this row's card surface (card_tint of the owning row)
    ActiveChild,  // active multi-pane child line (surface_agent)
    FocusedChild, // the focused pane's lines in an active multi-pane tab (surface_active)
}

/// The three surface escapes a row's lines can paint onto — the row-surface
/// map's one home. `Card` is the row's own tint (`card_tint`, in priority
/// order flash, active, agent, idle); `ActiveChild` is `surface_agent`
/// regardless of the row (the split the `cards_active_more_line_*` drift
/// guards pin); `FocusedChild` is `surface_active`, lifting the focused
/// pane's lines back up to the header's band; `Rail` is the panel base. Built once per row (`card`) from
/// per-frame escapes (`rail`, `active_child`), so [`LineBg::escape`] is a
/// lookup, not an allocation per line per frame.
struct Surfaces<'a> {
    rail: &'a str,
    card: String,
    active_child: &'a str,
    focused_child: &'a str,
}

impl LineBg {
    /// Resolve a line class against its owning row's [`Surfaces`] — a
    /// lookup, not a computation.
    /// `render_body`'s per-row `finalize` closure is the caller; the
    /// row-less rail surfaces never come through here — they are all
    /// `LineBg::Rail` by construction and take the one-line identity in
    /// [`paint_if_cards`] instead. `None` out means the line is never
    /// painted.
    fn escape<'s>(self, surfaces: &'s Surfaces<'_>) -> Option<&'s str> {
        match self {
            LineBg::None => Option::None,
            LineBg::Rail => Some(surfaces.rail),
            LineBg::Card => Some(&surfaces.card),
            LineBg::ActiveChild => Some(surfaces.active_child),
            LineBg::FocusedChild => Some(surfaces.focused_child),
        }
    }
}

/// The one Cards-density paint step for the row-less rail surfaces (header,
/// cross-session badge, idle strip, bottom region). Those four sites emit
/// `LineBg::Rail` lines exclusively, so this is the Rail identity applied
/// directly — borrowing the precomputed `rail` escape rather than routing
/// through [`LineBg::escape`], which would allocate a fresh `String` per
/// Rail line per frame for a value the caller already holds. Outside Cards
/// density the line passes through untouched.
fn paint_if_cards(line: Line, cards: bool, width: usize, rail: &str) -> Line {
    debug_assert!(matches!(line.bg, LineBg::Rail | LineBg::None), "row-less surface emitted a row-owned line class");
    match line.bg {
        LineBg::Rail if cards => line.painted(width, rail),
        _ => line,
    }
}

/// One physical rail line and the click target it resolves to. `text` always
/// ends in exactly one '\n'. The unit of rendering: ansi, targets, and
/// footprint all derive from a `Vec<Line>`, so they cannot drift.
/// Construct via `Line::new` only — the struct literal appears nowhere else.
#[derive(Clone, Debug)]
struct Line {
    text: String,
    target: Option<RailTarget>,
    hotspot: Option<(usize, HotspotAction)>,
    bg: LineBg,
    spin: PeerSpin,
}

/// How a line animates for a peer's work: a peer tree line, or the header
/// rule while a peer's agent beats it (ICH-693). It rides on the [`Line`], so
/// only a line that survives every cut reaches [`RenderedRail::peer_spin`],
/// which is what keeps the timer armed for a peer (`PluginRuntime::peer_spin`).
/// Local lines stay `Still` here: the timer counts them from `RadarState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PeerSpin {
    #[default]
    Still,
    /// The header heartbeat: it moves with the tick, never faster.
    Beat,
    /// An eased spinner: the blink that moves with the tick, or the
    /// `min_spinner_fps` pace when that is set.
    Eased,
    /// The full-speed spinner: it moves with every `spinner_fps` frame.
    Full,
}

impl Line {
    /// The ONLY way to build a `Line`: owns the trailing-newline invariant
    /// (exactly one `\n`, at the end) that keeps ansi/target lockstep — an
    /// interior newline would render as two physical rows against one click
    /// target. Intake sanitize should make an interior newline unreachable;
    /// the debug_assert flags the offending caller in tests, and the space
    /// replacement keeps lockstep unbreakable in the release wasm (where
    /// debug_assert compiles out) even if a future string source skips
    /// sanitize.
    fn new(text: String, target: Option<RailTarget>, bg: LineBg) -> Self {
        debug_assert!(!text.trim_end_matches('\n').contains('\n'), "interior newline breaks lockstep: {text:?}");
        let mut text = text;
        while text.ends_with('\n') {
            text.pop();
        }
        if text.contains('\n') {
            text = text.replace('\n', " ");
        }
        text.push('\n');
        Line { text, target, hotspot: None, bg, spin: PeerSpin::Still }
    }

    /// Mark a line as animated for a peer (a tree line, or the header rule
    /// a peer's agent beats) — the one setter for the field.
    fn with_spin(mut self, spin: PeerSpin) -> Self {
        self.spin = spin;
        self
    }

    /// Attach an already-laid-out glyph action to this physical line — the one
    /// setter for the field. Keeping the metadata inside Line makes every
    /// later transformation preserve the lockstep pairing by construction.
    fn with_hotspot(mut self, hotspot: Option<(usize, HotspotAction)>) -> Self {
        self.hotspot = hotspot;
        self
    }

    /// Repaint the text onto a surface band (Cards), re-normalizing through
    /// [`Line::new`] — the paint paths must not assign `text` raw, or the
    /// constructor's newline invariant becomes discipline-held again.
    fn painted(self, width: usize, bg: &str) -> Line {
        Line::new(paint_card_line(&self.text, width, bg), self.target, self.bg)
            .with_hotspot(self.hotspot)
            .with_spin(self.spin)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RenderedRail {
    pub ansi: String,
    targets: Vec<Option<RailTarget>>,
    hotspots: Vec<Option<(usize, HotspotAction)>>,
    peer_spin: PeerSpin,
}

impl RenderedRail {
    #[cfg_attr(all(target_arch = "wasm32", not(test)), allow(dead_code))]
    pub fn empty() -> Self {
        Self::default()
    }

    /// The single derive point: `ansi` and `targets` come from one `Vec<Line>`,
    /// so they are always in 1:1 correspondence. `text` is already final
    /// (painted during assembly); `bg` is ignored here. The trailing newline of
    /// the last line is popped to prevent vt100 scroll in the test harness.
    fn from_lines(lines: Vec<Line>) -> RenderedRail {
        let mut ansi = String::new();
        let mut targets = Vec::with_capacity(lines.len());
        let mut hotspots = Vec::with_capacity(lines.len());
        let mut peer_spin = PeerSpin::Still;
        for line in lines {
            ansi.push_str(&line.text);
            targets.push(line.target);
            hotspots.push(line.hotspot);
            peer_spin = peer_spin.max(line.spin);
        }
        if ansi.ends_with('\n') {
            ansi.pop();
        }
        RenderedRail { ansi, targets, hotspots, peer_spin }
    }

    /// The liveliest line this rail drew for a peer (a tree line, or the
    /// header rule it beats): a line a cut dropped does not count.
    pub(crate) fn peer_spin(&self) -> PeerSpin {
        self.peer_spin
    }

    /// Forget the peer spinner or heartbeat this rail drew, once the rail is
    /// off screen.
    pub(crate) fn clear_peer_spin(&mut self) {
        self.peer_spin = PeerSpin::Still;
    }

    /// Build a targetless panel face from raw ANSI, clamped to `height` lines
    /// and with the final newline popped — the same discipline `from_lines`
    /// applies to the rail. Without the clamp+pop a face taller than the pane
    /// scrolls its header (" RADAR", the permission warning) off the top.
    fn from_ansi_without_targets(ansi: &str, height: usize) -> Self {
        let mut clamped = String::new();
        let mut targets = Vec::new();
        let mut hotspots = Vec::new();
        for line in ansi.split_inclusive('\n').take(height) {
            clamped.push_str(line);
            targets.push(None);
            hotspots.push(None);
        }
        if clamped.ends_with('\n') {
            clamped.pop();
        }
        RenderedRail { ansi: clamped, targets, hotspots, peer_spin: PeerSpin::Still }
    }

    /// Add a one-column `│` on `border`'s edge of a face rendered at
    /// `opts.width` columns, padded to `opts.height` lines so the separator
    /// runs the pane's full height (the panel faces and the mini rail stop
    /// short of it). Text, targets and hotspots change here together, so
    /// lockstep holds; a left border moves every hotspot one column right
    /// with its glyph. `on_rail_bg` puts the cell on the Cards panel base,
    /// so the painted rail still reaches the pane's last column.
    pub(crate) fn with_border(self, border: Border, opts: &RenderOpts, on_rail_bg: bool) -> Self {
        if border == Border::None {
            return self;
        }
        let bg = if on_rail_bg { tc_bg(opts.theme.rail_bg) } else { String::new() };
        let edge = format!("{bg}{}", Seg::new(opts.hues.sgr(Role::Muted), "│"));
        let RenderedRail { ansi, mut targets, mut hotspots, peer_spin } = self;
        let mut lines: Vec<&str> = if targets.is_empty() { Vec::new() } else { ansi.split('\n').collect() };
        debug_assert_eq!(lines.len(), targets.len(), "rail text and targets out of lockstep");
        lines.resize(lines.len().max(opts.height), "");
        targets.resize(lines.len(), None);
        hotspots.resize(lines.len(), None);
        let mut out = String::with_capacity(ansi.len() + lines.len() * (edge.len() + opts.width + 1));
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            if border == Border::Left {
                out.push_str(&edge);
                out.push_str(line);
            } else {
                out.push_str(line);
                out.push_str(&" ".repeat(opts.width.saturating_sub(visible_width(line))));
                out.push_str(&edge);
            }
        }
        if border == Border::Left {
            for (col, _) in hotspots.iter_mut().flatten() {
                *col += 1;
            }
        }
        RenderedRail { ansi: out, targets, hotspots, peer_spin }
    }

    pub fn target_at_line(&self, line: isize) -> Option<RailTarget> {
        if line < 0 {
            return None;
        }
        self.targets.get(line as usize).cloned().flatten()
    }

    /// Test vocabulary — production hotspot resolution goes through
    /// `hotspot_at` (column-aware); this line-only form exists for asserts.
    #[cfg(test)]
    pub(crate) fn hotspot_at_line(&self, line: isize) -> Option<(usize, HotspotAction)> {
        if line < 0 {
            return None;
        }
        self.hotspots.get(line as usize).cloned().flatten()
    }

    pub(crate) fn hotspot_at(&self, line: isize, col: usize) -> Option<HotspotAction> {
        if line < 0 {
            return None;
        }
        // Borrow for the hit test; clone only the hit (a miss on the
        // String-bearing action shouldn't cost an allocation per click).
        let (start_col, action) = self.hotspots.get(line as usize)?.as_ref()?;
        (col >= *start_col && col < *start_col + action.width()).then(|| action.clone())
    }

    #[cfg_attr(all(target_arch = "wasm32", not(test)), allow(dead_code))]
    pub fn line_count(&self) -> usize {
        self.targets.len()
    }
}

/// Color of the active-tab spine (col-0 `▌`), by the tab's dominant status:
/// accent (blue) normally, attention (peach) when the tab is waiting/error so
/// the focus cue carries the alarm. Single source for all three spine sites
/// (line-1 header, `+N more`, active pane lines) and for the current
/// session's line in the session badge.
fn spine_role(status: Status) -> Role {
    match status {
        Status::Pending | Status::Error => Role::Attention,
        _ => Role::Accent,
    }
}

/// The rendered col-0 spine cell: status-hued `▌` on the active tab, a plain
/// space otherwise. The one call path for the spine cell — the
/// three colored spine sites (line-1 header, task lines, child prefix)
/// all route through here, so the color rule can't be applied at one site and
/// forgotten at another. (The SGR-free width closures keep their own literal
/// `if active { "▌" } else { " " }` — they measure, they don't color.)
fn spine_seg(active: bool, tab_status: Status, hues: &Hues) -> String {
    if active {
        Seg::new(hues.sgr(spine_role(tab_status)), "▌").to_string()
    } else {
        " ".to_string()
    }
}

/// The rail's identity header's vertical span. This cannot simply measure
/// `render_header`'s output: the body budget needs the header's height BEFORE
/// `plan_layout` runs, but `render_header` takes `overflow` — an output of
/// that very planning — so the dependency is genuinely circular. The two
/// therefore share exactly one fact, stated here and re-checked by the
/// `debug_assert_eq!` at the end of [`render_header`]: 0 lines when headerless,
/// 1 in Cards, 2 otherwise. Headerless only when there's truly nothing to
/// show — no rows and no peer tree (`has_content` is false) — or when
/// `header` is false, which suppresses the identity block so rows start at
/// line 0.
///
/// In Cards density the carded hero is just the " RADAR …" title (1 line) — the
/// `═` rule is dropped so cards begin immediately under the title. Compact and
/// Comfortable keep the two-line title+rule header.
fn header_lines(header: bool, density: Density, has_content: bool) -> usize {
    if !has_content || !header {
        0
    } else if density == Density::Cards {
        1
    } else {
        2
    }
}

/// Push one full-width, click-inert line (`role`-colored, clamped to `w`) into a
/// targetless panel face. The truncation acts on the visible text, never the SGR
/// codes (color is purely additive), so the panel honors the same width
/// discipline as the rail. Shared by `onboarding`, `awaiting_permission` and
/// `needs_permission`.
fn push_panel_line(out: &mut String, role: &str, text: &str, w: usize) {
    out.push_str(&format!("{}\n", Seg::new(role, truncate(text, w))));
}

/// The ` RADAR` title and `═` rule every panel face opens with: a face adds
/// its lines below, so switching faces never moves the header.
fn push_panel_header(out: &mut String, opts: &RenderOpts) {
    let accent = opts.hues.sgr(Role::Accent);
    push_panel_line(out, accent, " RADAR", opts.width);
    push_panel_line(out, accent, &"═".repeat(opts.width), opts.width);
}

/// The rail's resting face when zero tabs are tracked (cold start, or every
/// tab has closed — see `PluginRuntime::render`'s routing). Not a permission interceptor. Deliberately minimal per spec §7/
/// rail-reference.md rule 8 ("not a marketing screen"): title + rule + one
/// muted status line, no status-glyph legend and no click hint (the panel is
/// click-inert — there is nothing here to jump to).
pub fn onboarding(opts: &RenderOpts) -> RenderedRail {
    let mut out = String::new();
    let muted = opts.hues.sgr(Role::Muted);
    push_panel_header(&mut out, opts);
    out.push('\n');
    push_panel_line(&mut out, muted, " scanning… no agents yet", opts.width);
    RenderedRail::from_ansi_without_targets(&out, opts.height)
}

/// Rail face while the grant may still be on its way: the header alone, the
/// top of `needs_permission`. A grant Zellij answers from its cache lands in
/// a moment, and the warning in that moment was a false alarm (ICH-670).
pub fn awaiting_permission(opts: &RenderOpts) -> RenderedRail {
    let mut out = String::new();
    push_panel_header(&mut out, opts);
    RenderedRail::from_ansi_without_targets(&out, opts.height)
}

/// Rail face shown when permission is denied, or a request went unanswered.
/// Distinct from `onboarding` (which is the granted-but-idle face) so a
/// blocked install is never mistaken for a working one. The hint is true for
/// every install: Zellij binds its own prompt to a rail pane, so focus it and
/// answer.
pub fn needs_permission(opts: &RenderOpts) -> RenderedRail {
    let w = opts.width;
    let mut out = String::new();
    let needs = opts.hues.sgr(Role::Attention); // Attention (bright orange/red) for the warning line
    let muted = opts.hues.sgr(Role::Muted);
    push_panel_header(&mut out, opts);
    push_panel_line(&mut out, needs, " ⚠ needs permission", w);
    out.push('\n');
    for line in [" focus this pane;", " press y when the", " prompt appears."] {
        push_panel_line(&mut out, muted, line, w);
    }
    RenderedRail::from_ansi_without_targets(&out, opts.height)
}

/// Ages ≥ this render as the frozen "1h+" — the display never changes again,
/// which is what lets the idle timer fully disarm (spec §4.4/§10).
pub(crate) const SATURATE_S: u64 = 3600;

/// THE minute band every age display shares — the wait and run tags
/// (`wait_tag`, `run_tag`) and the task-run tag: `None` under a minute,
/// whole minutes below the saturate window, frozen at `1h+` past it.
/// `age` is in seconds — or Fast-cadence ticks, which advance at ~1 Hz (see
/// `run_tag`).
/// The freeze is load-bearing for cadence disarm — a rendered wait tag or task
/// age stops changing exactly when `RadarState::pending_wait_unsaturated` /
/// `running_task_unsaturated` goes false and the Slow timer disarms — so the
/// band must not exist twice.
pub(crate) fn minute_tag(age: u64) -> Option<String> {
    if age < 60 {
        None
    } else if age < SATURATE_S {
        Some(format!("{}m", age / 60))
    } else {
        Some("1h+".to_string())
    }
}

/// The `· 12m` wait tag for a pane blocked on the user: whole minutes since
/// the waiting-on-you edge (`pending_epoch_s`), frozen at `1h+` once saturated
/// — the freeze that lets the Slow cadence disarm
/// (see `desired_cadence`). `None`
/// under a minute (a fresh ask needs no clock), for every non-Pending status,
/// and for unstamped rows (pre-upgrade snapshots). Per ⟦D-timer⟧ this lives on
/// the pane's identity line, never the tab line.
fn wait_tag(status: Status, pending_epoch_s: Option<u64>, now_epoch_s: u64) -> Option<String> {
    if status != Status::Pending {
        return None;
    }
    minute_tag(now_epoch_s.saturating_sub(pending_epoch_s?))
}

/// The `· 4m` elapsed tag for a long-running bounded *job* — whole minutes
/// since the run's true start (`since_tick` survives re-promotions of the same
/// command, `command.rs`), same band as the wait tag. Jobs only
/// (`docs/activity-model.md` §3): agents label their own turns, and steady
/// rows (services, remote sessions) never complete, so neither wears a
/// stopwatch — a connection does not wear a stopwatch, for the same reason a
/// dev server does not. Ticks read as seconds because an animated Running row
/// is exactly what holds the 1 Hz cadence armed.
fn run_tag(status: Status, kind: Kind, since_tick: Option<u64>, now_tick: u64) -> Option<String> {
    if status != Status::Running || kind.is_agent() || kind.is_steady() {
        return None;
    }
    minute_tag(now_tick.saturating_sub(since_tick?))
}

/// Append a time tag to an identity line: `migrate schema · 12m`. Identity
/// passes through untouched when no tag applies, keeping calm rows
/// bit-identical to the tagless rail.
fn with_time_tag(identity: String, tag: Option<String>) -> String {
    match tag {
        Some(tag) => format!("{identity} · {tag}"),
        None => identity,
    }
}

/// The row's line 1: spine + glyph + tab number + name + bell, every column
/// budget clamped so the emitted line never exceeds `width`. This is the
/// densest width-math in the file, self-contained here so `render_row` reads
/// as pane-roster logic. `indent` puts one blank column between the spine and
/// the glyph (the cards under the session tree's current heading); only then
/// does a width below the bare prefix fall back to one plain clamped line —
/// without it the narrow-width output stays as it always was.
fn tab_header_line(row: &TabRow, opts: &RenderOpts, tab_target: &RailTarget, indent: bool) -> Line {
    let hotspot = row
        .display
        .panes
        .iter()
        .any(PaneDisplay::is_program_pending)
        .then(|| HotspotAction::Acknowledge { target: tab_target.clone() });
    let hotspot = HotspotSlot::new(opts.width, TAB_HEADER_HOTSPOT_MIN + usize::from(indent), hotspot);
    let width = hotspot.content_width();
    let st = row.display.status;

    // Status HUES come from `opts.hues`: the Zellij theme's colors, or ANSI-16
    // role codes before the first `ModeUpdate` (see `theme.rs`). Waiting and
    // error can land in the same hue family (ANSI-16 has no orange/peach), so
    // they stay distinct via shape + bold (◆ + bold vs ✗), not hue alone.
    let hue = |r: Role| opts.hues.sgr(r);

    // col 0: spine column — ALWAYS reserved so every row's glyph/number/name
    // start at fixed columns; `▌` when active, plain space otherwise.
    let bar = spine_seg(row.active, st, &opts.hues);

    // col 1 (col 2 with `indent`): status glyph (working spins; eases to a
    // slow blink for long-runners — see `spin_glyph`).
    let glyph_char = tab_glyph(row, opts);
    // The whole label (glyph + number + name) shares the status color so each
    // row reads as its state at a glance — design: "4 web" is green, "5 infra"
    // red, "3 pinky" peach+bold. Idle recedes to the dim idle_text; waiting is
    // also bold (it's the alarm). Active is shown by the spine + brighter card,
    // NOT bold, so the two cues stay independent.
    let label_color = if st == Status::Idle { tc_fg(opts.theme.idle_text) } else { hue(st.role()).to_string() };
    // Bold encodes *activity*: every non-idle row's glyph+number+name is bold so
    // state reads at a glance. Idle stays light/recessed. (Focus is a separate
    // cue — the accent spine + brighter card — so the two stay independent.)
    let label_bold = st != Status::Idle;

    // left visible prefix is "X<glyph> <num> " — bar/glyph are 1 cell each.
    // Bare minimum: bar(1, always reserved, + the indent column) + glyph(1) +
    // sp(1) + num. At extreme-narrow widths clamp num so the prefix never
    // exceeds `width`.
    let num_full = row.number.to_string();
    let bar_width = 1 + usize::from(indent);
    let bare_min = bar_width + 1 + 1; // bar + glyph + sp (before num)
    if indent && width < bare_min {
        let spine = if row.active { "▌" } else { " " };
        let plain = format!("{spine} {glyph_char} {num_full} {}", row.name);
        let line = Line::new(format!("{}\n", truncate(&plain, width)), Some(tab_target.clone()), LineBg::Card);
        return hotspot.finish(line, hue(Role::Attention));
    }
    let num_budget = width.saturating_sub(bare_min);
    let num = truncate(&num_full, num_budget);
    let num_w = UnicodeWidthStr::width(&*num);
    // Trailing sp after num only if it fits.
    let has_trailing_sp = bare_min + num_w < width;
    let prefix_len = bare_min + num_w + if has_trailing_sp { 1 } else { 0 };
    // Trailing marker slot: right-aligned `⇄` (a connected remote session,
    // priority order) then `⚑` (unread bell) — both present renders `⇄⚑` in a
    // 3-column slot (2 glyphs + trailing space). The prefix clamp only
    // guarantees the prefix itself fits `width`; suppress the slot at
    // extreme-narrow widths where it wouldn't fit beside the prefix, or it
    // would be emitted past the column edge — breaking the "no line exceeds
    // width" invariant and the card-padding math (name_budget would still
    // saturate to 0).
    // The remote glyph is the Remote kind mark (one owner: the `kinds!` table,
    // shared with the pane lines), measured rather than assumed 1-col.
    let remote_mark = Kind::Remote.mark(opts.glyphs);
    let remote_w = if row.display.remote { UnicodeWidthChar::width(remote_mark).unwrap_or(1) } else { 0 };
    let marker_glyphs = usize::from(row.display.remote) + usize::from(row.has_bell);
    let marker_w = if marker_glyphs > 0 { remote_w + usize::from(row.has_bell) + 1 } else { 0 }; // glyphs + trailing space
                                                                                                 // The marker and the action slot are independent signals. The action slot
                                                                                                 // has already reduced `width`, so both fit whenever the marker fits this
                                                                                                 // content budget.
    let show_marker = marker_glyphs > 0 && prefix_len + marker_w <= width;
    let marker_len = if show_marker { marker_w } else { 0 };
    let marker = if show_marker {
        let mut s = String::new();
        if row.display.remote {
            s.push_str(&Seg::new(hue(Role::Accent), remote_mark.to_string()).to_string());
        }
        if row.has_bell {
            s.push_str(&Seg::new(hue(Role::Working), "⚑").to_string());
        }
        s.push(' ');
        s
    } else {
        String::new()
    };
    // At extreme-narrow widths name_budget saturates to 0 → name = ""; no
    // .max(1) so we never force an extra `…` that would push past `width`.
    let name_budget = width.saturating_sub(prefix_len + marker_len);
    let name = truncate(&row.name, name_budget);

    // gap can be 0 at extreme-narrow widths; saturating_sub prevents underflow.
    let used = prefix_len + UnicodeWidthStr::width(&*name) + marker_len;
    let gap = width.saturating_sub(used);
    let sp_after_num = if has_trailing_sp { " " } else { "" };
    let label_text = format!("{glyph_char} {num}{sp_after_num}{name}");
    let label = Seg { color: &label_color, bold: label_bold, text: label_text.into() };
    let indent = if indent { " " } else { "" };
    let line = Line::new(
        format!("{}{}{}{}{}\n", bar, indent, label, " ".repeat(gap), marker),
        Some(tab_target.clone()),
        LineBg::Card,
    );
    hotspot.finish(line, hue(Role::Attention))
}

/// A tab's status glyph — the Running spinner (or steady mark) or the status
/// glyph set; shared by the full tab header and the mini face.
fn tab_glyph(row: &TabRow, opts: &RenderOpts) -> char {
    let st = row.display.status;
    if st == Status::Running {
        let detail = row.display.detail.as_ref();
        let since_tick = detail.map(|d| d.since_tick).unwrap_or(opts.now_tick);
        let kind = detail.map(|d| d.kind).unwrap_or(Kind::Other);
        running_glyph(kind, opts, since_tick)
    } else {
        st.glyph_for(opts.glyphs)
    }
}

/// Columns [`HotspotSlot::new`] reserves once a hotspot is admitted:
/// separator space (1) + action glyph (1). Also the slot term of every
/// `*_HOTSPOT_MIN` admission minimum below.
const HOTSPOT_SLOT_COLS: usize = 2;

// Hotspot admission minimums, one per hotspot-bearing line class: each is the
// line's minimal meaningful visible prefix plus the `HOTSPOT_SLOT_COLS`
// separator+glyph reservation `HotspotSlot::new` makes once admitted. An
// indented card (`render_body`'s `indent`) adds its column to both.
/// Tab header line: bar(1) + glyph(1) + sp(1) + 1-digit num(1) = 4, + slot.
const TAB_HEADER_HOTSPOT_MIN: usize = 4 + HOTSPOT_SLOT_COLS;
/// Pane identity line: tree prefix(3) + glyph(1) + sp(1) + mark(1) = 6, + slot.
const PANE_LINE_HOTSPOT_MIN: usize = 6 + HOTSPOT_SLOT_COLS;

/// Owns the complete hotspot suffix contract: admission at a site's minimum
/// width, reservation of separator+glyph, and release-build enforcement when
/// attaching metadata. A call site cannot reserve without attaching (or attach
/// without reserving) because both halves travel in this value.
struct HotspotSlot {
    width: usize,
    content_width: usize,
    action: Option<HotspotAction>,
}

impl HotspotSlot {
    fn new(width: usize, minimum: usize, action: Option<HotspotAction>) -> Self {
        let action = action.filter(|_| width >= minimum);
        let content_width = if action.is_some() { width.saturating_sub(HOTSPOT_SLOT_COLS) } else { width };
        Self { width, content_width, action }
    }

    fn content_width(&self) -> usize {
        self.content_width
    }

    fn finish(self, line: Line, color: &str) -> Line {
        let Some(action) = self.action else { return line };
        let bare = line.text.strip_suffix('\n').unwrap_or(&line.text);
        let used = visible_width(bare);
        let glyph_width = action.width();
        // An emitter overrunning its content_width() is a bug in that
        // emitter's width math — catch it loudly in tests, but degrade to a
        // glyphless line in the release wasm (same debug_assert-plus-safe-
        // fallback idiom as `Line::new`): a missing hotspot glyph beats a
        // crashed rail.
        debug_assert!(used <= self.content_width, "hotspot content exceeded its reserved width");
        if used + glyph_width > self.width {
            return line;
        }
        let spaces = self.width - used - glyph_width;
        let text = format!("{}{}{}\n", bare, " ".repeat(spaces), Seg::new(color, action.glyph()));
        Line::new(text, line.target, line.bg).with_hotspot(Some((self.width - glyph_width, action)))
    }
}

/// One row's full-form lines — a test convenience over [`render_row_form`],
/// which the renderer itself calls (it needs the task-line count and the
/// compact form too).
///
/// Line 1 (gutter+glyph+num+name+slot) is ALWAYS emitted (via
/// [`tab_header_line`]), then the pane lines in priority order.
/// Returns the full untruncated set of lines; overflow is the planner's job.
#[cfg(test)]
fn render_row(row: &TabRow, opts: &RenderOpts) -> Vec<Line> {
    render_row_form(row, opts, false, false).0
}

/// [`render_row`] in either card form, plus how many of the lines are
/// background-task lines. The **full** form draws them; the **compact** form
/// (`compact`, chosen by `plan_overflow` when the rail is short, and always
/// below [`TASK_LINES_MIN_WIDTH`]) folds each pane's tasks into a `+N` tag on
/// its identity line, so the planner can drop task lines before it squeezes
/// anything the card owns. `task_lines count` pins the compact form (so the
/// full form IS compact and the planner never re-renders); `off` hides tasks
/// from both forms — no lines, no tag, and they don't make a pane "say
/// something". `indent` shifts every line's text one column right after the
/// spine (the cards under the session tree's current heading, `render_body`).
fn render_row_form(row: &TabRow, opts: &RenderOpts, compact: bool, indent: bool) -> (Vec<Line>, usize) {
    use crate::config::TaskLines;
    let compact = compact || opts.width < TASK_LINES_MIN_WIDTH || opts.task_lines == TaskLines::Count;
    fn shown_tasks(pane: &PaneDisplay, mode: TaskLines) -> Option<&BgTasks> {
        pane.tasks().filter(|_| mode != TaskLines::Off)
    }
    let mut task_line_count = 0usize;
    let mut lines: Vec<Line> = Vec::new();
    let st = row.display.status;
    let tab_target = target_for_row(row);

    lines.push(tab_header_line(row, opts, &tab_target, indent));

    // Theme-derived detail text colors: dim_strong for activity text on non-pending rows,
    // idle_text for the muted tree chars and identity mark glyph (neutral/vendor color).
    // Both are truecolor foreground escapes derived from the bg/fg palette blend.
    let dim_strong = tc_fg(opts.theme.dim_strong);
    let idle_color = tc_fg(opts.theme.idle_text);

    // Per-pane emission: the identity line (wait tag folded in) plus the
    // task lines, all click-targeting the pane itself.
    // The one surface class for everything under this row's header (pane
    // lines, `+N more`): agent surface when the tab is active,
    // card tint otherwise.
    //
    // Returns the pane's lines plus how many of them are task lines.
    let child_bg = if row.active { LineBg::ActiveChild } else { LineBg::Card };
    // Focus cue: in the active tab's multi-pane roster, the focused pane's
    // lines (identity, task lines) climb back to the header's
    // bright surface, so the pane you're typing into stands out from its
    // siblings. Single-pane tabs and inactive tabs never take it — there the
    // focused pane is either obvious or not where you are.
    let lone = row.display.panes.len() == 1;
    let highlight_focus = row.active && !lone;
    let pane_lines = |pane: &PaneDisplay, branch: Branch| -> (Vec<Line>, usize) {
        let child_bg = if highlight_focus && row.display.focused_pane == Some(pane.pane_id()) {
            LineBg::FocusedChild
        } else {
            child_bg
        };
        let pane_status = pane.render_status();
        let identity = pane.msg();
        // A tab's lone pane with a live status and nothing to say — an empty
        // identity with no rendering outcome tag (`Ok`'s tag is empty by
        // design, see `ExitOutcome::renders_tag`) and no tasks — earns no
        // line: the header already shows its glyph (and its `✓`). An idle or
        // untracked pane always has a line, labelled by its title. The gate
        // judges the very identity it would emit.
        if lone && pane.status().is_some_and(|s| s != Status::Idle) {
            let says_something = !identity.trim().is_empty()
                || pane.outcome().is_some_and(|o| o.renders_tag())
                || shown_tasks(pane, opts.task_lines).is_some();
            if !says_something {
                return (Vec::new(), 0);
            }
        }
        // The two tags key on disjoint statuses (Pending vs Running), so the
        // `or_else` chain IS the "at most one tag per line" rule.
        let identity = with_time_tag(
            identity.to_string(),
            wait_tag(pane_status, pane.pending_epoch_s(), opts.now_epoch_s)
                .or_else(|| run_tag(pane_status, pane.kind(), pane.since_tick(), opts.now_tick)),
        );
        // Compact form: the pane's background tasks survive as a count,
        // reserved on the line so the identity absorbs any truncation.
        let tasks_tag = shown_tasks(pane, opts.task_lines).filter(|_| compact).and_then(compact_tasks_tag);
        let pane_target =
            RailTarget { tab_position: tab_target.tab_position, pane_id: Some(pane.pane_id()), session: None };
        let hotspot = pane.is_program_pending().then(|| HotspotAction::Acknowledge { target: pane_target.clone() });
        let hotspot = HotspotSlot::new(opts.width, PANE_LINE_HOTSPOT_MIN + usize::from(indent), hotspot);
        let content_width = hotspot.content_width();
        let text = emit_pane_line(
            pane,
            &identity,
            tasks_tag.as_ref(),
            opts,
            content_width,
            row.active,
            st,
            &dim_strong,
            &idle_color,
            branch,
            indent,
        );
        // `pane_target` is cloned: `RailTarget` dropped `Copy` when `session`
        // (a `String`) joined it.
        let line = Line::new(text, Some(pane_target.clone()), child_bg);
        let line = hotspot.finish(line, opts.hues.sgr(Role::Attention));
        let mut out = vec![line];
        let mut task_lines = 0;
        if let Some(tasks) = shown_tasks(pane, opts.task_lines).filter(|_| !compact) {
            let ctx = TaskLineCtx {
                opts,
                tab_active: row.active,
                tab_status: st,
                branch,
                indent,
                guide_color: &idle_color,
                label_color: &dim_strong,
                since_tick: pane.since_tick().unwrap_or(opts.now_tick),
                animating: pane_status == Status::Running,
            };
            for text in emit_task_lines(tasks, &ctx) {
                task_lines += 1;
                out.push(Line::new(text, Some(pane_target.clone()), child_bg));
            }
        }
        (out, task_lines)
    };

    // ── Line-per-pane tree ────────────────────────────────────────────────────
    // Header (line 1, above) + one line per terminal pane (in position order),
    // tracked or not, up to MAX_PANE_LINES, joined by tree connectors (`├` for
    // every child that has a sibling/`+N more` below it, `└` for the last
    // visible child); if more exist, a final `+N more` line is the `└`. A pane
    // with no status shows Idle, kind Other, and its title. No collapse — the
    // tree is purely a visual affordance for "these panes belong to the tab
    // above." Every pane line targets its pane: a click routes straight to
    // `Effect::ShowPane`.
    let total = row.display.panes.len();
    let show = total.min(MAX_PANE_LINES);
    let remaining = total - show;

    for (i, pane) in row.display.panes.iter().take(show).enumerate() {
        // The final pane line is the `└` only when no `+N more` line follows
        // it; otherwise that trailing line carries the elbow.
        let branch = if i + 1 == show && remaining == 0 { Branch::Elbow } else { Branch::Tee };
        let (pane_out, task_lines) = pane_lines(pane, branch);
        lines.extend(pane_out);
        task_line_count += task_lines;
    }

    if remaining > 0 {
        let more_text = format!("+{} more", remaining);
        // The prefix is the TREE_PREFIX_COLS-wide tree prefix (spine/space +
        // connector + space, + the indent column), so reserve those columns
        // before clamping the text to avoid overflow.
        let styled = |avail: usize| {
            format!(
                "{}{}",
                child_prefix(row.active, st, Branch::Elbow, indent, &idle_color, &opts.hues),
                Seg::new(&idle_color, truncate(&more_text, avail)),
            )
        };
        let text = if indent {
            let plain = || format!("{} └ {more_text}", if row.active { "▌" } else { " " });
            prefixed_line(opts.width, TREE_PREFIX_COLS + 1, plain, styled)
        } else {
            // Unindented, the prefix stays even below its own width, as it
            // always has.
            format!("{}\n", styled(opts.width.saturating_sub(TREE_PREFIX_COLS)))
        };
        lines.push(Line::new(text, Some(tab_target), child_bg));
    }
    (lines, task_line_count)
}

/// The compact form's stand-in for a pane's task lines: a `+N` count on the
/// identity line.
struct CompactTasksTag {
    text: String,
    /// Some task failed: the tag takes the error hue.
    failed: bool,
}

/// The compact `+N` tag for a pane's tasks, or `None` when nothing is worth
/// counting. It counts only what still matters at a glance — running work
/// and failures — because the finished-fine ones (`●` / `·`) are the
/// detail the full form has room for and the compact form exists to drop.
/// A failure turns the tag red: the full form deliberately ranks failures
/// right after running work so they never hide behind `+N more`, and the compact form
/// must not hide them behind a neutral count either.
fn compact_tasks_tag(tasks: &BgTasks) -> Option<CompactTasksTag> {
    let failed = tasks.items.iter().filter(|t| t.state == TaskState::Failed).count();
    let running = tasks.items.iter().filter(|t| t.state == TaskState::Running).count();
    let n = running + failed;
    (n > 0).then(|| CompactTasksTag { text: format!("+{n}"), failed: failed > 0 })
}

/// Render context shared by one pane's background-task lines.
struct TaskLineCtx<'a> {
    opts: &'a RenderOpts,
    tab_active: bool,
    tab_status: Status,
    /// The parent pane line's connector: `├` parents carry `│` down column 1
    /// (column 2 with `indent`).
    branch: Branch,
    /// The card is indented one column (`render_row_form`'s `indent`).
    indent: bool,
    guide_color: &'a str,
    label_color: &'a str,
    /// The pane's last status change — drives the spinner's long-runner ease.
    since_tick: u64,
    /// Whether the row holds the Fast cadence (it is Running). A running task
    /// under a Pending row (a turn that ended on a question) gets no ticks, so
    /// it draws a fixed frame rather than a spinner caught mid-turn.
    animating: bool,
}

/// Display order: running work (oldest first), then failures (news — they
/// must not hide behind `+N more`), then every other finished task; finished
/// ones most recently ended first.
fn ordered_tasks(tasks: &BgTasks) -> Vec<&BgTask> {
    let mut v: Vec<&BgTask> = tasks.items.iter().collect();
    v.sort_by_key(|t| {
        let rank = match t.state {
            TaskState::Running => 0,
            TaskState::Failed => 1,
            _ => 2,
        };
        let order = match t.state {
            TaskState::Running => t.started_epoch_s,
            _ => u64::MAX - t.ended_epoch_s.unwrap_or(0),
        };
        (rank, order)
    });
    v
}

/// One pane's background-task lines: up to [`MAX_TASK_LINES`], or
/// `MAX_TASK_LINES - 1` plus a closing `┊ +N more`. A fold always keeps the
/// first failure on a line of its own, even past a crowd of running
/// work (failures are news), and the `+N more` line takes the error hue when
/// a failure is among the folded tasks, like the compact `+N` tag.
fn emit_task_lines(tasks: &BgTasks, ctx: &TaskLineCtx) -> Vec<String> {
    let mut ordered = ordered_tasks(tasks);
    let show = if ordered.len() > MAX_TASK_LINES { MAX_TASK_LINES - 1 } else { ordered.len() };
    if let Some(i) = ordered.iter().position(|t| t.state == TaskState::Failed).filter(|&i| i >= show) {
        // Only running work outranks a failure, so the slot given up is
        // a running task's: it folds into the count instead.
        let failure = ordered.remove(i);
        ordered.insert(show - 1, failure);
    }
    let mut out: Vec<String> = ordered.iter().take(show).map(|t| emit_task_line(t, ctx)).collect();
    if ordered.len() > show {
        let folded = &ordered[show..];
        let more = format!("+{} more", folded.len());
        let color = if folded.iter().any(|t| t.state == TaskState::Failed) {
            ctx.opts.hues.sgr(Role::Error)
        } else {
            ctx.guide_color
        };
        out.push(task_prefixed_line(ctx, &more, |avail| Seg::new(color, truncate(&more, avail)).to_string()));
    }
    out
}

/// The shared 5-col task-line prefix — spine/space + connector continuation +
/// space + `┊` + space (6 columns with the indent column after the spine).
/// With the glyph and its space that is 7 columns (8), so a task's glyph sits
/// under the agent's mark and its label under the agent's text.
fn task_prefixed_line(ctx: &TaskLineCtx, plain_tail: &str, styled_tail: impl FnOnce(usize) -> String) -> String {
    let cont = match ctx.branch {
        Branch::Tee => "│",
        Branch::Elbow => " ",
    };
    let indent = if ctx.indent { " " } else { "" };
    let prefix_vis = TREE_PREFIX_COLS + 2 + usize::from(ctx.indent);
    prefixed_line(
        ctx.opts.width,
        prefix_vis,
        || {
            let spine = if ctx.tab_active { "▌" } else { " " };
            format!("{spine}{indent}{cont} {TASK_GUIDE} {plain_tail}")
        },
        |avail| {
            format!(
                "{}{}{} {} {}",
                spine_seg(ctx.tab_active, ctx.tab_status, &ctx.opts.hues),
                indent,
                Seg::new(ctx.guide_color, cont),
                Seg::new(ctx.guide_color, TASK_GUIDE.to_string()),
                styled_tail(avail),
            )
        },
    )
}

/// One background-task line: `┊ ⠋ Run the test suite · 4m`. The glyph reads
/// the task's state in the status vocabulary's hues (a spinner for running
/// work); the age tag is reserved first so the label absorbs any truncation.
fn emit_task_line(task: &BgTask, ctx: &TaskLineCtx) -> String {
    let opts = ctx.opts;
    let (glyph, role) = match task.state {
        TaskState::Running if ctx.animating => (spin_glyph(opts, ctx.since_tick), Role::Working),
        TaskState::Running => (crate::status::working_spin(0), Role::Working),
        TaskState::Completed => (Status::Done.glyph_for(opts.glyphs), Role::Success),
        TaskState::Failed => (Status::Error.glyph_for(opts.glyphs), Role::Error),
        TaskState::Ended => ('·', Role::Muted),
    };
    let label = if task.label.trim().is_empty() { "task" } else { task.label.as_str() };
    // A running task shows its live age; an ended one its frozen duration.
    let age = match task.state {
        TaskState::Running => minute_tag(opts.now_epoch_s.saturating_sub(task.started_epoch_s)),
        _ => minute_tag(task.ended_epoch_s.unwrap_or(task.started_epoch_s).saturating_sub(task.started_epoch_s)),
    };
    let tag = age.map(|a| format!(" · {a}")).unwrap_or_default();
    let label_color = if task.state == TaskState::Running { ctx.label_color } else { ctx.guide_color };
    let glyph_w = UnicodeWidthChar::width(glyph).unwrap_or(1);
    let plain = format!("{glyph} {label}{tag}");
    task_prefixed_line(ctx, &plain, |avail| {
        let tag_w = UnicodeWidthStr::width(tag.as_str());
        let fixed = glyph_w + 1;
        // Too narrow for glyph + tag + a label column: drop the tag first.
        let (tag, tag_w) = if fixed + tag_w < avail { (tag.as_str(), tag_w) } else { ("", 0) };
        let label_budget = avail.saturating_sub(fixed + tag_w);
        format!(
            "{} {}{}",
            Seg { color: opts.hues.sgr(role), bold: task.state == TaskState::Running, text: glyph.to_string().into() },
            Seg::new(label_color, truncate(label, label_budget)),
            if tag.is_empty() { String::new() } else { Seg::new(ctx.guide_color, tag).to_string() },
        )
    })
}

/// Compose the styled activity segment for a detail/pane line: the command text
/// (in `cmd_color`) plus, when the pane has finished with a nonempty tag, its
/// outcome tag in the outcome's role hue. `Ok` renders no tag at all — the
/// line-1 status glyph is the one done signal. The tag is reserved FIRST so it
/// always survives — the command absorbs any truncation (degrading to `…`,
/// then vanishing), while the outcome shrinks only from its full form
/// (`exit 1`) to the irreducible glyph (`✗`). The returned string fits within
/// `avail` columns and carries its own color escapes (each segment
/// RESET-terminated).
fn compose_activity(cmd: &str, outcome: Option<ExitOutcome>, avail: usize, cmd_color: &str, hues: &Hues) -> String {
    // No outcome, or one that renders no tag (Ok), is "no tag at all": no
    // separator space, no empty SGR pair — the status glyph already carries
    // the done signal.
    let Some(oc) = outcome.filter(|o| o.renders_tag()) else {
        return Seg::new(cmd_color, truncate(cmd, avail)).to_string();
    };
    let role = hues.sgr(oc.role());
    let cmd = cmd.trim();
    // ExitOutcome with no command (e.g. an exit with no recorded command string):
    // show the largest form that fits.
    if cmd.is_empty() {
        let full = oc.full();
        let tag = if UnicodeWidthStr::width(full.as_str()) <= avail {
            full
        } else {
            truncate(oc.minimal(), avail).into_owned()
        };
        return Seg::new(role, tag).to_string();
    }
    // Command + tag: prefer the full tag, falling back to the minimal tag, as
    // long as ≥1 command column remains (tag width + 1 separating space + ≥1
    // command col). The `+ 2` reserves the space and that one command column.
    let full = oc.full();
    let min = oc.minimal();
    for tag in [full.as_str(), min] {
        let tag_w = UnicodeWidthStr::width(tag);
        if tag_w + 2 <= avail {
            return format!("{} {}", Seg::new(cmd_color, truncate(cmd, avail - tag_w - 1)), Seg::new(role, tag),);
        }
    }
    // Too tight for any command: show the outcome glyph alone (clip if even that
    // overflows the extreme-narrow width).
    if UnicodeWidthStr::width(min) <= avail {
        Seg::new(role, min).to_string()
    } else {
        Seg::new(role, truncate(min, avail)).to_string()
    }
}

/// The shared fixed-prefix line shape — sole owner of the narrow-width
/// invariant "no emitted line exceeds `width`". Every colored row emitter
/// writes an unconditional `prefix_cols`-wide styled prefix and budgets its
/// tail with what's left; below the floor (`width < prefix_cols`) the colored
/// path would overflow, so color is dropped whole and ONE plain line is
/// clamped to `width`. `plain` builds that fallback (full, untruncated —
/// clamping happens here); `styled` receives the tail budget
/// (`width - prefix_cols`) and returns the full styled line. Both omit the
/// trailing newline; it is appended here so "exactly one `\n`" rides the same
/// owner. Used by the pane and task rows — a new fixed-prefix row
/// type should route through this rather than re-deriving the guard.
fn prefixed_line(
    width: usize,
    prefix_cols: usize,
    plain: impl FnOnce() -> String,
    styled: impl FnOnce(usize) -> String,
) -> String {
    if width < prefix_cols {
        format!("{}\n", truncate(&plain(), width))
    } else {
        format!("{}\n", styled(width - prefix_cols))
    }
}

/// Emit one pane line in the line-per-pane / tree design:
/// Inactive: ` {connector} {glyph} {mark} {msg}` (space + `├`/`└` + space)
/// Active:   `▌{connector} {glyph} {mark} {msg}` (spine + `├`/`└` + space)
/// With `indent` one more space follows the spine or its space.
// The params push this past clippy's 7-arg default; they are tightly coupled
// render-context pieces (no natural sub-struct).
#[allow(clippy::too_many_arguments)]
fn emit_pane_line(
    pane: &PaneDisplay,
    identity: &str,
    tasks_tag: Option<&CompactTasksTag>,
    opts: &RenderOpts,
    width: usize,
    tab_active: bool,
    tab_status: Status,
    dim_strong: &str,
    conn_color: &str,
    branch: Branch,
    indent: bool,
) -> String {
    let mark = pane.kind().mark(opts.glyphs);
    let mark_w = UnicodeWidthChar::width(mark).unwrap_or(1);
    let status = pane.render_status();
    let glyph = if status == Status::Running {
        let since_tick = pane.since_tick().unwrap_or(opts.now_tick);
        running_glyph(pane.kind(), opts, since_tick)
    } else {
        status.glyph_for(opts.glyphs)
    };
    let glyph_w = UnicodeWidthChar::width(glyph).unwrap_or(1);
    // Prefix: the tree prefix (spine/space + connector + space, + the indent
    // column) + glyph + 1 space + mark + 1 space
    let prefix_vis = TREE_PREFIX_COLS + usize::from(indent) + glyph_w + 1 + mark_w + 1;
    prefixed_line(
        width,
        prefix_vis,
        || {
            let spine = if tab_active { "▌" } else { " " };
            let indent = if indent { " " } else { "" };
            format!("{spine}{indent}{} {glyph} {mark} {}", branch.glyph(), identity)
        },
        |avail| {
            // Glyph bold on non-idle (matches line 1); mark bold + the stronger dim
            // (vendor-neutral, heavier than the faint idle_text).
            let glyph_color = opts.hues.sgr(status.role());
            let cmd_color = if status == Status::Pending { opts.hues.sgr(Role::Attention) } else { dim_strong };
            // The compact form's `+N` task count is reserved first (like the
            // outcome tag inside `compose_activity`), dropped only when not
            // even one identity column would remain beside it.
            let tag_w = tasks_tag.map_or(0, |t| UnicodeWidthStr::width(t.text.as_str()) + 1);
            let (tasks_tag, tag_w) = match tasks_tag {
                Some(t) if tag_w < avail => (Some(t), tag_w),
                _ => (None, 0),
            };
            let mut activity = compose_activity(identity, pane.outcome(), avail - tag_w, cmd_color, &opts.hues);
            if let Some(t) = tasks_tag {
                let tag_color = if t.failed { opts.hues.sgr(Role::Error) } else { conn_color };
                activity.push(' ');
                activity.push_str(&Seg::new(tag_color, t.text.as_str()).to_string());
            }
            // The glyph carries the status color (bold on non-idle, matching line 1); the
            // mark is the vendor-neutral stronger dim, always bold.
            let glyph_seg = Seg { color: glyph_color, bold: status != Status::Idle, text: glyph.to_string().into() };
            let mark_seg = Seg::bold(dim_strong, mark.to_string());
            format!(
                "{}{} {} {}",
                child_prefix(tab_active, tab_status, branch, indent, conn_color, &opts.hues),
                glyph_seg,
                mark_seg,
                activity,
            )
        },
    )
}

/// Which tree connector a multi-pane child line draws at column 1 (column 2
/// in an indented card).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Branch {
    /// `├` — a child that has more siblings (or a `+N more` line) below it.
    Tee,
    /// `└` — the last *visible* child under the tab (the `+N more` line when
    /// present, otherwise the final pane line).
    Elbow,
}

impl Branch {
    fn glyph(self) -> &'static str {
        match self {
            Branch::Tee => "├",
            Branch::Elbow => "└",
        }
    }
}

/// The [`TREE_PREFIX_COLS`]-column (3) left prefix shared by multi-pane child
/// / `+N more` lines:
///   col 0  — active-tab spine `▌` (status-hued: peach when waiting/error,
///            blue accent otherwise) or a plain space when inactive;
///   col 1  — the tree connector (`├`/`└`), in the muted `conn_color`;
///   col 2  — a separating space before the glyph.
///
/// Holding the connector at a fixed column (1) whether or not the tab is active
/// keeps the glyph aligned at column 3 across all child lines, so the per-line
/// truncation budget is constant (`prefix_vis` in [`emit_pane_line`]). With
/// `indent` a space follows the spine: the connector moves to column 2 and
/// the glyph to column 4.
fn child_prefix(
    active: bool,
    tab_status: Status,
    branch: Branch,
    indent: bool,
    conn_color: &str,
    hues: &Hues,
) -> String {
    let indent = if indent { " " } else { "" };
    format!("{}{indent}{} ", spine_seg(active, tab_status, hues), Seg::new(conn_color, branch.glyph()))
}

/// Measure visible (display) width of a string that may contain ANSI SGR escapes.
pub(crate) fn visible_width(s: &str) -> usize {
    // Measured chunk-wise with the string API, as `truncate` measures — the
    // per-char sum it replaced disagreed on ZWJ/VS16 emoji sequences (which
    // the string API folds and the sanitizer keeps), so a label could fit
    // per `truncate` yet under-pad its card band. ASCII, the common case,
    // is its own length.
    fn text_width(text: &str) -> usize {
        if text.is_ascii() {
            // Printable ASCII is one column each; the line's trailing `\n`
            // (or any other control) is zero.
            text.bytes().filter(|b| !b.is_ascii_control()).count()
        } else {
            // `unicode-width`'s str width charges a column per control
            // character, so measure the printable runs between them —
            // sequences (ZWJ, VS16) never span a control, so folding is
            // preserved.
            text.split(char::is_control).map(UnicodeWidthStr::width).sum()
        }
    }
    let mut parts = s.split('\x1b');
    let mut width = text_width(parts.next().unwrap_or_default());
    for part in parts {
        // This rail emits SGR only: `ESC [ … m`. A stray ESC contributes
        // nothing; its tail is text.
        let text = match part.strip_prefix('[') {
            Some(body) => body.split_once('m').map_or("", |(_, rest)| rest),
            None => part,
        };
        width += text_width(text);
    }
    width
}

/// Emit an ANSI truecolor background escape for a given (r, g, b) triple.
fn tc_bg(c: Rgb) -> String {
    format!("\x1b[48;2;{};{};{}m", c.0, c.1, c.2)
}

/// Emit an ANSI truecolor foreground escape for a given (r, g, b) triple.
fn tc_fg(c: Rgb) -> String {
    format!("\x1b[38;2;{};{};{}m", c.0, c.1, c.2)
}

/// The truecolor surface tint for a card, by class: a flashing row (the
/// flip-to-pending ping) outranks everything else — it's the glance-catcher —
/// then the focused tab, then agent rows (active status), then idle/plain
/// panes as the dimmest surface. Returns an owned ANSI escape string.
fn card_tint(row: &TabRow, theme: &DerivedColors) -> String {
    let rgb = if row.flash {
        theme.surface_flash
    } else if row.active {
        theme.surface_active
    } else if row.display.status.is_active() {
        theme.surface_agent
    } else {
        theme.surface_idle
    };
    tc_bg(rgb)
}

/// Paint a single content line with a truecolor (24-bit) surface background
/// band (`bg`). Terminals without truecolor silently ignore the `48;2;…m`
/// escape (it is well-formed SGR), so the card surface tint is simply absent
/// there — the character grid and the foreground status hues are unaffected.
///
/// Steps:
/// 1. Replace every `RESET` (`\x1b[0m`) in the line with `RESET + bg` so that
///    colored tokens re-arm the background after they reset.
/// 2. Strip the trailing newline (if present), measure, pad to `width`, restore.
/// 3. Wrap: `bg + transformed_line + pad + "\x1b[49m\x1b[0m"`.
///
/// The returned string ends with `\n`.
fn paint_card_line(line: &str, width: usize, bg: &str) -> String {
    const BG_RESET: &str = "\x1b[49m";

    // Strip trailing newline; we'll add it back at the end.
    let bare = line.strip_suffix('\n').unwrap_or(line);
    // Measured on the unpainted text: `bg` and `RESET` are SGR sequences,
    // which `visible_width` skips, so re-arming cannot move the width.
    let pad = width.saturating_sub(visible_width(bare));

    // One buffer, sized for the common shape (a line re-arms once or twice;
    // a busier one grows once) — this runs once per Cards line per frame
    // under the interpreter, where the old replace + repeat + format chain
    // was four allocations and three copies of the line.
    let mut out = String::with_capacity(bare.len() + 3 * bg.len() + pad + BG_RESET.len() + RESET.len() + 1);
    out.push_str(bg);
    // Re-arm bg after every reset token inside the line.
    let mut parts = bare.split(RESET);
    out.push_str(parts.next().unwrap_or_default());
    for part in parts {
        out.push_str(RESET);
        out.push_str(bg);
        out.push_str(part);
    }
    // Pad to fill the band up to `width`.
    out.extend(std::iter::repeat_n(' ', pad));
    out.push_str(BG_RESET);
    out.push_str(RESET);
    out.push('\n');
    out
}

fn target_for_row(row: &TabRow) -> RailTarget {
    RailTarget { tab_position: row.tab_position(), pane_id: None, session: None }
}

/// Produce the identity header lines as raw (unpainted) `Line` values.
/// Returns 0 lines if `!opts.header` or `!has_content` (no rows and no peer
/// tree); 1 line (title only) in Cards density; 2 lines (title + `═` rule)
/// in all other densities. `overflow` is computed by the caller and passed in.
/// The `·N`/`N▲` count is always `rows.len()` — with zero tracked tabs and a
/// peer tree it reads `·0`, which is honest: the header counts local tabs.
///
/// The right slot appends a needs-you badge (`{n}!`, `Role::Attention`, bold)
/// whenever the footer's need-you total is nonzero ([`rail_tally`]: the rows
/// that `Status::needs_you()`, plus the peers' waiting panes with the session
/// tree drawn), space-joined after the census — `·{tabs} {n}!`. Narrow-width
/// priority (`Some(_) if …` guards below, tried top to bottom): the overflow
/// marker always wins over the badge; the badge
/// always wins over the plain census. So a tight budget drops the census
/// first, keeping the badge alone; only once there's no badge (or the
/// overflow marker itself needs the room) does the lone primary token stand,
/// clamped to width.
///
/// `working` drives the header-rule heartbeat: in Compact/
/// Comfortable density (Cards has no `═` rule to carry it) the rule swaps one
/// `═` for a `◆` (`Role::Accent`, bold) at column `now_tick % width`, a pure
/// function of the render tick — see [`header_rule`] and [`render_body`]'s
/// call site for how `working` is derived from `rows`. With the session tree
/// drawn, a peer's agent at work (`BadgeEntry::animating`) beats it too.
fn render_header(rows: &[TabRow], opts: &RenderOpts, overflow: bool, has_content: bool, working: bool) -> Vec<Line> {
    if !opts.header || !has_content {
        return vec![];
    }
    // The `«` cell takes the last column plus one space: every budget below
    // works against the width left of it. Skipped when too narrow to hold it.
    let toggle = opts.sidebar_toggle && opts.width > 2;
    let width = if toggle { opts.width - 2 } else { opts.width };
    let accent = opts.hues.sgr(Role::Accent);
    let attention = opts.hues.sgr(Role::Attention);
    let primary = if overflow { format!("{}▲", rows.len()) } else { format!("·{}", rows.len()) };
    let title = " RADAR";
    let title_w = UnicodeWidthStr::width(title);
    // Title in accent; primary muted (accent when overflowing, so the ▲
    // marker stays loud).
    let primary_color = if overflow { accent } else { opts.hues.sgr(Role::Muted) };
    let (_, need_you) = rail_tally(rows, opts);
    let badge = (need_you > 0).then(|| format!("{}!", need_you));
    // Budget available to the right slot before the title itself has to give
    // up any columns — the priority decision below is made against this,
    // independent of the later title-squeeze clamp.
    let avail = width.saturating_sub(title_w);
    let combined_w = |b: &str| UnicodeWidthStr::width(primary.as_str()) + 1 + UnicodeWidthStr::width(b);
    // The `Seg` run(s) that make up the right slot, in emission order.
    let right_segs: Vec<Seg> = match &badge {
        Some(b) if combined_w(b) <= avail => {
            vec![Seg::new(primary_color, primary.clone()), Seg::bold(attention, format!(" {b}"))]
        }
        // Combined doesn't fit: the overflow marker always wins, but a plain
        // census loses to the badge — drop it and keep the badge alone.
        Some(b) if !overflow => vec![Seg::bold(attention, b.clone())],
        _ => vec![Seg::new(primary_color, primary.clone())],
    };
    let plain_right: String = right_segs.iter().map(|s| s.text.as_ref()).collect();
    let right_full_w = UnicodeWidthStr::width(plain_right.as_str());
    let right_w = right_full_w.min(width);
    // At extreme-narrow widths the gap can be 0 (no `.max(1)`) so the
    // assembled visible content never exceeds `width`.
    let gap = width.saturating_sub(title_w + right_w);
    // Clamp visible portions to width before assembling the ANSI line.
    let title_budget = width.saturating_sub(right_w + gap);
    let title_clamped = truncate(title, title_budget);
    let right_rendered = if right_full_w > width {
        // Extreme-narrow clamp: the composite doesn't even fit alone — fall
        // back to one plain (uncolored-per-segment) truncated run, same as
        // the pre-badge single-token clamp.
        Seg::new(primary_color, truncate(&plain_right, right_w)).to_string()
    } else {
        right_segs.into_iter().map(|s| s.to_string()).collect::<String>()
    };
    let mut title_line = String::new();
    title_line.push_str(&format!("{}{}{}", Seg::new(accent, title_clamped), " ".repeat(gap), right_rendered,));
    if toggle {
        title_line.push_str(&format!(" {}", Seg::new(accent, "«")));
    }
    let hotspot = toggle.then(|| (opts.width - 1, HotspotAction::ToggleSidebar));

    let mut lines = vec![Line::new(title_line, None, LineBg::Rail).with_hotspot(hotspot)];
    // Header line 2: rule across the full width — only in non-Cards densities.
    if opts.density != Density::Cards {
        // A peer's agent at work beats the rule too (ICH-693), folded or cut
        // off below. The rule then carries the peer mark: no local state
        // explains its motion, so only a paint that puts it on screen keeps
        // the timer armed (`PluginRuntime::peer_spin`), at the tick's pace.
        let peer_working = opts.shows_peer_tree() && opts.badge.iter().any(|e| e.animating);
        let spin = if peer_working { PeerSpin::Beat } else { PeerSpin::Still };
        lines.push(
            Line::new(
                format!("{}\n", header_rule(opts.width, opts.now_tick, working || peer_working, accent)),
                None,
                LineBg::Rail,
            )
            .with_spin(spin),
        );
    }
    // The one fact `header_lines` states independently (it must, for the body
    // budget — see its doc) re-checked against what was actually emitted.
    debug_assert_eq!(
        lines.len(),
        header_lines(opts.header, opts.density, has_content),
        "render_header and header_lines disagree on the header's span"
    );
    lines
}

/// The header rule (`═` × width), or — while `working` is true — the same
/// rule with one column swapped for a bold-accent `◆` at `now_tick % width`:
/// three `Seg`s (`═`×pos, `◆`, `═`×rest) so the heartbeat is purely additive
/// over the plain rule's layout, exactly like every other colored token in
/// this file. Pure function of `now_tick`: no state, just a different column
/// each tick, wrapping at `width`. `width == 0` degenerates to an empty rule
/// (nothing to place the diamond in) — `render_rail` never calls with 0
/// (`cols.max(1)`), but this stays total rather than panicking if a test does.
fn header_rule(width: usize, now_tick: u64, working: bool, accent: &str) -> String {
    if !working || width == 0 {
        return Seg::new(accent, "═".repeat(width)).to_string();
    }
    let pos = (now_tick % width as u64) as usize;
    let before = "═".repeat(pos);
    let after = "═".repeat(width - pos - 1);
    format!("{}{}{}", Seg::new(accent, before), Seg::bold(accent, "◆"), Seg::new(accent, after),)
}

/// The cross-session badge: one line per session `Sessions::badge()` tracks
/// (by name, per its ordering contract — this function trusts that order
/// and does not re-sort) — the headings only; with `session_tree` on,
/// [`render_peer_children`] draws each peer's tree and `render_body` splits
/// the headings around the local cards (see the separator note below).
/// Renders ZERO lines when `entries.len() <= 1` — only the current
/// session, or no other session reported by Zellij yet — so the feature is
/// invisible until there's genuinely something cross-session to show, and
/// every existing single-session snapshot/test stays byte-identical (the
/// badge is additive, never a subtraction from the render surface).
///
/// The current session's own line carries NO click target at all — you
/// can't "switch to" the session you're already in, and unlike a peer line
/// there is no `attention_tab_position` to jump to either — so its `Line`
/// gets `None`, exactly like a header line. Every peer line targets that
/// peer via [`RailTarget::for_session`], which bakes in `tab_position` NOW
/// (at line-build time, from the entry's `attention_tab_position`) rather
/// than leaving `mouse_click` to re-derive it later against a badge that may
/// have moved on by the time the click lands.
///
/// Text is `name` plus, only when nonzero, a running count and an attention
/// count — each paired with the SAME glyph the per-tab rows already use for
/// that status (`Status::Running`/`Status::Pending`, run through
/// `opts.glyphs`) rather than inventing a parallel icon vocabulary the nerd/
/// plain config wouldn't know about. Peer labels render in `idle_text`, so
/// the badge reads as a status strip, not a second row of cards; a peer
/// that is `selected` (the pending Alt+[/] cycle target) renders
/// bold+accent. With `session_tree` on, a peer's `▸`/`▾` fold button is
/// accent, selected or not. The current line — marker and label — takes one color,
/// `current_role`: the active-tab spine's color (`spine_role`, chosen by
/// `render_body`), so "you are here" reads at a glance and carries the
/// local alarm like the spine does. Selected, the current label is bold in
/// that same color, keeping the line one color.
///
/// A trailing blank separator line closes the block (live-use feedback: the
/// badge read as glued to the first card below it without one) — appended
/// HERE, inside the same early-return guard, rather than by the `render_body`
/// caller: entries.len() <= 1 already returns zero lines above, so tying the
/// spacer to that same guard is how "spacer only when the badge itself
/// emitted lines" stays a single fact instead of two functions agreeing on
/// it. It rides through the same `Vec<Line>` as every other badge line (empty
/// text via `Line::new`, no click target, `LineBg::Rail` — the same class the
/// per-entry lines use): one line per entry in `entries` order, then the
/// separator. `render_body` relies on that shape to split the lines — the
/// whole block above the cards by default, or with `session_tree` the
/// earlier peer headings and the current heading above them and the later
/// peer headings plus separator below —
/// and reserves every heading it keeps (`badge_heading_lines`) out of the
/// body budget; headings sorting before the current one may be dropped so the
/// current line stays on the rail, and a pending cycle selection the overflow
/// would hide takes the first row (sorting before the current one) or the
/// last (sorting after it).
fn render_session_badge(entries: &[BadgeEntry], opts: &RenderOpts, current_role: Role) -> Vec<Line> {
    if entries.len() <= 1 {
        return vec![];
    }
    let width = opts.width;
    let idle = tc_fg(opts.theme.idle_text);
    let accent = opts.hues.sgr(Role::Accent);
    let current = opts.hues.sgr(current_role);
    let running_glyph = Status::Running.glyph_for(opts.glyphs);
    let attention_glyph = Status::Pending.glyph_for(opts.glyphs);
    let mut lines: Vec<Line> = entries
        .iter()
        .map(|entry| {
            let mut label = entry.name.clone();
            if entry.running > 0 {
                label.push_str(&format!(" {}{}", entry.running, running_glyph));
            }
            if entry.attention > 0 {
                label.push_str(&format!(" {}{}", entry.attention, attention_glyph));
            }
            // A `•` marks "you are here" on the current line, independent
            // of `selected` — a plain space keeps every other line's label
            // aligned under it. With `session_tree` on the fold button takes
            // that column on every line: `▸` collapsed, `▾` expanded, the
            // current one still in the current line's color.
            let marker = match (opts.session_tree, entry.collapsed, entry.is_current) {
                (true, true, _) => "▸",
                (true, false, _) => "▾",
                (false, _, true) => "•",
                (false, _, false) => " ",
            };
            const PREFIX_VIS: usize = 2; // marker + its separating space
            let text = prefixed_line(
                width,
                PREFIX_VIS,
                || format!("{marker} {label}"),
                |avail| {
                    let clamped = truncate(&label, avail);
                    let color = if entry.is_current {
                        current
                    } else if entry.selected {
                        accent
                    } else {
                        &idle
                    };
                    let label_seg = if entry.selected { Seg::bold(color, clamped) } else { Seg::new(color, clamped) };
                    // A peer's fold button is accent; without the tree its
                    // alignment space stays `idle`, so the output is byte-stable.
                    let marker_color = if entry.is_current {
                        current
                    } else if opts.session_tree {
                        accent
                    } else {
                        &idle
                    };
                    format!("{} {}", Seg::new(marker_color, marker), label_seg)
                },
            );
            let target = (!entry.is_current).then(|| RailTarget {
                pane_id: entry.attention_pane_id,
                ..RailTarget::for_session(entry.name.clone(), entry.attention_tab_position)
            });
            // Only the button's cell folds; the rest of a peer line still switches.
            let fold = (opts.session_tree && width > 0)
                .then(|| (0, HotspotAction::ToggleSession { name: entry.name.clone(), expand: entry.collapsed }));
            Line::new(text, target, LineBg::Rail).with_hotspot(fold)
        })
        .collect();
    lines.push(Line::new("\n".to_string(), None, LineBg::Rail));
    lines
}

/// The lines of a peer's tree that a cut keeps last (`render_peer_children`):
/// each pane not Idle, plus the line of each tab holding one.
fn peer_live_lines(entry: &BadgeEntry) -> usize {
    entry
        .tabs
        .iter()
        .map(|tab| tab.panes.iter().filter(|p| Status::from_wire(&p.status) != Status::Idle).count())
        .map(|live| live + usize::from(live > 0))
        .sum()
}

/// A peer pane's status, its glyph and how the glyph animates. A Running pane
/// takes the local faces ([`running_glyph`]): a steady kind holds its mark,
/// any other spins and eases after [`EASE_AFTER_TICKS`] seconds of work. The
/// ease reads the wall clock (`since_s`), where a local pane counts the ticks
/// since this instance first saw it.
fn peer_face(pane: &SummaryPane, opts: &RenderOpts) -> (Status, char, PeerSpin) {
    let status = Status::from_wire(&pane.status);
    if status != Status::Running {
        (status, status.glyph_for(opts.glyphs), PeerSpin::Still)
    } else if Kind::from_source(&pane.kind).is_steady() {
        (status, SERVICE_GLYPH, PeerSpin::Still)
    } else {
        let eased = opts.now_epoch_s.saturating_sub(pane.since_s) > EASE_AFTER_TICKS;
        let spin = if eased { PeerSpin::Eased } else { PeerSpin::Full };
        (status, spin_face(opts, eased), spin)
    }
}

/// Where a click on a line of peer `entry`'s `tab` lands: `pane_id` focuses
/// that pane in the peer; only without one does the tab position steer.
fn peer_target(entry: &BadgeEntry, tab: &SummaryTab, pane_id: Option<u32>) -> RailTarget {
    let tab_position = if pane_id.is_some() { None } else { tab.position };
    RailTarget { pane_id, ..RailTarget::for_session(entry.name.clone(), tab_position) }
}

/// A peer tab line's target: its first pane, or its previewed first pane.
fn peer_tab_target(entry: &BadgeEntry, tab: &SummaryTab) -> RailTarget {
    peer_target(entry, tab, tab.panes.first().and_then(|p| p.pane_id).or(tab.focus_pane))
}

/// A peer tab line's face: the most severe pane picks the glyph; among
/// Running panes a spinning one outranks a steady one, as in a local tab
/// (`rollup::roll_up`).
fn peer_tab_face(tab: &SummaryTab, opts: &RenderOpts) -> (Status, char, PeerSpin) {
    tab.panes.iter().map(|pane| peer_face(pane, opts)).max_by_key(|&(status, _, spin)| (status, spin)).unwrap_or((
        Status::Idle,
        Status::Idle.glyph_for(opts.glyphs),
        PeerSpin::Still,
    ))
}

/// A peer session's read-only tab tree (from `GlobalAttentionUpdate` and the
/// peer's preview, `sessions::merge`): one line per tab, then one per listed
/// pane under it, at most `budget`
/// lines in tree order. Every line targets the peer session at that tab.
/// Local tabs never come through here — they render as full cards.
///
/// A pane line that is not Idle takes the local pane line's colors
/// (`emit_pane_line`); a tab line colors its glyph alone, by its most severe
/// pane; an Idle line recedes whole into `idle_text`.
///
/// A tab line has no connector: its glyph sits at column 2 (`  ○ name`),
/// under the heading's name. A pane line draws its connector at column 2 and
/// its glyph at column 4 (`  └ ○ ⦿ label`). Connectors are judged on what is
/// SHOWN: when `budget` cuts the tree, the last visible pane of a tab takes
/// `└`, so a clipped tree never ends on a dangling `├`.
///
/// With `rules`, a `tab_rule` line goes before every tab line but the first.
/// The rules are on top of `budget`: `render_body` grants them only to a
/// tree shown whole, out of rows no content needs.
fn render_peer_children(entry: &BadgeEntry, budget: usize, rules: bool, opts: &RenderOpts) -> Vec<Line> {
    let width = opts.width;
    let idle = tc_fg(opts.theme.idle_text);
    let dim_strong = tc_fg(opts.theme.dim_strong);
    let cols = |c: char| UnicodeWidthChar::width(c).unwrap_or(1);
    // Tree order, clipped: `(tab, None)` is a tab line, `(tab, Some(pane))`
    // one of its pane lines.
    let mut shown: Vec<(usize, Option<usize>)> = entry
        .tabs
        .iter()
        .enumerate()
        .flat_map(|(t, tab)| std::iter::once((t, None)).chain((0..tab.panes.len()).map(move |p| (t, Some(p)))))
        .collect();
    // Under a cut, idle lines go first, from the last, so a pane waiting on
    // the user stays on screen: idle pane lines, then the lines of all-idle
    // tabs, which by then have no pane line left under them.
    let is_idle_wire = |status: &str| Status::from_wire(status) == Status::Idle;
    let mut excess = shown.len().saturating_sub(budget);
    for pane_lines in [true, false] {
        let mut i = shown.len();
        while excess > 0 && i > 0 {
            i -= 1;
            let (t, pane) = shown[i];
            let tab = &entry.tabs[t];
            let is_idle = match pane {
                Some(p) => is_idle_wire(&tab.panes[p].status),
                None => tab.panes.iter().all(|p| is_idle_wire(&p.status)),
            };
            if pane.is_some() == pane_lines && is_idle {
                shown.remove(i);
                excess -= 1;
            }
        }
    }
    shown.truncate(budget);
    shown
        .iter()
        .enumerate()
        .flat_map(|(i, &(t, pane))| {
            let tab = &entry.tabs[t];
            let target = match pane {
                Some(p) => peer_target(entry, tab, tab.panes[p].pane_id),
                None => peer_tab_target(entry, tab),
            };
            let (text, glyph, spin) = match pane {
                None => {
                    let (status, glyph, spin) = peer_tab_face(tab, opts);
                    let label = format!("{glyph} {}", tab.name);
                    let plain = || format!("  {label}");
                    let text = if status == Status::Idle {
                        prefixed_line(width, 2, plain, |avail| {
                            format!("  {}", Seg::new(&idle, truncate(&label, avail)))
                        })
                    } else {
                        prefixed_line(width, 2 + cols(glyph) + 1, plain, |avail| {
                            format!(
                                "  {} {}",
                                Seg::bold(opts.hues.sgr(status.role()), glyph.to_string()),
                                Seg::new(&idle, truncate(&tab.name, avail)),
                            )
                        })
                    };
                    (text, glyph, spin)
                }
                Some(p) => {
                    let pane = &tab.panes[p];
                    let last_in_tab = !matches!(shown.get(i + 1), Some(&(next, Some(_))) if next == t);
                    let branch = if last_in_tab { "└" } else { "├" };
                    let (status, glyph, spin) = peer_face(pane, opts);
                    let mark = Kind::from_source(&pane.kind).mark(opts.glyphs);
                    let label = format!("{glyph} {mark} {}", pane.label);
                    let plain = || format!("  {branch} {label}");
                    let text = if status == Status::Idle {
                        prefixed_line(width, 4, plain, |avail| {
                            format!("  {branch} {}", Seg::new(&idle, truncate(&label, avail)))
                        })
                    } else {
                        let text_color =
                            if status == Status::Pending { opts.hues.sgr(Role::Attention) } else { &dim_strong };
                        prefixed_line(width, 4 + cols(glyph) + 1 + cols(mark) + 1, plain, |avail| {
                            format!(
                                "  {branch} {} {} {}",
                                Seg::bold(opts.hues.sgr(status.role()), glyph.to_string()),
                                Seg::bold(&dim_strong, mark.to_string()),
                                Seg::new(text_color, truncate(&pane.label, avail)),
                            )
                        })
                    };
                    (text, glyph, spin)
                }
            };
            // A line too narrow for its glyph draws no spinner to tick for.
            let spin = if text.contains(glyph) { spin } else { PeerSpin::Still };
            let rule = (rules && i > 0 && pane.is_none()).then(|| tab_rule(opts));
            rule.into_iter().chain(std::iter::once(Line::new(text, Some(target), LineBg::Rail).with_spin(spin)))
        })
        .collect()
}

/// The lines of a peer's tree shown whole: one per tab, one per listed pane
/// (`render_peer_children` before any cut).
fn peer_tree_lines(entry: &BadgeEntry) -> usize {
    entry.tabs.iter().map(|tab| 1 + tab.panes.len()).sum()
}

/// Produce the idle-strip line as a raw (unpainted) `Line` value.
/// Returns 0 lines if `strip_folded == 0`; else 1 line tagged `LineBg::Rail`.
/// `indent` (the indented cards above it) starts the text at column 2.
fn render_strip(strip_folded: usize, opts: &RenderOpts, indent: bool) -> Vec<Line> {
    if strip_folded == 0 {
        return vec![];
    }
    let label = format!("+{} idle ▾", strip_folded);
    let accent = opts.hues.sgr(Role::Accent);
    let lead = if indent { "  " } else { "" };
    let text = prefixed_line(
        opts.width,
        lead.len(),
        || format!("{lead}{label}"),
        |avail| format!("{lead}{}", Seg::new(accent, truncate(&label, avail))),
    );
    vec![Line::new(text, None, LineBg::Rail)]
}

/// Header + one card block per kept row + idle strip — everything in
/// `render_rail` EXCEPT the bottom region (spec §9). Split out so the bottom
/// region's `leftover` can be measured against this body's real footprint,
/// and so a test harness can ask "how tall is this session's content alone"
/// (see `body_line_count`) without triggering the pinned-footer fill.
fn render_body(rows: &[TabRow], opts: &RenderOpts) -> Vec<Line> {
    let width = opts.width;
    let cards = opts.density == Density::Cards;
    let rail = tc_bg(opts.theme.rail_bg);
    // Zero tabs with a peer tree still has something to show (header +
    // badge + bottom region, no cards) — the header must not vanish just
    // because `rows` is empty.
    let has_content = !rows.is_empty() || opts.shows_peer_tree();

    // Built (and its line count reserved out of `body_budget`) BEFORE
    // `plan_layout` runs, exactly like `header_lines` above it — otherwise
    // overflow folding would plan against a taller budget than the rows
    // actually get once the badge lines land above them, and the final
    // `flat.truncate(opts.height)` in `render_rail` would silently eat into
    // the footer/last row rather than the folding math accounting for it.
    //
    // The session tree splits the badge around the local cards, keeping the
    // badge's name order: peers sorting before the CURRENT session render
    // above its heading, the current heading sits right above the cards (it
    // heads its own cards), and the peers after it — plus the trailing
    // separator — follow them. The current heading is found by `is_current`,
    // never by position: until the own session name is known, the badge can
    // hold only peers, none of them may head the local cards, and all of
    // them follow the cards. Headings (one line per entry, then the
    // separator, in `entries` order) are reserved once kept — only those
    // sorting before the current one can be dropped (below); peer *children* are
    // not — they take only what's left once the cards and bottom region have
    // theirs (below).
    //
    // With `session_tree` off the badge stays one compact block — every
    // heading, then the separator — above the cards, and no peer children.
    let mut top_badge: Vec<Line> = Vec::new();
    let mut peers_above: Vec<(Line, &BadgeEntry)> = Vec::new();
    let mut peer_headings: Vec<(Line, &BadgeEntry)> = Vec::new();
    let current = opts.badge.iter().position(|e| e.is_current);
    let mut past_current = current.is_none();
    // Headings sit right under the header and the final truncation cuts from
    // the bottom, so when more headings sort before the current one than fit
    // under the header, drop the earliest of them: the `•` line then lands
    // on the last row instead of falling off the rail. Each heading drops
    // with its own target, so lockstep holds.
    //
    // With the peer tree drawn, consecutive sessions are split by one
    // `section_rule` line, so each heading above the current one costs two
    // rows: `room` counts heading slots, not rows.
    let tree = opts.shows_peer_tree();
    let rows_under_header = opts.height.saturating_sub(header_lines(opts.header, opts.density, has_content));
    let room = if tree { rows_under_header.div_ceil(2) } else { rows_under_header };
    let mut skip = current.filter(|&i| room > 0 && i >= room).map_or(0, |i| i + 1 - room);
    // A pending cycle selection the overflow would hide (needs two rows: with
    // one, `•` wins) keeps its row: above the current line it takes the first
    // row and the window gives up one heading; below it, the window shrinks
    // by one and the selection takes the last row, the headings in between
    // giving way.
    let selected = opts.badge.iter().position(|e| e.selected).filter(|_| room >= 2);
    let above = selected.filter(|&s| s < skip);
    let below = selected.zip(current).filter(|&(s, c)| s > c && s >= skip + room);
    let mut end = usize::MAX;
    if above.is_some() {
        skip += 1;
    } else if let Some((_, c)) = below {
        skip = (c + 2).saturating_sub(room);
        end = skip + room - 1;
    }
    let pinned = above.or(below.map(|(s, _)| s));
    let kept = |i: &usize| (*i >= skip && *i < end) || Some(*i) == pinned;
    // The current heading wears the active-tab spine's color; with no active
    // tab known, `spine_role`'s default (accent).
    let current_role = rows.iter().find(|r| r.active).map_or(Role::Accent, |r| spine_role(r.display.status));
    let mut headings = render_session_badge(&opts.badge, opts, current_role)
        .into_iter()
        .enumerate()
        .filter(|(i, _)| kept(i))
        .map(|(_, line)| line);
    for entry in opts.badge.iter().enumerate().filter(|(i, _)| kept(i)).map(|(_, e)| e) {
        let Some(line) = headings.next() else { break };
        if entry.is_current || !opts.session_tree {
            past_current |= entry.is_current;
            top_badge.push(line);
        } else if past_current {
            peer_headings.push((line, entry));
        } else {
            peers_above.push((line, entry));
        }
    }
    let mut badge_spacer = headings.next();
    if !opts.session_tree {
        top_badge.extend(badge_spacer.take());
    }
    let badge_heading_lines =
        peers_above.len() + top_badge.len() + peer_headings.len() + usize::from(badge_spacer.is_some());

    // The current session's `▾` folded: no local cards (nor the idle strip
    // that sums them up), while its heading, the header and the bottom region
    // stay. Only while the badge draws, so the `▸` that unfolds is on screen.
    let folded = opts.session_tree && opts.badge.len() > 1 && opts.badge.iter().any(|e| e.is_current && e.collapsed);
    let card_rows: &[TabRow] = if folded { &[] } else { rows };
    // Under the current session's heading (the tree draws it in `top_badge`
    // alone) the cards and the idle strip indent one column, so the heading
    // reads as their parent like a peer's heading over its tree.
    let indent = tree && !top_badge.is_empty();
    let (mut blocks, metas): (Vec<Vec<Line>>, Vec<RowMeta>) = card_rows
        .iter()
        .map(|r| {
            let (block, task_lines) = render_row_form(r, opts, false, indent);
            let meta =
                RowMeta { status: r.display.status, full_lines: block.len(), compact_lines: block.len() - task_lines };
            (block, meta)
        })
        .unzip();
    // One `section_rule` between consecutive sessions, reserved like the
    // headings. The local section is the current heading plus its cards; it
    // has neither while folded before the own name is known.
    let local_section = !top_badge.is_empty() || !card_rows.is_empty();
    let section_rules =
        if tree { (peers_above.len() + usize::from(local_section) + peer_headings.len()).saturating_sub(1) } else { 0 };
    let body_budget = rows_under_header.saturating_sub(badge_heading_lines + section_rules);
    // A peer right under the last card takes a rule instead of that card's
    // gap, and the rule is already reserved: the cards plan with that gap's
    // row back. With the idle strip in between the gap stays above the
    // strip, and with no gap at all there is nothing to give back, so they
    // plan again on the plain budget.
    let peer_follows = tree && !peer_headings.is_empty();
    let drops_gap = |(plan, strip_folded, spacing): &(Vec<(usize, usize)>, usize, CardSpacing)| {
        peer_follows && *strip_folded == 0 && spacing.gap > 0 && !plan.is_empty()
    };
    let mut planned = plan_layout(&metas, body_budget + usize::from(peer_follows), opts.density);
    if peer_follows && !drops_gap(&planned) {
        planned = plan_layout(&metas, body_budget, opts.density);
    }
    let drop_last_gap = drops_gap(&planned);
    let (plan, strip_folded, spacing) = planned;
    // Peer children are the lowest-priority lines on the rail: they get only
    // what the planned cards (+ gaps + idle strip) and the footer leave
    // over, so a peer's tree can never fold a local tab or push the footer
    // off the rail.
    let cards_lines = plan.iter().map(|&(_, b)| b).sum::<usize>() + spacing.gap * plan.len()
        - usize::from(drop_last_gap)
        + usize::from(strip_folded > 0);
    let child_budget = body_budget.saturating_sub(cards_lines + footer_len(opts));
    // Each peer's share of `child_budget`, in drawing order (the peers above
    // the current session, then the ones after it): earlier peers fill
    // first, and every kept heading renders. The live lines of the later
    // peers are held back first, so an earlier peer's idle lines never take
    // the room a later peer's waiting pane needs. A tree cut to `budget`
    // shows exactly `budget` lines (`render_peer_children`).
    let peers: Vec<&BadgeEntry> = peers_above.iter().chain(&peer_headings).map(|&(_, e)| e).collect();
    let mut later_live: usize = peers.iter().map(|e| peer_live_lines(e)).sum();
    let mut spare = child_budget;
    let peer_lines: Vec<usize> = peers
        .iter()
        .map(|e| {
            let own_live = peer_live_lines(e);
            later_live -= own_live;
            let budget = spare.saturating_sub(later_live).max(own_live.min(spare));
            let lines = peer_tree_lines(e).min(budget);
            spare -= lines;
            lines
        })
        .collect();
    // The tab lines come last, out of `spare`: the rows every content line
    // (cards, idle strip, footer, peer trees) leaves over. The local cards
    // first, then each peer tree in drawing order, every section all or
    // none, stopping at the first section that does not fit, so with the
    // same content shown a taller rail never takes a line away (a row more
    // that unfolds idle tabs out of the strip goes to them, not to the
    // lines). Between two cards with a gap the line
    // takes the gap's row and costs nothing; a peer tree takes lines only
    // when shown whole.
    let mut fits = opts.tab_separator;
    let mut grant = |tabs: usize, cost: usize| {
        if tabs < 2 || !fits {
            return false;
        }
        fits = cost <= spare;
        if fits {
            spare -= cost;
        }
        fits
    };
    let local_rules = grant(plan.len(), if spacing.gap > 0 { 0 } else { plan.len().saturating_sub(1) });
    let peer_rules: Vec<bool> = peers
        .iter()
        .zip(&peer_lines)
        .map(|(e, &lines)| {
            let whole = lines == peer_tree_lines(e);
            grant(e.tabs.len(), if whole { e.tabs.len().saturating_sub(1) } else { usize::MAX })
        })
        .collect();
    let overflow = plan.len() < card_rows.len();
    // Drives the header-rule heartbeat — a plain `any()`, not a
    // count, so it's a distinct question from `footer_tally`'s "how many are
    // working" tally computed later in `render_bottom`; the two live in
    // separate pipeline stages (body vs. bottom region) and sharing one
    // number across that seam would cost more plumbing than the one `filter`
    // it saves. Two gates: the tab's HEADLINE is Running (a needs-you tab
    // with a working sibling keeps a calm rule — attention outranks motion),
    // and `TabDisplay::animating` — the canonical cadence term
    // (`TrackedObservation::animating`), so the sweep only marches for work
    // the timer actually animates: a rail whose only Running rows are
    // services (steady `■`, no Fast cadence) must not draw a sweep that
    // would only teleport once per Slow fire — motion promises bounded work
    // (`docs/activity-model.md` §1). The footer tally deliberately stays
    // Status-only — "1 working" for an up dev server is honest English, and
    // a count is not an animation. This is the local half: `render_header`
    // adds the peers' agents from the badge.
    let working = rows.iter().any(|r| r.display.status == Status::Running && r.display.animating);

    let mut flat: Vec<Line> = Vec::new();

    // Header.
    for line in render_header(rows, opts, overflow, has_content, working) {
        flat.push(paint_if_cards(line, cards, width, &rail));
    }

    // Peer sessions (in badge order: by name), each heading followed by its
    // share of the tab tree and, when granted, its tab lines (above).
    let mut shares = peer_lines.into_iter().zip(peer_rules);
    let mut peer_block = |(heading, entry): (Line, &BadgeEntry)| {
        let (budget, rules) = shares.next().unwrap_or_default();
        let children = render_peer_children(entry, budget, rules, opts);
        std::iter::once(heading)
            .chain(children)
            .map(|line| paint_if_cards(line, cards, width, &rail))
            .collect::<Vec<_>>()
    };

    // Every session drawn after the first opens with the rule (tree on only).
    // On the rail's last row the session under it is cut off (`render_rail`
    // truncates from the bottom), so a blank row stands in for a rule that
    // would split nothing.
    let rule = tree.then(|| paint_if_cards(section_rule(opts), cards, width, &rail));
    let blank = paint_if_cards(bottom_filler(), cards, width, &rail);
    let mut sections = 0usize;
    let mut open_section = |flat: &mut Vec<Line>| {
        if sections > 0 {
            let last_row = flat.len() + 1 == opts.height;
            flat.extend(rule.as_ref().map(|rule| if last_row { blank.clone() } else { rule.clone() }));
        }
        sections += 1;
    };

    // Tree on: the peers sorting before the current session, then the
    // current session heading its own live tab cards, then the peers after
    // it (below). Tree off: the whole compact badge block, as before the tree.
    for block in peers_above {
        open_section(&mut flat);
        flat.extend(peer_block(block));
    }
    if !top_badge.is_empty() || !plan.is_empty() || strip_folded > 0 {
        open_section(&mut flat);
    }
    for line in top_badge {
        flat.push(paint_if_cards(line, cards, width, &rail));
    }

    // Body: one card block per kept row. The inter-card gap is the same
    // rail-based blank on every row, so it is painted once and cloned.
    let active_child = tc_bg(opts.theme.surface_agent);
    let focused_child = tc_bg(opts.theme.surface_active);
    let mut gap = paint_if_cards(Line::new("\n".to_string(), None, LineBg::Rail), cards, width, &rail);
    gap.bg = LineBg::None;
    for (n, &(i, budget)) in plan.iter().enumerate() {
        let row = &card_rows[i];
        // Resolve a raw line's surface through the one `Surfaces` map by
        // consuming the complete `Line`. Metadata such as targets and hotspots
        // rides inside the value, so Cards finalization cannot forget it when
        // `Line` grows another lockstep field. Outside Cards density nothing
        // paints, so the map is never built at all.
        let surfaces = cards.then(|| Surfaces {
            rail: &rail,
            card: card_tint(row, &opts.theme),
            active_child: &active_child,
            focused_child: &focused_child,
        });
        let finalize = |line: Line| -> Line {
            let mut line = match surfaces.as_ref().and_then(|s| line.bg.escape(s)) {
                Some(esc) => line.painted(width, esc),
                None => line,
            };
            line.bg = LineBg::None;
            line
        };

        // A card planned below its full height with task lines to shed takes
        // its compact form (tasks folded into a `+N` tag) before any further
        // squeeze; the planner counted exactly its `compact_lines`.
        if budget < metas[i].full_lines && metas[i].compact_lines < metas[i].full_lines {
            let (compact, task_lines) = render_row_form(row, opts, true, indent);
            debug_assert_eq!((compact.len(), task_lines), (metas[i].compact_lines, 0));
            blocks[i] = compact;
        }
        // content (truncated to the planned budget == today's compression).
        // Each block is consumed exactly once — `plan` indexes are unique.
        // A squeezed card sheds its idle pane lines first, from the last, so
        // a pane that needs the user keeps its line; then it cuts from the end.
        let mut block = std::mem::take(&mut blocks[i]);
        let idle_pane_line = |line: &Line| {
            let id = line.target.as_ref().and_then(|t| t.pane_id);
            row.display.panes.iter().any(|p| Some(p.pane_id()) == id && p.render_status() == Status::Idle)
        };
        let mut excess = block.len().saturating_sub(budget);
        let mut j = block.len();
        while excess > 0 && j > 0 {
            j -= 1;
            if idle_pane_line(&block[j]) {
                block.remove(j);
                excess -= 1;
            }
        }
        for line in block.into_iter().take(budget) {
            flat.push(finalize(line));
        }

        // gap external separation (dark panel base in Cards). Between two
        // cards the tab line takes the gap's row, or a row of its own when
        // there is no gap (`local_rules` paid for it).
        let last = n + 1 == plan.len();
        let mut gaps = if drop_last_gap && last { 0 } else { spacing.gap };
        if local_rules && !last {
            flat.push(paint_if_cards(tab_rule(opts), cards, width, &rail));
            gaps = gaps.saturating_sub(1);
        }
        for _ in 0..gaps {
            flat.push(gap.clone());
        }
    }

    // Idle strip — directly under the local cards it summarizes, before any
    // peer tree, so the folded count never reads as a peer's.
    for line in render_strip(strip_folded, opts, indent) {
        flat.push(paint_if_cards(line, cards, width, &rail));
    }

    for block in peer_headings {
        open_section(&mut flat);
        flat.extend(peer_block(block));
    }
    if let Some(line) = badge_spacer {
        flat.push(paint_if_cards(line, cards, width, &rail));
    }

    flat
}

/// Test-only: the height `render_rail` needs to show every row (+ idle strip)
/// with no overflow folding and no bottom region (leftover 0) at this
/// width/density — i.e. the session's "natural" content height. `opts.height`
/// only needs to be large enough to avoid overflow folding; the result is
/// otherwise independent of it. The reference-doc harness uses this to
/// preserve pre-footer scenario heights: passing a merely-large height (the
/// old "enough to fit" sentinel) would now land in the bottom region's
/// unbounded-filler branch.
///
/// Counted without `tab_separator`: a tab line that costs a row of its own
/// needs rows past the footer's, so at the content-only height the rail
/// draws none and the count stays a fixed point (lines in place of gaps
/// cost nothing, so they draw there too).
#[cfg(test)]
pub(crate) fn body_line_count(rows: &[TabRow], opts: &RenderOpts) -> usize {
    render_body(rows, &RenderOpts { tab_separator: false, ..opts.clone() }).len()
}

/// One filler line: blank, rail-based, click-inert: the bottom region's pad.
fn bottom_filler() -> Line {
    Line::new("\n".to_string(), None, LineBg::Rail)
}

/// The line between two sessions of the peer tree: a full-width `─` in the
/// border's muted gray, click-inert.
fn section_rule(opts: &RenderOpts) -> Line {
    Line::new(format!("{}\n", Seg::new(opts.hues.sgr(Role::Muted), "─".repeat(opts.width))), None, LineBg::Rail)
}

/// The line between two tabs (`tab_separator`): a full-width `─` a step
/// darker than `section_rule` (`Hues::tab_rule`), click-inert.
fn tab_rule(opts: &RenderOpts) -> Line {
    Line::new(format!("{}\n", Seg::new(opts.hues.tab_rule(), "─".repeat(opts.width))), None, LineBg::Rail)
}

/// The footer's top rule: a full-width ghost-colored `─` line.
fn footer_rule(opts: &RenderOpts) -> Line {
    let ghost = tc_fg(opts.theme.idle_text);
    Line::new(format!("{}\n", Seg::new(&ghost, "─".repeat(opts.width))), None, LineBg::Rail)
}

/// The footer's bottom hint line: "alt-[n] jump", clamped to width. Starts at
/// column 0 like the tally above it — a hand-tuned leading space here once put
/// the two footer lines one column out of step.
fn footer_hint(opts: &RenderOpts) -> Line {
    let idle = tc_fg(opts.theme.idle_text);
    Line::new(format!("{}\n", Seg::new(&idle, truncate("alt-[n] jump", opts.width))), None, LineBg::Rail)
}

/// The rail's `(working, need_you)` totals, the one count behind the footer
/// tally and the header's `{n}!` badge (ICH-786): tabs by headline, plus each
/// peer session row's `running` and `attention` while the session tree is
/// drawn, folded peers included. The current session's own row is left out:
/// its tabs are the local rows.
fn rail_tally(rows: &[TabRow], opts: &RenderOpts) -> (usize, usize) {
    let peers = opts.badge.iter().filter(|e| opts.shows_peer_tree() && !e.is_current);
    let (peer_working, peer_need_you) = peers.fold((0, 0), |(r, a), e| (r + e.running, a + e.attention));
    let working = rows.iter().filter(|r| r.display.status == Status::Running).count() + peer_working;
    let need_you = rows.iter().filter(|r| r.display.status.needs_you()).count() + peer_need_you;
    (working, need_you)
}

/// The footer's tally line: `{n} working · {m} need you`. `n` counts
/// `Status::Running` rows; `m` counts `Status::needs_you` rows. With the
/// session tree drawn (`shows_peer_tree`), each peer's session row adds its
/// `running` and `attention` (ICH-693): one total, local tabs by headline plus
/// peer panes by the badge rule, folded peers included. Loud + bold for `m` —
/// and the ` · {m} need you` segment only exists when `m > 0`: a zero is
/// noise, not signal, so the line recedes to just `{n} working`). No spinner:
/// the count is the information, and motion for "something is running" already
/// lives in the row glyphs and the header-rule heartbeat — a third animation
/// glued to the digit read as a corrupted number, not a signal. Truncated to
/// width; too-tight-for-both-colors degrades to one run colored by whether the
/// tally is still loud (`m > 0`).
///
/// With `opts.mode` set (`show_mode`), the Zellij input mode's label sits
/// flush right on the same line: `NORMAL` muted, any other mode in the accent
/// role. The tally keeps priority — the label renders only when it fits after
/// the tally with at least one space between, and is otherwise omitted whole,
/// never truncated mid-word.
fn footer_tally(rows: &[TabRow], opts: &RenderOpts) -> Line {
    let width = opts.width;
    let idle = tc_fg(opts.theme.idle_text);
    let (working, need_you) = rail_tally(rows, opts);
    let (mut text, tally_w) = if need_you == 0 {
        let tally = format!("{working} working");
        let text = truncate(&tally, width);
        let w = UnicodeWidthStr::width(&*text);
        (Seg::new(&idle, text).to_string(), w)
    } else {
        let left = format!("{working} working · ");
        let right = format!("{} need you", need_you);
        let tally_w = UnicodeWidthStr::width(left.as_str()) + UnicodeWidthStr::width(right.as_str());
        // `need_you > 0` holds in this branch, so the loud (bold attention)
        // form is the only one either arm renders.
        if tally_w <= width {
            (format!("{}{}", Seg::new(&idle, left), Seg::bold(opts.hues.sgr(Role::Attention), right)), tally_w)
        } else {
            let full = format!("{left}{right}");
            let text = truncate(&full, width);
            let w = UnicodeWidthStr::width(&*text);
            (Seg::bold(opts.hues.sgr(Role::Attention), text).to_string(), w)
        }
    };
    if let Some(mode) = opts.mode {
        let label = mode.label();
        let label_w = UnicodeWidthStr::width(label);
        if tally_w + 1 + label_w <= width {
            let color = if mode.is_normal() { idle.as_str() } else { opts.hues.sgr(Role::Accent) };
            text.push_str(&" ".repeat(width - tally_w - label_w));
            text.push_str(&Seg::new(color, label).to_string());
        }
    }
    text.push('\n');
    Line::new(text, None, LineBg::Rail)
}

/// The footer's height: rule + tally, plus the jump hint when enabled.
/// `render_bottom` debug-asserts it against the footer it actually builds.
fn footer_len(opts: &RenderOpts) -> usize {
    2 + usize::from(opts.jump_hint)
}

/// The bottom region. `leftover` = height minus everything already in
/// `flat` (i.e. `render_body`'s footprint). Returns lines ordered top→bottom
/// (filler …, footer rule, tally, hint?). INVARIANT: when it returns any
/// lines, `flat.len() + returned.len() == opts.height` exactly.
///
/// The footer is `f` lines: rule + tally, plus the `alt-[n] jump` hint line
/// only when `opts.jump_hint` claims the chord actually exists (f = 2 or 3).
///
/// | leftover | region |
/// |---|---|
/// | 0–1 | nothing |
/// | 2 | rule + tally (hint dropped even when configured) |
/// | 3..=f | full footer(f) |
/// | >f | (leftover−f) filler + footer(f) |
fn render_bottom(rows: &[TabRow], leftover: usize, opts: &RenderOpts) -> Vec<Line> {
    // Build the footer once and derive `f` from what was actually built, so
    // the budget math and the emitted lines can never disagree on the
    // footer's height — a future footer line re-budgets the filler
    // arithmetic automatically instead of underflowing it.
    let mut footer = vec![footer_rule(opts), footer_tally(rows, opts)];
    if opts.jump_hint {
        footer.push(footer_hint(opts));
    }
    let f = footer.len();
    debug_assert_eq!(f, footer_len(opts), "footer_len must count exactly the footer built here");
    match leftover {
        0 | 1 => vec![],
        // Squeezed (n < f): pin the top of the footer — rule + tally survive,
        // the hint is the first line dropped.
        n if n <= f => {
            footer.truncate(n);
            footer
        }
        n => std::iter::repeat_with(bottom_filler).take(n - f).chain(footer).collect(),
    }
}

/// The fewest content columns the mini draws its sessions in (ICH-752): the
/// default `size=5` pane with its border. Narrower, it keeps the plain face.
const MINI_TREE_MIN_COLS: usize = 3;

/// One mini tab line, `NN ●`: the number right-aligned in 2 columns, one
/// space, the glyph; 3-digit numbers drop the space. The number gets every
/// cell but the glyph's: Zellij can hand the mini pane fewer content
/// columns, and a wider line would wrap the glyph onto the next row, under
/// the next tab's click target.
fn mini_tab_text(digits: &str, num: (&str, bool), glyph: (&str, bool, char), width: usize) -> String {
    let num_w = width.saturating_sub(1).max(1);
    let (cell, sep) = if num_w >= 3 && digits.chars().count() <= 2 {
        (format!("{digits:>2}"), " ")
    } else {
        // ponytail: too many digits for the cells keeps the last ones (`100` → `00` at 3 columns), fine below 100 tabs.
        let tail = &digits[digits.len().saturating_sub(num_w)..];
        (format!("{tail:>num_w$}"), "")
    };
    format!(
        "{}{sep}{}\n",
        Seg { color: num.0, bold: num.1, text: cell.into() },
        Seg { color: glyph.0, bold: glyph.1, text: glyph.2.to_string().into() },
    )
}

/// The mini face: a `»` toggle line, then one `NN ●` line per tab
/// (`mini_tab_text`). Overflow reuses the full rail's planner with every tab
/// 1 line tall: idle tabs fold into a final muted `+N`, and when the non-idle
/// tabs alone don't fit the bottom ones are cut. No density, no surfaces: the
/// face is never painted.
///
/// With the session tree and every local tab on the mini (no `+N`), the
/// sessions come in too (`mini_sessions`) when all their titles and rules
/// fit in the rows the local tabs leave.
fn render_mini(rows: &[TabRow], opts: &RenderOpts) -> RenderedRail {
    let toggle = Line::new(format!(" {}\n", Seg::new(opts.hues.sgr(Role::Accent), "»")), None, LineBg::Rail)
        .with_hotspot(Some((1, HotspotAction::ToggleSidebar)));
    let metas: Vec<RowMeta> =
        rows.iter().map(|r| RowMeta { status: r.display.status, full_lines: 1, compact_lines: 1 }).collect();
    let (plan, folded) = plan_overflow(&metas, opts.height.saturating_sub(1));
    let mut local = Vec::with_capacity(plan.len() + 1);
    for &(i, _) in &plan {
        let row = &rows[i];
        let st = row.display.status;
        // Same colors as the full tab header's label; the active tab's number
        // takes the spine's color (the full rail's active cue) instead.
        let label_color =
            if st == Status::Idle { tc_fg(opts.theme.idle_text) } else { opts.hues.sgr(st.role()).to_string() };
        let num_color = if row.active { opts.hues.sgr(spine_role(st)).to_string() } else { label_color.clone() };
        let text = mini_tab_text(
            &row.number.to_string(),
            (&num_color, st != Status::Idle || row.active),
            (&label_color, st != Status::Idle, tab_glyph(row, opts)),
            opts.width,
        );
        local.push(Line::new(text, Some(target_for_row(row)), LineBg::None));
    }
    if folded > 0 {
        local.push(Line::new(
            format!("{}\n", Seg::new(opts.hues.sgr(Role::Muted), format!("+{folded}"))),
            None,
            LineBg::None,
        ));
    }
    let room = opts.height.saturating_sub(1 + local.len());
    let tree = opts.shows_peer_tree() && opts.width >= MINI_TREE_MIN_COLS && folded == 0;
    let mut lines = vec![toggle];
    match tree.then(|| mini_sessions(rows, &local, room, opts)).flatten() {
        Some(sessions) => lines.extend(sessions),
        None => lines.extend(local),
    }
    lines.truncate(opts.height);
    RenderedRail::from_lines(lines)
}

/// The mini's sessions under `»` (ICH-752), in the full rail's order: the
/// peers sorting before the current session, the current one heading the
/// `local` tab lines, then the peers after it; with the own name not known
/// yet, the local lines first. One `section_rule` between two sessions.
///
/// The local lines are already planned on the whole height; `room` is what
/// they leave. Every title and rule fits in it, or none do (`None`: the
/// plain face). The peer tab lines take what is left after them, earlier
/// peers first, the live lines of later peers held back first, and inside a
/// peer the idle tabs go first, from the last (as in `render_body`). No rule
/// ends the mini: every rule has a title under it.
fn mini_sessions(rows: &[TabRow], local: &[Line], room: usize, opts: &RenderOpts) -> Option<Vec<Line>> {
    let current = opts.badge.iter().position(|e| e.is_current);
    let peers: Vec<&BadgeEntry> = opts.badge.iter().filter(|e| !e.is_current).collect();
    let above = current.map_or(0, |c| opts.badge[..c].iter().filter(|e| !e.is_current).count());
    let local_section = current.is_some() || !local.is_empty();
    let sections = peers.len() + usize::from(local_section);
    let fixed = peers.len() + usize::from(current.is_some()) + sections.saturating_sub(1);
    if fixed > room {
        return None;
    }

    // Each expanded peer's tab faces, once; a folded peer shows none.
    let faces: Vec<Vec<(Status, char, PeerSpin)>> = peers
        .iter()
        .map(|e| if e.collapsed { Vec::new() } else { e.tabs.iter().map(|t| peer_tab_face(t, opts)).collect() })
        .collect();
    // Each peer's tab lines out of what the titles and rules leave.
    let live = |faces: &[(Status, char, PeerSpin)]| faces.iter().filter(|f| f.0 != Status::Idle).count();
    let mut spare = room - fixed;
    let mut later_live: usize = faces.iter().map(|f| live(f)).sum();
    let budgets: Vec<usize> = faces
        .iter()
        .map(|f| {
            let own_live = live(f);
            later_live -= own_live;
            let budget = spare.saturating_sub(later_live).max(own_live.min(spare));
            let lines = f.len().min(budget);
            spare -= lines;
            lines
        })
        .collect();

    let peer = |i: usize| mini_peer(peers[i], &faces[i], budgets[i], opts);
    let current_role = rows.iter().find(|r| r.active).map_or(Role::Accent, |r| spine_role(r.display.status));
    let local_lines = local_section.then(|| {
        let title = current.map(|c| mini_title(&opts.badge[c], None, current_role, opts));
        title.into_iter().chain(local.iter().cloned()).collect::<Vec<_>>()
    });
    let mut out: Vec<Line> = Vec::new();
    for section in (0..above).map(&peer).chain(local_lines).chain((above..peers.len()).map(&peer)) {
        if !out.is_empty() {
            out.push(section_rule(opts));
        }
        out.extend(section);
    }
    Some(out)
}

/// A mini session title: the name cut to the width, no `…`. The current one
/// in `current_role` (the active tab's spine color) and click-inert; a peer
/// in `idle_text`, switching to that session like its full rail heading.
/// Selected by the cycle, bold: accent for a peer, the current color for the
/// current one. `glyph` ends a peer's title in its last column when its live
/// lines are not on screen.
fn mini_title(entry: &BadgeEntry, glyph: Option<(Status, char)>, current_role: Role, opts: &RenderOpts) -> Line {
    let idle = tc_fg(opts.theme.idle_text);
    let color = if entry.is_current {
        opts.hues.sgr(current_role)
    } else if entry.selected {
        opts.hues.sgr(Role::Accent)
    } else {
        &idle
    };
    let width = opts.width;
    let text = match glyph {
        None => format!("{}\n", Seg { color, bold: entry.selected, text: cut_to(&entry.name, width).into() }),
        Some((status, glyph)) => {
            // `al ◆`; narrower, the space goes first (`al◆`).
            let (name_w, sep) = if width > MINI_TREE_MIN_COLS { (width - 2, " ") } else { (width - 1, "") };
            format!(
                "{}{sep}{}\n",
                Seg { color, bold: entry.selected, text: cut_to(&entry.name, name_w).into() },
                Seg::bold(opts.hues.sgr(status.role()), glyph.to_string()),
            )
        }
    };
    let target = (!entry.is_current).then(|| RailTarget {
        pane_id: entry.attention_pane_id,
        ..RailTarget::for_session(entry.name.clone(), entry.attention_tab_position)
    });
    Line::new(text, target, LineBg::None)
}

/// A peer's mini section: its title, then `budget` of its tab lines (`faces`,
/// one per tab, none when folded), `NN ●` with the tab's Zellij position, or
/// `?` when only the items know the tab (no preview yet, a failed one, or a
/// tab the preview does not list). Under a cut the idle tabs go first, from
/// the last. The title ends in the glyph of its counts (like the full rail
/// heading's) when a tab line with a counted state is not on screen: the
/// peer folded, or cut.
fn mini_peer(entry: &BadgeEntry, faces: &[(Status, char, PeerSpin)], budget: usize, opts: &RenderOpts) -> Vec<Line> {
    let mut shown: Vec<usize> = (0..faces.len()).collect();
    let mut excess = shown.len().saturating_sub(budget);
    let mut i = shown.len();
    while excess > 0 && i > 0 {
        i -= 1;
        if faces[shown[i]].0 == Status::Idle {
            shown.remove(i);
            excess -= 1;
        }
    }
    shown.truncate(budget);
    // Only the states the counts count (a Done tab off the mini lights
    // nothing); items past the tree's caps (`MAX_TABS`, `MAX_PANES_PER_TAB`)
    // count but never show.
    let counted = |s: Status| s == Status::Running || s.needs_you();
    let in_tree = entry.tabs.iter().flat_map(|t| &t.panes).filter(|p| counted(Status::from_wire(&p.status))).count();
    let hidden_counted = entry.collapsed
        || entry.running + entry.attention > in_tree
        || (0..faces.len()).any(|t| !shown.contains(&t) && counted(faces[t].0));
    let glyph = (hidden_counted && (entry.attention > 0 || entry.running > 0)).then(|| {
        let status = if entry.attention > 0 { Status::Pending } else { Status::Running };
        (status, status.glyph_for(opts.glyphs))
    });
    let idle = tc_fg(opts.theme.idle_text);
    std::iter::once(mini_title(entry, glyph, Role::Accent, opts))
        .chain(shown.into_iter().map(|t| {
            let tab = &entry.tabs[t];
            let (status, glyph, spin) = faces[t];
            let color = if status == Status::Idle { idle.as_str() } else { opts.hues.sgr(status.role()) };
            let digits = tab.position.map_or_else(|| "?".to_string(), |p| (p + 1).to_string());
            let lit = status != Status::Idle;
            let text = mini_tab_text(&digits, (color, lit), (color, lit, glyph), opts.width);
            Line::new(text, Some(peer_tab_target(entry, tab)), LineBg::None).with_spin(spin)
        }))
        .collect()
}

pub fn render_rail(rows: &[TabRow], opts: &RenderOpts) -> RenderedRail {
    if opts.mini {
        return render_mini(rows, opts);
    }
    // Truly nothing to show only when there are no rows and no peer tree —
    // the caller routes that case to `onboarding` instead (spec §7).
    if rows.is_empty() && !opts.shows_peer_tree() {
        return RenderedRail::from_lines(vec![]);
    }
    let cards = opts.density == Density::Cards;
    let width = opts.width;
    let rail = tc_bg(opts.theme.rail_bg);

    let mut flat = render_body(rows, opts);

    // Bottom region (spec §9): whatever height `render_body` didn't use, up to
    // and including the pinned footer at the floor. The trailing gap line the
    // body already emits after the last card simply becomes part of the space
    // `leftover` measures — no special-casing needed.
    let leftover = opts.height.saturating_sub(flat.len());
    for line in render_bottom(rows, leftover, opts) {
        flat.push(paint_if_cards(line, cards, width, &rail));
    }

    // Final height clamp. The body is budgeted against `height - header_lines`, so
    // this only bites when the header ALONE exceeds `height` (e.g. height 1 with a
    // 2-line Compact/Comfortable header) — a degenerate size Zellij would clip
    // anyway. Truncating the single `flat` Vec keeps ansi/targets/line-count in
    // lockstep (they all derive from it), so the "no rail exceeds `height` lines"
    // invariant now holds at every density, not just Cards (1-line header).
    flat.truncate(opts.height);

    RenderedRail::from_lines(flat)
}

#[cfg(test)]
fn render(rows: &[TabRow], opts: &RenderOpts) -> String {
    render_rail(rows, opts).ansi
}

#[cfg(test)]
mod tests;

// Shared vt100 grid oracle — used by `tests` above AND `crate::reference_tests`,
// so the snapshot suite and the executable spec can never drift apart.
#[cfg(test)]
pub(crate) mod test_util;
