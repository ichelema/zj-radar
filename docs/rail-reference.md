# Rail rendering reference — spec by example (executable)

> **Status:** SHIPPED — the executable spec for the rendered rail (originally
> proposed 2026-06-28). This file is the **test oracle**: each scenario carries
> a `rail-input` block (the state) and a `rail-expect` block (the exact
> ANSI-stripped grid). A crate test (`crates/plugin/src/reference_tests.rs`)
> parses them, feeds each pane as Zellij's native attention through the real `RadarState` + `render_rail`, and asserts the grid
> matches (see *Using this as tests* at the end). Edit a block → edit the test.

## Design rules (this revision)

1. **Width 32 columns.** The layout snippets all use `size=32` to match. The
   mini face (§AI) is the one exception: 4 columns. ⟦D8⟧
2. **Elapsed marks cost, nothing else.** No timer on tab lines or calm pane
   lines. Two per-pane exceptions, both whole minutes ≥ 1m and frozen at
   `1h+`: a `pending` pane's identity line carries a `· Nm` wait tag (T5), and
   a long-running bounded job (build/test/deploy/command, never an agent or a
   server) carries a `· Nm` run tag (AE). Under a minute, and for every other
   status, lines are identical to the tagless rail. ⟦D-timer⟧
3. **One line per real pane — no collapsing.** Every terminal pane gets its
   own line regardless of status or tab focus. No tally, no `+N verb` — those
   were hard to parse. A tab's lone pane with a live status and nothing to say
   (an empty `Ok` completion) is the one exception: its header says it all.
4. **Every terminal pane is listed.** A pane for which Zellij reports no
   attention (an idle `zsh` prompt) is untracked: it gets a muted idle line
   with the `Other` mark and its pane title. Plugin panes never show. ⟦D4⟧
5. **Safety cap 6.** At most 6 pane lines per tab; beyond that, a final
   `+N more` line. (High on purpose — the common case never folds.) ⟦D6 ✓ = 6⟧
6. **Position order.** Tabs and panes render in position order — no
   float-to-top. ⟦D7 ✓ locked⟧
7. **No right-slot for now.** Status is carried by the glyph; we dropped the
   count/elapsed slot to keep lines clean. `done/total` may return later. ⟦D1⟧
8. **Empty/initial is not a marketing screen.** No legend; just the tab list,
   with a placeholder name for an unnamed tab. The zero-tab onboarding face
   is a one-line ` scanning… no agents yet` and a separate code path from
   this harness (see §A); `RadarState` and `render_rail` are what this file
   pins.

## Vocabulary

**Status glyphs (plain):** `○` idle · `⠋` working *(spins ⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏; a running
**server** or a connected **remote** session holds a steady `▸` instead —
neither spins)* · `◆` needs-you · `●` done · `✗` error.
**Kind marks:** `✳` claude · `❉` codex · `✺` opencode · `✴` pi · `✷` omp · `✦` gemini · `$` command · `⚙` build ·
`⚗` test · `⇡` deploy · `❯` server · `⇄` remote · `⦿` other.

**Width ruler (32):**

```
0         1         2         3
01234567890123456789012345678901
```

**Line anatomy:**

```
 RADAR                        ·N   ← title + tab count (·N; "N▲" when overflowing)
════════════════════════════════   ← rule (32 wide)
 RADAR                     ·N n!   ← same, plus the needs-you badge when n>0
════════════════════════════════   ← rule (32 wide)
▌⠋ 2 name                          ← tab row: [spine][glyph] [num] [name]
▌├ ⠋ ❉ activity message            ← pane row: [spine][conn] [glyph] [mark] [msg]
▌└ ● ⚙ activity message            ← last pane row uses the └ elbow connector
```

**Needs-you badge.** The header's right slot appends `{n}!` — bold,
loud (`Attention` role) — space-joined after the census whenever `n =
rows.iter().filter(|r| r.display.status.needs_you()).count()` is nonzero (i.e.
any tab is `Pending` or `Error`). At narrow widths, priority to keep is
overflow marker > badge > plain census: a tight budget drops the census
first and shows the bare badge (`n!` with no leading `·N`); the overflow
marker itself is never dropped for the badge's sake.

**Header heartbeat sweep.** In Compact and Comfortable density (the densities
with a `═` rule), while any row is Running *animating* work (a job, not a
steady-`▸` service), the rule swaps one `═` for a bold accent `◆` at column
`now_tick % width`. It is a pure function of `now_tick`: it marches one column
per render tick and disappears as soon as no row is Running. Fixtures below are
captured at the harness's fixed `now_tick = 0`, so a Compact/Comfortable
scenario with a Running row shows `◆═══════════════════════════════`.

**Col 0 is always the spine column**, reserved on every line: `▌` for the
focused tab, a space otherwise. This keeps every row's glyph, number, and name
at fixed columns regardless of focus. The tab **glyph** is the dominant status.
**Multi-pane** tabs (>1 tracked pane) join their pane lines to the tab with a
tree connector at column 1: `├` for a child with a sibling (or a `+N more`
line) below it, `└` for the last visible child. The prefix is 3 columns
(`[spine][conn][space]`), so the status glyph aligns at column 3.
**Single-pane** tabs use the same tree machinery: the one tracked pane gets a
`└` elbow line, so one pane and three panes scan identically (§C).

---

## A. Empty / initial (no agents yet)

```rail-input
width 32
tab 1 "shell"
```
```rail-expect
 RADAR                        ·1
════════════════════════════════
 ○ 1 shell
```

> No legend, no permission marketing. Just the tab list. An unnamed tab renders
> a placeholder ("shell"/the layout name). ⟦D9: placeholder text⟧
>
> This is the *one-tab* placeholder case, not the *zero-tab* one — with no
> tracked tabs at all (cold start, or every tab closed with no completion
> history), `PluginRuntime::render` routes to a distinct `onboarding()` face
> instead of `render_rail`: ` RADAR` + the `═` rule + a blank line + one muted
> ` scanning… no agents yet`. That face bypasses `render_rail` entirely, so it
> isn't a `rail-input`/`rail-expect` case here — see
> `render::tests::zero_state_is_a_scanning_one_liner`. (Zero tabs WITH
> completion history still goes through `render_rail`, header `·0` and all —
> see §AB's ledger scenario.)

## B. Single plain tab (idle)

```rail-input
width 32
tab 4 "notes"
```
```rail-expect
 RADAR                        ·1
════════════════════════════════
 ○ 4 notes
```

## C. Single agent — working

```rail-input
width 32
tab 1 "pinky"
  claude running "running tests…"
```
```rail-expect
 RADAR                        ·1
◆═══════════════════════════════
 ⠋ 1 pinky
 └ ⠋ ✳ running tests…
```

> Single-pane tabs render their one tracked pane through the SAME tree
> machinery as multi-pane children (§H): `└` elbow, status glyph, identity
> mark, activity. One layout to learn — a tab with one pane and a tab with
> three scan identically.

> **Action glyphs.** A status-origin pending tab header and
> its pane identity line end in `✓`. The glyph is the final visible cell and the only left-click
> action area; ordinary row cells navigate. `+N more`, card padding, ledger, and
> headers never carry a hotspot.

## D. Single agent — needs you

```rail-input
width 32
tab 3 "api"
  claude pending "approve edit?"
```
```rail-expect
 RADAR                     ·1 1!
════════════════════════════════
 ◆ 3 api                       ✓
 └ ◆ ✳ approve edit?           ✓
```

## E. Single agent — done

```rail-input
width 32
tab 1 "dotfiles"
  claude done "refactored the dotfiles"
```
```rail-expect
 RADAR                        ·1
════════════════════════════════
 ● 1 dotfiles
 └ ● ✳ refactored the dotfiles
```

## F. Single agent — error

```rail-input
width 32
tab 2 "build-svc"
  claude error "exit 1: cargo test failed"
```
```rail-expect
 RADAR                     ·1 1!
════════════════════════════════
 ✗ 2 build-svc
 └ ✗ ✳ exit 1: cargo test failed
```

## G. Single command — build running

```rail-input
width 32
tab 1 "web"
  command running "cargo build"
```
```rail-expect
 RADAR                        ·1
◆═══════════════════════════════
 ⠋ 1 web
 └ ⠋ $ cargo build
```

## H. Multi-pane — the `af` case (line per pane)

**Codex working + a finished build: one line per pane (an idle shell would add its own line, see U).**

```rail-input
width 32
tab 2 "af"
  codex running "exploring render"
  build done "cargo build"
```
```rail-expect
 RADAR                        ·1
◆═══════════════════════════════
 ⠋ 2 af
 ├ ⠋ ❉ exploring render
 └ ● ⚙ cargo build
```

> **Today** an unfocused `af` shows only `+1 working`. **Target:** both real
> panes are visible as their own lines.

## I. Multi-pane — needs-you + working

```rail-input
width 32
tab 4 "review"
  claude pending "approve diff?"
  codex running "writing tests"
```
```rail-expect
 RADAR                     ·1 1!
════════════════════════════════
 ◆ 4 review                    ✓
 ├ ◆ ✳ approve diff?           ✓
 └ ⠋ ❉ writing tests
```

> Tab glyph is `◆` (dominant = needs-you). Panes in position order.

## J. Multi-pane — mixed working + idle (idle pane IS tracked)

**A pane that ran something and is now idle still gets a line (line-per-pane).**

```rail-input
width 32
tab 2 "af"
  codex running "exploring render"
  claude idle "waiting for input"
```
```rail-expect
 RADAR                        ·1
◆═══════════════════════════════
 ⠋ 2 af
 ├ ⠋ ❉ exploring render
 └ ○ ✳ waiting for input
```

> Contrast J with H: in H the second pane finished (`● done`); here it went
> idle (`○`). Either way it's a line — no collapse. (Whether idle panes should
> eventually drop is ⟦D3⟧.)

## K. Many panes — safety cap (7 working → 6 + "+1 more")

```rail-input
width 32
tab 2 "swarm"
  codex running "planning api"
  codex running "writing tests"
  codex running "refactoring"
  codex running "reviewing pr"
  codex running "docs pass"
  codex running "benchmarks"
  codex running "fuzzing"
```
```rail-expect
 RADAR                        ·1
◆═══════════════════════════════
 ⠋ 2 swarm
 ├ ⠋ ❉ planning api
 ├ ⠋ ❉ writing tests
 ├ ⠋ ❉ refactoring
 ├ ⠋ ❉ reviewing pr
 ├ ⠋ ❉ docs pass
 ├ ⠋ ❉ benchmarks
 └ +1 more
```

> Cap = 6 pane lines (the tab line + 6 = 7 rows), then `+N more`. ⟦D6⟧

## L. Many tabs — overflow folding into the idle strip

```rail-input
width 32
height 9
tab 1 "review"
  claude pending "approve diff?"
tab 2 "af"
  codex running "exploring render"
tab 3 "dotfiles"
  claude done "refactored auth"
tab 4 "notes"
tab 5 "scratch"
tab 6 "logs"
```
```rail-expect
 RADAR                     6▲ 1!
◆═══════════════════════════════
 ◆ 1 review                    ✓
 └ ◆ ✳ approve diff?           ✓
 ⠋ 2 af
 └ ⠋ ❉ exploring render
 ● 3 dotfiles
 └ ● ✳ refactored auth
+3 idle ▾
```

> Header shows `6▲` (overflow). Trailing plain-idle tabs fold into `+N idle ▾`.
> Position order preserved.

## M. Focused tab — spine only (focus ≠ content)

```rail-input
width 32
tab 2 "af" active
  codex running "exploring render"
  build done "cargo build"
```
```rail-expect
 RADAR                        ·1
◆═══════════════════════════════
▌⠋ 2 af
▌├ ⠋ ❉ exploring render
▌└ ● ⚙ cargo build
```

> Identical content to H; focus only adds the `▌` spine (and a bg highlight, not
> visible in the stripped grid). This is the core fix: focus changes decoration,
> not which panes show.

## N. Safety cap — exactly 6 panes (no overflow)

**Author-from-intent.** Exactly at the cap: 6 tracked panes → 6 lines, NO `+N more`.

```rail-input
width 32
tab 1 "swarm"
  codex running "pane one"
  codex running "pane two"
  codex running "pane three"
  codex running "pane four"
  codex running "pane five"
  codex running "pane six"
```
```rail-expect
 RADAR                        ·1
◆═══════════════════════════════
 ⠋ 1 swarm
 ├ ⠋ ❉ pane one
 ├ ⠋ ❉ pane two
 ├ ⠋ ❉ pane three
 ├ ⠋ ❉ pane four
 ├ ⠋ ❉ pane five
 └ ⠋ ❉ pane six
```

> 6 panes = exactly the cap; the `+N more` line does not appear. ⟦D6: cap=6⟧

## O. Safety cap — 8 panes (`+2 more`)

**Author-from-intent.** Two over the cap: 8 tracked panes → 6 lines + `+2 more`.

```rail-input
width 32
tab 1 "swarm"
  codex running "pane one"
  codex running "pane two"
  codex running "pane three"
  codex running "pane four"
  codex running "pane five"
  codex running "pane six"
  codex running "pane seven"
  codex running "pane eight"
```
```rail-expect
 RADAR                        ·1
◆═══════════════════════════════
 ⠋ 1 swarm
 ├ ⠋ ❉ pane one
 ├ ⠋ ❉ pane two
 ├ ⠋ ❉ pane three
 ├ ⠋ ❉ pane four
 ├ ⠋ ❉ pane five
 ├ ⠋ ❉ pane six
 └ +2 more
```

> 8 panes, cap 6: `8 - 6 = 2` remainder → `+2 more`. ⟦D6⟧

## P. Truncation at width 32

**Author-from-intent.** Multi-pane tab: pane line prefix is `" " + conn(1) + " " + glyph(1) + " " + mark(1) + " "` = 7 visible cols; avail = 25; truncate at 24 chars + `…`. The 51-char msg is clipped to `this message is quite lo…`.

```rail-input
width 32
tab 1 "work"
  claude running "this message is quite long and will be truncated here"
  build done "ok"
```
```rail-expect
 RADAR                        ·1
◆═══════════════════════════════
 ⠋ 1 work
 ├ ⠋ ✳ this message is quite lo…
 └ ● ⚙ ok
```

> Prefix = 7 cols; avail = 25; budget = 24 + `…`. Exercises `emit_pane_line` truncation. ⟦D8: width=32⟧

## Q. CJK / wide-char message at width 32

**Author-from-intent.** Multi-pane tab with a CJK message. CJK chars are 2 display cols each; prefix = 7 cols; avail = 25; budget = 24 display cols. "処理中のメッセージが長すぎるケース" (17 chars, 34 display cols) → first 12 chars (24 display cols) fit; 13th would exceed, so result = "処理中のメッセージが長す" + `…` (25 display cols incl. ellipsis; prefix 7 + 25 = 32 = width). No rendered line exceeds width=32.

```rail-input
width 32
tab 1 "cjk"
  claude running "処理中のメッセージが長すぎるケース"
  build done "ok"
```
```rail-expect
 RADAR                        ·1
◆═══════════════════════════════
 ⠋ 1 cjk
 ├ ⠋ ✳ 処理中のメッセージが長す…
 └ ● ⚙ ok
```

> CJK chars are width-2; unicode-width truncation keeps the line at ≤32 display cols.

## R. Bell marker in tab line

**Author-from-intent.** A tab with `bell` renders `⚑` at the right side of the tab line (2-col slot: `⚑` + trailing space, which is trimmed). For `"alerts"` (6 chars) at width=32: prefix=5 (col-0 spine/space + glyph + sp + num + sp), bell_len=2, name_budget=25, gap=32-5-6-2=19 → ` ○ 1 alerts` + 19 spaces + `⚑`.

The slot is a marker *string*, not just the bell: a connected remote session
contributes a right-aligned `⇄` in the same slot, ahead of the bell —
`⇄⚑` when both apply, in a 3-column slot (2 glyphs + trailing space). See AF.

```rail-input
width 32
tab 1 "alerts" bell
```
```rail-expect
 RADAR                        ·1
════════════════════════════════
 ○ 1 alerts                   ⚑
```

> Bell token on the `tab` line sets `has_bell=true`; the `⚑` glyph appears right-aligned. Tab-line trailing space after `⚑` is trimmed by the vt100 grid helper.

## S. Bell with running agent

**Author-from-intent.** Bell + single tracked pane — exercises bell on a non-idle tab. `⠋ 1 pinky` + spaces + `⚑`, then the pane line (no bell on pane lines).

```rail-input
width 32
tab 1 "pinky" bell
  claude running "running tests"
```
```rail-expect
 RADAR                        ·1
◆═══════════════════════════════
 ⠋ 1 pinky                    ⚑
 └ ⠋ ✳ running tests
```

## T. Untracked-only tab (D4: every pane listed)

**Author-from-intent.** A tab whose only pane is untracked (Zellij reports no attention for it → `PaneDisplay::Untracked`). The tab is idle, and the pane still gets its line: idle glyph, `Other` mark, pane title.

```rail-input
width 32
tab 1 "shell"
  untracked "zsh"
```
```rail-expect
 RADAR                        ·1
════════════════════════════════
 ○ 1 shell
 └ ○ ⦿ zsh
```

> Untracked pane gets an idle line with its title. Tab status = Idle (no tracked panes). ⟦D4 ✓⟧

## U. Mixed tracked + untracked (one tab)

**Author-from-intent.** One tracked pane (claude running) + one untracked pane (zsh). Both get a line in position order; the tracked line is the one it draws alone, under a `├` connector.

```rail-input
width 32
tab 1 "af"
  claude running "exploring render"
  untracked "zsh"
```
```rail-expect
 RADAR                        ·1
◆═══════════════════════════════
 ⠋ 1 af
 ├ ⠋ ✳ exploring render
 └ ○ ⦿ zsh
```

> Every terminal pane produces a line. The untracked shell is idle, labelled by its title. ⟦D4 ✓⟧

## V. Cards density — single working agent

**Render-derived.** A single tracked pane at `density cards`. Cards mode: no `═` rule (header_lines=1); the card body appears immediately under the title. Verified: card surface structure present (title → tab row → pane line), correct glyphs, ≤32 width.

<!-- render-derived: grid captured from the real renderer, sanity-checked for card structure -->
```rail-input
width 32
density cards
tab 1 "pinky"
  claude running "running tests"
```
```rail-expect
 RADAR                        ·1
 ⠋ 1 pinky
 └ ⠋ ✳ running tests
```

> Cards density: header is title-only (no `═` rule). Content identical to compact; only the surface bg changes (not visible in the stripped grid).

## W. Cards density — multi-pane `af` tab (active, exercises active-child bg path)

**Render-derived.** Multi-pane tab at `density cards` with `active`. The focused tab gets the `▌` spine on all rows (identical content to M but in Cards density). Active child rows use the `surface_agent` bg tint, except the tab's focused pane, whose lines take the brighter `surface_active` band so the pane you're in stands out (neither visible in stripped grid). Sanity-checked: spine + glyphs + marks + msgs correct.

<!-- render-derived: grid captured from the real renderer, sanity-checked -->
```rail-input
width 32
density cards
tab 1 "af" active
  codex running "exploring render"
  build done "cargo build"
```
```rail-expect
 RADAR                        ·1
▌⠋ 1 af
▌├ ⠋ ❉ exploring render
▌└ ● ⚙ cargo build
```

> Cards density + active: spine `▌` on all rows; active-child bg path exercised (not visible after ANSI strip). ⟦Cards density⟧

---

## X. Command-origin end-result tag — done (no tag)

**Author-from-intent.** A single command pane that exited successfully (exit 0), as
Zellij reports a shell command. The `pane_outcome()` function fires only for command
rows; agent panes never get an outcome tag. `ExitOutcome::Ok` renders as no tag at all — the
line-1 status glyph (`●`, green) is the one done signal, so a second `✓` on line 2 would
double-mark the same fact. Single-pane path: tab glyph `●` (Done), child line =
` └ ● $ cargo build` (same tree shape as multi-pane — §C's note).

Grid reasoning at width 32 (`emit_pane_line` prefix: spine/space + `└` + space
+ glyph + space + mark + space = 7 cols):
- Tab line: ` ● 1 work` (5 chars prefix — col-0 spine/space + glyph + sp + num + sp —
  + `work` = 9 chars total).
- Child line: ` └ ● $ cargo build` = 7-col prefix + `cargo build` (11 chars) = 18 cols total.
  No truncation (18 ≤ 32).

```rail-input
width 32
tab 1 "work"
  command done "cargo build" exit 0
```
```rail-expect
 RADAR                        ·1
════════════════════════════════
 ● 1 work
 └ ● $ cargo build
```

> `exit 0` is the attention's exit code: the row is a command row with
> `status = Done`. `pane_outcome()` returns
> `ExitOutcome::Ok`, whose `full()`/`minimal()` forms are both empty — `compose_activity`
> treats an empty tag as no tag: no separator space, no empty SGR pair.

## Y. Command-origin end-result tag — failed (`exit 1`)

**Author-from-intent.** A single command pane that exited with code 1, as Zellij
reports a shell command: `status = Error` and `exit_code = Some(1)`; `pane_outcome()`
returns `ExitOutcome::Failed(Some(1))` → tag `exit 1`. Tab glyph `✗` (Error) already carries the
failure signal; the tag adds the one thing the glyph can't: the exit code. Child line =
` └ ✗ $ cargo build exit 1`.

Grid reasoning at width 32:
- Tab line: ` ✗ 1 work` (col 0 is the reserved, blank spine column since this tab isn't active).
- Child line prefix (`emit_pane_line`): ` └ ✗ ⚙ ` = 7 cols; avail = 25.
  `cargo build exit 1` = 18 chars, fits without truncation.

```rail-input
width 32
tab 1 "work"
  command error "cargo build" exit 1
```
```rail-expect
 RADAR                     ·1 1!
════════════════════════════════
 ✗ 1 work
 └ ✗ $ cargo build exit 1
```

> `exit 1` → `status = Error`, `exit_code = Some(1)` → `ExitOutcome::Failed(Some(1))` → `exit 1`
> (no parens — the exit code is the whole tag now that `Ok` carries none). The full form is
> shown because 19 cols fits within the 28-col avail budget.

---

## Z. Comfortable density — blank gap row between tabs

**Render-derived.** Multiple tabs at `density comfortable`. Comfortable keeps the
`═` header rule (like compact) but inserts ONE blank gap row after each tab so the
list breathes. The trailing gap after the last tab is stripped. This is the sole
behavior that distinguishes comfortable from compact in the stripped grid.

```rail-input
width 32
density comfortable
tab 1 "web"
  claude running "building"
tab 2 "notes"
```
```rail-expect
 RADAR                        ·2
◆═══════════════════════════════
 ⠋ 1 web
 └ ⠋ ✳ building

 ○ 2 notes
```

> Comfortable density: header rule present; a blank line separates each tab. ⟦Comfortable density⟧

## AA. Cards density — multi-tab card stack (idle / working / done)

**Render-derived.** Three tabs at `density cards`, none focused. Cards drops the `═`
rule (title-only header) and paints every tab as a card followed by a trailing gap
row — which appears as a blank line in the stripped grid. Pins the card-stack text
layout across states; the per-row surface tints (idle/agent) are covered by the
`canonical_tint_map` / `cards_3tint_layout_snapshot` snapshots.

```rail-input
width 32
density cards
tab 1 "web"
  claude running "building"
tab 2 "worker"
  claude done "shipped"
tab 3 "notes"
```
```rail-expect
 RADAR                        ·3
 ⠋ 1 web
 └ ⠋ ✳ building

 ● 2 worker
 └ ● ✳ shipped

 ○ 3 notes
```

> Cards density: title-only header (no `═`); each card followed by a blank gap row. ⟦Cards density⟧

---

## T5 — pending wait tag: `· Nm` on the identity line (pending only)

A pane blocked on the user for ≥ 1 minute carries a `· Nm` wait tag on its
identity line (rule 2) — the cost of ignoring it, at a glance. The sibling
running pane shows the tag is pending-only. The `waiting <N>m` input trailer
backdates the waiting-on-you edge; a pending pane without it renders
tagless — fresh asks need no clock.

```rail-input
width 32
tab 1 "review"
  claude pending "approve git push?" waiting 12m
  codex running "editing retry.rs"
```

```rail-expect
 RADAR                     ·1 1!
════════════════════════════════
 ◆ 1 review                    ✓
 ├ ◆ ✳ approve git push? · 12m ✓
 └ ⠋ ❉ editing retry.rs
```

---

## AB. The floor: footer + earlier-ledger

**Render-derived.** The bottom region (spec §9): once a session's content
leaves ≥2 spare lines, a footer pins to the floor of the pane — a `─` rule and
the tally line (`{n} working`, gaining ` · {m} need you` only when `m > 0`:
a zero need-you count is noise, not signal). The `alt-[n] jump` hint is a
THIRD footer line that renders only under `jump_hint` (the `JumpHint` config —
no in-tree config sets it: `run`
bakes Alt-1..9 → GoToTab binds, yet Alt+digit is commonly claimed upstream of
Zellij — WM workspace hotkeys, macOS Option typing `¡` — and the rail can't
detect interception, so the hint is opt-in for setups that truly deliver the
chord; see §AC). With enough
spare and a non-empty completion ledger, an `─ earlier` section of receded
completions (newest first, per the `ledger` directive below) fills the space
between the content and the footer, always followed by ONE blank spacer line
so history gets air above the pinned floor; a tab name past 12 columns
truncates with `…`. The section shows at most **10** entries regardless of
pane height (`LEDGER_DISPLAY_CAP`) — the rail is a status surface, not a log,
so spare height past that stays blank filler above the rule rather than
ever-deeper history (the ring still *stores* 32).

```rail-input
width 32
height 9
tab 1 "web"
ledger 90 done "web" "deploying"
ledger 300 error "workspace-ci-runner" "tests failed"
```
```rail-expect
 RADAR                        ·1
════════════════════════════════
 ○ 1 web
─ earlier ──────────────────────
1m ● web deploying
5m ✗ workspace-c… tests failed

────────────────────────────────
0 working
```

> `height 9` leaves 6 spare lines past the 3-line body: the `─ earlier` rule +
> 2 ledger rows (newest first) + the spacer + the pinned 2-line footer
> (rule/tally — no hint line: this scenario doesn't set `jump_hint`), with no
> filler needed. The tally reads just `0 working` — nothing needs you, so no
> segment says so. `ledger <age_secs> done|error "<tab>" "<label>"` seeds a
> row directly (age is wall-clock via `now_epoch_s`, independent of
> `now_tick`); a row's tab is looked up live in production, so a closed tab's
> row just becomes click-inert rather than disappearing. ⟦bottom region /
> spec §9⟧

---

## AC. Zero tabs, non-empty ledger (history outlives the tab)

**Render-derived.** Task 14: every tab can close while completion history
remains — `render_rail` still renders (header + bottom region, no cards) as
long as `opts.ledger` is non-empty, even with zero rows. The header's `·N`
count is honest about what it counts: `·0` tabs, not 0 history.

```rail-input
width 32
height 8
jump_hint
ledger 90 done "web" "deploying"
```
```rail-expect
 RADAR                        ·0
════════════════════════════════
─ earlier ──────────────────────
1m ● web deploying

────────────────────────────────
0 working
alt-[n] jump
```

> No `tab` line at all — zero rows. The header still renders (·0) because
> `has_content` is `!rows.is_empty() || !ledger.is_empty()`. Only when BOTH are
> empty does `render_rail` return nothing, and `PluginRuntime::render` routes
> to the `onboarding()` scanning face instead (see §A's note above). This
> scenario also opts into `jump_hint`, so the footer is the full 3 lines —
> rule, tally, `alt-[n] jump` (column 0, aligned with the tally). No in-tree
> config opts in (see §AB — interception upstream of Zellij makes the chord
> machine-dependent); the directive keeps the mechanism pinned for users who
> set `jump_hint "alt-n"` themselves. Without it the hint line simply doesn't
> exist — the rail never advertises a chord that isn't bound. ⟦zero state +
> jump_hint / spec §7,§9⟧

---

## AE. The long-job `· Nm` run tag

A bounded job spins and — 4 minutes in (`now_tick 240`, statuses applied at
tick 0) — carries the `· 4m` run tag (rule 2). (The header divider's sweep dot
rides `now_tick`, hence column 16 here: 240 mod 32.)

```rail-input
width 32
now_tick 240
tab 1 "dev"
  command running "cargo build"
```
```rail-expect
 RADAR                        ·1
════════════════◆═══════════════
 ⠋ 1 dev
 └ ⠋ $ cargo build · 4m
```

## AF. Remote session — steady mark and the tab marker

A tab whose agent is spinning *and* which holds a live connection: the tab
marker is what makes the connection visible when the severity roll-up is won
by something else (here, the agent's Running row outranks the remote's
steady one on the child lines, but the `⇄` on the tab line survives
independently — `rollup::TabDisplay.remote` is set whenever any pane resolves
to `kind.is_remote() && status == Running`, regardless of which pane wins the
primary detail).

```rail-input
width 32
tab 1 "web"
  claude running "editing api.ts"
  remote running "ssh prod-db"
```
```rail-expect
 RADAR                        ·1
◆═══════════════════════════════
 ⠋ 1 web                      ⇄
 ├ ⠋ ✳ editing api.ts
 └ ▸ ⇄ ssh prod-db
```

## AG. Disconnected — the marker clears, the row does not

`remote done` keeps the identity label so the user can see *which* connection
went away; the tab marker is gone because nothing is connected any more (the
`remote` fact is *connected*, not *was remote*).

```rail-input
width 32
tab 1 "web"
  remote done "ssh prod-db"
```
```rail-expect
 RADAR                        ·1
════════════════════════════════
 ● 1 web
 └ ● ⇄ ssh prod-db
```

## AH. Zellij input mode on the footer (`show_mode`)

**Render-derived.** With `show_mode true`, the tally line carries the current
Zellij input mode flush right: `NORMAL` muted, every other mode (`LOCKED`,
`PANE`, `TAB`, `RESIZE`, `MOVE`, `SCROLL`, `SEARCH`, `RENAME`, `SESSION`,
`PROMPT`, `TMUX`) in the accent color. The tally keeps priority: the label
shows only when it fits after the tally with at least one space between, and
is otherwise omitted whole, never truncated. Same line, same click target,
same footer height as §AB. The `mode <name>` directive sets the mode (default:
none, as with `show_mode` off).

```rail-input
width 32
height 6
mode locked
tab 1 "web"
```
```rail-expect
 RADAR                        ·1
════════════════════════════════
 ○ 1 web

────────────────────────────────
0 working                 LOCKED
```

## AI. Mini rail — mixed statuses at width 4

**Render-derived.** The mini face (`mini`) is a 4-column strip for a collapsed
sidebar: line 0 is the `»` toggle (column 1); then one line per tab — its
number right-aligned in 2 columns, a space, the tab's status glyph (the same
glyph and colors as the full rail). Each tab line clicks through to its tab.
No header, ledger, pane lines, or footer. `height` is explicit: the face is
always as tall as the pane, never padded. This is the 4-column form, drawn
when the mini pane sits at the screen's right edge; left of a terminal Zellij
gives it 3 content columns, and what users see there is §AN.

```rail-input
width 4
height 6
mini
tab 1 "web" active
  claude running "editing"
tab 2 "api"
  claude pending "approve?"
tab 3 "db"
  command error "migrate" exit 1
tab 4 "notes"
```
```rail-expect
 »
 1 ⠋
 2 ◆
 3 ✗
 4 ○
```

## AJ. Mini rail — two-digit numbers

Numbers stay right-aligned in 2 columns, so the glyph column holds at 12 tabs
(three-digit numbers drop the space and still fill 4 cells).

```rail-input
width 4
height 20
mini
tab 1 "t1"
tab 2 "t2"
tab 3 "t3"
tab 4 "t4"
tab 5 "t5"
tab 6 "t6"
tab 7 "t7"
tab 8 "t8"
tab 9 "t9"
tab 10 "t10"
tab 11 "t11"
tab 12 "t12"
```
```rail-expect
 »
 1 ○
 2 ○
 3 ○
 4 ○
 5 ○
 6 ○
 7 ○
 8 ○
 9 ○
10 ○
11 ○
12 ○
```

## AK. Mini rail — overflow folds idle tabs, then truncates

Overflow follows the full rail's priority (§L): idle tabs fold into one final
muted `+N` line (no click target) while the rest keep position order. If the
non-idle tabs plus the `+N` line still don't fit, the `+N` line is dropped and
the non-idle tabs are cut from the bottom. Height 5 leaves 4 tab lines: three
non-idle tabs and the `+2`.

```rail-input
width 4
height 5
mini
tab 1 "a"
tab 2 "b"
  claude running "x"
tab 3 "c"
tab 4 "d"
  claude pending "y"
tab 5 "e"
  claude done "z"
```
```rail-expect
 »
 2 ⠋
 4 ◆
 5 ●
+2
```

## AL. Mini rail — non-idle tabs alone overflow

Height 3 leaves 2 tab lines for 4 non-idle tabs — no strip, bottom cut:

```rail-input
width 4
height 3
mini
tab 1 "a"
  claude done "w"
tab 2 "b"
  claude running "x"
tab 3 "c"
  claude pending "y"
tab 4 "d"
  claude error "z"
```
```rail-expect
 »
 1 ●
 2 ⠋
```

## AM. Full header with the `«` toggle

**Render-derived.** With `toggle` (the runtime turns it on only while a mini
rail shares the tab), the title line's last cell is `«`, a click target that
collapses the sidebar. The right slot (census, badge, `N▲`) gives up two cells
to stay left of it, one space apart. Without `toggle` the header is unchanged.

```rail-input
width 32
toggle
tab 1 "web"
  claude pending "approve?"
```
```rail-expect
 RADAR                   ·1 1! «
════════════════════════════════
 ◆ 1 web                       ✓
 └ ◆ ✳ approve?                ✓
```

## AN. Mini rail — three content columns

**Render-derived.** The `size=5` mini pane draws its face in only 3 columns
while a terminal sits to its right: Zellij keeps one for the boundary and the
`│` border (`border` config) takes another (the full rail likewise draws its
face in 30 of its 32). Every line fits the columns it gets: the space before the
glyph goes first, so the glyph never wraps under the next tab's click target.

```rail-input
width 3
height 4
mini
tab 1 "web"
  claude running "editing"
tab 12 "api"
  claude pending "approve?"
```
```rail-expect
 »
 1⠋
12◆
```

---

## Open decisions

- **⟦D1⟧** right-slot: keep dropped, or re-add `done/total` for multi-pane?
- **⟦D3⟧** idle-but-tracked panes (J) — drop their line after a while, or keep?
  Tied to the lingering-`done`/ghost-row question.
- **⟦D8 ✓ done⟧** layout `size=24`→`size=32` applied (README, examples, e2e harness, design.md).
- **⟦D9⟧** placeholder name for an unnamed/first tab ("shell"? layout name? "—"?).
- **⟦D-timer ✓ pending-only⟧** resolved: elapsed returned per-pane (on the pane
  line, as decided), scoped to `pending` rows only — the `· Nm` wait tag of
  rule 2 / scenario T5. Calm statuses stay tagless; widening beyond pending
  would reopen the width-pressure concern that removed elapsed originally.

---

## Using this as tests

**Recommendation: the doc is the oracle.** A `#[cfg(test)]` module in the crate
`include_str!`s this file, parses every `rail-input`/`rail-expect` pair, builds
the state, runs the **real** pipeline (`RadarState` roll-up → `render_rail`), strips ANSI
to a grid, and asserts equality. One source of truth; editing a block edits the
test; no drift between doc and behavior.

### The `rail-input` mini-DSL

```
width <n>            # optional, default 32
height <n>           # optional, default = enough to fit (no overflow)
glyphs plain|nerd    # optional, default plain
jump_hint            # optional; footer advertises `alt-[n] jump` (default hidden)
mini                 # optional; draw the 4-column mini face (give it `width 4` and a `height`)
toggle               # optional; draw the full header's `«` toggle cell
mode <name>          # optional; footer shows that Zellij mode (default none, as show_mode off)
tab <pos> "<name>" [active]
  <kind> <status> "<msg>" [waiting <N>m] [exit <N>|?]   # one line per pane, indented
  ...
```

- `kind` ∈ claude·codex·opencode·pi·omp·gemini·command·build·test·deploy·server·remote·other
- `status` ∈ running·pending·done·error·idle
- `command` builds a shell-command row (OSC 133); every other `kind` builds an
  OSC 7501 program record with that `app`.
- `waiting <N>m` backdates the pane's waiting-on-you edge by N minutes so the
  `· Nm` wait tag renders (pending panes only; without it the pane applied
  "now" and rule 2's under-a-minute case keeps the line tagless).
- Omit a tab's panes for a plain tab. `untracked "<title>"` adds a pane
  Zellij reports no attention for (an idle prompt): it draws an idle line
  labelled by its title (rule 4).

### Test sketch (`crates/plugin/src/reference_tests.rs`, `#[cfg(test)]`)

```rust
// pseudocode — lives in-crate so it can drive RadarState and render_rail()
const DOC: &str = include_str!("../../../docs/rail-reference.md");

#[test]
fn rail_reference_matches() {
    for case in parse_cases(DOC) {                 // (id, input_dsl, expect_grid)
        let (rows, ledger, opts) = build_state(&case.input); // DSL → native attention per pane
                                                              //      → RadarState roll-up per tab → TabRow[]
        let rail = render::render_rail(&rows, &ledger, &opts);
        let got = grid(&rail.ansi, opts.width);         // existing vt100 grid() helper
        assert_eq!(got.trim_end(), case.expect.trim_end(),
            "scenario {} mismatch:\n--- expected ---\n{}\n--- got ---\n{}",
            case.id, case.expect, got);
    }
}
```

`parse_cases` is a ~40-line line-scanner (find fenced ```` ```rail-input ````
/ ```` ```rail-expect ```` blocks; the nearest preceding `## <id>` heading names
the case). `build_state` maps each `<kind> <status> "<msg>"` into a pane
observation, assigns sequential pane ids, and hands the native attention to the real `RadarState` — so
the test exercises aggregation *and* rendering, exactly the path the bug lived in.

### Why this over plain `insta`

`insta` snapshots (the `canonical_*` tests) stay for the pixel-exact card/tint
cases. The reference is different: it's **human-authored intent** that should be
reviewable as a doc *and* enforced as a test. Doc-as-oracle gives both. (If the
DSL parser feels like too much machinery, the fallback is fixtures: one
`tests/reference/<id>.txt` per case + inputs in code — but then the doc mirrors
the fixtures instead of being them.)

### Build workflow (TDD)

1. These `rail-expect` blocks are the **target** (hand-authored now).
2. Implement the renderer changes until `rail_reference_matches` passes.
3. From then on the blocks are the regression guard; an intentional change edits
   the block (a visible, reviewable diff in the doc) — never a silent snapshot
   accept. E2E (real Zellij, sidebar-region assertions) covers that the live
   event stream actually drives these states.
