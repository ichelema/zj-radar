use super::*;
use crate::kind::Kind;
use crate::rollup::{PrimaryDetail, ProgressCounts, TabDisplay};

#[test]
fn wait_tag_is_pending_only_minute_floored_and_frozen_at_saturation() {
    // Under a minute: a fresh ask needs no clock.
    assert_eq!(wait_tag(Status::Pending, Some(1_000), 1_059), None);
    // Whole minutes from 1m up to the saturate window.
    assert_eq!(wait_tag(Status::Pending, Some(1_000), 1_060).as_deref(), Some("1m"));
    assert_eq!(wait_tag(Status::Pending, Some(1_000), 1_000 + 12 * 60 + 30).as_deref(), Some("12m"));
    // Frozen at 1h+ — the display never changes again (lets the timer disarm).
    assert_eq!(wait_tag(Status::Pending, Some(1_000), 1_000 + crate::render::SATURATE_S).as_deref(), Some("1h+"));
    // Non-pending statuses and unstamped rows (pre-upgrade snapshots): no tag.
    assert_eq!(wait_tag(Status::Running, Some(1_000), 9_999), None);
    assert_eq!(wait_tag(Status::Pending, None, 9_999), None);
    // Clock skew (stamp in the future) saturates to age 0 → no tag.
    assert_eq!(wait_tag(Status::Pending, Some(2_000), 1_000), None);
}

#[test]
fn minute_tag_bands() {
    assert_eq!(minute_tag(0), None);
    assert_eq!(minute_tag(59), None);
    assert_eq!(minute_tag(60).as_deref(), Some("1m"));
    assert_eq!(minute_tag(59 * 60 + 59).as_deref(), Some("59m"));
    assert_eq!(minute_tag(crate::render::SATURATE_S).as_deref(), Some("1h+"));
}

#[test]
fn run_tag_is_running_jobs_only_same_minute_band_as_wait_tag() {
    // Jobs wear the stopwatch; the band matches wait_tag (shared minute_tag).
    assert_eq!(run_tag(Status::Running, Kind::Build, Some(0), 59), None);
    assert_eq!(run_tag(Status::Running, Kind::Build, Some(0), 240).as_deref(), Some("4m"));
    assert_eq!(
        run_tag(Status::Running, Kind::Command, Some(0), crate::render::SATURATE_S).as_deref(),
        Some("1h+"),
        "frozen at 1h+ — the display never changes again"
    );
    // Agents label their own turns; steady rows (services, remote sessions)
    // never complete: none of them is timed.
    assert_eq!(run_tag(Status::Running, Kind::Claude, Some(0), 9_999), None);
    assert_eq!(run_tag(Status::Running, Kind::Server, Some(0), 9_999), None);
    assert_eq!(run_tag(Status::Running, Kind::Remote, Some(0), 9_999), None, "a connection does not wear a stopwatch");
    // Non-Running statuses and unstamped panes (untracked): no tag.
    assert_eq!(run_tag(Status::Done, Kind::Build, Some(0), 9_999), None);
    assert_eq!(run_tag(Status::Running, Kind::Build, None, 9_999), None);
}

#[test]
fn running_glyph_holds_steady_for_service_and_remote() {
    // The steady mark, not a spinner, for both members of the Service ∪
    // Remote (`is_steady`) union — an ordinary job still spins.
    assert_eq!(running_glyph(Kind::Server, &ro(40, 5), 0), '■');
    assert_eq!(running_glyph(Kind::Remote, &ro(40, 5), 0), '■');
    assert_ne!(running_glyph(Kind::Build, &ro(40, 5), 0), '■');
}

#[test]
fn truncate_does_not_strand_a_zwj_before_the_ellipsis() {
    // A ZWJ family emoji cut mid-cluster must not leave a dangling U+200D that
    // fuses with the appended '…'. The result ends in a clean ellipsis.
    let out = truncate("👨\u{200d}👩\u{200d}👧 done", 5);
    assert!(out.ends_with('…'), "ends in a clean ellipsis: {out:?}");
    let before_ellipsis = out.strip_suffix('…').unwrap();
    assert!(!before_ellipsis.ends_with('\u{200d}'), "no joiner strands right before the ellipsis: {out:?}");
    // Plain ASCII still truncates by display width with a reserved ellipsis col.
    assert_eq!(truncate("abcdef", 3), "ab…");
    // Fits untouched.
    assert_eq!(truncate("abc", 3), "abc");
}

fn display(status: Status, done: usize, total: usize, detail: Option<PrimaryDetail>) -> TabDisplay {
    // Production TabDisplays always carry the pane their detail was derived
    // FROM (`roll_up` computes `detail` from the highest-severity pane), and
    // the single-pane child line renders from that pane — mirror the
    // invariant here so fixtures exercise the production path.
    let panes = detail
        .as_ref()
        .map(|d| {
            vec![crate::rollup::PaneDisplay::Tracked {
                pane_id: FIXTURE_PANE_ID,
                kind: d.kind,
                status: d.status,
                msg: d.msg.clone(),
                since_tick: d.since_tick,
                outcome: d.outcome,
                pending_epoch_s: d.pending_epoch_s,
                origin: crate::observation::ObservationOrigin::Program,
                tasks: Default::default(),
            }]
        })
        .unwrap_or_default();
    // Mirror `roll_up`: a Running tab animates unless the work is steady
    // (service/remote — steady mark, no fast cadence). A detail-less Running
    // fixture animates — in production a Running status implies an animating
    // observation existed.
    let animating = status == Status::Running && detail.as_ref().is_none_or(|d| !d.kind.is_steady());
    let remote = status == Status::Running && detail.as_ref().is_some_and(|d| d.kind.is_remote());
    TabDisplay {
        status,
        progress: ProgressCounts { done, total, pending: if status == Status::Pending { 1 } else { 0 } },
        detail,
        panes,
        animating,
        remote,
        focused_pane: None,
    }
}

/// The pane id `display()` gives its synthesized detail pane. Click-target
/// tests can use this to assert the single-pane child line routes to the pane.
const FIXTURE_PANE_ID: u32 = 900;

/// Base `TabRow` — the varying three (number, name, display), everything else
/// defaulted (inactive, no bell, no flash). Distinctive fields stay visible
/// via struct update: `TabRow { active: true, ..tab(1, "web", d) }` — so a
/// new `TabRow` field touches this constructor, not every fixture.
fn tab(number: u32, name: impl Into<String>, display: TabDisplay) -> TabRow {
    TabRow { number, name: name.into(), active: false, has_bell: false, flash: false, display }
}

/// Base `PrimaryDetail` — the varying two (msg, status), everything else
/// defaulted (Claude, tick 0, no outcome, no pending stamp). Distinctive
/// fields stay visible via struct update:
/// `PrimaryDetail { kind: Kind::Build, ..pd("", Status::Running) }`.
fn pd(msg: impl Into<String>, status: Status) -> PrimaryDetail {
    PrimaryDetail { msg: msg.into(), since_tick: 0, status, kind: Kind::Claude, outcome: None, pending_epoch_s: None }
}

// Tests default to `jump_hint: true` (the fuller, pre-gating footer shape) so
// line-offset expectations stay put; hint-hidden shapes are exercised by the
// explicit `jump_hint: false` tests.
fn ro(width: usize, now_tick: u64) -> RenderOpts {
    RenderOpts {
        width,
        height: 100,
        now_tick,
        // The 1 Hz case: the spinner frame moves in step with the tick.
        now_frame: now_tick,
        eased_frame: None,
        glyphs: GlyphSet::Plain,
        header: true,
        density: crate::config::Density::Compact,
        theme: crate::theme::DerivedColors::default(),
        hues: Default::default(),
        now_epoch_s: 0,
        jump_hint: true,
        badge: vec![],
        task_lines: crate::config::TaskLines::default(),
        session_tree: false,
        // Off, so the whole pre-existing suite pins that the option off
        // renders exactly as before the tab line; tab-line tests opt in.
        tab_separator: false,
        mode: None,
        mini: false,
        sidebar_toggle: false,
    }
}

/// `opts` with its height replaced by `rows`' exact natural content height
/// (leftover 0 ⇒ no bottom region — see `body_line_count`). `height: 100` was
/// always just an "enough, no overflow" sentinel before the bottom region
/// existed; tests that
/// assert exact line counts/content unrelated to the pinned footer use this
/// so a generous sentinel height doesn't pull the footer into their
/// expectations.
fn tight(rows: &[TabRow], opts: RenderOpts) -> RenderOpts {
    let height = body_line_count(rows, &opts);
    RenderOpts { height, ..opts }
}

/// Strip `\x1b[...m` SGR escape sequences from a string — THE one ANSI-strip
/// helper for these tests (visible-width checks go through the production
/// `visible_width` instead). Deliberately SGR-only: a non-SGR escape (a
/// cursor move, an OSC) is left in place, so escape residue stays detectable
/// (see `color_additivity_leaves_no_escape_residue`).
fn strip_sgr(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next(); // consume '['
                for ch in chars.by_ref() {
                    if ch == 'm' {
                        break;
                    }
                }
            } else {
                out.push(c);
            }
        } else {
            out.push(c);
        }
    }
    out
}

// ── Surface-tint oracle ──────────────────────────────────────────────────
//
// The Cards renderer paints every row with one of four truecolor background
// "surface" bands. Tests classify rows by *role* — never by literal hex — and
// the escape strings are derived from the same `DerivedColors` the renderer
// uses (`DerivedColors::default()`, which all Cards tests render against). So
// a theme-color change touches exactly one place (`theme.rs`); the role names
// here and in snapshots stay stable, and the oracle can never silently drift
// from the renderer.

/// One of the four background surface bands, in brightness order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Surface {
    /// `surface_active` — the focused row; the only band brighter than bg.
    Active,
    /// `surface_agent` — a running (non-focused) agent row.
    Agent,
    /// `surface_idle` — an idle/plain row, barely above the panel.
    Idle,
    /// `rail_bg` — the dark panel base (header + gap rows).
    Rail,
    /// No truecolor background band at all.
    Bare,
}

/// The `\e[48;2;r;g;bm` background SGR a given color is emitted as.
fn bg_sgr(rgb: (u8, u8, u8)) -> String {
    format!("\x1b[48;2;{};{};{}m", rgb.0, rgb.1, rgb.2)
}

/// Classify a rendered line by which band of `theme` paints it. Checked
/// brightest-first so the dominant band wins when a line is mixed.
fn surface_of_theme(line: &str, theme: &crate::theme::DerivedColors) -> Surface {
    if line.contains(&bg_sgr(theme.surface_active)) {
        Surface::Active
    } else if line.contains(&bg_sgr(theme.surface_agent)) {
        Surface::Agent
    } else if line.contains(&bg_sgr(theme.surface_idle)) {
        Surface::Idle
    } else if line.contains(&bg_sgr(theme.rail_bg)) {
        Surface::Rail
    } else {
        Surface::Bare
    }
}

/// Classify against the default (neutral-dark fallback) theme — the one all
/// Cards tests render against unless they pass an explicit theme.
fn surface_of(line: &str) -> Surface {
    surface_of_theme(line, &crate::theme::DerivedColors::default())
}

/// True iff the line carries any truecolor background band (any surface).
fn is_painted(line: &str) -> bool {
    line.contains("\x1b[48;2;")
}

#[test]
fn header_is_title_then_rule_two_lines() {
    let rows = vec![tab(1, "a", display(Status::Running, 0, 0, None))];
    assert_eq!(header_lines(true, crate::config::Density::Compact, true), 2);
    let s = render(&rows, &ro(24, 0));
    let mut lines = s.lines();
    let title = lines.next().unwrap();
    let rule = lines.next().unwrap();
    assert!(title.contains("RADAR"));
    assert!(title.contains("·1")); // one tab
    assert!(rule.contains('═'));
}

#[test]
fn header_absent_for_empty_rows() {
    let rows: Vec<TabRow> = vec![];
    assert_eq!(header_lines(true, crate::config::Density::Compact, false), 0);
    assert!(render(&rows, &ro(24, 0)).is_empty());
}

#[test]
fn header_present_for_empty_rows_with_content() {
    // Zero tracked tabs but a peer tree is still "has_content" — the header
    // renders with an honest `·0` tab count.
    assert_eq!(header_lines(true, crate::config::Density::Compact, true), 2);
}

#[test]
fn rendered_rail_tracks_targets_for_each_emitted_line() {
    assert_eq!(RenderedRail::empty().line_count(), 0);
    let untargeted = RenderedRail::from_ansi_without_targets("a\nb\n", 100);
    assert_eq!(untargeted.line_count(), 2);
    assert_eq!(untargeted.target_at_line(0), None);
    assert!(!untargeted.ansi.ends_with('\n'), "trailing newline popped, like from_lines");
    // Clamp: only `height` lines survive.
    let clamped = RenderedRail::from_ansi_without_targets("a\nb\nc\n", 2);
    assert_eq!(clamped.line_count(), 2);
    assert_eq!(clamped.ansi, "a\nb");

    let detail = pd("approve", Status::Pending);
    let rows = vec![
        tab(
            1,
            "team",
            TabDisplay {
                status: Status::Pending,
                progress: ProgressCounts { done: 0, total: 2, pending: 1 },
                detail: Some(detail),
                panes: vec![
                    pe(10, Kind::Claude, Status::Pending, "approve"),
                    pe(11, Kind::Claude, Status::Running, "tests"),
                ],
                animating: true,
                remote: false,
                focused_pane: None,
            },
        ),
        tab(2, "plain", display(Status::Idle, 0, 0, None)),
    ];

    let rail = render_rail(&rows, &ro(40, 0));
    assert_eq!(rail.line_count(), rail.ansi.lines().count());
    assert_eq!(rail.target_at_line(-1), None);
    assert_eq!(rail.target_at_line(0), None);
    assert_eq!(rail.target_at_line(1), None);
    assert_eq!(rail.target_at_line(2), Some(RailTarget { tab_position: 0, pane_id: None, session: None }));
    assert_eq!(rail.target_at_line(3), Some(RailTarget { tab_position: 0, pane_id: Some(10), session: None }));
    assert_eq!(rail.target_at_line(4), Some(RailTarget { tab_position: 0, pane_id: Some(11), session: None }));
    assert_eq!(rail.target_at_line(5), Some(RailTarget { tab_position: 1, pane_id: None, session: None }));
}

#[test]
fn plain_tab_renders_name_only_no_second_line() {
    let rows = vec![tab(4, "notes", display(Status::Idle, 0, 0, None))];
    let s = render(&rows, &tight(&rows, ro(24, 0)));
    assert!(s.contains("notes"));
    assert_eq!(s.lines().count(), 3); // always-on header (2) + tab row (1)
    assert!(s.contains(Status::Idle.glyph_for(GlyphSet::Plain)));
}

#[test]
fn render_row_lines_by_state() {
    let opts = ro(40, 0);
    let mk_row = |d: TabDisplay, active: bool| TabRow { active, ..tab(1, "t", d) };
    let rl = |d: TabDisplay, active: bool| render_row(&mk_row(d, active), &opts).len();

    assert_eq!(rl(display(Status::Idle, 0, 0, None), false), 1);

    let detail = |status, msg: &str| Some(pd(msg, status));
    assert_eq!(rl(display(Status::Done, 1, 1, detail(Status::Done, "")), false), 1);
    assert_eq!(rl(display(Status::Running, 1, 1, detail(Status::Running, "x")), false), 2);
    assert_eq!(rl(display(Status::Error, 1, 1, detail(Status::Error, "x")), false), 2);
    // Pending: no msg → 1 line (line 2 suppressed); with msg → 2 lines (mark + activity).
    // Old 3-line case (branch · needs you + quoted msg) is gone.
    assert_eq!(rl(display(Status::Pending, 1, 1, detail(Status::Pending, "")), false), 1);
    assert_eq!(rl(display(Status::Pending, 1, 1, detail(Status::Pending, "go?")), false), 2);
    // Running with no msg: only 1 line
    assert_eq!(rl(display(Status::Running, 1, 1, detail(Status::Running, "")), false), 1);
}

#[test]
fn active_row_has_accent_bar_idle_does_not() {
    let rows = vec![
        TabRow { active: true, ..tab(1, "a", display(Status::Idle, 0, 0, None)) },
        tab(2, "b", display(Status::Idle, 0, 0, None)),
    ];
    let s = render(&rows, &ro(24, 0));
    let body: Vec<&str> = s.lines().skip(2).collect(); // skip 2-line header
    assert!(body[0].contains('▌')); // active row → bar
    assert!(body[0].contains(Role::Accent.ansi())); // accent-colored bar
    assert!(!body[1].contains('▌')); // idle non-active → no bar
}

#[test]
fn active_and_waiting_row_bar_is_attention_not_accent() {
    let detail = pd("", Status::Pending);
    let rows = vec![TabRow { active: true, ..tab(3, "pinky", display(Status::Pending, 0, 0, Some(detail))) }];
    let s = render(&rows, &ro(30, 5));
    let line1 = s.lines().nth(2).unwrap();
    assert!(line1.contains('▌'));
    // the bar uses the attention role when the active tab is also waiting
    assert!(line1.contains(Role::Attention.ansi()));
}

#[test]
fn empty_msg_ok_completion_emits_no_bare_mark_line() {
    // `ExitOutcome::Ok` renders an empty tag (`ExitOutcome::full` — the line-1 status
    // glyph is the one done signal), so with an empty msg there is nothing for
    // line 2 to say: the row must stay a single line, not emit a bare
    // "  ‹mark› " prefix with no activity. A Failed outcome DOES render a tag,
    // so it keeps its line 2 even with an empty msg.
    let row = |status, outcome| {
        let d = PrimaryDetail { kind: Kind::Command, outcome, ..pd("", status) };
        tab(1, "n", display(status, 1, 1, Some(d)))
    };

    let ok_lines = render_row(&row(Status::Done, Some(ExitOutcome::Ok)), &ro(30, 0));
    assert_eq!(
        ok_lines.len(),
        1,
        "an empty-msg Ok completion has no line 2: {:?}",
        ok_lines.iter().map(|l| &l.text).collect::<Vec<_>>()
    );

    let failed_lines = render_row(&row(Status::Error, Some(ExitOutcome::Failed(Some(1)))), &ro(30, 0));
    assert_eq!(failed_lines.len(), 2, "a Failed outcome still earns its line 2");
    assert!(failed_lines[1].text.contains("exit 1"), "line 2 carries the tag: {:?}", failed_lines[1].text);
}

#[test]
fn right_slot_per_state() {
    // Right slot is intentionally empty (removed per design). Verify no
    // elapsed/status text appears in the rendered output.
    let mk = |status, done, total| {
        let d = pd("", status);
        tab(1, "n", display(status, done, total, Some(d)))
    };
    assert!(!render(&[mk(Status::Done, 1, 1)], &ro(30, 0)).contains("done"));
    assert!(!render(&[mk(Status::Error, 0, 1)], &ro(30, 0)).contains("failed"));
    assert!(!render(&[mk(Status::Running, 0, 1)], &ro(30, 14)).contains("0:14"));
    let waiting = render(&[mk(Status::Pending, 0, 1)], &ro(30, 2));
    assert!(!waiting.contains('⏵'));
    assert!(!waiting.contains("0:02"));
}

#[test]
fn working_slot_is_dim_not_role_colored() {
    // Right slot is now empty; verify no elapsed appears in output.
    let d = pd("", Status::Running);
    let rows = vec![tab(1, "n", display(Status::Running, 0, 1, Some(d)))];
    let opts = ro(30, 14);
    let s = render(&rows, &opts);
    // No elapsed in the right slot.
    assert!(!s.contains("0:14"), "no elapsed in right slot: {:?}", s);
}

#[test]
fn working_glyph_spins_with_tick() {
    let d = pd("", Status::Running);
    let row = |_t| tab(1, "n", display(Status::Running, 0, 1, Some(d.clone())));
    let f0 = render(&[row(0)], &ro(30, 0));
    let f1 = render(&[row(1)], &ro(30, 1));
    assert!(f0.contains('⠋'));
    assert!(f1.contains('⠙'));
}

#[test]
fn idle_row_is_single_line_with_no_right_slot_text() {
    let rows = vec![tab(7, "logs", display(Status::Idle, 0, 0, None))];
    let s = render(&rows, &tight(&rows, ro(24, 0)));
    assert_eq!(s.lines().skip(2).count(), 1); // exactly one body line
    assert!(s.contains('○'));
    assert!(s.contains("logs"));
}

#[test]
fn narrow_width_truncates_with_ellipsis() {
    let rows = vec![tab(1, "a-very-long-tab-name-indeed", display(Status::Idle, 0, 0, None))];
    let s = render(&rows, &ro(12, 0));
    assert!(s.contains('…'));
}

#[test]
fn no_emitted_line_exceeds_width() {
    let width = 20;
    // msg longer than width
    let detail = pd("abcdefghijklmnopqrstuvwxyz", Status::Running);
    let rows = vec![TabRow {
        active: true, // exercises BOLD escapes too
        ..tab(2, "a-very-long-tab-name-indeed", display(Status::Running, 2, 4, Some(detail)))
    }];
    let s = render(&rows, &tight(&rows, ro(width, 14)));
    // header (2) + two tab lines emitted (Running+detail = 2 lines)
    assert_eq!(s.lines().count(), 4);
    // every visible (ANSI-stripped) line fits within the sidebar width
    for line in s.lines() {
        assert!(
            visible_width(line) <= width,
            "line exceeds width {}: {:?} (visible {})",
            width,
            line,
            visible_width(line)
        );
    }
}

#[test]
fn pending_detail_lines_never_exceed_width() {
    let detail = pd("should we proceed with this long question", Status::Pending);
    let rows = vec![TabRow { active: true, ..tab(3, "a-long-tab-name", display(Status::Pending, 0, 1, Some(detail))) }];
    for width in [16usize, 20, 24, 30] {
        let s = render(&rows, &ro(width, 5));
        for line in s.lines() {
            assert!(
                visible_width(line) <= width,
                "pending line exceeds width {}: {:?} (visible {})",
                width,
                line,
                visible_width(line)
            );
        }
    }
}

#[test]
fn bell_row_never_exceeds_width_even_when_extremely_narrow() {
    // Regression: the bell marker (⚑ + space, 2 cols) is appended after the
    // prefix clamp, so at widths where the prefix already fills the column the
    // bell used to spill 2 cells past the edge — breaking the width invariant
    // and the card-padding math. Every width down to 1 must still fit.
    for active in [true, false] {
        let rows = vec![TabRow { active, has_bell: true, ..tab(7, "infra", display(Status::Running, 0, 1, None)) }];
        // From width 4 up: the bell bug reproduced here (prefix fits but the
        // 2-col bell spilled past the edge). Widths 1–3 are a separate,
        // pre-existing degenerate case (the spine+glyph alone can't fit a
        // 1–2-col column) and are unreachable in any real layout.
        for width in 4usize..=16 {
            let s = render(&rows, &ro(width, 3));
            for line in s.lines() {
                assert!(
                    visible_width(line) <= width,
                    "bell row exceeds width {} (active={}): {:?} (visible {})",
                    width,
                    active,
                    line,
                    visible_width(line)
                );
            }
        }
    }
}

#[test]
fn running_has_no_warning_glyph() {
    let detail = pd("", Status::Running);
    let rows = vec![tab(1, "t", display(Status::Running, 1, 1, Some(detail)))];
    assert!(!render(&rows, &ro(30, 599)).contains('⚠'));
}

#[test]
fn done_has_no_warning_glyph() {
    let detail = pd("", Status::Done);
    let rows = vec![tab(1, "t", display(Status::Done, 1, 1, Some(detail)))];
    assert!(!render(&rows, &ro(30, 10_000)).contains('⚠'));
}

#[test]
fn bell_renders_marker() {
    let rows = vec![TabRow { has_bell: true, ..tab(1, "t", display(Status::Idle, 0, 0, None)) }];
    assert!(render(&rows, &ro(24, 0)).contains('⚑'));
}

#[test]
fn no_bell_no_marker() {
    let rows = vec![tab(1, "t", display(Status::Idle, 0, 0, None))];
    assert!(!render(&rows, &ro(24, 0)).contains('⚑'));
}

/// `d` with its `remote` field forced — the marker slot doesn't derive
/// `remote` from `detail` the way `display()`'s `animating` mirror does, so
/// tests reach it directly through struct update.
fn with_remote(remote: bool, d: TabDisplay) -> TabDisplay {
    TabDisplay { remote, ..d }
}

#[test]
fn remote_renders_marker() {
    let d = with_remote(true, display(Status::Idle, 0, 0, None));
    let rows = vec![tab(1, "t", d)];
    assert!(render(&rows, &ro(24, 0)).contains('⇄'));
}

#[test]
fn no_remote_no_marker() {
    let rows = vec![tab(1, "t", display(Status::Idle, 0, 0, None))];
    assert!(!render(&rows, &ro(24, 0)).contains('⇄'));
}

#[test]
fn remote_and_bell_coexist_as_two_glyphs() {
    // Both present renders `⇄⚑` in priority order, in a 3-column slot.
    let d = with_remote(true, display(Status::Idle, 0, 0, None));
    let rows = vec![TabRow { has_bell: true, ..tab(1, "t", d) }];
    let s = render(&rows, &ro(24, 0));
    assert!(s.contains('⇄'), "remote marker present: {s:?}");
    assert!(s.contains('⚑'), "bell marker present: {s:?}");
    let row_line = strip_sgr(s.lines().nth(2).unwrap_or(""));
    let remote_pos = row_line.find('⇄');
    let bell_pos = row_line.find('⚑');
    assert!(remote_pos < bell_pos, "remote precedes bell: {row_line:?}");
}

#[test]
fn remote_row_never_exceeds_width_even_when_extremely_narrow() {
    // Mirror of `bell_row_never_exceeds_width_even_when_extremely_narrow`: the
    // marker slot must suppress itself rather than spill past the column edge.
    for active in [true, false] {
        let d = with_remote(true, display(Status::Running, 0, 1, None));
        let rows = vec![TabRow { active, ..tab(7, "infra", d) }];
        for width in 4usize..=16 {
            let s = render(&rows, &ro(width, 3));
            for line in s.lines() {
                assert!(
                    visible_width(line) <= width,
                    "remote row exceeds width {} (active={}): {:?} (visible {})",
                    width,
                    active,
                    line,
                    visible_width(line)
                );
            }
        }
    }
}

#[test]
fn name_truncates_before_the_marker_slot() {
    // Under width pressure the name absorbs the squeeze first, keeping the
    // marker slot intact (documented priority: overflow marker > badge >
    // census — the tab name is lower priority still).
    let d = with_remote(true, display(Status::Idle, 0, 0, None));
    let rows = vec![TabRow { has_bell: true, ..tab(1, "a-very-long-tab-name", d) }];
    let s = render(&rows, &ro(16, 0));
    let row_line = strip_sgr(s.lines().nth(2).unwrap_or(""));
    assert!(visible_width(&row_line) <= 16, "row fits: {row_line:?}");
    assert!(row_line.contains('⇄'), "marker survives the squeeze: {row_line:?}");
}

#[test]
fn error_word_narrows_when_tight() {
    // Right slot is now empty; verify "failed"/"err" do not appear.
    let d = pd("", Status::Error);
    let rows = vec![tab(5, "infra", display(Status::Error, 0, 1, Some(d)))];
    // Right slot is empty; no "failed" or "err" in output.
    assert!(!render(&rows, &ro(30, 0)).contains("failed"));
    let narrow = render(&rows, &ro(14, 0));
    // "err" appears in the tab name "infra" - just verify no "failed".
    assert!(!narrow.contains("failed"));
}

#[test]
fn working_detail_fits_a_narrow_rail() {
    let d = pd("running tests", Status::Running);
    let rows = vec![tab(1, "api", display(Status::Running, 0, 1, Some(d)))];
    let narrow = render(&rows, &ro(16, 5));
    for line in narrow.lines() {
        assert!(visible_width(line) <= 16);
    }
}

fn idle_row(n: u32) -> TabRow {
    tab(n, format!("t{}", n), display(Status::Idle, 0, 0, None))
}

#[test]
fn overflow_folds_idle_into_strip_and_marks_header() {
    // 20 idle tabs, height only fits a few → fold.
    let rows: Vec<TabRow> = (1..=20).map(idle_row).collect();
    let s = render(&rows, &RenderOpts { height: 6, ..ro(24, 0) });
    assert!(s.contains("idle")); // "+N idle ▾" footer
    assert!(s.contains('▾'));
    assert!(s.lines().next().unwrap().contains('▲')); // header overflow marker
                                                      // total emitted lines fit the height budget
    assert!(s.lines().count() <= 6);
}

#[test]
fn overflow_keeps_non_idle_rows_visible() {
    let mut rows: Vec<TabRow> = (1..=18).map(idle_row).collect();
    // an urgent waiting tab at the very end (high position)
    let d = pd("approve?", Status::Pending);
    rows.push(tab(19, "pinky", display(Status::Pending, 0, 1, Some(d))));
    let s = render(&rows, &RenderOpts { height: 8, ..ro(30, 2) });
    assert!(s.contains("pinky")); // urgent row never folded
    assert!(s.contains("approve?")); // activity (msg) survives on line 2
    assert!(s.contains('✳')); // Claude identity mark on line 2
}

#[test]
fn no_overflow_when_everything_fits() {
    let rows: Vec<TabRow> = (1..=3).map(idle_row).collect();
    let s = render(&rows, &RenderOpts { height: 40, ..ro(24, 0) });
    assert!(!s.contains("idle ▾"));
    assert!(!s.lines().next().unwrap().contains('▲'));
}

#[test]
fn render_glyph_role_colors_are_present() {
    // Verify that ANSI-16 palette role codes for glyphs/status indicators are
    // still present in Compact-density output. (PrimaryDetail text now uses theme-derived
    // truecolor foregrounds; card surfaces use truecolor backgrounds in Cards
    // density — but glyphs remain role-colored ANSI-16.)

    let mk_detail = |status: Status| pd("some message", status);

    let rows = vec![
        // idle — one line, no detail
        tab(1, "idle-tab", display(Status::Idle, 0, 0, None)),
        // running — two lines, with detail
        TabRow { active: true, ..tab(2, "run-tab", display(Status::Running, 1, 2, Some(mk_detail(Status::Running)))) },
        // pending with msg — three lines
        tab(3, "pend-tab", display(Status::Pending, 0, 1, Some(mk_detail(Status::Pending)))),
        // done — one line
        tab(4, "done-tab", display(Status::Done, 1, 1, Some(mk_detail(Status::Done)))),
        // error — two lines
        tab(5, "err-tab", display(Status::Error, 0, 1, Some(mk_detail(Status::Error)))),
    ];

    let s = render(&rows, &ro(30, 7));

    // Compact density must NOT have card background bands.
    assert!(!is_painted(&s), "Compact must not emit truecolor bg bands");
    // Must NOT contain raw hex color literals
    assert!(!s.contains('#'), "'#' hex color literal found in render output");
    // Glyph/status indicators must use ANSI-16 role codes.
    // Accent role: header title bar + active-row bar (\x1b[34m)
    assert!(s.contains(Role::Accent.ansi()), "expected accent role ANSI code not found");
    // Attention role: pending row glyph and "needs you" label (\x1b[91m)
    assert!(s.contains(Role::Attention.ansi()), "expected attention role ANSI code not found");
    // Working role: running row glyph (\x1b[33m)
    assert!(s.contains(Role::Working.ansi()), "expected working role ANSI code not found");
    // Error role: error row glyph (\x1b[31m)
    assert!(s.contains(Role::Error.ansi()), "expected error role ANSI code not found");
    // PrimaryDetail lines use truecolor foreground for readable dims.
    assert!(s.contains("38;2;"), "detail lines must use theme-derived truecolor foreground for readable dims");
}

#[test]
fn pending_line2_shows_mark_and_activity() {
    // New design: line 2 = ‹mark› ‹activity› in attention color, NOT "needs you".
    // With msg → 2 lines; without msg → 1 line (line 2 suppressed).

    // Case 1: pending with msg — 2 lines, mark + activity in attention color.
    let detail_with_msg = pd("approve the push?", Status::Pending);
    let rows = vec![tab(1, "agents", display(Status::Pending, 0, 3, Some(detail_with_msg)))];
    let s = render(&rows, &ro(30, 0));
    // line 2 must show the mark and the activity text
    assert!(s.contains('✳'), "pending line 2 must contain the Claude mark: {:?}", s);
    assert!(s.contains("approve the push?"), "pending line 2 must show the activity msg: {:?}", s);
    // Activity is in the attention role (the question is loud)
    assert!(s.contains(Role::Attention.ansi()), "pending activity must use attention color: {:?}", s);
    // No old "needs you" text
    assert!(!s.contains("needs you"), "old 'needs you' text must not appear: {:?}", s);
    // full_lines = 2 (mark+activity line present)
    assert_eq!(render_row(&rows[0], &ro(30, 0)).len(), 2);

    // Case 2: pending without msg → 1 line only, no line 2.
    let detail_no_msg = pd("", Status::Pending);
    let rows2 = [tab(2, "solo", display(Status::Pending, 0, 1, Some(detail_no_msg)))];
    // full_lines = 1 (no msg → no line 2)
    assert_eq!(render_row(&rows2[0], &ro(30, 0)).len(), 1);

    // Width constraint: pending detail line must not exceed width
    let detail_long = pd("a very long question that should be truncated appropriately here", Status::Pending);
    let rows3 = vec![tab(3, "multi", display(Status::Pending, 0, 5, Some(detail_long)))];
    for width in [20usize, 24, 30] {
        let s3 = render(&rows3, &ro(width, 0));
        assert!(s3.contains('✳'), "mark must appear at width {}: {:?}", width, s3);
        for line in s3.lines() {
            assert!(
                visible_width(line) <= width,
                "pending detail line exceeds width {}: {:?} (visible {})",
                width,
                line,
                visible_width(line)
            );
        }
    }
}

#[test]
fn multi_pending_detail_never_exceeds_width() {
    // Width constraint for pending rows at narrow widths.
    // With msg:"" → no line 2, so only line 1 (the status line) is rendered.
    // This tests the width-safety of the first line at narrow widths.
    // (Kept as a regression guard; previously tested "N needs you" overflow.)
    let detail = pd("", Status::Pending);
    let rows = vec![tab(
        1,
        "m",
        TabDisplay {
            status: Status::Pending,
            progress: ProgressCounts { done: 0, total: 1, pending: 3 },
            detail: Some(detail),
            panes: vec![],
            animating: false,
            remote: false,
            focused_pane: None,
        },
    )];
    for width in [14usize, 16, 17, 20, 24] {
        let s = render(&rows, &ro(width, 0));
        for line in s.lines() {
            assert!(
                visible_width(line) <= width,
                "multi-pending detail exceeds width {}: {:?} (visible {})",
                width,
                line,
                visible_width(line)
            );
        }
    }
}

#[test]
fn zero_state_is_a_scanning_one_liner() {
    // The onboarding face is the minimal scanning line, not a status-glyph
    // legend — rail-reference.md rule 8 ("not a marketing screen") holds
    // end-to-end.
    let s = onboarding(&ro(28, 0));
    assert!(s.ansi.contains("RADAR"));
    assert!(s.ansi.to_lowercase().contains("scanning… no agents yet"));
    // No legend glyph lines and no click hint — the panel is click-inert.
    assert!(!s.ansi.contains('◆'));
    assert!(!s.ansi.to_lowercase().contains("needs you"));
    assert!(!s.ansi.to_lowercase().contains("click"));
}

#[test]
fn onboarding_never_exceeds_width() {
    // The onboarding panel must honor the same width discipline as the rail
    // (which is proptested down to tiny widths). Includes degenerate widths
    // so the legend's fixed " glyph " prefix can't overflow either.
    for width in [1usize, 2, 3, 4, 8, 12, 20, 28] {
        let s = onboarding(&ro(width, 0));
        for line in s.ansi.lines() {
            assert!(
                visible_width(line) <= width,
                "onboarding line exceeds width {width}: {line:?} (visible {})",
                visible_width(line)
            );
        }
    }
}

#[test]
fn panel_faces_never_exceed_height() {
    // Regression: both first-run faces used to ignore `opts.height` and keep a
    // trailing newline, so a short rail pane scrolled the " RADAR" header (and
    // the "needs permission" warning) off the top — on exactly the screens a
    // brand-new user sees. Clamp discipline must match the rail's.
    for height in [0usize, 1, 2, 3, 5, 7, 12, 100] {
        for (name, face) in [
            ("onboarding", onboarding(&RenderOpts { height, ..ro(24, 0) })),
            ("awaiting_permission", awaiting_permission(&RenderOpts { height, ..ro(24, 0) })),
            ("needs_permission", needs_permission(&RenderOpts { height, ..ro(24, 0) })),
        ] {
            assert!(face.line_count() <= height, "{name} at height {height} emits {} lines", face.line_count());
            // vt100 scrolls when the newline COUNT reaches the pane height
            // (an LF on the bottom row scrolls; content after it doesn't
            // matter). A clamped face must therefore stay strictly under.
            if height > 0 {
                let newlines = face.ansi.matches('\n').count();
                assert!(newlines < height, "{name} at height {height} emits {newlines} newlines (vt100 scroll)");
            }
            if height >= 1 {
                let first = face.ansi.lines().next().unwrap_or("");
                assert!(first.contains("RADAR"), "{name} at height {height} lost its header: {first:?}");
            }
        }
    }
}

#[test]
fn idle_strip_never_exceeds_width() {
    let rows: Vec<TabRow> = (1..=30).map(idle_row).collect();
    for width in [18usize, 24, 30] {
        let s = render(&rows, &RenderOpts { height: 6, ..ro(width, 0) });
        // folding must have happened
        assert!(s.contains("idle ▾"), "expected idle strip at width {}", width);
        for line in s.lines() {
            assert!(
                visible_width(line) <= width,
                "idle strip/line exceeds width {}: {:?} (visible {})",
                width,
                line,
                visible_width(line)
            );
        }
    }
}

#[test]
fn cjk_and_emoji_names_never_exceed_width() {
    // CJK: each char is 2 display columns. "作業中デプロイ" = 7 chars = 14 cols.
    // Emoji in msg: 🚀 = 2 cols.
    let detail = pd("🚀 deploying now", Status::Pending);
    let rows =
        vec![TabRow { active: true, ..tab(1, "作業中デプロイ", display(Status::Pending, 0, 1, Some(detail))) }];
    for width in [16usize, 20, 24, 30] {
        let s = render(&rows, &ro(width, 5));
        for line in s.lines() {
            assert!(
                visible_width(line) <= width,
                "CJK/emoji line exceeds width {}: {:?} (visible {})",
                width,
                line,
                visible_width(line)
            );
        }
    }
}

#[test]
fn header_false_emits_no_header_lines() {
    let rows = vec![tab(1, "a", display(Status::Running, 0, 0, None))];
    assert_eq!(header_lines(false, crate::config::Density::Compact, true), 0);
    let s = render(&rows, &RenderOpts { header: false, ..ro(24, 0) });
    // No identity header: rows start at line 0, so no "RADAR"/"═" line.
    assert!(!s.contains("RADAR"));
    assert!(!s.contains('═'));
    // The single tab row is still rendered.
    assert!(s.contains('a') || s.matches('\n').count() >= 1);
}

// ── Multi-pane adaptive tree (chunk 2) ──

/// Build a PaneDisplay for tree tests.
fn pe(id: u32, kind: Kind, status: Status, msg: &str) -> PaneDisplay {
    PaneDisplay::Tracked {
        pane_id: id,
        kind,
        status,
        msg: msg.into(),
        since_tick: 0,
        outcome: None,
        pending_epoch_s: None,
        origin: crate::observation::ObservationOrigin::Program,
        tasks: Default::default(),
    }
}

/// Build a PaneDisplay carrying an end-result outcome, for tag tests.
fn pe_outcome(id: u32, kind: Kind, status: Status, msg: &str, outcome: ExitOutcome) -> PaneDisplay {
    let mut p = pe(id, kind, status, msg);
    if let PaneDisplay::Tracked { outcome: o, .. } = &mut p {
        *o = Some(outcome);
    }
    p
}

// ── End-result outcome tag rendering ──

#[test]
fn child_prefix_is_tree_connector_with_optional_spine() {
    let conn = Role::Muted.ansi(); // stand-in connector color
                                   // Inactive: a leading space (no spine), then the connector, then a
                                   // trailing space before the glyph — col 1 always holds the connector.
    let tee = child_prefix(false, Status::Running, Branch::Tee, false, conn, &Hues::default());
    assert!(tee.starts_with(' '), "inactive col 0 is a plain space: {tee:?}");
    assert!(!tee.contains('▌'), "inactive has no spine: {tee:?}");
    assert!(tee.contains('├') && tee.ends_with(' '), "tee connector + space: {tee:?}");
    let elbow = child_prefix(false, Status::Running, Branch::Elbow, false, conn, &Hues::default());
    assert!(elbow.contains('└'), "elbow connector: {elbow:?}");
    // Active: an accent spine at col 0, hue tracking the tab status (blue
    // accent normally, peach attention when waiting/error) — the same
    // spine_role coupling as the line-1 bar — then the connector + space.
    let running = child_prefix(true, Status::Running, Branch::Tee, false, conn, &Hues::default());
    assert!(running.starts_with(Role::Accent.ansi()), "accent spine: {running:?}");
    assert!(
        running.contains('▌') && running.contains('├') && running.ends_with(' '),
        "spine + connector + space: {running:?}"
    );
    assert!(child_prefix(true, Status::Error, Branch::Tee, false, conn, &Hues::default())
        .starts_with(Role::Attention.ansi()));
    assert!(child_prefix(true, Status::Pending, Branch::Elbow, false, conn, &Hues::default())
        .starts_with(Role::Attention.ansi()));
}

#[test]
fn compose_activity_reserves_outcome_against_truncation() {
    let cmd_color = "\x1b[2m"; // stand-in; we assert on visible text + role
                               // Wide: command and full tag both intact.
    let wide = compose_activity("cargo build", Some(ExitOutcome::Failed(Some(1))), 30, cmd_color, &Hues::default());
    assert!(wide.contains("cargo build"), "command shown: {:?}", wide);
    assert!(wide.contains("exit 1"), "full tag shown: {:?}", wide);
    assert!(wide.contains(Role::Error.ansi()), "tag is red: {:?}", wide);

    // Narrow: command is squeezed but the outcome survives in full.
    let narrow = compose_activity(
        "cargo build integration suite",
        Some(ExitOutcome::Failed(Some(1))),
        14,
        cmd_color,
        &Hues::default(),
    );
    assert!(narrow.contains("exit 1"), "tag must survive truncation: {:?}", narrow);
    assert!(
        narrow.contains('…') && !narrow.contains("integration"),
        "command is the part that truncates: {:?}",
        narrow
    );

    // Extreme: only the irreducible glyph fits; command is dropped entirely.
    let tiny = compose_activity("cargo build", Some(ExitOutcome::Failed(Some(1))), 2, cmd_color, &Hues::default());
    assert!(tiny.contains('✗'), "minimal glyph survives: {:?}", tiny);
    assert!(!tiny.contains("cargo"), "command dropped at extreme width: {:?}", tiny);

    // Width-safety across the whole range (incl. a wide exit code).
    for avail in 1..=30 {
        let s = compose_activity(
            "cargo build integration",
            Some(ExitOutcome::Failed(Some(137))),
            avail,
            cmd_color,
            &Hues::default(),
        );
        assert!(
            visible_width(&s) <= avail,
            "compose_activity exceeds avail={}: {:?} (visible {})",
            avail,
            s,
            visible_width(&s)
        );
    }
}

#[test]
fn done_command_line_has_no_trailing_tag_or_stray_sgr() {
    let s = compose_activity("cargo build", Some(ExitOutcome::Ok), 30, "\x1b[90m", &Hues::default());
    let plain = strip_sgr(&s);
    assert_eq!(plain, "cargo build", "no ✓ and no trailing space: {plain:?}");
    assert!(!s.contains("\x1b[32m\x1b[0m"), "no empty green SGR pair: {s:?}");
}

#[test]
fn error_tag_is_exit_n_without_duplicate_cross() {
    let s = strip_sgr(&compose_activity(
        "cargo build",
        Some(ExitOutcome::Failed(Some(1))),
        30,
        "\x1b[90m",
        &Hues::default(),
    ));
    assert_eq!(s, "cargo build exit 1");
    let unknown =
        strip_sgr(&compose_activity("make", Some(ExitOutcome::Failed(None)), 30, "\x1b[90m", &Hues::default()));
    assert_eq!(unknown, "make ✗");
}

#[test]
fn finished_command_line2_shows_role_colored_tag() {
    let mk = |status, outcome, msg: &str| {
        let d = PrimaryDetail { kind: Kind::Command, outcome, ..pd(msg, status) };
        tab(1, "web", display(status, 1, 1, Some(d)))
    };
    let done = render(&[mk(Status::Done, Some(ExitOutcome::Ok), "cargo build")], &ro(30, 0));
    let dline = done.lines().find(|l| l.contains("cargo build")).unwrap();
    assert!(
        !dline.contains('✓') && strip_sgr(dline).trim() == "└ ● $ cargo build",
        "done line carries no tag — the child status glyph is the one done signal: {:?}",
        dline
    );

    let err = render(&[mk(Status::Error, Some(ExitOutcome::Failed(Some(2))), "cargo build")], &ro(30, 0));
    let eline = err.lines().find(|l| l.contains("cargo build")).unwrap();
    assert!(eline.contains("exit 2") && eline.contains(Role::Error.ansi()), "error tag red exit 2: {:?}", eline);
}

#[test]
fn multi_pane_finished_command_shows_outcome_tag() {
    let a = display_multi(vec![
        pe(1, Kind::Command, Status::Running, "cargo build"),
        pe_outcome(2, Kind::Command, Status::Done, "cargo test", ExitOutcome::Ok),
    ]);
    let row = tab(1, "ci", a);
    let s = render(&[row], &ro(30, 0));
    let line = s.lines().find(|l| l.contains("cargo test")).unwrap();
    // No outcome tag for Ok — the pane's own status glyph (still green, from
    // Role::Success) is the one done signal; the line ends at the command.
    assert!(
        !line.contains('✓') && strip_sgr(line).trim_end().ends_with("cargo test"),
        "no outcome tag on a done pane line: {:?}",
        line
    );
    assert!(line.contains(Role::Success.ansi()), "pane glyph still green: {:?}", line);
}

#[test]
fn nerd_set_renders_robot_mark_for_claude() {
    let d = pd("thinking", Status::Running);
    let rows = vec![tab(1, "agent", display(Status::Running, 0, 1, Some(d)))];
    let opts = RenderOpts { glyphs: GlyphSet::Nerd, ..ro(30, 0) };
    let s = render(&rows, &opts);
    assert!(s.contains('\u{f06a9}'), "Nerd Claude mark (robot): {:?}", s);
    assert!(!s.contains('✳'), "plain mark must not appear in Nerd set: {:?}", s);
}

/// Build a multi-pane TabDisplay from per-pane entries. The header status is the
/// most-urgent (highest-severity) member; done/total derive from the entries.
fn display_multi(panes: Vec<PaneDisplay>) -> TabDisplay {
    let status = panes.iter().filter_map(PaneDisplay::status).max().unwrap_or(Status::Idle);
    let total = panes.iter().filter(|p| p.is_tracked()).count();
    let done = panes.iter().filter(|p| p.status() == Some(Status::Done)).count();
    let pending = panes.iter().filter(|p| p.status() == Some(Status::Pending)).count();
    let detail = panes.iter().find_map(|p| match p {
        PaneDisplay::Tracked { kind, status: pane_status, msg, .. } if *pane_status == status => {
            Some(PrimaryDetail { kind: *kind, ..pd(msg.clone(), *pane_status) })
        }
        _ => None,
    });
    // Mirror `roll_up`: any Running non-steady pane animates the tab.
    let animating = panes.iter().any(|p| match p {
        PaneDisplay::Tracked { kind, status, .. } => *status == Status::Running && !kind.is_steady(),
        _ => false,
    });
    let remote = panes.iter().any(|p| match p {
        PaneDisplay::Tracked { kind, status, .. } => *status == Status::Running && kind.is_remote(),
        _ => false,
    });
    TabDisplay {
        status,
        progress: ProgressCounts { done, total, pending },
        detail,
        panes,
        animating,
        remote,
        focused_pane: None,
    }
}

#[test]
fn multi_pane_render_row_counts_header_and_children() {
    // New design: 4 tracked panes → 1 header + 4 pane lines = 5 (regardless of active).
    let opts = ro(40, 0);
    let a = display_multi(vec![
        pe(1, Kind::Claude, Status::Pending, "run migration?"),
        pe(2, Kind::Claude, Status::Running, "x"),
        pe(3, Kind::Claude, Status::Running, "y"),
        pe(4, Kind::Claude, Status::Running, "z"),
    ]);
    let row_inactive = tab(1, "t", a.clone());
    let row_active = TabRow { active: true, ..tab(1, "t", a) };
    assert_eq!(render_row(&row_inactive, &opts).len(), 5, "header + 4 pane lines");
    assert_eq!(render_row(&row_active, &opts).len(), 5, "same regardless of active");
}

#[test]
fn multi_pane_render_emits_header_child_and_collapse_lines() {
    // New design: 4 tracked panes → 1 header + 4 pane lines each shown individually.
    let a = display_multi(vec![
        pe(1, Kind::Claude, Status::Pending, "run migration?"),
        pe(2, Kind::Claude, Status::Running, "x"),
        pe(3, Kind::Claude, Status::Running, "y"),
        pe(4, Kind::Claude, Status::Running, "z"),
    ]);
    let row = tab(7, "monorepo", a);
    let rows = [row];
    let s = render(&rows, &tight(&rows, ro(30, 0)));
    let body: Vec<&str> = s.lines().skip(2).collect(); // skip header
                                                       // Header line shows the most-urgent pending glyph.
    assert!(body[0].contains('◆'), "header glyph is the most-urgent (pending): {:?}", body[0]);
    // First pane line: pending pane with mark ✳ and activity.
    assert!(body[1].contains('✳'), "first pane shows the kind mark: {:?}", body[1]);
    assert!(body[1].contains("run migration?"), "first pane shows activity: {:?}", body[1]);
    assert!(body[1].contains(Role::Attention.ansi()), "pending pane activity in attention: {:?}", body[1]);
    // Tree connectors join the panes to the tab: `├` for the non-final
    // children, `└` for the last one.
    assert!(s.contains('├'), "non-final children use a tee: {:?}", s);
    assert!(s.contains('└'), "the last child uses an elbow: {:?}", s);
    // Exactly 5 body lines (header + 4 pane lines).
    assert_eq!(body.len(), 5, "header + 4 pane lines: {:?}", s);
}

#[test]
fn multi_pane_inactive_fully_collapsed_uses_roster_count_copy() {
    // New design: 2 running panes → each gets its own line (no collapse).
    let a = display_multi(vec![pe(1, Kind::Claude, Status::Running, "x"), pe(2, Kind::Codex, Status::Running, "y")]);
    let row = tab(1, "team", a);
    let rows = [row];
    let s = render(&rows, &tight(&rows, ro(30, 0)));
    let body: Vec<&str> = s.lines().skip(2).collect();

    // body[0] = header, body[1] = pane1(Claude/Running x), body[2] = pane2(Codex/Running y)
    // No collapse line — each pane is on its own line.
    assert_eq!(body.len(), 3, "header + 2 pane lines: {:?}", s);
    assert!(body[1].contains('⠋'), "pane1 shows running glyph: {:?}", body[1]);
    assert!(body[2].contains('⠋'), "pane2 shows running glyph: {:?}", body[2]);
    assert!(!s.contains("2 working"), "no collapse line: {:?}", s);
}

#[test]
fn multi_pane_untracked_only_summary_names_panes() {
    // Panes with no status still get a line each (ICH-657): idle glyph, the
    // Other mark, and the pane title.
    let row = tab(
        1,
        "shells",
        TabDisplay {
            status: Status::Idle,
            progress: ProgressCounts { done: 0, total: 0, pending: 0 },
            detail: None,
            panes: vec![PaneDisplay::untracked(1, "shell"), PaneDisplay::untracked(2, "logs")],
            animating: false,
            remote: false,
            focused_pane: None,
        },
    );
    let rows = [row];
    let s = render(&rows, &tight(&rows, ro(30, 0)));
    let body: Vec<&str> = s.lines().skip(2).collect();

    assert_eq!(body.len(), 3, "header + one line per pane: {:?}", s);
    assert_eq!(strip_sgr(body[1]).trim(), "├ ○ ⦿ shell", "first pane by title");
    assert_eq!(strip_sgr(body[2]).trim(), "└ ○ ⦿ logs", "last pane by title");
    assert!(!s.contains("2 panes"), "no untracked summary: {:?}", s);
}

#[test]
fn a_squeezed_card_sheds_its_idle_pane_line_before_a_waiting_one() {
    // Four tabs, each a shell then an agent waiting on the user: 12 card
    // lines for 11 rows. The squeezed card must keep the waiting line.
    let rows: Vec<TabRow> = (1..=4)
        .map(|n| {
            let panes = vec![PaneDisplay::untracked(1, "zsh"), pe(2, Kind::Claude, Status::Pending, "push")];
            tab(n, format!("t{n}"), display_multi(panes))
        })
        .collect();
    let s = strip_sgr(&render(&rows, &ro_full(40, 13, crate::config::Density::Compact, GlyphSet::Plain)));
    assert_eq!(s.matches("push").count(), 4, "every waiting line stays: {s}");
    assert_eq!(s.matches("zsh").count(), 3, "one idle shell line gives way: {s}");
}

#[test]
fn multi_pane_mixed_untracked_summary_names_panes() {
    let display = |panes| TabDisplay {
        status: Status::Running,
        progress: ProgressCounts { done: 0, total: 1, pending: 0 },
        detail: Some(PrimaryDetail { kind: Kind::Codex, ..pd("tests", Status::Running) }),
        panes,
        animating: true,
        remote: false,
        focused_pane: None,
    };
    let tracked = pe(1, Kind::Codex, Status::Running, "tests");
    let rows = [tab(1, "mixed", display(vec![tracked.clone(), PaneDisplay::untracked(2, "shell")]))];
    let s = render(&rows, &tight(&rows, ro(30, 0)));
    let body: Vec<&str> = s.lines().skip(2).collect();
    let alone = [tab(1, "mixed", display(vec![tracked]))];
    let alone = render(&alone, &tight(&alone, ro(30, 0)));
    let alone: Vec<&str> = alone.lines().skip(2).collect();

    // A pane with a status and one without → two pane lines; the first is
    // the line the tracked pane draws on its own, under a `├` connector.
    assert_eq!(body.len(), 3, "header + 2 pane lines: {:?}", s);
    assert_eq!(body[1], alone[1].replacen('└', "├", 1), "the tracked pane's line is unchanged");
    assert_eq!(strip_sgr(body[2]).trim(), "└ ○ ⦿ shell", "the shell shows by title");
    assert!(!s.contains("2 panes"), "no summary: {:?}", s);
    assert!(!s.contains("2 working"), "no working count: {:?}", s);
}

#[test]
fn multi_pane_active_expands_all_no_collapse() {
    // New design: 2 tracked panes → 1 header + 2 pane lines (active adds spine ▌).
    let a = display_multi(vec![pe(1, Kind::Claude, Status::Running, "a"), pe(2, Kind::Claude, Status::Done, "b")]);
    let row = TabRow { active: true, ..tab(1, "team", a) };
    let rows = [row];
    let s = render(&rows, &tight(&rows, ro(30, 0)));
    let body: Vec<&str> = s.lines().skip(2).collect();
    // header + 2 pane lines, no collapse.
    assert_eq!(body.len(), 3, "active: header + 2 pane lines: {:?}", s);
    assert!(!s.contains("more working"), "no collapse line: {:?}", s);
    // Tree connectors present: first child is a tee, last child an elbow.
    assert!(body[1].contains('├'), "first child uses a tee: {:?}", body[1]);
    assert!(body[2].contains('└'), "last child uses an elbow: {:?}", body[2]);
    // Active pane lines have the spine ▌ (at col 0, before the connector).
    assert!(body[1].contains('▌'), "active pane line has spine: {:?}", body[1]);
}

#[test]
fn multi_pane_child_and_collapse_lines_never_exceed_width() {
    // The chunk-2 tree CHILD lines (expanded panes) and the collapse line
    // must be width-safe at narrow widths. (The header line-1 follows the
    // existing renderer's own width rules, covered by other line-1 tests.)
    // Use an inactive tab so a collapse line accompanies an expanded child.
    for &width in &[16usize, 20, 24, 30] {
        let a = display_multi(vec![
            pe(1, Kind::Claude, Status::Pending, "a very long question that must be truncated to fit"),
            pe(2, Kind::Claude, Status::Running, "x"),
            pe(3, Kind::Claude, Status::Running, "y"),
        ]);
        let row = tab(1, "tab", a);
        let s = render(&[row], &ro(width, 5));
        let body: Vec<&str> = s.lines().skip(2).collect(); // skip 2-line header
                                                           // body = [card header line, expanded child, collapse line]; check the
                                                           // tree's own child (idx 1) and collapse (idx 2) lines.
        for line in &body[1..] {
            assert!(
                visible_width(line) <= width,
                "tree child/collapse line exceeds width {}: {:?} (visible {})",
                width,
                line,
                visible_width(line)
            );
        }
    }
}

#[test]
fn single_pane_tab_unchanged_no_tree() {
    // A single ever-active pane is NOT multi-pane → keeps chunk-1 line 2.
    let a = display_multi(vec![pe(1, Kind::Claude, Status::Pending, "approve?")]);
    let opts = ro(30, 0);
    let row_check = tab(1, "solo", a.clone());
    assert_eq!(render_row(&row_check, &opts).len(), 2, "single-pane pending+msg = 2 lines (chunk-1)");
    let row = tab(1, "solo", a);
    let s = render(&[row], &ro(30, 0));
    // No tree chars, no collapse line.
    assert!(!s.contains("more working") && !s.contains("more done"), "no collapse line: {:?}", s);
    assert!(!s.contains('├'), "no tree branch char: {:?}", s);
    // Chunk-1 line 2 present: mark + activity.
    assert!(s.contains('✳') && s.contains("approve?"), "chunk-1 line 2 present: {:?}", s);
}

/// Calm rows (Running/Done) are compressed to 1 line before urgent rows
/// (Pending) lose their detail lines.
#[test]
fn overflow_compresses_calm_before_urgent() {
    // 3 Running rows (each 2 lines) + 1 Pending-with-msg (now 2 lines) = 8 lines.
    // header = 2. body_budget = height - 2.
    // We pick height = 7 → body_budget = 5.
    // Compression: Running rows compressed to 1 line each (3 lines saved);
    //   3×1 + 2 = 5 ≤ 5. Done. Pending keeps its activity line (2 lines total).
    let detail_running = || pd("working", Status::Running);
    let detail_pending = pd("please review", Status::Pending);

    let rows = vec![
        tab(1, "r1", display(Status::Running, 0, 1, Some(detail_running()))),
        tab(2, "r2", display(Status::Running, 0, 1, Some(detail_running()))),
        tab(3, "r3", display(Status::Running, 0, 1, Some(detail_running()))),
        tab(4, "urgent", display(Status::Pending, 0, 1, Some(detail_pending))),
    ];

    // Verify uncompressed sizes (new line-2 rule: pending+msg = 2, not 3).
    let opts_check = ro(30, 0);
    assert_eq!(render_row(&rows[0], &opts_check).len(), 2);
    assert_eq!(render_row(&rows[1], &opts_check).len(), 2);
    assert_eq!(render_row(&rows[2], &opts_check).len(), 2);
    assert_eq!(render_row(&rows[3], &opts_check).len(), 2); // pending + msg = 2 (mark + activity)

    // body_budget = 5 (height 7, header 2)
    let body_budget = 5usize;
    let metas: Vec<RowMeta> = rows
        .iter()
        .map(|r| RowMeta {
            status: r.display.status,
            full_lines: render_row(r, &opts_check).len(),
            compact_lines: render_row(r, &opts_check).len(),
        })
        .collect();
    let (plan, strip_folded) = plan_overflow(&metas, body_budget);
    assert_eq!(strip_folded, 0, "no idle rows to strip");
    assert_eq!(plan.len(), 4, "all 4 rows kept");

    // Running rows should be at 1 line each (calm, compressed first).
    assert_eq!(plan[0].1, 1, "Running row 0 compressed to 1 line");
    assert_eq!(plan[1].1, 1, "Running row 1 compressed to 1 line");
    assert_eq!(plan[2].1, 1, "Running row 2 compressed to 1 line");

    // Pending row: 2 lines (mark + activity), fits without further compression.
    // After calm compression: 3×1 + 2 = 5 ≤ 5. Pending keeps its activity line.
    assert_eq!(plan[3].1, 2, "Pending row keeps activity line (2 lines)");

    // Total body lines must be ≤ budget.
    let total_body: usize = plan.iter().map(|(_, l)| l).sum();
    assert!(total_body <= body_budget, "total body lines {} exceeds budget {}", total_body, body_budget);

    // Render and verify: Running rows have no detail line; urgent shows activity.
    let s = render(&rows, &RenderOpts { height: 7, ..ro(30, 0) });
    assert!(s.contains("please review"), "urgent row activity must survive");
    assert!(s.contains('✳'), "urgent row must show the Claude identity mark");
    // Total line count ≤ height
    assert!(s.lines().count() <= 7, "rendered lines {} exceed height 7", s.lines().count());
}

/// When height is extremely small, every kept row is compressed to exactly
/// 1 line; no panic; total output lines ≤ budget.
#[test]
fn overflow_all_one_line_when_extreme() {
    let detail = pd("msg", Status::Pending);
    let rows = vec![
        tab(1, "pending", display(Status::Pending, 0, 1, Some(detail.clone()))),
        tab(2, "run", display(Status::Running, 0, 1, Some(detail.clone()))),
    ];
    // height = 3 → body_budget = 1 (header=2). Each non-idle row at min 1 line.
    let s = render(&rows, &RenderOpts { height: 3, ..ro(24, 0) });
    let line_count = s.lines().count();
    assert!(line_count <= 3, "rendered {} lines but height is 3", line_count);
    // No panic means the test passes. Also verify each body row is ≥ 1 line.
    let opts_check = ro(24, 0);
    let metas: Vec<RowMeta> = rows
        .iter()
        .map(|r| RowMeta {
            status: r.display.status,
            full_lines: render_row(r, &opts_check).len(),
            compact_lines: render_row(r, &opts_check).len(),
        })
        .collect();
    let (plan, _) = plan_overflow(&metas, 1);
    for (_, lines) in &plan {
        assert!(*lines >= 1, "every planned row must have at least 1 line");
    }
}

// ── Density tests ──

/// Helper: comfortable-density RenderOpts at the given width/height.
fn ro_comfortable(width: usize, height: usize) -> RenderOpts {
    RenderOpts { height, density: crate::config::Density::Comfortable, ..ro(width, 0) }
}

#[test]
fn comfortable_inserts_blank_line_between_tabs() {
    // 3 idle tabs, large height → comfortable density inserts a gap after each tab.
    // body = header(2) + 3 content lines + 3 gap lines = 8 total lines.
    // With trailing \n stripped: the last gap line's newline is removed, so
    // .lines() sees 7 lines (the trailing blank gap is consumed by the strip).
    let rows: Vec<TabRow> = (1..=3).map(idle_row).collect();
    let s = render(&rows, &tight(&rows, ro_comfortable(24, 100)));
    // body lines: each idle row = 1 content + 1 gap = 2 lines each. Total body = 6.
    // But the last gap's trailing \n is stripped, so .lines() gives 7 total.
    assert_eq!(
        s.lines().count(),
        7,
        "comfortable: expected 7 lines (last gap stripped), got {}:\n{:?}",
        s.lines().count(),
        s
    );
    // Check that there is a blank line between tabs (an empty line between non-empty lines).
    let body_lines: Vec<&str> = s.lines().skip(2).collect();
    assert_eq!(body_lines.len(), 5);
    // Odd-indexed body lines (0-based: 1, 3) should be blank gap lines.
    assert!(body_lines[1].is_empty(), "body line 1 should be blank gap: {:?}", body_lines[1]);
    assert!(body_lines[3].is_empty(), "body line 3 should be blank gap: {:?}", body_lines[3]);
    // body_lines[4] is the last tab content (no trailing gap).
    assert!(!body_lines[4].is_empty(), "body line 4 should be last tab content: {:?}", body_lines[4]);
}

#[test]
fn compact_has_no_gaps() {
    // 3 idle tabs, compact → no gap lines at all.
    // Total lines = 2 header + 3 content = 5 \n chars.
    let rows: Vec<TabRow> = (1..=3).map(idle_row).collect();
    let s = render(&rows, &tight(&rows, ro(24, 0)));
    assert_eq!(
        s.lines().count(),
        5,
        "compact: expected 2 header + 3 content = 5 lines, got {}:\n{:?}",
        s.lines().count(),
        s
    );
    // No empty lines in the body.
    for line in s.lines().skip(2) {
        assert!(!line.is_empty(), "compact should have no blank lines, found one: {:?}", line);
    }
}

#[test]
fn cards_content_lines_differ_from_comfortable() {
    // Cards paints a background band on AGENT rows — so a session with at
    // least one agent differs from Comfortable. (An all-idle session would
    // now render identically, since idle rows are bare in the hybrid.)
    let detail = pd("working", Status::Running);
    let rows = vec![tab(1, "work", display(Status::Running, 0, 1, Some(detail))), idle_row(2)];
    let comfortable = render(&rows, &ro_comfortable(24, 100));
    let cards = render(&rows, &ro_cards(24, 100));
    assert_ne!(comfortable, cards, "Cards should differ from Comfortable (has bg bands)");
}

#[test]
fn gaps_dropped_under_overflow() {
    // 4 idle tabs, height = 8 (header=2, body_budget=6).
    // Comfortable: 4 content + 4 gaps = 8. That's exactly 8 — fits.
    // So use height = 7 (body_budget = 5) → 4 content + 4 gaps = 8 > 5 → gaps dropped.
    // At that point overflow compresses: 4 idle all folded (non-idle = 0), strip = 1 line.
    // But let's use non-idle rows to ensure content lines > budget with gaps.
    // 4 Running rows (2 content lines each) = 8 content lines. body_budget = 6.
    // Without gaps: 8 > 6, so compression occurs. plan_overflow will compress them.
    // With comfortable gaps: content total from plan * 2 would be even more.
    // Simpler: use 3 idle rows, body_budget = 4 (height=6).
    // Without gaps: 3 content fits in 4. With gaps: 3+3=6 > 4. → gap_used = 0.
    let rows: Vec<TabRow> = (1..=3).map(idle_row).collect();
    let height = 6; // body_budget = 4
    let opts_check = ro(24, 0);
    let metas: Vec<RowMeta> = rows
        .iter()
        .map(|r| RowMeta {
            status: r.display.status,
            full_lines: render_row(r, &opts_check).len(),
            compact_lines: render_row(r, &opts_check).len(),
        })
        .collect();
    let (plan, strip, spacing) = plan_layout(&metas, height - 2, crate::config::Density::Comfortable);
    let gap_used = spacing.gap;
    // All 3 idle rows fit at 1 line each (total=3 ≤ body_budget=4).
    assert_eq!(plan.len(), 3, "all 3 rows should be kept");
    assert_eq!(strip, 0, "no rows folded into strip");
    // 3 content + 3 gaps = 6 > 4 (body_budget) → gaps dropped.
    assert_eq!(gap_used, 0, "gaps should be dropped when they don't fit");
    // Render and verify: no blank lines in output.
    let s = render(&rows, &ro_comfortable(24, height));
    let line_count = s.lines().count();
    assert!(line_count <= height, "rendered {} lines but height is {}", line_count, height);
    // When gaps are dropped, no blank body lines.
    for line in s.lines().skip(2) {
        assert!(!line.is_empty(), "gaps dropped — no blank body lines expected: {:?}", line);
    }
}

#[test]
fn plan_layout_compact_always_zero_gap() {
    let rows: Vec<TabRow> = (1..=5).map(idle_row).collect();
    let opts_check = ro(24, 0);
    let metas: Vec<RowMeta> = rows
        .iter()
        .map(|r| RowMeta {
            status: r.display.status,
            full_lines: render_row(r, &opts_check).len(),
            compact_lines: render_row(r, &opts_check).len(),
        })
        .collect();
    // Even with very large budget, compact never adds gaps.
    let (_, _, spacing) = plan_layout(&metas, 100, crate::config::Density::Compact);
    assert_eq!(spacing.gap, 0, "Compact density must never produce gaps");
}

#[test]
fn plan_layout_comfortable_gap_when_space_available() {
    // 2 idle rows, body_budget=10: 2 content + 2 gaps = 4 ≤ 10 → gap_used = 1.
    let rows: Vec<TabRow> = (1..=2).map(idle_row).collect();
    let opts_check = ro(24, 0);
    let metas: Vec<RowMeta> = rows
        .iter()
        .map(|r| RowMeta {
            status: r.display.status,
            full_lines: render_row(r, &opts_check).len(),
            compact_lines: render_row(r, &opts_check).len(),
        })
        .collect();
    let (_, _, spacing) = plan_layout(&metas, 10, crate::config::Density::Comfortable);
    assert_eq!(spacing.gap, 1, "Comfortable with room should use gaps");
}

// ── Cards density background band tests ──

fn ro_cards(width: usize, height: usize) -> RenderOpts {
    RenderOpts { height, density: crate::config::Density::Cards, ..ro(width, 0) }
}

#[test]
fn cards_paint_content_lines_with_bg() {
    // Render an idle tab and an active working tab at normal width with Cards.
    // Every content line carries a truecolor band; gap lines and header must NOT.
    let detail = pd("working", Status::Running);
    let rows = vec![
        tab(1, "idle", display(Status::Idle, 0, 0, None)),
        TabRow { active: true, ..tab(2, "work", display(Status::Running, 0, 1, Some(detail))) },
    ];
    let s = render(&rows, &ro_cards(30, 100));
    let lines: Vec<&str> = s.lines().collect();

    // Cards is now ONE cohesive dark panel: EVERY emitted line is painted.
    // The 1-line header and the gap carry the dark panel base (rail_bg, the
    // neutral-dark fallback's = 18,19,27); content lines carry their own
    // (subtle) surface tint.
    // line 0 = header title (no rule in Cards) → painted with rail_bg.
    assert_eq!(surface_of(lines[0]), Surface::Rail, "header title line must carry the rail panel band: {:?}", lines[0]);
    assert!(lines[0].contains("RADAR"), "header title must read RADAR: {:?}", lines[0]);

    // A card surface is any painted band that is NOT the rail base.
    let is_card_surface = |line: &str| matches!(surface_of(line), Surface::Idle | Surface::Agent | Surface::Active);

    // line 1 = idle tab content → a card surface (NOT the rail base).
    assert!(is_card_surface(lines[1]), "idle content line must carry a card surface band, not rail: {:?}", lines[1]);

    // line 2 = idle card gap → painted with rail_bg (panel shows through).
    assert_eq!(surface_of(lines[2]), Surface::Rail, "idle card gap row must carry the rail panel band: {:?}", lines[2]);

    // line 3 = working tab line 1, line 4 = working detail.
    assert!(is_card_surface(lines[3]), "working tab line 1 must carry a card surface band: {:?}", lines[3]);
    assert!(is_card_surface(lines[4]), "working tab detail line must carry a card surface band: {:?}", lines[4]);

    // Every painted line must end with bg reset (\x1b[49m).
    for (i, line) in lines.iter().enumerate() {
        assert!(line.contains("\x1b[49m"), "panel line {} must contain bg reset: {:?}", i, line);
    }
}

#[test]
fn cards_band_fills_full_width() {
    // Short-name agent (done) tab at width 24, Cards: the painted band fills
    // the full width.
    let done = pd("", Status::Done);
    let rows = vec![tab(1, "x", display(Status::Done, 1, 1, Some(done)))];
    let width = 24usize;
    let s = render(&rows, &ro_cards(width, 100));
    // Cards has a 1-line header (no rule); first body line is the painted content line.
    let body: Vec<&str> = s.lines().skip(1).collect();
    let content_line = body[0];
    assert!(is_painted(content_line), "content line must have truecolor card bg: {:?}", content_line);
    // Visible width must equal exactly `width`.
    let vw = visible_width(content_line);
    assert_eq!(
        vw, width,
        "painted content line visible width must equal {} (full band), got {}: {:?}",
        width, vw, content_line
    );
}

#[test]
fn active_card_bg_spans_full_width_on_every_line() {
    // Repro for a live-build report: the focused card's background highlight
    // appeared to stop short of the rail's right edge. `cards_band_fills_full_width`
    // above only checks the *raw* line's visible width, which is guaranteed by
    // `paint_card_line`'s own padding math and so can't catch a bug that only
    // shows up once a real terminal parses the escapes — e.g. the bell slot
    // landing after the width-filling pad, or a glyph (`⚑`, `▌`) whose real
    // column count disagrees with `visible_width`'s count. This test goes one
    // level deeper: feed the ANSI through a real vt100 grid and assert the
    // background color of *every* cell, column by column, on every line of an
    // active 2-line card — with and without the bell — at several widths.
    let theme = crate::theme::DerivedColors::default();
    let rgb = |c: (u8, u8, u8)| vt100::Color::Rgb(c.0, c.1, c.2);
    let active_bg = rgb(theme.surface_active);
    let agent_bg = rgb(theme.surface_agent);

    for width in [20usize, 24, 30] {
        for has_bell in [false, true] {
            let detail = pd("working", Status::Running);
            let rows = vec![TabRow {
                active: true,
                has_bell,
                ..tab(1, "focus", display(Status::Running, 0, 1, Some(detail)))
            }];
            let raw = render(&rows, &ro_cards(width, 100));
            let lines: Vec<&str> = raw.lines().collect();
            // The active card is header (active band) + child detail line
            // (agent band — ActiveChild steps down, same as multi-pane).
            // Full-width bg coverage must hold on both, each in its own band.
            let card_rows: Vec<(usize, vt100::Color)> = lines
                .iter()
                .enumerate()
                .filter_map(|(i, l)| match surface_of(l) {
                    Surface::Active => Some((i, active_bg)),
                    Surface::Agent => Some((i, agent_bg)),
                    _ => None,
                })
                .collect();
            assert_eq!(
                card_rows.len(),
                2,
                "expected a 2-line active card (label + detail) at width {width} bell {has_bell}: {:?}",
                lines
            );
            assert_eq!(
                card_rows.iter().map(|&(_, c)| c).collect::<Vec<_>>(),
                vec![active_bg, agent_bg],
                "header carries the active band, the child steps down to agent at width {width} bell {has_bell}: {:?}",
                lines
            );

            // +1 row of headroom, matching the `grid()` helper's convention, so a
            // trailing gap row can't scroll content off the top of the parsed screen.
            let height = (lines.len().max(1) + 1) as u16;
            let mut parser = vt100::Parser::new(height, width as u16, 0);
            parser.process(raw.replace('\n', "\r\n").as_bytes());
            let screen = parser.screen();
            for &(row, expected) in &card_rows {
                for col in 0..width as u16 {
                    let cell = screen.cell(row as u16, col).unwrap_or_else(|| {
                        panic!("missing vt100 cell at row {row} col {col} (width {width} bell {has_bell})")
                    });
                    assert_eq!(
                        cell.bgcolor(),
                        expected,
                        "card bg gap at width {width} bell {has_bell}, row {row} col {col}\nrow text: {:?}",
                        lines[row]
                    );
                }
            }
        }
    }
}

#[test]
fn cards_rearm_bg_after_resets() {
    // Active working tab (line has multiple role-colored tokens with \x1b[0m
    // resets) under Cards: the active truecolor tint must re-arm after every reset,
    // so \x1b[0m\x1b[48;2;... (reset immediately followed by the truecolor band) appears.
    let detail = pd("some work", Status::Running);
    let rows = vec![TabRow { active: true, ..tab(1, "agent", display(Status::Running, 0, 1, Some(detail))) }];
    let s = render(&rows, &ro_cards(30, 100));
    // After a role-reset (\x1b[0m) the active surface band must be re-armed
    // immediately, so the focused card stays painted across token boundaries.
    let active = bg_sgr(crate::theme::DerivedColors::default().surface_active);
    let rearm = format!("\x1b[0m{active}");
    assert!(
        s.contains(&rearm),
        "reset immediately followed by truecolor bg re-arm must appear in Cards output: {:?}",
        s
    );
}

#[test]
fn cards_use_truecolor_not_256color() {
    // Card surfaces use theme-derived truecolor (48;2;r;g;b) — not fixed 256-color
    // indices, not truecolor foreground (38;2;), and not raw hex literals.
    let detail = pd("work", Status::Running);
    let rows = vec![
        tab(1, "idle", display(Status::Idle, 0, 0, None)),
        TabRow { active: true, ..tab(2, "work", display(Status::Running, 0, 1, Some(detail))) },
    ];
    let s = render(&rows, &ro_cards(30, 100));
    // Card surfaces must emit truecolor backgrounds.
    assert!(is_painted(&s), "cards must use a truecolor surface (48;2;): {:?}", s);
    // Must NOT use legacy 256-color indices for the surface band.
    assert!(!s.contains("\x1b[48;5;"), "cards must not use 256-color surface (48;5;): {:?}", s);
    // Must NOT contain raw hex color literals.
    assert!(!s.contains('#'), "cards must not emit raw hex: {:?}", s);
    // Note: 38;2; truecolor foreground IS expected (detail lines use theme-derived dim foreground).
}

/// Design alignment: the left chrome is exactly ONE column (the bar/spine),
/// which provides the card's 1-col inset. Content (the status glyph) sits at
/// column 1 for both active and idle rows — the active spine does NOT push
/// content right. Guards against re-introducing a second pad column.
#[test]
fn cards_left_chrome_is_single_column() {
    let detail = pd("x", Status::Running);
    let rows = vec![
        tab(1, "idle", display(Status::Idle, 0, 0, None)),
        TabRow { active: true, ..tab(2, "work", display(Status::Running, 0, 1, Some(detail))) },
    ];
    let s = render(&rows, &ro_cards(30, 100));
    let lines: Vec<String> = s.lines().map(strip_sgr).collect();
    // line 0 = header; line 1 = idle row; line 3 = active row (line 2 is its
    // detail row, line between is the idle gap). Find by name.
    let idle = lines.iter().find(|l| l.contains("idle")).unwrap();
    let active = lines.iter().find(|l| l.contains("work")).unwrap();
    // Idle: col 0 is the reserved (blank) spine column, glyph at col 1 — same
    // fixed columns as an active row, just without the `▌`.
    assert!(idle.starts_with(" ○"), "idle row must be ' ○…' (reserved spine column, blank): {:?}", idle);
    // Active: the spine in col 0 immediately followed by the glyph at col 1 —
    // no second pad column.
    assert!(active.starts_with("▌⠋"), "active row must be '▌⠋…' (spine+glyph, no pad): {:?}", active);
}

#[test]
fn child_line_status_glyph_precedes_spaced_mark() {
    // Pane lines render as ` ‹conn› ‹status› ‹mark› ‹activity›` (inactive) or
    // `▌‹conn› ‹status› ‹mark› ‹activity›` (active), where ‹conn› is the tree
    // connector (├/└). The status glyph comes FIRST after the connector, then a
    // space, then the identity mark — so the status icons line up and the mark
    // isn't cramped against the status glyph.
    let a = display_multi(vec![
        pe(1, Kind::Claude, Status::Running, "searching web"),
        pe(2, Kind::Claude, Status::Done, "done thing"),
    ]);
    let row = TabRow { active: true, ..tab(1, "t", a) };
    let s = render(&[row], &ro_cards(30, 100));
    // Find the running pane line (active → has spine ▌, contains ⠋ and ✳).
    let pane_lines: Vec<String> = s.lines().map(strip_sgr).filter(|l| l.contains('⠋') && l.contains('✳')).collect();
    assert!(!pane_lines.is_empty(), "running pane line with mark not found");
    let child = &pane_lines[0];
    let mark_idx = child.find('✳').expect("identity mark present");
    // A space immediately precedes and follows the mark.
    assert!(child[..mark_idx].ends_with(' '), "mark must be preceded by a space: {:?}", child);
    assert_eq!(child[mark_idx..].chars().nth(1), Some(' '), "mark must be followed by a space: {:?}", child);
    // The status glyph (working spinner at tick 0) comes before the mark.
    let spin = crate::status::working_spin(0);
    assert!(child.find(spin).is_some_and(|i| i < mark_idx), "status glyph must precede the identity mark: {:?}", child);
    // Tree connectors join the children to the tab (tee on the non-final
    // child, elbow on the last).
    assert!(s.contains('├'), "tee connector present: {:?}", s);
    assert!(s.contains('└'), "elbow connector present: {:?}", s);
}

#[test]
fn comfortable_and_compact_emit_no_bg() {
    // Same tabs with Comfortable and Compact must contain NO card band.
    let detail = pd("working", Status::Running);
    let rows = vec![
        tab(1, "idle", display(Status::Idle, 0, 0, None)),
        TabRow { active: true, ..tab(2, "work", display(Status::Running, 0, 1, Some(detail))) },
    ];
    for density in [crate::config::Density::Comfortable, crate::config::Density::Compact] {
        let s = render(&rows, &RenderOpts { density, ..ro(30, 0) });
        assert!(!is_painted(&s), "density {:?} must NOT emit a truecolor card band: {:?}", density, s);
    }
}

#[test]
fn no_emitted_line_exceeds_width_cards() {
    // The no_emitted_line_exceeds_width invariant holds for Cards density too.
    let width = 20usize;
    let detail = pd("abcdefghijklmnopqrstuvwxyz", Status::Running);
    let rows = vec![TabRow {
        active: true,
        ..tab(2, "a-very-long-tab-name-indeed", display(Status::Running, 2, 4, Some(detail)))
    }];
    let s = render(&rows, &ro_cards(width, 100));
    for line in s.lines() {
        assert!(
            visible_width(line) <= width,
            "Cards: line exceeds width {}: {:?} (visible {})",
            width,
            line,
            visible_width(line)
        );
    }
}

#[test]
fn card_spacing_per_density() {
    // The ONE source of truth for the spacing knob, by density.
    use crate::config::Density::*;
    assert_eq!(card_spacing(Compact), CardSpacing { gap: 0 });
    assert_eq!(card_spacing(Comfortable), CardSpacing { gap: 1 });
    assert_eq!(card_spacing(Cards), CardSpacing { gap: 1 });
}

#[test]
fn card_block_lines_is_content_plus_gap() {
    // The single footprint source: full_lines + gap.
    let opts = ro(40, 0);
    let idle_row_val = tab(1, "t", display(Status::Idle, 0, 0, None));
    let full_lines = render_row(&idle_row_val, &opts).len();
    assert_eq!(full_lines, 1);
    // Cards: 1 content + 1 gap = 2.
    assert_eq!(card_block_lines(full_lines, card_spacing(crate::config::Density::Cards)), 2);
    // Comfortable: 1 content + 1 gap = 2.
    assert_eq!(card_block_lines(full_lines, card_spacing(crate::config::Density::Comfortable)), 2);
    // Compact: 1 content + 0 gap = 1.
    assert_eq!(card_block_lines(full_lines, card_spacing(crate::config::Density::Compact)), 1);
}

#[test]
fn cards_have_rail_gap_row() {
    // A cards-rendered tab emits a TRAILING gap row painted with the dark
    // rail panel base (rail_bg), and that row is blank once ANSI is stripped.
    let rows = vec![tab(1, "idle", display(Status::Idle, 0, 0, None))];
    let s = render(&rows, &ro_cards(24, 100));
    let lines: Vec<&str> = s.lines().collect();
    // line 0 = header (rail). line 1 = idle card content. line 2 = trailing gap row.
    let content_row = lines[1];
    // Content row carries the idle card surface tint (NOT rail_bg).
    assert_eq!(
        surface_of(content_row),
        Surface::Idle,
        "content row must carry the card's own idle surface tint, not rail: {:?}",
        content_row
    );
    assert!(content_row.contains("idle"), "content row must contain the tab name: {:?}", content_row);
    // The trailing gap row (line 2) carries the rail panel base.
    let gap_row = lines[2];
    assert_eq!(
        surface_of(gap_row),
        Surface::Rail,
        "gap row must carry the rail panel base, not the card surface tint: {:?}",
        gap_row
    );
    // ANSI-stripped, the gap row is blank (only spaces / no glyphs or text).
    assert!(strip_sgr(gap_row).trim().is_empty(), "gap row must be visually blank (no content): {:?}", gap_row);
}

#[test]
fn flash_outranks_active_in_card_tint() {
    // `card_tint`'s priority ladder puts a flashing row above even the
    // focused row — the one-shot ping must never be masked by the steadier
    // active tint. A row that is BOTH `active` and `flash` must paint with
    // `surface_flash`, not `surface_active`. The `Surface` oracle enum (used
    // by `tint_map`) has no `Flash` variant, so assert directly on the raw
    // ANSI background escape instead.
    let rows = vec![TabRow { flash: true, active: true, ..tab(1, "a", display(Status::Running, 0, 1, None)) }];
    let s = render(&rows, &ro_cards(24, 100));
    let lines: Vec<&str> = s.lines().collect();
    // line 0 = header (rail); line 1 = this row's card content.
    let content_row = lines[1];
    let theme = crate::theme::DerivedColors::default();
    assert!(
        content_row.contains(&bg_sgr(theme.surface_flash)),
        "active+flash row must carry the flash surface: {:?}",
        content_row
    );
    assert!(
        !content_row.contains(&bg_sgr(theme.surface_active)),
        "active tint must not win over flash: {:?}",
        content_row
    );
}

// ── 3-tint cards: every tab is a card, idle dim / agent mid / active bright ──

/// Classify each rendered line for a tint-map snapshot by which surface band
/// it carries, via the shared `surface_of` oracle (see "Surface-tint oracle"
/// near the top of this module). The labels are stable across theme changes.
/// Note: in Cards every emitted line is painted, so blank gaps carry the rail
/// band rather than being empty — they classify as "rail", not "gap".
fn tint_map(s: &str) -> String {
    tint_map_for(s, &crate::theme::DerivedColors::default())
}

/// Theme-parameterized tint map, so a light-theme render can be classified
/// against the colors it was actually painted with.
fn tint_map_for(s: &str, theme: &crate::theme::DerivedColors) -> String {
    s.lines()
        .map(|line| match surface_of_theme(line, theme) {
            Surface::Active => "active",
            Surface::Agent => "agent",
            Surface::Idle => "idle",
            Surface::Rail => "rail",
            Surface::Bare => {
                if line.is_empty() {
                    "gap"
                } else {
                    "bare"
                }
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn cards_tint_per_row_class() {
    // Every tab is a card; the surface tint encodes its class:
    //   focused (active) row → brightest (240),
    //   agent row (active status, not focused) → mid (238),
    //   idle/plain row → dimmest (236).
    let detail = pd("working", Status::Running);
    let rows = vec![
        tab(1, "idle", display(Status::Idle, 0, 0, None)),
        tab(2, "agent", display(Status::Running, 0, 1, Some(detail.clone()))),
        TabRow { active: true, ..tab(3, "focus", display(Status::Running, 0, 1, Some(detail))) },
    ];
    let s = render(&rows, &tight(&rows, ro_cards(30, 100)));
    // Cards header is 1 line (no rule); each card emits content then a
    // trailing gap row (rail_bg — the panel shows through). Classifying every
    // row by surface band pins the full hierarchy in one assertion: idle <
    // agent < active, with the panel base (rail) under the header and gaps.
    let expected = [
        "rail",   // line 0  header
        "idle",   // line 1  idle content
        "rail",   // line 2  idle gap
        "agent",  // line 3  agent content line 1
        "agent",  // line 4  agent detail
        "rail",   // line 5  agent gap
        "active", // line 6  focus content line 1
        "agent",  // line 7  focus detail — child steps down (ActiveChild), same as multi-pane
        "rail",   // line 8  focus gap
    ]
    .join("\n");
    assert_eq!(
        tint_map(&s),
        expected,
        "per-row surface bands must encode idle<agent<active hierarchy;\nrender:\n{s:?}"
    );
}

#[test]
fn cards_active_multi_pane_children_use_subordinate_tint() {
    // Active multi-pane tabs should not paint every child row as selected:
    // the parent header owns the active tint; child rows step down to the
    // normal agent tint so the hierarchy remains legible.
    let row = TabRow {
        active: true,
        ..tab(
            1,
            "team",
            display_multi(vec![
                pe(1, Kind::Codex, Status::Running, "codex"),
                pe(2, Kind::Test, Status::Running, "cargo test"),
            ]),
        )
    };
    let s = render(&[row], &ro_cards(30, 100));
    let lines: Vec<&str> = s.lines().collect();
    // line 0 = header/rail, line 1 = tab parent, lines 2-3 = child panes.
    assert_eq!(surface_of(lines[1]), Surface::Active, "parent row must carry active tint: {:?}", lines[1]);
    for line in &lines[2..=3] {
        assert_eq!(
            surface_of(line),
            Surface::Agent,
            "child row must carry subordinate agent tint, not the active card tint: {:?}",
            line
        );
    }
}

#[test]
fn cards_3tint_layout_snapshot() {
    // Golden tint-map for the canonical sidebar.dc.html "cards" session:
    // active running agent, pending agent, done agent, then two idle panes.
    // Every tab is a card; cards are adjacent (no gap rows); tints encode the class.
    let running = pd("building…", Status::Running);
    let pending = pd("", Status::Pending);
    let done = pd("", Status::Done);
    let rows = vec![
        TabRow { active: true, ..tab(1, "Claude", display(Status::Running, 0, 1, Some(running))) },
        tab(2, "api", display(Status::Pending, 0, 1, Some(pending))),
        tab(3, "worker", display(Status::Done, 1, 1, Some(done))),
        tab(4, "Pane #1", display(Status::Idle, 0, 0, None)),
        tab(5, "Pane #1", display(Status::Idle, 0, 0, None)),
    ];
    let s = render(&rows, &tight(&rows, ro_cards(24, 100)));
    // Cards is now a cohesive dark panel: the 1-line header (no rule) is
    // painted with rail_bg; each card emits its content lines then a
    // trailing gap row (rail_bg — the panel shows through between cards).
    // Per card:
    //   Claude (active, 2 content) → header "active" + child steps down to
    //          "agent" (ActiveChild — same subordination as multi-pane) + gap
    //   api    (agent, 1 content)  → pending+empty-msg → 1 content + 1 gap = "agent","rail"
    //   worker (agent, 1 content)  → 1 content + 1 gap = "agent","rail"
    //   Pane#1 (idle, 1 content)   → 1 content + 1 gap = "idle","rail"
    //   Pane#2 (idle, 1 content)   → 1 content + 1 gap = "idle","rail"
    let expected = "\
rail\n\
active\n\
agent\n\
rail\n\
agent\n\
rail\n\
agent\n\
rail\n\
idle\n\
rail\n\
idle\n\
rail";
    assert_eq!(tint_map(&s), expected, "3-tint card map drifted from the design:\n{:?}", s);
}

#[test]
fn cards_waiting_distinguishable_from_error_by_shape_and_code() {
    // THE KEY OUTCOME: status hues are ANSI-16 so the terminal renders them
    // in its own theme. ANSI has no orange/peach, so a waiting "needs you"
    // row and a red error row are both red-FAMILY — they're kept distinct by
    // SHAPE + CODE, not by hue. (Bold no longer distinguishes them: bold now
    // encodes *activity*, so every non-idle row — including error — is bold.)
    //   waiting → `\x1b[91m` (bright red) + ◆ glyph
    //   error   → `\x1b[31m` (red)        + ✗ glyph
    let pending = pd("", Status::Pending);
    let err = pd("boom", Status::Error);
    let rows = vec![
        tab(1, "pinky", display(Status::Pending, 0, 1, Some(pending))),
        tab(2, "infra", display(Status::Error, 0, 1, Some(err))),
    ];
    let s = render(&rows, &ro_cards(30, 100));
    let lines: Vec<&str> = s.lines().collect();
    // Cards header is 1 line; line 1 = waiting row, then its detail, then the
    // error row. Find the waiting first-line and the error first-line.
    let waiting_line = lines.iter().find(|l| l.contains("pinky")).expect("waiting row");
    let error_line = lines.iter().find(|l| l.contains("infra")).expect("error row");
    // Waiting: bright-red ANSI + ◆ glyph + bold.
    assert!(
        waiting_line.contains(Role::Attention.ansi()),
        "waiting row must use the ANSI-16 attention code (\\x1b[91m): {:?}",
        waiting_line
    );
    assert!(waiting_line.contains('◆'), "waiting row must use the ◆ glyph: {:?}", waiting_line);
    assert!(waiting_line.contains(BOLD), "waiting row must be bold: {:?}", waiting_line);
    // Error: red ANSI + ✗ glyph, NOT bold.
    assert!(
        error_line.contains(Role::Error.ansi()),
        "error row must use the ANSI-16 error code (\\x1b[31m): {:?}",
        error_line
    );
    assert!(error_line.contains('✗'), "error row must use the ✗ glyph: {:?}", error_line);
    // Error is also bold now (activity cue); shape + code still distinguish it
    // from the waiting row.
    assert!(error_line.contains(BOLD), "error row is bold (non-idle activity cue): {:?}", error_line);
    // The two ANSI codes are distinct.
    assert_ne!(
        Role::Attention.ansi(),
        Role::Error.ansi(),
        "attention (bright-red) and error (red) ANSI codes must differ"
    );
}

#[test]
fn header_shows_radar_and_urgent_count() {
    // Header reads " RADAR" with tab count. The old fused `·N!` urgent
    // marker (design rule 7) stays gone — the needs-you badge is a
    // separate, space-joined `{n}!` token (see `header_badge_*` below), not
    // a revival of the old format.
    let pending = pd("approve?", Status::Pending);
    let rows = vec![tab(1, "pinky", display(Status::Pending, 0, 1, Some(pending))), idle_row(2), idle_row(3)];
    let s = render(&rows, &ro(30, 0));
    let header = s.lines().next().unwrap();
    assert!(header.contains("RADAR"), "header must read RADAR: {:?}", header);
    assert!(!header.contains("AGENTS"), "header must not say AGENTS: {:?}", header);
    assert!(header.contains("·3"), "header must show total count ·3: {:?}", header);
    // The old fused ·N! urgent marker is removed per design; the space-joined
    // needs-you badge reads "·3 1!" here, not "·1!".
    assert!(!header.contains("·1!"), "old fused urgent marker must not appear: {:?}", header);
}

#[test]
fn header_no_urgent_marker_when_nothing_pending() {
    let rows: Vec<TabRow> = (1..=3).map(idle_row).collect();
    let s = render(&rows, &ro(30, 0));
    let header = s.lines().next().unwrap();
    assert!(header.contains("·3"), "header shows total: {:?}", header);
    assert!(!header.contains('!'), "no urgent marker when nothing pending: {:?}", header);
}

#[test]
fn header_badge_counts_pending_and_error_tabs_only() {
    // Done, Pending, Error, Running → census ·4, badge counts only the two
    // needs-you rows (Pending + Error) — Done and Running don't count.
    let rows = vec![
        tab(1, "a", display(Status::Done, 1, 1, None)),
        tab(2, "b", display(Status::Pending, 0, 1, None)),
        tab(3, "c", display(Status::Error, 0, 1, None)),
        tab(4, "d", display(Status::Running, 0, 1, None)),
    ];
    let s = render(&rows, &ro(30, 0));
    let header = strip_sgr(s.lines().next().unwrap());
    assert!(header.contains("·4 2!"), "right slot reads census + badge: {:?}", header);
}

#[test]
fn header_badge_absent_at_zero() {
    // All Running/Idle rows → no needs-you row at all, so no badge — just
    // the plain census.
    let rows = vec![tab(1, "a", display(Status::Running, 0, 1, None)), idle_row(2)];
    let s = render(&rows, &ro(30, 0));
    let header = strip_sgr(s.lines().next().unwrap());
    assert!(header.contains("·2"), "census still shows: {:?}", header);
    assert!(!header.contains('!'), "no badge at zero: {:?}", header);
}

#[test]
fn header_badge_survives_narrow_width_over_census() {
    // Width just fitting " RADAR" (6) + "2!" (2) = 8: the census (·2, width
    // 2) can't join the badge in that budget, so it's dropped entirely and
    // the bare badge stands alone — no leftover "·2 2!" truncation debris.
    let rows = vec![tab(1, "a", display(Status::Pending, 0, 1, None)), tab(2, "b", display(Status::Error, 0, 1, None))];
    let s = render(&rows, &tight(&rows, ro(8, 0)));
    let header = strip_sgr(s.lines().next().unwrap());
    assert!(header.contains("2!"), "badge survives the narrow width: {:?}", header);
    assert!(!header.contains('·'), "census is dropped to make room for the badge: {:?}", header);
}

#[test]
fn header_overflow_marker_survives_over_badge_when_combined_does_not_fit() {
    // The overflow marker always outranks the badge (doc comment on
    // `render_header`): when "{n}▲ {m}!" together don't fit but the marker
    // alone does, the badge is dropped and `{n}▲` survives — the mirror image
    // of `header_badge_survives_narrow_width_over_census`, which drops the
    // plain census (not the marker) to keep the badge.
    let rows = vec![tab(1, "a", display(Status::Pending, 0, 1, None))];
    // width 10: avail = 10 - len(" RADAR") = 4; combined "1▲ 1!" needs 5.
    let lines = render_header(&rows, &ro(10, 0), true, true, false);
    let header = strip_sgr(&lines[0].text);
    assert!(header.contains("1▲"), "overflow marker survives the clash: {:?}", header);
    assert!(!header.contains('!'), "badge is dropped when it can't share room with the marker: {:?}", header);
    assert!(UnicodeWidthStr::width(header.trim_end()) <= 10, "line must not exceed width: {:?}", header);
}

// ── Header heartbeat sweep ─────────────────────────────────────────────────

#[test]
fn heartbeat_marches_one_column_per_tick_while_working() {
    // A single Running row: the rule carries one ◆ that marches one column
    // per tick, wrapping at `width`.
    let rows = vec![tab(1, "a", display(Status::Running, 0, 1, None))];
    let s0 = render(&rows, &ro(10, 3));
    let s1 = render(&rows, &ro(10, 4));
    let rule0 = strip_sgr(s0.lines().nth(1).unwrap());
    let rule1 = strip_sgr(s1.lines().nth(1).unwrap());
    assert_eq!(rule0.chars().position(|c| c == '◆'), Some(3), "tick 3 puts the ◆ at col 3 (tick % width): {:?}", rule0);
    assert_eq!(rule1.chars().position(|c| c == '◆'), Some(4), "tick 4 puts the ◆ at col 4: {:?}", rule1);
    // Every other column is still the plain rule character.
    for (i, c) in rule0.chars().enumerate() {
        if i != 3 {
            assert_eq!(c, '═', "col {i} unaffected by the heartbeat: {:?}", rule0);
        }
    }
    // Wraps: tick == width lands back at column 0.
    let s_wrap = render(&rows, &ro(10, 10));
    let rule_wrap = strip_sgr(s_wrap.lines().nth(1).unwrap());
    assert_eq!(rule_wrap.chars().position(|c| c == '◆'), Some(0), "tick == width wraps back to col 0: {:?}", rule_wrap);
}

#[test]
fn heartbeat_stays_off_for_a_service_only_rail() {
    // A Running *service* holds the steady ■ and never arms the Fast cadence
    // — a sweep here would only teleport once per Slow fire, and motion
    // promises bounded work (docs/activity-model.md §1). The tab detail's
    // kind is the exact gate: the job-over-service tie-break guarantees the
    // detail is a job whenever any Running job exists.
    let server = PrimaryDetail { kind: Kind::Server, ..pd("npm run dev", Status::Running) };
    let rows = vec![tab(1, "dev", display(Status::Running, 0, 1, Some(server)))];
    let s = render(&rows, &ro(20, 3));
    let rule = strip_sgr(s.lines().nth(1).unwrap());
    assert!(!rule.contains('◆'), "no heartbeat for a service-only Running rail: {:?}", rule);
}

#[test]
fn heartbeat_absent_when_idle_and_in_cards() {
    // No Running row at all: the rule stays plain regardless of tick.
    let idle_rows = vec![idle_row(1)];
    let s = render(&idle_rows, &ro(10, 3));
    let rule = strip_sgr(s.lines().nth(1).unwrap());
    assert!(!rule.contains('◆'), "no heartbeat while idle: {:?}", rule);
    assert_eq!(rule, "═".repeat(10), "rule unchanged while idle: {:?}", rule);

    // A Running row IS present, but density is Cards — no `═` rule line
    // exists at all, so there's nowhere for the heartbeat to appear.
    let running_rows = vec![tab(1, "a", display(Status::Running, 0, 1, None))];
    let mut cards_opts = ro(10, 3);
    cards_opts.density = crate::config::Density::Cards;
    let s = render(&running_rows, &cards_opts);
    let stripped = strip_sgr(&s);
    assert!(!stripped.contains('◆'), "Cards has no rule to carry the heartbeat: {:?}", stripped);
    // Confirm the header is still just the one title line in Cards (no rule
    // line at all — see `header_lines`).
    assert!(stripped.lines().next().unwrap().trim_end().contains("RADAR"));
}

// ── Color additivity guard ────────────────────────────────────────────────

#[test]
fn color_is_purely_additive_over_a_fixed_layout() {
    let rows = vec![
        TabRow { active: true, ..tab(1, "agent", display(Status::Pending, 0, 1, None)) },
        tab(2, "idle", display(Status::Idle, 0, 0, None)),
    ];
    let out = render(&rows, &ro(30, 0));
    // Stripping all SGR leaves a clean character grid (no escape residue),
    // i.e. color sits *on top of* layout and never alters the cell content.
    let stripped = strip_sgr(&out);
    assert!(!stripped.contains('\x1b'), "no escape residue after strip: {stripped:?}");
    assert!(stripped.contains("agent"));
    assert!(stripped.contains("idle"));
    // Visible width per line is unchanged by color (color adds zero columns).
    for line in stripped.lines() {
        assert!(visible_width(line) <= 30, "line exceeds width: {line:?}");
    }
}

proptest! {
    /// Color additivity as a *property*, not a single layout: across arbitrary
    /// rows, widths, densities and glyph sets, every escape the renderer emits is
    /// a well-formed SGR (`\x1b[…m`), so stripping SGR leaves a grid with no
    /// escape residue at all and the same number of rows. This is the structural
    /// form of CONTEXT.md's "stripping SGR yields the exact same visible character
    /// grid" — it catches any non-SGR escape (a cursor move, an OSC) that some row
    /// shape might smuggle in, which the fixed-layout guard above cannot.
    #[test]
    fn color_additivity_leaves_no_escape_residue(
        rows in arb_rows(),
        width in 4usize..=120,
        height in 1usize..=60,
    ) {
        for (density, glyphs) in [
            (Density::Compact, GlyphSet::Plain),
            (Density::Comfortable, GlyphSet::Nerd),
            (Density::Cards, GlyphSet::Plain),
        ] {
            let out = render(&rows, &ro_full(width, height, density, glyphs));
            let stripped = strip_sgr(&out);
            prop_assert!(
                !stripped.contains('\x1b'),
                "non-SGR escape residue after strip (density {:?}, glyphs {:?}): {:?}",
                density, glyphs, stripped
            );
            // Stripping color removes no rows: the visible grid keeps its height.
            prop_assert_eq!(out.lines().count(), stripped.lines().count());
        }
    }
}

// ── Stage 3b: snapshot / proptest / overflow / color-glyph-axis tests ──────

// The vt100 `grid` oracle is shared with `reference_tests` — see
// `render::test_util`.
use super::test_util::grid;

/// A representative multi-state session used by several snapshot tests.
fn scenario_canonical() -> Vec<TabRow> {
    let running = pd("building\u{2026}", Status::Running);
    let pending = pd("", Status::Pending);
    let done = pd("", Status::Done);
    vec![
        TabRow { active: true, ..tab(1, "web", display(Status::Running, 0, 1, Some(running))) },
        tab(2, "api", display(Status::Pending, 0, 1, Some(pending))),
        tab(3, "worker", display(Status::Done, 1, 1, Some(done))),
        tab(4, "notes", display(Status::Idle, 0, 0, None)),
    ]
}

fn ro_full(width: usize, height: usize, density: crate::config::Density, glyphs: GlyphSet) -> RenderOpts {
    RenderOpts { height, density, glyphs, ..ro(width, 0) }
}

// ── Snapshot tests ──

#[test]
fn snapshot_canonical_cards_grid() {
    let rows = scenario_canonical();
    let opts = tight(&rows, ro_full(30, 100, crate::config::Density::Cards, GlyphSet::Plain));
    let raw = render(&rows, &opts);
    insta::assert_snapshot!("canonical_cards_grid", grid(&raw, 30));
}

#[test]
fn snapshot_trinity_lists_every_pane() {
    // The ICH-657 report: a tab holding an idle Claude Code (its title
    // borrowed by `roll_up`) and an idle zsh with no status.
    let panes =
        vec![pe(0, Kind::Claude, Status::Idle, "Claude Code"), PaneDisplay::untracked(2, "/Dati/AI/Claude/Trinity")];
    let rows = vec![tab(1, "work", display(Status::Idle, 0, 0, None)), tab(2, "Trinity", display_multi(panes))];
    let opts = tight(&rows, ro_full(30, 100, crate::config::Density::Cards, GlyphSet::Plain));
    insta::assert_snapshot!("trinity_all_panes_grid", grid(&render(&rows, &opts), 30));
}

// NOTE: the byte-exact raw-ANSI snapshot was retired. Its information is
// covered at higher signal by two siblings — `canonical_cards_grid` pins the
// visible text (vt100-rendered) and `canonical_tint_map` pins the per-row
// surface bands semantically — while foreground role colors are asserted by
// `render_glyph_role_colors_are_present` and the `*_role` tests. A raw escape
// dump churned on every spacing/color tweak and carried a self-rewriting
// `assertion_line:` header, so it cost diff noise without adding coverage.

#[test]
fn snapshot_canonical_tint_map() {
    let rows = scenario_canonical();
    let opts = tight(&rows, ro_full(30, 100, crate::config::Density::Cards, GlyphSet::Plain));
    let raw = render(&rows, &opts);
    insta::assert_snapshot!("canonical_tint_map", tint_map(&raw));
}

// ── Widened snapshot matrix ──
//
// The proptests prove these states never panic and never exceed width; the
// snapshots below pin *what they actually look like* as reviewable goldens.
// Each scenario picks the oracle that carries the most signal for what it
// exercises: `grid` for visible text/layout, `tint_map` for surface bands.

/// Narrow width: long names/messages clamp (the branch path is dropped
/// first, then names/messages ellipsize) while the painted band still fills
/// the full column. Uses deliberately long content so the clamp is visible.
#[test]
fn snapshot_cards_narrow_width_grid() {
    let detail = pd("refactoring the auth middleware", Status::Running);
    let rows =
        vec![TabRow { active: true, ..tab(1, "payments-service", display(Status::Running, 0, 1, Some(detail))) }];
    let opts = tight(&rows, ro_full(16, 100, crate::config::Density::Cards, GlyphSet::Plain));
    let raw = render(&rows, &opts);
    insta::assert_snapshot!("cards_narrow_width_grid", grid(&raw, 16));
}

/// Nerd glyph set: the visible status/identity marks swap to nerd-font
/// glyphs. `grid` captures the substituted glyphs in the rendered text.
#[test]
fn snapshot_cards_nerd_glyphs_grid() {
    let rows = scenario_canonical();
    let opts = tight(&rows, ro_full(30, 100, crate::config::Density::Cards, GlyphSet::Nerd));
    let raw = render(&rows, &opts);
    insta::assert_snapshot!("cards_nerd_glyphs_grid", grid(&raw, 30));
}

/// Height-constrained overflow: many idle tabs fold into a `+N idle ▾` strip
/// and the header gains the `▲` overflow marker, while an urgent (pending)
/// row is never folded. `grid` pins which rows survive and the strip copy.
#[test]
fn snapshot_overflow_fold_grid() {
    let mut rows: Vec<TabRow> = (1..=14).map(idle_row).collect();
    let urgent = pd("approve?", Status::Pending);
    rows.push(tab(15, "pinky", display(Status::Pending, 0, 1, Some(urgent))));
    let raw = render(&rows, &ro_full(30, 8, crate::config::Density::Compact, GlyphSet::Plain));
    insta::assert_snapshot!("overflow_fold_grid", grid(&raw, 30));
}

/// Multi-pane tab tree (active, three panes with distinct statuses):
/// `grid` pins the parent header + one child row per pane (running/pending/
/// done glyphs), and `tint_map` pins the hierarchy — the active parent over
/// subordinate (agent) child rows. (The `+N more` overflow path is covered by
/// `cards_active_more_line_uses_active_child_surface_not_card_tint`.)
#[test]
fn snapshot_cards_multi_pane() {
    let panes: Vec<PaneDisplay> = vec![
        pe(1, Kind::Claude, Status::Running, "building"),
        pe(2, Kind::Codex, Status::Pending, "approve?"),
        pe(3, Kind::Test, Status::Done, "cargo test"),
    ];
    let rows = vec![TabRow { active: true, ..tab(1, "team", display_multi(panes)) }];
    let opts = tight(&rows, ro_full(30, 100, crate::config::Density::Cards, GlyphSet::Plain));
    let raw = render(&rows, &opts);
    insta::assert_snapshot!("cards_multi_pane_grid", grid(&raw, 30));
    insta::assert_snapshot!("cards_multi_pane_tint", tint_map(&raw));
}

/// Two idle Claude Code panes in one tab, neither with any text: each line
/// borrows its pane title, as the peer tree does. Built through `roll_up` so
/// the title fallback is pinned end to end.
#[test]
fn snapshot_cards_two_idle_agents_show_their_titles() {
    let idle_claude = crate::observation::TrackedObservation {
        origin: crate::observation::ObservationOrigin::Program,
        status: Status::Idle,
        msg: String::new(),
        kind: Kind::Claude,
        last_change_tick: 0,
        ever_active: true,
        exit_code: None,
        pending_epoch_s: None,
        tasks: Default::default(),
    };
    let pane = |id, title: &str| crate::rollup::TerminalPane { title: title.into(), ..crate::test_fixtures::pane(id) };
    let panes = [pane(1, "Claude Code"), pane(2, "✳ Fix the rail")];
    let display = crate::rollup::roll_up(&panes, |_| Some(&idle_claude));
    let rows = vec![tab(1, "Trinity", display)];
    let opts = tight(&rows, ro_full(30, 100, crate::config::Density::Cards, GlyphSet::Plain));
    insta::assert_snapshot!("cards_two_idle_agents_grid", grid(&render(&rows, &opts), 30));
}

/// One background task, for the task-line fixtures.
fn bg_task(
    id: &str,
    label: &str,
    state: crate::task::TaskState,
    started: u64,
    ended: Option<u64>,
) -> crate::task::BgTask {
    crate::task::BgTask { id: id.into(), label: label.into(), state, started_epoch_s: started, ended_epoch_s: ended }
}

/// A running agent with background `items`: the agent line, then the task
/// lines.
fn agent_with_tasks(id: u32, kind: Kind, items: Vec<crate::task::BgTask>) -> PaneDisplay {
    let mut p = pe(id, kind, Status::Running, "fix the flaky e2e retries");
    if let PaneDisplay::Tracked { tasks, .. } = &mut p {
        *tasks = crate::task::BgTasks { items };
    }
    p
}

/// The overflowing fixture: four tasks against `MAX_TASK_LINES` = 3, so the
/// first run and the failure (ranked above the other run — news must not
/// hide) get lines and the third task onward folds into `┊ +2 more`.
/// Single-pane (`└`, blank continuation) and multi-pane (`├`, `│` carried
/// down column 1) both. The glyphs the fold hides are pinned by
/// [`three_task_agent`].
fn task_agent(id: u32, kind: Kind) -> PaneDisplay {
    use crate::task::TaskState;
    agent_with_tasks(
        id,
        kind,
        vec![
            bg_task("b1", "Run the full integration test suite", TaskState::Running, 60, None),
            bg_task("d1", "npm run dev", TaskState::Running, 70, None),
            bg_task("b2", "lint", TaskState::Failed, 100, Some(220)),
            bg_task("b3", "", TaskState::Ended, 100, Some(130)),
        ],
    )
}

/// Exactly `MAX_TASK_LINES` tasks, so nothing folds: the spinner for running
/// work, and a muted `·` for a task that ended with no reported outcome —
/// whose blank label falls back to "task".
fn three_task_agent(id: u32, kind: Kind) -> PaneDisplay {
    use crate::task::TaskState;
    agent_with_tasks(
        id,
        kind,
        vec![
            bg_task("b1", "Run the full integration test suite", TaskState::Running, 60, None),
            bg_task("d1", "npm run dev", TaskState::Running, 70, None),
            bg_task("b3", "", TaskState::Ended, 100, Some(130)),
        ],
    )
}

#[test]
fn snapshot_background_task_lines() {
    let single = vec![TabRow { active: true, ..tab(1, "zj-radar", display_multi(vec![task_agent(1, Kind::Claude)])) }];
    let opts = RenderOpts {
        now_epoch_s: 300,
        ..tight(&single, ro_full(32, 100, crate::config::Density::Compact, GlyphSet::Plain))
    };
    let raw = render(&single, &opts);
    insta::assert_snapshot!("background_task_lines_single_grid", grid(&raw, 32));

    let multi = vec![tab(
        2,
        "team",
        display_multi(vec![task_agent(1, Kind::Claude), pe(2, Kind::Test, Status::Done, "cargo test")]),
    )];
    let opts = RenderOpts {
        now_epoch_s: 300,
        ..tight(&multi, ro_full(32, 100, crate::config::Density::Compact, GlyphSet::Plain))
    };
    let raw = render(&multi, &opts);
    insta::assert_snapshot!("background_task_lines_multi_grid", grid(&raw, 32));

    let unfolded =
        vec![TabRow { active: true, ..tab(1, "zj-radar", display_multi(vec![three_task_agent(1, Kind::Claude)])) }];
    let opts = RenderOpts {
        now_epoch_s: 300,
        ..tight(&unfolded, ro_full(32, 100, crate::config::Density::Compact, GlyphSet::Plain))
    };
    let raw = render(&unfolded, &opts);
    insta::assert_snapshot!("background_task_lines_unfolded_grid", grid(&raw, 32));

    let crowded =
        vec![TabRow { active: true, ..tab(1, "zj-radar", display_multi(vec![crowded_agent(1, Kind::Claude)])) }];
    let opts = RenderOpts {
        now_epoch_s: 300,
        ..tight(&crowded, ro_full(32, 100, crate::config::Density::Compact, GlyphSet::Plain))
    };
    let raw = render(&crowded, &opts);
    insta::assert_snapshot!("background_task_lines_crowded_grid", grid(&raw, 32));
}

/// Two runs outrank a failure, but a fold still gives the failure a
/// line: one run, the failure, then `┊ +2 more`.
fn crowded_agent(id: u32, kind: Kind) -> PaneDisplay {
    use crate::task::TaskState;
    agent_with_tasks(
        id,
        kind,
        vec![
            bg_task("u1", "unit", TaskState::Running, 60, None),
            bg_task("e1", "e2e", TaskState::Running, 90, None),
            bg_task("l1", "lint", TaskState::Failed, 100, Some(220)),
            bg_task("d1", "npm run dev", TaskState::Running, 120, None),
        ],
    )
}

#[test]
fn folded_task_lines_never_hide_a_failure() {
    use crate::task::TaskState;
    let task_lines = |p: PaneDisplay| {
        let rows = vec![tab(1, "zj-radar", display_multi(vec![p]))];
        let raw = render(
            &rows,
            &RenderOpts {
                now_epoch_s: 300,
                ..tight(&rows, ro_full(32, 100, crate::config::Density::Compact, GlyphSet::Plain))
            },
        );
        raw.lines().filter(|l| strip_sgr(l).contains(TASK_GUIDE)).map(str::to_string).collect::<Vec<_>>()
    };
    let lines = task_lines(crowded_agent(1, Kind::Claude));
    let text: Vec<String> = lines.iter().map(|l| strip_sgr(l)).collect();
    assert_eq!(lines.len(), MAX_TASK_LINES, "{text:?}");
    assert!(text[0].contains("unit") && text[1].contains("lint") && text[2].contains("+2 more"), "{text:?}");
    assert!(!lines[2].contains(Role::Error.ansi()), "the one failure has its line: neutral count: {:?}", lines[2]);

    // A second failure past the fold turns the `+N more` count red.
    let lines = task_lines(agent_with_tasks(
        1,
        Kind::Claude,
        vec![
            bg_task("u1", "unit", TaskState::Running, 60, None),
            bg_task("e1", "e2e", TaskState::Running, 90, None),
            bg_task("l1", "lint", TaskState::Failed, 100, Some(220)),
            bg_task("l2", "typecheck", TaskState::Failed, 100, Some(200)),
        ],
    ));
    let text: Vec<String> = lines.iter().map(|l| strip_sgr(l)).collect();
    assert!(text[1].contains("lint") && text[2].contains("+2 more"), "{text:?}");
    assert!(
        lines[2].contains(&format!("{}+2 more", Role::Error.ansi())),
        "a folded failure colours the count red: {:?}",
        lines[2]
    );
}

/// Re-state a `task_agent` fixture: status and msg.
fn restate(mut p: PaneDisplay, st: Status, new_msg: &str) -> PaneDisplay {
    if let PaneDisplay::Tracked { status, msg, pending_epoch_s, .. } = &mut p {
        *status = st;
        *msg = new_msg.into();
        *pending_epoch_s = None;
    }
    p
}

#[test]
fn snapshot_background_task_lines_under_other_states() {
    // A turn that ended on a question with tests still running: the question
    // is the identity line, then the task lines (fixed spinner frame — a
    // Pending row gets no Fast ticks).
    let asked = restate(task_agent(1, Kind::Claude), Status::Pending, "Bump the version too?");
    let rows = vec![tab(1, "zj-radar", display_multi(vec![asked]))];
    let opts = RenderOpts {
        now_epoch_s: 300,
        ..tight(&rows, ro_full(32, 100, crate::config::Density::Compact, GlyphSet::Plain))
    };
    insta::assert_snapshot!("background_task_lines_pending_grid", grid(&render(&rows, &opts), 32));

    // A Done pane whose only content is its task summary still earns lines.
    let done = restate(task_agent(1, Kind::Claude), Status::Done, "");
    let rows = vec![tab(1, "zj-radar", display_multi(vec![done]))];
    let opts = RenderOpts {
        now_epoch_s: 300,
        ..tight(&rows, ro_full(32, 100, crate::config::Density::Compact, GlyphSet::Plain))
    };
    let text = strip_sgr(&render(&rows, &opts));
    assert!(text.contains(TASK_GUIDE), "{text}");

    // Nerd glyphs: the outcome glyphs swap sets.
    let rows = vec![tab(1, "zj-radar", display_multi(vec![task_agent(1, Kind::Claude)]))];
    let opts = RenderOpts {
        now_epoch_s: 300,
        ..tight(&rows, ro_full(32, 100, crate::config::Density::Compact, GlyphSet::Nerd))
    };
    insta::assert_snapshot!("background_task_lines_nerd_grid", grid(&render(&rows, &opts), 32));
}

#[test]
fn background_task_lines_fold_into_a_count_when_narrow_or_short() {
    let rows = vec![TabRow { active: true, ..tab(1, "zj-radar", display_multi(vec![task_agent(1, Kind::Claude)])) }];
    // Narrow: no task lines (the `+3` tag rides the identity, which the
    // width then clamps like any other tag).
    let narrow = render(
        &rows,
        &RenderOpts {
            now_epoch_s: 300,
            ..tight(&rows, ro_full(18, 100, crate::config::Density::Compact, GlyphSet::Plain))
        },
    );
    let text = strip_sgr(&narrow);
    assert!(!text.contains(TASK_GUIDE), "{text}");
    // Short: the planner takes the compact form before squeezing the card.
    let full_height = body_line_count(&rows, &ro_full(32, 100, crate::config::Density::Compact, GlyphSet::Plain));
    let short = render(
        &rows,
        &RenderOpts {
            now_epoch_s: 300,
            ..ro_full(32, full_height - 1, crate::config::Density::Compact, GlyphSet::Plain)
        },
    );
    let text = strip_sgr(&short);
    assert!(!text.contains(TASK_GUIDE), "{text}");
    // The count is running work + failures (2 + 1; the muted `·` ended task
    // is dropped), and the failure turns it red.
    assert!(text.contains("fix the flaky") && text.contains("+3"), "the agent line survives with the count: {text}");
    assert!(short.contains(&format!("{}+3", Role::Error.ansi())), "a failure colours the count red: {short:?}");
}

#[test]
fn task_lines_config_picks_lines_count_or_nothing() {
    use crate::config::TaskLines;
    let rows = vec![TabRow { active: true, ..tab(1, "zj-radar", display_multi(vec![task_agent(1, Kind::Claude)])) }];
    let render_with = |mode| {
        let opts = RenderOpts {
            now_epoch_s: 300,
            task_lines: mode,
            ..ro_full(32, 100, crate::config::Density::Compact, GlyphSet::Plain)
        };
        strip_sgr(&render(&rows, &opts))
    };

    let lines = render_with(TaskLines::Lines);
    assert!(lines.contains(TASK_GUIDE), "default draws task lines:\n{lines}");

    // Count: the compact form on a tall, wide rail — no lines, the `+N` tag.
    let count = render_with(TaskLines::Count);
    assert!(!count.contains(TASK_GUIDE), "count draws no task lines:\n{count}");
    assert!(count.contains("fix the flaky") && count.contains("+3"), "count keeps the tag:\n{count}");

    // Off: neither lines nor tag; the agent row itself stays.
    let off = render_with(TaskLines::Off);
    assert!(!off.contains(TASK_GUIDE) && !off.contains("+3"), "off hides tasks entirely:\n{off}");
    assert!(off.contains("fix the flaky"), "off keeps the agent row:\n{off}");

    // Off: a Done pane whose only content was its task summary goes silent,
    // like any other idle-content single pane.
    let done = restate(task_agent(1, Kind::Claude), Status::Done, "");
    let rows = vec![tab(1, "zj-radar", display_multi(vec![done]))];
    let opts =
        RenderOpts { task_lines: TaskLines::Off, ..ro_full(32, 100, crate::config::Density::Compact, GlyphSet::Plain) };
    assert!(!strip_sgr(&render(&rows, &opts)).contains(TASK_GUIDE));
}

#[test]
fn compact_task_count_is_neutral_without_failures_and_absent_when_all_settled() {
    use crate::task::TaskState;
    let compact_line = |items| {
        let rows = vec![tab(1, "zj-radar", display_multi(vec![agent_with_tasks(1, Kind::Claude, items)]))];
        let raw = render(
            &rows,
            &RenderOpts {
                now_epoch_s: 300,
                ..tight(&rows, ro_full(18, 100, crate::config::Density::Compact, GlyphSet::Plain))
            },
        );
        raw.lines().find(|l| strip_sgr(l).contains("fix")).expect("agent line").to_string()
    };
    let running = compact_line(vec![
        bg_task("b1", "tests", TaskState::Running, 60, None),
        bg_task("b2", "lint", TaskState::Completed, 100, Some(220)),
    ]);
    assert!(strip_sgr(&running).contains("+1"), "only the running task counts: {running:?}");
    assert!(!running.contains(Role::Error.ansi()), "no failure: neutral count: {running:?}");

    let settled = compact_line(vec![
        bg_task("b2", "lint", TaskState::Completed, 100, Some(220)),
        bg_task("b3", "", TaskState::Ended, 100, Some(130)),
    ]);
    assert!(!strip_sgr(&settled).contains('+'), "nothing live or failed: no tag: {settled:?}");
}

#[test]
fn task_lines_click_through_to_the_agent_pane() {
    let rows = vec![tab(1, "zj-radar", display_multi(vec![task_agent(7, Kind::Claude)]))];
    let opts = RenderOpts {
        now_epoch_s: 300,
        ..tight(&rows, ro_full(32, 100, crate::config::Density::Compact, GlyphSet::Plain))
    };
    let rail = render_rail(&rows, &opts);
    let task_line_targets: Vec<_> = rail
        .ansi
        .lines()
        .zip(&rail.targets)
        .filter(|(l, _)| strip_sgr(l).contains(TASK_GUIDE))
        .map(|(_, t)| t.as_ref().and_then(|t| t.pane_id))
        .collect();
    assert_eq!(task_line_targets, vec![Some(7), Some(7), Some(7)], "2 tasks + `+N more`, all on the agent pane");
}

/// Light terminal theme: the visible text is theme-independent (so `grid`
/// matches the dark canonical layout), but the surface ladder derives
/// different colors. The tint map — computed against the *light* theme it was
/// painted with — must still order idle < agent < active just like dark.
#[test]
fn snapshot_cards_light_theme() {
    let light = crate::theme::DerivedColors::from_bg_fg((250, 250, 250), (40, 40, 40));
    let rows = scenario_canonical();
    let opts = RenderOpts { theme: light.clone(), ..ro_full(30, 100, crate::config::Density::Cards, GlyphSet::Plain) };
    let opts = tight(&rows, opts);
    let raw = render(&rows, &opts);
    insta::assert_snapshot!("cards_light_theme_grid", grid(&raw, 30));
    insta::assert_snapshot!("cards_light_theme_tint", tint_map_for(&raw, &light));
}

// ── Theme hues ──

/// A truecolor Zellij theme with one distinct color per hue-bearing field.
fn truecolor_palette() -> crate::theme::ThemePalette {
    use crate::theme::ThemeColor::Rgb;
    crate::theme::ThemePalette {
        text_base: Rgb((200, 200, 200)),
        text_background: Rgb((20, 20, 20)),
        text_emphasis_0: Rgb((250, 150, 50)),
        success_emphasis_3: Rgb((180, 120, 240)),
        error_base: Rgb((240, 80, 90)),
        error_emphasis_0: Rgb((230, 200, 60)),
        success_base: Rgb((90, 210, 120)),
    }
}

/// The canonical scenario plus an Error tab, so every status role shows.
fn scenario_every_role() -> Vec<TabRow> {
    let mut rows = scenario_canonical();
    rows.push(tab(5, "infra", display(Status::Error, 0, 1, Some(pd("", Status::Error)))));
    rows
}

/// Per-row foreground runs through a real vt100 grid: each maximal run of
/// cells sharing one foreground color, as `color "text"`, blank runs dropped.
/// Pins which color each token takes, which `grid` cannot see.
fn fg_map(raw: &str, width: u16) -> String {
    let screen = super::test_util::screen(raw, width);
    let name = |c: vt100::Color| match c {
        vt100::Color::Default => "default".to_string(),
        vt100::Color::Idx(n) => format!("idx({n})"),
        vt100::Color::Rgb(r, g, b) => format!("rgb({r},{g},{b})"),
    };
    let (rows, _) = screen.size();
    let lines: Vec<String> = (0..rows)
        .map(|r| {
            let mut runs: Vec<(vt100::Color, String)> = Vec::new();
            for cell in (0..width).filter_map(|c| screen.cell(r, c)) {
                match runs.last_mut() {
                    Some((fg, text)) if *fg == cell.fgcolor() => text.push_str(&cell.contents()),
                    _ => runs.push((cell.fgcolor(), cell.contents())),
                }
            }
            runs.into_iter()
                .filter(|(_, t)| !t.trim().is_empty())
                .map(|(fg, t)| format!("{} {:?}", name(fg), t.trim_end()))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    let end = lines.iter().rposition(|l| !l.is_empty()).map_or(0, |i| i + 1);
    lines[..end].join("\n")
}

#[test]
fn theme_hues_color_the_glyphs_without_moving_lines_targets_or_hotspots() {
    use crate::theme::{ThemeColor, ThemePalette};
    use vt100::Color::{Idx, Rgb};
    let rows = scenario_every_role();
    let opts = tight(&rows, ro(30, 0));
    let base = render_rail(&rows, &opts);
    let indexed = ThemePalette {
        text_base: ThemeColor::Indexed(7),
        text_background: ThemeColor::Indexed(0),
        text_emphasis_0: ThemeColor::Indexed(208),
        success_emphasis_3: ThemeColor::Indexed(5),
        error_base: ThemeColor::Indexed(1),
        error_emphasis_0: ThemeColor::Indexed(3),
        success_base: ThemeColor::Indexed(2),
    };
    // (palette, [accent, working, attention, success, error]) as vt100 sees them.
    let cases = [
        (
            truecolor_palette(),
            [Rgb(180, 120, 240), Rgb(230, 200, 60), Rgb(250, 150, 50), Rgb(90, 210, 120), Rgb(240, 80, 90)],
        ),
        (indexed, [Idx(5), Idx(3), Idx(208), Idx(2), Idx(1)]),
    ];
    for (palette, [accent, working, attention, success, error]) in cases {
        let rail = render_rail(&rows, &RenderOpts { hues: Rc::new(palette.hues()), ..opts.clone() });
        assert_eq!(rail.line_count(), base.line_count());
        assert_eq!(rail.targets, base.targets, "{palette:?}");
        assert_eq!(rail.hotspots, base.hotspots, "{palette:?}");
        assert_eq!(grid(&rail.ansi, 30), grid(&base.ansi, 30), "the hues never move a cell");

        let screen = super::test_util::screen(&rail.ansi, 30);
        let row_of = |label: &str| {
            let lines: Vec<&str> = rail.ansi.lines().collect();
            lines.iter().position(|l| strip_sgr(l).contains(label)).unwrap_or_else(|| panic!("no {label} row")) as u16
        };
        let fg = |row: u16, col: u16| screen.cell(row, col).expect("cell").fgcolor();
        let web = row_of("1 web");
        assert_eq!(fg(web, 0), accent, "active spine");
        assert_eq!(fg(web, 1), working, "running glyph");
        let api = row_of("2 api");
        assert_eq!(fg(api, 1), attention, "pending glyph");
        let (hotspot_col, _) = rail.hotspots[api as usize].clone().expect("pending header carries the ✓ hotspot");
        assert_eq!(fg(api, hotspot_col as u16), attention, "✓ hotspot glyph");
        assert_eq!(fg(row_of("3 worker"), 1), success, "done glyph");
        assert_eq!(fg(row_of("5 infra"), 1), error, "error glyph");
    }
}

#[test]
fn snapshot_theme_truecolor_hues() {
    let rows = scenario_every_role();
    let opts = RenderOpts { hues: Rc::new(truecolor_palette().hues()), ..tight(&rows, ro(30, 0)) };
    insta::assert_snapshot!("theme_truecolor_hues_fg_map", fg_map(&render(&rows, &opts), 30));
}

// ── Overflow tests ──

#[test]
fn renders_at_extreme_small_width_without_panic_or_overflow() {
    let rows = scenario_canonical();
    let s = render(&rows, &ro_full(8, 100, crate::config::Density::Cards, GlyphSet::Plain));
    for line in s.lines() {
        assert!(visible_width(line) <= 8, "line exceeds width 8: {:?}", line);
    }
}

#[test]
fn renders_at_extreme_small_height_clamps_lines() {
    let rows = scenario_canonical();
    let s = render(&rows, &ro_full(30, 3, crate::config::Density::Cards, GlyphSet::Plain));
    assert!(s.lines().count() <= 3, "exceeded height budget: {}", s.lines().count());
}

#[test]
fn renders_many_tabs_high_counts_at_narrow_width_no_overflow() {
    // 15 tabs: 5 idle (folded) + 10 pending (urgent marker " ·10!" = 5 cols).
    // At width=8, height=6 overflow mode: count+urgent combined can exceed width.
    // The renderer must clamp the assembled header line to width.
    let mut rows: Vec<TabRow> =
        (1u32..=5).map(|n| tab(n, format!("t{}", n), display(Status::Idle, 0, 0, None))).collect();
    for n in 6u32..=15 {
        let d = pd("", Status::Pending);
        rows.push(tab(n, format!("t{}", n), display(Status::Pending, 0, 1, Some(d))));
    }
    let s = render(&rows, &ro_full(8, 6, crate::config::Density::Cards, GlyphSet::Plain));
    for line in s.lines() {
        assert!(
            visible_width(line) <= 8,
            "line exceeds width 8 at narrow render: {:?} (visible {})",
            line,
            visible_width(line)
        );
    }
}

// ── Color/glyph axis tests ──

#[test]
fn truecolor_mode_emits_24bit_sgr() {
    let rows = scenario_canonical();
    let s = render(&rows, &ro_full(30, 100, crate::config::Density::Cards, GlyphSet::Plain));
    assert!(is_painted(&s), "expected 24-bit background SGR");
}

#[test]
fn both_glyph_sets_keep_columns_within_width() {
    for glyphs in [GlyphSet::Plain, GlyphSet::Nerd] {
        let rows = scenario_canonical();
        let width = 30u16;
        let raw = render(&rows, &ro_full(width as usize, 100, crate::config::Density::Cards, glyphs));
        let g = grid(&raw, width);
        for line in g.lines() {
            assert!(visible_width(line) <= width as usize, "glyphs={:?} line wider than {}: {:?}", glyphs, width, line);
        }
    }
}

#[test]
fn wide_and_combining_chars_do_not_break_alignment() {
    let detail = pd("测试 \u{1f680} e\u{0301}", Status::Running);
    let rows = vec![TabRow {
        active: true,
        ..tab(1, "测试caf\u{00e9}\u{1f680}", display(Status::Running, 0, 1, Some(detail)))
    }];
    let width = 24u16;
    let raw = render(&rows, &ro_full(width as usize, 100, crate::config::Density::Cards, GlyphSet::Plain));
    for line in grid(&raw, width).lines() {
        assert!(visible_width(line) <= width as usize, "alignment broke: {:?}", line);
    }
}

// ── Bottom region tests (spec §9 budget table) ──

#[test]
fn footer_pins_to_the_floor_with_exact_height() {
    let rows = vec![idle_row(1)];
    let opts = RenderOpts { height: 20, ..ro(24, 0) };
    let s = render(&rows, &opts);
    let lines: Vec<&str> = s.lines().collect();
    assert_eq!(lines.len(), 20, "exact-height invariant: {:?}", s);
    let rule = strip_sgr(lines[17]);
    let tally = strip_sgr(lines[18]);
    let hint = strip_sgr(lines[19]);
    assert!(!rule.is_empty() && rule.chars().all(|c| c == '─'), "line -3 is the footer rule: {:?}", rule);
    assert!(tally.contains("working"), "line -2 is the tally: {:?}", tally);
    assert!(hint.contains("alt-[n] jump"), "line -1 is the hint: {:?}", hint);
}

#[test]
fn budget_table_boundaries() {
    let rows = vec![idle_row(1)];
    let content_height = tight(&rows, ro(24, 0)).height; // header(2) + 1 content row = 3
    for leftover in 0..=8usize {
        let opts = RenderOpts { height: content_height + leftover, ..ro(24, 0) };
        let s = render(&rows, &opts);
        let lines: Vec<&str> = s.lines().collect();
        let bottom = &lines[content_height.min(lines.len())..];
        match leftover {
            0 | 1 => assert!(bottom.is_empty(), "leftover {leftover}: nothing renders: {:?}", bottom),
            2 => assert_eq!(bottom.len(), 2, "leftover 2: rule + tally: {:?}", bottom),
            3 => assert_eq!(bottom.len(), 3, "leftover 3: rule + tally + hint: {:?}", bottom),
            n => {
                // every leftover ≥ 4 shares one shape: (n - 3) filler
                // lines + the 3-line footer.
                assert_eq!(bottom.len(), n, "leftover {n}: filler + footer fills exactly: {:?}", bottom);
                assert!(
                    bottom[..n - 3].iter().all(|l| l.is_empty()),
                    "leftover {n}: leading lines are blank filler: {:?}",
                    bottom
                );
                assert!(!bottom[n - 3].is_empty(), "leftover {n}: footer rule follows the filler: {:?}", bottom);
            }
        }
    }
}

#[test]
fn tally_counts_running_and_needs_you_not_done() {
    let rows = vec![
        tab(1, "a", display(Status::Running, 0, 1, None)),
        tab(2, "b", display(Status::Done, 1, 1, None)),
        tab(3, "c", display(Status::Error, 0, 1, None)),
    ];
    let content_height = tight(&rows, ro(30, 0)).height;
    let opts = RenderOpts { height: content_height + 3, ..ro(30, 0) };
    let s = render(&rows, &opts);
    let lines: Vec<&str> = s.lines().collect();
    let tally = strip_sgr(lines[lines.len() - 2]);
    // Done never counts toward either tally: 1 Running + 1 Error (need-you)
    // only.
    assert_eq!(tally.trim(), "1 working · 1 need you");
}

#[test]
fn tally_renders_zero_working_and_is_spinner_free() {
    let rows = vec![idle_row(1)];
    let content_height = tight(&rows, ro(24, 0)).height;
    let opts = RenderOpts { height: content_height + 3, ..ro(24, 0) };
    let s = render(&rows, &opts);
    let lines: Vec<&str> = s.lines().collect();
    let tally = strip_sgr(lines[lines.len() - 2]);
    // A zero need-you count is noise, not signal — the segment vanishes
    // entirely rather than reporting "0 need you". And the tally never spins
    // at any count: the count is the information; motion for "running"
    // belongs to the row glyphs and the header heartbeat.
    assert_eq!(tally.trim(), "0 working");
    assert!(!tally.contains('⠋'), "tally is spinner-free: {:?}", tally);
}

// ── Footer and heartbeat with peers (ICH-693) ───────────────────────────────

/// One local Running tab (`work`, the current session) between two peers:
/// `alpha` with two agents at work, `zeta` with one pane waiting on the user.
fn local_job_and_peers() -> (Vec<TabRow>, Vec<BadgeEntry>) {
    let rows = vec![tab(1, "local", display(Status::Running, 0, 1, Some(pd("localjob", Status::Running))))];
    let badge = vec![
        badge_entry("alpha", false, 2, 0, None, false),
        badge_entry("work", true, 1, 0, None, false),
        badge_entry("zeta", false, 0, 1, None, false),
    ];
    (rows, badge)
}

/// The footer's tally line, with room for the footer under the content.
fn tally_line(rows: &[TabRow], opts: RenderOpts) -> String {
    header_and_tally(rows, opts).1
}

#[test]
fn footer_adds_the_peers_working_and_waiting_counts() {
    let (rows, badge) = local_job_and_peers();
    let opts = RenderOpts { badge, session_tree: true, ..ro(32, 0) };
    // One total: the local tab plus each peer's session row, the current
    // session's own row skipped (its tabs are the local rows).
    assert_eq!(tally_line(&rows, opts), "3 working · 1 need you");
}

#[test]
fn footer_counts_a_folded_peer_like_an_expanded_one() {
    let (rows, _) = local_job_and_peers();
    let expanded = peer_with_tree("zeta", 1, 2);
    let folded = BadgeEntry { collapsed: true, tabs: vec![], ..expanded.clone() };
    for (peer, how) in [(expanded, "expanded"), (folded, "folded")] {
        let badge = vec![badge_entry("work", true, 1, 0, None, false), peer];
        let opts = RenderOpts { badge, session_tree: true, ..ro(32, 0) };
        assert_eq!(tally_line(&rows, opts), "3 working", "{how}");
    }
}

#[test]
fn footer_keeps_to_the_local_tabs_without_the_session_tree() {
    let (rows, badge) = local_job_and_peers();
    let opts = RenderOpts { badge, session_tree: false, ..ro(32, 0) };
    assert_eq!(tally_line(&rows, opts), "1 working");
}

#[test]
fn footer_with_peers_truncates_on_a_narrow_rail() {
    let (rows, badge) = local_job_and_peers();
    let opts = RenderOpts { badge, session_tree: true, ..ro(12, 0) };
    let tally = tally_line(&rows, opts);
    assert!(tally.starts_with("3 working"), "{tally:?}");
    assert!(UnicodeWidthStr::width(tally.as_str()) <= 12, "{tally:?}");
}

/// One frame's header and footer tally lines, with room for the footer.
fn header_and_tally(rows: &[TabRow], opts: RenderOpts) -> (String, String) {
    let opts = RenderOpts { height: tight(rows, opts.clone()).height + 3, ..opts };
    let s = render(rows, &opts);
    let lines: Vec<&str> = s.lines().collect();
    if lines.is_empty() {
        // No tab and no peer tree: no rail, so neither line exists.
        return (String::new(), String::new());
    }
    (strip_sgr(lines[0]).trim().to_string(), strip_sgr(lines[lines.len() - 2]).trim().to_string())
}

#[test]
fn header_badge_adds_the_peers_waiting_count() {
    let (rows, badge) = local_job_and_peers();
    let opts = RenderOpts { badge, session_tree: true, ..ro(32, 0) };
    let (header, tally) = header_and_tally(&rows, opts);
    assert!(header.ends_with("·1 1!"), "the local census, the footer's need-you total: {header:?}");
    assert_eq!(tally, "3 working · 1 need you");
}

#[test]
fn header_badge_keeps_to_the_local_tabs_without_the_session_tree() {
    let (rows, badge) = local_job_and_peers();
    let opts = RenderOpts { badge, session_tree: false, ..ro(32, 0) };
    let (header, _) = header_and_tally(&rows, opts);
    assert!(header.ends_with("·1"), "{header:?}");
    assert!(!header.contains('!'), "{header:?}");
}

#[test]
fn header_badge_and_footer_tally_agree() {
    let need_you = |header: &str, tally: &str| {
        let n = header.split_whitespace().last().and_then(|t| t.strip_suffix('!')).map_or(0, |n| n.parse().unwrap());
        let m = tally.split(" · ").nth(1).map_or(0, |t| t.trim_end_matches(" need you").parse().unwrap());
        (n, m)
    };
    let (job_rows, job_badge) = local_job_and_peers();
    let pending = tab(1, "local", display(Status::Pending, 0, 1, Some(pd("approve?", Status::Pending))));
    let folded = BadgeEntry { collapsed: true, ..badge_entry("zeta", false, 0, 2, None, false) };
    let cases: Vec<(&str, Vec<TabRow>, Vec<BadgeEntry>, usize)> = vec![
        ("an expanded peer waits", job_rows, job_badge, 1),
        ("a folded peer waits", vec![idle_row(1)], vec![badge_entry("work", true, 0, 0, None, false), folded], 2),
        (
            // The current session's own row counts the local tabs again: left out.
            "the current session waits",
            vec![pending],
            vec![badge_entry("work", true, 0, 5, None, false), badge_entry("zeta", false, 0, 1, None, false)],
            2,
        ),
        (
            "no local tab",
            vec![],
            vec![badge_entry("work", true, 0, 0, None, false), badge_entry("zeta", false, 0, 1, None, false)],
            1,
        ),
    ];
    for (case, rows, badge, want) in cases {
        for session_tree in [true, false] {
            let opts = RenderOpts { badge: badge.clone(), session_tree, ..ro(32, 0) };
            let (header, tally) = header_and_tally(&rows, opts);
            let (n, m) = need_you(&header, &tally);
            assert_eq!(n, m, "{case}, session_tree {session_tree}: {header:?} vs {tally:?}");
            if session_tree {
                assert_eq!(n, want, "{case}: {header:?}");
            }
        }
    }
}

/// An idle local tab and the peer `zeta` with one agent at work, folded:
/// nothing on the rail but the heartbeat can show that work.
fn idle_rail_with_peer(animating: bool) -> (Vec<TabRow>, Vec<BadgeEntry>) {
    let zeta = BadgeEntry { collapsed: true, animating, ..badge_entry("zeta", false, 1, 0, None, false) };
    (vec![idle_row(1)], vec![badge_entry("work", true, 0, 0, None, false), zeta])
}

#[test]
fn a_peer_agent_at_work_beats_the_header_alone() {
    let (rows, badge) = idle_rail_with_peer(true);
    let rail = render_rail(&rows, &RenderOpts { badge, session_tree: true, ..ro(10, 3) });
    let rule = strip_sgr(rail.ansi.lines().nth(1).unwrap());
    assert_eq!(rule.chars().position(|c| c == '◆'), Some(3), "{rule:?}");
    // The rule carries its own peer mark: the runtime ticks for it once a
    // second, never at a spinner's frame rate.
    assert_eq!(rail.peer_spin(), PeerSpin::Beat);
}

#[test]
fn no_peer_heartbeat_for_steady_work_without_the_tree_or_in_cards() {
    let still = |rows: &[TabRow], opts: RenderOpts, why: &str| {
        let rail = render_rail(rows, &opts);
        assert!(!rail.ansi.contains('◆'), "{why}: {}", rail.ansi);
        assert_eq!(rail.peer_spin(), PeerSpin::Still, "{why}");
    };
    // A service, a remote session or a shell command: running, not animating.
    let (rows, badge) = idle_rail_with_peer(false);
    still(&rows, RenderOpts { badge, session_tree: true, ..ro(10, 3) }, "a peer's steady work");
    let (rows, badge) = idle_rail_with_peer(true);
    still(&rows, RenderOpts { badge: badge.clone(), session_tree: false, ..ro(10, 3) }, "`session_tree` off");
    still(&rows, RenderOpts { badge, session_tree: true, ..ro_cards(10, 20) }, "cards: no rule to beat");
}

#[test]
fn snapshot_peers_at_work_beat_the_header_and_fill_the_footer() {
    // The issue's frame: the current session idle, two folded peers each
    // with an agent at work.
    let peer =
        |name: &str| BadgeEntry { collapsed: true, animating: true, ..badge_entry(name, false, 1, 0, None, false) };
    let badge = vec![badge_entry("zqa", true, 0, 0, None, false), peer("zqb"), peer("zqc")];
    let rows = vec![idle_row(1)];
    let opts = RenderOpts { badge, session_tree: true, ..ro(32, 5) };
    let opts = RenderOpts { height: tight(&rows, opts.clone()).height + 3, ..opts };
    let text = super::test_util::grid(&render_rail(&rows, &opts).ansi, 32);
    insta::assert_snapshot!("peers_at_work_beat_the_header_and_fill_the_footer_grid", text);
}

#[test]
fn cards_never_lose_budget_to_the_bottom_region() {
    // Many URGENT (never idle-foldable) rows, tight height → the overflow
    // compressor packs the plan to fill body_budget exactly, leaving no
    // headroom for the bottom region (leftover 0). The plan renders exactly
    // as if the bottom region did not exist — no footer squeezed in over
    // dropped rows.
    let rows: Vec<TabRow> = (1..=20).map(|n| tab(n, format!("t{}", n), display(Status::Pending, 0, 1, None))).collect();
    let opts = ro_cards(24, 10);
    let leftover = opts.height.saturating_sub(body_line_count(&rows, &opts));
    assert!(leftover <= 1, "sanity: this scenario must leave no headroom: {leftover}");
    assert!(render_bottom(&rows, leftover, &opts).is_empty());

    let rail = render_rail(&rows, &opts);
    assert_eq!(rail.line_count(), 10, "the overflow plan alone fills the pane");
    assert!(
        !rail.ansi.contains("alt-[n] jump"),
        "no footer should be squeezed in when there's no room: {:?}",
        rail.ansi
    );
}

// ── Property-based tests ──

use proptest::prelude::*;

prop_compose! {
    // Draw from the `statuses!` table so a new variant is exercised by every
    // property test using `arb_status` automatically — no ladder to update.
    fn arb_status()(s in proptest::sample::select(Status::ALL.to_vec())) -> Status {
        s
    }
}

prop_compose! {
    // Drawn from `Kind::ALL` like `arb_status` above — a hand ladder here
    // silently skipped `Kind::Opencode` when producer #3 landed.
    fn arb_kind()(k in proptest::sample::select(Kind::ALL.to_vec())) -> Kind {
        k
    }
}

prop_compose! {
    /// Arbitrary background tasks: every state, ASCII / long / CJK labels,
    /// blank labels — so task lines, `+N more`, and the compact `+N` tag all
    /// ride every width/lockstep proptest that draws panes.
    fn arb_bg_tasks()(
        items in proptest::collection::vec((
            proptest::sample::select(crate::task::TaskState::ALL.to_vec()),
            prop_oneof![
                Just(String::new()),
                "[a-z ]{1,40}",
                Just("端到端测试套件运行".to_string()),
            ],
            0u64..5000,
        ), 0..6),
    ) -> crate::task::BgTasks {
        let items = items.into_iter().enumerate().map(|(i, (state, label, age))| crate::task::BgTask {
            id: format!("t{i}"),
            label,
            state,
            started_epoch_s: 0,
            ended_epoch_s: state.is_ended().then_some(age),
        }).collect();
        crate::task::BgTasks { items }
    }
}

prop_compose! {
    /// An arbitrary pane: ~15% untracked, else a tracked pane with an
    /// arbitrary Kind/Status, and a short / long / CJK message so truncation,
    /// wide-glyph width, and the narrow-width plain fallback all get hit.
    fn arb_pane()(
        id in 1u32..100,
        kind in arb_kind(),
        status in arb_status(),
        untracked in 0u8..100,
        msg_pick in 0u8..3,
        bg in arb_bg_tasks(),
    ) -> PaneDisplay {
        if untracked < 15 {
            PaneDisplay::untracked(id, "term")
        } else {
            let msg = match msg_pick {
                0 => "ok",
                1 => "running a fairly long migration command across the cluster now",
                _ => "日本語のメッセージ表示テスト中です", // CJK wide glyphs
            };
            PaneDisplay::Tracked {
                pane_id: id,
                kind,
                status,
                msg: msg.to_string(),
                since_tick: 0,
                outcome: None,
                pending_epoch_s: None,
                origin: crate::observation::ObservationOrigin::Program,
                tasks: bg,
            }
        }
    }
}

prop_compose! {
    fn arb_row()(
        status in arb_status(),
        // Post-sanitize tab names can still carry wide/CJK glyphs — fuzz them
        // so name truncation and the lockstep width math see width-2 chars.
        name in prop_oneof![
            "[a-zA-Z0-9_-]{0,20}",
            Just("日本語のタブ名".to_string()),
        ],
        active in any::<bool>(),
        total in 0usize..4,
        panes in proptest::collection::vec(arb_pane(), 0..=8),
    ) -> TabRow {
        // A tab with panes renders one line per pane (tracked or not, ICH-657)
        // up to `+N more`; a tab with none keeps the bare header shape, with
        // or without a roll-up detail.
        let display = if !panes.is_empty() {
            display_multi(panes)
        } else {
            let detail = if total > 0 {
                Some(pd("m", status))
            } else {
                None
            };
            display(status, 0, total, detail)
        };
        TabRow { active, ..tab(1, name, display) }
    }
}

pub fn arb_rows() -> impl Strategy<Value = Vec<TabRow>> {
    proptest::collection::vec(arb_row(), 0..8).prop_map(|rows| {
        rows.into_iter()
            .enumerate()
            .map(|(i, mut r)| {
                r.number = (i as u32) + 1;
                r
            })
            .collect()
    })
}

proptest! {
    #[test]
    fn render_respects_width_height_and_never_panics(
        rows in arb_rows(),
        width in 4usize..120,
        height in 1usize..60,
    ) {
        let opts = ro_full(width, height, crate::config::Density::Cards, GlyphSet::Plain);
        let s = render(&rows, &opts);
        prop_assert!(
            s.lines().count() <= height,
            "lines {} > height {}",
            s.lines().count(),
            height
        );
        for line in s.lines() {
            prop_assert!(
                visible_width(line) <= width,
                "line width {} > {}: {:?}",
                visible_width(line),
                width,
                line
            );
        }
    }
}

proptest! {
    /// Multi-pane + narrow-width fuzz: with rows carrying arbitrary panes
    /// (tracked/untracked, every Kind/Status, short/long/CJK messages) the
    /// rail must (1) never panic and (2) keep every ANSI-stripped emitted
    /// line within `width` — including the extreme-narrow band where the
    /// per-pane prefix and `+N more` line take the plain clamped fallback.
    #[test]
    fn render_multi_pane_never_overflows_width(
        rows in arb_rows(),
        width in 4usize..=120,
        height in 1usize..=60,
        mini in any::<bool>(),
        sidebar_toggle in any::<bool>(),
    ) {
        for (density, glyphs) in [
            (Density::Compact, GlyphSet::Plain),
            (Density::Comfortable, GlyphSet::Plain),
            (Density::Cards, GlyphSet::Nerd),
        ] {
            let opts = RenderOpts { mini, sidebar_toggle, ..ro_full(width, height, density, glyphs) };
            let s = render(&rows, &opts); // must not panic
            // Height budget holds for EVERY density — not just Cards (whose
            // 1-line header always fit). The 2-line Compact/Comfortable header
            // used to overflow at height 1; the final clamp in `render_rail`
            // fixes it. (Regression: `render_rail` height clamp.)
            prop_assert!(
                s.lines().count() <= height,
                "lines {} > height {} (density {:?}, glyphs {:?})",
                s.lines().count(),
                height,
                density,
                glyphs
            );
            for line in s.lines() {
                prop_assert!(
                    visible_width(line) <= width,
                    "line width {} > {} (density {:?}, glyphs {:?}): {:?}",
                    visible_width(line),
                    width,
                    density,
                    glyphs,
                    line
                );
            }
        }
    }
}

proptest! {
    /// Lockstep: the emitted ANSI and the click-target map stay in exact
    /// 1:1 line correspondence, at every width/height the rail
    /// can be drawn at. Also pins the bottom region's exact-height invariant
    /// (spec §9): whenever it renders any lines at all, the total footprint
    /// is exactly `height` — never short, never over (the final `truncate`
    /// only ever bites the degenerate header-taller-than-height case, which
    /// `render_bottom` never contributes to).
    #[test]
    fn render_rail_lockstep_lines_match_targets(
        rows in arb_rows(),
        width in 1usize..=120,
        height in 1usize..=60,
        mini in any::<bool>(),
        sidebar_toggle in any::<bool>(),
    ) {
        let mut opts = ro(width, 0);
        opts.height = height;
        opts.now_epoch_s = 500_000;
        opts.mini = mini;
        opts.sidebar_toggle = sidebar_toggle;
        let rail = render_rail(&rows, &opts);
        // 1:1 correspondence between physical lines and target slots.
        prop_assert_eq!(rail.line_count(), rail.ansi.lines().count());
        prop_assert!(rail.line_count() <= height);
        // Every in-range line resolves without panic; out-of-range is None.
        for line in 0..rail.line_count() {
            let _ = rail.target_at_line(line as isize);
        }
        prop_assert_eq!(rail.target_at_line(-1), None);
        prop_assert_eq!(rail.target_at_line(rail.line_count() as isize), None);

        if !rows.is_empty() && !mini {
            let leftover = height.saturating_sub(body_line_count(&rows, &opts));
            let bottom = render_bottom(&rows, leftover, &opts);
            // Every bottom-region line (filler/footer) must clamp to the rail
            // width, at any width down to 1.
            for line in &bottom {
                prop_assert!(
                    visible_width(&line.text) <= width,
                    "bottom line exceeds width {}: {:?} (visible {})",
                    width,
                    line.text,
                    visible_width(&line.text)
                );
            }
            if !bottom.is_empty() {
                prop_assert_eq!(rail.line_count(), height);
            }
        }
    }
}

prop_compose! {
    /// Like arb_row but also produces multi-pane rows with >6 panes so the
    /// `+N more` overflow path and every density mode are exercised.
    fn arb_tab_row()(
        status in arb_status(),
        name in "[a-zA-Z0-9_-]{0,20}",
        active in any::<bool>(),
        n_panes in 0usize..9,
    ) -> TabRow {
        let display = if n_panes == 0 {
            display(status, 0, 0, None)
        } else {
            let panes: Vec<PaneDisplay> = (1u32..=(n_panes as u32))
                .map(|id| pe(id, Kind::Claude, status, "m"))
                .collect();
            display_multi(panes)
        };
        TabRow { active, ..tab(1, name, display) }
    }
}

proptest! {
    /// Structural lockstep holds across all densities and input shapes:
    /// `ansi` line count == `line_count()` (== targets.len()) always.
    #[test]
    fn lockstep_holds_for_arbitrary_rails(
        rows in prop::collection::vec(arb_tab_row(), 0..8),
        width in 8usize..40,
        height in 1usize..30,
        density in prop_oneof![
            Just(Density::Compact),
            Just(Density::Comfortable),
            Just(Density::Cards),
        ],
    ) {
        let opts = RenderOpts { width, height, density, ..ro(width, 0) };
        let rr = render_rail(&rows, &opts);
        let ansi_lines = if rr.ansi.is_empty() { 0 } else { rr.ansi.split('\n').count() };
        prop_assert_eq!(ansi_lines, rr.line_count());
    }
}

#[test]
fn render_rail_empty_has_zero_lines_and_no_targets() {
    let opts = ro(24, 0);
    let rail = render_rail(&[], &opts);
    assert_eq!(rail.line_count(), 0);
    assert_eq!(rail.ansi, "");
    assert_eq!(rail.target_at_line(0), None);
}

#[test]
fn onboarding_returns_rail_with_no_targets_but_matching_line_count() {
    let opts = ro(24, 0);
    let rail = onboarding(&opts);
    assert!(rail.line_count() > 0, "onboarding paints a panel");
    // Trailing newline popped (like from_lines), so a face ending on a
    // non-blank line has line_count == lines().
    assert_eq!(rail.line_count(), rail.ansi.lines().count());
    for line in 0..rail.line_count() {
        assert_eq!(rail.target_at_line(line as isize), None, "onboarding has no clickable rows");
    }
}

// ── Layout-footprint facts (migrated from lib.rs click-mapping tests) ──

#[test]
fn multi_pane_collapsed_footprint_is_header_plus_expanded_plus_collapse() {
    // New design: 3 tracked panes → 1 header + 3 pane lines = 4 content lines.
    let opts = ro(40, 0);
    let a = display_multi(vec![
        pe(10, Kind::Claude, Status::Pending, "approve?"),
        pe(11, Kind::Claude, Status::Running, "building"),
        pe(12, Kind::Claude, Status::Running, "testing"),
    ]);
    let row = tab(1, "t", a);
    assert_eq!(render_row(&row, &opts).len(), 4, "header + 3 pane lines");
}

#[test]
fn single_running_pane_with_detail_is_two_content_lines() {
    // Single-pane Running tab with a non-empty detail msg → 2 content lines
    // (name row + detail row). Mirrors the row_lines assertion from
    // lib.rs::click_mapping_cards_multi_line_card_and_post_content_row.
    let opts = ro(40, 0);
    let a = display_multi(vec![pe(10, Kind::Claude, Status::Running, "msg")]);
    let row = tab(1, "t", a);
    assert_eq!(render_row(&row, &opts).len(), 2, "tab 0 should be 2 content lines");
}

#[test]
fn from_lines_derives_ansi_and_targets_in_lockstep() {
    let t = RailTarget { tab_position: 2, pane_id: None, session: None };
    let lines = vec![
        Line::new("alpha\n".into(), Some(t.clone()), LineBg::None),
        Line::new("beta\n".into(), None, LineBg::None),
        Line::new(
            "gamma\n".into(),
            Some(RailTarget { tab_position: 3, pane_id: Some(9), session: None }),
            LineBg::None,
        ),
    ];
    let rr = RenderedRail::from_lines(lines);
    // ansi: joined, trailing newline popped.
    assert_eq!(rr.ansi, "alpha\nbeta\ngamma");
    // targets: 1:1 with lines, never off-by-one.
    assert_eq!(rr.line_count(), 3);
    assert_eq!(rr.target_at_line(0), Some(t));
    assert_eq!(rr.target_at_line(1), None);
    assert_eq!(rr.target_at_line(2), Some(RailTarget { tab_position: 3, pane_id: Some(9), session: None }));
    assert_eq!(rr.target_at_line(3), None);
    // Structural lockstep: every '\n'-terminated segment has a target slot.
    assert_eq!(rr.ansi.split('\n').count(), rr.line_count());
}

#[test]
fn hotspot_metadata_survives_cards_finalize_and_excludes_overflow_lines() {
    let pending = PaneDisplay::Tracked {
        pane_id: 10,
        kind: Kind::Claude,
        status: Status::Pending,
        msg: "approve?".into(),
        since_tick: 0,
        outcome: None,
        pending_epoch_s: None,
        origin: crate::observation::ObservationOrigin::Program,
        tasks: Default::default(),
    };
    let mut panes = vec![pending];
    panes.extend((11..=17).map(|id| pe(id, Kind::Claude, Status::Running, "working")));
    let row = tab(1, "team", display_multi(panes));
    let opts = RenderOpts { density: Density::Cards, ..ro(30, 0) };
    let rail = render_rail(&[row], &opts);

    let header = rail.ansi.lines().position(|l| l.contains("team")).unwrap() as isize;
    let pane = rail.ansi.lines().position(|l| l.contains("approve?")).unwrap() as isize;
    let more = rail.ansi.lines().position(|l| l.contains("more")).unwrap() as isize;
    assert_eq!(
        rail.hotspot_at_line(header),
        Some((29, HotspotAction::Acknowledge { target: RailTarget { tab_position: 0, pane_id: None, session: None } })),
        "pending tab header gets ✓ after Cards finalize"
    );
    assert_eq!(
        rail.hotspot_at_line(pane),
        Some((
            29,
            HotspotAction::Acknowledge { target: RailTarget { tab_position: 0, pane_id: Some(10), session: None } }
        )),
        "pending pane identity gets ✓ after Cards finalize"
    );
    assert_eq!(rail.hotspot_at_line(more), None, "+N more is never actionable");
}

#[test]
fn narrow_pending_rows_drop_the_glyph_and_its_hotspot_together() {
    let row = tab(1, "a", display(Status::Pending, 0, 1, Some(pd("ask", Status::Pending))));
    let rail = render_rail(&[row], &ro(5, 0));
    assert!(!rail.ansi.contains('✓'));
    for line in 0..rail.line_count() {
        assert_eq!(rail.hotspot_at_line(line as isize), None, "narrow line {line} must not retain metadata");
    }
}

#[test]
fn pending_hotspot_does_not_hide_an_independent_bell() {
    let mut row = tab(1, "team", display(Status::Pending, 0, 1, Some(pd("approve", Status::Pending))));
    row.has_bell = true;
    let rail = render_rail(&[row], &ro(30, 0));
    let header = rail.ansi.lines().find(|line| line.contains("team")).unwrap();
    assert!(header.contains('⚑'), "bell from another pane remains visible: {header:?}");
    assert!(header.contains('✓'), "pending action remains visible: {header:?}");
    assert_eq!(visible_width(header), 30, "combined bell+hotspot must stay within the rail");
}

#[test]
fn line_new_normalizes_trailing_newline() {
    // No trailing newline: exactly one is appended.
    let line = Line::new("no newline".to_string(), None, LineBg::None);
    assert_eq!(line.text, "no newline\n");

    // Already has exactly one trailing newline: unchanged.
    let line = Line::new("already terminated\n".to_string(), None, LineBg::None);
    assert_eq!(line.text, "already terminated\n");

    // Multiple trailing newlines collapse to exactly one.
    let line = Line::new("too many\n\n\n".to_string(), None, LineBg::None);
    assert_eq!(line.text, "too many\n");
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "interior newline breaks lockstep")]
fn line_new_panics_on_interior_newline() {
    Line::new("first\nsecond\n".to_string(), None, LineBg::None);
}

#[test]
fn from_lines_empty_is_empty() {
    let rr = RenderedRail::from_lines(vec![]);
    assert_eq!(rr.ansi, "");
    assert_eq!(rr.line_count(), 0);
}

/// Regression guard: the `+N more` summary line in an active multi-pane tab
/// (Cards density, >6 tracked panes) must carry the active-child surface
/// (`surface_agent` = `\x1b[48;2;24;25;35m`), NOT the card-tint (`surface_active`).
///
/// Before the fix, `render_row` tagged this line `LineBg::Card`, which resolved
/// to `surface_active` (56,59,71) — a byte change vs the pre-refactor behaviour.
/// After the fix, it is tagged `LineBg::ActiveChild`, matching all other active
/// child pane lines.
#[test]
fn cards_active_more_line_uses_active_child_surface_not_card_tint() {
    // Build an active multi-pane tab with 8 tracked panes (>6 → emits +2 more).
    let panes: Vec<PaneDisplay> = (1u32..=8).map(|id| pe(id, Kind::Claude, Status::Running, "working")).collect();
    let row = TabRow { active: true, ..tab(1, "team", display_multi(panes)) };
    let s = render(&[row], &ro_cards(30, 100));

    // All pane child lines in an active multi-pane tab use the subordinate
    // agent surface — including the "+N more" line, NOT the brighter card
    // (active) header tint.
    // Find the "+2 more" line.
    let more_line =
        s.lines().find(|l| l.contains("more")).expect("'+N more' summary line must be emitted when >6 panes");

    // The +more line must carry the active-child (agent) surface, not the card tint.
    assert_eq!(
        surface_of(more_line),
        Surface::Agent,
        "+more line must carry the active-child (agent) surface, not the card-header tint: {:?}",
        more_line
    );

    // Confirm a regular pane child line also carries the agent surface,
    // proving the +more line is consistent with its siblings.
    let child_lines: Vec<&str> = s.lines().filter(|l| surface_of(l) == Surface::Agent && !l.contains("more")).collect();
    assert!(
        !child_lines.is_empty(),
        "there must be at least one visible pane child line carrying the agent surface: {:?}",
        s
    );
}

/// A four-pane "quad" tab with the given focused pane. Pane 3 is Pending.
fn quad_with_focus(focused: Option<u32>) -> TabDisplay {
    let mut panes: Vec<PaneDisplay> =
        (1u32..=4).map(|id| pe(id, Kind::Claude, Status::Running, &format!("work-{id}"))).collect();
    if let PaneDisplay::Tracked { status, .. } = &mut panes[2] {
        *status = Status::Pending;
    }
    TabDisplay { focused_pane: focused, ..display_multi(panes) }
}

#[test]
fn cards_focused_pane_lines_take_the_bright_surface_in_the_active_tab() {
    let row = TabRow { active: true, ..tab(1, "quad", quad_with_focus(Some(3))) };
    let s = render(&[row], &ro_cards(40, 100));
    let line = |needle: &str| s.lines().find(|l| l.contains(needle)).unwrap_or_else(|| panic!("{needle}: {s:?}"));

    // The focused pane's identity is lifted to the header's bright band;
    // every sibling keeps the subordinate agent band.
    assert_eq!(surface_of(line("work-3")), Surface::Active);
    for sibling in ["work-1", "work-2", "work-4"] {
        assert_eq!(surface_of(line(sibling)), Surface::Agent, "{sibling}");
    }
}

#[test]
fn cards_focus_cue_is_active_tab_multi_pane_only() {
    // Inactive tab: Zellij still reports a focused pane per tab, but it's not
    // where you are — no pane line takes the bright band.
    let row = TabRow { active: false, ..tab(1, "quad", quad_with_focus(Some(3))) };
    let s = render(&[row], &ro_cards(40, 100));
    for needle in ["work-1", "work-2", "work-3", "work-4"] {
        let l = s.lines().find(|l| l.contains(needle)).unwrap();
        assert_ne!(surface_of(l), Surface::Active, "{needle} in an inactive tab");
    }

    // Single-pane active tab: the focused pane is the only pane — no cue, the
    // line keeps the subordinate band exactly as before.
    let single =
        TabDisplay { focused_pane: Some(1), ..display_multi(vec![pe(1, Kind::Claude, Status::Running, "solo")]) };
    let row = TabRow { active: true, ..tab(1, "one", single) };
    let s = render(&[row], &ro_cards(40, 100));
    let l = s.lines().find(|l| l.contains("solo")).unwrap();
    assert_eq!(surface_of(l), Surface::Agent);

    // Focus on a pane with no line (a plain shell earns none): the roster
    // renders exactly as with no focus reported at all.
    let row = |f| TabRow { active: true, ..tab(1, "quad", quad_with_focus(f)) };
    assert_eq!(render(&[row(None)], &ro_cards(40, 100)), render(&[row(Some(99))], &ro_cards(40, 100)));
}

#[test]
fn line_bg_escape_is_the_one_home_for_the_surface_map() {
    let theme = DerivedColors::default();
    let rail = tc_bg(theme.rail_bg);
    let active_row = TabRow { active: true, ..tab(1, "a", display(Status::Running, 0, 1, None)) };
    // `render_body` builds the map once per row (the per-frame rail/agent
    // escapes plus the row's card tint) and a line's escape is a lookup.
    let agent = tc_bg(theme.surface_agent);
    let focused = tc_bg(theme.surface_active);
    let surfaces =
        Surfaces { rail: &rail, card: card_tint(&active_row, &theme), active_child: &agent, focused_child: &focused };

    // Each class resolves to exactly the surface the old inline logic used —
    // asserted against the existing helpers, not hard-coded RGB.
    assert_eq!(LineBg::None.escape(&surfaces), None);
    assert_eq!(LineBg::Rail.escape(&surfaces), Some(rail.as_str()));
    assert_eq!(LineBg::Card.escape(&surfaces), Some(card_tint(&active_row, &theme).as_str()));
    assert_eq!(LineBg::ActiveChild.escape(&surfaces), Some(agent.as_str()));
    // The drift the `cards_active_more_line_*` regression guards: on an active
    // row a child line (ActiveChild → surface_agent) must NOT resolve to the
    // card tint (surface_active). One resolver makes that structural.
    assert_ne!(LineBg::ActiveChild.escape(&surfaces), LineBg::Card.escape(&surfaces));
    // The focus cue lifts the focused child back to the bright surface.
    assert_eq!(LineBg::FocusedChild.escape(&surfaces), Some(focused.as_str()));
    assert_ne!(LineBg::FocusedChild.escape(&surfaces), LineBg::ActiveChild.escape(&surfaces));
}

#[test]
fn visible_width_skips_sgr_and_controls_and_agrees_with_truncate_on_sequences() {
    // Both measurement paths — the ASCII fast path and the string API — treat
    // SGR and the trailing newline as zero width…
    assert_eq!(visible_width("abc\n"), 3);
    assert_eq!(visible_width("\x1b[38;2;1;2;3m─\x1b[0m\n"), 1);
    assert_eq!(visible_width("…\n"), 1);
    assert_eq!(visible_width("\x1b[1mbold\x1b[0m and \x1b[31mred\x1b[0m"), 12);
    assert_eq!(visible_width(""), 0);
    // …a stray ESC contributes nothing and its tail stays text…
    assert_eq!(visible_width("a\x1bb"), 2);
    // …and an emoji ZWJ sequence measures as `truncate` measures it (one
    // glyph, two columns), so a label that fits per `truncate` pads its card
    // band correctly. The per-char sum this replaced said four.
    let family = "👨\u{200d}💻";
    assert_eq!(visible_width(family), UnicodeWidthStr::width(family));
    assert_eq!(visible_width(&format!("\x1b[1m{family}\x1b[0m x")), UnicodeWidthStr::width(family) + 2);
}

#[test]
fn paint_if_cards_paints_rail_lines_under_cards_only() {
    // The row-less surfaces (header, badge, idle strip, bottom region) are
    // all `LineBg::Rail`; `paint_if_cards` is that one identity — paint the
    // panel base under Cards, pass through untouched otherwise.
    let theme = DerivedColors::default();
    let rail = tc_bg(theme.rail_bg);
    let line = || Line::new("hi\n".to_string(), None, LineBg::Rail);

    let painted = paint_if_cards(line(), true, 8, &rail);
    assert_eq!(painted.text, paint_card_line("hi\n", 8, &rail), "Cards paints the panel base");

    let untouched = paint_if_cards(line(), false, 8, &rail);
    assert_eq!(untouched.text, "hi\n", "outside Cards the line passes through");

    // A never-painted line stays unpainted even under Cards.
    let none = paint_if_cards(Line::new("hi\n".to_string(), None, LineBg::None), true, 8, &rail);
    assert_eq!(none.text, "hi\n");
}

#[test]
fn seg_is_always_reset_terminated() {
    // color + text + RESET; bold inserts BOLD after the color.
    assert_eq!(Seg::new("\x1b[31m", "hi").to_string(), "\x1b[31mhi\x1b[0m");
    assert_eq!(Seg::bold("\x1b[31m", "hi").to_string(), "\x1b[31m\x1b[1mhi\x1b[0m");
    // The structural guarantee `paint_card_line`'s bg re-arm depends on: a
    // colored run can never escape un-RESET, whatever the color or content.
    assert!(Seg::new("\x1b[35m", "▌").to_string().ends_with("\x1b[0m"));
    assert!(Seg::bold("\x1b[38;2;1;2;3m", "x y z").to_string().ends_with("\x1b[0m"));
}

#[test]
fn needs_permission_face_is_distinct_and_actionable() {
    let opts = ro(24, 0); // existing test helper: RenderOpts at width 24
    let onboard = onboarding(&opts).ansi;
    let needs = needs_permission(&opts).ansi;
    assert_ne!(needs, onboard, "permission face must differ from idle onboarding");
    // The searched substrings ("permission", "press y") contain no
    // characters that appear in SGR escape sequences (`\x1b`, `[`, digits, `;`,
    // `m`), so a plain `contains` on the raw ANSI string is valid without
    // stripping SGR first.
    //
    // The wording (focus + press y) is true everywhere: Zellij binds its
    // native prompt to a rail pane.
    assert!(needs.contains("press y"), "the face must name the universal grant action:\n{needs}");
    assert!(needs.to_lowercase().contains("permission"), "must mention permission");
}

#[test]
fn awaiting_permission_face_is_the_bare_header() {
    // ICH-670: while a grant may still be on its way the rail shows only its
    // header, the top of the warning face, so the warning adds lines below it
    // and nothing above moves.
    let opts = ro(24, 0);
    let awaiting = awaiting_permission(&opts);
    let needs = needs_permission(&opts).ansi;
    assert!(awaiting.ansi.contains("RADAR"), "the header shows:\n{}", awaiting.ansi);
    assert!(!awaiting.ansi.to_lowercase().contains("permission"), "no warning:\n{}", awaiting.ansi);
    assert!(needs.starts_with(&awaiting.ansi), "the warning face extends the header:\n{needs}");
    assert_eq!(awaiting.line_count(), 2);
    assert!((0..2).all(|line| awaiting.target_at_line(line).is_none()), "nothing to click");
}

#[test]
fn tab_name_column_is_fixed_across_active_and_inactive() {
    // One active, one inactive row; strip SGR and compare name columns.
    let mut active = idle_row(1);
    active.name = "alpha".into();
    active.active = true;
    let mut idle = idle_row(2);
    idle.name = "beta".into();
    let opts = ro(24, 0);
    let ansi = render(&[active, idle], &opts);
    // `.find()` returns a BYTE offset; the spine glyph `▌` is a multi-byte
    // UTF-8 char while its inactive stand-in `' '` is one byte, so byte
    // offsets diverge by encoding width even when the visual COLUMN matches.
    // Count chars up to the match to get the actual column.
    let cols: Vec<usize> = ansi
        .lines()
        .map(strip_sgr)
        .filter_map(|l| {
            let byte_idx = l.find("alpha").or_else(|| l.find("beta"))?;
            Some(l[..byte_idx].chars().count())
        })
        .collect();
    assert_eq!(cols[0], cols[1], "active and inactive tab names must start at the same column:\n{ansi}");
}

// ── Long-runner easing ─────────────────────────────────────────────────────

/// [`spin_glyph`] with both animation clocks set, `min_spinner_fps` unset.
fn spin_at(now_tick: u64, now_frame: u64, since_tick: u64) -> char {
    spin_glyph(&RenderOpts { now_frame, ..ro(40, now_tick) }, since_tick)
}

#[test]
fn spinner_eases_after_ten_minutes() {
    assert_eq!(spin_at(100, 100, 0), crate::status::working_spin(100));
    let t = EASE_AFTER_TICKS + 100;
    assert_eq!(spin_at(t, t, 0), crate::status::working_spin(((t / 4) % 2) as usize));
    assert_ne!(spin_at(t, t, 0), spin_at(t + 4, t + 4, 0), "still blinks — alive, just calm");
    assert_eq!(spin_at(t, t, 0), spin_at(t + 1, t + 1, 0), "but not every tick");
}

#[test]
fn full_speed_spinner_follows_the_frame_clock_and_the_eased_blink_does_not() {
    // Same tick, successive frames (`spinner_fps` > 1): the full-speed
    // spinner steps each frame…
    assert_eq!(spin_at(10, 40, 0), crate::status::working_spin(40));
    assert_ne!(spin_at(10, 40, 0), spin_at(10, 41, 0), "a frame fire moves the spinner");
    // …while the eased blink stays on the tick: frames never quicken it.
    let t = EASE_AFTER_TICKS + 100;
    assert_eq!(spin_at(t, 4 * t, 0), spin_at(t, 4 * t + 1, 0), "the calm blink ignores frames");
}

/// ICH-753: with `min_spinner_fps` set, every local row that eases (tab, pane,
/// task) draws the full spinner on its own clock, and a younger row does not.
#[test]
fn an_eased_row_draws_its_own_frame_once_it_has_a_rate() {
    use crate::status::working_spin;
    let now = EASE_AFTER_TICKS + 100;
    let opts = RenderOpts { now_frame: 3, eased_frame: Some(17), ..ro(40, now) };
    assert_eq!(spin_glyph(&opts, 0), working_spin(17));
    assert_eq!(spin_glyph(&opts, now - EASE_AFTER_TICKS), working_spin(3), "not eased yet");
    assert_eq!(running_glyph(Kind::Server, &opts, 0), '■', "a steady row still never spins");
}

#[test]
fn spin_glyph_ease_boundary_is_strictly_greater_than() {
    // The condition is `now_tick.saturating_sub(since_tick) > EASE_AFTER_TICKS`
    // — strict, not `>=`. So a run exactly EASE_AFTER_TICKS old is still
    // "younger than" the threshold and gets the full-speed spinner; only the
    // very next tick crosses into the eased two-frame blink. This pins the
    // spec's "older than" reading of the threshold, not "at least as old as".
    assert_eq!(
        spin_at(EASE_AFTER_TICKS, EASE_AFTER_TICKS, 0),
        crate::status::working_spin(EASE_AFTER_TICKS as usize),
        "exactly at the threshold is still full speed"
    );
    assert_eq!(
        spin_at(EASE_AFTER_TICKS + 1, EASE_AFTER_TICKS + 1, 0),
        crate::status::working_spin((((EASE_AFTER_TICKS + 1) / 4) % 2) as usize),
        "one tick past the threshold is already eased"
    );
}

#[test]
fn running_row_eases_to_slow_blink_after_long_runner_threshold() {
    // A Running row whose since_tick is far in the past (> EASE_AFTER_TICKS)
    // must render the eased two-frame blink glyph on line 1, not the
    // full-speed spinner — a strip_sgr grid check, per the brief.
    let now = EASE_AFTER_TICKS + 100;
    let detail = PrimaryDetail { kind: Kind::Build, ..pd("long build", Status::Running) };
    let row = tab(1, "runner", display(Status::Running, 0, 1, Some(detail)));
    // `tight` drops the bottom-region footer (whose own tally spinner isn't
    // eased by this task and would otherwise pollute the full-speed check
    // below), leaving exactly the header + this row's card lines.
    let rows = [row];
    let opts = tight(&rows, ro(40, now));
    let out = render(&rows, &opts);
    let grid = strip_sgr(&out);
    let expected = spin_at(now, now, 0);
    let full_speed = crate::status::working_spin(now as usize);
    assert_ne!(expected, full_speed, "sanity: the threshold must actually change the glyph at this tick");
    assert!(grid.contains(expected), "eased glyph must appear in the rendered row:\n{grid}");
    assert!(!grid.contains(full_speed), "full-speed glyph must not leak through once eased:\n{grid}");
}

// ── Cross-session badge ─────────────────────────────────────────────────────

/// Local test helper: field order matches `BadgeEntry`'s declaration EXCEPT
/// `is_current` moves up next to `name` — the shape most test call sites
/// read naturally ("work, current, 3 running, 0 attention, no attention tab,
/// not selected").
fn badge_entry(
    name: &str,
    is_current: bool,
    running: usize,
    attention: usize,
    attention_tab_position: Option<usize>,
    selected: bool,
) -> BadgeEntry {
    BadgeEntry {
        name: name.to_string(),
        running,
        attention,
        attention_tab_position,
        attention_pane_id: None,
        is_current,
        selected,
        collapsed: false,
        tabs: vec![],
        animating: false,
    }
}

#[test]
fn badge_absent_with_single_session_and_lockstep_with_many() {
    let solo = vec![badge_entry("work", true, 1, 0, None, false)];
    assert!(render_session_badge(&solo, &ro(24, 0), Role::Accent).is_empty(), "solo session renders nothing");

    let many = vec![badge_entry("work", true, 3, 0, None, false), badge_entry("alpha", false, 0, 1, Some(2), true)];
    let lines = render_session_badge(&many, &ro(24, 0), Role::Accent);
    // 2 entry lines + 1 trailing blank separator (only emitted because the
    // badge itself emitted lines — see the doc comment on
    // `render_session_badge`), so the section reads distinct from the cards
    // below it.
    assert_eq!(lines.len(), 3, "2 badge lines + 1 blank separator line");
    assert_eq!(lines[0].target, None, "own session line is not a cross-session click");
    let t = lines[1].target.clone().expect("peer line is clickable");
    assert_eq!(t.session.as_deref(), Some("alpha"));
    assert_eq!(t.tab_position, 2);
    assert_eq!(lines[2].target, None, "separator line is click-inert");
}

/// A peer entry whose summary carries `tabs` tabs of `agents` running
/// Claude panes each (tab `t` at position `t`, named `t{t}`, panes `a{t}.{p}`).
fn peer_with_tree(name: &str, tabs: usize, agents: usize) -> BadgeEntry {
    use crate::sessions::{SummaryPane, SummaryTab};
    let mut peer = badge_entry(name, false, tabs * agents, 0, None, false);
    peer.tabs = (0..tabs)
        .map(|t| SummaryTab {
            position: Some(t),
            name: format!("t{t}"),
            panes: (0..agents)
                .map(|p| SummaryPane {
                    kind: "claude".into(),
                    status: "running".into(),
                    label: format!("a{t}.{p}"),
                    ..Default::default()
                })
                .collect(),
            focus_pane: None,
        })
        .collect();
    peer
}

#[test]
fn peer_session_tree_lists_tabs_and_agents_with_tab_targets() {
    use crate::sessions::{SummaryPane, SummaryTab};
    let mut peer = badge_entry("review", false, 1, 0, None, false);
    peer.tabs = vec![SummaryTab {
        position: Some(2),
        name: "PR 8577".into(),
        panes: vec![SummaryPane {
            kind: "claude".into(),
            status: "running".into(),
            label: "reviewing CI".into(),
            ..Default::default()
        }],
        focus_pane: None,
    }];
    let lines = render_peer_children(&peer, usize::MAX, false, &ro(36, 18));
    assert_eq!(lines.len(), 2);
    assert!(!lines[0].text.contains("└ ") && lines[0].text.contains("PR 8577"));
    assert!(lines[1].text.contains("└ ") && lines[1].text.contains("reviewing CI"));
    for line in &lines {
        let target = line.target.as_ref().expect("peer child is clickable");
        assert_eq!(target.session.as_deref(), Some("review"));
        assert_eq!(target.session_tab_position(), Some(2));
    }
}

#[test]
fn peer_lines_with_pane_ids_focus_the_pane_not_a_tab() {
    use crate::sessions::{SummaryPane, SummaryTab};
    let mut peer = badge_entry("review", false, 1, 1, None, false);
    peer.attention_pane_id = Some(9);
    let pane = |id, label: &str| SummaryPane {
        pane_id: Some(id),
        kind: "claude".into(),
        status: "pending".into(),
        label: label.into(),
        since_s: 0,
    };
    peer.tabs = vec![SummaryTab {
        position: Some(0),
        name: "t".into(),
        panes: vec![pane(9, "a"), pane(4, "b")],
        focus_pane: None,
    }];
    let targets: Vec<(Option<u32>, Option<usize>)> = render_peer_children(&peer, usize::MAX, false, &ro(36, 18))
        .iter()
        .map(|l| l.target.as_ref().map(|t| (t.pane_id, t.session_tab_position())).unwrap())
        .collect();
    // The tab line takes its first pane.
    assert_eq!(targets, vec![(Some(9), None), (Some(9), None), (Some(4), None)]);
}

/// A "zeta" peer with one tab "api" holding a pane per `(kind, status, label)`.
fn peer_with_panes(panes: &[(&str, &str, &str)]) -> BadgeEntry {
    use crate::sessions::{SummaryPane, SummaryTab};
    let mut peer = badge_entry("zeta", false, 0, 0, None, false);
    peer.tabs = vec![SummaryTab {
        name: "api".into(),
        panes: panes
            .iter()
            .map(|&(kind, status, label)| SummaryPane {
                kind: kind.into(),
                status: status.into(),
                label: label.into(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }];
    peer
}

/// [`peer_with_panes`] with one Claude pane per status.
fn peer_with_every_status() -> BadgeEntry {
    peer_with_panes(&[
        ("claude", "running", "work"),
        ("claude", "pending", "ask"),
        ("claude", "done", "ok"),
        ("claude", "error", "boom"),
        ("claude", "idle", "rest"),
    ])
}

/// ICH-691: which color each token of a peer's tree takes, under a theme
/// whose hues all differ.
#[test]
fn snapshot_peer_tree_colors() {
    let opts = RenderOpts { hues: Rc::new(truecolor_palette().hues()), ..ro(30, 0) };
    let tree = RenderedRail::from_lines(render_peer_children(&peer_with_every_status(), usize::MAX, false, &opts));
    insta::assert_snapshot!("peer_tree_fg_map", fg_map(&tree.ansi, 30));
}

/// ICH-692: an idle agent of a peer keeps its kind's mark (the kind
/// `Sessions` remembered for its pane); an idle shell keeps `⦿`.
#[test]
fn snapshot_peer_tree_idle_agent_and_idle_shell() {
    let peer = peer_with_panes(&[("claude", "idle", "bash agent"), ("other", "idle", "bash shell")]);
    let tree = RenderedRail::from_lines(render_peer_children(&peer, usize::MAX, false, &ro(30, 0)));
    insta::assert_snapshot!("peer_tree_idle_agent_and_idle_shell_grid", grid(&tree.ansi, 30));
}

/// ICH-691: a peer pane line takes the local pane line's colors (the glyph in
/// the status hue and bold, the mark and the text in the stronger dim, a
/// Pending text in the attention hue); the tab line colors its glyph alone;
/// an idle line stays `idle_text`.
#[test]
fn peer_lines_take_the_status_colors_of_local_pane_lines() {
    let peer = peer_with_every_status();
    let opts = ro(40, 0);
    let text: Vec<String> = render_peer_children(&peer, usize::MAX, false, &opts).into_iter().map(|l| l.text).collect();
    let hue = |role| opts.hues.sgr(role);
    let glyph = |role, glyph: &str| Seg::bold(hue(role), glyph.to_string()).to_string();
    let dim = tc_fg(opts.theme.dim_strong);
    let idle = tc_fg(opts.theme.idle_text);
    let mark = Kind::Claude.mark(GlyphSet::Plain);
    let mark_seg = Seg::bold(&dim, mark.to_string());
    let pane = |branch: &str, glyph: String, text_color: &str, label: &str| {
        format!("  {branch} {glyph} {mark_seg} {}\n", Seg::new(text_color, label.to_string()))
    };
    assert_eq!(
        text,
        vec![
            // The tab's most severe pane (Error) picks and colors the glyph.
            format!("  {} {}\n", glyph(Role::Error, "✗"), Seg::new(&idle, "api")),
            pane("├", glyph(Role::Working, "⠋"), &dim, "work"),
            pane("├", glyph(Role::Attention, "◆"), hue(Role::Attention), "ask"),
            pane("├", glyph(Role::Success, "●"), &dim, "ok"),
            pane("├", glyph(Role::Error, "✗"), &dim, "boom"),
            format!("  └ {}\n", Seg::new(&idle, format!("○ {mark} rest"))),
        ]
    );
}

#[test]
fn colored_peer_lines_keep_the_grid_and_fit_any_width() {
    let peer = peer_with_panes(&[("claude", "running", "work on it"), ("claude", "pending", "ask")]);
    let mark = Kind::Claude.mark(GlyphSet::Plain);
    let grid = |width| -> Vec<String> {
        render_peer_children(&peer, usize::MAX, false, &ro(width, 0)).iter().map(|l| strip_sgr(&l.text)).collect()
    };
    assert_eq!(
        grid(30),
        ["  ◆ api\n".to_string(), format!("  ├ ⠋ {mark} work on it\n"), format!("  └ ◆ {mark} ask\n")],
        "the colors add no cell"
    );
    for width in 0..30 {
        for line in grid(width) {
            assert!(visible_width(&line) <= width, "{line:?} overflows {width} columns");
        }
    }
}

/// ICH-691: a Running peer pane spins with the frame clock unless its kind is
/// steady, and a long run eases to the tick-paced blink.
#[test]
fn a_running_peer_pane_spins_unless_steady_and_eases_on_the_wall_clock() {
    use crate::sessions::SummaryPane;
    use crate::status::working_spin;
    const START: u64 = 1_000;
    let pane =
        |kind: &str| SummaryPane { kind: kind.into(), status: "running".into(), since_s: START, ..Default::default() };
    let at = |now_frame, now_epoch_s| RenderOpts { now_frame, now_epoch_s, ..ro(40, 8) };

    let job = pane("claude");
    assert_eq!(peer_face(&job, &at(3, START)), (Status::Running, working_spin(3), PeerSpin::Full));
    assert_eq!(peer_face(&job, &at(4, START)).1, working_spin(4), "the next frame moves the glyph");
    assert_eq!(peer_face(&pane("command"), &at(3, START)).2, PeerSpin::Full, "a shell command spins too");

    for kind in ["server", "remote"] {
        for frame in [3, 4] {
            assert_eq!(peer_face(&pane(kind), &at(frame, START)), (Status::Running, '■', PeerSpin::Still), "{kind}");
        }
    }

    // The ease starts past EASE_AFTER_TICKS seconds of work: tick 8 is the
    // blink's first frame, whatever the frame clock says.
    assert_eq!(peer_face(&job, &at(3, START + EASE_AFTER_TICKS)).2, PeerSpin::Full);
    for frame in [3, 4] {
        assert_eq!(
            peer_face(&job, &at(frame, START + EASE_AFTER_TICKS + 1)),
            (Status::Running, working_spin(0), PeerSpin::Eased)
        );
    }
}

#[test]
fn a_peer_tab_line_spins_with_its_liveliest_running_pane() {
    let tab_line = |panes: &[(&str, &str, &str)]| {
        let line = render_peer_children(&peer_with_panes(panes), usize::MAX, false, &ro(40, 2)).remove(0);
        (strip_sgr(&line.text), line.spin)
    };
    let (server, agent) = (("server", "running", ""), ("claude", "running", ""));
    let spinner = crate::status::working_spin(2);
    assert_eq!(tab_line(&[server, agent]), (format!("  {spinner} api\n"), PeerSpin::Full));
    assert_eq!(tab_line(&[server]), ("  ■ api\n".to_string(), PeerSpin::Still));
    // A waiting pane outranks the running one: its glyph does not move.
    assert_eq!(tab_line(&[agent, ("claude", "pending", "")]), ("  ◆ api\n".to_string(), PeerSpin::Still));
}

#[test]
fn a_peer_line_reports_its_spinner_only_while_the_glyph_fits() {
    let peer = peer_with_panes(&[("claude", "running", "work")]);
    let spinner = crate::status::working_spin(0);
    let mut cut = 0;
    for width in 0..14 {
        for line in render_peer_children(&peer, usize::MAX, false, &ro(width, 0)) {
            let drawn = line.text.contains(spinner);
            cut += usize::from(!drawn);
            assert_eq!(line.spin == PeerSpin::Full, drawn, "width {width}: {:?}", line.text);
        }
    }
    assert!(cut > 0, "some width cuts the glyph off");
}

/// ICH-691: the rail reports a peer's spinner only when it drew the line, so
/// the timer never ticks for a line a cut dropped or a rail with the tree
/// off. A mini draws the peer's tab line (ICH-752): its spinner counts.
#[test]
fn only_a_drawn_peer_spinner_reaches_the_rail() {
    let peer = peer_with_panes(&[("claude", "running", "build it")]);
    let badge = vec![badge_entry("home", true, 0, 0, None, false), peer];
    let rows = [tab(1, "local", display(Status::Idle, 0, 0, None))];
    let opts = |height| RenderOpts { height, badge: badge.clone(), session_tree: true, ..ro(32, 0) };

    let full = render_rail(&rows, &opts(20));
    assert_eq!(full.peer_spin(), PeerSpin::Full);
    assert_eq!(
        full.clone().with_border(Border::Right, &opts(20), false).peer_spin(),
        PeerSpin::Full,
        "the border keeps it"
    );
    assert_eq!(render_rail(&rows, &RenderOpts { session_tree: false, ..opts(20) }).peer_spin(), PeerSpin::Still);
    assert_eq!(render_rail(&rows, &RenderOpts { mini: true, ..opts(20) }).peer_spin(), PeerSpin::Full);
    assert_eq!(
        render_rail(&rows, &RenderOpts { mini: true, session_tree: false, ..opts(20) }).peer_spin(),
        PeerSpin::Still,
        "a mini with the tree off draws no peer"
    );

    // Every height: the spinner counts exactly when one of the peer's two
    // lines (tab "api", pane "build it") is on the grid.
    let mut cut = 0;
    for height in 0..20 {
        let rail = render_rail(&rows, &opts(height));
        let text = super::test_util::grid(&rail.ansi, 32);
        let drawn = text.contains("api");
        cut += usize::from(!drawn && text.contains("zeta"));
        assert_eq!(rail.peer_spin() == PeerSpin::Full, drawn, "height {height}:\n{text}");
    }
    assert!(cut > 0, "some height shows the peer's heading with its tree cut");
}

#[test]
fn clipped_peer_tree_ends_on_an_elbow() {
    // 2 tabs × 2 agents = 6 lines; a 4-line budget shows t0, a0.0, a0.1, t1.
    // The last shown pane of each tab takes `└`, even though more exist past
    // the cut; tab lines carry no connector.
    let lines = render_peer_children(&peer_with_tree("p", 2, 2), 4, false, &ro(36, 0));
    let text: Vec<String> = lines.iter().map(|l| super::test_util::grid(&l.text, 36)).collect();
    assert_eq!(text.len(), 4, "{text:?}");
    assert!(text[0].starts_with("  ⠋ t0"), "{text:?}");
    assert!(text[1].starts_with("  ├ ") && text[1].contains("a0.0"), "{text:?}");
    assert!(text[2].starts_with("  └ ") && text[2].contains("a0.1"), "{text:?}");
    assert!(text[3].starts_with("  ⠋ t1"), "{text:?}");
    assert!(render_peer_children(&peer_with_tree("p", 2, 2), 0, false, &ro(36, 0)).is_empty());
}

#[test]
fn a_cut_peer_tree_drops_idle_preview_tabs_before_a_waiting_pane() {
    use crate::sessions::SummaryTab;
    let mut peer = peer_with_tree("p", 1, 1);
    let idle = |t: usize| SummaryTab {
        position: Some(t),
        name: format!("idle{t}"),
        focus_pane: Some(t as u32),
        ..Default::default()
    };
    let mut tabs: Vec<SummaryTab> = (0..6).map(idle).collect();
    tabs.append(&mut peer.tabs);
    tabs.push(idle(7));
    peer.tabs = tabs;
    let text: Vec<String> =
        render_peer_children(&peer, 4, false, &ro(36, 0)).iter().map(|l| super::test_util::grid(&l.text, 36)).collect();
    assert_eq!(text.len(), 4, "{text:?}");
    assert!(text[0].contains("idle0") && text[1].contains("idle1"), "the first idle tabs keep their place: {text:?}");
    assert!(text[2].starts_with("  ⠋ t0"), "{text:?}");
    assert!(text[3].contains("a0.0"), "the agent's pane stays on screen: {text:?}");
}

#[test]
fn a_cut_peer_tree_drops_idle_pane_lines_first() {
    use crate::sessions::{SummaryPane, SummaryTab};
    let pane = |status: &str, label: &str| SummaryPane {
        kind: "other".into(),
        status: status.into(),
        label: label.into(),
        ..Default::default()
    };
    let mut peer = peer_with_tree("p", 0, 0);
    peer.tabs = vec![
        SummaryTab {
            name: "Trinity".into(),
            panes: vec![pane("idle", "zsh"), pane("idle", "logs")],
            ..Default::default()
        },
        SummaryTab {
            position: Some(1),
            name: "api".into(),
            panes: vec![pane("pending", "approve?")],
            ..Default::default()
        },
    ];
    let text = |budget| -> Vec<String> {
        render_peer_children(&peer, budget, false, &ro(36, 0))
            .iter()
            .map(|l| super::test_util::grid(&l.text, 36))
            .collect()
    };
    let cut = text(4);
    assert_eq!(cut.len(), 4, "{cut:?}");
    assert!(cut[0].contains("Trinity") && cut[1].contains("zsh"), "earlier idle lines keep their place: {cut:?}");
    assert!(!cut.iter().any(|l| l.contains("logs")), "the last idle pane line goes first: {cut:?}");
    assert!(cut[3].contains("approve?"), "the waiting pane stays on screen: {cut:?}");
    let tight = text(2);
    assert!(tight[0].contains("api") && tight[1].contains("approve?"), "then the all-idle tab line goes: {tight:?}");
}

#[test]
fn an_earlier_peer_idle_lines_never_hide_a_later_peer_waiting_pane() {
    // `alpha` sorts first with 3 tabs × 4 idle shells; `beta` has one pane
    // waiting on the user. The shared peer budget must keep beta's line.
    let mut alpha = peer_with_tree("alpha", 3, 4);
    alpha.tabs.iter_mut().flat_map(|t| &mut t.panes).for_each(|p| p.status = "idle".into());
    let mut beta = peer_with_tree("beta", 1, 1);
    beta.tabs[0].panes[0].status = "pending".into();
    beta.tabs[0].panes[0].label = "approve-me".into();
    let badge = vec![badge_entry("work", true, 0, 0, None, false), alpha, beta];
    let rows = [tab(1, "local", display(Status::Idle, 0, 0, None))];
    let opts = RenderOpts { height: 20, badge, session_tree: true, ..ro(32, 0) };
    let text = super::test_util::grid(&render_rail(&rows, &opts).ansi, 32);
    assert!(text.contains("approve-me"), "beta's waiting pane stays on screen:\n{text}");
    assert!(text.contains("a0.0"), "alpha keeps what the room still allows:\n{text}");
}

#[test]
fn peer_tree_never_squeezes_local_tabs_or_footer() {
    // The review repro: 40-line rail, a peer with 10 tabs × 3 agents (40 tree
    // lines). The peer tree must only take what the local cards and the
    // bottom region leave over.
    let rows: Vec<TabRow> = (1..=4)
        .map(|n| {
            tab(n, format!("local{n}"), display(Status::Running, 0, 1, Some(pd(format!("job{n}"), Status::Running))))
        })
        .collect();
    // Every density (Cards: 1-line header; Compact/Comfortable: 2) and both
    // footer heights (`jump_hint`: 2 or 3 lines) — the budget arithmetic
    // (`header_lines`, `footer_len`) differs across all of them.
    use crate::config::Density;
    for density in [Density::Cards, Density::Comfortable, Density::Compact] {
        for jump_hint in [false, true] {
            let badge = vec![badge_entry("work", true, 4, 0, None, false), peer_with_tree("peer", 10, 3)];
            let opts = RenderOpts { height: 40, density, jump_hint, badge, session_tree: true, ..ro(32, 0) };
            let rail = render_rail(&rows, &opts);
            let text = super::test_util::grid(&rail.ansi, 32);
            let case = format!("{density:?} jump_hint={jump_hint}");

            for n in 1..=4 {
                assert!(text.contains(&format!("job{n}")), "{case}: local tab {n} must keep its card:\n{text}");
            }
            assert!(!text.contains("idle ▾"), "{case}: no local tab may fold into the idle strip:\n{text}");
            assert!(text.contains("working"), "{case}: the footer tally must survive:\n{text}");
            assert_eq!(text.contains("jump"), jump_hint, "{case}: the hint line follows jump_hint:\n{text}");
            assert!(text.contains("peer"), "{case}: the peer heading always renders:\n{text}");
            assert!(text.contains("t0"), "{case}: leftover room still shows some of the peer tree:\n{text}");
            assert!(!text.contains("a9.2"), "{case}: the peer tree is clipped, not the local content:\n{text}");
            assert_eq!(rail.line_count(), 40, "{case}");
        }
    }
}

#[test]
fn peers_never_head_the_local_cards_before_the_own_session_is_known() {
    // Before `set_own` runs the badge can hold only peers. Neither may take the
    // current-session slot above the local cards: both headings (and their
    // trees) render below them.
    let rows = vec![tab(1, "local", display(Status::Running, 0, 1, Some(pd("localjob", Status::Running))))];
    let badge = vec![peer_with_tree("alpha", 1, 1), peer_with_tree("beta", 1, 1)];
    let opts =
        RenderOpts { height: 40, density: crate::config::Density::Cards, badge, session_tree: true, ..ro(32, 0) };
    let text = super::test_util::grid(&render_rail(&rows, &opts).ansi, 32);
    let at = |needle: &str| text.find(needle).unwrap_or_else(|| panic!("{needle} missing:\n{text}"));
    assert!(at("localjob") < at("alpha"), "a peer must not head the local cards:\n{text}");
    assert!(at("alpha") < at("a0.0"), "alpha's tree stays under its own heading:\n{text}");
    assert!(at("a0.0") < at("beta"), "peer trees stay grouped:\n{text}");
}

#[test]
fn session_tree_keeps_the_name_order_around_the_local_cards() {
    // Badge order is by name: alpha, work (current), zeta. The current
    // heading heads the local cards in its place, so alpha (and its tree)
    // renders above it and zeta below the cards.
    let rows = vec![tab(1, "local", display(Status::Running, 0, 1, Some(pd("localjob", Status::Running))))];
    let badge =
        vec![peer_with_tree("alpha", 1, 1), badge_entry("work", true, 1, 0, None, false), peer_with_tree("zeta", 1, 1)];
    let opts =
        RenderOpts { height: 20, density: crate::config::Density::Cards, badge, session_tree: true, ..ro(32, 0) };
    let rail = render_rail(&rows, &opts);
    let text = super::test_util::grid(&rail.ansi, 32);
    let at = |needle: &str| text.find(needle).unwrap_or_else(|| panic!("{needle} missing:\n{text}"));
    assert!(at("alpha") < at("work") && at("work") < at("localjob") && at("localjob") < at("zeta"), "{text}");
    insta::assert_snapshot!("session_tree_current_in_the_middle_grid", text);
}

#[test]
fn one_muted_rule_and_nothing_else_splits_two_sessions_of_the_tree() {
    // alpha → beta (peer → peer), beta → work (peer → current), work → zeta
    // (current → peer): in every density exactly one line between two
    // sessions, a full-width `─` in the border's muted gray, click-inert. The
    // gap between the local cards stays; the one after the last card goes.
    use crate::config::Density;
    let rows = vec![
        tab(1, "one", display(Status::Running, 0, 1, Some(pd("job1", Status::Running)))),
        tab(2, "two", display(Status::Running, 0, 1, Some(pd("job2", Status::Running)))),
    ];
    let badge = vec![
        peer_with_tree("alpha", 1, 1),
        peer_with_tree("beta", 1, 1),
        badge_entry("work", true, 2, 0, None, false),
        peer_with_tree("zeta", 1, 1),
    ];
    for density in [Density::Compact, Density::Comfortable, Density::Cards] {
        for session_tree in [true, false] {
            let opts = RenderOpts {
                height: 40,
                density,
                badge: badge.clone(),
                session_tree,
                ..ro_full(32, 0, density, GlyphSet::Plain)
            };
            let rail = render_rail(&rows, &opts);
            let text = super::test_util::grid(&rail.ansi, 32);
            let grid: Vec<&str> = text.lines().collect();
            let raw: Vec<&str> = rail.ansi.split('\n').collect();
            let case = format!("{density:?} tree={session_tree}");
            assert_eq!(rail.line_count(), rail.targets.len(), "{case}: lockstep");
            let muted = opts.hues.sgr(Role::Muted);
            let rules: Vec<usize> = (0..raw.len())
                .filter(|&i| raw[i].contains(&format!("{muted}{}", "─".repeat(32))) && grid[i].trim() == "─".repeat(32))
                .collect();
            if !session_tree {
                assert!(rules.is_empty(), "{case}: no session rule with the tree off:\n{text}");
                continue;
            }
            let heading = |name: &str| {
                grid.iter()
                    .position(|l| l.starts_with(&format!("▾ {name}")) || l.starts_with(&format!("▸ {name}")))
                    .unwrap_or_else(|| panic!("{case}: {name} missing:\n{text}"))
            };
            let expected: Vec<usize> = ["beta", "work", "zeta"].iter().map(|n| heading(n) - 1).collect();
            assert_eq!(rules, expected, "{case}: one rule right above each session but the first:\n{text}");
            for &r in &rules {
                assert!(rail.targets[r].is_none() && rail.hotspots[r].is_none(), "{case}: the rule is click-inert");
                assert!(!grid[r - 1].trim().is_empty(), "{case}: nothing but the rule between sessions:\n{text}");
            }
            let gap_between_cards = grid[heading("work")..heading("zeta")].iter().any(|l| l.trim().is_empty());
            assert_eq!(gap_between_cards, density != Density::Compact, "{case}: the card gap stays:\n{text}");
        }
    }
}

#[test]
fn the_cards_keep_their_gaps_when_the_rule_takes_the_last_one() {
    // Three 2-line cards with a peer under them: the rule replaces the last
    // card's gap, so a body budget of 8 rows (3 cards + 2 gaps) keeps both
    // gaps between the cards — the planner must not count the third gap.
    use crate::config::Density;
    let rows: Vec<TabRow> = (1..=3)
        .map(|n| tab(n, format!("t{n}"), display(Status::Running, 0, 1, Some(pd(format!("job{n}"), Status::Running)))))
        .collect();
    let badge = vec![badge_entry("work", true, 3, 0, None, false), badge_entry("zeta", false, 0, 0, None, false)];
    for density in [Density::Comfortable, Density::Cards] {
        // Header, `▾ work` + `▾ zeta` + the badge's trailing blank, one rule, 8 body rows.
        let height = header_lines(true, density, true) + 3 + 1 + 8;
        let opts = RenderOpts {
            height,
            density,
            badge: badge.clone(),
            session_tree: true,
            ..ro_full(32, 0, density, GlyphSet::Plain)
        };
        let rail = render_rail(&rows, &opts);
        let text = super::test_util::grid(&rail.ansi, 32);
        let lines: Vec<&str> = text.lines().collect();
        let at =
            |needle: &str| lines.iter().position(|l| l.contains(needle)).unwrap_or_else(|| panic!("{needle}:\n{text}"));
        let gaps = lines[at("job1")..at("job3")].iter().filter(|l| l.trim().is_empty()).count();
        assert_eq!(gaps, 2, "{density:?}: both gaps between the cards stay:\n{text}");
        assert_eq!(lines[at("zeta") - 1].trim(), "─".repeat(32), "{density:?}: the rule takes the last gap:\n{text}");
        assert_eq!(rail.line_count(), height, "{density:?}");
    }
}

#[test]
fn the_last_cards_gap_goes_to_the_peer_tree_under_it() {
    // Comfortable: header (2), `▾ work`, one 2-line card whose gap the rule
    // takes, the rule, `▾ zeta` with its 2-line tree, the badge's trailing
    // blank, footer (3). At exactly that height the whole tree shows: the
    // dropped gap's row went to the peer.
    let rows = vec![tab(1, "local", display(Status::Running, 0, 1, Some(pd("localjob", Status::Running))))];
    let badge = vec![badge_entry("work", true, 1, 0, None, false), peer_with_tree("zeta", 1, 1)];
    let height = 2 + 1 + 2 + 1 + 1 + 2 + 1 + 3;
    let opts = RenderOpts {
        height,
        density: crate::config::Density::Comfortable,
        badge,
        session_tree: true,
        ..ro_full(32, 0, crate::config::Density::Comfortable, GlyphSet::Plain)
    };
    let rail = render_rail(&rows, &opts);
    let text = super::test_util::grid(&rail.ansi, 32);
    assert!(text.contains("t0") && text.contains("a0.0"), "the whole peer tree shows:\n{text}");
    assert!(text.contains("alt-[n] jump"), "the footer stays:\n{text}");
    assert_eq!(rail.line_count(), height);
}

#[test]
fn a_session_rule_never_hangs_on_the_last_row() {
    // More sessions than rows: the rail is cut from the bottom, and a rule
    // whose session under it is cut would split nothing.
    use crate::config::Density;
    let mut badge = vec![badge_entry("work", true, 0, 0, None, false)];
    badge.extend((0..6).map(|n| badge_entry(&format!("pz{n}"), false, 0, 0, None, false)));
    let local = [tab(1, "local", display(Status::Running, 0, 1, Some(pd("localjob", Status::Running))))];
    for density in [Density::Compact, Density::Comfortable, Density::Cards] {
        for rows in [&[][..], &local[..]] {
            for height in 3..=20 {
                let opts = RenderOpts {
                    height,
                    density,
                    badge: badge.clone(),
                    session_tree: true,
                    ..ro_full(32, 0, density, GlyphSet::Plain)
                };
                let rail = render_rail(rows, &opts);
                let muted_rule = format!("{}{}", opts.hues.sgr(Role::Muted), "─".repeat(32));
                let last = rail.ansi.split('\n').next_back().unwrap_or_default();
                let case = format!("{density:?} local={} height={height}", rows.len());
                assert!(!last.contains(&muted_rule), "{case}: a rule on the last row:\n{}", grid(&rail.ansi, 32));
                assert_eq!(rail.line_count(), rail.targets.len(), "{case}: lockstep");
            }
        }
    }
}

#[test]
fn a_single_session_draws_no_session_rule() {
    use crate::config::Density;
    let rows = vec![tab(1, "local", display(Status::Running, 0, 1, Some(pd("localjob", Status::Running))))];
    for density in [Density::Compact, Density::Comfortable, Density::Cards] {
        let opts = RenderOpts {
            height: 20,
            density,
            badge: vec![badge_entry("work", true, 1, 0, None, false)],
            session_tree: true,
            ..ro_full(32, 0, density, GlyphSet::Plain)
        };
        let alone = render_rail(&rows, &opts).ansi;
        let off = render_rail(&rows, &RenderOpts { session_tree: false, ..opts.clone() }).ansi;
        assert_eq!(alone, off, "{density:?}: one session renders as with the tree off");
    }
}

/// A peer's expanded tree with every kind of pane `GlobalAttentionUpdate`
/// sends: an idle shell (labelled by its pane title), a Done agent and a
/// running shell command.
fn peer_with_every_pane(name: &str) -> BadgeEntry {
    use crate::sessions::{SummaryPane, SummaryTab};
    let pane = |id, kind: &str, status: &str, label: &str| SummaryPane {
        pane_id: Some(id),
        kind: kind.into(),
        status: status.into(),
        label: label.into(),
        since_s: 0,
    };
    let mut peer = badge_entry(name, false, 0, 0, None, false);
    peer.tabs = vec![
        SummaryTab {
            position: Some(0),
            name: "edit".into(),
            panes: vec![pane(1, "other", "idle", "~/src")],
            focus_pane: None,
        },
        SummaryTab {
            position: Some(1),
            name: "build".into(),
            panes: vec![pane(2, "pi", "done", "done: fixed"), pane(3, "command", "running", "cargo run")],
            focus_pane: None,
        },
    ];
    peer
}

#[test]
fn session_fold_buttons_fold_and_session_names_switch() {
    let rows = vec![tab(1, "local", display(Status::Running, 0, 1, Some(pd("localjob", Status::Running))))];
    // `Sessions::badge` hands a collapsed peer over without its tree.
    let alpha = BadgeEntry { collapsed: true, tabs: vec![], ..peer_with_tree("alpha", 1, 1) };
    let badge = vec![alpha, badge_entry("work", true, 1, 0, None, false), peer_with_every_pane("zeta")];
    let opts =
        RenderOpts { height: 20, density: crate::config::Density::Comfortable, badge, session_tree: true, ..ro(32, 0) };
    let rail = render_rail(&rows, &opts);
    let text = super::test_util::grid(&rail.ansi, 32);
    insta::assert_snapshot!("session_tree_folds_grid", text);

    // Lockstep: one target and one hotspot slot per emitted line.
    assert_eq!(rail.ansi.split('\n').count(), rail.line_count(), "{text}");
    assert_eq!(rail.hotspots.len(), rail.line_count(), "{text}");

    let row = |name: &str| {
        text.lines()
            .position(|l| l.split_whitespace().nth(1) == Some(name))
            .unwrap_or_else(|| panic!("{name} heading missing:\n{text}")) as isize
    };
    for (name, expand, switches) in [("alpha", true, true), ("work", false, false), ("zeta", false, true)] {
        let line = row(name);
        assert_eq!(
            rail.hotspot_at(line, 0),
            Some(HotspotAction::ToggleSession { name: name.into(), expand }),
            "{name}: the button folds:\n{text}"
        );
        assert_eq!(rail.hotspot_at(line, 2), None, "{name}: the name is not the button");
        let target = rail.target_at_line(line).and_then(|t| t.session);
        assert_eq!(target.is_some(), switches, "{name}: a peer name switches, the own one is inert");
    }
    assert!(!text.contains("a0.0"), "a collapsed peer has no tree lines:\n{text}");
    for label in ["~/src", "done: fixed", "cargo run"] {
        assert!(text.contains(label), "an expanded peer lists every pane ({label}):\n{text}");
    }
}

#[test]
fn a_folded_current_session_hides_only_its_cards() {
    let rows = vec![
        tab(1, "local", display(Status::Running, 0, 1, Some(pd("localjob", Status::Running)))),
        tab(2, "quiet", display(Status::Idle, 0, 1, Some(pd("quietjob", Status::Idle)))),
    ];
    let work = BadgeEntry { collapsed: true, ..badge_entry("work", true, 1, 0, None, false) };
    for density in [crate::config::Density::Cards, crate::config::Density::Comfortable] {
        let opts =
            |badge: Vec<BadgeEntry>, session_tree| RenderOpts { height: 16, density, badge, session_tree, ..ro(32, 0) };
        let folded = opts(vec![work.clone(), peer_with_tree("zeta", 1, 1)], true);
        let rail = render_rail(&rows, &folded);
        let text = super::test_util::grid(&rail.ansi, 32);
        assert!(text.contains("▸ work"), "{density:?}: the heading stays:\n{text}");
        assert!(!text.contains("localjob") && !text.contains("idle ▾"), "{density:?}: no cards:\n{text}");
        assert!(text.contains("working"), "{density:?}: the footer stays:\n{text}");
        assert_eq!(rail.ansi.split('\n').count(), rail.line_count());

        // Alone, or with the tree off, there is no button to unfold: the cards show.
        for (badge, tree) in [(vec![work.clone()], true), (vec![work.clone(), peer_with_tree("zeta", 1, 1)], false)] {
            let text = super::test_util::grid(&render_rail(&rows, &opts(badge, tree)).ansi, 32);
            assert!(text.contains("localjob"), "{density:?} tree={tree}: cards show:\n{text}");
        }
    }
}

#[test]
fn peer_trees_above_the_current_session_never_squeeze_local_tabs() {
    // The current session sorts last, so both large peer trees render ABOVE
    // the local cards. They still draw only from the leftover child budget:
    // every local card, the footer, and the rail height must survive.
    let rows: Vec<TabRow> = (1..=4)
        .map(|n| {
            tab(n, format!("local{n}"), display(Status::Running, 0, 1, Some(pd(format!("job{n}"), Status::Running))))
        })
        .collect();
    let badge = vec![
        peer_with_tree("alpha", 10, 3),
        peer_with_tree("beta", 10, 3),
        badge_entry("work", true, 4, 0, None, false),
    ];
    let opts =
        RenderOpts { height: 30, density: crate::config::Density::Cards, badge, session_tree: true, ..ro(32, 0) };
    let rail = render_rail(&rows, &opts);
    let text = super::test_util::grid(&rail.ansi, 32);
    for n in 1..=4 {
        assert!(text.contains(&format!("job{n}")), "local tab {n} must keep its card:\n{text}");
    }
    assert!(!text.contains("idle ▾"), "no local tab may fold into the idle strip:\n{text}");
    assert!(text.contains("working"), "the footer tally must survive:\n{text}");
    let at = |needle: &str| text.find(needle).unwrap_or_else(|| panic!("{needle} missing:\n{text}"));
    assert!(at("alpha") < at("beta") && at("beta") < at("work"), "both headings render above `work`:\n{text}");
    assert!(!text.contains("a9.2"), "the peer trees are clipped, not the local content:\n{text}");
    assert_eq!(rail.line_count(), 30);
}

#[test]
fn the_current_line_survives_more_earlier_sessions_than_the_rail_has_rows() {
    // Eight sessions sort before `work` and one after it. On a rail shorter
    // than the badge, the earliest headings give way so `• work` stays on
    // screen, in every density, tree on and off, and stays click-inert.
    use crate::config::Density;
    let rows: Vec<TabRow> = (1..=3).map(|n| tab(n, format!("local{n}"), display(Status::Idle, 0, 0, None))).collect();
    let mut badge: Vec<BadgeEntry> = (0..8).map(|n| peer_with_tree(&format!("pa{n}"), 1, 1)).collect();
    badge.push(badge_entry("work", true, 0, 0, None, false));
    badge.push(peer_with_tree("zz", 1, 1));
    for density in [Density::Cards, Density::Comfortable, Density::Compact] {
        for session_tree in [false, true] {
            for height in 3..=14 {
                let opts = RenderOpts {
                    height,
                    density,
                    badge: badge.clone(),
                    session_tree,
                    ..ro_full(32, 0, density, GlyphSet::Plain)
                };
                let rail = render_rail(&rows, &opts);
                let text = super::test_util::grid(&rail.ansi, 32);
                let case = format!("{density:?} tree={session_tree} height={height}");
                assert!(rail.line_count() <= height, "{case}:\n{text}");
                let row = text.lines().position(|l| l.contains("• work") || l.contains("▾ work"));
                let row = row.unwrap_or_else(|| panic!("{case}: the current line fell off the rail:\n{text}"));
                assert!(rail.targets[row].is_none(), "{case}: the current line stays click-inert:\n{text}");
                // Only the earliest headings give way, and only as many as
                // needed: either none is hidden, or one more would not fit
                // above `• work` — a heading takes one row, two with the
                // tree's rule under it.
                let shown: Vec<usize> = (0..8).filter(|n| text.contains(&format!("pa{n}"))).collect();
                assert!(
                    shown.iter().copied().eq(8 - shown.len()..8),
                    "{case}: the earliest headings give way:\n{text}"
                );
                let heading_rows = if session_tree { 2 } else { 1 };
                assert!(
                    shown.len() == 8 || row + heading_rows >= height,
                    "{case}: no more headings hidden than needed:\n{text}"
                );
            }
        }
    }
}

#[test]
fn a_pending_selection_among_hidden_headings_stays_on_the_rail_with_the_current_line() {
    // `work` sits among nine other sessions, last or one before the end. On a
    // short rail headings give way, but the pending cycle selection stays
    // visible and clickable next to `• work`, wherever it sorts. Nothing else
    // moves: exactly as many headings as rows show, and a selection that was
    // visible anyway leaves the rail as it was.
    use crate::config::Density;
    let rows: Vec<TabRow> = (1..=3).map(|n| tab(n, format!("local{n}"), display(Status::Idle, 0, 0, None))).collect();
    for density in [Density::Cards, Density::Comfortable, Density::Compact] {
        for session_tree in [false, true] {
            for with_tail in [false, true] {
                let mut names: Vec<String> = (0..8).map(|n| format!("pa{n}")).collect();
                names.push("work".to_string());
                if with_tail {
                    names.push("zz".to_string());
                }
                let current = 8;
                let badge = |selected: Option<usize>| -> Vec<BadgeEntry> {
                    names
                        .iter()
                        .enumerate()
                        .map(|(i, name)| match i == current {
                            true => badge_entry(name, true, 0, 0, None, false),
                            false => BadgeEntry { selected: selected == Some(i), ..peer_with_tree(name, 1, 1) },
                        })
                        .collect()
                };
                let render = |height: usize, selected: Option<usize>| {
                    let opts = RenderOpts {
                        height,
                        density,
                        badge: badge(selected),
                        session_tree,
                        ..ro_full(32, 0, density, GlyphSet::Plain)
                    };
                    let rail = render_rail(&rows, &opts);
                    let text = super::test_util::grid(&rail.ansi, 32);
                    (rail, text)
                };
                // A heading starts with its name (peers may carry counts after it).
                let is_heading =
                    |line: &str, name: &str| line.split_whitespace().find(|w| !matches!(*w, "▸" | "▾")) == Some(name);
                let header = header_lines(true, density, true);
                for height in header + 1..=14 {
                    // Heading slots: with the tree each heading but the
                    // first has a rule above it.
                    let room = if session_tree { (height - header).div_ceil(2) } else { height - header };
                    let (_, plain) = render(height, None);
                    for selected in (0..names.len()).filter(|&i| i != current) {
                        let (rail, text) = render(height, Some(selected));
                        let case =
                            format!("{density:?} tree={session_tree} tail={with_tail} sel={selected} h={height}");
                        assert!(rail.line_count() <= height, "{case}:\n{text}");
                        assert!(
                            (text.contains("• work") || text.contains("▾ work")),
                            "{case}: the current line fell off the rail:\n{text}"
                        );
                        let headings = text
                            .lines()
                            .filter(|l| {
                                matches!(l.trim(), "• work" | "▾ work") || names.iter().any(|n| is_heading(l, n))
                            })
                            .count();
                        assert_eq!(headings, room.min(names.len()), "{case}: one heading per row:\n{text}");
                        let name = &names[selected];
                        if room >= 2 {
                            let row = text.lines().position(|l| is_heading(l, name));
                            let row = row.unwrap_or_else(|| panic!("{case}: the selection is hidden:\n{text}"));
                            let target = rail.targets[row].as_ref().unwrap_or_else(|| panic!("{case}: not clickable"));
                            assert_eq!(target.session.as_deref(), Some(name.as_str()), "{case}");
                        }
                        if plain.lines().any(|l| is_heading(l, name)) {
                            assert_eq!(text, plain, "{case}: a visible selection must not move the rail");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn idle_strip_sits_under_the_local_cards_not_the_peer_tree() {
    // Enough idle local tabs on a short rail to fold into the strip.
    let rows: Vec<TabRow> = (1..=20).map(|n| tab(n, format!("idle{n}"), display(Status::Idle, 0, 0, None))).collect();
    let badge = vec![badge_entry("work", true, 0, 0, None, false), peer_with_tree("peer", 1, 1)];
    let opts =
        RenderOpts { height: 16, density: crate::config::Density::Cards, badge, session_tree: true, ..ro(32, 0) };
    let text = super::test_util::grid(&render_rail(&rows, &opts).ansi, 32);
    let strip = text.find("idle ▾").unwrap_or_else(|| panic!("expected an idle strip:\n{text}"));
    let peer = text.find("peer").unwrap_or_else(|| panic!("peer heading missing:\n{text}"));
    assert!(strip < peer, "the strip summarizes local tabs, so it precedes the peer tree:\n{text}");
    // The session rule follows the strip, not the cards above it.
    let lines: Vec<&str> = text.lines().collect();
    let at = lines.iter().position(|l| l.contains("idle ▾")).unwrap();
    assert_eq!(lines[at + 1].trim(), "─".repeat(32), "the session rule right under the strip:\n{text}");
    assert!(lines[at + 2].contains("peer"), "then the peer heading:\n{text}");

    // With a card kept above the strip, the card keeps its gap.
    let mut rows = rows;
    rows.insert(0, tab(0, "busy", display(Status::Running, 0, 1, Some(pd("busyjob", Status::Running)))));
    let text = super::test_util::grid(&render_rail(&rows, &opts).ansi, 32);
    let lines: Vec<&str> = text.lines().collect();
    let at = lines.iter().position(|l| l.contains("idle ▾")).unwrap_or_else(|| panic!("no idle strip:\n{text}"));
    assert!(lines[..at].iter().any(|l| l.contains("busyjob")), "the busy card is kept:\n{text}");
    assert!(lines[at - 1].trim().is_empty(), "the gap stays above the strip:\n{text}");
    assert_eq!(lines[at + 1].trim(), "─".repeat(32), "the session rule right under the strip:\n{text}");
}

#[test]
fn session_tree_off_keeps_the_compact_badge_above_the_cards() {
    // Default: the badge is one line per session above the cards — the peer
    // the summary may carry a tree (a peer with the option on), but it's ignored.
    let rows = vec![tab(1, "local", display(Status::Running, 0, 1, Some(pd("localjob", Status::Running))))];
    // Badge order is by name ("peer" < "work"), the current line in its place.
    let badge = vec![peer_with_tree("peer", 2, 2), badge_entry("work", true, 1, 0, None, false)];
    let opts = RenderOpts { height: 40, density: crate::config::Density::Cards, badge, ..ro(32, 0) };
    let text = super::test_util::grid(&render_rail(&rows, &opts).ansi, 32);
    let at = |needle: &str| text.find(needle).unwrap_or_else(|| panic!("{needle} missing:\n{text}"));
    assert!(at("peer") < at("work") && at("work") < at("localjob"), "both headings precede the cards:\n{text}");
    assert!(!text.contains("t0") && !text.contains("a0.0"), "no peer children with the tree off:\n{text}");
}

#[test]
fn current_line_marker_and_label_render_in_its_role_and_peers_carry_no_marker() {
    // The `•` you-are-here marker used to paint in the same muted idle_text
    // as every label around it — invisible in practice (live-use feedback:
    // "I thought there was highlighting of the current session but I don't
    // see it"). Marker and label both take the current line's role, so the
    // line reads as one color; peer labels stay idle_text.
    let opts = ro(24, 0);
    let idle_color = tc_fg(opts.theme.idle_text);
    let accent = Role::Accent.ansi();

    let entries = vec![badge_entry("work", true, 0, 0, None, false), badge_entry("alpha", false, 0, 0, None, false)];
    let lines = render_session_badge(&entries, &opts, Role::Accent);

    assert!(
        lines[0].text.contains(&format!("{accent}•")),
        "the current line's marker must render in accent, got {:?}",
        lines[0].text
    );
    assert!(
        !lines[0].text.contains(&format!("{idle_color}•")),
        "the marker must no longer paint in the invisible muted idle color, got {:?}",
        lines[0].text
    );
    assert!(
        lines[0].text.contains(&format!("{accent}work")),
        "the current line's LABEL takes the same color as its marker, got {:?}",
        lines[0].text
    );
    assert!(
        lines[1].text.contains(&format!("{idle_color}alpha")),
        "a peer's label stays in the idle color, got {:?}",
        lines[1].text
    );
    assert!(
        !lines[1].text.contains('•'),
        "a peer line carries the alignment space, never a marker, got {:?}",
        lines[1].text
    );
}

/// The raw ANSI line of the rendered rail that holds `needle`.
fn ansi_line_with(rows: &[TabRow], opts: &RenderOpts, needle: &str) -> String {
    let ansi = render(rows, opts);
    ansi.lines().find(|l| l.contains(needle)).unwrap_or_else(|| panic!("no line with {needle}:\n{ansi}")).to_string()
}

#[test]
fn current_session_line_wears_the_active_tab_spine_color() {
    // The current session's line — marker and label — takes the color of the
    // active tab's `▌` spine (`spine_role`): attention while that tab waits
    // or errors, with the session tree on (`▾`) and off (`•`). Peers keep
    // their idle labels. Theme hues, so the color must come from `opts.hues`
    // like the spine's, not from the ANSI-16 fallback.
    let hues = Rc::new(truecolor_palette().hues());
    let attention = hues.sgr(Role::Attention).to_string();
    let accent = hues.sgr(Role::Accent).to_string();
    assert_ne!(attention, Role::Attention.ansi(), "theme hues differ from the ANSI-16 fallback");
    for status in [Status::Pending, Status::Error] {
        let rows =
            vec![TabRow { active: true, ..tab(1, "local", display(status, 0, 0, Some(pd("localjob", status)))) }];
        for (session_tree, marker) in [(false, "•"), (true, "▾")] {
            let badge =
                vec![badge_entry("work", true, 1, 0, None, false), badge_entry("zeta", false, 0, 1, Some(0), false)];
            let opts = RenderOpts { height: 40, session_tree, badge, hues: hues.clone(), ..ro(32, 0) };
            let idle = tc_fg(opts.theme.idle_text);
            let current = ansi_line_with(&rows, &opts, "work");
            let case = format!("{status:?}, session_tree {session_tree}");
            assert!(current.contains(&format!("{attention}{marker}")), "{case}: marker in attention, got {current:?}");
            assert!(current.contains(&format!("{attention}work")), "{case}: label in attention, got {current:?}");
            assert!(!current.contains(&accent), "{case}: the current line has one color, got {current:?}");
            let peer = ansi_line_with(&rows, &opts, "zeta");
            assert!(peer.contains(&format!("{idle}zeta")), "{case}: peer label stays idle, got {peer:?}");
        }
    }
}

#[test]
fn current_session_line_is_accent_without_a_waiting_active_tab() {
    // Only the ACTIVE tab picks the color: a waiting tab elsewhere leaves the
    // current line in accent, and so does a rail with no active tab at all.
    let attention = Role::Attention.ansi();
    let accent = Role::Accent.ansi();
    let waiting = tab(1, "pinky", display(Status::Pending, 0, 0, Some(pd("", Status::Pending))));
    let calm = TabRow { active: true, ..tab(2, "calm", display(Status::Idle, 0, 0, None)) };
    for rows in [vec![waiting.clone(), calm], vec![waiting]] {
        let badge = vec![badge_entry("work", true, 0, 0, None, false), badge_entry("zeta", false, 0, 0, None, false)];
        let opts = RenderOpts { height: 40, badge, ..ro(32, 0) };
        let current = ansi_line_with(&rows, &opts, "work");
        assert!(current.contains(&format!("{accent}•")), "marker in accent, got {current:?}");
        assert!(current.contains(&format!("{accent}work")), "label in accent, got {current:?}");
        assert!(!current.contains(attention), "no attention on the current line, got {current:?}");
    }
}

#[test]
fn selected_current_line_is_bold_in_the_spine_color() {
    // The cycle can land on the current session (the cancel gesture): its
    // label goes bold in the spine color, not accent, so the line stays one
    // color. A selected peer keeps bold accent.
    let attention = Role::Attention.ansi();
    let accent = Role::Accent.ansi();
    let rows =
        vec![TabRow { active: true, ..tab(1, "local", display(Status::Pending, 0, 0, Some(pd("", Status::Pending)))) }];
    let badge = vec![badge_entry("work", true, 0, 0, None, true), badge_entry("zeta", false, 0, 0, None, false)];
    let opts = RenderOpts { height: 40, badge, ..ro(32, 0) };
    let current = ansi_line_with(&rows, &opts, "work");
    assert!(current.contains(&format!("{attention}{BOLD}work")), "bold label in attention, got {current:?}");
    assert!(!current.contains(accent), "the current line has one color, got {current:?}");

    let badge = vec![badge_entry("work", true, 0, 0, None, false), badge_entry("zeta", false, 0, 0, None, true)];
    let opts = RenderOpts { height: 40, badge, ..ro(32, 0) };
    let peer = ansi_line_with(&rows, &opts, "zeta");
    assert!(peer.contains(&format!("{accent}{BOLD}zeta")), "a selected peer stays bold accent, got {peer:?}");
}

#[test]
fn badge_encodes_missing_attention_as_a_sentinel_not_tab_zero() {
    // A peer with NOTHING needing attention (`attention_tab_position: None`)
    // must not resolve to "tab 0" — that would force-focus a real tab in a
    // session that has nothing to jump to. `RailTarget::for_session` bakes
    // this in via a sentinel rather than `unwrap_or(0)`; `session_tab_position`
    // is the one place that decodes it back, and both directions are pinned
    // here so a future edit to either side trips this test, not a live click.
    let many = vec![badge_entry("work", true, 0, 0, None, false), badge_entry("alpha", false, 0, 0, None, false)];
    let lines = render_session_badge(&many, &ro(24, 0), Role::Accent);
    let t = lines[1].target.clone().expect("peer line is clickable");
    assert_eq!(t.session_tab_position(), None, "no attention tab must decode back to None, not Some(0)");

    let with_attention =
        vec![badge_entry("work", true, 0, 0, None, false), badge_entry("alpha", false, 0, 1, Some(0), false)];
    let lines = render_session_badge(&with_attention, &ro(24, 0), Role::Accent);
    let t = lines[1].target.clone().expect("peer line is clickable");
    assert_eq!(t.session_tab_position(), Some(0), "attention genuinely at tab 0 must still resolve to Some(0)");
}

// ── show_mode: the Zellij input mode, right-aligned on the tally line ──

/// The footer tally for `rows` at `width` with `mode` shown (None = off).
fn tally_with_mode(rows: &[TabRow], width: usize, mode: Option<crate::mode::Mode>) -> Line {
    footer_tally(rows, &RenderOpts { mode, ..ro(width, 0) })
}

#[test]
fn mode_off_leaves_the_tally_untouched() {
    let rows = vec![idle_row(1)];
    let off = tally_with_mode(&rows, 24, None);
    assert_eq!(strip_sgr(&off.text), "0 working\n", "no label, no padding");
}

#[test]
fn mode_normal_renders_right_aligned_and_muted() {
    use crate::mode::Mode;
    let rows = vec![idle_row(1)];
    let line = tally_with_mode(&rows, 24, Some(Mode::Normal));
    assert_eq!(strip_sgr(&line.text), "0 working         NORMAL\n", "flush right at width 24");
    let idle = tc_fg(crate::theme::DerivedColors::default().idle_text);
    assert!(line.text.contains(&Seg::new(&idle, "NORMAL").to_string()), "NORMAL is muted: {:?}", line.text);
    assert!(line.target.is_none(), "the footer stays click-inert");
}

#[test]
fn mode_other_than_normal_renders_in_the_accent_role() {
    use crate::mode::Mode;
    let rows = vec![idle_row(1)];
    let line = tally_with_mode(&rows, 24, Some(Mode::Locked));
    assert_eq!(strip_sgr(&line.text), "0 working         LOCKED\n");
    assert!(line.text.contains(&Seg::new(Role::Accent.ansi(), "LOCKED").to_string()), "{:?}", line.text);
}

#[test]
fn mode_label_needs_a_one_space_gap_or_is_omitted_whole() {
    use crate::mode::Mode;
    let rows = vec![idle_row(1)];
    // "0 working" (9) + 1 gap + "NORMAL" (6) = 16.
    assert_eq!(strip_sgr(&tally_with_mode(&rows, 16, Some(Mode::Normal)).text), "0 working NORMAL\n");
    assert_eq!(strip_sgr(&tally_with_mode(&rows, 15, Some(Mode::Normal)).text), "0 working\n", "never truncated");
    // The tally keeps priority even when it must itself truncate.
    assert_eq!(strip_sgr(&tally_with_mode(&rows, 5, Some(Mode::Normal)).text), "0 wo…\n");
}

#[test]
fn mode_label_rides_the_need_you_tally_and_drops_in_the_narrow_fallback() {
    use crate::mode::Mode;
    let rows = vec![tab(1, "a", display(Status::Running, 0, 1, None)), tab(2, "b", display(Status::Error, 0, 1, None))];
    // "1 working · 1 need you" is 22 columns; + gap + "SEARCH" = 29.
    let line = tally_with_mode(&rows, 30, Some(Mode::Search));
    assert_eq!(strip_sgr(&line.text), "1 working · 1 need you  SEARCH\n");
    assert!(line.text.contains(&Seg::new(Role::Accent.ansi(), "SEARCH").to_string()));
    assert_eq!(strip_sgr(&tally_with_mode(&rows, 29, Some(Mode::Search)).text), "1 working · 1 need you SEARCH\n");
    assert_eq!(strip_sgr(&tally_with_mode(&rows, 28, Some(Mode::Search)).text), "1 working · 1 need you\n");
    // The single-run narrow fallback has no room for a label.
    assert_eq!(strip_sgr(&tally_with_mode(&rows, 10, Some(Mode::Search)).text), "1 working…\n");
}

#[test]
fn mode_label_keeps_the_footer_height_and_lockstep() {
    use crate::mode::Mode;
    let rows = vec![idle_row(1)];
    let off = render_rail(&rows, &RenderOpts { height: 20, ..ro(24, 0) });
    let on = render_rail(&rows, &RenderOpts { height: 20, mode: Some(Mode::Tmux), ..ro(24, 0) });
    assert_eq!(on.ansi.lines().count(), off.ansi.lines().count());
    assert_eq!(on.targets, off.targets, "same click-target map, line for line");
}

#[test]
fn snapshot_cards_footer_with_mode_grid() {
    let rows = scenario_canonical();
    let opts = RenderOpts {
        height: 24,
        mode: Some(crate::mode::Mode::Locked),
        ..ro_full(30, 24, crate::config::Density::Cards, GlyphSet::Plain)
    };
    insta::assert_snapshot!("cards_footer_with_mode_grid", grid(&render(&rows, &opts), 30));
}

// ── Mini rail (ICH-494) ──

fn mini_opts(height: usize) -> RenderOpts {
    RenderOpts { mini: true, height, ..ro(4, 0) }
}

fn snapshot_mini(rows: &[TabRow], opts: &RenderOpts) -> String {
    grid(&render(rows, opts), 4)
}

fn rows_of(statuses: &[Status]) -> Vec<TabRow> {
    statuses.iter().enumerate().map(|(i, &st)| tab(i as u32 + 1, "t", display(st, 0, 0, None))).collect()
}

#[test]
fn snapshot_mini_one_tab() {
    let rows = rows_of(&[Status::Done]);
    insta::assert_snapshot!("mini_one_tab", snapshot_mini(&rows, &mini_opts(10)));
}

#[test]
fn snapshot_mini_nine_tabs() {
    let rows = rows_of(&[Status::Idle; 9]);
    insta::assert_snapshot!("mini_nine_tabs", snapshot_mini(&rows, &mini_opts(20)));
}

#[test]
fn snapshot_mini_twelve_tabs_two_digit_numbers() {
    let rows = rows_of(&[Status::Idle; 12]);
    insta::assert_snapshot!("mini_twelve_tabs", snapshot_mini(&rows, &mini_opts(20)));
}

#[test]
fn snapshot_mini_every_status_and_active_tab() {
    let mut rows = rows_of(&[Status::Idle, Status::Done, Status::Running, Status::Pending, Status::Error]);
    rows[2].active = true;
    insta::assert_snapshot!("mini_every_status", snapshot_mini(&rows, &mini_opts(10)));
}

#[test]
fn snapshot_mini_overflow_folds_idle_tabs() {
    let rows = rows_of(&[Status::Idle, Status::Running, Status::Idle, Status::Pending, Status::Idle, Status::Done]);
    // height 5 = `»` + 3 non-idle + `+3`.
    insta::assert_snapshot!("mini_overflow_folds_idle", snapshot_mini(&rows, &mini_opts(5)));
}

#[test]
fn snapshot_mini_overflow_all_non_idle_truncates_bottom() {
    let rows = rows_of(&[Status::Idle, Status::Running, Status::Pending, Status::Error, Status::Done]);
    insta::assert_snapshot!("mini_overflow_truncates_bottom", snapshot_mini(&rows, &mini_opts(3)));
}

#[test]
fn snapshot_mini_nerd_glyphs() {
    let rows = rows_of(&[Status::Idle, Status::Done, Status::Running, Status::Pending, Status::Error]);
    let opts = RenderOpts { glyphs: GlyphSet::Nerd, ..mini_opts(10) };
    insta::assert_snapshot!("mini_nerd_glyphs", snapshot_mini(&rows, &opts));
}

#[test]
fn mini_zero_rows_is_only_the_toggle_line() {
    let rail = render_rail(&[], &mini_opts(10));
    assert_eq!(rail.line_count(), 1);
    assert_eq!(strip_sgr(&rail.ansi), " »");
}

#[test]
fn mini_toggle_hotspot_and_tab_targets() {
    let rows = rows_of(&[Status::Idle, Status::Running, Status::Idle, Status::Pending, Status::Idle]);
    // height 4 = `»` + 2 non-idle + `+3` (strip fits exactly).
    let rail = render_rail(&rows, &mini_opts(4));
    assert_eq!(strip_sgr(&rail.ansi), " »\n 2 ⠋\n 4 ◆\n+3");
    assert_eq!(rail.hotspot_at(0, 1), Some(HotspotAction::ToggleSidebar));
    assert_eq!(rail.hotspot_at(0, 0), None);
    assert_eq!(rail.hotspot_at(1, 1), None);
    assert_eq!(rail.target_at_line(0), None, "the `»` line has no target");
    assert_eq!(rail.target_at_line(1).map(|t| t.tab_position), Some(1));
    assert_eq!(rail.target_at_line(2).map(|t| t.tab_position), Some(3));
    assert_eq!(rail.target_at_line(1), Some(target_for_row(&rows[1])));
    assert_eq!(rail.target_at_line(3), None, "the `+N` line has no target");
}

#[test]
fn mini_three_digit_numbers_drop_the_space_and_fit_four_cells() {
    let rows = vec![tab(100, "t", display(Status::Done, 0, 0, None)), tab(7, "t", display(Status::Done, 0, 0, None))];
    let plain = strip_sgr(&render(&rows, &mini_opts(10)));
    assert_eq!(plain, " »\n100✓\n 7 ✓".replace('✓', &Status::Done.glyph_for(GlyphSet::Plain).to_string()));
}

/// Left of a terminal the `size=5` mini pane draws its face in 3 columns
/// (Zellij keeps one for the boundary, the `│` border takes one): every line
/// must fit them, or the glyph wraps under the next tab's target.
#[test]
fn mini_fits_three_content_columns() {
    let rows = vec![
        tab(1, "t", display(Status::Done, 0, 0, None)),
        tab(12, "t", display(Status::Done, 0, 0, None)),
        tab(100, "t", display(Status::Done, 0, 0, None)),
    ];
    let opts = RenderOpts { width: 3, ..mini_opts(10) };
    let plain = strip_sgr(&render(&rows, &opts));
    assert_eq!(plain, " »\n 1✓\n12✓\n00✓".replace('✓', &Status::Done.glyph_for(GlyphSet::Plain).to_string()));
    assert!(plain.lines().all(|l| UnicodeWidthStr::width(l) <= 3), "{plain}");
}

#[test]
fn mini_active_number_takes_the_spine_color() {
    let rows = vec![
        TabRow { active: true, ..tab(1, "t", display(Status::Done, 0, 0, None)) },
        tab(2, "t", display(Status::Done, 0, 0, None)),
    ];
    let lines: Vec<String> = render(&rows, &mini_opts(10)).lines().map(str::to_string).collect();
    assert!(lines[1].starts_with(Role::Accent.ansi()), "active: {:?}", lines[1]);
    assert!(!lines[2].contains(Role::Accent.ansi()), "inactive: {:?}", lines[2]);
}

// ── Mini rail sessions (ICH-752) ──

/// A peer with one tab per `(Zellij position, status)`, each holding one
/// pane (ids 10, 11, …); its attention count follows the pending tabs.
fn mini_peer_entry(name: &str, tabs: &[(Option<usize>, &str)]) -> BadgeEntry {
    use crate::sessions::{SummaryPane, SummaryTab};
    let mut peer = badge_entry(name, false, 0, 0, None, false);
    peer.tabs = tabs
        .iter()
        .enumerate()
        .map(|(i, &(position, status))| SummaryTab {
            position,
            name: format!("t{i}"),
            panes: vec![SummaryPane {
                pane_id: Some(10 + i as u32),
                kind: "claude".into(),
                status: status.into(),
                label: "x".into(),
                ..Default::default()
            }],
            ..Default::default()
        })
        .collect();
    peer.attention = tabs.iter().filter(|&&(_, status)| status == "pending").count();
    peer
}

/// `alpha`, a peer sorting before the current session (an idle tab at
/// Zellij position 1, a pending one at 4); `work`, the current one; `zeta`, a
/// folded peer with one pane waiting.
fn mini_badge() -> Vec<BadgeEntry> {
    let mut zeta = badge_entry("zeta", false, 0, 1, Some(2), false);
    zeta.collapsed = true;
    vec![
        mini_peer_entry("alpha", &[(Some(1), "idle"), (Some(4), "pending")]),
        badge_entry("work", true, 0, 0, None, false),
        zeta,
    ]
}

fn mini_tree_opts(width: usize, height: usize) -> RenderOpts {
    RenderOpts { width, badge: mini_badge(), session_tree: true, ..mini_opts(height) }
}

/// Criteria 1–4: under `»` the sessions in the full rail's order, each with
/// its title, one rule between two; a peer's tab lines are `NN ●` at the
/// tab's Zellij position; a folded peer ends its title in its counts' glyph.
#[test]
fn mini_shows_the_sessions_in_the_full_rail_order() {
    let (i, p) = (Status::Idle.glyph_for(GlyphSet::Plain), Status::Pending.glyph_for(GlyphSet::Plain));
    let rows = rows_of(&[Status::Idle, Status::Idle]);
    let rail = render_rail(&rows, &mini_tree_opts(3, 20));
    assert_eq!(strip_sgr(&rail.ansi), format!(" »\nalp\n 2{i}\n 5{p}\n───\nwor\n 1{i}\n 2{i}\n───\nze{p}"));
    assert_eq!(rail.line_count(), rail.targets.len(), "lockstep");
    let session = |name: &str, tab_position: Option<usize>, pane_id: Option<u32>| {
        Some(RailTarget { pane_id, ..RailTarget::for_session(name.into(), tab_position) })
    };
    assert_eq!(rail.target_at_line(1), session("alpha", None, None), "a peer title switches to the peer");
    assert_eq!(rail.target_at_line(3), session("alpha", None, Some(11)), "a peer tab line focuses its pane");
    assert_eq!(rail.target_at_line(4), None, "a rule is click-inert");
    assert_eq!(rail.target_at_line(5), None, "the current title is click-inert");
    assert_eq!(rail.target_at_line(6), Some(target_for_row(&rows[0])));
    assert_eq!(rail.target_at_line(9), session("zeta", Some(2), None));
}

#[test]
fn snapshot_mini_sessions() {
    let mut rows = rows_of(&[Status::Idle, Status::Running, Status::Idle]);
    rows[1].active = true;
    insta::assert_snapshot!("mini_sessions", grid(&render(&rows, &mini_tree_opts(3, 12)), 3));
}

/// Criterion 5: the local tabs first. With N local tabs and S sessions, a
/// mini of 1 + N + S + (S - 1) rows holds `»`, every title and rule and every
/// local tab, and no peer tab line; a row less, today's face. A row more
/// goes to the peer's live tab first.
#[test]
fn mini_sessions_come_in_only_when_every_title_fits_after_the_local_tabs() {
    let (i, p) = (Status::Idle.glyph_for(GlyphSet::Plain), Status::Pending.glyph_for(GlyphSet::Plain));
    let rows = rows_of(&[Status::Idle, Status::Idle]);
    let tree = |height| strip_sgr(&render(&rows, &mini_tree_opts(3, height)));
    let today = |height| strip_sgr(&render(&rows, &RenderOpts { width: 3, ..mini_opts(height) }));
    let exact = 1 + 2 + 3 + 2;
    assert_eq!(
        tree(exact),
        format!(" »\nal{p}\n───\nwor\n 1{i}\n 2{i}\n───\nze{p}"),
        "no peer tab line: alpha's title takes the glyph of the waiting tab it cannot show"
    );
    assert_eq!(tree(exact - 1), today(exact - 1), "a row less: today's face");
    assert_eq!(tree(exact + 1), format!(" »\nalp\n 5{p}\n───\nwor\n 1{i}\n 2{i}\n───\nze{p}"), "the live tab first");
}

/// The sessions need every local tab on the mini (no `+N`): with a fold in
/// the local tabs no title comes in, so a taller mini never takes the
/// titles away.
#[test]
fn a_taller_mini_never_takes_the_sessions_away() {
    let mut statuses = vec![Status::Running];
    statuses.extend([Status::Idle; 9]);
    for rows in [rows_of(&statuses), rows_of(&[Status::Idle, Status::Pending])] {
        let titled = |height| strip_sgr(&render(&rows, &mini_tree_opts(3, height))).contains("wor");
        let first = (0..40).find(|&h| titled(h)).expect("the sessions come in at some height");
        assert!((first..40).all(titled), "from height {first} on");
        assert!(rows.len() < first, "never with a `+N`");
    }
}

/// Criterion 3: a tab only the items know (no preview yet, a failed one, or
/// a tab the preview does not list) has no Zellij position: `?`.
#[test]
fn mini_peer_tab_with_no_zellij_position_shows_a_question_mark() {
    let p = Status::Pending.glyph_for(GlyphSet::Plain);
    let rows = rows_of(&[Status::Idle]);
    for (width, line) in [(3, format!(" ?{p}")), (4, format!(" ? {p}"))] {
        let mut badge = mini_badge();
        badge[0] = mini_peer_entry("alpha", &[(None, "pending")]);
        let plain = strip_sgr(&render(&rows, &RenderOpts { badge, ..mini_tree_opts(width, 20) }));
        assert_eq!(plain.lines().nth(2), Some(line.as_str()), "width {width}: {plain}");
    }
}

/// A peer title ends in its counts' glyph only while a counted line of the
/// peer is off the mini: folded, or cut by the height. At 4 columns a space
/// sits before the glyph.
#[test]
fn mini_peer_title_takes_its_glyph_only_while_a_counted_line_is_off_screen() {
    let (p, r) = (Status::Pending.glyph_for(GlyphSet::Plain), Status::Running.glyph_for(GlyphSet::Plain));
    let rows = rows_of(&[Status::Idle]);
    let last = |zeta: BadgeEntry, width| {
        let mut badge = mini_badge();
        badge[2] = zeta;
        let plain = strip_sgr(&render(&rows, &RenderOpts { badge, ..mini_tree_opts(width, 20) }));
        plain.lines().last().unwrap().to_string()
    };
    let folded = |running, attention| BadgeEntry {
        collapsed: true,
        ..badge_entry("zeta", false, running, attention, None, false)
    };
    assert_eq!(last(folded(0, 1), 4), format!("ze {p}"));
    assert_eq!(last(folded(2, 0), 3), format!("ze{r}"), "running alone");
    assert_eq!(last(folded(0, 0), 3), "zet", "nothing counted");
    assert_eq!(last(mini_peer_entry("zeta", &[(Some(0), "pending")]), 3), format!(" 1{p}"), "shown: no glyph");
    // A counted item past the tree's caps (`MAX_TABS`, `MAX_PANES_PER_TAB`)
    // never shows: its count alone lights the glyph.
    let past_caps = BadgeEntry { attention: 1, ..mini_peer_entry("zeta", &[(Some(0), "idle")]) };
    let mut badge = mini_badge();
    badge[2] = past_caps;
    let plain = strip_sgr(&render(&rows, &RenderOpts { badge, ..mini_tree_opts(3, 20) }));
    assert!(plain.contains(&format!("\nze{p}\n")), "{plain}");
}

/// Only counted lines light a peer title's glyph, like the counts it comes
/// from: a Done tab cut off leaves none, a cut Running tab does.
#[test]
fn a_done_tab_off_the_mini_lights_no_glyph() {
    let r = Status::Running.glyph_for(GlyphSet::Plain);
    let rows = rows_of(&[Status::Idle]);
    // Height 9: `»`, three titles, two rules, one local tab, one line for
    // alpha's live tab and one for zeta's first tab.
    let title = |tabs: &[(Option<usize>, &str)]| {
        let mut badge = mini_badge();
        badge[2] = BadgeEntry { running: 1, ..mini_peer_entry("zeta", tabs) };
        let plain = strip_sgr(&render(&rows, &RenderOpts { badge, ..mini_tree_opts(3, 9) }));
        plain.lines().find(|l| l.starts_with("ze")).unwrap_or_else(|| panic!("{plain}")).to_string()
    };
    assert_eq!(title(&[(Some(0), "running"), (Some(1), "done")]), "zet", "the Done tab is cut");
    assert_eq!(title(&[(Some(0), "done"), (Some(1), "running")]), format!("ze{r}"), "the Running tab is cut");
}

/// Criteria 6 and 9: from 3 columns on every line fits the width, the click
/// map stays line for line, and no rule ends the mini; narrower, today's
/// face.
#[test]
fn mini_sessions_fit_the_width_keep_lockstep_and_never_end_on_a_rule() {
    let rows = rows_of(&[Status::Running, Status::Idle, Status::Pending]);
    for width in 0..7 {
        for height in 0..24 {
            let opts = mini_tree_opts(width, height);
            let rail = render_rail(&rows, &opts);
            let at = format!("width {width}, height {height}");
            assert_eq!(rail.line_count(), rail.targets.len(), "{at}");
            assert!(rail.line_count() <= height, "{at}");
            if width < MINI_TREE_MIN_COLS {
                let today = render_rail(&rows, &RenderOpts { session_tree: false, ..opts.clone() });
                assert_eq!(rail.ansi, today.ansi, "{at}: today's face");
                continue;
            }
            let plain = strip_sgr(&rail.ansi);
            assert!(plain.lines().all(|l| UnicodeWidthStr::width(l) <= width), "{at}: {plain}");
            assert!(!plain.lines().last().is_some_and(|l| l.starts_with('─')), "{at}: {plain}");
        }
    }
}

prop_compose! {
    /// A peer for the mini: a short name (CJK too), up to 4 tabs of any
    /// state, each with or without a Zellij position, folded or not.
    fn arb_mini_peer()(
        name in "[a-z\u{4e00}-\u{4e10}]{1,6}",
        tabs in proptest::collection::vec(
            (
                proptest::option::of(0usize..120),
                proptest::sample::select(vec!["idle", "running", "pending", "done", "error"]),
            ),
            0..5,
        ),
        collapsed in any::<bool>(),
        running in 0usize..3,
    ) -> BadgeEntry {
        let mut peer = mini_peer_entry(&name, &tabs);
        peer.collapsed = collapsed;
        peer.running = running;
        peer
    }
}

proptest! {
    /// ICH-752: with any sessions, from 3 columns on, the mini keeps every
    /// line in the width and the height, its click map line for line, no
    /// rule last, and a row more never takes the sessions away.
    #[test]
    fn mini_sessions_hold_their_bounds_and_never_leave_a_taller_mini(
        rows in arb_rows(),
        peers in proptest::collection::vec(arb_mini_peer(), 1..4),
        at in 0usize..4,
        width in 3usize..8,
        height in 0usize..30,
    ) {
        let mut badge = peers;
        badge.insert(at.min(badge.len()), badge_entry("工work", true, 0, 0, None, false));
        let opts = |height| RenderOpts { width, badge: badge.clone(), session_tree: true, ..mini_opts(height) };
        let rail = render_rail(&rows, &opts(height));
        prop_assert_eq!(rail.line_count(), rail.targets.len());
        prop_assert!(rail.line_count() <= height);
        let plain = strip_sgr(&rail.ansi);
        for line in plain.lines() {
            prop_assert!(UnicodeWidthStr::width(line) <= width, "{:?} wider than {}", line, width);
        }
        prop_assert!(!plain.lines().last().is_some_and(|l| l.starts_with('─')), "{}", plain);
        let sessions = |height| {
            let opts = opts(height);
            render(&rows, &opts) != render(&rows, &RenderOpts { session_tree: false, ..opts.clone() })
        };
        prop_assert!(!sessions(height) || sessions(height + 1), "height {} shows the sessions, {} not", height, height + 1);
    }
}

/// Criterion 10: with the tree off, or one session, the mini is today's.
#[test]
fn mini_with_the_tree_off_or_one_session_is_todays_face() {
    let rows = rows_of(&[Status::Idle, Status::Pending]);
    for height in [2, 5, 20] {
        let today = render(&rows, &mini_opts(height));
        assert_eq!(render(&rows, &RenderOpts { badge: mini_badge(), ..mini_opts(height) }), today, "tree off");
        let solo = vec![badge_entry("work", true, 0, 0, None, false)];
        let one = RenderOpts { badge: solo, session_tree: true, ..mini_opts(height) };
        assert_eq!(render(&rows, &one), today, "one session");
    }
}

/// Criterion 2 and the cycle: the current title wears the active tab's
/// spine color; a peer picked by the cycle goes bold accent.
#[test]
fn mini_titles_take_the_spine_color_and_the_cycle_bold() {
    let mut rows = rows_of(&[Status::Pending]);
    rows[0].active = true;
    // A truecolor theme: a title painted with `Role::ansi()` instead of
    // `opts.hues` would not match (memory/lezioni.md, ICH-702 review).
    let opts = RenderOpts { hues: Rc::new(truecolor_palette().hues()), ..mini_tree_opts(3, 20) };
    let spine = opts.hues.sgr(spine_role(Status::Pending));
    let accent = opts.hues.sgr(Role::Accent);
    assert!(spine != spine_role(Status::Pending).ansi() && accent != Role::Accent.ansi(), "setup: theme hues");
    let line = |opts: &RenderOpts, text: &str| {
        let ansi = render(&rows, opts);
        ansi.lines().find(|l| strip_sgr(l) == text).map(str::to_string).unwrap_or_else(|| panic!("{text:?}: {ansi:?}"))
    };
    let selected = |i: usize| {
        let mut badge = mini_badge();
        badge[i].selected = true;
        RenderOpts { badge, ..opts.clone() }
    };
    let work = line(&opts, "wor");
    assert!(work.contains(spine), "{work:?}");
    let work_selected = line(&selected(1), "wor");
    assert!(work_selected.contains(spine) && work_selected != work, "bold, same color: {work_selected:?}");
    let ze = format!("ze{}", Status::Pending.glyph_for(GlyphSet::Plain));
    let zeta = line(&selected(2), &ze);
    assert!(zeta.contains(accent), "{zeta:?}");
    assert_ne!(zeta, line(&opts, &ze), "bold");
}

// ── Full header `«` (ICH-494) ──

fn toggle_opts(width: usize, density: Density) -> RenderOpts {
    RenderOpts { sidebar_toggle: true, density, height: 10, ..ro(width, 0) }
}

#[test]
fn snapshot_header_toggle_compact() {
    let rows = scenario_canonical();
    let opts = RenderOpts { height: 6, ..toggle_opts(30, Density::Compact) };
    insta::assert_snapshot!("header_toggle_compact", grid(&render(&rows, &opts), 30));
}

#[test]
fn snapshot_header_toggle_comfortable() {
    let rows = scenario_canonical();
    let opts = RenderOpts { height: 12, ..toggle_opts(30, Density::Comfortable) };
    insta::assert_snapshot!("header_toggle_comfortable", grid(&render(&rows, &opts), 30));
}

#[test]
fn snapshot_header_toggle_cards() {
    let rows = scenario_canonical();
    let opts = RenderOpts { height: 14, ..toggle_opts(30, Density::Cards) };
    insta::assert_snapshot!("header_toggle_cards", grid(&render(&rows, &opts), 30));
}

#[test]
fn snapshot_header_toggle_narrow_with_census_and_badge() {
    let rows = scenario_canonical();
    let opts = RenderOpts { height: 8, ..toggle_opts(14, Density::Compact) };
    insta::assert_snapshot!("header_toggle_narrow_census_badge", grid(&render(&rows, &opts), 14));
}

#[test]
fn header_toggle_hotspot_is_the_last_cell_and_header_off_has_none() {
    let rows = scenario_canonical();
    for density in [Density::Compact, Density::Comfortable, Density::Cards] {
        let rail = render_rail(&rows, &toggle_opts(30, density));
        assert_eq!(rail.hotspot_at(0, 29), Some(HotspotAction::ToggleSidebar), "{density:?}");
        assert_eq!(rail.hotspot_at(0, 28), None, "{density:?}");
        assert_eq!(rail.target_at_line(0), None, "{density:?}");
        let title = strip_sgr(rail.ansi.lines().next().unwrap());
        assert!(title.ends_with(" «") && visible_width(&title) == 30, "{title:?}");
    }
    let off = render_rail(&rows, &RenderOpts { header: false, ..toggle_opts(30, Density::Compact) });
    assert!(!strip_sgr(&off.ansi).contains('«'));
    assert!(
        (0..off.line_count()).all(|l| off.hotspot_at(l as isize, 29).is_none_or(|a| a != HotspotAction::ToggleSidebar))
    );
}

#[test]
fn header_without_toggle_is_unchanged() {
    let rows = scenario_canonical();
    for density in [Density::Compact, Density::Comfortable, Density::Cards] {
        let off = RenderOpts { sidebar_toggle: false, ..toggle_opts(30, density) };
        let on = toggle_opts(30, density);
        let (off, on) = (render_rail(&rows, &off), render_rail(&rows, &on));
        assert!(!strip_sgr(&off.ansi).contains('«'));
        // Only the title line differs; everything below it is byte-identical.
        assert_eq!(off.ansi.split_once('\n').unwrap().1, on.ansi.split_once('\n').unwrap().1);
    }
}

// ── Tab lines (`tab_separator`, ICH-749) ──

/// `opts` with truecolor hues, so a tab line (`Hues::tab_rule`) is told apart
/// from the session rule (`Role::Muted`) by its color alone.
fn tab_line_palette(opts: RenderOpts) -> RenderOpts {
    RenderOpts { hues: Rc::new(truecolor_palette().hues()), ..opts }
}

/// The row indexes of the tab lines in `rail`.
fn tab_line_rows(rail: &RenderedRail, opts: &RenderOpts) -> Vec<usize> {
    let seg = format!("{}{}", opts.hues.tab_rule(), "─".repeat(opts.width));
    rail.ansi.split('\n').enumerate().filter(|(_, l)| l.contains(&seg)).map(|(i, _)| i).collect()
}

fn idle_tabs(n: u32) -> Vec<TabRow> {
    (1..=n).map(|i| tab(i, format!("t{i}"), display(Status::Idle, 0, 0, None))).collect()
}

/// A peer expanded under the current session `work`, with `tabs` tabs of
/// one pane each in `status`.
fn badge_with_peer(tabs: usize, status: Status) -> Vec<BadgeEntry> {
    let mut peer = peer_with_tree("zeta", tabs, 1);
    for pane in peer.tabs.iter_mut().flat_map(|t| t.panes.iter_mut()) {
        pane.status = status.as_wire().into();
    }
    vec![badge_entry("work", true, 0, 0, None, false), peer]
}

/// Criterion 6, first case: in compact, N one-line tabs and a body (the rows
/// under the header less the footer's) of 2N-2 rows draw no line; 2N-1 rows
/// draw all N-1.
#[test]
fn compact_tab_lines_need_a_row_each_past_the_footer() {
    use crate::config::Density;
    for n in 2..=5u32 {
        let rows = idle_tabs(n);
        let base = RenderOpts { tab_separator: true, ..ro_full(30, 0, Density::Compact, GlyphSet::Plain) };
        let footer = footer_len(&base);
        for (body, lines) in [(2 * n - 2, 0), (2 * n - 1, n - 1)] {
            let opts = RenderOpts { height: 2 + body as usize + footer, ..base.clone() };
            let rail = render_rail(&rows, &opts);
            let text = grid(&rail.ansi, 30);
            assert_eq!(tab_line_rows(&rail, &opts).len(), lines as usize, "n={n} body={body}:\n{text}");
            for i in 1..=n {
                assert!(text.contains(&format!(" t{i}")), "n={n} body={body}: tab {i} shows:\n{text}");
            }
            assert!(!text.contains("idle ▾"), "n={n} body={body}: no idle strip:\n{text}");
            assert!(text.contains("alt-[n] jump"), "n={n} body={body}: the whole footer stays:\n{text}");
        }
    }
}

/// Criterion 6, second case: a peer with two tabs, each with a waiting pane,
/// and 4 rows for its tree shows its 4 content rows and no line; with 5 rows
/// the line comes.
#[test]
fn a_peer_tree_takes_its_tab_line_only_with_a_row_past_its_content() {
    use crate::config::Density;
    let rows = idle_tabs(1);
    let base = RenderOpts {
        badge: badge_with_peer(2, Status::Pending),
        session_tree: true,
        ..tab_line_palette(ro_full(30, 0, Density::Compact, GlyphSet::Plain))
    };
    let peer_rows = |rail: &RenderedRail| {
        rail.targets.iter().filter(|t| t.as_ref().is_some_and(|t| t.session.as_deref() == Some("zeta"))).count()
    };
    // The lowest height where the heading and all 4 tree rows show.
    let h = (1..60)
        .find(|&height| peer_rows(&render_rail(&rows, &RenderOpts { height, ..base.clone() })) == 5)
        .expect("the whole tree fits at some height");
    for (height, lines) in [(h, 0), (h + 1, 1)] {
        let opts = RenderOpts { height, tab_separator: true, ..base.clone() };
        let rail = render_rail(&rows, &opts);
        let text = grid(&rail.ansi, 30);
        assert_eq!(peer_rows(&rail), 5, "height {height}: heading + 4 tree rows:\n{text}");
        assert_eq!(tab_line_rows(&rail, &opts).len(), lines, "height {height}:\n{text}");
    }
}

/// Criteria 5–7 at every height: a tab line never costs a content row (the
/// footer included), sits between two rows of one section with a row under
/// it, is click-inert, and a section has all its lines or none.
#[test]
fn tab_lines_give_way_to_every_content_row_at_every_height() {
    use crate::config::Density;
    let mut above = peer_with_tree("alpha", 3, 1);
    above.tabs[1].panes[0].status = Status::Idle.as_wire().into();
    let mut below = peer_with_tree("zeta", 2, 2);
    below.tabs[0].panes[1].status = Status::Pending.as_wire().into();
    let badge = vec![above, badge_entry("work", true, 0, 0, None, false), below];
    let local = scenario_canonical();
    // (density, section) pairs that drew their lines at some height, so the
    // checks below are not vacuous.
    let mut drew = std::collections::BTreeSet::new();
    let content = |rail: &RenderedRail, lines: &[usize]| -> Vec<(String, Option<RailTarget>)> {
        let text: Vec<&str> = rail.ansi.split('\n').collect();
        (0..rail.line_count())
            .filter(|i| !lines.contains(i) && !strip_sgr(text[*i]).trim().is_empty())
            .map(|i| (strip_sgr(text[i]), rail.targets[i].clone()))
            .collect()
    };
    for density in [Density::Compact, Density::Comfortable, Density::Cards] {
        for tree in [false, true] {
            for rows in [&local[..2], &local[..]] {
                for height in 1..=48 {
                    let off = RenderOpts {
                        height,
                        badge: badge.clone(),
                        session_tree: tree,
                        ..tab_line_palette(ro_full(32, 0, density, GlyphSet::Plain))
                    };
                    let on = RenderOpts { tab_separator: true, ..off.clone() };
                    let (a, b) = (render_rail(rows, &off), render_rail(rows, &on));
                    let case = format!("{density:?} tree={tree} tabs={} height={height}", rows.len());
                    let shown = grid(&b.ansi, 32);
                    assert!(b.line_count() <= height, "{case}: fits:\n{shown}");
                    assert_eq!(b.line_count(), b.targets.len(), "{case}: lockstep");
                    let lines = tab_line_rows(&b, &on);
                    assert_eq!(content(&a, &[]), content(&b, &lines), "{case}: same content rows:\n{shown}");
                    let session = |i: usize| b.targets[i].as_ref().map(|t| t.session.clone());
                    for &r in &lines {
                        assert!(b.targets[r].is_none() && b.hotspots[r].is_none(), "{case}: row {r} click-inert");
                        assert!(r > 0 && r + 1 < b.line_count(), "{case}: row {r} inside the rail:\n{shown}");
                        assert!(
                            session(r - 1).is_some() && session(r - 1) == session(r + 1),
                            "{case}: row {r} between two rows of one section:\n{shown}"
                        );
                    }
                    // All or none, per section: the local cards (tab
                    // positions, session-less targets) and each peer tree
                    // (its tab rows: indented under the heading, with no
                    // `├`/`└` in column 2 — that is a pane row).
                    let text: Vec<String> = b.ansi.split('\n').map(strip_sgr).collect();
                    let local_tabs = (0..b.line_count())
                        .filter(|&i| {
                            let local = |i: usize| b.targets[i].as_ref().filter(|t| t.session.is_none());
                            local(i).is_some()
                                && (i == 0 || local(i - 1).map(|t| t.tab_position) != local(i).map(|t| t.tab_position))
                        })
                        .count();
                    let sections = [None, Some("alpha"), Some("zeta")];
                    for name in sections {
                        let in_section = |i: usize| session(i) == Some(name.map(String::from));
                        let tabs = match name {
                            None => local_tabs,
                            Some(_) => (0..b.line_count())
                                .filter(|&i| {
                                    in_section(i)
                                        && text[i].starts_with("  ")
                                        && !matches!(text[i].chars().nth(2), Some('├' | '└'))
                                })
                                .count(),
                        };
                        let drawn = lines.iter().filter(|&&r| in_section(r + 1)).count();
                        if drawn > 0 {
                            drew.insert((format!("{density:?}"), name));
                        }
                        assert!(
                            drawn == 0 || drawn + 1 == tabs,
                            "{case}: section {name:?} has {drawn} lines for {tabs} tabs:\n{shown}"
                        );
                    }
                }
            }
        }
        for name in [None, Some("alpha"), Some("zeta")] {
            assert!(
                drew.contains(&(format!("{density:?}"), name)),
                "{density:?}: section {name:?} never drew its lines"
            );
        }
    }
}

#[test]
fn snapshot_tab_lines_in_every_density() {
    use crate::config::Density;
    for (density, name) in [
        (Density::Compact, "tab_lines_compact_grid"),
        (Density::Comfortable, "tab_lines_comfortable_grid"),
        (Density::Cards, "tab_lines_cards_grid"),
    ] {
        let opts = RenderOpts { tab_separator: true, ..ro_full(30, 22, density, GlyphSet::Plain) };
        insta::assert_snapshot!(name, grid(&render(&scenario_canonical(), &opts), 30));
    }
}

#[test]
fn snapshot_tab_lines_in_a_peer_tree() {
    use crate::config::Density;
    let opts = RenderOpts {
        badge: badge_with_peer(3, Status::Running),
        session_tree: true,
        tab_separator: true,
        ..ro_full(30, 22, Density::Compact, GlyphSet::Plain)
    };
    insta::assert_snapshot!("tab_lines_peer_tree_grid", grid(&render(&idle_tabs(2), &opts), 30));
}

/// Criterion 4: the tab line wears `Hues::tab_rule`, the line between two
/// sessions stays `Role::Muted`.
#[test]
fn tab_lines_wear_their_own_hue_and_the_session_rule_stays_muted() {
    use crate::config::Density;
    let opts = RenderOpts {
        height: 40,
        badge: badge_with_peer(2, Status::Running),
        session_tree: true,
        tab_separator: true,
        ..tab_line_palette(ro_full(32, 0, Density::Compact, GlyphSet::Plain))
    };
    assert_ne!(opts.hues.tab_rule(), opts.hues.sgr(Role::Muted));
    let rail = render_rail(&idle_tabs(2), &opts);
    assert_eq!(tab_line_rows(&rail, &opts).len(), 2, "one local, one in the peer tree:\n{}", grid(&rail.ansi, 32));
    let session_rule = format!("{}{}", opts.hues.sgr(Role::Muted), "─".repeat(32));
    assert_eq!(rail.ansi.matches(&session_rule).count(), 1, "the one line between the two sessions");
}

/// Criterion 8: the mini rail is the same with the tab line on.
#[test]
fn the_mini_rail_ignores_tab_lines() {
    let rows = scenario_canonical();
    for height in [3, 6, 20] {
        let off = RenderOpts { mini: true, height, ..ro(4, 0) };
        let on = RenderOpts { tab_separator: true, ..off.clone() };
        assert_eq!(render(&rows, &off), render(&rows, &on), "height {height}");
    }
}

// ── ICH-761: the session tree's indent (B2) ─────────────────────────────────

/// Every raw line of `rail` whose target is a local card (`session: None`).
fn local_card_raw(rail: &RenderedRail) -> Vec<&str> {
    rail.ansi
        .split('\n')
        .zip(&rail.targets)
        .filter(|(_, t)| t.as_ref().is_some_and(|t| t.session.is_none()))
        .map(|(l, _)| l)
        .collect()
}

/// [`local_card_raw`] stripped and right-trimmed (Cards pads its bands).
fn local_card_lines(rail: &RenderedRail) -> Vec<String> {
    local_card_raw(rail).into_iter().map(|l| strip_sgr(l).trim_end().to_string()).collect()
}

/// The stripped lines of peer `name`'s tree in `rail`: its heading (the
/// `ToggleSession` line) left out, right-trimmed.
fn peer_tree_text(rail: &RenderedRail, name: &str) -> Vec<String> {
    rail.ansi
        .split('\n')
        .zip(rail.targets.iter().zip(&rail.hotspots))
        .filter(|(_, (t, h))| {
            t.as_ref().is_some_and(|t| t.session.as_deref() == Some(name))
                && !matches!(h, Some((_, HotspotAction::ToggleSession { .. })))
        })
        .map(|(l, _)| strip_sgr(l).trim_end().to_string())
        .collect()
}

/// An active tab whose roster has every indented line kind: an agent with
/// background tasks (`├`, the `│` continuation, a `┊ +N more`), a pane
/// waiting on a program (the `✓` hotspot), idle panes, and `+2 more` past
/// `MAX_PANE_LINES`; then an idle tab.
fn indent_rows() -> Vec<TabRow> {
    let mut panes = vec![task_agent(1, Kind::Claude), pe(2, Kind::Codex, Status::Pending, "approve?")];
    panes.extend((3..=8).map(|id| pe(id, Kind::Other, Status::Idle, "sh")));
    vec![
        TabRow { active: true, ..tab(1, "team", display_multi(panes)) },
        tab(2, "notes", display(Status::Idle, 0, 0, None)),
    ]
}

/// The current session `work` between an expanded peer above it and one
/// below it, as the session tree draws them.
fn indent_badge() -> Vec<BadgeEntry> {
    let mut alpha = peer_with_tree("alpha", 2, 2);
    alpha.tabs[1].panes[0].status = Status::Pending.as_wire().into();
    vec![alpha, badge_entry("work", true, 0, 0, None, false), peer_with_every_status()]
}

/// Criteria 1–2: a peer's tab line draws its glyph at column 2 with no
/// connector, a pane line its connector at column 2 and its glyph at column
/// 4, in every density with the tab line on and off.
#[test]
fn b2_peer_tree_columns_in_every_density() {
    use crate::config::Density;
    let badge = vec![badge_entry("work", true, 0, 0, None, false), peer_with_tree("zeta", 2, 2)];
    let expected = ["  ⠋ t0", "  ├ ⠋ ✳ a0.0", "  └ ⠋ ✳ a0.1", "  ⠋ t1", "  ├ ⠋ ✳ a1.0", "  └ ⠋ ✳ a1.1"];
    for density in [Density::Compact, Density::Comfortable, Density::Cards] {
        for tab_separator in [false, true] {
            let opts = RenderOpts {
                badge: badge.clone(),
                session_tree: true,
                tab_separator,
                ..ro_full(32, 60, density, GlyphSet::Plain)
            };
            let rail = render_rail(&idle_tabs(1), &opts);
            let case = format!("{density:?} tab_separator {tab_separator}:\n{}", grid(&rail.ansi, 32));
            assert_eq!(peer_tree_text(&rail, "zeta"), expected, "{case}");
            let text: Vec<String> = rail.ansi.split('\n').map(|l| strip_sgr(l).trim_end().to_string()).collect();
            let t1 = text.iter().position(|l| l == "  ⠋ t1").expect("t1 drawn");
            let rule = "─".repeat(32);
            assert_eq!(text[t1 - 1] == rule, tab_separator, "{case}");
        }
    }
}

/// Criterion 2: a cut keeps `└` on the last pane line it shows of a tab.
#[test]
fn b2_a_cut_peer_tab_ends_its_panes_on_an_elbow() {
    let lines = render_peer_children(&peer_with_tree("p", 1, 3), 3, false, &ro(36, 0));
    let text: Vec<String> = lines.iter().map(|l| strip_sgr(&l.text).trim_end().to_string()).collect();
    assert_eq!(text, ["  ⠋ t0", "  ├ ⠋ ✳ a0.0", "  └ ⠋ ✳ a0.1"]);
}

/// Criterion 3: with the session tree a peer's `▸`/`▾` is accent, folded or
/// not, selected or not; its name keeps `idle_text` (bold accent while
/// selected); the current line keeps the active tab's spine color.
#[test]
fn b2_peer_fold_arrows_are_accent_and_the_current_one_wears_the_spine() {
    let hues = Rc::new(truecolor_palette().hues());
    let (accent, attention) = (hues.sgr(Role::Accent).to_string(), hues.sgr(Role::Attention).to_string());
    let mut alpha = badge_entry("alpha", false, 0, 0, None, false);
    alpha.collapsed = true;
    let mut beta = badge_entry("beta", false, 0, 0, None, true);
    beta.collapsed = true;
    let zeta = badge_entry("zeta", false, 0, 0, None, false);
    let zoe = badge_entry("zoe", false, 0, 0, None, true);
    let badge = vec![alpha, beta, badge_entry("work", true, 0, 0, None, false), zeta, zoe];
    let rows = vec![TabRow {
        active: true,
        ..tab(1, "local", display(Status::Pending, 0, 0, Some(pd("ask", Status::Pending))))
    }];
    let opts = RenderOpts { height: 40, session_tree: true, badge, hues, ..ro(32, 0) };
    let idle = tc_fg(opts.theme.idle_text);
    for (name, arrow, label) in [
        ("alpha", "▸", Seg::new(&idle, "alpha")),
        ("beta", "▸", Seg::bold(&accent, "beta")),
        ("zeta", "▾", Seg::new(&idle, "zeta")),
        ("zoe", "▾", Seg::bold(&accent, "zoe")),
    ] {
        let line = ansi_line_with(&rows, &opts, &format!("{name}\x1b"));
        assert!(line.starts_with(&format!("{} {label}", Seg::new(&accent, arrow))), "{name}: {line:?}");
    }
    let current = ansi_line_with(&rows, &opts, "work");
    assert!(
        current.starts_with(&format!("{} {}", Seg::new(&attention, "▾"), Seg::new(&attention, "work"))),
        "{current:?}"
    );
}

/// The tree off keeps a peer's alignment space in `idle_text`: the one piece
/// of `render_session_badge` the badge without the tree shares, byte for byte.
#[test]
fn b2_a_peer_line_without_the_tree_keeps_its_bytes() {
    let opts = ro(24, 0);
    let idle = tc_fg(opts.theme.idle_text);
    let entries = vec![
        badge_entry("work", true, 0, 0, None, false),
        badge_entry("alpha", false, 0, 0, None, false),
        badge_entry("beta", false, 0, 0, None, true),
    ];
    let lines = render_session_badge(&entries, &opts, Role::Accent);
    assert_eq!(lines[1].text, format!("{} {}\n", Seg::new(&idle, " "), Seg::new(&idle, "alpha")));
    assert_eq!(lines[2].text, format!("{} {}\n", Seg::new(&idle, " "), Seg::bold(Role::Accent.ansi(), "beta")));
}

/// Criterion 4: under the current heading every card line moves its text one
/// column right of the spine — the tab line's glyph to column 2, a pane's
/// connector to column 2 and glyph to column 4, `+N more` and the task
/// lines' `│ ┊` with them — in every density.
#[test]
fn b2_local_cards_indent_under_the_current_heading() {
    use crate::config::Density;
    for density in [Density::Compact, Density::Comfortable, Density::Cards] {
        let opts =
            RenderOpts { badge: indent_badge(), session_tree: true, ..ro_full(40, 80, density, GlyphSet::Plain) };
        let rail = render_rail(&indent_rows(), &opts);
        let lines = local_card_lines(&rail);
        let case = format!("{density:?}:\n{}", grid(&rail.ansi, 40));
        let expected_starts = [
            "▌ ◆ 1 team",
            "▌ ├ ⠋ ✳ fix the flaky e2e retries",
            "▌ │ ┊ ⠋ Run the full",
            "▌ │ ┊ ✗ lint",
            "▌ │ ┊ +2 more",
            "▌ ├ ◆ ❉ approve?",
            "▌ ├ ○ ⦿ sh",
            "▌ ├ ○ ⦿ sh",
            "▌ ├ ○ ⦿ sh",
            "▌ ├ ○ ⦿ sh",
            "▌ └ +2 more",
            "  ○ 2 notes",
        ];
        assert_eq!(lines.len(), expected_starts.len(), "{case}");
        for (line, start) in lines.iter().zip(expected_starts) {
            assert!(line.starts_with(start), "{line:?} should start with {start:?}\n{case}");
        }
        assert!(lines[0].ends_with('✓'), "the tab line keeps its hotspot\n{case}");
    }
    // The idle strip under them starts at column 2.
    let opts =
        RenderOpts { badge: indent_badge(), session_tree: true, ..ro_full(32, 10, Density::Compact, GlyphSet::Plain) };
    let text = grid(&render(&idle_tabs(12), &opts), 32);
    assert!(text.lines().any(|l| l.starts_with("  +") && l.contains("idle ▾")), "{text}");
}

/// Criterion 5: until the own session is known no heading tops the cards, so
/// they draw exactly as with the tree off (glyph at column 1).
#[test]
fn b2_cards_do_not_indent_without_the_own_heading() {
    let mut zeta = peer_with_every_status();
    zeta.collapsed = true;
    let badge = vec![peer_with_tree("alpha", 1, 1), zeta];
    let off = RenderOpts { badge, ..ro(40, 80) };
    let on = RenderOpts { session_tree: true, ..off.clone() };
    let rows = indent_rows();
    let lines = local_card_lines(&render_rail(&rows, &on));
    assert!(lines[0].starts_with("▌◆ 1 team") && lines.last().unwrap().starts_with(" ○ 2 notes"), "{lines:?}");
    let (on, off) = (render_rail(&rows, &on), render_rail(&rows, &off));
    assert_eq!(local_card_raw(&on), local_card_raw(&off));
}

/// Criteria 6–7 with the title drawn: no line past the width at any width,
/// lockstep, every fold button at column 0, and no debug_assert along the
/// way, in every density with the tab line on and off.
#[test]
fn b2_an_indented_rail_fits_every_width() {
    use crate::config::Density;
    let mut rows = indent_rows();
    rows.extend((3..=14).map(idle_row));
    let mut seen = std::collections::BTreeSet::new();
    for density in [Density::Compact, Density::Comfortable, Density::Cards] {
        for tab_separator in [false, true] {
            for height in [10, 24, 90] {
                for width in 0..=40 {
                    let opts = RenderOpts {
                        badge: indent_badge(),
                        session_tree: true,
                        tab_separator,
                        ..ro_full(width, height, density, GlyphSet::Plain)
                    };
                    let rail = render_rail(&rows, &opts);
                    let case = format!("{density:?} sep {tab_separator} height {height} width {width}");
                    assert_eq!(rail.line_count(), rail.targets.len(), "{case}: lockstep");
                    assert_eq!(rail.line_count(), rail.hotspots.len(), "{case}: lockstep");
                    for line in rail.ansi.split('\n') {
                        assert!(visible_width(line) <= width, "{case}: {line:?} overflows");
                        let text = strip_sgr(line);
                        for (needle, tag) in [("idle ▾", "strip"), ("┊", "task"), ("└ +", "more")] {
                            if text.contains(needle) {
                                seen.insert(tag);
                            }
                        }
                    }
                    for (col, action) in rail.hotspots.iter().flatten() {
                        match action {
                            HotspotAction::ToggleSession { .. } => {
                                seen.insert("fold");
                                assert_eq!(*col, 0, "{case}: fold button off column 0")
                            }
                            HotspotAction::Acknowledge { .. } => {
                                seen.insert("ack");
                            }
                            HotspotAction::ToggleSidebar => {}
                        }
                    }
                }
            }
        }
    }
    assert_eq!(
        seen.into_iter().collect::<Vec<_>>(),
        ["ack", "fold", "more", "strip", "task"],
        "the sweep is not vacuous"
    );
}

/// Criterion 10: a Running service or remote session holds `■` — on a local
/// card, in a peer's tree and on the mini rail.
#[test]
fn a_steady_row_holds_the_filled_square_everywhere() {
    let server = PrimaryDetail { kind: Kind::Server, ..pd("npm run dev", Status::Running) };
    let rows = vec![tab(1, "dev", display(Status::Running, 0, 1, Some(server)))];
    let text = grid(&render(&rows, &ro(30, 0)), 30);
    assert!(text.contains(" ■ 1 dev") && text.contains("└ ■ "), "{text}");

    let peer = peer_with_panes(&[("remote", "running", "ssh prod")]);
    let lines: Vec<String> =
        render_peer_children(&peer, usize::MAX, false, &ro(30, 0)).iter().map(|l| strip_sgr(&l.text)).collect();
    assert_eq!(lines[0], "  ■ api\n");
    assert!(lines[1].starts_with("  └ ■ "), "{lines:?}");

    let mini = strip_sgr(&render(&rows, &mini_opts(10)));
    assert!(mini.contains(" 1 ■"), "the mini's local tab: {mini:?}");
    let mut alpha = mini_peer_entry("alpha", &[(Some(1), "running")]);
    alpha.tabs[0].panes[0].kind = "server".into();
    let opts = RenderOpts {
        width: 3,
        badge: vec![alpha, badge_entry("work", true, 0, 0, None, false)],
        session_tree: true,
        ..mini_opts(20)
    };
    assert!(strip_sgr(&render(&rows, &opts)).contains(" 2■"), "the mini's peer tab");
}
