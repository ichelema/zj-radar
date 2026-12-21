# Using the rail

What the sidebar shows, what the glyphs mean, and what clicking does. The exact
grid for most scenarios is in [`rail-reference.md`](rail-reference.md)
(background-task lines are pinned by render snapshots instead); this page is
the reader's version.

The rail shows the status Zellij already tracks for every pane. Programs
report it to Zellij themselves ([supported agents](producers.md#supported-agents)),
and Zellij tracks shell commands on its own.

## Anatomy

```
 RADAR                     ·3 1!   ← header: tab count, needs-you badge
════════════════════════════════   ← rule (sweeps a ◆ while anything is working)
▌⠋ 1 pinky                         ← focused tab: spine, status, number, name
 ◆ 2 review                    ✓   ← tab that needs you; ✓ marks it seen
 ├ ◆ ✳ needs approval: Bash    ✓   ← pane row: status, kind mark, text
 └ ⠋ ❉ working: write tests        ← last pane in the tab
 ○ 3 notes                         ← plain terminal, nothing tracked
                                   ← spacer
────────────────────────────────
2 working · 1 need you             ← footer tally
```

**Header.** ` RADAR` plus `·N` tabs. When something needs you (a tab, or with
`session_tree true` a pane in another session), `M!` appears in bold, the same
number as the footer's `M need you`. While anything is working,
a `◆` marches along the rule once a second (compact and comfortable densities
only). With [`session_tree true`](#cross-session-badge) an agent at work in
another session counts too; a service, a remote session or a shell command
there does not. `M!` then also adds the panes waiting in the other sessions,
so it can exceed `N`.

**Tab rows.** Column 0 is the spine: `▌` marks the focused tab. The glyph is
the tab's dominant status, most urgent first: `✗` error, `◆` needs you, `⠋`
working, `●` done, `○` idle. Then the tab number and name. With
[`session_tree true`](#cross-session-badge), under your session's line, every
row moves one column right of the spine.

**Pane rows.** Every terminal pane in a tab gets a line under it, joined by
`├` / `└`. Each line is status glyph, kind mark, then the text Zellij shows
for the pane: the program's state and message, with its progress when it
reports one (`working 40%: …`). An idle program that shows no text, such as
an idle Claude Code, falls back to the pane title, as in a peer's tree. A
pane with no status at all, such as an idle shell, shows as idle with the
`⦿` mark and its title (`○ ⦿ /home/me/project`). Plugin panes (the rail
itself, which-key, …) never show. A tab's only pane gets no line when it has
a status but nothing to say (a finished command with no text): the tab row
already shows its glyph. A tab shows at most six pane lines; the rest fold
into `+N more`.

**Focused panes.** Zellij marks a pane that finishes while focused as seen at
once, so its row goes straight to idle.

**Background tasks.** Work an agent reports separately from its own turn (a
subagent, a backgrounded test run) gets its own lines under the agent's pane
row, on a dashed `┊` guide:

```
▌└ ⠋ ✳ working: fix the e2e retries
▌  ┊ ⠋ Run the test suite · 4m     ← still running
▌  ┊ ✗ lint · 2m                   ← failed
▌  ┊ ● explore the repo            ← completed
```

A spinner means the task is still running. Finished tasks read `●` completed,
`✗` failed, or a muted `·` when the task went idle with no outcome. A line
stays as long as the agent keeps reporting the task. At most three lines show
per pane (the rest fold into `┊ +N more`); on a narrow rail they fold into a
`+N` count on the pane row, error-coloured when one failed. Set
`task_lines count` to always show just that count, or `task_lines off` to hide
background tasks ([options](configuration.md#options)). Only agents that
report sub-tasks get these lines
([supported agents](producers.md#supported-agents)).

**Kind marks.** `✳` Claude Code · `❉` Codex · `✺` Opencode · `✴` pi · `✷` omp ·
`✦` Gemini · `$` shell command · `⇄` remote Zellij session · `⦿` any other
program. The mark comes from the program name in its status report; a script
can also pick `⚗` test, `⚙` build, `⇡` deploy, or `❯` server
([full table](producers.md#field-reference)).

**Shell commands.** Zellij tracks the commands you run in a shell, and each
one gets a plain `$` row: a spinner while it runs, then `●` or `✗` with its
exit code (`exit 1`) when it fails. The spinner needs Zellij's
`track_commands`, off by default. The `✗` needs a shell that marks its
prompts (OSC 133): without it a long failed command reads done and a short
one gets no row
([details](activity-model.md#4-where-the-status-comes-from)). For bash and
zsh, `zj-radar setup shell` adds the marks
([setup shell](install.md#mark-failed-shell-commands-setup-shell)). The command text needs the
`ReadPaneContents` permission ([permissions](install.md#permissions));
without it the row shows only the state.

**Remote sessions.** `ssh` into a host whose Zellij reports its status (its
`attention.host_status` setting, on by default), attach there, and the local
pane shows that session's status with the `⇄` mark. While the remote session
is working, its row holds a steady `■` instead of a spinner and its tab line
carries a right-aligned `⇄`.

**Time tags.** Time appears only where it costs you something: a pane that
needs you shows how long it has waited (`· 4m`), and a shell command or other
non-agent program shows how long it has run. Both are whole minutes, from one
minute up, frozen at `1h+`.

**Overflow.** When the cards (tab rows plus their pane rows) need more lines
than the rail has, the idle tabs fold into a `+N idle ▾` strip and the header
count gains `▲`. A card squeezed further drops its idle pane rows first.

**Footer.** With two or more spare lines the rail pins a rule and a tally to the
bottom: `N working`, plus `· M need you` when M is nonzero. With
`session_tree true` the tally adds the counts on the other sessions' lines,
folded or not: one total for every session, which the header's `M!` repeats.
A pane of yours running `zellij attach` to another session counts that
session's work twice, in the tally and in `M!`. With
[`show_mode true`](configuration.md#options) the tally line also carries the
current Zellij mode (`NORMAL`, `LOCKED`, …) flush right.

**Densities.** `cards` (the default) paints each tab as a tinted band using
your theme's colors; `comfortable` separates tabs with a blank line;
`compact` is flush. That is the look with `tab_separator false`: by default
a line separates two tabs in every density (*Tab lines*, below). Card tints need a truecolor terminal, and so do the
status colors of a truecolor theme.

**Tab lines.** With [`tab_separator true`](configuration.md#options), the
default, a dark full-width `─` line separates two tabs, a step darker than
the line between two sessions. In `cards` and `comfortable` it takes the
blank row between the two tabs; in `compact` it takes a row of its own. The
expanded sessions of `session_tree true` draw it between their tabs too. The
lines only use rows nothing else needs: on a short rail they go before any
tab, pane, idle strip or footer line, and a section (your tabs, or one
expanded session) shows all its lines or none. Without truecolor theme
colors the line has the same gray as the line between two sessions.

**Colors.** The rail takes every color from your active Zellij theme: the
status colors from its error, success, and emphasis colors, the card tints
from its text background and foreground. If the theme's text colors are
8-bit or too close to tell apart, the tints come from the colors a pane
reported (OSC 10/11), or a neutral dark. Until Zellij sends the theme, the
status colors are your terminal's ANSI colors.

**Tab names.** With `naming "managed"` (the default) the rail names each tab
after the project its panes are in. A name you set by hand always wins. Next
comes the project name from the directory's git remote (`origin`), then the
directory's name, then the pane title. For a remote (`ssh`) pane the name is
the remote directory's name.

## Mouse

- **Click a tab row** to switch to that tab. **Click a pane row** to switch to
  the tab and focus that pane.
- **Click `✓`** on a row that needs you to mark it seen in Zellij. Zellij then
  stops reporting it as needing you, in every tab's rail and in Zellij's own
  tab marker. Use it when an agent ends a finished turn with a courtesy
  question ("want me to also…?"). A question that actually blocks the agent
  clears on its own when you answer it.
- **Click `«`** at the right of the header to shrink every tab's rail to the
  5-column mini rail, which shows each tab's number and status glyph. **Click
  `»`** at the top of the mini rail to bring the full rail back. Click a tab
  row in the mini rail to switch to that tab. With `session_tree true` and
  another session open, the mini rail also lists the sessions in the full
  rail's order: each name cut to the rail's width, and under an expanded
  session one row per tab. Click a session name to switch to it, and a tab row
  of another session to land on that tab. A `?` stands in for a tab number
  zj-radar does not know yet, and a number can stay stale after a tab of
  that session closes or moves, until the mini rail shows again. A collapsed
  session ends its name in `◆` (or the running glyph) while it needs you (or
  works). The mini rail has no `▸` / `▾`: it follows what you expand or
  collapse in the full rail. Your own
  tabs come first: when they do not all fit, the mini rail shows only them.
  The `«` shows only when the
  layout carries the mini rail
  ([`install.md`](install.md#add-the-sidebar-to-a-layout)). Two Zellij 0.46
  limits apply to it: a session saved in mini mode does not resurrect, and a
  directional split can move the rails
  ([troubleshooting](troubleshooting.md#a-resurrected-session-has-no-rails-or-panes-mini-rail)).
- **Click `▸` / `▾`** at the start of a session line, with
  `session_tree true`, to expand or collapse that session
  ([cross-session badge](#cross-session-badge)).
- Right-click does nothing yet: Zellij does not deliver right-clicks to
  plugins ([zellij#5350](https://github.com/zellij-org/zellij/issues/5350)).

Desktop notifications come from Zellij itself, through its `attention`
settings; the rail sends none.

## Keybinds

Nothing is bound by default. Five verbs are available for your own bindings,
delivered over the `zj_radar.cmd.v1` pipe:

- `attention-next` / `attention-prev` cycle focus through the tabs that need
  you, errored, or finished, in tab order.
- `session-next` / `session-prev` step the cross-session badge selection (below).
- `sidebar-toggle` switches every tab between the full rail and the mini rail.

Bindings for all five, and for changing options from a key, are in
[`configuration.md`](configuration.md#binding-keys-to-commands).

## Cross-session badge

Run more than one Zellij session on the same machine and each rail grows one
line per session, sorted by name (ignoring case), your own session included: switching
session or a change in attention never moves a line. Each line shows the session name with its working and needs-you
pane counts. Your own line starts with `•` and takes the color of the active
tab's `▌` bar: the accent color, or the attention color while that tab waits
for you or failed. Every session counts the same way: an agent that works or waits,
and a shell command that failed, count; a shell command that is still running
(`cargo test`, a dev server) does not, and neither does a muted pane. One
exception: a working Opencode pane counts only in its own session, because
Zellij does not report it as working to the others. With a single session the badge is invisible.
Your own line always stays on screen: when the session lines do not fit under
the header, just enough of the sessions sorting before yours are hidden to keep
it on the last row (with `session_tree true`, on one of the last two rows), and
lines past the bottom of the rail are cut. A session
you are cycling to with `session-next` or `session-prev` stays on screen too,
next to your own line, as long as the lines have room for two (three rows with
`session_tree true`): if it would be hidden, it takes the first row when it
sorts before yours and the last row (with `session_tree true`, one of the last
two) when it sorts after.

- **Click a line** to switch to that session, landing on a pane that needs
  you if it has one.
- **`session_tree true`** ([configuration](configuration.md#options)) expands
  the badge into a tree, in the same name order. Your session's line heads
  your own tabs; each other session sits in its place. A thin gray line, the
  color of the rail's border, separates two sessions. Every session line
  starts with a fold button, `▸` (collapsed) or `▾` (expanded), in place of
  the `•` marker; your own line keeps the color of the `▌` bar, the other
  buttons are in the accent color. Under a session line its rows are indented:
  a tab row starts at column 2, with no `├` / `└`, and a pane row draws its
  `├` / `└` at column 2. Your own tabs move one column right of the spine,
  and the `+N idle ▾` line under them starts at column 2. Click the
  button to expand or collapse that session; click the name to switch, as
  before. Other sessions start collapsed and yours expanded; with
  `autocompact false` ([configuration](configuration.md#options)) every
  session starts expanded, including the one you just switched away from,
  and stays so until you collapse it. An expanded
  session lists, by tab, every pane Zellij reports for it with its status:
  agents, finished panes, failed and running shell commands, and the idle
  panes Zellij remembers or watches. A pane with no status text shows its
  title. A pane row that is not idle takes the colors of a pane row in your
  own tabs: the glyph in its status color, the text dimmed, and the text of
  a pane waiting on you in the attention color. A tab row colors only its
  glyph, by its most severe pane; an idle row stays muted. A working pane
  spins as it does in your own tabs (`spinner_fps`, easing to a slow blink or
  to `min_spinner_fps` after ten minutes of work), and a service or a remote
  session holds the steady `■`. The rail ticks for another session only while
  one of its spinning rows, or the header heartbeat its agents drive, is on screen.
  Zellij does not report idle panes it never saw active, so the rail
  also asks Zellij for that session's tab list when you expand it or the
  rail comes back on screen (or, for a session expanded by `autocompact
  false`, when it first shows): every tab then shows in Zellij's order with
  every terminal pane in it, and a pane Zellij does not report (a plain idle
  shell) shows as idle with its title. Click it to switch to that session
  and focus the pane. A tab or pane opened, closed or renamed in that
  session, or a pane retitled, can show late, at the next expand or tab
  switch, when no agent or command in it changes state. The counts on the
  line do not change.
  An idle agent keeps its mark (`○ ✳` for Claude Code) once the rail has
  seen it at work, waiting, done or failed: Zellij sends no program name for
  an idle pane, so each rail remembers the last one per pane, in memory. A
  rail opened after the agent went idle (a new tab, a restart), or an agent
  never seen active, shows `○ ⦿` until the agent reports again. An agent
  that exits while idle keeps its mark, even on the shell left in its pane,
  until Zellij reports a shell command there: one that fails, or one that
  runs past `done_threshold_secs` (10 s) while no client shows the pane, or
  any running one with `track_commands true`. A short command does not
  clear it. Renaming that session drops every mark it kept, like a rail
  opened later.
  Collapsing your own session hides your tab cards (and the `+N idle` line);
  the header and the footer stay. The fold state is shared by
  every rail of the session, so a tab switch shows the same state; it lives
  in memory, and a tab opened later starts from the defaults. A tree lists at
  most 16 panes per tab and 64 tabs. Click
  a peer pane row to switch there and focus that pane; a peer tab row focuses
  its first listed pane, or the tab's first pane when it lists none. Peer
  rows only use the height left after your local tabs and the
  footer, so a short rail shows fewer of them (or none), dropping idle tab
  lines first; session lines take priority over them. `session_tree` controls
  whether *your* rail draws peers' trees.
- **`session-next` / `session-prev`** move a highlight through the same order.
  The switch happens about a second after your last tap; landing back on your
  own session cancels.

The sessions come from Zellij's own attention tracking: a session Zellij stops
reporting leaves the badge.
