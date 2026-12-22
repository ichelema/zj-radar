# zj-radar design

How the sidebar works and why it is built this way. This describes the shipped
system; the history is in git and in
[`smart-tabs-postmortem.md`](smart-tabs-postmortem.md). Vocabulary is defined
in [`CONTEXT.md`](../CONTEXT.md); status and class semantics in
[`activity-model.md`](activity-model.md); the exact rendered grid in
[`rail-reference.md`](rail-reference.md).

## 1. Goal

Bring Cmux-style agent awareness into an existing Zellij setup without
changing keybindings, swap layouts, or config: an always-on left sidebar that
lists every tab and, for tabs running AI agents or commands, shows per-pane
state (working, waiting for you, done, error) and the last message, and jumps
to a tab on click.

The hard constraint: **push-driven, never poll-driven.** No polling, and no
blocking host queries on any per-event or per-tick path. Signals come from
pushed events (`TabUpdate`, `PaneUpdate`, `PaneAttentionChanged`,
`GlobalAttentionUpdate`, `CwdChanged`, `ModeUpdate`). There are four
exceptions, two for tab naming, one for command verbs, and one for the
session tree:

- `Effect::ResolveCwd`: one blocking `get_pane_cwd` per freshly opened pane,
  never repeated.
- `Effect::ResolveRepo`: one async `git remote get-url origin` per cwd, never
  repeated.
- `PluginRuntime::client_tab`: one blocking `get_focused_pane_info` per
  `cmd.v1` verb that reaches a visible rail (§5, *Command verbs*).
- `Effect::RequestSessionPreview`: one async `get_session_preview` for an
  expanded peer, per expand, reveal, or push its cached tab list cannot
  explain, or a push at least 2 s after a failed answer (twice at most);
  never from the timer or a hidden rail, one in flight per peer.
  The full rail and the mini rail ask alike, whichever is on screen (§9,
  *Peer previews*).

The predecessor polled every pane on every output event and melted a
many-agent session; the postmortem has the numbers.

## 2. Why OSC 7501

Zellij 0.46 computes per-pane attention itself. It owns the PTY, so it parses
two terminal signals:

- **OSC 7501, the Program Status Protocol.** A program reports its own state
  (`state`, `app`, `kind`, `progress`, `title`, `msg`, child records by `id`).
  The body is `key=value` pairs separated by `:`; `msg` and `title` are
  base64. Claude Code, Codex, pi, Opencode and omp emit it with no setup
  ([`producers.md`](producers.md)).
- **OSC 133 shell-command tracking.** A shell that marks its prompts lets
  Zellij see each command start, run, and exit with a code. Zellij reports a
  running command only with `attention { track_commands true; }`, off by
  default in 0.46.0; a finished one is reported either way
  ([`activity-model.md`](activity-model.md#4-where-the-status-comes-from)).

Zellij picks the signal that wins for each pane and hands the plugin the
result as structured data: `PaneInfo.attention` and `PaneInfo.program_status`
in the manifest, plus events for single-pane changes and for other sessions.
Its attention text already carries the kind label and progress
(`needs approval: …`, `working 40%: …`).

The rejected alternative is a private status pipe fed by per-agent adapters
(hooks, plugins, JS bridges). It needed one adapter per agent, a
backpressure-bound `zellij pipe` send on every hook, and shared files to
rehydrate new tabs and reach other sessions. Native attention removes all
three: the plugin is a pure view of what Zellij reports.

What it costs:

- Zellij ≥ 0.46.0 (`MIN_SUPPORTED_ZELLIJ`).
- OSC 7501 has no git branch or task label, so rows show neither.
- Opencode emits only `working` and `blocked`, never `done` or `error`
  ([anomalyco/opencode#60411](https://github.com/anomalyco/opencode/issues/60411)):
  a finished Opencode turn reads idle.
- omp needs a release that contains
  [can1357/oh-my-pi#17147](https://github.com/can1357/oh-my-pi/pull/17147);
  before it, omp's OSC 133 cleared its own `working`.

**Remote sessions come for free.** A remote Zellij with `attention.host_status`
(default `true`) emits an aggregated OSC 7501 for its session to its terminal.
A local pane running `ssh host` + `zellij attach` therefore carries
`app=zellij` attention like a local agent, and the plugin shows it as a remote
row (`Kind::Remote`).

## 3. Architecture

Thin Zellij-host glue around a deep, pure runtime plus pure state and
rendering. The plugin's domain modules have no `zellij-tile` dependency
(`zellij-tile` is `cfg(target_arch = "wasm32")`-scoped): `lib.rs` copies raw
events into repo-owned types and applies the ordered effects the runtime
returns.

The repo is a two-crate workspace: `crates/plugin` (the wasm sidebar) and
`crates/cli` (the host binary: `setup`, `run`, `update`, plus a hidden no-op
`notify` so hooks left by older releases exit 0). Filenames below live under
`crates/plugin/src/`.

```
┌ Zellij 0.46 (owns the PTY) ─────────────────────────────────────────────┐
│ agent  ─OSC 7501─┐                                                      │
│ shell  ─OSC 133──┼─► attention tracker ─► PaneUpdate / TabUpdate        │
│                  │                        (active tab's plugins only)   │
│                  │                     ─► PaneAttentionChanged          │
│                  │                        (every subscribed instance)   │
│ other sessions ──┘                     ─► GlobalAttentionUpdate         │
└───────────────────────────┬─────────────────────────────────────────────┘
                            ▼
┌ zj-radar plugin (Rust → wasm32-wasip1) ────────────────────────────────┐
│  lib.rs: Zellij adapter                                                │
│    Event/PaneInfo/TabInfo/PaneAttention ⇄ repo-owned inputs/effects    │
│                                                                        │
│  runtime.rs: PluginRuntime                                             │
│    lifecycle, permissions, timers, naming, config/cmd pipes, mouse     │
│    output: Outcome { render, effects: Vec<Effect> }                    │
│                                                                        │
│  attention.rs: mirrors Zellij's attention types; builds the            │
│    TrackedObservation per pane, and the badge's SessionSummary per     │
│    peer                                                                │
│                                                                        │
│  radar_state.rs / rollup.rs / tab_namer.rs: state + tab model          │
│    native observations, roll_up(tab), TabNamer                         │
│                                                                        │
│  sessions.rs: cross-session peers                                      │
│  status.rs / kind.rs / observation.rs / task.rs / payload.rs:          │
│    shared vocabulary and sanitizing                                    │
│  control.rs / config.rs / theme.rs: cmd + config pipes, colors         │
│                                                                        │
│  render.rs: pure rail renderer                                         │
│    render_rail(rows, opts) -> RenderedRail                             │
│    (onboarding, awaiting_permission, needs_permission faces)           │
│    owns layout, overflow, ANSI, click-target + hotspot lockstep        │
└────────────────────────────────────────────────────────────────────────┘
        │ Effects: RequestPermission, SetSelectable, SetTimeout,
        │ RenameTab, SwitchTab, ShowPane, ResolveCwd, ResolveRepo,
        │ SwitchSession, MarkSeen
        ▼
```

Host-coupled code stays thin. Lifecycle decisions live in `PluginRuntime`,
attention policy in `attention.rs`, layout and click decisions in
`RenderedRail`, so the core is unit-testable with `cargo test`. The external
seams are Zellij's attention data and the `zj_radar.cmd.v1` /
`zj_radar.config.v1` pipes ([`configuration.md`](configuration.md)).

## 4. Lifecycle

### 4.1 Attention → status

`lib.rs` maps Zellij's `AttentionStatus` (its effective status, so a muted
pane reads idle) into the rail's `Status`:

| Zellij | Rail |
|---|---|
| `Working` | `Running` |
| `NeedsYou` | `Pending` |
| `Done` | `Done` |
| `Failed` | `Error` |
| `Idle`, `Quiet`, `NewOutput` | `Idle` |

`NativePane::observation` turns one pane's attention and records into a
`TrackedObservation`:

- **Origin and kind.** A shell command, command pane, or foreground process
  is `ObservationOrigin::Command` with `Kind::Command`, or `Kind::Server` when
  its text has a service word (`attention::command_kind`). Anything else is
  `ObservationOrigin::Program`, with the kind from the OSC 7501 `app`
  (`attention::kind_for_app`): `claude-code` is
  Claude, `zellij` is Remote, and any other token goes through
  `Kind::from_source` (`codex`, `pi`, `server`, `build`, …; unknown is
  `Other`).
- **Message.** Zellij's attention text. With no text, the root record's
  `title`, else `msg`, else `id`.
- **Child-only panes.** Zellij raises a pane from a child record only for
  `blocked` or `error` (`deciding_record`), so a pane whose only records are
  `working` children (Opencode) reads idle in Zellij. When the attention
  source is not OSC 7501 and there is no root record, the observation takes
  the most severe record instead.
- **Background tasks.** Child records with an `id` (except one that decided
  the status) become `BgTask`s, rendered as `┊` sub-lines under the pane
  line. They never feed the roll-up or the counts.
- **Nothing to show.** An idle pane with no records has no observation; it
  still renders as an untracked idle line labelled by its title (§4.2).

An unchanged status keeps its `last_change_tick`, so the spinner's ease and
the rows memo hold across manifests. The pending wait tag comes from
Zellij's `since_ms`. Free text is sanitized before it reaches
the grid (`TrackedObservation::sanitized`).

### 4.2 Per-pane to per-tab aggregation

Multi-agent tabs exist (four Claude panes in one tab), so tab state cannot come
from names. Observations key by pane id; `PaneUpdate`'s manifest gives the
pane → tab map. `rollup::roll_up` aggregates:

- **Severity:** `error > pending > running > done > idle`. Error is highest so
  failures never hide behind "working".
- **Counts:** `total` is the panes in the tab with an observation; `done` is
  those currently `done`; `pending` those currently `pending`.
- **Primary detail:** the highest-severity pane. On ties a bounded job
  outranks a steady row (`Kind::is_steady`: a `server` or a remote session),
  then the most recent change wins.
- **Focused pane:** `TabDisplay::focused_pane` is render-only. It paints the
  active tab's focused pane line on a brighter surface and feeds nothing else.
- **Every pane has a line (ICH-657):** a pane with no observation, or one
  never active, becomes `PaneDisplay::Untracked`, drawn as an idle `Other`
  line labelled by its title. The renderer draws one line per pane up to
  `rollup::MAX_PANE_LINES`, then `+N more`; past the cap `roll_up` lets the
  panes with a live status draw first and lists the drawn panes first. A
  card the height planner squeezes drops its idle pane lines first. A tab's
  lone pane with a live status and nothing to say is the one pane left
  without a line.
- **Idle title fallback:** an Idle `Program` line with an empty message shows
  the pane title, as a peer's tree does (§9). The title goes into the
  `PaneDisplay` only, never into the observation, so the primary detail
  never sees it. Idle only, because a working agent animates its title.
- **Titles past the cap:** Claude retitles its terminal often, and a title
  in the rows makes the rows-diff render gate (§7) repaint. A pane past
  `MAX_PANE_LINES` never draws, so `roll_up` keeps its title out of the rows
  and its retitle repaints nothing. The gate does not know the layout, so a
  pane of a tab folded into the `+N idle` strip still repaints on a retitle.

A pane gone from the manifest loses its observation at once.

### 4.3 Focus never drives state

The plugin never derives state from focus: focus is per client, and only the
active tab's instances see it. A pane's status is whatever Zellij reports, and
`PaneAttentionChanged` reaches every instance, hidden tabs included, so all
tabs converge.

Zellij itself uses focus: it marks a focused pane's `Done` or `Error` seen
almost at once, so that status never shows as the pane's.

**Acknowledge is a Zellij call.** The `✓` hotspot (on a tab header or pane
line with a program-origin `Pending`) and a right-click on a pane or tab row
(blocked upstream for now, §5 *Click targeting*) emit `Effect::MarkSeen` for each pending pane, which calls
`mark_session_pane_seen`. The plugin mutates nothing: every instance
converges on the attention change Zellij sends back. `MarkSeen` addresses
panes by session, so it is inert until `ModeUpdate` has supplied the session
name.

## 5. Plugin ↔ Zellij wiring

**Permissions.** A full rail's `load()` requests them directly (a mini rail
asks later, below):

- `ReadApplicationState`: every state event.
- `ReadCliPipes`: the `cmd.v1` and `config.v1` pipes.
- `ChangeApplicationState`: switch tab, pane, and session; rename tabs; mark
  panes seen.
- `RunCommands`: the git remote read behind tab names. Without it,
  `run_command` is a silent no-op.
- `ReadPaneContents`: without it Zellij strips the command text from
  attention, and command rows show only their status.

`zj-radar setup zellij` and `zj-radar run` pre-write the full grant into
`permissions.kdl` (`setup/preseed.rs`), so Zellij answers `Granted` from its
cache and no prompt appears ([`install.md`](install.md#permissions)). Without
the grant, each tab's rail shows Zellij's prompt. The CLI's
`REQUIRED_PLUGIN_PERMISSIONS` must equal the plugin's request list; a text-pin
test in `lib.rs` keeps them together, because a partial grant re-prompts
illegibly inside the rail.

**The mini rail asks last.** Zellij takes a prompt's answer only in the pane
that asked, and holds a waiting instance's events and every CLI pipe sent to
it. A mini rail that asked at load, before any grant was cached, waited on a
prompt in its collapsed pane that nobody could answer, and every `zellij pipe`
in the session hung (ICH-522). So a mini's `load()` does not ask. A granted
full rail broadcasts the internal `cmd.v1` verb `grant-ready` once, from
whichever comes last of its grant and a manifest with another rail in its tab
(`Effect::BroadcastGrantReady`). It runs `zellij pipe` through `run_command`,
so `zellij` must be on the `PATH` of the Zellij server. The pipe reaches a
plugin that never asked: `ReadCliPipes` gates only pipe commands such as
`block_cli_pipe_input`. A mini that has not asked yet waits 0.5 to 2.1 s, in a
100 ms slot set by its plugin id plus a 37 ms step set by its client id, then
asks, and Zellij answers from its cache.

The wait is there because Zellij rewrites `permissions.kdl` on every grant,
truncating it first: a request that reads it in that instant finds no grant
and parks at the prompt. Minis that asked all at once hit that in some
sessions with six or more tabs. Spread out, they hit it more rarely, not
never. A tab opened in a session at rest needs no wait: when every other tab
shows its ready mini and its own mini is not ready, the full rail sends
`grant-ready-now` instead and the mini asks after its client step alone. Only
that mini asks, and no burst of grants is being written. On attach the full
rail's own mini is already named by another client's instance, so it sends
`grant-ready`. A full rail parked at its own prompt in a tab not yet visited
still holds every CLI pipe until it is answered.

**One instance per client.** Zellij runs one instance of each pane per client,
and one `grant-ready` reaches all of them in the same instant. Twins that asked
together raced the rewrite: one read the file empty and parked at a prompt in
the collapsed pane. A prompt freezes the pane's events, timers and pipes for
every client, so every `zellij pipe` in the session hung. The client step
(`client_offset_ms`) keeps twins apart; 37 ms never lands on a 100 ms plugin
slot. The full rail takes no step: it asks at load, ahead of the grants the
other plugins of a new client write. A rail still `Requesting` when live ticks
run asks again after 3, 10 and 30 ticks (`PERMISSION_RETRY_TICKS`): a pane with
a pending prompt gets no ticks, so ticks mean another instance's answer thawed
it and this instance's own ask was lost. Zellij answers the repeat from its
cache. The root cause is in Zellij (`PermissionCache::write_to_file` truncates
in place); with a Zellij that writes the file atomically, none of this fires.

**The warning waits.** A grant Zellij answers from its cache still takes a
moment, and a new client's mini first waits for `grant-ready`. Until then the
rail shows ` RADAR` alone (`render::awaiting_permission`). It shows
`⚠ needs permission` only once the user must act: at once on a denial, or when
a request's first repeat is still unanswered a live tick later, 4 live ticks
after the request went out (ICH-670). The repeat's own tick is too early: Zellij
answers it from its cache in a moment. A mini that has not asked yet has
nothing to answer and stays on the header.

**Selectability.** One level rule, `PluginRuntime::desired_selectable`: the
rail pane is selectable while its own permission request is in flight
(Zellij's y/n prompt is tied to the requesting pane) and until a `PaneUpdate`
shows a terminal pane sharing its tab; then `set_selectable(false)` so it never
steals focus. `SetSelectable` is emitted on change only, from the permission
transitions and `panes_changed`. The terminal-neighbor half exists because
Zellij closes any tab with no selectable tiled pane: a rail that went passive
at load in a tab holding only plugins closed that tab — and, as the last tab,
the session ([#46](https://github.com/marktoda/zj-radar/issues/46); see
[`troubleshooting.md`](troubleshooting.md#tab-opens-with-only-the-rail-or-the-session-exits-at-once)).
A rail that never sees a manifest (denied permission, a tab never activated)
simply stays selectable. The terminal-neighbor evidence is a **latch**, not a
level: once a terminal has shared the tab the rail stays passive even when the
manifest later shows none. Zellij's `ClosePane` arm reports that manifest to
plugins synchronously and defers the tab-closing render, so a rail that flipped
back to selectable on "no terminals left" would beat the render and keep a dead
tab — and the session — alive. With the latch, `exit` in a tab's last shell
closes the tab exactly as before.

**Subscriptions.**

- `TabUpdate`, `PaneUpdate`: tabs, the pane manifest, and each pane's
  `attention` and `program_status`.
- `PaneAttentionChanged`: one pane's attention.
- `GlobalAttentionUpdate`: every session on the server (§9).
- `SessionPreview`: the tab list of an expanded peer, the answer to
  `Effect::RequestSessionPreview` (§9, *Peer previews*). Zellij delivers it
  only with `ReadPaneContents`. A list with no terminal pane is a failed
  answer: a session still starting has no tab, or tabs with no pane yet.
- `CwdChanged`, `RunCommandResult`: tab naming (§8).
- `Timer`, `Mouse`, `PermissionRequestResult`, `Visible`.
- `InputReceived`: the instance's client acted (*Whose press*, below). Each
  action costs every rail instance of that client one wasm `update` call that
  sets one field and requests no repaint. With 12 tabs that is about 0.4 ms
  of server CPU per key, and the cost grows with the tab count.
- `ModeUpdate`: `ModeInfo.session_name` (the name §9 depends on; a rail
  granted late takes it from `GlobalAttentionUpdate` until then),
  `ModeInfo.mode` for the `show_mode` footer label, and the active theme
  (`ModeInfo.style.colors`). Zellij re-sends it to the newly active tab on
  every tab switch, so a revealed rail's label and colors are current.
- `InitialKeybinds`, which is never handled. Subscribing to it is Zellij's
  opt-out that strips the full keybinding table from every `ModeUpdate`, so
  the per-instance protobuf decode of each mode change stays small.
- `SessionUpdate`, never from `load` and for one event at a time: the
  manifest a rail in a background tab asks for (*The rail pair*, below).

**Colors.** Every color comes from the active Zellij theme (`theme.rs`).
The status hues map one theme field per role: error
`exit_code_error.base`, waiting `text_unselected.emphasis_0`, working
`exit_code_error.emphasis_0`, done `exit_code_success.base`, accent
`exit_code_success.emphasis_3` (the theme's blue), muted `text_unselected.base` blended toward
its background (faint when the theme is 8-bit). They are used as the theme
gives them, with no contrast adjustment. Before the first `ModeUpdate` the
rail uses ANSI-16 codes, which the terminal paints in its own palette. The
card surfaces and dim text derive from a background/foreground pair: the
theme's `text_unselected` background and base when both are truecolor and
far enough apart, else a pane's reported `default_bg`/`default_fg` (OSC
10/11), else a neutral dark fallback. Each `ModeUpdate` replaces the theme's
contribution; a changed hue or surface repaints.

**Event routing.** Zellij delivers `TabUpdate`, `PaneUpdate`, and `ModeUpdate`
only to the plugins in each client's *active* tab. `PaneAttentionChanged`,
`GlobalAttentionUpdate`, `CwdChanged`, and pipe messages reach every
subscribed instance. `InputReceived` for a key reaches every instance of the
client it names, hidden tabs included; for a mouse action, only the plugins in
that client's active tab. A hidden rail therefore keeps each pane's attention
current, but its tabs, topology, and child records wait for the manifest its
reveal brings. That includes a child-only pane (Opencode): its row takes its
status from the records (§4.1, *Child-only panes*), so the row waits too,
unless a `blocked` or `error` child makes Zellij raise the pane, which
`PaneAttentionChanged` does carry.

**Child records arrive late (Zellij 0.46).** Of the events the rail
subscribes to, only `PaneUpdate` carries `program_status`. `SessionUpdate`
carries the same manifest to every instance, but Zellij does not send it on a
record change, and the rail listens for it one event at a time, for its pair
only (*The rail pair*, below; §9). Storing a record
(`attention/tracker.rs::on_signal`, `ProgramStatus` arm) does not mark the
pane changed: `PaneUpdate` follows a change in any pane's resolved attention
or frame marker (`resolve`), a title change, or a focus, layout, or tab
change, never the record itself. So a `working`, `done`, or `idle` child
added, changed, or cleared under a root that stays `working` produces no
event, and its task line appears, or its spinner stops, only at the next
unrelated `PaneUpdate`. A `blocked` or `error` child is not delayed: it raises
the pane, so the resolved attention changes and both events follow at once.
Claude Code 2.1.325 hits it on every subagent: it rewrites only the records
whose text changed, and under a multiplexer its title does not animate. No
plugin-side fix exists: reading `get_pane_info` on a tick is the polling the
push-driven rule forbids. The fix belongs in Zellij (§12).

**Tab index footgun.** `TabInfo.position` is 0-indexed; `switch_tab_to` is
1-indexed. `display_tab_number = position + 1` is used for both rendering and
clicks.

**Click targeting.** `render_rail()` emits ANSI plus same-height target and
hotspot maps (`CONTEXT.md` → *Lockstep*). Header, folded-idle strip, and gap
rows map to nothing; a tab's header line maps to `SwitchTab`; pane lines map
to `ShowPane`; peer-session lines map to `SwitchSession`. The runtime caches
the latest `RenderedRail` and resolves clicks against it rather than replaying
layout math in the host glue. Hotspots ride the same `Line` records that
derive ANSI and targets, so they cannot desynchronize; only the glyph's own
cells trigger. Right-click is blocked upstream
([zellij#5350](https://github.com/zellij-org/zellij/issues/5350)).

**Command verbs.** `cmd.v1` verbs (`PluginRuntime::control`) are inert on a
hidden rail. A keybind's `MessagePlugin` reaches every tab's rail, and a
hidden rail's frozen tabs still mark its own tab active, so letting it act
would race the visible rail's `SwitchTab` with a wrong one
([#89](https://github.com/marktoda/zj-radar/issues/89)).

`Visible` is per pane, not per client. A tab another client is viewing stays
visible to this client's instance there, and its `tabs` froze when this client
left: no event tells that instance its client moved on. So a verb that passes
the cheaper gates asks Zellij which tab the instance's client has active
(`get_focused_pane_info`, `PluginRuntime::client_tab`) and runs only on the
rail of that tab. A rail that never resolved its own tab (a later client's
instance on a tab it never activated) does not run it either. The read is
blocking, but it runs once per verb that reaches a visible rail: its rate is
the user's presses, never pane output (`docs/smart-tabs-postmortem.md`). A
failed read (Zellij gives up after 100 ms) leaves the verb running, as before the gate (ICH-476). The read
happens when the rail handles the pipe, not at the press, which leaves one
case open (*Whose press*, last limit).

**Whose press.** Zellij keeps one plugin instance per pane and client, and
`switch_tab_to` / `switch_session` act on the instance's own client. The
broadcast reaches every client's instances and `PipeSource::Keybind` names no
client, so with no other signal one press would move every attached client.
The signal is `InputReceived`. Zellij sends it for every action it
attributes to a client: a key, a mouse action, a plugin command routed as an
action (`apply_action!`), or a CLI action. A CLI action counts as the client
that last pressed a key. The event goes to that client's instances only. For
a keybind it arrives just before the pipe, down the same queue. A keybind's
verb runs only on an instance whose client acted within 100 ms
(`KEYBIND_INPUT_WINDOW_MS`), and the press consumes that mark. The rail's own
commands (`switch_tab_to`, `switch_session`, `rename_tab_with_id`) go
straight to the screen, so they never arm it. A mouse event already reaches
only the clicking client's instance. Limits:

- Any action attributed to another client inside the window lets that
  client's rails act too: its keystroke, its click, or a script's
  `zellij action` while it was the last to press a key. An exact answer needs
  the presser's id on the pipe (Zellij) or `UserAction`, which costs the
  `InterceptInput` permission and every action delivered to every instance.
- `zellij pipe` from the CLI keeps the broadcast. It is not a key press, and
  its own `InputReceived` would only name the client that last pressed a key.
  Each client's rail on that client's active tab runs it, under the next
  limit too.
- Another client viewing the tab a verb sends a client to keeps that
  client's rail there visible and frozen. `GoToTab` and the tab read share
  the screen's queue, and the instances run on a pool of plugin threads in no
  set order. If that rail handles the pipe after the first rail's `SwitchTab`
  reached the screen, it reads its own tab as the client's, passes the gate,
  and votes a second step from its frozen view: the client lands one
  attention tab further. Nothing the rail receives tells it apart. It holds
  for a `zellij pipe` too. The fix needs Zellij to put press-time data (the
  acting client and its active tab) on the pipe; delivering a keybind's pipe
  only to the presser's active-tab instances would leave the CLI case open
  (ICH-479).

**Layout is the integration seam.** The sidebar is a borderless left column
inside a vertical split, outside `children`, so `swap_tiled_layout` cycling
never disturbs it. The tab templates are the only native place Zellij pins a
pane into every tab, so radar integrates like zjstatus: the user adds one pane
to their templates. `setup zellij` installs the wasm at a stable path and
manages a `radar` alias in `config.kdl`, so the per-layout snippet is
path-free.

```kdl
default_tab_template {                       // layout-defined tabs fill `children`
    pane split_direction="vertical" {
        pane size=32 borderless=true {
            plugin location="radar"
        }
        pane size=5 borderless=true {
            plugin location="radar" {
                mini true
            }
        }
        children
    }
    pane size=2 borderless=true {
        plugin location="zellij:status-bar"
    }
}
new_tab_template {                           // runtime tabs need a CONCRETE pane
    pane split_direction="vertical" {
        pane size=32 borderless=true {
            plugin location="radar"
        }
        pane size=5 borderless=true {
            plugin location="radar" {
                mini true
            }
        }
        pane focus=true
    }
    pane size=2 borderless=true {
        plugin location="zellij:status-bar"
    }
}
```

The second pane in each template is the mini rail (5 columns, starts
collapsed; `sidebar-toggle` switches between the two, see
[`configuration.md`](configuration.md)). Exactly one of the two takes space at
a time.

**The rail pair.** Collapse belongs to the pane (`set_self_collapsed`) and
every client sees it, while Zellij runs one instance of each rail per pane and
client. So several instances drive one pane, and each has to learn where that
pane and the other rail of its tab stand. Both are in the pane manifest
(`PaneInfo.is_collapsed`). A mini rail is *ready* once it has named its pane
`zj-radar mini <server pid>` (`Effect::NameMiniPane`): `PaneInfo` carries no
plugin options, and the pid sets aside the name a resurrected layout carries
over from the server that saved it.

- **At load** a mini instance collapses its pane. It does so blind, before
  any event: Zellij sends no state to a plugin without the grant, which a
  mini asks for only on `grant-ready` (*Permissions* above). Zellij drops
  the first `ModeUpdate` and the `GlobalAttentionUpdate` snapshot it sends
  at `subscribe`, and a grant replays neither. So every granted answer
  subscribes to `GlobalAttentionUpdate` again (`Effect::ReplayGlobalAttention`)
  and Zellij sends the snapshot again: one subscription per granted answer,
  not a read, nothing blocks. The snapshot names the current session too
  (*Why not `SessionUpdate`*, §9). The palette and the input mode come only
  with `ModeUpdate`: a mini keeps the default colors until the client
  changes mode or tab, or another plugin loads.
- **Its first manifest** settles a mini (`PluginRuntime::settle`). It comes
  back up when its full rail is collapsed, or when its pane has no name yet
  and another tab shows its mini (a tab opened in mini mode). Then it names
  its pane.
- **Every manifest** corrects what an instance believes of its own pane, and
  each rail follows the other into mini mode only, on the edge: the mini
  coming up collapses the full rail, the full rail going away brings the mini
  up. Nothing but a toggle leaves mini mode, so the collapse a new mini
  instance does at load moves no full rail, and a manifest that still shows
  the state before a toggle moves nothing.
- **A settled mini that chose to be shown** comes back up whenever a manifest
  shows its full rail collapsed: only another client's new instance,
  collapsing blind at load, takes its pane down. That instance's `settle`
  would bring it back, but its client may leave first (ICH-776). The choice
  is the side the instance last picked (load, settle, toggle, edge, this
  repair), never what a manifest showed: a manifest older than a toggle out
  of mini mode can show the mini up and then both rails down before the full
  rail lands, which is the toggle, not another client.
- **`sidebar-toggle`** flips an instance that knows its pair: a full rail with
  a ready mini, a settled mini. Any other does not flip. It cannot tell which
  way the session went, because another client's instance may have moved its
  pane already. It waits two ticks, looks at the session, and follows what it
  finds.

`PaneUpdate` reaches the active tab only, so a rail in a background tab asks
for one `SessionUpdate`, which carries the session's manifest to every
instance (`Effect::WatchSession`): at its grant when no manifest has shown its
pane, and two ticks after a toggle that found it without its pair. The glue
subscribes, re-declares the pane's selectability (Zellij answers every
`SetSelectable` with a state report), and unsubscribes at the first event that
holds its pane. This is a subscription, not a read: nothing blocks, and its
rate is the grants and the user's toggles. Staying subscribed costs too much.
With 12 tabs, 24 rails subscribed from `load` got their grant after 3.7–8.7 s
(the slowest one) instead of 0.5–1.3 s. Limits:

- A client that attaches to a session showing its mini rails sees them
  disappear and come back: its new instances collapse at load and settle on
  their first manifest. That took 13–132 ms with 5 tabs, and up to about 2 s
  with 12, measured before a mini waited for its grant slot (*Permissions*,
  up to 2.1 s more; not measured again).
- A client that leaves before its minis settle leaves the tabs no client
  shows with no rail until one does: no manifest reaches their instances.
  The tab a remaining client shows gets its mini back at once, a tab in the
  background on its first visit, and a toggle moves both kinds along.
- A tab whose rail did not know its pair follows a toggle one to two seconds
  late (2 s in a quiet session, where the toggle arms the ticks): a tab
  nobody visited, on the first toggle of a session. Showing the tab pairs
  its rail at once.
- A toggle in the moment between an instance's load and its first manifest
  can leave that tab out of step with the others until a later toggle or
  until the tab is shown.

`new_tab_template` is mandatory. When omitted, Zellij derives one from
`default_tab_template` and drops a `children` nested inside a split
([zellij#3247](https://github.com/zellij-org/zellij/issues/3247)); the new tab
then has no focusable terminal. A top-level `children` (the stock compact
layout) is unaffected; only the nested case is. The same nesting has a second
edge: a `tab` node whose body declares no pane fills the nested `children`
with nothing, so Zellij spawns no terminal for it
([zellij#5618](https://github.com/zellij-org/zellij/issues/5618)) — the tab
opens with the rail alone (*Selectability* above is what keeps such a tab,
and the session, alive). `layout::empty_tab_bodies` names those tabs for the
doctor and `--inject`. Plugin nodes stay on their own lines: Zellij's KDL
parser rejected a one-line `{ plugin location="radar" }` without a trailing
`;` (seen on 0.44).

## 6. Timer and cadence

Zellij's timer is one-shot, so the plugin re-arms it each fire at one of three
speeds or not at all (`PluginRuntime::desired_cadence`):

- **Fast (1 Hz)** while there is tick-windowed work: the permission request
  still in flight; a spinning glyph (`TrackedObservation::animating`: Running
  and not steady); an active ping flash (two ticks after a pane flips to
  Pending); a peer's spinner or heartbeat the rail drew
  (`PluginRuntime::peer_spin`, §9);
  a pending cross-session cycle selection awaiting its
  idle-commit; and the two ticks a rail waits after a toggle before it looks
  for its pair (§5, *The rail pair*).
- **Frame** is Fast subdivided for the spinner, used instead of Fast only
  while this rail is visible, granted, and something spins faster than the
  tick (`PluginRuntime::spinner_rate`). The rate is `spinner_fps` (default
  4 Hz) while something spins at full speed (animating and not yet eased,
  `RadarState::has_full_speed_spinner`, or a peer's full-speed spinner on
  screen), and `min_spinner_fps`, when set, while every spinner is eased.
  Each fire advances the render-only `frame` clock and repaints (a fire that
  lands after the last such spinner stopped paints nothing); the full tick
  runs only once the fires' reported elapsed adds up to a second, so `tick`
  keeps meaning seconds.
  Only a Slow arm is ever topped up (to Fast or Frame): two sub-second fires
  in flight could not be told apart by elapsed, so a Fast↔Frame switch waits
  for the in-flight fire. Hidden rails, long-runners eased to the blink, and
  a rate of 1 stay on plain Fast. An eased spinner with a rate of its own
  cannot read `frame`, whose pace is whichever cadence is armed: its frame
  comes from `tick` and the share of the second the fires have added up
  (`PluginRuntime::eased_frame`), so it keeps its rate beside a faster row
  and when it does not divide `spinner_fps`. With both rates equal it reads
  `frame`, and the two rows show one glyph. The cadence counts a local
  spinner even when the height cut dropped its row: a long run keeps Frame
  armed at `min_spinner_fps` for a row the rail does not show, the limit a
  full-speed local spinner already has.
- **Slow (once a minute)** once none of that holds but a minute-granular age
  is still changing (an unsaturated pending wait tag, or a running
  background task's age under `task_lines lines`).
- **Disarmed** in two shapes: idle (every age has saturated) and denied (a
  permission-denied rail disarms unconditionally, since no clearing event will
  ever arrive).

Steady rows never pin Fast: a `server` row or a remote session costs zero
ticks. A shell command with a service word (`npm run dev`) is `Kind::Server`
and steady too; any other long-running shell command is `Kind::Command`, so
it spins and keeps Fast armed while it runs. A `done`, `error`, or
`pending` row is terminal and does not keep Fast alive.

## 7. Render gate

Zellij delivers every `PaneAttentionChanged`, `CwdChanged`, and pipe message
to every tab's instance, each running under a wasm interpreter, so one busy
pane multiplies across N tabs at interpreter prices. Three layers keep
repaints proportional to change:

1. **Intake no-ops.** An intake that changed nothing rows-visible reports a
   default `RadarChange`: an identical `TabUpdate`, a `PaneAttentionChanged`
   that leaves the observation unchanged, a `CwdChanged` (naming rides the
   `RenameTab` effect's own `TabUpdate` echo).
2. **Rows-diff gate.** `project` drops a requested render whose content key
   (rows, badge, theme, status hues, shown mode) equals what
   the last `render()` drew (`last_render_key`). Every `PaneUpdate` requests a render;
   this gate drops the identical ones. `force_render` bypasses it for timer
   frames and config overrides, which change the drawing without changing the
   key.
3. **Visibility gate.** `Event::Visible(false)` (tab switch, tab close, layout
   apply, client detach) marks the instance hidden: it paints nothing, ticks
   included. Nothing else changes: state keeps ticking at full cadence, so a
   hidden instance never drifts from its siblings. `Visible(true)`
   force-renders the skipped frame. Zellij never sends `Visible` at load, so
   an instance starts visible, and any manifest it receives (which only reach
   active-tab plugins) also clears the flag — the bias is toward painting,
   since a wrongly hidden rail would be a stale screen. Under the interpreter
   the paint is over 95 % of a tick's cost, so this is what makes N tabs cost
   about one.

Underneath all three: `RadarState::generation` (bumped by every mutator of
anything `rows()` reads) and the `rows()` memo keyed on `(generation, the
tabs mid-flash)` — the tick reaches a row only through the ping flash.
One roll-up per event, shared by the own-counts derive, the gate compare, and
the render. A missed `touch()` is a stale-rail bug, not a slow one.

## 8. Tab naming

zj-radar names tabs, push-sourced. `TabNamer` takes the top of one ordered
candidate list (`name_candidates`):

1. The focused pane's project name, then any pane's.
2. The focused pane's cwd basename, then any pane's. A cwd inside an agent
   worktree (`/.claude/worktrees/`, `/.Codex/worktrees/`) resolves to the
   parent repo's basename.
3. The focused pane's title, then any pane's (`PaneInfo.title`, with a
   leading braille spinner and Zellij's `Pane #N` placeholder dropped).

**Manual names win.** Under `naming managed` (the default) the namer
overwrites only a default `Tab #N` or a name it applied itself; `force`
overwrites manual names too; `off` renames nothing. An applied name sticks
while any pane still justifies it, so moving focus between panes in different
repos does not flip the name.

**Project name.** `RadarState::rename_tabs` queues each new cwd of the
instance's own tab once (`repo_names`), and the runtime emits
`Effect::ResolveRepo` for it: an async `run_command` of
`git -C <cwd> remote get-url origin`. The `RunCommandResult` comes back as
`repo_resolved`; `repo_from_remote` takes the URL's last path segment without
`.git`. A found name makes the tab re-pick once (`TabNamer::repick`), so a cwd
basename already applied does not stick over it. A cwd with no remote, or
whose path does not exist locally, keeps the basename. For a remote pane
that is the basename of the remote cwd the pane reports.

**Cwd.** Cwds arrive from `CwdChanged`. A freshly opened pane of the
instance's own tab that has not sent one yet gets one `Effect::ResolveCwd`
read (`get_pane_cwd`), focused panes first, at most
`MAX_CWD_BOOTSTRAP_PER_UPDATE` (8) per manifest, never repeated for the same
pane id. Other tabs' panes are left to their own instances, the only ones
that name those tabs. The bootstrap is skipped under `naming off`.

**Write authority is per tab.** Renames are `rename_tab_with_id` (stable
`TabId`, never position) and fire only on change. Each instance learns its own
plugin pane's position from `PaneUpdate`, correlates it once with `TabUpdate`,
and retains the `TabId`; it emits no renames until that resolves. This stops a
stale background instance from applying its private history to another tab
after navigation, and keeps close/reorder events from redirecting ownership.

**In-flight guard.** `TabNamer` remembers the name a tab showed when a rename
was sent (`in_flight`). Until that name changes (the echo, a manual rename),
it does not send the same rename again: a duplicate sent before the echo could
land after a manual rename and overwrite it.

## 9. Cross-session badge

One session's rail shows counts for every other session on the Zellij server,
with click or cycle to switch. Peers are pushed by Zellij's
`GlobalAttentionUpdate`; Zellij also sends the current set when a plugin
subscribes. `lib.rs` drops the current session and copies each peer into an
`attention::PeerSession`:

- Items are the terminal panes with attention, with their tab id, tab name,
  pane title, and attention. Zellij lists every pane that is not idle, plus
  watched or remembered idle ones, without a cap. It never lists an idle pane
  it never saw active, so the items alone miss a plain idle shell (the peer
  preview below fills it in).
- Zellij's own counts are dropped: they include running shell commands.

**Counting rule.** `sessions::reported` decides for this session's row and
for every peer: a pane counts unless it is Idle
(muted, quiet, and new-output panes arrive Idle) or a running shell command
(a dev server or a long build can run for hours). `sessions::counts` turns a counted
pane into `running` while Running from a program, and into `attention` while
it needs you, a failed command included. Done panes count in neither. Zellij
reports outward by nearly the same rule
(`host_program_status`); there a running `zellij run` pane still counts.

**Tree rule.** A peer's tree has a row for every item Zellij sent, counted or
not: Idle panes and running shell commands included, each with its status.
A row's label is the attention text, or the pane title when the text is empty.
With a cached preview, every other terminal pane of the peer gets an idle row
too (*Peer previews*, below).

An idle row with no kind of its own takes the agent kind its pane last
reported (ICH-692). Zellij sends no `app` for an idle pane, a seen Done
included, so `PeerSession::summary` lists each item's program in
`pane_kinds`, over every item: the `app` kind, or `None` for a shell command
or a program whose `app` names no kind, which means the agent left. `Sessions::update_global` keeps the last kind per
pane in `known_kinds`, and `Sessions::badge` gives it to the idle `other`
rows, from an item or from the preview. It lives in memory, per rail: a rail
loaded after the agent went idle, or an agent never seen active (only
`state=idle`), shows `⦿` until the agent reports again. An agent that exits
while idle keeps its mark until Zellij sends a shell-command item for that
pane, which happens only for a command that fails or that runs past
`done_threshold_secs` unseen, or for any running one with `track_commands`;
a short command leaves no item. The kinds follow the session's name, so a
rename, or a scan the peer misses, drops them. The row stays idle, so it
counts for nothing and gives way first under a cut.

The rule reads the pane's status, and the two sides read it from different
places. Peers carry Zellij's status only: `GlobalAttentionUpdate` has no OSC
7501 child records. This session's row reads its rail rows, where a pane with
child records and no root takes its most severe child (Opencode,
`NativePane::observation`). Such a pane can count in its own session and not
in the others, where Zellij reports it Idle: a working child counts as
running, and a child error already seen or a child blocked dismissed with `✓`
still counts as attention.

`PeerSession::summary` folds the items into the badge's `SessionSummary`:
counts over every reported item, a tree over every item, tabs in first-seen
item order, the tree bounded by `MAX_TABS` and `MAX_PANES_PER_TAB`, labels
sanitized.
`PluginRuntime::global_attention_with_current` hands the set to
`Sessions::update_global`. Zellij owns liveness: a session it reports is live,
one it stops reporting is gone, so there is no file IO and no staleness
grading.

This session's own row is `Sessions::set_own`, fed with counts derived from
the rail rows (`summary_counts`, by the same rule) whenever the radar
generation moves. The local rail's rows stay tab-level summaries. With
`session_tree` on, the footer tally adds each peer's `running` and
`attention`, folded or not: one total, local tabs by headline plus peer panes
by the badge rule (ICH-693). The header's `{n}!` badge shows the same
need-you total (`rail_tally`, ICH-786). A known limit: a local pane that runs
`zellij attach <peer>` counts that peer's work twice, in the tally and the
header badge. The nested client forwards the peer's aggregate status to its
pane as OSC 7501 `app=zellij` (a Running `Kind::Remote` tab here), and the
peer's own row counts it again; the rail cannot tell which session a nested
client shows. Pure state in `sessions.rs`,
wiring in `runtime.rs`, render in `render.rs::render_session_badge`
(headings) and `render_peer_children` (the `session_tree` tree).

**Session tree (`session_tree`, display-only).** The option only decides
whether this rail draws peers' trees. Off, `Sessions::set_show_trees` drops
peers' trees on read, so their tree-only edges never repaint this rail. On,
`Sessions::badge()` passes the summary's tree through, merged with the peer's
cached tab list when it has one (*Peer previews*, below). On screen, the current session's
heading sits right above the local cards. Peers that sort before it render
above that heading; peers that sort after it follow the cards and the idle
strip. Each peer's heading carries its tree. One `section_rule` line, a
full-width `─` in the border's `Role::Muted`, splits two consecutive sessions;
it replaces the last card's gap when a peer follows the cards. The rules are
reserved out of the body budget like the headings, and the overflow window that
keeps the current heading on the rail counts two rows (heading and rule) per
heading above it. Peer rows are the lowest-priority content lines on the rail:
they get only the height left after the planned cards and the bottom region
(the footer), so a large peer can never fold a local
tab or push the footer off. The live lines of later peers are held back
before an earlier peer takes its share (`peer_live_lines`). Under a cut, a
peer tree drops its idle lines first, from the last: idle pane lines, then
the lines of all-idle tabs, so a pane waiting on the user stays
(`render_peer_children`).

A session's rows indent under its heading (ICH-761). A peer's tab row has no
connector: its glyph sits at column 2, under the heading's name. A peer's
pane row draws `├`/`└` at column 2 and its glyph at column 4; `└` closes the
last pane row shown under a tab, also when a cut hides the rest. The local
cards indent only while the current heading is drawn (`render_body`'s
`indent`): every card line keeps the spine or its space at column 0 and moves
its text one column right, so the tab glyph sits at column 2, a pane's
connector at column 2, and `+N more` and the task lines follow. The idle
strip under them starts at column 2. The card background still spans the
full width, and the rules start at column 0. Every width budget counts the
extra column; below its minimum width an indented tab row or `+N more` falls
back to one plain line clamped to the width, as `prefixed_line` does, so no
line of an indented rail passes the width. Without a drawn current heading
(`session_tree` off, a single session, or the own name not known yet) the
cards render as before.

**Tab lines (`tab_separator`, on by default).** A `tab_rule` line, a
full-width `─` in `Hues::tab_rule` (the theme's text base blended toward its
background by 0.90, past `Role::Muted`'s 0.45; `Role::Muted` itself without
truecolor), splits two consecutive tabs of the local cards and of an
expanded peer's tree. The lines are the last thing `render_body` budgets:
the cards, the idle strip, the footer and the peer trees plan exactly as
with the option off, and the lines take only the rows all of that leaves
over. The local cards come first, then each peer tree in drawing order; each
section gets all its lines or none, and the first section that does not fit
stops the rest, so with the same content shown a taller rail never takes a
line away. Content still comes first: a row more that unfolds idle tabs out
of the strip can leave the lines no rows. Between two cards
with a gap the line takes the gap's row and costs nothing (`cards`,
`comfortable`); in `compact` each line costs a row. A peer tree takes lines
only when shown whole. The lines carry no target, so lockstep holds. One
consequence of all or none: in `compact` one row less of height can drop
every local line at once, moving the cards under them up. The mini rail
draws no tab lines.

**Peer rows: color and spinner.** A pane row that is not Idle is painted
like a local pane line (`emit_pane_line`): the glyph in the status hue and
bold, the mark and the label in `dim_strong`, a Pending label in the
attention hue. A tab row colors its glyph alone, by its most severe pane. An
Idle row stays `idle_text`. A Running pane takes the local faces
(`peer_face`): a steady kind holds `■`, any other spins on the frame clock
and eases, to the tick-paced blink or to `min_spinner_fps`, after
`EASE_AFTER_TICKS` seconds of work.
The ease reads the wall clock against `SummaryPane::since_s`, the start
Zellij reports. Zellij moves that start on every record update, so
`Sessions::update_global` keeps the first one while the pane stays Running.
That is the first start this instance saw, not the start of the work: a rail
loaded later (a new tab) counts from the record's last update, and can spin
at full speed a pane an older rail already shows eased. Two runs Zellij
reports in one push (it debounces the peers) read as one Running pane, so
the second run keeps the start of the first.

A peer's work is no state of this session, so the timer ticks for it only
while one of its spinning rows is on screen, and only the paint knows that:
the height cut depends on the cards' heights. Each peer `Line` carries a
`PeerSpin` (`Still`, `Beat`, `Eased`, `Full`), and `RenderedRail::peer_spin`
is the liveliest one among the lines that survived every cut; a line too
narrow to show its glyph counts as `Still`.
`PluginRuntime::peer_spin` reads it from the last paint, and reads `Still`
for a rail that does not paint or that no manifest placed on a screen
(`placed`). A `project` pass or a frame fire on a rail that does not paint
clears it, so a reveal never arms for a spinner that left while the rail
was dark. It keeps Fast armed, and Frame while it is `Full`, or `Eased` with
`min_spinner_fps` above 1 (§6). The paint comes after the event's `project` pass, so the wasm glue's `render`
calls `arm_after_render` and runs its `SetTimeout` before it prints the
frame: a host command and the frame share stdout, and Zellij reads
everything written so far as the command. A spinner that leaves the screen
(a cut, a fold, the work ending) arms nothing more: the fire already in
flight lands, repaints nothing, and the chain ends, unless the agent still
beats the header rule (below): then that fire re-arms Fast. It adds no host
read and no work to `Sessions::badge()`.

The header heartbeat beats for a peer too (ICH-693): with `session_tree` on,
a peer whose agent is at work drives the `◆` on the `═` rule, even folded or
cut off below. `PeerSession::summary` sets `SessionSummary::animating` from
every item when the push arrives, by the local glyph rule: a counted Running
pane (so not a shell command) of a kind that is not steady. A collapsed peer
reaches the render without its tree, so the render cannot derive it. The
rule's `Line` then carries `PeerSpin::Beat`, and the timer path above keeps
Fast armed while a paint shows it: never Frame, since the beat moves one
column per tick. Cards density has no rule, so there is no beat: only a
peer's tree lines on screen arm the timer. A mini draws no header; its peer
tab lines arm like tree lines.

"On screen" is Zellij's word, and `Visible` is per pane, not per client. A
tab one client left while another still views it stays visible to the first
client's instance: with a peer's spinner on it, that instance keeps ticking
at its spinner's rate for a rail its client does not see. A local spinner has
the same limit (`fast_cadence` reads the same `paints()`).

**Folds (`session_tree` on).** Every heading starts with a one-cell
`HotspotAction::ToggleSession` button in the marker column: `▸` collapsed,
`▾` expanded. A peer's button is `Role::Accent`, selected or not; the
current session's takes `spine_role`, like the rest of its line. `Sessions` keeps a name → expanded map; an unset name means a
peer collapsed and the current session expanded, and `update_global` forgets
the names of sessions that left. With `autocompact false`
(`Sessions::set_autocompact`) an unset name means expanded for every
session. One rule (`Sessions::is_expanded`) answers both `badge()` and
`preview_requests`, so a peer drawn expanded is always one that may ask. `Sessions::badge()` sets
`BadgeEntry::collapsed` (always false with the tree off) and hands a
collapsed peer over without its tree, so its tree-only edges stay out of the
render key and never repaint the rail. A collapsed current session drops the
local cards and the idle strip from `render_body`'s plan; the header, its
heading, and the bottom region stay. That needs a drawn heading, so with a
single session the cards always show.

Each rail is its own instance, so the fold travels like `sidebar-toggle`:
the click folds the clicked rail at once and emits
`Effect::BroadcastSessionFold`, a `zellij pipe` through `run_command` with the
internal `cmd.v1` verb `session-expand <at_ms> <name>` or
`session-collapse <at_ms> <name>`. Every rail of the session, hidden or not
and for every client, applies it (`PluginRuntime::session_fold`, inert until
granted); a rail off screen records it without painting. The verb carries the
final state, not a flip, so the clicked rail's own echo is a no-op. It also
carries the click's wall-clock time: each `zellij pipe` run is its own task in
Zellij, so two quick clicks can land in either order, and `Sessions` drops a
fold older than the one it applied last. All rails share the server's clock,
so the times compare across tabs and clients. It is one
host call per click, never per event or tick (§1). The map lives in memory
only: a rail loaded after the click (a new tab) starts from the defaults.

**Peer previews (ICH-649).** Items alone miss a peer tab of plain idle
shells (see the list above), so an expanded peer also asks Zellij for its tab
list: `Effect::RequestSessionPreview` calls `get_session_preview`, which Zellij
runs in a background job and answers with a `SessionPreview` event to the
asking instance only (the event needs `ReadPaneContents`). The request names
a tab index the peer has not, so the answer skips the ANSI dump of a pane
(~25 KB measured) and still lists every tab with its panes (id, title, plugin
or not), in Zellij's order (~1 ms measured on one machine).
`PreviewTab::bounded` drops the plugin panes, sanitizes the tab names and the
pane titles, and caps the tabs at `MAX_TABS`.

`Sessions::preview_requests` decides when to ask, and nothing else asks
(§1): the expand of a peer (its `▸` click, or a `session-expand` that changes
the fold on a rail on screen; the clicked rail's echo changes nothing), the
reveal of a rail with expanded peers (`Visible(true)` or a manifest), and a
`GlobalAttentionUpdate` whose items the cached list cannot explain: a pane id
it does not place, or a tab renamed since. A peer expanded by
`autocompact false` has no click to ask on, so a `GlobalAttentionUpdate`
also asks for one with no cache yet (a peer that just appeared). Only a rail
a manifest placed on screen asks (`PluginRuntime::placed`): a fresh instance
counts as visible even in a background tab, and a push can land before its
grant (the snapshot of `load` does not: Zellij drops it and sends it again
at the grant, §5 *The rail pair*). So a rail's first manifest
asks like a reveal, and so does the grant when the manifest came first. A
`config.v1` that turns `session_tree` on or flips `autocompact` asks like a
reveal too. Never the timer, never a hidden
rail, at most one request in flight per peer; an unanswered one stops
blocking after 5 s, checked at the next trigger. A mismatch the next answer
still shows is settled and asks no more, so a pane the preview never lists
cannot loop. An answer that a push overtook (the push landed while it was in
flight, so the answer may predate those items) settles nothing, and the same
check runs as it lands: one more request if the items still disagree.

After a failed answer a push asks again too (ICH-785): a session that just
started answers with no tab, or with tabs that have no pane yet, and then
sends no push of its own while its shells idle (Zellij pushes only a changed
`SessionAttention`, and idle panes are not in it). So a later
`GlobalAttentionUpdate`, from any session, asks again for an expanded peer
whose answer failed, if it comes at least 2 s after the failure
(`PREVIEW_RETRY_AFTER_MS`: a failure comes back in milliseconds, and pushes
from a busy session would spend the retries before the peer is ready). Pushes
ask at most twice (`PREVIEW_PUSH_RETRIES`); a good answer, an expand or a
reveal gives both back. The check that runs as an answer lands never
retries a failure, so one peer's answer cannot ask for another.

`Sessions::badge()` merges an expanded peer's cached list with its items:
every previewed tab in Zellij's order, `position` its Zellij position (a tab
only the items know has none: they carry no position). Items
land in a tab by pane id (that tab takes the item's newer name), else by a
tab name no other previewed tab shares; the rest of each item tab (a tab
newer than the list) gets a tab of its own after the previewed ones, even
past `MAX_TABS`, since item tabs are capped already. A previewed tab lists
its panes in the preview's order: a pane with an item keeps the item's row
and state, and a pane with none gets an idle `Other` row labelled by its
title (ICH-657); items placed by tab name follow. Over `MAX_PANES_PER_TAB`,
these idle rows give way first, from the last. A click on a pane row
switches to the peer and focuses that pane; a click on a tab line focuses the
tab's first previewed terminal pane (`SummaryTab::focus_pane`), so a tab
moved since the preview still lands right. The titles are as old as the
cached list: a retitle sends no push, so it shows at the next request. Counts never read the list. A failed answer (an error, a timeout,
or no terminal pane in any tab) drops the cache, and the tree is the items' alone again; a
collapse keeps it, so the next expand shows it at once and asks for a fresh
one. A peer that leaves `GlobalAttentionUpdate` loses its cache, and a late
answer for it is dropped.

The limit is staleness: a push asks again only for an item the list cannot
place. A tab opened, closed, renamed or moved without such an item (an
all-idle tab, or a tab closed together with its items) shows at the next
request (an expand, a reveal, or a push the list cannot explain); until then
a closed tab still lists as idle. A peer whose answer failed while it was
starting lists its tabs at the next push at least 2 s later; while every
session stays still no push comes, and the tabs show at the next reveal.

**Mini rail (ICH-752).** With `session_tree` on and two sessions or more,
the mini rail shows them under `»` in the badge order: the peers sorting
before the current session, the current one heading the local tab lines,
then the peers after it, one `section_rule` between two. A title is the
name cut to the width, with no `…`: the current one in the active tab's
spine color and click-inert, a peer in `idle_text` switching to it like its
full rail heading, bold when the cycle picks it. An expanded peer lists one
`NN ●` line per tab: the glyph of its most severe pane, spinning like the
full rail's tab line, and the tab's Zellij position, or `?` when only the
items know the tab (no preview yet, a failed one, or a tab the preview does
not list). A position goes stale like the tree (above): a tab closed or
moved in the peer shows at the next request. The mini has no `▸`/`▾`: it
follows the fold the full rail's clicks and the `session-expand` /
`session-collapse` verbs broadcast, so a mini instance loaded after a click,
or before its grant, starts from the default fold. The current session's
fold does not apply: the local tabs always show. A peer title ends in the
glyph of its counts (`◆` with attention, else the running glyph) while a
counted line of that peer is off the mini: folded, cut, or past the
tree's caps. Only counted states light it, like the counts: a Done tab cut
off does not.

The local tabs come first: `»` and the local tab lines plan on the whole
height as without the tree (`plan_overflow`). The sessions come in only
when every local tab is on the mini (no `+N`) and every title and rule fits
in the rows left, so a taller mini never takes them away; else the mini
keeps its plain face. The peer tab lines take the rest, split like the full
rail's trees: earlier peers first, the live lines of later peers held back
first, idle tabs out first. Narrower than 3 columns, the plain face too.
The mini asks for previews like the full rail, whichever of the two is on
screen; a mini whose full rail a manifest still shows expanded (a manifest
lagging a toggle) holds its request until the next manifest.

**Why not `SessionUpdate`.** At the pinned Zellij rev, `SessionUpdate`'s peer
list is refreshed only on request: a plugin calling the blocking
`get_session_list()`, or a client asking for the session list
(`Screen::update_session_infos`). Nothing here asks, and asking would break
§1. `GlobalAttentionUpdate` is pushed and already carries each peer's counts
and attention panes. The session's own name arrives push-style via
`Event::ModeUpdate`, and may legitimately be `None` before Zellij assigns one.
`GlobalAttentionUpdate` names it too (`current_session`), and that name
stands in for the name until a `ModeUpdate` gives one: a mini granted late
never got the first `ModeUpdate`. Each update replaces the name it stands
in for, since the snapshot replayed at a late grant can predate a rename.
`ModeUpdate` wins, since it carries a rename at once while the global
update lags it by up to a peer scan.
The one `SessionUpdate` a rail takes for its pair (§5, *The rail pair*) is
read for the current session's pane manifest only, never for the peer list.

**Badge.** `Sessions::badge()` is re-derived on every call. It renders zero
lines while only the current session is known; from two entries on, one line
per session in the order shared with cycling: every session by name (ignoring
case, the exact name breaking ties), the current one in its place, so a switch
or an attention edge moves no line. The first cycle tap selects the entry next
to the current one in the tap's direction (after it for `session-next`, before
it for `session-prev`), wrapping. Each line shows the name plus running and attention counts
when nonzero. The current line carries a `•` (the fold button with `session_tree` on) and no click target. Marker and
label take the active-tab spine's color (`spine_role`: accent, attention while that tab is Pending or Error), so the
current line reads as one color. A peer's marker is a space in `idle_text`, or
its fold button in `Role::Accent` with `session_tree` on. A pending cycle
selection renders bold.

**Switching.** A click on a peer line, or a cycle commit, emits
`Effect::SwitchSession`. Peer tab positions from items are ordinals, not
Zellij positions, so the arrival focus is the first pane waiting on the user,
by pane id (`switch_session_with_focus`). An idle tab from a peer preview
focuses its first previewed terminal pane; only a previewed tab with no
terminal pane steers by its Zellij position (the glue adds one: Zellij's is
1-based there).

**Cycling.** `session-next` / `session-prev` on the `cmd.v1` pipe advance a
highlight through the shared order, wrapping. A tap
only moves the highlight and sets a "tap landed" flag; `Sessions::tick` runs
on every timer fire while a selection is pending, and a fire whose interval
saw a tap clears the flag and skips. Only a fire whose whole interval was
tap-free commits, so the commit lands at least one quiet interval after the
last tap. The target is re-resolved by session name, never list position, so
peers joining or leaving mid-cycle cannot retarget it; a selection whose
session vanished is dropped. Landing back on the current session cancels.

## 10. Setup analysis (CLI)

`zj-radar setup` learns the world through a pure
`analyze_zellij(&ZellijEnv) -> ZellijFacts` in
`crates/cli/src/setup/analyze.rs`, fed already-read values by the IO shell.
`ZellijFacts` is the single home for derived facts: alias present (managed vs
unmanaged, store path), wasm present, rail injected, body-less tabs, grant
present, config managed, and the Zellij version checked against
`MIN_SUPPORTED_ZELLIJ`. Both consumers project from it: `zellij_check_items`
renders `--check`, and the install orchestrator gates on it. The pure mutator
(`edit_zellij` → `Outcome`) shares only the low-level detectors in
`setup/detect.rs`.

`zellij` is the default target. Agents need no setup, and naming a former
agent target (`claude`, `codex`, `opencode`, `pi`, `omp`) fails with a hint on
how to remove an old adapter. The opt-in `shell [bash|zsh]` target
(`setup/shell.rs`) adds a marked block to the shell's rc file that writes OSC
133 prompt marks, so Zellij learns each command's exit code; the plugin needs
no code for it.

## 11. Build and packaging

- Rust, `zellij-tile` pinned at `=0.46.0` from crates.io, target
  `wasm32-wasip1`. A text-pin test in `lib.rs` keeps `MIN_SUPPORTED_ZELLIJ`
  on that pin. The artifact is a binary crate, not `cdylib`: Zellij loads plugins as WASI
  command modules and calls `_start`, which `register_plugin!`'s generated
  `main` provides.
- Zellij runs one instance per tab per attached client (a detached client's
  instances linger hidden), each under the wasmi interpreter with its own
  linear memory, so per-instance fixed cost is paid N times. The
  release profile optimizes for size, `crates/plugin/build.rs` shrinks the
  WASI shadow stack (the bulk of initial memory) to 256 KiB, and the flake
  runs binaryen's `wasm-opt -Oz` over the release wasm, which executes
  measurably fewer instructions than rustc's output alone.
- The dev loop never reloads in place (Zellij does not safely hot-reload
  layout-created plugins); every `just dev` is a fresh sandboxed session
  ([`CONTRIBUTING.md`](../CONTRIBUTING.md#dev-loop)).
- The flake builds the wasm hermetically with `crane`; `nix flake check` runs
  in CI. Consuming from Nix: [`install.md`](install.md#nix--home-manager).
- Releases: one tag ships the wasm and static CLI tarballs; the CLI crate is
  published to crates.io by hand ([`RELEASING.md`](../RELEASING.md)).
- `zj-radar update` moves the CLI and the wasm as one, because they share the
  permission set and the setup expectations, and a hand-run upgrade of only
  one half is the drift that broke installs before. It replaces the binary
  first, then re-executes the *new* binary for `setup zellij --download`, so
  the wasm it fetches is its own version; the resolved tag travels with the
  re-exec as `ZJ_RADAR_VERSION` so a release landing mid-run cannot split
  them. Nix and cargo installs are handed back to their tool rather than
  overwritten behind its record; `--check` grades the wasm by sha256 against
  the release sidecar, the only version signal a wasm file carries. Pins move
  forward only: refreshing the wasm to an older pin while the binary stays
  put would recreate the split.

## 12. Non-goals and follow-ups

- **Floating dashboard overlay.** The inline badge (§9) is a few rail lines,
  not a panel; the floating dashboard stays a non-goal.
- **Launchable floating mode** (`LaunchOrFocusPlugin`). A different product:
  an on-demand peek, not an ambient column, and it would turn the passive
  renderer into an interactive panel with `Key` handling and focus grabs.
- **Horizontal bar mode.** Would need a from-scratch compact renderer.
- **Collapse-to-strip toggle.**
- **Agent-specific adapters.** An agent that does not emit OSC 7501 shows only
  as a shell command; the fix belongs in the agent.
- **Upstream: report record changes.** Zellij should mark a pane changed
  when its record set changes (`records.apply` already returns whether it
  did), so a child record reaches the rail at once (§5, *Child records
  arrive late*). Proposed in
  [zellij#5906](https://github.com/zellij-org/zellij/pull/5906), open as of
  2026-11-14.
