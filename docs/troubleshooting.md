# Troubleshooting

The sidebar lives in your tab templates and runs once per tab, which meets a
few sharp edges in Zellij itself. Each entry is symptom, cause, fix.

## Sidebar shows "needs permission" (or looks blank)

**Symptom:** the rail shows ` RADAR` over an orange `⚠ needs permission` line,
or one rail pane is blank, and tab naming does not work either.

**Why:** the plugin has no grant, so it receives no events and everything
looks dead. The orange face means the grant was denied, or a request is still
unanswered about 4 seconds after it went out; a rail whose grant Zellij answers
from its cache shows ` RADAR` alone for that moment. The blank case is a
request still parked at Zellij's permission prompt: Zellij draws its own y/n
prompt into that plugin pane instead of the rail, where at rail width it is
unreadable ([zellij #4749](https://github.com/zellij-org/zellij/issues/4749)).
You get here when the install-time grant was skipped or went stale: a declined
consent prompt, a `permissions.kdl` the installer refused to edit, a grant
from an older zj-radar that lacks a permission this release requests
([Permissions](install.md#permissions)), an alias pointing at a `/nix/store/`
path, or no resolvable Zellij cache directory.

**Fix:** `zj-radar setup zellij --check`; a non-`ok` `grant` item confirms it.
Then pick the fix for how the rail was installed:

- **With `setup zellij` (or `update`):** run `zj-radar setup zellij -y` to
  pre-authorize, then open a new tab or restart Zellij.
- **In a `zj-radar run` session:** quit and re-run `zj-radar run`; it
  pre-authorizes its own wasm before launching.
- **By hand, or when the two above cannot write the grant:** focus the blank
  rail pane and press `y` blind.

A rail on Zellij older than 0.46.0 does not work at all; no grant fixes it.

## An agent pane shows no status

**Symptom:** an agent works in a pane, but its row never appears or never
leaves idle.

The rail shows what Zellij reports for the pane, and Zellij reports what the
agent sends it over OSC 7501. Nothing needs installing, so check these in
order:

1. **`zj-radar setup zellij --check`.** It flags a Zellij older than 0.46.0
   and a missing grant.
2. **Rule out the rail.** Report a status by hand from a shell in the session,
   as in [Writing your own producer](producers.md#writing-your-own-producer).
   If that row lights up, the rail is fine and the agent sends nothing.
3. **The agent's version.** Each agent reports only from a release with
   OSC 7501 support ([supported agents](producers.md#supported-agents)). omp
   needs a release that contains
   [can1357/oh-my-pi#17147](https://github.com/can1357/oh-my-pi/pull/17147);
   before it, omp's own shell-integration output cleared its working state.
4. **Claude Code's environment.** Claude Code reports nothing when
   `CLAUDE_CODE_DISABLE_TERMINAL_TITLE` is set in its environment, for
   example in a Claude started from another Claude's Bash tool
   ([Claude Code](producers.md#claude-code)). Start it without the variable:
   `env -u CLAUDE_CODE_DISABLE_TERMINAL_TITLE claude`.

**Opencode never shows done.** Opencode reports only working and needs-you,
with no done or error
([anomalyco/opencode#60411](https://github.com/anomalyco/opencode/issues/60411)).
A finished turn reads idle.

## Running shell commands get no row

**Symptom:** a long `cargo test` or `sleep 30` shows nothing on the rail while
it runs.

**Why:** Zellij 0.46.0 ships `track_commands` off, so it never reports a
running command as working.

**Fix:** turn it on in Zellij's `config.kdl`
([activity model](activity-model.md#4-where-the-status-comes-from)). A
`zj-radar run` session ignores that file
([install](install.md#try-it-without-touching-your-config-zj-radar-run)).

## Command rows show no command text

**Symptom:** shell commands get rows, but each one shows only its status.

**Why:** Zellij withholds command text from a plugin without the
`ReadPaneContents` permission. A grant written before this release lacks it.

**Fix:** re-grant as in
[Sidebar shows "needs permission"](#sidebar-shows-needs-permission-or-looks-blank).

## Can't open a new tab (the two-template rule)

**Symptom:** tabs created at runtime (`Ctrl+t n`) contain only the sidebar and
status bar, so keystrokes have nowhere to land.

**Why:** without an explicit `new_tab_template`, Zellij derives one from
`default_tab_template` and drops a `children` placeholder nested inside a
split ([zellij#3247](https://github.com/zellij-org/zellij/issues/3247)). A
left column is exactly that shape.

**Fix:** declare `new_tab_template` with a concrete `pane focus=true`, as in
the [layout snippet](install.md#add-the-sidebar-to-a-layout).

## Tab opens with only the rail (or the session exits at once)

**Symptom:** a tab declared in the layout file opens with the sidebar and
status bar but no terminal. Before the fix for #46 the session instead died
the moment the plugins loaded — `Bye from Zellij!` within a few hundred
milliseconds, every attach — and `zellij --debug`'s log showed
`Failed to resize horizontally/vertically` at `ApplyLayout`, then
`failed to send message to screen` panics in `wasm_bridge.rs`
([#46](https://github.com/marktoda/zj-radar/issues/46)).

**Why:** the layout has a `tab` whose body declares no pane — `tab focus=true`
with nothing inside, or a plain `tab` — beneath a `default_tab_template` that
nests `children` inside the rail's vertical split. A top-level `children`
fills such a tab with a default pane; a nested one gets **nothing** — Zellij
logs `spawn_terminals_for_layout: 0 tiled + 0 floating panes` and emits the
resize warnings ([zellij#5618](https://github.com/zellij-org/zellij/issues/5618)).
The tab's only panes are plugins. Zellij closes any tab with no *selectable*
pane, so when the rail made itself non-selectable at load (as every status-bar
style plugin does), the tab closed — and, as the last tab, the session with
it. The `wasm_bridge` panics in the log are shutdown noise, not the cause.

Since that fix the rail stays selectable until a terminal pane shares its tab,
so the tab survives with the rail focused; open a pane (`Ctrl+p n`) and the
rail hands focus to it and goes passive as usual. The rail is also the
*first* pane in the split, so an empty tab lands with it focused: keystrokes
go nowhere until that pane exists.

**Fix:** give every declared `tab` a pane in its body:

```kdl
tab focus=true {
    pane
}
```

`zj-radar setup zellij --check` reports such tabs as a `tab bodies` warning,
and `--inject` notes them after writing. A layout with **no** `tab` nodes at
all is fine as long as `new_tab_template` is declared (Zellij builds the
first tab from it) — which is why the [two-template rule](#cant-open-a-new-tab-the-two-template-rule)
above matters here too.

## Alt+] hides the rail (or stops cycling)

**Symptom:** `Alt+[` / `Alt+]` (cycle swap layouts) either makes the sidebar
vanish from the current tab or does nothing.

**Why:** any custom layout discards Zellij's built-in swap layouts, so a layout
that declares none has no cycling. And a swap layout replaces the tab's
arrangement wholesale, so an entry that does not include the rail swaps it
away.

**Fix:** the injected rail and
[`examples/radar-sidebar.kdl`](../examples/radar-sidebar.kdl) redeclare
`swap_tiled_layout` with every entry routed through a rail-carrying
`tab_template name="ui"`. Two cases need your hand:

- **A hand-written layout without swap blocks:** copy them from the example,
  or re-run `zj-radar setup zellij --inject`, which adds them when none exist.
- **A layout with its own `swap_tiled_layout` blocks:** `--inject` leaves them
  alone and adds none of its own. Route each entry through the `ui` template:

  ```kdl
  swap_tiled_layout name="vertical" {
      ui max_panes=5 {          // ← was: tab_template { … } or a bare pane tree
          pane split_direction="vertical" {
              pane
              pane { children; }
          }
      }
  }
  ```

## Session crashes with "too many open files" (EMFILE)

**Symptom:** in a long-lived session, `zellij pipe` calls hang, stuck `zellij
pipe` processes pile up, and the Zellij server dies with `Too many open files`.

**Why:** Zellij holds each `zellij pipe` client until every plugin instance has
consumed the message. An instance parked at its permission prompt never does,
so each broadcast leaves one blocked client pinning two server file
descriptors.

**Fix:** grant the prompt so no instance stays wedged
([above](#sidebar-shows-needs-permission-or-looks-blank)). A session started
without the grant shows the prompt on the full rail of each tab: answer it in
every tab. The mini rail asks only once its full rail holds the grant, so it
does not wait for an answer nobody can give. In rare cases, with many tabs
starting together or several clients attached, a mini can still park
([why](design.md#5-plugin--zellij-wiring)); restart the session. A mini that
never asked takes its grant from
`zellij -s <session> pipe --name zj_radar.cmd.v1 -- grant-ready-now`. Give scripted
`zellij pipe` sends a deadline (for example `timeout 5 zellij pipe …`).

## Cards look flat (no colored row backgrounds)

**Symptom:** the per-row card tints are missing, and status glyphs may be
uncolored or in the wrong colors.

**Why:** the tints are truecolor (24-bit) escapes, and so are the status
colors when your Zellij theme is truecolor (the built-in `default` is). A
terminal without truecolor (macOS Terminal.app, the Linux console, a `tmux`
without `RGB`) ignores or misreads them. Layout and click targeting are
unaffected.

**Fix:** use a truecolor terminal (Alacritty, Kitty, WezTerm, iTerm2, foot,
Ghostty). Inside `tmux`: `set -as terminal-features ',*:RGB'`. Otherwise pick
an 8-bit Zellij theme such as `ansi`: the status colors then use the
terminal's own palette (card tints still need truecolor).

## Rail glyphs spill past the sidebar edge

**Symptom:** a status glyph or the `═` rule pushes a row one column too wide.

**Why:** the rail budgets each glyph as one column. Several are East-Asian-Width
Ambiguous codepoints, which a terminal set to ambiguous width = double renders
as two columns. An emoji with a presentation selector (`⚠️`) can measure one
column narrower than it draws.

**Fix:** set ambiguous-character width to narrow (Kitty: default; WezTerm:
`treat_east_asian_ambiguous_width_as_narrow = true`; iTerm2: Profiles → Text →
"Treat ambiguous-width characters as double width" off).

## Focused card's highlight stops short of the pane edge (Ghostty)

**Symptom:** in Ghostty the focused card's background band appears to end one
or two columns before the rail's right edge.

**Why:** the rail paints every column Zellij gives it (verified with real-PTY
tests). Ghostty's window padding is drawn over the trailing columns.

**Fix:** in Ghostty's config, `window-padding-color = extend`.

## A resurrected session has no rails or panes (mini rail)

**Symptom:** a session closed, killed or crashed while it showed the mini
rail comes back as one bare terminal per tab: no rails, no split panes, no
working directories. `zellij action dump-layout` in mini mode prints each tab
as `tab … { }`.

**Why:** Zellij 0.46 saves a tab wrongly when a collapsed pane sits next to a
fixed-size one. In mini mode the full rail is collapsed and the 5-column mini
rail slides into its place; when Zellij writes the session layout (every 60 s
by default, and at `dump-layout`) it puts the full rail back but not the mini,
finds two panes on the same columns and saves the tab empty. Full mode is not
affected.

**Fix:** switch back to the full rail (`sidebar-toggle`, or click `»`) before
you close a session you want to resurrect. A session already saved empty
cannot be recovered.

## The rail moves after you add or close a pane (mini rail)

**Symptom:** after `sidebar-toggle` (or a click on `«` or `»`), the full rail
or the mini rail shows up between two panes or at the right edge instead of at
the left. It happens in a tab where a pane was split, opened (with or without a
direction) or closed since the tab opened. The place can change from one toggle
to the next.

**Why:** the rail you don't see is a collapsed pane. Zellij 0.46 brings a
collapsed pane back in the wrong place once the tab's panes changed while it
was collapsed. A fix is proposed upstream as
[zellij#6102](https://github.com/zellij-org/zellij/pull/6102), open as of
2026-12-08.

**Fix:** open a new tab and close the broken one. Toggling again, moving the
rail and closing the extra pane do not bring it back.

## Sidebar is still the old version after `zj-radar update`

A running session keeps the plugin it loaded. Restart Zellij, or open a new
session. `zj-radar update --check` confirms the installed wasm matches the
release. If it reports the wasm as a symlink managed by Nix or home-manager,
`update` left it alone; update the flake input instead.

## Zellij plugin-reload quirks

**Symptom:** during development, reloading the plugin opens an extra tiled
plugin pane.

**Why:** Zellij's reload actions misbehave for a plugin created by a layout
that has made itself non-selectable, as the sidebar does once a terminal pane
shares its tab.

**Fix:** `just dev` never reloads in place; each iteration is a fresh
`zj-radar-dev-<hhmmss>` session. See [Dev loop in
CONTRIBUTING](../CONTRIBUTING.md#dev-loop).
