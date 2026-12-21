use super::*;
use crate::attention::{NativePane, PaneAttention, Record, Source};
use crate::config::{Density, NamingMode};
use crate::radar_state::TabId;
use crate::rollup::TerminalPane;
use crate::status::{GlyphSet, Status};
use crate::test_fixtures::{pane, program_attention, set_status, tab};
use std::collections::{HashMap, HashSet};

/// The shared test config pins `spinner_fps` to 1: the cadence/timer-chain
/// suite is about the 1 Hz chain (`Cadence::Fast`), so sub-second frames are
/// opted into only by the frame tests (`frame_*`) that exercise them. It also
/// pins `tab_separator` off: the suite predates the tab line and hard-codes
/// rows, and the tab-line tests opt in.
fn config() -> config::Config {
    config::Config {
        naming: NamingMode::Off,
        density: Density::Compact,
        spinner_fps: 1,
        tab_separator: false,
        ..config::Config::default()
    }
}

fn runtime_with_config(config: config::Config) -> PluginRuntime {
    PluginRuntime { config, ..Default::default() }
}

/// A granted runtime with the default test `config()` and NO session name —
/// the "permission resolved, nameless" shape many render/effect tests hand-roll
/// inline. `runtime_with_granted_permission` differs by also setting a session
/// name, which only the session-name tests need.
fn granted_runtime() -> PluginRuntime {
    PluginRuntime { permission: PermissionState::Resolved { granted: true }, config: config(), ..Default::default() }
}

/// Seat a Pending pane 5 that started waiting at `at_epoch_s` — its `· Nm`
/// wait tag wants the Slow heartbeat. The cadence
/// tests differ only in that timestamp — a fresh `now` vs a saturated `0`.
/// Straight into the radar, so nothing arms a timer until the test runs an
/// event through `project`; pane 5 sits in no tab, so no flash arms either.
fn seed_pending_wait(rt: &mut PluginRuntime, at_epoch_s: u64) {
    let wait = PaneAttention { since_ms: at_epoch_s * 1000, ..program_attention(Status::Pending, "needs approval") };
    rt.radar.attention_changed(5, wait, rt.tick);
}

impl PluginRuntime {
    /// Test shorthand: deliver a timer fire "now" (a real wall-clock
    /// capture) with the given elapsed. The sites that still pass an
    /// explicit epoch to `timer` directly are exactly the ones where the
    /// epoch value is load-bearing (virtual time, or a deliberately shifted
    /// clock) — they're meant to stand out.
    fn timer_now(&mut self, elapsed: f64) -> Outcome {
        self.timer(elapsed, crate::clock::now_epoch_s())
    }

    /// Test shorthand: deliver a live Fast fire (elapsed ~1s) — how every
    /// test that isn't about the stale-fire dedup drives the tick entry
    /// point. Dedup tests pass explicit elapsed values via `timer_now`.
    fn timer_fast(&mut self) -> Outcome {
        self.timer_now(Cadence::Fast.seconds())
    }

    /// Test shorthand: deliver a live Slow fire (elapsed ~60s).
    fn timer_slow(&mut self) -> Outcome {
        self.timer_now(Cadence::Slow.seconds())
    }

    /// Test shorthand: `pane_id`'s native attention moved to `status`.
    fn push(&mut self, pane_id: u32, status: Status) -> Outcome {
        self.attention_changed(pane_id, program_attention(status, "working"))
    }
}

#[test]
fn load_requests_permission() {
    let mut runtime = PluginRuntime::default();
    let outcome = runtime.load(config());

    assert_eq!(runtime.permission, PermissionState::Requesting);
    assert_eq!(
        outcome,
        Outcome {
            render: false,
            // SetTimeout keeps a paint trigger alive so the needs_permission
            // screen reaches the rail once the request is overdue (pre-grant
            // Zellij sends no state events to trigger a render).
            effects: vec![Effect::RequestPermission, Effect::SetTimeout(Cadence::Fast), Effect::SetSelectable(true),],
        }
    );
}

#[test]
fn denied_rail_with_running_work_stops_ticking() {
    // A denied rail receives none of the state events that clear domain work
    // (they need ReadApplicationState), so a `Running` row can never finish —
    // re-arming Fast for it would pin 1 Hz ticks and repaints forever behind
    // the static needs-permission face.
    let mut runtime = PluginRuntime::default();
    set_status(&mut runtime.radar, 9, Status::Running, "working", 7);
    let _ = runtime.load(config());
    let _ = runtime.permission_result(false);

    assert!(runtime.permission.denied());
    assert!(runtime.radar.needs_fast_ticks());
    let tick = runtime.timer_fast();
    assert!(
        !tick.effects.iter().any(|e| matches!(e, Effect::SetTimeout(_))),
        "denied rail must not tick for work it can never observe finishing"
    );
}

/// Whether a paint now shows the needs-permission warning. 32 columns, so the
/// warning line is readable on a mini too: which face shows does not depend
/// on the width.
fn warns(rt: &mut PluginRuntime) -> bool {
    rt.render(24, 32).contains("needs permission")
}

/// ICH-670: a grant Zellij answers from its cache arrives while the request
/// is in flight, so until then the rail shows its bare header. A first repeat
/// (`PERMISSION_RETRY_TICKS`) still unanswered a live tick later means the
/// answer was lost, and the user must act (ICH-440); a repeat answered from
/// the cache never shows the warning. Pre-grant Zellij delivers no state
/// events (they need ReadApplicationState), so the load-armed tick is what
/// repaints the rail once the warning is due.
#[test]
fn a_request_in_flight_shows_needs_permission_only_after_its_first_repeat() {
    let mut runtime = PluginRuntime::default();
    let _ = runtime.load(config());
    let face = runtime.render(24, 32);
    assert!(face.contains("RADAR") && !face.contains("needs permission"), "the bare header at once:\n{face}");

    let first_repeat = u64::from(PERMISSION_RETRY_TICKS[0]);
    for tick in 1..=first_repeat {
        let out = runtime.timer(1.0, tick);
        assert!(out.render, "each tick repaints while the request is in flight");
        assert_eq!(out.effects.contains(&Effect::RequestPermission), tick == first_repeat, "setup: repeat at {tick}?");
        assert!(!warns(&mut runtime), "no warning up to the first repeat's own tick (tick {tick})");
    }
    let second_repeat = first_repeat + u64::from(PERMISSION_RETRY_TICKS[1]);
    for tick in first_repeat + 1..=second_repeat + 1 {
        assert!(runtime.timer(1.0, tick).render, "each tick repaints while the request is in flight");
        assert!(warns(&mut runtime), "an unanswered repeat warns, past the next repeat too (tick {tick})");
    }

    // Once the user answers, the heartbeat stops: a granted, idle rail must
    // not spin a timer forever.
    let _ = runtime.permission_result(true);
    assert!(!warns(&mut runtime));
    let after = runtime.timer_fast();
    assert!(!after.render, "granted idle rail must not keep repainting");
    assert!(!after.effects.contains(&Effect::SetTimeout(Cadence::Fast)));

    // A repeat Zellij answers from its cache never warns.
    let mut answered = PluginRuntime::default();
    let _ = answered.load(config());
    for tick in 1..=first_repeat {
        let _ = answered.timer(1.0, tick);
    }
    let _ = answered.permission_result(true);
    assert!(!warns(&mut answered), "a repeat answered from the cache");
}

/// ICH-670: with the grant cached, a new client's rails (an attach, a session
/// switch) wait only for Zellij's answer: the full rail from `load`, the mini
/// from `load` through its `grant-ready` wait to its own request. Neither
/// shows the warning on the way.
#[test]
fn a_grant_answered_from_the_cache_never_shows_needs_permission() {
    let mut full = runtime_with_config(config());
    let _ = full.load(config());
    assert!(!warns(&mut full), "full rail, request in flight");
    let _ = full.permission_result(true);
    assert!(!warns(&mut full), "full rail, granted");

    let mut mini = runtime_with_config(mini_config());
    let _ = mini.load(mini_config());
    assert_eq!(mini.permission, PermissionState::Unprompted, "setup: a mini does not ask at load");
    assert!(!warns(&mut mini), "mini before grant-ready: it has not asked, there is no prompt to answer");
    let _ = mini.control_pipe("grant-ready");
    assert!(!warns(&mut mini), "mini in its grant-ready wait");
    let _ = mini.timer(0.9, 0);
    assert!(mini.permission.is_requesting(), "setup: the wait's fire asks");
    assert!(!warns(&mut mini), "mini, request in flight");
    let _ = mini.permission_result(true);
    assert!(!warns(&mut mini), "mini, granted");
}

/// A mini asks with its pane as `load` left it, collapsed: no manifest corrects
/// that before its grant, though another client may have shown the pane. The
/// tick its warning starts repaints anyway; the ticks before it do not.
#[test]
fn a_waiting_mini_repaints_on_the_tick_its_warning_starts() {
    let mut mini = runtime_with_config(mini_config());
    let _ = mini.load(mini_config());
    let _ = mini.control_pipe("grant-ready");
    let _ = mini.timer(0.9, 0);
    assert!(mini.permission.is_requesting(), "setup: the wait's fire asks");
    let first_repeat = u64::from(PERMISSION_RETRY_TICKS[0]);
    for tick in 1..=first_repeat {
        assert!(!mini.timer(1.0, tick).render, "a collapsed mini does not repaint its bare header (tick {tick})");
    }
    assert!(mini.timer(1.0, first_repeat + 1).render, "the warning's first tick repaints");
    assert!(warns(&mut mini));
}

/// A denial is final: the warning shows at once, on a full rail and on a mini.
#[test]
fn a_denied_grant_shows_needs_permission_at_once() {
    let mut full = runtime_with_config(config());
    let _ = full.load(config());
    let _ = full.permission_result(false);
    assert!(warns(&mut full), "full rail, denied");

    let mut mini = runtime_with_config(mini_config());
    let _ = mini.load(mini_config());
    let _ = mini.control_pipe("grant-ready");
    let _ = mini.timer(0.9, 0);
    let _ = mini.permission_result(false);
    assert!(warns(&mut mini), "mini, denied");
}

#[test]
fn permission_result_updates_selectability() {
    let mut runtime = PluginRuntime::default();
    runtime.record_permission_request_started();

    let outcome = runtime.permission_result(true);

    assert!(runtime.permission.granted());
    // The first sync declares the state explicitly — and with no manifest
    // yet, that state is selectable. The flip to passive is the manifest's
    // job (`rail_turns_passive_only_once_a_terminal_pane_shares_its_tab`).
    // No manifest also means no word on its pair: it looks at the session.
    // The grant also asks Zellij again for the global attention snapshot.
    let effects =
        vec![Effect::SetSelectable(true), Effect::WatchSession { selectable: true }, Effect::ReplayGlobalAttention];
    assert_eq!(outcome, Outcome { render: true, effects });
}

#[test]
fn panes_changed_emits_resolve_cwd_effect_for_new_panes() {
    let mut runtime = runtime_with_config(config::Config {
        naming: NamingMode::Managed,
        density: Density::Compact,
        ..config::Config::default()
    });
    runtime.tabs_changed(vec![tab(0, "Tab #1", true)]);
    runtime.own_plugin_tab_changed(Some(0));

    let mut focused = pane(7);
    focused.focused_in_tab = true;
    let outcome = runtime.panes_changed(PaneUpdate {
        tab_panes: HashMap::from([(0, vec![focused])]),
        live: HashSet::from([7]),
        theme: None,
        native: HashMap::new(),
    });

    assert!(outcome.effects.iter().any(|e| matches!(e, Effect::ResolveCwd { pane_ids } if pane_ids == &vec![7])));
}

#[test]
fn a_title_change_repaints_only_a_rail_that_draws_the_title() {
    // Claude retitles its terminal often. Every pane has a line labelled by
    // its title (ICH-657), a lone one included, so a retitle repaints; past
    // the pane-line cap the pane folds into `+N more`, so it must not.
    use crate::attention::{NativePane, Record};
    let claude = |status| NativePane {
        attention: PaneAttention {
            status,
            source: Source::Program,
            app: Some("claude-code".into()),
            ..PaneAttention::default()
        },
        records: vec![Record { status, app: Some("claude-code".into()), ..Record::default() }],
    };
    let update = |ids: &[u32], title: &str, status| PaneUpdate {
        tab_panes: HashMap::from([(
            0,
            // Only the last pane takes `title`; the others keep theirs.
            ids.iter()
                .map(|&id| TerminalPane {
                    title: if Some(&id) == ids.last() { title } else { "zsh" }.into(),
                    ..pane(id)
                })
                .collect(),
        )]),
        live: ids.iter().copied().collect(),
        theme: None,
        native: ids.iter().map(|&id| (id, claude(status))).collect(),
    };
    let past_cap: Vec<u32> = (1..=crate::rollup::MAX_PANE_LINES as u32 + 1).collect();
    for (ids, repaints) in [(&[1][..], true), (&[1, 2][..], true), (&past_cap[..], false)] {
        let mut rt = granted_runtime();
        rt.tabs_changed(vec![tab(0, "work", true)]);
        rt.panes_changed(update(ids, "✳ a", Status::Running));
        rt.panes_changed(update(ids, "✳ a", Status::Idle));
        rt.render(40, 40);
        assert_eq!(rt.panes_changed(update(ids, "✳ b", Status::Idle)).render, repaints, "{} pane(s)", ids.len());
    }
}

#[test]
fn the_git_remote_names_the_tab_once_per_cwd() {
    let mut runtime = runtime_with_config(config::Config { naming: NamingMode::Managed, ..config::Config::default() });
    runtime.tabs_changed(vec![tab(0, "Tab #1", true)]);
    runtime.own_plugin_tab_changed(Some(0));
    runtime.radar.set_tab_panes_for_position(0, vec![pane(7)]);
    let lookup = Effect::ResolveRepo { cwd: "/work/wt-3".into() };
    assert!(runtime.cwd_changed(7, "/work/wt-3".into()).effects.contains(&lookup));
    // Zellij echoes the basename rename before the remote read is back.
    runtime.tabs_changed(vec![tab(0, "wt-3", true)]);
    assert!(!runtime.cwd_changed(7, "/work/wt-3".into()).effects.contains(&lookup), "one read per cwd");

    let named = runtime.repo_resolved("/work/wt-3".into(), Some("git@github.com:o/zj-radar.git\n"));
    assert_eq!(
        named.effects,
        vec![Effect::RenameTab { tab_id: TabId::new(1), name: "zj-radar".into() }],
        "the remote's name replaces the applied basename"
    );
    runtime.tabs_changed(vec![tab(0, "zj-radar", true)]);
    // No remote (a plain dir, or git failed): the cwd basename stands.
    let plain = runtime.repo_resolved("/work/wt-3".into(), None);
    assert_eq!(plain.effects, vec![Effect::RenameTab { tab_id: TabId::new(1), name: "wt-3".into() }]);
}

#[test]
fn cwd_change_renames_default_named_tab() {
    let mut runtime = runtime_with_config(config::Config {
        naming: NamingMode::Managed,
        density: Density::Compact,
        ..config::Config::default()
    });
    runtime.tabs_changed(vec![tab(0, "Tab #1", true)]);
    runtime.own_plugin_tab_changed(Some(0));
    runtime.radar.set_tab_panes_for_position(0, vec![pane(7)]);

    let rename = runtime.cwd_changed(7, "/work/myrepo".into());

    assert_eq!(
        rename.effects,
        vec![
            Effect::RenameTab { tab_id: TabId::new(1), name: "myrepo".into() },
            Effect::ResolveRepo { cwd: "/work/myrepo".into() },
        ]
    );
    assert_eq!(runtime.radar.applied_name(TabId::new(1)), Some("myrepo"));
}

#[test]
fn sidebar_instance_never_renames_a_foreign_tab() {
    let mut runtime = runtime_with_config(config::Config {
        naming: NamingMode::Managed,
        density: Density::Compact,
        ..config::Config::default()
    });
    runtime.tabs_changed(vec![tab(0, "Tab #1", true), tab(1, "Tab #2", false)]);
    runtime.own_plugin_tab_changed(Some(0));
    let topology = runtime.panes_changed(PaneUpdate {
        tab_panes: HashMap::from([(0, vec![pane(10)]), (1, vec![pane(11)])]),
        live: HashSet::from([10, 11]),
        theme: None,
        native: HashMap::new(),
    });
    // The cwd bootstrap is ownership-scoped like renames: only the own tab's
    // pane is read.
    assert!(topology
        .effects
        .iter()
        .any(|effect| { matches!(effect, Effect::ResolveCwd { pane_ids } if pane_ids == &vec![10]) }));

    let foreign = runtime.cwd_changed(11, "/work/foreign".into());
    assert!(
        foreign
            .effects
            .iter()
            .all(|effect| { !matches!(effect, Effect::RenameTab { tab_id, .. } if *tab_id == TabId::new(2)) }),
        "tab 1's sidebar must not rename tab 2: {:?}",
        foreign.effects
    );

    let owned = runtime.cwd_changed(10, "/work/owned".into());
    assert!(owned.effects.iter().any(|effect| {
        matches!(effect, Effect::RenameTab { tab_id, name } if *tab_id == TabId::new(1) && name == "owned")
    }));
}

#[test]
fn config_pipe_accepts_json_scalars() {
    let mut runtime = PluginRuntime::default();

    let outcome = runtime.config_pipe(r#"{"header":false,"density":"compact","glyphs":"nerd","naming":"off"}"#);

    assert!(outcome.render);
    assert_eq!(runtime.config.naming, NamingMode::Off);
    assert_eq!(runtime.config.density, Density::Compact);
    assert_eq!(runtime.config.glyphs, GlyphSet::Nerd);
    assert!(!runtime.config.header);
}

#[test]
fn config_pipe_turns_the_tab_line_on_and_off() {
    // Two one-line tabs in compact with rows to spare: the tab line takes
    // row 3, click-inert; the pipe turns it off and tab 1 moves up to row 3.
    let mut runtime = granted_runtime();
    runtime.config.tab_separator = true;
    runtime.tabs_changed(vec![tab(0, "a", false), tab(1, "b", false)]);
    runtime.render(100, 80);
    assert!(runtime.mouse_click(3, 0).effects.is_empty(), "row 3 is the tab line");
    assert_eq!(runtime.mouse_click(4, 0).effects, vec![Effect::SwitchTab { position: 1 }]);

    let outcome = runtime.config_pipe(r#"{"tab_separator":false}"#);
    assert!(outcome.render);
    assert!(!runtime.config.tab_separator);
    runtime.render(100, 80);
    assert_eq!(runtime.mouse_click(3, 0).effects, vec![Effect::SwitchTab { position: 1 }]);
}

#[test]
fn render_records_targets_and_mouse_click_returns_host_effect() {
    // 3 tracked panes → multi-pane mode (line-per-pane).
    // Line 2 = tab header, line 3 = pane 20, line 4 = pane 21, line 5 = pane 22.
    let mut runtime = granted_runtime();
    runtime.tabs_changed(vec![tab(0, "team", false), tab(1, "plain", false)]);
    runtime.radar.set_tab_panes_for_position(0, vec![pane(20), pane(21), pane(22)]);
    set_status(&mut runtime.radar, 20, Status::Pending, "working", 1);
    set_status(&mut runtime.radar, 21, Status::Running, "working", 1);
    set_status(&mut runtime.radar, 22, Status::Running, "working", 1);

    let ansi = runtime.render(100, 80);
    assert!(ansi.contains("team"));

    let tab_click = runtime.mouse_click(2, 0);
    let pane20_click = runtime.mouse_click(3, 0);
    let pane21_click = runtime.mouse_click(4, 0);

    assert_eq!(tab_click.effects, vec![Effect::SwitchTab { position: 0 }]);
    assert_eq!(pane20_click.effects, vec![Effect::ShowPane { pane_id: 20 }]);
    assert_eq!(pane21_click.effects, vec![Effect::ShowPane { pane_id: 21 }]);
}

#[test]
fn single_pane_detail_line_click_shows_the_pane() {
    // One tab, one tracked pane with a msg → single-pane path: header
    // (line 2) + detail line (line 3). The detail line describes that one
    // pane, so it must click-target the pane (ShowPane), not the tab
    // (SwitchTab) — mirroring the multi-pane tree rows.
    let mut runtime = granted_runtime();
    runtime.tabs_changed(vec![tab(0, "team", false)]);
    runtime.radar.set_tab_panes_for_position(0, vec![pane(30)]);
    set_status(&mut runtime.radar, 30, Status::Running, "working", 1);

    let ansi = runtime.render(100, 80);
    assert!(ansi.contains("team"));

    let header_click = runtime.mouse_click(2, 0);
    let detail_click = runtime.mouse_click(3, 0);

    assert_eq!(header_click.effects, vec![Effect::SwitchTab { position: 0 }]);
    assert_eq!(detail_click.effects, vec![Effect::ShowPane { pane_id: 30 }]);
}

#[test]
fn mouse_click_is_ignored_until_permission_granted() {
    let mut runtime = runtime_with_config(config());
    runtime.tabs_changed(vec![tab(0, "team", false)]);
    runtime.render(100, 80);

    assert_eq!(runtime.mouse_click(2, 0), Outcome::default());
}

/// A granted rail with one tab "web" holding pane 5, whose Claude turn
/// finished `deployed` (stamped now) and which Zellij has then marked seen:
/// attention Idle with the root record kept, the real shape
/// (`attention::tests::seen_done_with_a_root_stays_idle`). `task_age_s` adds
/// a background task record still running since then.
fn seen_done_runtime(config: config::Config, task_age_s: Option<u64>) -> PluginRuntime {
    let mut rt =
        PluginRuntime { permission: PermissionState::Resolved { granted: true }, config, ..Default::default() };
    rt.tabs_changed(vec![tab(0, "web", true)]);
    let now = crate::clock::now_epoch_s();
    let app = Some("claude-code".to_string());
    let root =
        Record { status: Status::Done, app, msg: Some("deployed".into()), updated_ms: now * 1000, ..Record::default() };
    let task = |age: u64| Record {
        id: Some("bg".into()),
        status: Status::Running,
        title: Some("Run the test suite".into()),
        updated_ms: (now - age) * 1000,
        ..Record::default()
    };
    let records: Vec<Record> = std::iter::once(root).chain(task_age_s.map(task)).collect();
    let manifest = |attention: PaneAttention| PaneUpdate {
        tab_panes: HashMap::from([(0, vec![pane(5)])]),
        live: HashSet::from([5]),
        theme: None,
        native: HashMap::from([(5, NativePane { attention, records: records.clone() })]),
    };
    // The Done shows first, then Zellij marks it seen: the transition the
    // ledger used to file.
    rt.panes_changed(manifest(PaneAttention { since_ms: now * 1000, ..program_attention(Status::Done, "deployed") }));
    assert_eq!(rt.radar.observation(5).map(|o| o.status), Some(Status::Done), "setup: the Done shows first");
    rt.panes_changed(manifest(PaneAttention {
        source: Source::Other,
        since_ms: now * 1000,
        ..program_attention(Status::Idle, "")
    }));
    rt
}

/// The seen-Done tests' config: default task lines, the jump hint on.
fn seen_done_config() -> config::Config {
    config::Config { jump_hint: config::JumpHint::AltN, ..config() }
}

#[test]
fn seen_done_leaves_only_its_idle_card_line_above_the_footer() {
    let mut rt = seen_done_runtime(seen_done_config(), None);
    assert_eq!(rt.radar.observation(5).map(|o| o.status), Some(Status::Idle), "the card reads Idle");
    let grid = crate::render::test_util::grid(&rt.render(24, 40), 40);
    let lines: Vec<&str> = grid.lines().collect();
    assert_eq!(rt.last_rendered.line_count(), 24, "filler pads the bottom region to the full height");
    let msg: Vec<usize> = (0..lines.len()).filter(|&i| lines[i].contains("deployed")).collect();
    assert!(msg.len() == 1 && lines[msg[0]].contains('○'), "the message stays only on the Idle card line:\n{grid}");
    assert!(!grid.contains("earlier"), "no history section:\n{grid}");
    let footer = lines.len() - 3;
    assert!(lines[footer].contains('─') && lines[footer + 1].contains("0 working"), "footer:\n{grid}");
    assert!(lines[footer + 2].contains("alt-[n] jump"), "config's jump_hint reaches the footer:\n{grid}");
    assert!(
        lines[msg[0] + 1..footer].iter().all(|l| l.chars().all(|c| c == ' ' || c == '│')),
        "only blank filler between the card and the footer:\n{grid}"
    );
}

#[test]
fn seen_done_does_not_keep_the_timer_armed() {
    let rt = seen_done_runtime(seen_done_config(), None);
    assert_eq!(rt.desired_cadence(crate::clock::now_epoch_s()), None, "nothing animated, nothing to tick for");
    assert_eq!(rt.timer_chain.armed(), None);
}

#[test]
fn a_running_task_under_a_seen_done_keeps_slow_until_its_age_saturates() {
    // The task's `· Nm` age moves, but its Idle row never animates: only
    // the Slow heartbeat repaints it.
    let mut rt = seen_done_runtime(seen_done_config(), Some(300));
    assert!(crate::render::test_util::grid(&rt.render(24, 40), 40).contains("Run the test suite · 5m"));
    assert_eq!(rt.timer_chain.armed(), Some(Cadence::Slow), "a running task age arms Slow");
    assert!(rt.timer_slow().render, "the Slow fire repaints the task age");

    let saturated = seen_done_runtime(seen_done_config(), Some(crate::render::SATURATE_S));
    assert_eq!(saturated.timer_chain.armed(), None, "a 1h+ age never changes again");
    let no_lines =
        seen_done_runtime(config::Config { task_lines: config::TaskLines::Count, ..seen_done_config() }, Some(300));
    assert_eq!(no_lines.timer_chain.armed(), None, "without task lines no age is drawn");
    let mini = seen_done_runtime(config::Config { mini: true, ..seen_done_config() }, Some(300));
    assert_eq!(mini.timer_chain.armed(), None, "a mini draws no task lines");
}

#[test]
fn command_attention_next_emits_switch_tab() {
    let mut runtime = granted_runtime();
    // tab 0 active (running), tab 1 pending → attention.
    runtime.tabs_changed(vec![tab(0, "a", true), tab(1, "b", false)]);
    runtime.radar.set_tab_panes_for_position(0, vec![pane(10)]);
    runtime.radar.set_tab_panes_for_position(1, vec![pane(11)]);
    set_status(&mut runtime.radar, 10, Status::Running, "working", 1);
    set_status(&mut runtime.radar, 11, Status::Pending, "working", 1);

    let out = runtime.control(Verb::AttentionNext);
    assert_eq!(out.effects, vec![Effect::SwitchTab { position: 1 }]);
}

/// #89: one rail instance per tab, all four tabs needing attention. Zellij
/// sends `TabUpdate` to the active tab's plugins only, so as the user walks
/// tab 0 → 3 each rail's view freezes on the moment it went dark, with its
/// own tab marked active; `Visible(false)` marks it hidden. Every rail then
/// gets each `cmd.v1` press — only the visible one may answer it.
#[test]
fn attention_verbs_are_answered_by_the_visible_rail_only() {
    const TABS: usize = 4;
    let manifest = |active: usize| (0..TABS).map(|p| tab(p, &format!("t{p}"), p == active)).collect::<Vec<_>>();
    let mut rails: Vec<PluginRuntime> = (0..TABS).map(|_| granted_runtime()).collect();
    for (own, rail) in rails.iter_mut().enumerate() {
        for p in 0..TABS {
            rail.radar.set_tab_panes_for_position(p, vec![pane(10 + p as u32)]);
            set_status(&mut rail.radar, 10 + p as u32, Status::Pending, "working", 1);
        }
        // Visit every tab in order: a rail sees manifests only while its
        // own tab is active, then goes dark when the user moves on.
        rail.tabs_changed(manifest(own));
        rail.visibility_changed(false);
    }
    // Back on tab 0: its rail is revealed and gets the fresh manifest; the
    // others stay dark with their frozen views.
    rails[0].visibility_changed(true);
    rails[0].tabs_changed(manifest(0));

    for (verb, want) in [(Verb::AttentionNext, 1), (Verb::AttentionPrev, 3)] {
        let votes: Vec<(usize, Vec<Effect>)> = rails
            .iter_mut()
            .enumerate()
            .map(|(i, rail)| (i, rail.control(verb.clone()).effects))
            .filter(|(_, effects)| !effects.is_empty())
            .collect();
        assert_eq!(
            votes,
            vec![(0, vec![Effect::SwitchTab { position: want }])],
            "{verb:?}: exactly one rail (the visible one) may switch tabs"
        );
    }
}

#[test]
fn session_verbs_are_inert_on_a_hidden_rail() {
    let mut rt = runtime_with_granted_permission();
    rt.global_attention_changed(vec![fresh(r#"{"session_name":"alpha","running":0,"attention":1}"#)]);
    rt.visibility_changed(false);
    assert_eq!(rt.control_pipe("session-next"), Outcome::default());
    assert_eq!(rt.control_pipe("session-prev"), Outcome::default());
}

#[test]
fn command_is_inert_without_permission() {
    let mut runtime = PluginRuntime { config: config(), ..Default::default() };
    runtime.tabs_changed(vec![tab(0, "a", true), tab(1, "b", false)]);
    runtime.radar.set_tab_panes_for_position(1, vec![pane(11)]);
    set_status(&mut runtime.radar, 11, Status::Pending, "working", 1);

    assert_eq!(runtime.control(Verb::AttentionNext), Outcome::default());
}

#[test]
fn command_no_op_when_no_attention() {
    let mut runtime = granted_runtime();
    runtime.tabs_changed(vec![tab(0, "a", true)]);
    assert_eq!(runtime.control(Verb::AttentionNext), Outcome::default());
}

#[test]
fn control_pipe_unknown_verb_is_no_op() {
    let mut runtime = granted_runtime();
    assert_eq!(runtime.control_pipe("attention-top"), Outcome::default());
    assert_eq!(runtime.control_pipe(""), Outcome::default());
}

/// Two clients on one session: Zellij runs one rail instance per client and
/// hands a keybind's `cmd.v1` pipe to both, but `InputReceived` only to the
/// presser's. Only that instance may act, so the other client stays put
/// (ICH-452).
#[test]
fn keybind_verbs_run_only_on_the_pressing_clients_rail() {
    let rail = || {
        let mut rt = runtime_with_granted_permission();
        rt.global_attention_changed(vec![fresh(r#"{"session_name":"alpha","running":0,"attention":1}"#)]);
        rt.tabs_changed(vec![tab(0, "a", true), tab(1, "b", false)]);
        rt.radar.set_tab_panes_for_position(1, vec![pane(11)]);
        set_status(&mut rt.radar, 11, Status::Pending, "working", 1);
        rt
    };
    for verb in ["session-next", "attention-next"] {
        let (mut presser, mut other) = (rail(), rail());
        presser.input_received(1_000);
        let pressed = presser.keybind_control_pipe(verb, 1_005);
        assert_ne!(pressed, Outcome::default(), "{verb}: the presser's rail acts");
        assert_eq!(
            other.keybind_control_pipe(verb, 1_005),
            Outcome::default(),
            "{verb}: the other client's rail stays put"
        );
        // The press consumed the mark: a second pipe with no new input is
        // someone else's press.
        assert_eq!(presser.keybind_control_pipe(verb, 1_010), Outcome::default(), "{verb}: one input arms one press");
    }
}

#[test]
fn keybind_verbs_need_input_inside_the_window() {
    let mut rt = granted_runtime();
    rt.tabs_changed(vec![tab(0, "a", true), tab(1, "b", false)]);
    rt.radar.set_tab_panes_for_position(1, vec![pane(11)]);
    set_status(&mut rt.radar, 11, Status::Pending, "working", 1);
    let switch = vec![Effect::SwitchTab { position: 1 }];

    rt.input_received(1_000);
    assert_eq!(rt.keybind_control_pipe("attention-next", 1_000 + KEYBIND_INPUT_WINDOW_MS).effects, switch);
    rt.input_received(1_000);
    assert_eq!(rt.keybind_control_pipe("attention-next", 1_001 + KEYBIND_INPUT_WINDOW_MS), Outcome::default());
    // A mark from the future (the clock stepped back since) is no fresh press.
    rt.input_received(3_600_000);
    assert_eq!(rt.keybind_control_pipe("attention-next", 1_000), Outcome::default());
    // A CLI pipe is no key press: it skips the gate and keeps acting for
    // every client.
    assert_eq!(rt.control_pipe("attention-next").effects, switch);
}

/// ICH-476: client A left tab 0 for tab 2 while client B stays on tab 0, so
/// A's rail on tab 0 never got `Visible(false)` and its frozen view still
/// marks tab 0 active. Both of A's rails get the press; only the one on the
/// tab Zellij says A has active may answer it.
#[test]
fn verbs_run_only_on_the_tab_the_client_has_active() {
    // `tab(p, ..)` carries tab id p + 1: client A has tab 2 (id 3) active.
    let a_on_tab_2: fn() -> Option<usize> = || Some(3);
    let rail = |own: Option<usize>| {
        let mut rt = runtime_with_granted_permission();
        rt.client_tab = Some(a_on_tab_2);
        rt.global_attention_changed(vec![fresh(r#"{"session_name":"alpha","running":0,"attention":1}"#)]);
        if let Some(own) = own {
            rt.tabs_changed((0..4).map(|p| tab(p, &format!("t{p}"), p == own)).collect());
            rt.own_plugin_tab_changed(Some(own));
        }
        for p in [1u32, 3] {
            rt.radar.set_tab_panes_for_position(p as usize, vec![pane(10 + p)]);
            set_status(&mut rt.radar, 10 + p, Status::Pending, "working", 1);
        }
        rt
    };
    let (mut frozen, mut current) = (rail(Some(0)), rail(Some(2)));
    assert_eq!(frozen.control(Verb::AttentionNext), Outcome::default(), "the frozen rail would vote tab 1");
    assert_eq!(current.control(Verb::AttentionNext).effects, vec![Effect::SwitchTab { position: 3 }]);
    assert_eq!(frozen.control_pipe("session-next"), Outcome::default(), "one press moves one cycle");
    assert_ne!(current.control_pipe("session-next"), Outcome::default());
    // A later client's instance on a tab it never activated has no own tab.
    assert_eq!(rail(None).control_pipe("session-next"), Outcome::default(), "no own tab, no commit");
    // A failed read is unknown: the rail acts, as before the gate.
    let unknown: fn() -> Option<usize> = || None;
    frozen.client_tab = Some(unknown);
    assert_eq!(frozen.control(Verb::AttentionNext).effects, vec![Effect::SwitchTab { position: 1 }]);
}

/// A rail moved to another tab (`launch-or-focus-plugin --move-to-focused-tab`)
/// keeps its plugin id and naming owner; the gate must follow the tab it is on.
#[test]
fn a_moved_rail_answers_on_its_new_tab() {
    let mut rt = runtime_with_granted_permission();
    rt.global_attention_changed(vec![fresh(r#"{"session_name":"alpha","running":0,"attention":1}"#)]);
    rt.tabs_changed(vec![tab(0, "a", true), tab(1, "b", false)]);
    rt.own_plugin_tab_changed(Some(0));
    // Moved to tab 1 (id 2), which the client now has active.
    rt.tabs_changed(vec![tab(0, "a", false), tab(1, "b", true)]);
    rt.own_plugin_tab_changed(Some(1));
    let on_tab_1: fn() -> Option<usize> = || Some(2);
    rt.client_tab = Some(on_tab_1);
    assert_ne!(rt.control_pipe("session-next"), Outcome::default());
}

/// The blocking read is a narrow exception to the push-driven rule only
/// because it runs after every cheaper gate (AGENTS.md).
#[test]
fn the_client_tab_read_runs_only_past_the_cheaper_gates() {
    let never: fn() -> Option<usize> = || panic!("client_tab read before a cheaper gate passed");
    let mut ungranted = PluginRuntime { config: config(), client_tab: Some(never), ..Default::default() };
    assert_eq!(ungranted.control(Verb::AttentionNext), Outcome::default(), "no permission");
    let mut rt = granted_runtime();
    rt.client_tab = Some(never);
    rt.input_received(1_000);
    let late = rt.keybind_control_pipe("attention-next", 1_001 + KEYBIND_INPUT_WINDOW_MS);
    assert_eq!(late, Outcome::default(), "outside the keybind window");
    assert_eq!(rt.control_pipe("attention-top"), Outcome::default(), "unknown verb");
    rt.visibility_changed(false);
    assert_eq!(rt.control_pipe("attention-next"), Outcome::default(), "hidden rail");
}

// ── Cross-session badge + cycling ───────────────────────────────────────

/// A granted runtime whose own session name is already known (as it would be
/// in production once Zellij's first `ModeUpdate` lands) — needed for the
/// own badge row in `project` to ever appear.
fn runtime_with_granted_permission() -> PluginRuntime {
    let mut rt = granted_runtime();
    rt.session_name_changed(Some("work".into()));
    rt
}

/// One tab (position 0), one tracked pane (id 7) — the minimal topology a
/// status edge needs to land on a row the own counts can see.
fn drive_tabs_and_panes(rt: &mut PluginRuntime) {
    rt.tabs_changed(vec![tab(0, "a", true)]);
    rt.radar.set_tab_panes_for_position(0, vec![pane(7)]);
}

/// A peer from a JSON literal, in the `SessionSummary` shape `GlobalAttentionUpdate`
/// peers reach the runtime in (`attention::PeerSession::summary`).
fn fresh(json: &str) -> SessionSummary {
    serde_json::from_str(json).expect("test peer JSON must parse")
}

/// Shared setup for the right-click tests: one tab + one "zeta" peer, then
/// a real render so `last_rendered` carries the badge's click targets. The
/// resulting line indices follow `clicking_a_session_line_emits_switch_session`'s
/// bookkeeping — 0/1 header, 2 own "work" line (click-inert), 3 peer "zeta"
/// line (it sorts after "work"), 4 the badge's blank separator, 5 the tab header.
fn render_with_badge(rt: &mut PluginRuntime, peer: SessionSummary) {
    rt.tabs_changed(vec![tab(0, "team", false)]);
    rt.global_attention_changed(vec![peer]);
    let ansi = rt.render(100, 80);
    assert!(ansi.contains("zeta"), "setup: the peer's badge line must actually render");
}

#[test]
fn own_counts_live_status_panes_not_tab_rollups_or_unseated_payloads() {
    let mut rt = runtime_with_granted_permission();
    rt.tabs_changed(vec![tab(0, "pair", true)]);
    rt.radar.set_tab_panes_for_position(0, vec![pane(10), pane(11)]);
    rt.push(10, Status::from_wire("running"));
    rt.push(11, Status::from_wire("running"));
    // Status intake legitimately accepts a payload before topology arrives;
    // the counts must not include that stale/unseated id.
    rt.push(99, Status::from_wire("pending"));

    let own = rt.own_counts();
    assert_eq!(own.running, 2, "two agent panes in one tab count as two");
    assert_eq!(own.attention, 0);
    assert_eq!(own.attention_tab_position, None);
}

#[test]
fn own_counts_follow_the_peer_rule_for_commands() {
    let mut rt = runtime_with_granted_permission();
    rt.tabs_changed(vec![tab(0, "editor", false), tab(1, "test", false), tab(3, "agent", true)]);
    rt.radar.set_tab_panes_for_position(0, vec![pane(10)]);
    rt.radar.set_tab_panes_for_position(3, vec![pane(20)]);
    rt.radar.set_tab_panes_for_position(1, vec![pane(30)]);

    // `sessions::reported`, as for peers: a running command (a build) is left out,
    // a failed one waits on the user like a blocked agent.
    let command = |status, text: &str| PaneAttention {
        status,
        source: Source::Command,
        text: text.into(),
        exit_code: (status == Status::Error).then_some(1),
        since_ms: 100_000,
        ..PaneAttention::default()
    };
    rt.attention_changed(10, command(Status::Running, "running: cargo build"));
    rt.push(20, Status::from_wire("pending"));
    rt.attention_changed(30, command(Status::Error, "failed: cargo test"));

    let own = rt.own_counts();
    assert_eq!(own.running, 0, "a running command never counts");
    assert_eq!(own.attention, 2, "the blocked agent and the failed command");
    assert_eq!(own.attention_tab_position, Some(1), "the failed command's tab comes first");
}

#[test]
fn session_cycle_commits_via_switch_session_effect_on_idle_tick() {
    let mut rt = runtime_with_granted_permission(); // own session name is "work"
    rt.global_attention_changed(vec![fresh(
        r#"{"session_name":"alpha","running":0,"attention":1,"attention_tab_position":1}"#,
    )]);

    let out = rt.control_pipe("session-next");
    assert!(out.render, "selection highlight renders");

    // The Fast fire covering the tap itself must not commit (the
    // taps-since-last-fire flag resets the deadline instead) — only the
    // NEXT, fully quiet fire may.
    let covering = rt.timer_fast();
    assert!(
        !covering.effects.iter().any(|e| matches!(e, Effect::SwitchSession { .. })),
        "the fire covering the tap must not commit, got {:?}",
        covering.effects
    );
    assert!(!covering.render, "a still-pending selection asks for no repaint");
    let tick = rt.timer_fast(); // the next, quiet Fast tick
    assert!(
        tick.effects.iter().any(|e| matches!(
            e, Effect::SwitchSession { name, tab_position: Some(1), pane_id: None } if name == "alpha"
        )),
        "idle tick commits the pending selection, got {:?}",
        tick.effects
    );
    assert!(!tick.render, "a commit asks for no repaint: the client leaves the session");
}

#[test]
fn a_single_session_prev_tap_commits_to_the_session_before_the_current_one() {
    let mut rt = runtime_with_granted_permission(); // order: alpha, work (current), zeta
    rt.global_attention_changed(vec![
        fresh(r#"{"session_name":"alpha","running":0,"attention":1,"attention_tab_position":1}"#),
        fresh(r#"{"session_name":"zeta","running":0,"attention":0}"#),
    ]);

    rt.control_pipe("session-prev");
    rt.timer_fast(); // the fire covering the tap: skip
    let tick = rt.timer_fast();
    assert!(
        tick.effects.iter().any(|e| matches!(e, Effect::SwitchSession { name, .. } if name == "alpha")),
        "a lone Prev tap commits to the session before `work`, got {:?}",
        tick.effects
    );
}

#[test]
fn session_cycle_cancel_on_current_repaints_on_the_idle_tick() {
    // Nothing animates, so only the cancel itself can ask for the repaint
    // that drops the current line's bold.
    let mut rt = runtime_with_granted_permission();
    rt.tabs_changed(vec![tab(0, "team", true)]);
    rt.global_attention_changed(vec![fresh(r#"{"session_name":"zeta","running":0,"attention":0}"#)]);
    let unselected = rt.render(12, 40);

    rt.control_pipe("session-next"); // selects zeta
    assert!(rt.control_pipe("session-next").render, "back on the current session: the cancel gesture");
    assert!(!rt.timer_fast().render, "the fire covering the taps resets the deadline, no repaint");
    let tick = rt.timer_fast(); // the quiet fire clears the selection
    assert!(
        !tick.effects.iter().any(|e| matches!(e, Effect::SwitchSession { .. })),
        "a cancel commits nothing, got {:?}",
        tick.effects
    );
    assert!(tick.render, "the fire that clears the selection must repaint the stale bold away");
    assert_eq!(rt.render(12, 40), unselected, "the repainted frame carries no selection");
}

#[test]
fn session_cycle_selection_of_a_vanished_session_repaints_on_the_idle_tick() {
    // Same rule as the cancel: a selection dropped without a commit repaints.
    let mut rt = runtime_with_granted_permission();
    rt.tabs_changed(vec![tab(0, "team", true)]);
    rt.global_attention_changed(vec![fresh(r#"{"session_name":"zeta","running":0,"attention":0}"#)]);
    rt.control_pipe("session-next"); // selects zeta
    rt.global_attention_changed(Vec::new()); // zeta's session closes
    let without_zeta = rt.render(12, 40);

    rt.timer_fast(); // covers the tap
    let tick = rt.timer_fast(); // the quiet fire drops the vanished selection
    assert!(
        !tick.effects.iter().any(|e| matches!(e, Effect::SwitchSession { .. })),
        "a vanished selection commits nothing, got {:?}",
        tick.effects
    );
    assert!(tick.render, "the fire that drops the selection repaints");
    assert_eq!(rt.render(12, 40), without_zeta);
}

#[test]
fn first_session_tap_on_a_short_rail_shows_the_selected_line() {
    // `work` sorts after nine peers and the rail is 8 rows: the first tap
    // wraps to `pa0`, which the overflow rule would hide.
    let mut rt = runtime_with_granted_permission();
    rt.tabs_changed(vec![tab(0, "team", false)]);
    let peers = (0..9).map(|n| fresh(&format!(r#"{{"session_name":"pa{n}","running":0,"attention":0}}"#))).collect();
    rt.global_attention_changed(peers);
    assert!(!rt.render(8, 40).contains("pa0"), "setup: pa0 is hidden before the tap");

    rt.control_pipe("session-next");
    let ansi = rt.render(8, 40);
    assert!(ansi.contains("pa0"), "the selected line must be in the frame:\n{ansi}");
    assert!(ansi.contains('•'), "the current line must stay too:\n{ansi}");
}

#[test]
fn first_session_tap_shows_a_selected_line_that_sorts_after_the_current_one() {
    // Nine peers sort before `work` and `zz` after it: the first tap selects
    // `zz`, which would fall below the 8-row rail.
    let mut rt = runtime_with_granted_permission();
    rt.tabs_changed(vec![tab(0, "team", false)]);
    let peers = (0..9)
        .map(|n| format!("pa{n}"))
        .chain(["zz".to_string()])
        .map(|name| fresh(&format!(r#"{{"session_name":"{name}","running":0,"attention":0}}"#)))
        .collect();
    rt.global_attention_changed(peers);
    assert!(!rt.render(8, 40).contains("zz"), "setup: zz is hidden before the tap");

    rt.control_pipe("session-next");
    let ansi = rt.render(8, 40);
    assert!(ansi.contains("zz"), "the selected line must be in the frame:\n{ansi}");
    assert!(ansi.contains('•'), "the current line must stay too:\n{ansi}");
}

#[test]
fn session_cycle_is_inert_without_permission() {
    let mut rt = PluginRuntime::default();
    rt.session_name_changed(Some("work".into()));
    rt.global_attention_changed(vec![fresh(r#"{"session_name":"alpha","running":0,"attention":0}"#)]);
    assert_eq!(rt.control_pipe("session-next"), Outcome::default());
}

#[test]
fn session_cycle_arms_fast_cadence_for_the_idle_commit() {
    let mut rt = runtime_with_granted_permission();
    rt.global_attention_changed(vec![fresh(r#"{"session_name":"alpha","running":0,"attention":0}"#)]);
    let out = rt.control_pipe("session-next");
    assert!(
        out.effects.contains(&Effect::SetTimeout(Cadence::Fast)),
        "a pending cycle selection must arm Fast so the idle-commit fires promptly, got {:?}",
        out.effects
    );
}

#[test]
fn empty_local_session_shows_the_peer_tree_only_with_session_tree_on() {
    let peer =
        r#"{"session_name":"peer","running":0,"attention":0,"tabs":[{"position":0,"name":"review","panes":[]}] }"#;

    // Off (default): no local tabs is still onboarding — the
    // compact badge alone never justified a rail.
    let mut rt = runtime_with_granted_permission();
    rt.global_attention_changed(vec![fresh(peer)]);
    assert!(!rt.render(20, 80).contains("review"), "off: no peer tree");

    // On: the peer tree alone is navigation worth a rail.
    let mut rt = runtime_with_granted_permission();
    rt.config.session_tree = true;
    rt.global_attention_changed(vec![fresh(peer)]);
    let ansi = rt.render(20, 80);
    assert!(ansi.contains("peer"), "badge={:?} ansi={ansi:?}", rt.sessions.badge());
    assert!(!ansi.contains("review"), "a peer starts collapsed");
    rt.sessions.set_expanded("peer", true, 1);
    assert!(rt.render(20, 80).contains("review"));
}

#[test]
fn a_global_attention_peer_click_focuses_its_waiting_pane() {
    // Same layout as `session_tree_moves_peer_lines_below_the_local_cards`,
    // with the peer built from a native `PeerSession`.
    let mut rt = runtime_with_granted_permission();
    rt.config.session_tree = true;
    rt.tabs_changed(vec![tab(0, "team", false)]);
    let peer = crate::attention::PeerSession {
        name: "zeta".into(),
        items: vec![crate::attention::PeerItem {
            pane_id: 7,
            tab_id: 3,
            tab_name: "api".into(),
            pane_title: String::new(),
            attention: crate::attention::PaneAttention {
                status: Status::Pending,
                source: crate::attention::Source::Program,
                app: Some("claude-code".into()),
                ..Default::default()
            },
        }],
    };
    assert!(rt.global_attention_changed(vec![peer.summary()]).render);
    rt.render(100, 80);
    assert_eq!(
        rt.mouse_click(5, 2).effects,
        vec![Effect::SwitchSession { name: "zeta".into(), tab_position: None, pane_id: Some(7) }]
    );
}

#[test]
fn session_tree_moves_peer_lines_below_the_local_cards() {
    // Same bookkeeping as `clicking_a_session_line_emits_switch_session`, tree
    // on: line 0 = title, 1 = rule, 2 = own "work" heading, 3 = local tab, 4 = session rule,
    // 5 = peer "zeta" heading (clickable).
    let mut rt = runtime_with_granted_permission();
    rt.config.session_tree = true;
    rt.tabs_changed(vec![tab(0, "team", false)]);
    rt.global_attention_changed(vec![fresh(
        r#"{"session_name":"zeta","running":0,"attention":1,"attention_tab_position":2}"#,
    )]);
    rt.render(100, 80);

    assert_eq!(rt.mouse_click(2, 2), Outcome::default(), "own heading name is click-inert");
    let peer_click = rt.mouse_click(5, 2);
    assert_eq!(
        peer_click.effects,
        vec![Effect::SwitchSession { name: "zeta".into(), tab_position: Some(2), pane_id: None }]
    );
}

#[test]
fn session_tree_puts_a_peer_sorting_first_above_the_own_heading() {
    // Name order: "alpha" < "work". Line 0 = title, 1 = rule, 2 = peer
    // "alpha" heading (clickable), 3 = session rule, 4 = own "work" heading,
    // 5 = local tab.
    let mut rt = runtime_with_granted_permission();
    rt.config.session_tree = true;
    rt.tabs_changed(vec![tab(0, "team", false)]);
    rt.global_attention_changed(vec![fresh(
        r#"{"session_name":"alpha","running":0,"attention":1,"attention_tab_position":2}"#,
    )]);
    rt.render(100, 80);

    assert_eq!(
        rt.mouse_click(2, 2).effects,
        vec![Effect::SwitchSession { name: "alpha".into(), tab_position: Some(2), pane_id: None }]
    );
    assert_eq!(rt.mouse_click(3, 2), Outcome::default(), "the session rule is click-inert");
    assert_eq!(rt.mouse_click(4, 2), Outcome::default(), "own heading name is click-inert");
}

/// A session-tree rail: own "work" with one local tab "team", and a "zeta"
/// peer whose tree holds tab "api" with pane "review-pane". Lines: 0 title,
/// 1 rule, 2 own heading, 3 local tab, 4 session rule, 5 "zeta" heading.
fn tree_rail() -> PluginRuntime {
    let mut rt = runtime_with_granted_permission();
    rt.config.session_tree = true;
    rt.tabs_changed(vec![tab(0, "team", false)]);
    rt.global_attention_changed(vec![fresh(ZETA)]);
    rt
}

/// The "zeta" peer of [`tree_rail`].
const ZETA: &str = r#"{"session_name":"zeta","running":0,"attention":1,
    "tabs":[{"position":0,"name":"api","panes":[{"pane_id":7,"kind":"claude","status":"pending","label":"review-pane"}]}]}"#;

/// The one `BroadcastSessionFold` a fold click emits, as `(name, expanded)`
/// plus its `cmd.v1` payload; the click time is the wall clock's. An expand's
/// preview request is left out (`preview_requests`).
fn fold_broadcast(outcome: Outcome) -> ((String, bool), String) {
    let effects: Vec<Effect> =
        outcome.effects.into_iter().filter(|e| !matches!(e, Effect::RequestSessionPreview { .. })).collect();
    match effects.as_slice() {
        [Effect::BroadcastSessionFold { name, expanded, at_ms }] => {
            ((name.clone(), *expanded), crate::control::Verb::session_fold(name, *expanded, *at_ms))
        }
        other => panic!("expected one fold broadcast, got {other:?}"),
    }
}

#[test]
fn the_fold_button_folds_this_rail_and_broadcasts_the_state() {
    let mut rt = tree_rail();
    assert!(!rt.render(100, 80).contains("review-pane"), "a peer starts collapsed");
    let click = rt.mouse_click(5, 0);
    assert!(click.render);
    assert_eq!(fold_broadcast(click).0, ("zeta".to_string(), true));
    assert!(rt.render(100, 80).contains("review-pane"), "the click unfolds the peer at once");

    assert!(rt.render(100, 80).contains("team"), "the current session starts expanded");
    let click = rt.mouse_click(2, 0);
    assert!(click.render);
    assert_eq!(fold_broadcast(click).0, ("work".to_string(), false));
    let ansi = rt.render(100, 80);
    assert!(!ansi.contains("team") && ansi.contains("work"), "the local cards fold, the heading stays: {ansi:?}");
}

#[test]
fn a_reordered_double_click_keeps_the_last_fold() {
    // Expand at 10 ms, collapse at 20 ms; the two `zellij pipe` runs land reversed.
    let mut rt = tree_rail();
    rt.render(100, 80);
    assert!(!rt.control_pipe(&crate::control::Verb::session_fold("zeta", false, 20)).render, "already collapsed");
    assert!(!rt.control_pipe(&crate::control::Verb::session_fold("zeta", true, 10)).render, "the older fold drops");
    assert!(!rt.render(100, 80).contains("review-pane"), "the last click wins");
}

#[test]
fn every_rail_of_the_session_takes_the_broadcast_fold() {
    let mut clicked = tree_rail();
    clicked.render(100, 80);
    let mut other = tree_rail();
    other.visibility_changed(false); // another tab's rail: hidden
    let payloads: Vec<String> =
        [clicked.mouse_click(5, 0), clicked.mouse_click(2, 0)].into_iter().map(|o| fold_broadcast(o).1).collect();
    for payload in &payloads {
        assert!(!other.control_pipe(payload).render, "the hidden rail records {payload:?} without painting");
        assert!(!clicked.control_pipe(payload).render, "the echo on the clicked rail is a no-op");
    }
    assert_eq!(other.sessions.badge(), clicked.sessions.badge(), "both rails show the same folds");
    let mut shown = tree_rail();
    shown.render(100, 80);
    assert!(shown.control_pipe(&payloads[0]).render, "a rail on screen repaints the fold");
    other.visibility_changed(true);
    let ansi = other.render(100, 80);
    assert!(ansi.contains("review-pane") && !ansi.contains("team"), "after the tab switch: {ansi:?}");
}

/// The peers an outcome asks a `SessionPreview` of (ICH-649).
fn preview_requests(outcome: &Outcome) -> Vec<String> {
    outcome
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::RequestSessionPreview { name } => Some(name.clone()),
            _ => None,
        })
        .collect()
}

fn zeta_preview(tabs: &[(&str, &[u32])]) -> Option<Vec<crate::sessions::PreviewTab>> {
    Some(crate::sessions::PreviewTab::bounded(
        tabs.iter()
            .map(|&(name, ids)| (name.to_string(), ids.iter().map(|&id| (id, format!("p{id}"), false)).collect())),
    ))
}

#[test]
fn an_expanded_peer_lists_its_idle_tabs_from_the_preview() {
    let mut rt = tree_rail();
    rt.render(100, 80);
    let click = rt.mouse_click(5, 0);
    assert_eq!(preview_requests(&click), ["zeta"], "the expand asks for the peer's tabs");
    assert!(!rt.render(100, 80).contains("shell-only"), "the items' tree until the answer");

    let answer =
        rt.session_preview("zeta", zeta_preview(&[("shell-only", &[3]), ("api", &[7]), ("plugins-only", &[])]));
    assert!(answer.render, "the answer repaints");
    let ansi = rt.render(100, 80);
    let at = |needle: &str| ansi.find(needle).unwrap_or_else(|| panic!("{needle:?} missing: {ansi:?}"));
    assert!(at("shell-only") < at("p3") && at("p3") < at("api"), "a previewed pane shows by title: {ansi:?}");
    assert!(at("api") < at("review-pane"), "Zellij's order: {ansi:?}");
    // Lines: 5 "zeta" heading, 6 the idle tab, 7 its previewed pane, 8 "api",
    // 9 its pane, 10 the plugin-only tab.
    assert_eq!(
        rt.mouse_click(6, 4).effects,
        vec![Effect::SwitchSession { name: "zeta".into(), tab_position: None, pane_id: Some(3) }],
        "an idle tab focuses its previewed first pane, so a moved tab still lands right"
    );
    assert_eq!(
        rt.mouse_click(7, 6).effects,
        vec![Effect::SwitchSession { name: "zeta".into(), tab_position: None, pane_id: Some(3) }],
        "a pane with no item switches to the peer and focuses that pane"
    );
    assert_eq!(
        rt.mouse_click(10, 4).effects,
        vec![Effect::SwitchSession { name: "zeta".into(), tab_position: Some(2), pane_id: None }],
        "a tab with no terminal pane falls back to its Zellij position"
    );
    assert!(rt.session_preview("zeta", None).render, "a failed answer goes back to the items' tree");
    assert!(!rt.render(100, 80).contains("shell-only"));
}

#[test]
fn previews_are_asked_only_on_expand_reveal_or_an_unexplained_push() {
    let mut clicked = tree_rail();
    clicked.render(100, 80);
    let mut hidden = tree_rail();
    hidden.visibility_changed(false);

    let click = clicked.mouse_click(5, 0);
    assert_eq!(preview_requests(&click), ["zeta"]);
    let payload = fold_broadcast(click).1;
    assert!(preview_requests(&clicked.control_pipe(&payload)).is_empty(), "the echo does not ask twice");
    assert!(preview_requests(&hidden.control_pipe(&payload)).is_empty(), "a hidden rail does not ask");
    assert_eq!(preview_requests(&hidden.visibility_changed(true)), ["zeta"], "it asks on its reveal");

    for _ in 0..3 {
        let fire = clicked.timer(1.0, crate::clock::now_epoch_s());
        assert!(preview_requests(&fire).is_empty(), "never from the timer");
    }
    clicked.session_preview("zeta", zeta_preview(&[("api", &[7])]));
    let renamed = r#"{"session_name":"zeta","running":0,"attention":1,
        "tabs":[{"position":0,"name":"api2","panes":[{"pane_id":7,"kind":"claude","status":"pending","label":"review-pane"}]}]}"#;
    assert_eq!(preview_requests(&clicked.global_attention_changed(vec![fresh(renamed)])), ["zeta"], "a renamed tab");
    assert!(
        preview_requests(&clicked.global_attention_changed(vec![fresh(renamed)])).is_empty(),
        "one request in flight per peer"
    );
}

/// ICH-785: a peer still starting answers with no tab, and its shells idle
/// send no push; a push from any session, long enough after, asks again.
#[test]
fn a_push_after_a_failed_preview_asks_again_and_the_tabs_show() {
    let mut rt = tree_rail();
    rt.render(100, 80);
    assert_eq!(preview_requests(&rt.mouse_click(5, 0)), ["zeta"]);
    rt.session_preview("zeta", zeta_preview(&[]));
    assert!(preview_requests(&rt.global_attention_changed(vec![fresh(ZETA)])).is_empty(), "too soon after it");
    for _ in 0..3 {
        assert!(preview_requests(&rt.timer(1.0, crate::clock::now_epoch_s())).is_empty(), "never from the timer");
    }
    // The runtime reads the wall clock: back-date the failure instead of waiting.
    rt.sessions.preview_arrived("zeta", Some(vec![]), 0);
    assert_eq!(preview_requests(&rt.global_attention_changed(vec![fresh(ZETA)])), ["zeta"], "a later push asks");
    assert!(rt.session_preview("zeta", zeta_preview(&[("shell-only", &[3]), ("api", &[7])])).render);
    assert!(rt.render(100, 80).contains("shell-only"), "the peer's tabs show with no reveal");
}

#[test]
fn autocompact_false_on_the_config_pipe_expands_the_peers_and_asks_their_previews() {
    let mut rt = tree_rail();
    assert!(!rt.render(100, 80).contains("review-pane"), "setup: the peer starts collapsed");
    let off = rt.config_pipe(r#"{"autocompact":false}"#);
    assert!(off.render, "the flip repaints");
    assert_eq!(preview_requests(&off), ["zeta"], "a peer it expands asks like a reveal");
    assert!(rt.render(100, 80).contains("review-pane"), "the peer shows its tree");
    assert!(preview_requests(&rt.config_pipe(r#"{"autocompact":false}"#)).is_empty(), "no change, no ask");

    assert_eq!(fold_broadcast(rt.mouse_click(5, 0)).0, ("zeta".to_string(), false), "the button still collapses");
    assert!(!rt.render(100, 80).contains("review-pane"));
}

#[test]
fn session_tree_on_the_config_pipe_asks_for_the_peers_autocompact_false_expands() {
    let mut rt = runtime_with_granted_permission();
    rt.config_pipe(r#"{"autocompact":false}"#);
    rt.tabs_changed(vec![tab(0, "team", false)]);
    rt.global_attention_changed(vec![fresh(ZETA)]);
    assert_eq!(preview_requests(&rt.config_pipe(r#"{"session_tree":true}"#)), ["zeta"]);
    assert!(rt.render(100, 80).contains("review-pane"));
}

/// ICH-752: the mini draws the peers' tab lines, so it keeps their trees,
/// and a peer's edge repaints it.
#[test]
fn a_mini_keeps_the_peer_trees_it_draws() {
    let mut mini =
        runtime_with_config(config::Config { session_tree: true, autocompact: false, mini: true, ..config() });
    mini.load(mini.config.clone());
    mini.global_attention_changed(vec![fresh(ZETA)]);
    let badge = mini.sessions.badge();
    let zeta = badge.iter().find(|e| e.name == "zeta").expect("zeta in the badge");
    assert!(!zeta.collapsed && zeta.tabs.len() == 1, "the tree is in the render key: {zeta:?}");
}

fn replays(outcome: &Outcome) -> bool {
    outcome.effects.contains(&Effect::ReplayGlobalAttention)
}

/// ICH-766: Zellij drops the global attention snapshot of `load` for an
/// instance without the grant, and a grant replays no lost event. Every
/// granted answer subscribes again, so Zellij sends the snapshot again.
#[test]
fn a_granted_answer_asks_for_the_global_attention_snapshot_again() {
    let mut full = PluginRuntime::default();
    full.load(config());
    assert!(replays(&full.permission_result(true)), "a full rail");
    assert!(replays(&full.permission_result(true)), "a repeated answer asks again");
    let mut denied = PluginRuntime::default();
    denied.load(config());
    assert!(!replays(&denied.permission_result(false)), "a denial gets no snapshot");

    let mut mini = runtime_with_config(mini_config());
    let _ = mini.load(mini_config());
    let _ = mini.control_pipe("grant-ready-now");
    assert!(mini.permission.is_requesting(), "the mini asked");
    assert!(replays(&mini.permission_result(true)), "a mini");
}

/// ICH-766: a mini asks for its grant late, so the first `ModeUpdate`, the
/// only one before a mode change, never reached it. The snapshot names the
/// current session: with it the badge has the current session and the
/// peer, and the mini draws the session tree.
#[test]
fn a_mini_with_no_mode_update_takes_its_session_name_from_the_snapshot() {
    let tree = config::Config { session_tree: true, mini: true, ..config() };
    let mut mini = runtime_with_config(tree.clone());
    mini.load(tree);
    mini.permission_result(true);
    mini.tabs_changed(vec![tab(0, "team", true)]);
    (mini.collapsed, mini.hidden) = (true, true);
    let out = mini.global_attention_with_current("work".into(), vec![fresh(ZETA)]);
    assert!(!out.render, "a collapsed mini paints nothing");
    let names: Vec<String> = mini.sessions.badge().into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["work", "zeta"]);
    mini.collapsed = false;
    assert!(mini.visibility_changed(true).render, "its reveal paints the session tree");
    let rail = mini.render(20, 4);
    assert!(rail.contains("wor") && rail.contains("───") && rail.contains("ze"), "both session titles:\n{rail}");
}

/// ICH-766: `ModeUpdate` stays the authority on the session name. It carries
/// a rename at once (and a rename's draft as it is typed), while the
/// snapshot lags a rename by up to a peer scan.
#[test]
fn the_snapshot_name_never_overrides_the_mode_update_one() {
    let names = |rt: &PluginRuntime| rt.sessions.badge().into_iter().map(|e| e.name).collect::<Vec<_>>();
    let mut rt = granted_runtime();
    rt.session_name_changed(Some("work2".into()));
    rt.global_attention_with_current("work".into(), vec![fresh(ZETA)]);
    assert_eq!(names(&rt), ["work2", "zeta"], "a rename the peer scan has not seen yet");

    let mut rt = granted_runtime();
    rt.global_attention_with_current("work".into(), vec![fresh(ZETA)]);
    rt.global_attention_with_current(String::new(), vec![fresh(ZETA)]);
    assert_eq!(names(&rt), ["work", "zeta"], "an empty name clears nothing");
    rt.session_name_changed(Some("renamed".into()));
    assert_eq!(names(&rt), ["renamed", "zeta"], "a later ModeUpdate still renames");
}

/// ICH-766: a rail that missed its `ModeUpdate` had no own session, so a
/// right click on a waiting pane marked nothing seen. The snapshot's name
/// brings it back.
#[test]
fn a_rail_named_by_the_snapshot_marks_panes_seen() {
    let seen = |current: &str| {
        let mut rt = granted_runtime();
        rt.global_attention_with_current(current.into(), vec![fresh(ZETA)]);
        right_click_a_waiting_pane(&mut rt)
    };
    assert_eq!(seen(""), vec![], "no session to mark the pane in");
    assert_eq!(seen("work"), vec![Effect::MarkSeen { session: "work".into(), pane_id: 10 }]);
}

/// Seat a waiting pane 10 in the rail's own tab, render, and right-click its
/// line: the effects a click to mark it seen emits.
fn right_click_a_waiting_pane(rt: &mut PluginRuntime) -> Vec<Effect> {
    rt.tabs_changed(vec![tab(0, "a", true)]);
    rt.own_plugin_tab_changed(Some(0));
    rt.radar.set_tab_panes_for_position(0, vec![pane(10)]);
    rt.push(10, Status::from_wire("pending"));
    let _ = rt.render(100, 80);
    let line = (0..rt.last_render_height as isize)
        .find(|&l| rt.target_at_line(l) == Some((0, Some(10))))
        .expect("pane 10 has a line");
    rt.mouse_right_click(line, 0).effects
}

/// ICH-777 fixtures: a session that took the name `alf` this rail's session
/// had before a rename, with a Claude pane at work and then idle.
const ALF_WORK: &str = r#"{"session_name":"alf","running":1,"attention":0,"pane_kinds":[[7,"claude"]],
    "tabs":[{"name":"api","panes":[{"pane_id":7,"kind":"claude","status":"running","label":"w"}]}]}"#;
const ALF_IDLE: &str = r#"{"session_name":"alf","running":0,"attention":0,
    "tabs":[{"name":"api","panes":[{"pane_id":7,"kind":"other","status":"idle","label":"w"}]}]}"#;

fn badge_names(rt: &PluginRuntime) -> Vec<(String, bool)> {
    rt.sessions.badge().into_iter().map(|e| (e.name, e.is_current)).collect()
}

/// ICH-777: a mini granted within a peer scan of a rename replays a snapshot
/// that still names the session as before. With no `ModeUpdate` to correct
/// it, the next snapshot's name replaces it; the old name kept the session
/// that took it out of the badge (a peer named like the current session).
#[test]
fn an_unconfirmed_session_name_follows_each_snapshot() {
    let mut rt = granted_runtime();
    rt.global_attention_with_current("alf".into(), vec![]);
    let out = rt.global_attention_with_current("zed".into(), vec![fresh(ALF_IDLE)]);
    assert!(out.render, "the session tree changed");
    assert_eq!(badge_names(&rt), [("alf".into(), false), ("zed".into(), true)]);
    let marked = right_click_a_waiting_pane(&mut rt);
    assert_eq!(marked, vec![Effect::MarkSeen { session: "zed".into(), pane_id: 10 }], "not the other session");
}

/// ICH-777: the update that replaces the name must already see the session
/// that took the old one as a peer — ask for its preview (`autocompact
/// false` expands it) and remember its agent kind for when it goes idle.
#[test]
fn the_snapshot_that_renames_the_session_treats_the_old_name_as_a_peer() {
    let tree_off = config::Config { session_tree: true, autocompact: false, ..config() };
    let mut rt = PluginRuntime::default();
    rt.load(tree_off);
    rt.permission_result(true);
    rt.global_attention_with_current("alf".into(), vec![]);
    rt.tabs_changed(vec![tab(0, "team", true)]);
    let out = rt.global_attention_with_current("zed".into(), vec![fresh(ALF_WORK)]);
    assert_eq!(preview_requests(&out), ["alf"]);

    rt.global_attention_with_current("zed".into(), vec![fresh(ALF_IDLE)]);
    let badge = rt.sessions.badge();
    let alf = badge.iter().find(|e| e.name == "alf").expect("alf in the badge");
    let kinds: Vec<&str> = alf.tabs.iter().flat_map(|t| &t.panes).map(|p| p.kind.as_str()).collect();
    assert_eq!(kinds, ["claude"], "the idle pane keeps the kind it reported at work");
}

/// ICH-777: only a `ModeUpdate` that names the session confirms the name;
/// after it no snapshot changes it. A nameless one, or a rename's draft
/// erased to nothing, leaves the name to the snapshot as before.
#[test]
fn only_a_mode_update_with_a_name_confirms_the_session_name() {
    let mut rt = granted_runtime();
    rt.global_attention_with_current("alf".into(), vec![fresh(ZETA)]);
    rt.session_name_changed(Some("alf".into()));
    rt.global_attention_with_current("old".into(), vec![fresh(ZETA)]);
    assert_eq!(badge_names(&rt)[0], ("alf".into(), true), "confirmed by a ModeUpdate that changed nothing");

    let mut rt = granted_runtime();
    rt.global_attention_with_current("alf".into(), vec![fresh(ZETA)]);
    rt.session_name_changed(None);
    rt.global_attention_with_current("zed".into(), vec![fresh(ZETA)]);
    assert_eq!(badge_names(&rt)[0], ("zed".into(), true), "a nameless ModeUpdate confirms nothing");

    let mut rt = granted_runtime();
    rt.session_name_changed(Some("work".into()));
    rt.session_name_changed(Some(String::new()));
    rt.global_attention_with_current("work".into(), vec![fresh(ZETA)]);
    assert_eq!(badge_names(&rt)[0], ("work".into(), true), "an erased draft leaves the name to the snapshot");
}

#[test]
fn with_autocompact_off_a_fresh_rail_shows_and_asks_for_the_peer_it_came_from() {
    // A click on another session's tab moves the client there: that session's
    // rails load fresh, and the session left behind arrives as a peer. Zellij
    // sends the peers before the grant, and the manifest after.
    let tree_off = config::Config { session_tree: true, autocompact: false, ..config() };
    let mut rt = PluginRuntime::default();
    rt.load(tree_off.clone());
    rt.session_name_changed(Some("work".into()));
    assert!(preview_requests(&rt.global_attention_changed(vec![fresh(ZETA)])).is_empty(), "not granted yet");
    assert!(preview_requests(&rt.permission_result(true)).is_empty(), "not placed yet");
    assert_eq!(preview_requests(&rt.tabs_changed(vec![tab(0, "team", true)])), ["zeta"], "the first manifest asks");
    assert!(rt.render(100, 80).contains("review-pane"), "it starts expanded");
    assert!(preview_requests(&rt.tabs_changed(vec![tab(0, "team", true)])).is_empty(), "only the first one");

    // The manifest can land before the grant: the grant asks.
    let mut rt = PluginRuntime::default();
    rt.load(tree_off.clone());
    rt.global_attention_changed(vec![fresh(ZETA)]);
    rt.tabs_changed(vec![tab(0, "team", true)]);
    assert_eq!(preview_requests(&rt.permission_result(true)), ["zeta"]);

    // A fresh rail in a background tab gets no manifest and never `Visible(false)`:
    // it asks nothing until its tab shows.
    let mut rt = PluginRuntime::default();
    rt.load(tree_off);
    rt.permission_result(true);
    assert!(preview_requests(&rt.global_attention_changed(vec![fresh(ZETA)])).is_empty(), "a background rail");
    assert_eq!(preview_requests(&rt.tabs_changed(vec![tab(0, "team", true)])), ["zeta"], "its tab shows");
}

/// ICH-752: a mini on screen asks for its expanded peers' previews like the
/// full rail, on the expand and on its reveal; a collapsed one does not.
#[test]
fn a_mini_on_screen_asks_for_previews_like_the_full_rail() {
    let mut mini = tree_rail();
    mini.config.mini = true;
    mini.render(100, 80);
    let expand = crate::control::Verb::session_fold("zeta", true, 1);
    assert_eq!(preview_requests(&mini.control_pipe(&expand)), ["zeta"], "the expand");
    mini.session_preview("zeta", zeta_preview(&[("api", &[7])]));
    mini.visibility_changed(false);
    assert_eq!(preview_requests(&mini.visibility_changed(true)), ["zeta"], "its reveal");

    let mut collapsed = tree_rail();
    collapsed.config.mini = true;
    (collapsed.collapsed, collapsed.hidden) = (true, true);
    assert!(preview_requests(&collapsed.control_pipe(&expand)).is_empty(), "a collapsed mini does not ask");
}

/// ICH-752: after a toggle only the rail left on screen asks. A manifest
/// that lags behind the toggle shows the mini and its full rail both
/// expanded: the mini waits for the next manifest, and asks then only if it
/// is the one on screen.
#[test]
fn after_a_toggle_only_the_rail_left_on_screen_asks_for_previews() {
    let tree = config::Config { session_tree: true, autocompact: false, mini: true, ..config() };
    let mut loaded = runtime_with_config(tree.clone());
    loaded.load(tree);
    let mut mini = loaded.granted();
    let manifest = |mini: &mut PluginRuntime, own: bool, full: bool| {
        mini.pair_changed(mini_row(own, full));
        preview_requests(&mini.tabs_changed(vec![tab(0, "team", true)]))
    };
    assert!(manifest(&mut mini, true, false).is_empty(), "settled collapsed beside the full rail");
    mini.global_attention_changed(vec![fresh(ZETA)]);

    // Full rail → mini.
    mini.control_pipe("sidebar-toggle");
    assert!(manifest(&mut mini, false, false).is_empty(), "the full rail is still up");
    assert_eq!(manifest(&mut mini, false, true), ["zeta"], "the full rail went down: the mini asks");

    // Mini → full rail.
    mini.session_preview("zeta", zeta_preview(&[("api", &[7])]));
    mini.control_pipe("sidebar-toggle");
    assert!(manifest(&mut mini, false, false).is_empty(), "a manifest older than the mini's collapse");
    assert!(manifest(&mut mini, true, false).is_empty(), "the mini is down");

    // Full rail → mini again, the tab hidden in between: the reveal asks, and
    // settles the request held back, so a later manifest asks nothing.
    mini.control_pipe("sidebar-toggle");
    assert!(manifest(&mut mini, false, false).is_empty(), "held back");
    mini.visibility_changed(false);
    assert_eq!(manifest(&mut mini, false, true), ["zeta"], "the reveal asks");
    mini.session_preview("zeta", zeta_preview(&[("api", &[7])]));
    assert!(manifest(&mut mini, false, true).is_empty(), "nothing is owed after the reveal");

    // The same through `Visible(true)`, the pair learned with no manifest
    // (`session_pair_changed`).
    mini.control_pipe("sidebar-toggle");
    manifest(&mut mini, true, false);
    mini.control_pipe("sidebar-toggle");
    assert!(manifest(&mut mini, false, false).is_empty(), "held back again");
    mini.visibility_changed(false);
    mini.pair_changed(mini_row(false, true));
    assert_eq!(preview_requests(&mini.visibility_changed(true)), ["zeta"], "the reveal asks");
    mini.session_preview("zeta", zeta_preview(&[("api", &[7])]));
    assert!(manifest(&mut mini, false, true).is_empty(), "nothing is owed after that reveal either");
}

#[test]
fn session_tree_off_keeps_the_current_line_in_its_name_place() {
    // Tree off (the default): one compact block, in name order. Line 0 =
    // title, 1 = rule, 2 = "alpha", 3 = own "work" (click-inert), 4 = "zeta".
    let mut rt = runtime_with_granted_permission(); // own session name "work"
    rt.tabs_changed(vec![tab(0, "team", false)]);
    rt.global_attention_changed(vec![
        fresh(r#"{"session_name":"zeta","running":0,"attention":1,"attention_tab_position":2}"#),
        fresh(r#"{"session_name":"alpha","running":1,"attention":0}"#),
    ]);
    rt.render(100, 80);

    assert_eq!(
        rt.mouse_click(2, 0).effects,
        vec![Effect::SwitchSession { name: "alpha".into(), tab_position: None, pane_id: None }]
    );
    assert_eq!(rt.mouse_click(3, 0), Outcome::default(), "own line is click-inert");
    assert_eq!(
        rt.mouse_click(4, 0).effects,
        vec![Effect::SwitchSession { name: "zeta".into(), tab_position: Some(2), pane_id: None }]
    );
}

#[test]
fn clicking_a_session_line_emits_switch_session() {
    // Two live sessions (own "work" + peer "zeta") put two badge lines
    // between the header and the first tab card (`render::render_session_badge`,
    // wired into the body in Task 7). Mirrors
    // `render_records_targets_and_mouse_click_returns_host_effect`'s line-index
    // bookkeeping: Compact density + header:true is a 2-line header (title,
    // rule — "line 2 = tab header" there), so with the badge inserted here:
    // line 0 = title, 1 = rule, 2 = own "work" badge line (click-inert, no
    // cross-session target), 3 = peer "zeta" badge line (clickable).
    let mut rt = runtime_with_granted_permission(); // own session name "work"
    rt.tabs_changed(vec![tab(0, "team", false)]);
    rt.global_attention_changed(vec![fresh(
        r#"{"session_name":"zeta","running":0,"attention":1,"attention_tab_position":2}"#,
    )]);

    let ansi = rt.render(100, 80);
    assert!(ansi.contains("zeta"), "setup: the peer's badge line must actually render");

    let own_click = rt.mouse_click(2, 0);
    assert_eq!(own_click, Outcome::default(), "the own-session badge line has no click target, got {:?}", own_click);

    let peer_click = rt.mouse_click(3, 0);
    assert_eq!(
        peer_click.effects,
        vec![Effect::SwitchSession { name: "zeta".into(), tab_position: Some(2), pane_id: None }]
    );
}

#[test]
fn raced_away_acknowledge_glyph_consumes_the_click_instead_of_showing_the_pane() {
    // A hotspot whose action raced away consumes the click: pane 10's
    // Pending completes on its own (another instance's ack echo, or the
    // agent's next broadcast) with no re-render in between, so the cached
    // rail still shows the acknowledge glyph with nothing Pending behind it.
    let mut rt = runtime_with_pending_panes();
    let (start_col, _) =
        rt.last_rendered.hotspot_at_line(3).expect("pending pane 10 must carry its acknowledge hotspot");

    rt.push(10, Status::from_wire("done"));

    let out = rt.mouse_click(3, start_col);
    assert_eq!(out, Outcome::default(), "a raced-away acknowledge must consume the click, not ShowPane");
}

#[test]
fn right_click_on_peer_session_line_is_inert() {
    let mut rt = runtime_with_granted_permission();
    render_with_badge(&mut rt, fresh(r#"{"session_name":"zeta","running":0,"attention":1}"#));

    let out = rt.mouse_right_click(3, 0);

    assert_eq!(out, Outcome::default());
    assert!(rt.sessions.badge().iter().any(|b| b.name == "zeta"), "fresh peer must remain on the badge");
}

#[test]
fn right_click_on_own_session_line_is_inert() {
    let mut rt = runtime_with_granted_permission();
    render_with_badge(&mut rt, fresh(r#"{"session_name":"zeta","running":0,"attention":1}"#));

    assert_eq!(rt.mouse_right_click(2, 0), Outcome::default());
}

#[test]
fn right_click_on_tab_line_is_inert() {
    let mut rt = runtime_with_granted_permission();
    render_with_badge(&mut rt, fresh(r#"{"session_name":"zeta","running":0,"attention":1}"#));

    assert_eq!(rt.mouse_right_click(5, 0), Outcome::default());
}

#[test]
fn right_click_on_empty_line_is_inert() {
    let mut rt = runtime_with_granted_permission();
    render_with_badge(&mut rt, fresh(r#"{"session_name":"zeta","running":0,"attention":1}"#));

    assert_eq!(rt.mouse_right_click(99, 0), Outcome::default());
}

#[test]
fn right_click_without_permission_is_inert_on_a_session_line() {
    let mut rt = runtime_with_granted_permission();
    render_with_badge(&mut rt, fresh(r#"{"session_name":"zeta","running":0,"attention":1}"#));
    rt.permission = PermissionState::default();

    assert_eq!(rt.mouse_right_click(3, 0), Outcome::default());
    assert!(rt.sessions.badge().iter().any(|b| b.name == "zeta"), "ungranted right-click must not mutate the badge");
}

// ── Right-click: pending-pane acknowledge (issue #5) ───────────────────────

/// Two tabs for the pending-pane acknowledge tests: tab 0 has panes 10
/// (Pending), 11 (Running), 12 (Pending); tab 1 has one pane, 20 (Pending).
/// Rendered once so `last_rendered` carries the click-target map. Line
/// layout, pinned by inspection the same way every other click-mapping test
/// in this file hard-codes its lines (Compact density, header:true):
///   0/1 global header
///   2   tab0 header line   → (tab_position: 0, pane_id: None)
///   3   tab0 pane 10 line  → (0, Some(10)) — Pending
///   4   tab0 pane 11 line  → (0, Some(11)) — Running
///   5   tab0 pane 12 line  → (0, Some(12)) — Pending
///   6   tab1 header line   → (1, None)
///   7   tab1 pane 20 line  → (1, Some(20)) — Pending
fn runtime_with_pending_panes() -> PluginRuntime {
    let mut rt = runtime_with_granted_permission(); // own session "work"

    rt.tabs_changed(vec![tab(0, "a", false), tab(1, "b", false)]);
    rt.radar.set_tab_panes_for_position(0, vec![pane(10), pane(11), pane(12)]);
    rt.radar.set_tab_panes_for_position(1, vec![pane(20)]);
    rt.push(10, Status::from_wire("pending"));
    rt.push(11, Status::from_wire("running"));
    rt.push(12, Status::from_wire("pending"));
    rt.push(20, Status::from_wire("pending"));
    let _ = rt.render(100, 80);
    rt
}

#[test]
fn right_click_on_pending_pane_marks_it_seen_and_leaves_local_state_untouched() {
    let mut rt = runtime_with_pending_panes();

    let out = rt.mouse_right_click(3, 0); // tab0 pane 10, Pending
    assert!(!out.render, "the click itself must not mutate local state — see Effect::MarkSeen's doc");
    assert_eq!(out.effects, vec![Effect::MarkSeen { session: "work".into(), pane_id: 10 }]);

    // Pending survives the click alone: the seen mark is Zellij's, and it
    // comes back as the next manifest.
    assert_eq!(rt.radar.observation(10).unwrap().status, Status::Pending, "no local mutation from the click alone");
}

#[test]
fn acknowledge_waits_for_the_session_name() {
    let mut rt = runtime_with_pending_panes();
    rt.own_session_name.clear();

    assert!(rt.mouse_right_click(3, 0).effects.is_empty(), "no session to address yet");
}

#[test]
fn left_click_requires_the_pending_glyph_cells_but_right_click_keeps_row_wide_parity() {
    let mut rt = runtime_with_pending_panes();
    let (start_col, _) =
        rt.last_rendered.hotspot_at_line(2).expect("pending tab header must carry its acknowledge hotspot");

    // The cell before the glyph keeps ordinary navigation semantics; only the
    // glyph itself acknowledges. `start_col` is display-cell zero based.
    assert_eq!(
        rt.mouse_click(2, start_col.saturating_sub(1)),
        Outcome::with_effects(false, vec![Effect::SwitchTab { position: 0 }]),
    );
    let left = rt.mouse_click(2, start_col);
    assert_eq!(left.effects.len(), 2, "tab hotspot acknowledges both pending panes");

    // Right-click remains deliberately row-wide until zellij#5350 is fixed.
    let right = rt.mouse_right_click(2, 0);
    assert_eq!(right.effects.len(), 2, "right-click parity stays row-wide");
}

#[test]
fn right_click_on_tab_row_marks_every_pending_pane_in_that_tab_only() {
    let mut rt = runtime_with_pending_panes();

    let out = rt.mouse_right_click(2, 0); // tab0 header line, pane_id: None
    assert!(!out.render);
    let acked: Vec<u32> = out
        .effects
        .iter()
        .map(|e| {
            let Effect::MarkSeen { session, pane_id } = e else {
                panic!("expected MarkSeen, got {e:?}");
            };
            assert_eq!(session, "work");
            *pane_id
        })
        .collect();
    assert_eq!(acked.len(), 2, "tab0 has exactly 2 pending panes (10 and 12), got {acked:?}");
    assert!(acked.contains(&10) && acked.contains(&12));
    assert!(!acked.contains(&11), "pane 11 is Running, not Pending — untouched");
    assert!(!acked.contains(&20), "tab1's pending pane must be untouched by a tab0 click");
}

#[test]
fn right_click_on_a_running_pane_row_is_a_strict_no_op() {
    let mut rt = runtime_with_pending_panes();
    assert_eq!(rt.mouse_right_click(4, 0), Outcome::default(), "pane 11 is Running, not Pending");
}

#[test]
fn right_click_on_a_tab_row_with_no_tracked_panes_is_a_strict_no_op() {
    let mut rt = granted_runtime();
    rt.tabs_changed(vec![tab(0, "a", false)]);
    let _ = rt.render(100, 80);
    assert_eq!(rt.mouse_right_click(2, 0), Outcome::default(), "no panes at all in this tab");
}

#[test]
fn own_badge_row_updates_live_as_running_and_attention_move() {
    // `Sessions::set_own` was once dead code: nothing called it, so the own
    // row of the cross-session badge never reflected the running/
    // attention counts actually moving underneath it — it would render
    // whatever it started at (0/0) forever. The fix has
    // `project` call it every pass once the name is known; this pins
    // that the own row's rendered counts actually track a later status edge,
    // not just its state at the moment the name became known.
    let mut rt = runtime_with_granted_permission(); // own session name "work"
                                                    // A second session must exist for the badge to render at all
                                                    // (`render_session_badge` renders zero lines for `entries.len() <= 1`).
    rt.global_attention_changed(vec![fresh(r#"{"session_name":"alpha","running":0,"attention":0}"#)]);
    drive_tabs_and_panes(&mut rt); // tab 0, pane 7

    let before = rt.render(100, 80);
    assert!(!before.contains("work 1"), "setup: own row must start at zero running, got {before:?}");

    rt.push(7, Status::from_wire("running"));
    let after = rt.render(100, 80);
    let running_glyph = Status::Running.glyph_for(GlyphSet::Plain);
    assert!(
        after.contains(&format!("work 1{running_glyph}")),
        "own badge row must show the fresh running count, got {after:?}"
    );
}

/// Helper: two tabs; pane 5 focused in active tab 0, pane 7 in background
/// tab 1. Both panes report Running attention.
fn two_tab_runtime_with_running_panes() -> PluginRuntime {
    let mut rt = runtime_with_config(config());
    rt.tabs_changed(vec![tab(0, "active", true), tab(1, "bg", false)]);
    // Place panes in their tabs.
    rt.radar.set_tab_panes_for_position(0, vec![TerminalPane { id: 5, focused_in_tab: true, ..Default::default() }]);
    rt.radar.set_tab_panes_for_position(1, vec![pane(7)]);
    rt.push(5, Status::Running);
    rt.push(7, Status::Running);
    // Arm the timer chain the way a first tick would.
    rt.timer_fast();
    rt
}

#[test]
fn render_gate_vetoes_repaints_whose_drawn_content_is_unchanged() {
    // Zellij re-reports the pane manifest on plenty of non-changes and
    // delivers it to every tab's instance. Once a render has stamped what is
    // actually on screen, an event that re-derives identical content must not
    // request another repaint — while a tick-driven frame (`force_render`)
    // and a genuine content change still do.
    let mut rt = runtime_with_config(config());
    rt.permission = PermissionState::Resolved { granted: true };
    rt.tabs_changed(vec![tab(0, "work", true)]);

    let mut live = HashSet::new();
    live.insert(7);
    let mut tab_panes = HashMap::new();
    tab_panes.insert(0, vec![TerminalPane { focused_in_tab: true, ..pane(7) }]);
    let manifest =
        || PaneUpdate { tab_panes: tab_panes.clone(), live: live.clone(), theme: None, native: HashMap::new() };

    let first = rt.panes_changed(manifest());
    assert!(first.render, "first manifest is un-stamped content: renders");
    let _ = rt.render(30, 40); // Zellij's render call — stamps last_render_key

    let repeat = rt.panes_changed(manifest());
    assert!(!repeat.render, "identical manifest re-report draws nothing new");

    // Tick-driven frames bypass the gate (spinner/ages animate off now_tick).
    set_status(&mut rt.radar, 7, Status::Running, "working", rt.tick);
    let _ = rt.render(30, 40);
    let tick = rt.timer_fast();
    assert!(tick.render, "animation tick renders even with identical rows");

    // A genuine content change still passes the gate.
    let _ = rt.render(30, 40);
    let edge = rt.push(7, Status::Pending);
    assert!(edge.render, "a real status edge repaints");
}

#[test]
fn noop_report_skips_own_counts_work() {
    // An identical re-report advances nothing: no own-counts re-derive, no
    // render. The pane's own counts can't have moved — the radar
    // generation didn't.
    let mut rt = runtime_with_config(config());
    rt.tabs_changed(vec![tab(0, "work", true)]);
    rt.radar.set_tab_panes_for_position(0, vec![pane(7)]);
    let _ = rt.session_name_changed(Some("main".into()));

    rt.push(7, Status::Running);

    let repeat = rt.push(7, Status::Running);
    assert!(!repeat.render);
    assert!(
        repeat.effects.iter().all(|e| matches!(e, Effect::SetTimeout(_))),
        "an identical re-report may at most re-arm the timer, got {:?}",
        repeat.effects
    );
}

#[test]
fn project_emits_effects_in_canonical_order() {
    // Sole home of the order contract: renames → cwd → SetTimeout
    // — exercising all three effect kinds in one change.
    let mut rt = two_tab_runtime_with_running_panes();
    // `TimerChain::arm` self-guards on the armed cadence; the setup helper's
    // timer tick already armed it, so force the disarmed state to let
    // `project`'s unconditional arm call actually produce a `SetTimeout`.
    rt.timer_chain.disarm_for_test();

    let change = RadarChange {
        render: true,
        renames: vec![TabRename { id: TabId::new(1), name: "renamed".into() }],
        cwd_bootstrap: vec![7],
        ..RadarChange::default()
    };
    let outcome = rt.project(vec![], change, 0);

    let kind = |e: &Effect| match e {
        Effect::RenameTab { .. } => 0,
        Effect::ResolveCwd { .. } => 1,
        Effect::SetTimeout(_) => 2,
        other => panic!("unexpected effect in canonical-order test: {other:?}"),
    };
    let kinds: Vec<i32> = outcome.effects.iter().map(kind).collect();
    let mut sorted = kinds.clone();
    sorted.sort_unstable();
    assert_eq!(
        kinds, sorted,
        "effects must appear in canonical order (renames < cwd < timer); got {:?}",
        outcome.effects
    );
    // All three kinds must actually be present, otherwise the ordering
    // assertion above is vacuous.
    for expected in 0..=2 {
        assert!(kinds.contains(&expected), "expected effect kind {expected} to be present; got {:?}", outcome.effects);
    }
}

#[test]
fn cwd_changed_never_bootstraps_cwd() {
    // Guards the bound documented on `Effect::ResolveCwd`: `cwd_changed`'s
    // `RadarChange` must never carry a `cwd_bootstrap`, or the
    // `ResolveCwd` → `cwd_changed` re-entry could recurse.
    let mut runtime = runtime_with_config(config::Config {
        naming: NamingMode::Managed,
        density: Density::Compact,
        ..config::Config::default()
    });
    runtime.tabs_changed(vec![tab(0, "Tab #1", true)]);
    runtime.radar.set_tab_panes_for_position(0, vec![pane(7)]);

    let change = runtime.radar.cwd_changed(7, "/work/myrepo".into(), NamingMode::Managed);

    assert!(change.cwd_bootstrap.is_empty());
}

#[test]
fn backgrounded_done_lets_the_timer_quiesce() {
    // The headline of the timer-arming rule: a finished agent in a background
    // tab must NOT keep the 1 Hz timer alive forever.
    let mut rt = runtime_with_config(config());
    rt.push(7, Status::Done);

    // The timer quiesces within a bounded number of ticks — a backgrounded
    // Done doesn't pin it awake.
    let mut extra = 0;
    while rt.timer_chain.armed().is_some() {
        rt.timer_fast();
        extra += 1;
        assert!(extra < 4, "timer must quiesce for a backgrounded Done, not tick forever");
    }
    assert!(!rt.timer_should_continue(), "quiesced: nothing left to tick for");

    // The Done stays lit.
    assert_eq!(rt.radar.observation(7).unwrap().status, Status::Done);
}

#[test]
fn flash_keeps_fast_timer_until_cleared() {
    // A flip-to-pending edge arms a two-tick ping flash — even with
    // nothing else running, the timer must keep ticking Fast until the flash
    // itself clears. Mirrors
    // `backgrounded_done_lets_the_timer_quiesce`, which
    // quiesces right away; the flash pins the timer open for its own window.
    let mut rt = runtime_with_config(config());
    rt.tabs_changed(vec![tab(0, "work", true)]);
    rt.radar.set_tab_panes_for_position(0, vec![pane(7)]);

    // Waiting since "now", so the `· Nm` wait tag is still counting.
    let waiting = PaneAttention {
        since_ms: crate::clock::now_epoch_s() * 1000,
        ..program_attention(Status::Pending, "approve?")
    };
    let edge = rt.attention_changed(7, waiting);
    assert!(edge.effects.contains(&Effect::SetTimeout(Cadence::Fast)), "the flip-to-pending edge arms the timer");

    // The flash (armed through tick 2) is still active at tick 1, so the
    // timer must not disarm yet.
    rt.timer_fast();
    assert_eq!(rt.tick, 1);
    assert!(rt.timer_chain.armed().is_some(), "flash still active at tick 1 — timer must stay armed");

    // Tick 2: the flash window has just elapsed (`now_tick < flash_until`,
    // and `flash_until == 2`).
    rt.timer_fast();
    assert_eq!(rt.tick, 2);
    assert!(!rt.radar.has_active_flash(rt.tick), "flash window has elapsed by tick 2");

    // With nothing running, the Fast loop has nothing left — but the
    // pending row's `· Nm` wait tag is still counting, so the timer
    // settles to the 1h-saturating Slow heartbeat rather than disarming
    // outright.
    for _ in 0..3 {
        rt.timer_fast();
    }
    assert!(!rt.timer_should_continue(), "nothing needs the Fast loop");
    assert_eq!(
        rt.timer_chain.armed(),
        Some(Cadence::Slow),
        "an unsaturated pending wait keeps the Slow heartbeat armed"
    );
}

#[test]
fn command_attention_prev_emits_switch_tab() {
    let mut runtime = granted_runtime();
    // tab 0 active (running); tabs 1 and 2 pending → attention.
    // From active 0: Next steps forward to 1, Prev wraps backward to 2.
    runtime.tabs_changed(vec![tab(0, "a", true), tab(1, "b", false), tab(2, "c", false)]);
    runtime.radar.set_tab_panes_for_position(0, vec![pane(10)]);
    runtime.radar.set_tab_panes_for_position(1, vec![pane(11)]);
    runtime.radar.set_tab_panes_for_position(2, vec![pane(12)]);
    set_status(&mut runtime.radar, 10, Status::Running, "working", 1);
    set_status(&mut runtime.radar, 11, Status::Pending, "working", 1);
    set_status(&mut runtime.radar, 12, Status::Pending, "working", 1);

    let out = runtime.control(Verb::AttentionPrev);
    assert_eq!(out.effects, vec![Effect::SwitchTab { position: 2 }]);
}

#[test]
fn control_pipe_dispatches_known_verb() {
    let mut runtime = granted_runtime();
    // tab 0 active (running), tab 1 pending → attention.
    runtime.tabs_changed(vec![tab(0, "a", true), tab(1, "b", false)]);
    runtime.radar.set_tab_panes_for_position(0, vec![pane(10)]);
    runtime.radar.set_tab_panes_for_position(1, vec![pane(11)]);
    set_status(&mut runtime.radar, 10, Status::Running, "working", 1);
    set_status(&mut runtime.radar, 11, Status::Pending, "working", 1);

    // Exercises the full parse → command → effect path through the pipe entry.
    let out = runtime.control_pipe("attention-next");
    assert_eq!(out.effects, vec![Effect::SwitchTab { position: 1 }]);
}

#[test]
fn cadence_seconds_maps_fast_and_slow() {
    // Both cadences are exercised here (rather than only via the wasm-only
    // glue that replays `SetTimeout`) so this pure mapping is host-testable
    // and neither variant reads as dead code under `cargo test`.
    assert_eq!(Cadence::Fast.seconds(), 1.0);
    assert_eq!(Cadence::Slow.seconds(), 60.0);
}

#[test]
fn remote_running_never_arms_fast_cadence() {
    // The regression this feature could most easily cause: a live ssh session
    // must render steady, not spin — and steady means it must never pin the
    // 1 Hz Fast cadence (`AGENTS.md`'s "never poll" rule,
    // `docs/smart-tabs-postmortem.md`).
    let mut rt = runtime_with_config(config());
    let remote = PaneAttention { app: Some("zellij".into()), ..program_attention(Status::Running, "prod-db") };
    let outcome = rt.attention_changed(7, remote);
    assert_eq!(rt.radar.observation(7).unwrap().status, Status::Running);
    assert_eq!(rt.radar.observation(7).unwrap().kind, crate::kind::Kind::Remote);
    assert!(
        !outcome.effects.contains(&Effect::SetTimeout(Cadence::Fast)),
        "a steady remote session must not arm Fast cadence, got {:?}",
        outcome.effects
    );
    assert_ne!(rt.timer_chain.armed(), Some(Cadence::Fast), "steady — nothing here is tick-windowed");
}

#[test]
fn idle_with_fresh_wait_arms_slow_and_repaints() {
    let mut rt = granted_runtime();
    let now = crate::clock::now_epoch_s();
    seed_pending_wait(&mut rt, now);
    assert!(rt.timer_chain.armed().is_none(), "setup: nothing has armed a timer yet");

    // Any event that runs `project` (here, a no-op topology update) must
    // arm the Slow heartbeat — nothing is tick-windowed, but the wait tag
    // is still changing.
    let outcome = rt.tabs_changed(vec![]);
    assert!(
        outcome.effects.contains(&Effect::SetTimeout(Cadence::Slow)),
        "idle with an unsaturated wait must arm Slow, got {:?}",
        outcome.effects
    );
    assert_eq!(rt.timer_chain.armed(), Some(Cadence::Slow));

    // The slow fire itself must render — it exists precisely to repaint
    // the wait tag. A genuine Slow fire (elapsed ~60s), because the
    // repaint clause keys on the fire that landed, not on `desired_cadence`.
    let tick = rt.timer_slow();
    assert!(tick.render, "a slow fire renders to repaint wait tags");
}

#[test]
fn saturated_wait_fully_disarms() {
    // The battery property's full-disarm pin, pre-name (the sibling below
    // pins the same once the name is known).
    let mut rt = granted_runtime();
    // Any epoch older than SATURATE_S relative to the real wall clock —
    // 0 trivially qualifies.
    seed_pending_wait(&mut rt, 0);
    assert_eq!(
        rt.desired_cadence(crate::clock::now_epoch_s()),
        None,
        "a saturated wait tag has nothing left worth ticking for"
    );

    let outcome = rt.tabs_changed(vec![]);
    assert!(
        !outcome.effects.iter().any(|e| matches!(e, Effect::SetTimeout(_))),
        "a fully-saturated idle rail must not arm any timer, got {:?}",
        outcome.effects
    );
    assert!(rt.timer_chain.armed().is_none());
}

#[test]
fn saturated_wait_with_known_name_fully_disarms() {
    // Sibling of `saturated_wait_fully_disarms` with a learned own-session
    // name: the name no longer keeps a heartbeat chain alive (peers come from
    // `GlobalAttentionUpdate`, pushed), so a saturated idle rail disarms fully.
    let mut rt = granted_runtime();
    seed_pending_wait(&mut rt, 0);
    // Seed `last_now_epoch_s` with a real wall-clock capture first, so the
    // arm decision inside `session_name_changed`'s project pass evaluates at
    // true "now" — where the 0-stamped wait above reads as saturated.
    rt.tabs_changed(vec![]);

    let named = rt.session_name_changed(Some("work".into()));
    assert!(
        !named.effects.iter().any(|e| matches!(e, Effect::SetTimeout(_))),
        "learning the name must not arm a timer, got {:?}",
        named.effects
    );
    assert_eq!(rt.timer_chain.armed(), None);
}

// ── spinner frames (`spinner_fps`, `Cadence::Frame`) ─────────────────────────

/// A granted, visible rail at `spinner_fps 4` with one Running agent on
/// pane 5 — the state that wants sub-second spinner frames.
fn spinning_runtime() -> PluginRuntime {
    let mut rt = granted_runtime();
    rt.config.spinner_fps = 4;
    rt.tabs_changed(vec![tab(0, "a", true)]);
    rt.radar.set_tab_panes_for_position(0, vec![pane(5)]);
    rt.push(5, Status::Running);
    rt
}

const FRAME_S: f64 = 0.25;

fn fire(rt: &mut PluginRuntime, elapsed_s: f64) -> Outcome {
    rt.timer(elapsed_s, crate::clock::now_epoch_s())
}

#[test]
fn frame_cadence_arms_for_a_visible_full_speed_spinner() {
    let rt = spinning_runtime();
    assert_eq!(rt.timer_chain.armed(), Some(Cadence::Frame(4)));
    assert_eq!(Cadence::Frame(4).seconds(), FRAME_S);
}

#[test]
fn frame_fires_advance_the_spinner_and_every_second_runs_one_tick() {
    let mut rt = spinning_runtime();
    let (tick0, frame0) = (rt.tick, rt.frame);
    for n in 1..=3 {
        let out = fire(&mut rt, FRAME_S);
        assert_eq!(rt.tick, tick0, "frame {n} is frame-only: the seconds clock holds");
        assert_eq!(rt.frame, frame0 + n);
        assert!(out.render, "a frame repaints");
        assert_eq!(out.effects, vec![Effect::SetTimeout(Cadence::Frame(4))], "and only re-arms");
    }
    // The fourth quarter-second completes a second: the full tick runs.
    fire(&mut rt, FRAME_S);
    assert_eq!((rt.tick, rt.frame), (tick0 + 1, frame0 + 4));
    // Over a longer run the tick stays ~1 Hz.
    for _ in 0..40 {
        fire(&mut rt, FRAME_S);
    }
    assert_eq!((rt.tick, rt.frame), (tick0 + 11, frame0 + 44));
}

#[test]
fn a_late_frame_fire_still_ticks_on_real_elapsed_time() {
    let mut rt = spinning_runtime();
    let tick0 = rt.tick;
    fire(&mut rt, FRAME_S);
    fire(&mut rt, 0.8); // a scheduler hiccup: 1.05s have really passed
    assert_eq!(rt.tick, tick0 + 1, "ticks follow real time, not the fire count");
}

#[test]
fn frames_stand_down_when_hidden_eased_or_opted_out() {
    // Hidden: the next fire re-arms plain Fast and paints nothing.
    let mut rt = spinning_runtime();
    rt.visibility_changed(false);
    let out = fire(&mut rt, FRAME_S);
    assert!(!out.render, "a hidden rail paints no frame");
    assert_eq!(out.effects, vec![Effect::SetTimeout(Cadence::Fast)]);

    // Opted out: `spinner_fps 1` is the plain 1 Hz chain.
    let mut rt = granted_runtime();
    rt.tabs_changed(vec![tab(0, "a", true)]);
    rt.radar.set_tab_panes_for_position(0, vec![pane(5)]);
    rt.push(5, Status::Running);
    assert_eq!(rt.timer_chain.armed(), Some(Cadence::Fast));

    // Eased: past EASE_AFTER_TICKS the glyph blinks per tick, so frames between
    // ticks would repaint an identical rail.
    let mut rt = spinning_runtime();
    rt.tick += crate::render::EASE_AFTER_TICKS + 1;
    assert!(!rt.radar.has_full_speed_spinner(rt.tick));
    for _ in 0..4 {
        fire(&mut rt, FRAME_S);
    }
    assert_eq!(rt.timer_chain.armed(), Some(Cadence::Fast));
}

#[test]
fn fast_to_frame_never_tops_up_a_second_sub_second_chain() {
    // Fast-armed (hidden), then revealed: the in-flight 1s fire must be the
    // one that switches to Frame — a top-up would leave two sub-5s fires in
    // flight that `on_fire` could never tell apart.
    let mut rt = spinning_runtime();
    rt.visibility_changed(false);
    fire(&mut rt, FRAME_S); // re-arms Fast
    let reveal = rt.visibility_changed(true);
    assert!(
        !reveal.effects.iter().any(|e| matches!(e, Effect::SetTimeout(_))),
        "no top-up on reveal, got {:?}",
        reveal.effects
    );
    let out = fire(&mut rt, Cadence::Fast.seconds());
    assert!(out.effects.contains(&Effect::SetTimeout(Cadence::Frame(4))), "the live fire switches cadence");
}

// ── peer spinners (ICH-691) ──────────────────────────────────────────────────

/// The "zeta" peer with one Running pane of `kind` in its tab "api", at work
/// since `since_s`. It animates as `PeerSession::summary` would set it: unless
/// the kind is steady.
fn working_zeta(kind: &str, since_s: u64) -> SessionSummary {
    let animating = !crate::kind::Kind::from_source(kind).is_steady();
    fresh(&format!(
        r#"{{"session_name":"zeta","running":1,"attention":0,"animating":{animating},"tabs":[{{"position":0,"name":"api",
            "panes":[{{"pane_id":7,"kind":"{kind}","status":"running","label":"build it","since_s":{since_s}}}]}}]}}"#
    ))
}

/// A session-tree rail on screen (own "work", one local tab, placed by its
/// manifest) with [`working_zeta`] expanded. Nothing is painted yet.
fn rail_with_working_peer(kind: &str, since_s: u64) -> PluginRuntime {
    let mut rt = runtime_with_granted_permission();
    rt.config.session_tree = true;
    rt.tabs_changed(vec![tab(0, "team", false)]);
    rt.global_attention_changed(vec![working_zeta(kind, since_s)]);
    rt.sessions.set_expanded("zeta", true, 1);
    rt
}

/// A paint as the wasm glue runs it: the frame, then the arm for what it drew.
fn paint(rt: &mut PluginRuntime, rows: usize) -> Vec<Effect> {
    rt.render(rows, 80);
    rt.arm_after_render()
}

#[test]
fn a_peer_spinner_on_screen_arms_the_timer_after_its_paint() {
    let mut rt = rail_with_working_peer("claude", crate::clock::now_epoch_s());
    assert_eq!(rt.timer_chain.armed(), None, "before the paint nothing tells whether the line fits");
    let first = rt.render(100, 80);
    assert_eq!(rt.arm_after_render(), vec![Effect::SetTimeout(Cadence::Fast)]);

    // Each tick repaints the next spinner frame and re-arms on its own.
    let tick = rt.timer_fast();
    assert!(tick.render, "the tick repaints the peer's spinner");
    assert_eq!(tick.effects, vec![Effect::SetTimeout(Cadence::Fast)]);
    assert_ne!(rt.render(100, 80), first, "the glyph moved");
    assert!(rt.arm_after_render().is_empty(), "the chain is armed already");
}

#[test]
fn a_full_speed_peer_spinner_takes_the_frame_cadence_until_it_eases() {
    let now = crate::clock::now_epoch_s();
    let mut rt = rail_with_working_peer("claude", now);
    rt.config.spinner_fps = 4;
    assert_eq!(paint(&mut rt, 100), vec![Effect::SetTimeout(Cadence::Frame(4))]);
    let frame = fire(&mut rt, FRAME_S);
    assert!(frame.render, "a frame repaints");
    assert_eq!(frame.effects, vec![Effect::SetTimeout(Cadence::Frame(4))]);

    // A long run blinks with the tick: a frame between ticks would not move it.
    let mut rt = rail_with_working_peer("claude", now - crate::render::EASE_AFTER_TICKS - 1);
    rt.config.spinner_fps = 4;
    assert_eq!(paint(&mut rt, 100), vec![Effect::SetTimeout(Cadence::Fast)]);
}

#[test]
fn a_steady_peer_pane_never_arms_the_timer() {
    for kind in ["server", "remote"] {
        let mut rt = rail_with_working_peer(kind, crate::clock::now_epoch_s());
        assert!(paint(&mut rt, 100).is_empty(), "{kind}");
        assert_eq!(rt.timer_chain.armed(), None, "{kind}");
    }
}

/// ICH-752: the mini draws a peer's tab line, spinner and all, so the
/// spinner arms its timer like the full rail's tree line does.
#[test]
fn a_mini_arms_the_timer_for_the_peer_spinner_it_draws() {
    let mut rt = rail_with_working_peer("claude", crate::clock::now_epoch_s());
    rt.config.mini = true;
    assert!(!paint(&mut rt, 100).is_empty(), "the paint arms");
    assert!(rt.timer_chain.armed().is_some());
}

#[test]
fn a_peer_spinner_the_rail_does_not_show_never_arms_the_timer() {
    let now = crate::clock::now_epoch_s();
    let unarmed = |rt: &mut PluginRuntime, rows: usize, why: &str| {
        assert!(paint(rt, rows).is_empty(), "{why}");
        assert_eq!(rt.timer_chain.armed(), None, "{why}");
    };

    let mut rt = runtime_with_granted_permission();
    rt.tabs_changed(vec![tab(0, "team", false)]);
    rt.global_attention_changed(vec![working_zeta("claude", now)]);
    unarmed(&mut rt, 100, "`session_tree` off");

    // Cards from here on where the peer still works off screen: it draws no
    // `═` rule, so no header heartbeat (ICH-693) arms in the tree's stead.
    let mut rt = rail_with_working_peer("claude", now);
    rt.config.density = Density::Cards;
    rt.sessions.set_expanded("zeta", false, 2);
    unarmed(&mut rt, 100, "a collapsed peer");

    // A fresh rail in a background tab: no manifest placed it on a screen.
    let mut rt = runtime_with_granted_permission();
    rt.config.session_tree = true;
    rt.global_attention_changed(vec![working_zeta("claude", now)]);
    rt.sessions.set_expanded("zeta", true, 1);
    assert!(rt.render(100, 80).contains("build it"), "setup: the frame holds the spinner");
    unarmed(&mut rt, 100, "a rail no manifest placed");

    // The height cut: the peer's heading shows, its tree does not.
    let mut rt = rail_with_working_peer("claude", now);
    rt.config.density = Density::Cards;
    let cut = (1..20)
        .find(|&rows| {
            let ansi = rt.render(rows, 80);
            ansi.contains("zeta") && !ansi.contains("api")
        })
        .expect("some height cuts the tree under its heading");
    unarmed(&mut rt, cut, "a tree the height cut");
    // A resize paints with no event before it: the paint alone arms.
    assert_eq!(paint(&mut rt, 100), vec![Effect::SetTimeout(Cadence::Fast)], "the resize uncovers the spinner");
}

#[test]
fn a_hidden_rail_stops_ticking_for_a_peer_spinner() {
    let mut rt = rail_with_working_peer("claude", crate::clock::now_epoch_s());
    paint(&mut rt, 100);
    rt.visibility_changed(false);
    let tick = rt.timer_fast();
    assert!(!tick.render, "a hidden rail paints nothing");
    assert_eq!(tick.effects, vec![], "and a peer's spinner no one sees arms nothing");
    assert_eq!(rt.timer_chain.armed(), None);

    assert!(rt.visibility_changed(true).render, "the reveal repaints");
    paint(&mut rt, 100);
    assert_eq!(rt.timer_chain.armed(), Some(Cadence::Fast), "and the spinner ticks again");
}

#[test]
fn a_reveal_arms_nothing_for_a_peer_spinner_that_left_in_the_dark() {
    // Two ways out while the rail is hidden: the peer's agent stops to ask (an
    // event `project` sees), or another rail folds the peer (a broadcast a
    // hidden rail only records).
    type Leave = fn(&mut PluginRuntime);
    let leaves: [(&str, Leave); 2] = [
        ("stops", |rt| drop(rt.global_attention_changed(vec![fresh(ZETA)]))),
        ("folds", |rt| drop(rt.control_pipe(&crate::control::Verb::session_fold("zeta", false, 2)))),
    ];
    // The 1 Hz chain, then the frame chain of the default `spinner_fps`.
    for (spinner_fps, in_flight) in [(1, Cadence::Fast), (4, Cadence::Frame(4))] {
        for (way, leave) in leaves {
            let mut rt = rail_with_working_peer("claude", crate::clock::now_epoch_s());
            // Cards: a folded peer still at work beats no `═` rule (ICH-693).
            rt.config.density = Density::Cards;
            rt.config.spinner_fps = spinner_fps;
            paint(&mut rt, 100);
            rt.visibility_changed(false);
            fire(&mut rt, in_flight.seconds()); // the fire in flight lands and ends the chain
            leave(&mut rt);

            let reveal = rt.visibility_changed(true);
            assert!(reveal.render, "the reveal repaints");
            assert!(
                !reveal.effects.iter().any(|e| matches!(e, Effect::SetTimeout(_))),
                "{way}, {in_flight:?}: the spinner of the last paint is gone, nothing to arm for: {:?}",
                reveal.effects
            );
            assert!(paint(&mut rt, 100).is_empty(), "{way}, {in_flight:?}");
            assert_eq!(rt.timer_chain.armed(), None, "{way}, {in_flight:?}");
        }
    }
}

#[test]
fn the_arm_after_a_paint_reads_the_clock_of_the_frame_fire_before_it() {
    // A peer's spinner on the frame chain, and a local wait one second short
    // of saturating its `· Nm` tag.
    let now = crate::clock::now_epoch_s();
    let mut rt = rail_with_working_peer("claude", now);
    rt.config.spinner_fps = 4;
    seed_pending_wait(&mut rt, now - (crate::render::SATURATE_S - 1));
    paint(&mut rt, 100);
    rt.global_attention_changed(vec![fresh(ZETA)]); // the spinner stops
    paint(&mut rt, 100);
    // The frame fire in flight lands once the wait has saturated: nothing is left to tick for.
    assert_eq!(rt.timer(FRAME_S, now + 2).effects, vec![]);
    // A resize paints with no event before it: its arm sees that same clock,
    // not the older one of the last `project` pass, where the wait still aged.
    assert!(paint(&mut rt, 100).is_empty());
    assert_eq!(rt.timer_chain.armed(), None);
}

#[test]
fn the_timer_stands_down_once_the_peer_spinner_leaves_the_screen() {
    // The 1 Hz chain, then the frame chain of the default `spinner_fps`.
    for (spinner_fps, in_flight) in [(1, Cadence::Fast), (4, Cadence::Frame(4))] {
        let mut rt = rail_with_working_peer("claude", crate::clock::now_epoch_s());
        rt.config.spinner_fps = spinner_fps;
        assert_eq!(paint(&mut rt, 100), vec![Effect::SetTimeout(in_flight)]);
        // The peer's agent stops to ask: the event repaints, the paint drops the spinner.
        assert!(rt.global_attention_changed(vec![fresh(ZETA)]).render);
        assert!(paint(&mut rt, 100).is_empty());
        // Zellij cannot cancel the fire in flight: it lands, repaints nothing and re-arms nothing.
        let landed = fire(&mut rt, in_flight.seconds());
        assert!(!landed.render, "{in_flight:?}");
        assert_eq!(landed.effects, vec![], "{in_flight:?}");
        assert_eq!(rt.timer_chain.armed(), None, "{in_flight:?}");
    }
}

#[test]
fn a_peer_spinner_tops_up_a_slow_armed_timer() {
    let now = crate::clock::now_epoch_s();
    let mut rt = rail_with_working_peer("claude", now);
    seed_pending_wait(&mut rt, now);
    rt.tabs_changed(vec![tab(0, "team", false)]);
    assert_eq!(rt.timer_chain.armed(), Some(Cadence::Slow), "setup: only the wait tag ticks");
    assert_eq!(paint(&mut rt, 100), vec![Effect::SetTimeout(Cadence::Fast)]);
}

// ── eased spinner rate (`min_spinner_fps`, ICH-753) ──────────────────────────

/// Set both spinner rates the way a user does live.
fn set_rates(rt: &mut PluginRuntime, spinner_fps: u32, min_spinner_fps: u32) {
    rt.config_pipe(&format!(r#"{{"spinner_fps":{spinner_fps},"min_spinner_fps":{min_spinner_fps}}}"#));
}

/// A visible rail whose tab "old" has been Running past the ease, and with
/// `fresh_row` a tab "new" that just started.
fn eased_runtime(fresh_row: bool) -> PluginRuntime {
    let mut rt = granted_runtime();
    rt.tabs_changed(vec![tab(0, "old", true), tab(1, "new", false)]);
    rt.radar.set_tab_panes_for_position(0, vec![pane(5)]);
    rt.radar.set_tab_panes_for_position(1, vec![pane(6)]);
    rt.push(5, Status::Running);
    rt.tick += crate::render::EASE_AFTER_TICKS + 1;
    if fresh_row {
        rt.push(6, Status::Running);
    }
    rt
}

/// The spinner frame (0–9) of the first spinning line that names `row`.
fn drawn_frame(rt: &mut PluginRuntime, row: &str) -> usize {
    let ansi = rt.render(100, 80);
    ansi.lines()
        .filter(|l| l.contains(row))
        .find_map(|l| (0..10).find(|&f| l.contains(crate::status::working_spin(f))))
        .unwrap_or_else(|| panic!("no spinning {row:?} line: {ansi}"))
}

/// Land the fire in flight, as long as the armed cadence.
fn land(rt: &mut PluginRuntime) -> Outcome {
    let armed = rt.timer_chain.armed().expect("a live chain");
    fire(rt, armed.seconds())
}

#[test]
fn an_eased_row_spins_at_its_own_rate_alone_or_beside_a_fast_one() {
    const SECONDS: u64 = 5;
    for spinner_fps in 1..=10 {
        for min_fps in 1..=10 {
            let eased_fps = min_fps.min(spinner_fps);
            for fresh_row in [false, true] {
                let case = format!("{min_fps} of {spinner_fps}, fresh row: {fresh_row}");
                let mut rt = eased_runtime(fresh_row);
                set_rates(&mut rt, spinner_fps, min_fps);
                let rate = if fresh_row { spinner_fps } else { eased_fps };
                let cadence = if rate > 1 { Cadence::Frame(rate) } else { Cadence::Fast };
                // The fires in flight from before the rates end at a tick.
                for _ in 0..2 {
                    let tick = rt.tick;
                    while rt.tick == tick {
                        land(&mut rt);
                    }
                }
                assert_eq!(rt.timer_chain.armed(), Some(cadence), "{case}");

                let (tick0, mut fires, mut old_steps, mut new_steps) = (rt.tick, 0, 0, 0);
                let mut old = drawn_frame(&mut rt, "old");
                let mut new = if fresh_row { drawn_frame(&mut rt, "new") } else { 0 };
                while rt.tick < tick0 + SECONDS {
                    assert!(land(&mut rt).render, "{case}: every fire repaints");
                    fires += 1;
                    let next = drawn_frame(&mut rt, "old");
                    let step = (next + 10 - old) % 10;
                    assert!(step <= 1, "{case}: no frame of the loop is skipped or replayed");
                    (old, old_steps) = (next, old_steps + step);
                    if fresh_row {
                        let next = drawn_frame(&mut rt, "new");
                        (new, new_steps) = (next, new_steps + (next + 10 - new) % 10);
                        if eased_fps == spinner_fps {
                            assert_eq!(old, new, "{case}: at one rate both rows show one glyph");
                        }
                    }
                }
                assert_eq!(fires, SECONDS * u64::from(rate), "{case}: a tick is still a second");
                assert_eq!(old_steps as u64, SECONDS * u64::from(eased_fps), "{case}");
                if fresh_row {
                    assert_eq!(
                        new_steps as u64,
                        SECONDS * u64::from(spinner_fps),
                        "{case}: the fresh row keeps its pace"
                    );
                }
            }
        }
    }
}

#[test]
fn an_eased_rate_above_spinner_fps_is_spinner_fps_in_either_key_order() {
    let orders =
        [[r#"{"min_spinner_fps":9}"#, r#"{"spinner_fps":3}"#], [r#"{"spinner_fps":3}"#, r#"{"min_spinner_fps":9}"#]];
    for order in orders {
        let mut rt = eased_runtime(true);
        for raw in order {
            rt.config_pipe(raw);
        }
        for _ in 0..12 {
            land(&mut rt);
            assert_eq!(drawn_frame(&mut rt, "old"), drawn_frame(&mut rt, "new"), "{order:?}");
        }
        assert_eq!(rt.timer_chain.armed(), Some(Cadence::Frame(3)), "{order:?}");
    }
}

#[test]
fn without_an_eased_rate_a_long_run_blinks_on_the_plain_tick() {
    // Never set, and set then taken back on the pipe.
    for off in [None, Some(r#"{"min_spinner_fps":"off"}"#)] {
        let mut rt = eased_runtime(false);
        rt.config_pipe(r#"{"spinner_fps":4}"#);
        if let Some(off) = off {
            set_rates(&mut rt, 4, 2);
            rt.config_pipe(off);
        }
        land(&mut rt);
        for _ in 0..12 {
            assert_eq!(rt.timer_chain.armed(), Some(Cadence::Fast), "{off:?}");
            assert_eq!(drawn_frame(&mut rt, "old") as u64, (rt.tick / 4) % 2, "{off:?}");
            land(&mut rt);
        }
        // A frame fire still in flight has nothing to move: no repaint.
        assert!(!fire(&mut rt, FRAME_S).render, "{off:?}");
    }
}

#[test]
fn a_hidden_rail_takes_no_frames_for_an_eased_row() {
    let mut rt = eased_runtime(false);
    set_rates(&mut rt, 4, 2);
    land(&mut rt);
    assert_eq!(rt.timer_chain.armed(), Some(Cadence::Frame(2)));
    rt.visibility_changed(false);
    let out = land(&mut rt);
    assert!(!out.render, "a hidden rail paints no frame");
    assert_eq!(out.effects, vec![Effect::SetTimeout(Cadence::Fast)]);
}

#[test]
fn an_eased_peer_row_takes_the_eased_rate_on_either_rail() {
    let since = crate::clock::now_epoch_s() - crate::render::EASE_AFTER_TICKS - 1;
    for mini in [false, true] {
        let mut rt = rail_with_working_peer("claude", since);
        rt.config.mini = mini;
        set_rates(&mut rt, 4, 2);
        assert_eq!(paint(&mut rt, 100), vec![Effect::SetTimeout(Cadence::Frame(2))], "mini: {mini}");
        let row = if mini { " 1" } else { "build it" };
        let before = drawn_frame(&mut rt, row);
        assert!(land(&mut rt).render, "mini: {mini}");
        assert_eq!(drawn_frame(&mut rt, row), (before + 1) % 10, "mini: {mini}");
    }
}

#[test]
fn the_header_heartbeat_alone_never_takes_the_eased_rate() {
    let since = crate::clock::now_epoch_s() - crate::render::EASE_AFTER_TICKS - 1;
    let mut rt = rail_with_working_peer("claude", since);
    rt.sessions.set_expanded("zeta", false, 2);
    set_rates(&mut rt, 4, 4);
    assert_eq!(paint(&mut rt, 100), vec![Effect::SetTimeout(Cadence::Fast)]);
    assert_eq!(land(&mut rt).effects, vec![Effect::SetTimeout(Cadence::Fast)]);
}

// ── peer heartbeat (ICH-693) ─────────────────────────────────────────────────

/// "zeta" at work: an agent animates, a service does not.
fn zeta_at_work(animating: bool) -> SessionSummary {
    working_zeta(if animating { "claude" } else { "server" }, crate::clock::now_epoch_s())
}

/// A session-tree rail on screen (the shared config is Compact: it has the
/// `═` rule) with [`zeta_at_work`] folded, as peers start: only the header
/// heartbeat can show its work. Nothing is painted yet.
fn rail_with_folded_peer_at_work(animating: bool) -> PluginRuntime {
    let mut rt = runtime_with_granted_permission();
    rt.config.session_tree = true;
    rt.tabs_changed(vec![tab(0, "team", false)]);
    rt.global_attention_changed(vec![zeta_at_work(animating)]);
    rt
}

#[test]
fn a_folded_peer_at_work_beats_the_header_once_a_second() {
    let mut rt = rail_with_folded_peer_at_work(true);
    // The heartbeat moves with the tick: a frame between ticks would not move it.
    rt.config.spinner_fps = 4;
    let first = rt.render(100, 80);
    assert!(first.contains('◆') && !first.contains("build it"), "setup: a beat, and the peer folded:\n{first}");
    assert_eq!(rt.arm_after_render(), vec![Effect::SetTimeout(Cadence::Fast)]);

    let tick = rt.timer_fast();
    assert!(tick.render, "the tick repaints the heartbeat");
    assert_eq!(tick.effects, vec![Effect::SetTimeout(Cadence::Fast)]);
    assert_ne!(rt.render(100, 80), first, "the ◆ moved");
}

#[test]
fn a_working_peer_folded_or_cut_hands_the_timer_to_the_heartbeat() {
    let now = crate::clock::now_epoch_s();
    // The fold: the frame in flight lands and re-arms at the beat's pace.
    let mut rt = rail_with_working_peer("claude", now);
    rt.config.spinner_fps = 4;
    assert_eq!(paint(&mut rt, 100), vec![Effect::SetTimeout(Cadence::Frame(4))]);
    rt.sessions.set_expanded("zeta", false, 2);
    assert!(paint(&mut rt, 100).is_empty(), "the chain is armed already");
    let landed = fire(&mut rt, FRAME_S);
    assert!(!landed.render, "no spinner frame left to draw");
    assert_eq!(landed.effects, vec![Effect::SetTimeout(Cadence::Fast)]);
    let tick = rt.timer_fast();
    assert!(tick.render, "each tick moves the beat");
    assert_eq!(tick.effects, vec![Effect::SetTimeout(Cadence::Fast)]);

    // The height cut: the tree goes, the rule stays.
    let mut rt = rail_with_working_peer("claude", now);
    rt.config.spinner_fps = 4;
    let cut = (1..20)
        .find(|&rows| {
            let ansi = rt.render(rows, 80);
            ansi.contains("zeta") && !ansi.contains("api")
        })
        .expect("some height cuts the tree under its heading");
    assert_eq!(paint(&mut rt, cut), vec![Effect::SetTimeout(Cadence::Fast)]);
}

#[test]
fn a_peer_heartbeat_the_rail_does_not_show_never_arms_the_timer() {
    let unarmed = |rt: &mut PluginRuntime, why: &str| {
        assert!(paint(rt, 100).is_empty(), "{why}");
        assert_eq!(rt.timer_chain.armed(), None, "{why}");
    };
    unarmed(&mut rail_with_folded_peer_at_work(false), "a peer's steady work");

    let mut rt = runtime_with_granted_permission();
    rt.tabs_changed(vec![tab(0, "team", false)]);
    rt.global_attention_changed(vec![zeta_at_work(true)]);
    unarmed(&mut rt, "`session_tree` off");

    let mut rt = rail_with_folded_peer_at_work(true);
    rt.config.density = Density::Cards;
    unarmed(&mut rt, "cards: no rule to beat");

    let mut rt = rail_with_folded_peer_at_work(true);
    rt.config.mini = true;
    unarmed(&mut rt, "a mini rail");

    // A fresh rail in a background tab: no manifest placed it on a screen.
    let mut rt = runtime_with_granted_permission();
    rt.config.session_tree = true;
    rt.global_attention_changed(vec![zeta_at_work(true)]);
    assert!(rt.render(100, 80).contains('◆'), "setup: the frame holds the beat");
    unarmed(&mut rt, "a rail no manifest placed");
}

/// A rail that keeps no peer trees keeps the flag out of its badge too, so a
/// peer's animating edge never repaints it (`Sessions::badge`).
#[test]
fn a_rail_without_peer_trees_keeps_the_peer_flag_out_of_its_badge() {
    for (session_tree, mini) in [(false, false), (false, true)] {
        let mut rt = runtime_with_granted_permission();
        rt.config.session_tree = session_tree;
        rt.config.mini = mini;
        rt.global_attention_changed(vec![zeta_at_work(true)]);
        assert!(rt.sessions.badge().iter().all(|e| !e.animating), "session_tree {session_tree}, mini {mini}");
    }
    let rt = rail_with_folded_peer_at_work(true);
    assert!(rt.sessions.badge().iter().any(|e| e.animating), "a full session-tree rail keeps it");
}

#[test]
fn a_hidden_rail_stops_ticking_for_a_peer_heartbeat() {
    let mut rt = rail_with_folded_peer_at_work(true);
    paint(&mut rt, 100);
    rt.visibility_changed(false);
    let tick = rt.timer_fast();
    assert!(!tick.render, "a hidden rail paints nothing");
    assert_eq!(tick.effects, vec![], "and a beat no one sees arms nothing");
    assert_eq!(rt.timer_chain.armed(), None);

    assert!(rt.visibility_changed(true).render, "the reveal repaints");
    paint(&mut rt, 100);
    assert_eq!(rt.timer_chain.armed(), Some(Cadence::Fast), "and the beat ticks again");
}

#[test]
fn fast_work_arriving_during_slow_rearms_fast() {
    let mut rt = granted_runtime();
    let now = crate::clock::now_epoch_s();
    seed_pending_wait(&mut rt, now);
    rt.tabs_changed(vec![]);
    assert_eq!(rt.timer_chain.armed(), Some(Cadence::Slow), "setup: slow-armed on a fresh wait");

    // New fast-worthy work (a Running status) arrives while Slow-armed.
    // The earlier-scheduled slow fire is a harmless spurious tick, but a
    // fresh `SetTimeout(Fast)` must also be pushed so the 1s resolution
    // returns promptly.
    let outcome = rt.push(5, Status::Running);
    assert!(
        outcome.effects.contains(&Effect::SetTimeout(Cadence::Fast)),
        "fast work arriving during a slow arm must re-arm Fast, got {:?}",
        outcome.effects
    );
    assert_eq!(rt.timer_chain.armed(), Some(Cadence::Fast));
}

/// Shared setup for the stale-fire dedup tests: Slow-armed on a fresh
/// wait (one fire in flight), then a Running broadcast tops up Fast
/// (a second, non-cancellable fire in flight).
fn slow_armed_then_fast_topup() -> PluginRuntime {
    let mut rt = granted_runtime();
    let now = crate::clock::now_epoch_s();
    seed_pending_wait(&mut rt, now);
    rt.tabs_changed(vec![]); // arms Slow: one fire in flight
    assert_eq!(rt.timer_chain.armed(), Some(Cadence::Slow), "setup: slow-armed on a fresh wait");
    let outcome = rt.push(5, Status::Running);
    assert!(
        outcome.effects.contains(&Effect::SetTimeout(Cadence::Fast)),
        "setup: the top-up must arm Fast, got {:?}",
        outcome.effects
    );
    rt
}

#[test]
fn live_fast_fire_processes_then_stale_slow_fire_is_swallowed() {
    // The COMMON arrival order after a Slow→Fast top-up: the fast fire
    // (armed for 1s) lands first; the stale slow fire lands up to 59s
    // later. The fast fire must process normally — swallowing it by count
    // alone would freeze the tick clock (spinner, debounce, TTL, flash)
    // until the slow fire finally landed, while Fast-worthy work runs.
    let mut rt = slow_armed_then_fast_topup();

    // The live fast fire (elapsed ~1s) ticks and re-arms exactly once.
    let tick_before = rt.tick;
    let live = rt.timer_now(1.0);
    assert_eq!(rt.tick, tick_before + 1, "the live fast fire ticks");
    let rearms = live.effects.iter().filter(|e| matches!(e, Effect::SetTimeout(_))).count();
    assert_eq!(rearms, 1, "the live fire re-arms exactly once, got {:?}", live.effects);
    assert!(live.effects.contains(&Effect::SetTimeout(Cadence::Fast)), "running work keeps the Fast cadence");

    // The STALE slow fire (elapsed ~60s) lands second, with the re-armed
    // fast fire still in flight: swallowed whole — no tick advance, no
    // effects, the live arm untouched. Ticking it would re-arm a
    // second persistent chain.
    let tick_before = rt.tick;
    let stale = rt.timer_now(60.0);
    assert_eq!(stale, Outcome::none(), "a stale slow fire must be swallowed whole");
    assert_eq!(rt.tick, tick_before, "a swallowed fire must not advance the tick");
    assert_eq!(rt.timer_chain.armed(), Some(Cadence::Fast), "a swallowed fire must not disturb the live arm");

    // Steady state: exactly one chain remains and keeps ticking.
    let next = rt.timer_now(1.0);
    assert_eq!(rt.tick, tick_before + 1, "the surviving chain keeps ticking");
    assert!(
        next.effects.contains(&Effect::SetTimeout(Cadence::Fast)),
        "the surviving chain re-arms, got {:?}",
        next.effects
    );
}

#[test]
fn stale_slow_fire_landing_first_is_swallowed() {
    // The RARE arrival order (top-up in the slow window's final second):
    // the stale slow fire lands before the fast one. It must be swallowed
    // — another fire is in flight and its elapsed marks it slow-armed —
    // and the fast fire then processes normally.
    let mut rt = slow_armed_then_fast_topup();

    let tick_before = rt.tick;
    let stale = rt.timer_now(60.0);
    assert_eq!(stale, Outcome::none(), "a stale slow fire must be swallowed whole");
    assert_eq!(rt.tick, tick_before, "a swallowed fire must not advance the tick");
    assert_eq!(rt.timer_chain.armed(), Some(Cadence::Fast), "a swallowed fire must not disturb the live arm");

    // The surviving fast fire ticks normally and re-arms exactly once.
    let live = rt.timer_now(1.0);
    assert_eq!(rt.tick, tick_before + 1, "the live fire ticks");
    let rearms = live.effects.iter().filter(|e| matches!(e, Effect::SetTimeout(_))).count();
    assert_eq!(rearms, 1, "the live fire re-arms exactly once, got {:?}", live.effects);
    assert!(live.effects.contains(&Effect::SetTimeout(Cadence::Fast)), "running work keeps the Fast cadence");
}

#[test]
fn lone_slow_fire_processes_as_the_live_chain() {
    // A slow fire with no other fire in flight IS the live chain — its
    // 60s elapsed must not get it swallowed, or the wait-tag repaint it
    // exists for would die.
    let mut rt = granted_runtime();
    let now = crate::clock::now_epoch_s();
    seed_pending_wait(&mut rt, now);
    rt.tabs_changed(vec![]); // arms Slow: the only fire in flight
    assert_eq!(rt.timer_chain.armed(), Some(Cadence::Slow));

    let tick = rt.timer_now(60.0);
    assert!(tick.render, "the lone slow fire processes and repaints wait tags");
    assert!(
        tick.effects.contains(&Effect::SetTimeout(Cadence::Slow)),
        "the lone slow chain re-arms itself, got {:?}",
        tick.effects
    );
}

// ── Timer-chain simulation ──────────────────────────────────────────────
//
// `FireSim` drives `PluginRuntime::timer` through a real fire-order
// simulation (not hand-picked `elapsed_s` values); `timer_chain_fuzz` uses it
// to search thousands of random event/fire orderings for a stranded chain.

/// A one-shot, non-cancellable `set_timeout` queue, exactly like Zellij's:
/// every `Effect::SetTimeout` schedules a real future fire at `now + dur`,
/// and fires are delivered in absolute-time order (never reordered) —
/// mirroring lib.rs's `set_timeout(cadence.seconds())` and Zellij's own
/// single-threaded event loop. Used to drive `PluginRuntime::timer` the way
/// production actually does, instead of hand-picking `elapsed_s` values.
///
/// Also owns the virtual wall clock: `timer` takes `now_epoch_s` as a plain
/// argument (the module's clock doctrine — no clock to mock), and the
/// harness passes [`FireSim::now_epoch_s`] with each popped fire, so the
/// wall-clock-keyed gates inside `timer` see time advance in lockstep with
/// the fires instead of standing still at test speed.
struct FireSim {
    now_ms: u64,
    /// Real epoch at construction — virtual time counts up from here, so the
    /// epochs handed to `timer` stay monotone with the real-clock captures
    /// domain events take outside the FireSim.
    base_epoch_s: u64,
    queue: std::collections::BinaryHeap<std::cmp::Reverse<(u64, u64)>>,
}
impl FireSim {
    fn new() -> Self {
        Self { now_ms: 0, base_epoch_s: crate::clock::now_epoch_s(), queue: Default::default() }
    }
    /// The virtual "now" a fire popped at this instant should carry into
    /// `timer` — what production's `clock::now_epoch_s()` capture is to a
    /// real fire.
    fn now_epoch_s(&self) -> u64 {
        self.base_epoch_s + self.now_ms / 1000
    }
    fn schedule_from(&mut self, effects: &[Effect]) {
        for e in effects {
            if let Effect::SetTimeout(c) = e {
                let dur_ms = (c.seconds() * 1000.0).round() as u64;
                self.queue.push(std::cmp::Reverse((self.now_ms + dur_ms, dur_ms)));
            }
        }
    }
    /// Pop the earliest scheduled fire and report it as `timer()` wants:
    /// `elapsed_s` = the duration it was armed with (matches lib.rs's
    /// documented approximation). Advances the virtual clock to match —
    /// read it back via [`FireSim::now_epoch_s`].
    fn pop(&mut self) -> Option<f64> {
        let std::cmp::Reverse((at, dur_ms)) = self.queue.pop()?;
        self.now_ms = at;
        Some(dur_ms as f64 / 1000.0)
    }
}

mod timer_chain_fuzz {
    use super::*;
    use proptest::prelude::*;

    #[derive(Clone, Debug)]
    enum Step {
        /// Pop and deliver the earliest scheduled fire (real FIFO order).
        Fire,
        /// A domain edge that can flip `needs_fast_ticks` — the real trigger
        /// for a Slow<->Fast cadence transition.
        SetRunning(bool),
        /// The cross-session cycle's own direct `arm_timer_if_needed` call
        /// site (`control()`), which bypasses `project()` entirely.
        SessionCycle,
        /// The other direct call site: a toggle on a full rail that knows no
        /// mini arms the ticks its look waits (`sidebar_toggle`).
        SidebarToggle,
    }

    fn arb_step() -> impl Strategy<Value = Step> {
        prop_oneof![
            4 => Just(Step::Fire),
            1 => any::<bool>().prop_map(Step::SetRunning),
            1 => Just(Step::SessionCycle),
            1 => Just(Step::SidebarToggle),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2000))]
        #[test]
        fn timer_chain_never_starves_a_session_that_wants_ticks(
            steps in proptest::collection::vec(arb_step(), 0..300)
        ) {
            let mut rt = PluginRuntime {
                permission: PermissionState::Resolved { granted: true },
                config: config(),
                ..Default::default()
            };
            let mut sim = FireSim::new();
            let named = rt.session_name_changed(Some("work".into()));
            sim.schedule_from(&named.effects);
            drive_tabs_and_panes(&mut rt);

            for step in steps {
                match step {
                    Step::Fire => {
                        if let Some(elapsed) = sim.pop() {
                            let out = rt.timer(elapsed, sim.now_epoch_s());
                            sim.schedule_from(&out.effects);
                        }
                    }
                    Step::SetRunning(running) => {
                        let status = if running { "running" } else { "done" };
                        let out = rt.push(7, Status::from_wire(status));
                        sim.schedule_from(&out.effects);
                    }
                    Step::SessionCycle => {
                        let out = rt.control(Verb::SessionNext);
                        sim.schedule_from(&out.effects);
                    }
                    Step::SidebarToggle => {
                        let out = rt.control(Verb::SidebarToggle);
                        sim.schedule_from(&out.effects);
                    }
                }
                // The invariant: whenever the runtime wants a cadence, a
                // physical timer is outstanding — otherwise the chain has
                // permanently stranded itself; no future event will ever
                // revive it, because nothing is left to arm/on_fire from.
                prop_assert!(
                    rt.desired_cadence(rt.last_now_epoch_s).is_none() || !sim.queue.is_empty(),
                    "TimerChain starved: no physical timer outstanding \
                     (armed={:?}) after step, though a cadence is wanted",
                    rt.timer_chain.armed(),
                );
            }

            // Stronger post-condition, independent of the starve check
            // above: after the random churn stops, force any dangling
            // busy edge closed (a *still-running*
            // agent legitimately keeps Fast armed forever — that's correct,
            // not a bug, so it must not be mistaken for one here) and let
            // no more domain events land. A generous drain (well past
            // the flash window and any plausible stacked-stale-fire
            // backlog) must reach full disarm — catching a chain that's
            // stuck "armed" on paper but only ever fires (or only ever gets
            // swallowed as stale) without ever settling.
            let close = rt.push(7, Status::from_wire("done"));
            sim.schedule_from(&close.effects);
            let mut drained = false;
            for _ in 0..5000 {
                let Some(elapsed) = sim.pop() else {
                    drained = true;
                    break;
                };
                let out = rt.timer(elapsed, sim.now_epoch_s());
                sim.schedule_from(&out.effects);
            }
            prop_assert!(
                drained,
                "the chain never fully disarmed within 5000 drained fires after churn stopped \
                 (armed={:?}, queue_len={})",
                rt.timer_chain.armed(),
                sim.queue.len(),
            );
        }
    }
}

// ── Visibility gate ─────────────────────────────────────────────────────

/// A granted, named runtime with one tab, one tracked pane (7) running, and
/// a first frame drawn — the steady state every hidden-rail test starts from.
fn painted_runtime() -> PluginRuntime {
    let mut rt = runtime_with_granted_permission();
    drive_tabs_and_panes(&mut rt);
    rt.push(7, Status::from_wire("running"));
    let _ = rt.render(30, 40);
    rt
}

/// A one-tab, one-pane manifest: pane 7 in tab 0 reporting Running, default theme.
fn manifest_with_pane_7() -> PaneUpdate {
    let running =
        crate::attention::NativePane { attention: program_attention(Status::Running, "working"), ..Default::default() };
    PaneUpdate {
        tab_panes: HashMap::from([(0, vec![pane(7)])]),
        live: HashSet::from([7]),
        theme: None,
        native: HashMap::from([(7, running)]),
    }
}

#[test]
fn hidden_rail_ticks_its_state_but_never_paints() {
    // Every tick still advances the tick clock (flash windows) so a hidden
    // instance stays in lockstep with its visible siblings — it just does not
    // paint the frame nobody can see.
    let mut rt = painted_runtime();
    rt.push(9, Status::Running);

    let hide = rt.visibility_changed(false);
    assert_eq!(hide, Outcome::none(), "going dark is silent: nothing to paint, nothing to write");

    for _ in 0..2 {
        let tick = rt.timer_fast();
        assert!(!tick.render, "a hidden rail never paints a tick frame");
        assert!(
            tick.effects.contains(&Effect::SetTimeout(Cadence::Fast)),
            "…but keeps the Fast chain alive for the animating row, got {:?}",
            tick.effects
        );
    }
    assert_eq!(rt.tick, 2, "the tick clock advanced on schedule while hidden");
}

#[test]
fn reveal_repaints_once_even_when_the_rows_did_not_change() {
    // While hidden the instance painted nothing, so whatever the rows-diff
    // gate remembers as "on screen" is what was there BEFORE the tab went
    // dark. A reveal must paint regardless of the key compare.
    let mut rt = painted_runtime();
    rt.visibility_changed(false);
    assert!(!rt.timer_fast().render);

    let reveal = rt.visibility_changed(true);
    assert!(reveal.render, "reveal repaints the frame that was skipped");

    let again = rt.visibility_changed(true);
    assert_eq!(again, Outcome::none(), "a repeated Visible(true) is a no-op");
    assert!(rt.timer_fast().render, "visible again: tick frames paint as before");
}

#[test]
fn a_manifest_proves_the_rail_visible() {
    // Zellij routes TabUpdate/PaneUpdate to the active tab's plugins only,
    // so receiving one is proof of visibility — the belt-and-braces for a
    // lost Visible(true), whose failure mode would be a rail that never
    // paints again.
    let mut rt = painted_runtime();
    rt.visibility_changed(false);
    assert!(!rt.timer_fast().render);

    rt.tabs_changed(vec![tab(0, "a", true)]);
    assert!(rt.timer_fast().render, "a TabUpdate un-hides the rail");

    rt.visibility_changed(false);
    rt.panes_changed(manifest_with_pane_7());
    assert!(rt.timer_fast().render, "a PaneUpdate un-hides the rail");
}

// ── Selectability: the rail is passive only once it has a terminal neighbor ──
//
// Zellij closes any tab whose tiled panes are all non-selectable
// (`Screen::render` → `tabs_to_close`), and a `children` placeholder nested in
// a split spawns NO terminal when the tab body is empty (zellij#5618, #3247).
// A rail that went `SetSelectable(false)` at load therefore closed the tab —
// and, as the last tab, the whole session ("Bye from Zellij!", issue #46). The
// runtime now flips to passive only after a `PaneUpdate` shows a terminal pane
// sharing its tab — a latch (`own_tab_saw_terminal`), emitted on change only.

fn selectable_effects(outcome: &Outcome) -> Vec<bool> {
    outcome
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::SetSelectable(v) => Some(*v),
            _ => None,
        })
        .collect()
}

fn manifest(tab_panes: HashMap<usize, Vec<TerminalPane>>) -> PaneUpdate {
    let live = tab_panes.values().flatten().map(|p| p.id).collect();
    PaneUpdate { tab_panes, live, theme: None, native: HashMap::new() }
}

#[test]
fn rail_turns_passive_only_once_a_terminal_pane_shares_its_tab() {
    // Declared selectable at load, then granted — the steady state of every
    // rail after the first run.
    let mut runtime = PluginRuntime::default();
    runtime.load(config());
    runtime.permission = PermissionState::Resolved { granted: true };
    runtime.tabs_changed(vec![tab(0, "Tab #1", true)]);
    runtime.own_plugin_tab_changed(Some(0));

    // Rail-only tab (the issue #46 layout): no terminal in tab 0 — stay
    // selectable so Zellij keeps the tab (and the session) alive. Terminals
    // in OTHER tabs don't count.
    let alone = runtime.panes_changed(manifest(HashMap::from([(0, vec![]), (1, vec![pane(9)])])));
    assert_eq!(selectable_effects(&alone), Vec::<bool>::new(), "already selectable: no edge");

    // A terminal appears in the rail's own tab → passive, so it never steals
    // focus from the shell.
    let joined = runtime.panes_changed(manifest(HashMap::from([(0, vec![pane(7)]), (1, vec![pane(9)])])));
    assert_eq!(selectable_effects(&joined), vec![false]);

    // Steady state: identical manifests emit nothing (emit on change only).
    let again = runtime.panes_changed(manifest(HashMap::from([(0, vec![pane(7)]), (1, vec![pane(9)])])));
    assert_eq!(selectable_effects(&again), Vec::<bool>::new());

    // The tab's terminals vanish (its last shell exited): the rail must STAY
    // passive. Zellij's `ClosePane` arm reports this manifest before its
    // deferred render closes the now-terminal-less tab; a rail that flipped
    // back to selectable here would beat that render and keep a dead tab —
    // and the session — alive (verified live). Latch, not level.
    let emptied = runtime.panes_changed(manifest(HashMap::from([(0, vec![]), (1, vec![pane(9)])])));
    assert_eq!(selectable_effects(&emptied), Vec::<bool>::new());
}

#[test]
fn rail_without_a_known_tab_stays_selectable() {
    // The manifest never located this plugin's pane (`own_plugin_tab_changed(None)`):
    // with no evidence of a terminal neighbor, the safe side is selectable.
    let mut runtime = granted_runtime();
    runtime.own_plugin_tab_changed(None);
    let outcome = runtime.panes_changed(manifest(HashMap::from([(0, vec![pane(7)])])));
    assert_eq!(selectable_effects(&outcome), vec![true], "first sync declares the state explicitly");
}

#[test]
fn requesting_rail_stays_selectable_despite_a_terminal_neighbor() {
    // Zellij's y/n prompt is tied to the requesting pane — it must remain
    // focusable until the answer lands, terminal neighbor or not.
    let mut runtime = PluginRuntime::default();
    let load = runtime.load(config());
    assert!(runtime.permission.is_requesting());
    assert_eq!(selectable_effects(&load), vec![true]);

    runtime.own_plugin_tab_changed(Some(0));
    let with_terminal = runtime.panes_changed(manifest(HashMap::from([(0, vec![pane(7)])])));
    assert_eq!(selectable_effects(&with_terminal), Vec::<bool>::new(), "prompt pending: stay selectable");

    // Grant lands: the prompt is gone AND a terminal neighbor is known → passive.
    let granted = runtime.permission_result(true);
    assert_eq!(selectable_effects(&granted), vec![false]);
}

#[test]
fn granted_rail_in_a_rail_only_tab_stays_selectable_after_the_prompt() {
    // The grant resolves while the rail is still the tab's only pane: the
    // prompt is gone, but there is still nothing else to focus — no flip.
    let mut runtime = PluginRuntime::default();
    runtime.load(config());
    runtime.own_plugin_tab_changed(Some(0));
    runtime.panes_changed(manifest(HashMap::from([(0, vec![])])));

    let granted = runtime.permission_result(true);
    assert_eq!(selectable_effects(&granted), Vec::<bool>::new());
}

// ── show_mode: the Zellij input mode on the footer ──

fn mode_runtime(show_mode: bool) -> PluginRuntime {
    let mut rt = PluginRuntime {
        permission: PermissionState::Resolved { granted: true },
        config: config(),
        ..Default::default()
    };
    rt.config.show_mode = show_mode;
    drive_tabs_and_panes(&mut rt);
    rt.push(7, Status::from_wire("running"));
    // Name already known, so the mode events below carry no news but the mode.
    let _ = rt.session_name_changed(Some("work".into()));
    let _ = rt.render(40, 30);
    rt
}

/// `mode_runtime` after a first `ModeUpdate` has brought the theme, so the
/// mode events below carry no color news either.
fn themed_mode_runtime(show_mode: bool) -> PluginRuntime {
    let mut rt = mode_runtime(show_mode);
    let _ = rt.mode_changed(Some("work".into()), crate::mode::Mode::Normal, latte_palette());
    let _ = rt.render(40, 30);
    rt
}

#[test]
fn mode_change_with_show_mode_off_requests_no_render() {
    let mut rt = themed_mode_runtime(false);
    let out = rt.mode_changed(Some("work".into()), crate::mode::Mode::Locked, latte_palette());
    assert!(!out.render, "off: a mode change costs no repaint");
    let out = rt.mode_changed(Some("work".into()), crate::mode::Mode::Normal, latte_palette());
    assert!(!out.render);
    assert!(!rt.render(40, 30).contains("NORMAL"), "off: no label drawn");
}

#[test]
fn mode_change_with_show_mode_on_repaints_once_per_distinct_mode() {
    use crate::mode::Mode;
    let mut rt = themed_mode_runtime(true);
    let first = rt.mode_changed(Some("work".into()), Mode::Locked, latte_palette());
    assert!(first.render, "the first mode is news");
    assert!(rt.render(40, 30).contains("LOCKED"));
    let repeat = rt.mode_changed(Some("work".into()), Mode::Locked, latte_palette());
    assert!(!repeat.render, "an identical mode is not");
    let next = rt.mode_changed(None, Mode::Pane, latte_palette());
    assert!(next.render, "a new mode repaints even without a session name");
    assert!(rt.render(40, 30).contains("PANE"));
}

#[test]
fn a_nameless_mode_update_with_show_mode_off_is_a_no_op() {
    // The production path for a `ModeUpdate` that carries no session name:
    // with the label off it must stay the no-op it was before `mode_changed`.
    let mut rt = themed_mode_runtime(false);
    let out = rt.mode_changed(None, crate::mode::Mode::Locked, latte_palette());
    assert!(!out.render, "got {:?}", out.effects);
    assert!(out.effects.is_empty(), "got {:?}", out.effects);
}

#[test]
fn the_first_named_mode_update_paints_the_label() {
    let mut rt = PluginRuntime {
        permission: PermissionState::Resolved { granted: true },
        config: config(),
        ..Default::default()
    };
    rt.config.show_mode = true;
    drive_tabs_and_panes(&mut rt);
    let out = rt.mode_changed(Some("work".into()), crate::mode::Mode::Normal, latte_palette());
    assert!(out.render, "the first shown mode repaints");
}

#[test]
fn mode_change_on_a_hidden_rail_requests_no_render() {
    let mut rt = themed_mode_runtime(true);
    let _ = rt.visibility_changed(false);
    assert!(!rt.mode_changed(Some("work".into()), crate::mode::Mode::Locked, latte_palette()).render);
}

#[test]
fn show_mode_live_toggle_repaints_and_shows_the_last_seen_mode() {
    let mut rt = themed_mode_runtime(false);
    let _ = rt.mode_changed(Some("work".into()), crate::mode::Mode::Scroll, latte_palette());
    let on = rt.config_pipe(r#"{"show_mode":true}"#);
    assert!(on.render, "the toggle repaints");
    assert!(rt.render(40, 30).contains("SCROLL"), "the mode seen while off is shown once on");
    let off = rt.config_pipe(r#"{"show_mode":false}"#);
    assert!(off.render);
    assert!(!rt.render(40, 30).contains("SCROLL"));
}

// ── theme color sources: Zellij theme palette > pane default_bg > fallback (#85) ──

/// A truecolor theme whose `text_unselected` pair is catppuccin-latte's.
fn latte_palette() -> theme::ThemePalette {
    let rgb = theme::ThemeColor::Rgb;
    theme::ThemePalette {
        text_base: rgb((76, 79, 105)),
        text_background: rgb((220, 224, 232)),
        text_emphasis_0: rgb((254, 100, 11)),
        success_emphasis_3: rgb((30, 102, 245)),
        error_base: rgb((210, 15, 57)),
        error_emphasis_0: rgb((223, 142, 29)),
        success_base: rgb((64, 160, 43)),
    }
}

/// `latte_palette`'s panel colors.
fn latte() -> theme::DerivedColors {
    theme::DerivedColors::from_theme_palette((220, 224, 232), (76, 79, 105)).unwrap()
}

/// Colors a pane reported via OSC 10/11.
fn pane_colors() -> theme::DerivedColors {
    theme::DerivedColors::from_bg_fg((0, 0, 0), (200, 200, 200))
}

#[test]
fn theme_palette_is_used_when_no_pane_reports_colors() {
    // Zellij leaves every pane's default_bg null (manifests carry
    // `theme: None`), so the ModeUpdate palette must win over the fallback.
    let mut rt = mode_runtime(false);
    assert_eq!(rt.theme, theme::DerivedColors::default());
    let out = rt.mode_changed(Some("work".into()), crate::mode::Mode::Normal, latte_palette());
    assert!(out.render, "a new palette repaints even with show_mode off");
    assert_eq!(rt.theme, latte());
    let _ = rt.panes_changed(manifest_with_pane_7());
    assert_eq!(rt.theme, latte(), "a colorless manifest keeps the palette");
    let again = rt.mode_changed(Some("work".into()), crate::mode::Mode::Normal, latte_palette());
    assert!(!again.render, "an unchanged palette costs no repaint");
}

#[test]
fn a_usable_theme_palette_outranks_pane_reported_colors() {
    // Pane colors first, then the theme: the theme wins.
    let mut rt = mode_runtime(false);
    let _ = rt.panes_changed(PaneUpdate { theme: Some(pane_colors()), ..manifest_with_pane_7() });
    assert_eq!(rt.theme, pane_colors());
    let _ = rt.mode_changed(Some("work".into()), crate::mode::Mode::Normal, latte_palette());
    assert_eq!(rt.theme, latte(), "the active Zellij theme is the primary source");
    // Theme first, then pane colors: the theme still wins.
    let _ = rt.panes_changed(PaneUpdate { theme: Some(pane_colors()), ..manifest_with_pane_7() });
    assert_eq!(rt.theme, latte());
}

#[test]
fn an_unusable_theme_palette_falls_back_to_pane_reported_colors() {
    let mut rt = mode_runtime(false);
    let _ = rt.panes_changed(PaneUpdate { theme: Some(pane_colors()), ..manifest_with_pane_7() });
    let _ = rt.mode_changed(Some("work".into()), crate::mode::Mode::Normal, latte_palette());
    assert_eq!(rt.theme, latte());
    // Too little contrast between text base and background to tell bg from fg.
    let flat = theme::ThemePalette {
        text_base: theme::ThemeColor::Rgb((252, 252, 252)),
        text_background: theme::ThemeColor::Rgb((231, 234, 237)),
        ..latte_palette()
    };
    let out = rt.mode_changed(Some("work".into()), crate::mode::Mode::Normal, flat);
    assert!(out.render);
    assert_eq!(rt.theme, pane_colors(), "a sub-threshold palette yields to the sticky pane colors");
    // An 8-bit theme has no RGB for its text pair.
    let _ = rt.mode_changed(Some("work".into()), crate::mode::Mode::Normal, latte_palette());
    let indexed = theme::ThemePalette { text_background: theme::ThemeColor::Indexed(0), ..latte_palette() };
    let _ = rt.mode_changed(Some("work".into()), crate::mode::Mode::Normal, indexed);
    assert_eq!(rt.theme, pane_colors(), "an indexed palette yields to the sticky pane colors");
}

#[test]
fn theme_switch_to_an_unusable_palette_falls_back() {
    // A later ModeUpdate is authoritative: switching to an 8-bit theme drops
    // the old palette rather than keeping it; with no pane colors that leaves
    // the neutral fallback.
    let mut rt = mode_runtime(false);
    let _ = rt.mode_changed(Some("work".into()), crate::mode::Mode::Normal, latte_palette());
    let _ = rt.render(40, 30); // the latte frame is on screen
    let indexed = theme::ThemePalette {
        text_base: theme::ThemeColor::Indexed(7),
        text_background: theme::ThemeColor::Indexed(0),
        ..latte_palette()
    };
    let out = rt.mode_changed(Some("work".into()), crate::mode::Mode::Normal, indexed);
    assert!(out.render);
    assert_eq!(rt.theme, theme::DerivedColors::default());
}

#[test]
fn a_hue_only_theme_change_repaints_with_the_new_hues() {
    // Same session name, same mode, `show_mode` off, same panel colors: only
    // a status hue moves, and that alone must reach the screen.
    let working_sgr = "\x1b[38;2;223;142;29m";
    let mut rt = mode_runtime(false);
    assert!(!rt.render(40, 30).contains(working_sgr), "ANSI-16 hues before the first ModeUpdate");
    let _ = rt.mode_changed(Some("work".into()), crate::mode::Mode::Normal, latte_palette());
    assert!(rt.render(40, 30).contains(working_sgr), "the running glyph takes the theme's working hue");

    let retinted = theme::ThemePalette { error_emphasis_0: theme::ThemeColor::Rgb((1, 2, 3)), ..latte_palette() };
    let out = rt.mode_changed(Some("work".into()), crate::mode::Mode::Normal, retinted);
    assert!(out.render, "a hue-only change repaints");
    assert_eq!(rt.theme, latte(), "the panel colors did not move");
    let frame = rt.render(40, 30);
    assert!(frame.contains("\x1b[38;2;1;2;3m") && !frame.contains(working_sgr), "{frame:?}");

    let repeat = rt.mode_changed(Some("work".into()), crate::mode::Mode::Normal, retinted);
    assert!(!repeat.render, "an identical ModeUpdate costs no repaint");
}

#[test]
fn pane_attention_changed_renders_only_on_a_change() {
    let mut rt = runtime_with_granted_permission();
    rt.tabs_changed(vec![tab(0, "api", true)]);
    let working = crate::attention::PaneAttention {
        status: Status::Running,
        source: crate::attention::Source::Program,
        text: "Thinking".into(),
        app: Some("pi".into()),
        ..Default::default()
    };
    assert!(rt.attention_changed(7, working.clone()).render);
    assert!(!rt.attention_changed(7, working).render);
}

// ---- Mini rail: `sidebar-toggle` and the full/mini pair (ICH-494) ----

fn mini_config() -> config::Config {
    config::Config { mini: true, ..config() }
}

/// A mini rail as `load` leaves it, granted: collapsed, and not settled yet.
fn loaded_mini() -> PluginRuntime {
    PluginRuntime { collapsed: true, hidden: true, ..runtime_with_config(mini_config()) }.granted()
}

/// A full rail's manifest row: its own pane expanded, its ready mini
/// `collapsed` or shown.
fn mini_is(collapsed: bool) -> Pair {
    Pair { sibling: Some(collapsed), ..Pair::default() }
}

/// A named mini's manifest row: its own pane and its full rail, each
/// collapsed or not.
fn mini_row(collapsed: bool, full_collapsed: bool) -> Pair {
    Pair { collapsed, named: true, sibling: Some(full_collapsed), ..Pair::default() }
}

/// A granted mini rail settled beside its expanded full rail: collapsed.
fn granted_mini() -> PluginRuntime {
    let mut rt = loaded_mini();
    rt.pair_changed(mini_row(true, false));
    rt
}

/// A granted full rail that has seen its ready, collapsed mini sibling.
fn full_with_mini() -> PluginRuntime {
    let mut rt = granted_runtime();
    rt.pair_changed(mini_is(true));
    rt
}

impl PluginRuntime {
    fn granted(mut self) -> Self {
        self.permission = PermissionState::Resolved { granted: true };
        self
    }
}

fn collapses(outcome: &Outcome) -> Vec<bool> {
    outcome
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::SetCollapsed(c) => Some(*c),
            _ => None,
        })
        .collect()
}

fn looks(outcome: &Outcome) -> bool {
    outcome.effects.iter().any(|e| matches!(e, Effect::WatchSession { .. }))
}

#[test]
fn the_mini_rail_loads_collapsed_and_the_full_rail_does_not() {
    let mut mini = runtime_with_config(mini_config());
    assert_eq!(collapses(&mini.load(mini_config())), vec![true]);
    let mut full = runtime_with_config(config());
    assert_eq!(collapses(&full.load(config())), Vec::<bool>::new());
}

/// ICH-522: a mini that asked at load, before any grant was cached, waited on
/// a prompt in a collapsed pane nobody could answer, and Zellij held every CLI
/// pipe for it. It asks only on `grant-ready`, which a granted full rail
/// sends, so Zellij answers it from its cache.
#[test]
fn a_mini_asks_for_its_grant_only_on_grant_ready() {
    let mut mini = runtime_with_config(mini_config());
    let load = mini.load(mini_config());
    assert!(!load.effects.contains(&Effect::RequestPermission), "no request at load: {:?}", load.effects);
    assert!(!load.effects.iter().any(|e| matches!(e, Effect::SetTimeout(_))), "no tick while it waits");
    assert_eq!(mini.permission, PermissionState::Unprompted);
    mini.plugin_id = 4;
    assert_eq!(mini.control_pipe("grant-ready").effects, vec![Effect::ArmGrantWait(900)], "it waits its slot");
    assert_eq!(mini.control_pipe("grant-ready"), Outcome::default(), "one wait");
    assert_eq!(
        mini.timer(0.9, 0).effects,
        vec![Effect::RequestPermission, Effect::SetTimeout(Cadence::Fast)],
        "the fire asks, and ticks while it waits for the answer"
    );
    assert!(mini.permission.is_requesting());
    assert_eq!(mini.control_pipe("grant-ready"), Outcome::default(), "it asks once");
    mini.permission_result(true);
    assert_eq!(mini.control_pipe("grant-ready"), Outcome::default(), "a granted mini ignores it");
    let mut full = runtime_with_config(config());
    full.load(config());
    assert_eq!(full.control_pipe("grant-ready"), Outcome::default(), "a full rail asked at load");
}

/// Zellij runs one instance per pane and client, and a new tab, an attach or
/// a `grant-ready` reaches them all in one instant. Twins that asked together
/// raced Zellij's rewrite of `permissions.kdl`: one read it empty and parked at
/// a prompt nobody sees, which froze the pane for every client. Each client
/// asks at its own offset, and no two (plugin slot, client slot) pairs wait
/// within 10 ms of each other.
#[test]
fn the_instances_of_one_pane_ask_for_their_grant_apart() {
    let waits: Vec<u64> = (0..17).flat_map(|p| (0..CLIENT_SLOTS).map(move |c| grant_wait_ms(p, c))).collect();
    for (i, a) in waits.iter().enumerate() {
        for b in &waits[i + 1..] {
            assert!(a.abs_diff(*b) >= 10, "waits of {a} and {b} ms are too close");
        }
    }
    let first_effects = |client_id: u32, verb: &str| {
        let mut mini = runtime_with_config(mini_config());
        mini.client_id = client_id;
        mini.plugin_id = 4;
        mini.load(mini_config());
        mini.control_pipe(verb).effects
    };
    assert_eq!(first_effects(1, "grant-ready"), vec![Effect::ArmGrantWait(937)]);
    assert_eq!(first_effects(2, "grant-ready"), vec![Effect::ArmGrantWait(974)]);
    assert_eq!(first_effects(1, "grant-ready-now"), vec![Effect::ArmGrantWait(37)], "a tab opened at rest");
    assert_eq!(
        first_effects(8, "grant-ready-now"),
        vec![Effect::RequestPermission, Effect::SetTimeout(Cadence::Fast)],
        "client slot 0 asks at once"
    );
}

/// A request that live ticks find unanswered was lost: a prompt freezes the
/// pane for every client, so ticks run again only once another instance's
/// answer has thawed it. Zellij answers a repeat from its cache. The request
/// is asked again after 3, 10 and 30 ticks, then never.
#[test]
fn an_unanswered_request_is_asked_again_on_live_ticks_three_times() {
    let asks = |o: &Outcome| o.effects.iter().filter(|e| **e == Effect::RequestPermission).count();
    let mut rail = runtime_with_config(config());
    rail.load(config());
    let at: Vec<u64> = (1..=60).filter(|&tick| asks(&rail.timer(1.0, tick)) > 0).collect();
    assert_eq!(at, vec![3, 13, 43], "after 3, 10 and 30 ticks, then never");
    assert!(rail.permission.is_requesting());

    let mut granted = runtime_with_config(config());
    granted.load(config());
    granted.permission_result(true);
    assert!((1..=40).all(|tick| asks(&granted.timer(1.0, tick)) == 0), "a granted rail never asks again");
}

/// A granted full rail sends `grant-ready` from its first manifest with
/// another rail in its tab, ready or not: another client's mini instance may
/// have named that pane while this client's still waits.
#[test]
fn a_granted_full_rail_sends_grant_ready_once_when_its_tab_has_a_mini() {
    let signals = |o: &Outcome| o.effects.iter().filter(|e| matches!(e, Effect::BroadcastGrantReady { .. })).count();
    let mut full = granted_runtime();
    assert_eq!(signals(&full.pair_changed(mini_is(true))), 1, "a ready mini");
    assert_eq!(signals(&full.pair_changed(mini_is(true))), 0, "once per instance");
    let mut unready = granted_runtime();
    assert_eq!(signals(&unready.pair_changed(Pair::default())), 1, "a mini that has not named its pane");
    let mut alone = granted_runtime();
    assert_eq!(signals(&alone.pair_changed(Pair { alone: true, ..Pair::default() })), 0, "a layout without the mini");
    let mut asking = runtime_with_config(config());
    asking.load(config());
    assert_eq!(signals(&asking.pair_changed(mini_is(true))), 0, "never before its own grant");
    // Zellij can deliver a manifest before the grant's own event.
    assert_eq!(signals(&asking.permission_result(true)), 1, "the grant sends it");
    assert_eq!(signals(&asking.pair_changed(mini_is(true))), 0, "and only it");
    let mut no_manifest = runtime_with_config(config());
    no_manifest.load(config());
    assert_eq!(signals(&no_manifest.permission_result(true)), 0, "no manifest yet: no mini known");
    let mut alone_first = runtime_with_config(config());
    alone_first.load(config());
    alone_first.pair_changed(Pair { alone: true, ..Pair::default() });
    assert_eq!(signals(&alone_first.permission_result(true)), 0, "a layout without the mini, granted late");
    let mut mini = loaded_mini();
    assert_eq!(signals(&mini.pair_changed(mini_row(true, false))), 0, "a mini never sends it");
}

/// A tab opened in a session at rest needs no wait: every other tab shows its
/// ready mini and this tab's is not ready, so only its mini asks. At startup
/// the other minis are not ready; on attach this tab's is (another client's
/// instance named it).
#[test]
fn only_a_tab_opened_at_rest_tells_its_mini_to_ask_now() {
    let sent = |pair: Pair| {
        let mut full = granted_runtime();
        full.pair_changed(pair).effects.into_iter().find(|e| matches!(e, Effect::BroadcastGrantReady { .. }))
    };
    let at_rest = Pair { peers_ready: true, ..Pair::default() };
    assert_eq!(sent(at_rest), Some(Effect::BroadcastGrantReady { now: true }), "a new tab");
    assert_eq!(sent(Pair::default()), Some(Effect::BroadcastGrantReady { now: false }), "startup");
    let attach = Pair { peers_ready: true, ..mini_is(true) };
    assert_eq!(sent(attach), Some(Effect::BroadcastGrantReady { now: false }), "attach");

    let mut mini = runtime_with_config(mini_config());
    mini.load(mini_config());
    assert_eq!(
        mini.control_pipe("grant-ready-now").effects,
        vec![Effect::RequestPermission, Effect::SetTimeout(Cadence::Fast)],
        "no wait for client slot 0"
    );
    let mut waiting = runtime_with_config(mini_config());
    waiting.load(mini_config());
    waiting.control_pipe("grant-ready");
    assert_eq!(waiting.control_pipe("grant-ready-now"), Outcome::default(), "a waiting mini keeps its slot");
}

/// The `grant-ready` wait is a timer the chain does not count. It is armed
/// only with no chain fire in flight, and nothing arms while it is out, so
/// the next fire is the wait's. Otherwise a chain fire could be taken for it,
/// and the chain would end up with a fire it does not count.
#[test]
fn the_grant_wait_never_shares_a_fire_with_the_timer_chain() {
    let mut waiting = runtime_with_config(mini_config());
    waiting.load(mini_config());
    waiting.control_pipe("grant-ready");
    waiting.look_in = LOOK_TICKS; // anything that would want Fast ticks
    let mut effects = Vec::new();
    waiting.arm_timer_if_needed(0, &mut effects);
    assert_eq!(effects, Vec::new(), "no arm while the wait is out");
    assert_eq!(
        waiting.timer(0.9, 0).effects,
        vec![Effect::RequestPermission, Effect::SetTimeout(Cadence::Fast)],
        "the fire is the wait's, and the chain starts after it"
    );

    let mut busy = runtime_with_config(mini_config());
    busy.load(mini_config());
    busy.look_in = LOOK_TICKS;
    let mut effects = Vec::new();
    busy.arm_timer_if_needed(0, &mut effects);
    assert_eq!(effects, vec![Effect::SetTimeout(Cadence::Fast)], "a chain fire in flight");
    assert_eq!(busy.control_pipe("grant-ready").effects, vec![Effect::RequestPermission], "it asks at once");
}

/// A mini pane opened again is a new pane, with an instance that never asked:
/// its full rail tells it too. The same pane in a later manifest is not told
/// twice.
#[test]
fn a_mini_pane_opened_again_is_told_the_grant_is_ready() {
    let signals = |o: &Outcome| o.effects.iter().filter(|e| matches!(e, Effect::BroadcastGrantReady { .. })).count();
    let with = |id| Pair { other_rail: Some(id), ..Pair::default() };
    let mut full = granted_runtime();
    assert_eq!(signals(&full.pair_changed(with(5))), 1);
    assert_eq!(signals(&full.pair_changed(with(5))), 0, "the same mini");
    assert_eq!(signals(&full.pair_changed(Pair { alone: true, ..Pair::default() })), 0, "the mini closed");
    assert_eq!(signals(&full.pair_changed(with(9))), 1, "a mini opened again");
}

/// The minis of one layout wait 0.5 to 2.1 s for client slot 0, each in its
/// own 100 ms slot: plugin ids step by a fixed amount per tab, and 17 is prime.
#[test]
fn the_grant_wait_gives_each_of_17_tabs_its_own_slot() {
    for step in [1, 2, 3, 4, 6, 8] {
        let waits: std::collections::BTreeSet<u64> = (0..17).map(|tab| grant_wait_ms(13 + tab * step, 0)).collect();
        assert_eq!(waits.len(), 17, "plugin ids stepping by {step}");
        assert!(waits.iter().all(|ms| (500..=2100).contains(ms)), "{waits:?}");
    }
}

/// The mini names its pane when it settles, not at its grant: the name is
/// what tells the full rail it is ready.
#[test]
fn a_mini_settles_from_its_first_manifest_and_names_its_pane() {
    let mut fresh = loaded_mini();
    assert!(!fresh.permission_result(true).effects.contains(&Effect::NameMiniPane), "no manifest yet");
    let settled = fresh.pair_changed(Pair { collapsed: true, sibling: Some(false), ..Pair::default() });
    assert_eq!(settled.effects, vec![Effect::NameMiniPane], "full rail shown: the mini stays down");
    assert_eq!(fresh.pair_changed(mini_row(true, false)), Outcome::default(), "it settles once");

    // Another client's mini instance, in a session that shows its minis: the
    // row can be older than the collapse `load` asked for, so it expands anyway.
    let mut attached = loaded_mini();
    let settled = attached.pair_changed(mini_row(false, true));
    assert_eq!(settled.effects, vec![Effect::SetCollapsed(false)]);
    assert_eq!(collapses(&attached.control_pipe("sidebar-toggle")), vec![true], "shown, so a toggle collapses it");
}

#[test]
fn a_mini_opened_while_the_session_shows_its_minis_comes_up_and_its_full_rail_follows() {
    let mut mini = loaded_mini();
    let settled =
        mini.pair_changed(Pair { collapsed: true, sibling: Some(false), peer_mini_shown: true, ..Pair::default() });
    assert_eq!(settled.effects, vec![Effect::SetCollapsed(false), Effect::NameMiniPane]);
    let mut full = granted_runtime();
    assert_eq!(collapses(&full.pair_changed(mini_is(false))), vec![true]);

    // A pane already named was settled by another instance: its pair decides.
    let mut named = loaded_mini();
    let settled = named.pair_changed(Pair { peer_mini_shown: true, ..mini_row(true, false) });
    assert_eq!(settled, Outcome::default());
}

#[test]
fn sidebar_toggle_flips_both_rails_of_a_pair_in_opposite_directions() {
    let (mut mini, mut full) = (granted_mini(), full_with_mini());
    let (m, f) = (mini.control_pipe("sidebar-toggle"), full.control_pipe("sidebar-toggle"));
    assert_eq!((collapses(&m), collapses(&f)), (vec![false], vec![true]));
    assert!(!f.render, "a collapsing rail paints nothing");
    assert!(!m.render, "an expanded rail paints once shown, not before");
    assert!(mini.tabs_changed(vec![tab(0, "a", true)]).render, "the manifest that shows it repaints");
    let (m, f) = (mini.control_pipe("sidebar-toggle"), full.control_pipe("sidebar-toggle"));
    assert_eq!((collapses(&m), collapses(&f)), (vec![true], vec![false]));
}

/// Another client's instance may have moved the pane: the manifest says where
/// it is, and the toggle flips from there.
#[test]
fn a_toggle_flips_from_the_state_the_manifest_showed() {
    let mut full = full_with_mini();
    assert_eq!(collapses(&full.pair_changed(Pair { collapsed: true, ..mini_is(false) })), Vec::<bool>::new());
    assert_eq!(collapses(&full.control_pipe("sidebar-toggle")), vec![false]);
    let mut mini = granted_mini();
    assert_eq!(collapses(&mini.pair_changed(mini_row(false, true))), Vec::<bool>::new());
    assert_eq!(collapses(&mini.control_pipe("sidebar-toggle")), vec![true]);
}

#[test]
fn sidebar_toggle_is_inert_until_granted() {
    let mut mini = PluginRuntime { collapsed: true, ..runtime_with_config(mini_config()) };
    assert_eq!(mini.control_pipe("sidebar-toggle"), Outcome::default());
    assert_eq!(runtime_with_config(config()).control_pipe("sidebar-toggle"), Outcome::default());
}

fn tab_read_must_not_run() -> Option<usize> {
    panic!("sidebar-toggle must not read the client's tab")
}

/// Collapse is pane-level, so every tab's pair flips, visible or not, and
/// no `get_focused_pane_info` read is spent on it.
#[test]
fn sidebar_toggle_acts_on_hidden_rails_without_a_tab_read() {
    let mut full = full_with_mini();
    full.client_tab = Some(tab_read_must_not_run);
    full.visibility_changed(false);
    assert_eq!(collapses(&full.control_pipe("sidebar-toggle")), vec![true]);
}

#[test]
fn a_keybind_toggle_needs_no_input_on_this_client() {
    let mut mini = granted_mini();
    assert_eq!(collapses(&mini.keybind_control_pipe("sidebar-toggle", 10_000)), vec![false]);
}

/// The mini coming up collapses the full rail and the full rail going away
/// brings the mini up; the way back is a toggle's alone, so the collapse a
/// new mini instance does at `load` never pulls a tab out of mini mode.
#[test]
fn each_rail_follows_the_other_into_mini_mode_only() {
    let mut full = granted_runtime();
    let first = full.pair_changed(mini_is(true));
    assert_eq!(collapses(&first), Vec::<bool>::new(), "mini collapsed: the full rail stays");
    assert!(first.render, "the header's toggle cell appears");
    assert_eq!(collapses(&full.pair_changed(mini_is(false))), vec![true], "the mini came up");
    assert_eq!(full.pair_changed(Pair { collapsed: true, ..mini_is(false) }), Outcome::default(), "edge-triggered");
    let down = full.pair_changed(Pair { collapsed: true, ..mini_is(true) });
    assert_eq!(collapses(&down), Vec::<bool>::new(), "the mini went down: the full rail stays collapsed");

    let mut mini = granted_mini();
    assert_eq!(collapses(&mini.pair_changed(mini_row(true, true))), vec![false], "the full rail went away");
    assert_eq!(mini.pair_changed(mini_row(false, true)), Outcome::default(), "edge-triggered");
    let back = mini.pair_changed(mini_row(false, false));
    assert_eq!(collapses(&back), Vec::<bool>::new(), "the full rail came back: the mini stays up");
}

/// A tab is never left with no rail: a mini that leaves, or was never ready,
/// gives the full rail back.
#[test]
fn a_collapsed_full_rail_with_no_ready_mini_expands() {
    let mut full = full_with_mini();
    full.control_pipe("sidebar-toggle");
    assert_eq!(collapses(&full.pair_changed(Pair { collapsed: true, ..Pair::default() })), vec![false]);
    let mut attached = granted_runtime();
    assert_eq!(
        collapses(&attached.pair_changed(Pair { collapsed: true, alone: true, ..Pair::default() })),
        vec![false]
    );
}

/// The toggle's two `SetCollapsed` land in either order, so a manifest can
/// still show the other rail where it was: it must not flip this one back.
#[test]
fn a_stale_manifest_after_a_toggle_does_not_undo_it() {
    let mut full = full_with_mini();
    full.control_pipe("sidebar-toggle"); // into mini mode
    assert_eq!(full.pair_changed(mini_is(true)), Outcome::default());
    assert_eq!(collapses(&full.pair_changed(Pair { collapsed: true, ..mini_is(false) })), Vec::<bool>::new());
    full.control_pipe("sidebar-toggle"); // and out: the mini is still up in this one
    assert_eq!(full.pair_changed(mini_is(false)), Outcome::default());

    let mut mini = granted_mini();
    mini.control_pipe("sidebar-toggle");
    mini.pair_changed(mini_row(false, true));
    mini.control_pipe("sidebar-toggle"); // out of mini mode: the full rail is still down in this one
    assert_eq!(mini.pair_changed(mini_row(true, true)), Outcome::default());
}

/// ICH-776: a client that attaches in mini mode collapses every mini blind at
/// `load`, and may leave before its instances settle. A mini that chose to be
/// shown brings its pane back up, each time a late instance collapses it.
#[test]
fn a_shown_mini_comes_back_up_when_another_clients_load_collapses_it() {
    let mut toggled = granted_mini();
    toggled.control_pipe("sidebar-toggle"); // into mini mode
    toggled.pair_changed(mini_row(false, true));
    let mut attached = loaded_mini();
    attached.pair_changed(mini_row(false, true)); // settled shown
    for mut mini in [toggled, attached] {
        assert_eq!(collapses(&mini.pair_changed(mini_row(true, true))), vec![false]);
        mini.pair_changed(mini_row(false, true));
        assert_eq!(collapses(&mini.pair_changed(mini_row(true, true))), vec![false], "a later instance");
        assert_eq!(collapses(&mini.control_pipe("sidebar-toggle")), vec![true], "shown, so a toggle collapses it");
    }

    // Its full rail stays down through the blind collapse and the repair.
    let mut full = full_with_mini();
    full.control_pipe("sidebar-toggle"); // into mini mode
    full.pair_changed(Pair { collapsed: true, ..mini_is(false) });
    assert_eq!(collapses(&full.pair_changed(Pair { collapsed: true, ..mini_is(true) })), Vec::<bool>::new());
    assert_eq!(collapses(&full.pair_changed(Pair { collapsed: true, ..mini_is(false) })), Vec::<bool>::new());
    assert_eq!(collapses(&full.control_pipe("sidebar-toggle")), vec![false]);
}

/// The repair goes by what the mini chose, not by what a manifest showed: on
/// the way out of mini mode a manifest older than its own collapse shows it
/// up, and the next one, with both rails down before the full rail lands, is
/// its own collapse. In full mode a blind collapse finds the mini down already.
#[test]
fn a_mini_does_not_take_its_own_collapse_for_another_clients() {
    let mut mini = granted_mini();
    mini.control_pipe("sidebar-toggle"); // into mini mode
    mini.pair_changed(mini_row(false, true));
    mini.control_pipe("sidebar-toggle"); // and out
    mini.pair_changed(mini_row(false, true)); // another tab's rail landed first
    assert_eq!(mini.pair_changed(mini_row(true, true)), Outcome::default());

    let mut full_mode = granted_mini();
    assert_eq!(full_mode.pair_changed(mini_row(true, false)), Outcome::default());
}

/// No manifest reaches a rail whose tab is in the background, so at its
/// grant it asks for the session's, once.
#[test]
fn a_rail_granted_before_any_manifest_looks_at_the_session() {
    for config in [config(), mini_config()] {
        let mut background = runtime_with_config(config.clone());
        assert!(looks(&background.permission_result(true)));
        let mut on_screen = runtime_with_config(config.clone());
        on_screen.own_plugin_tab_changed(Some(0));
        assert!(!looks(&on_screen.permission_result(true)), "its manifests come by themselves");
        assert!(!looks(&runtime_with_config(config).permission_result(false)));
    }
}

/// The glue stops listening at the first `SessionUpdate`; one that still
/// comes is older than what the rail did since, and nothing would correct it.
#[test]
fn a_session_manifest_is_taken_once() {
    let mut full = runtime_with_config(config());
    full.permission_result(true);
    assert_eq!(collapses(&full.session_pair_changed(mini_is(false))), vec![true], "the one it asked for");
    assert_eq!(full.session_pair_changed(mini_is(true)), Outcome::default());
    assert_eq!(collapses(&full.control_pipe("sidebar-toggle")), vec![false], "still collapsed, as it left itself");

    let mut never_asked = granted_runtime();
    assert_eq!(never_asked.session_pair_changed(mini_is(false)), Outcome::default());
}

/// A manifest asked for before a toggle shows the session as it was.
#[test]
fn a_toggle_drops_the_session_manifest_already_asked_for() {
    let mut full = runtime_with_config(config());
    full.permission_result(true); // looks
    full.pair_changed(mini_is(true)); // its tab came on screen first
    assert_eq!(collapses(&full.control_pipe("sidebar-toggle")), vec![true]);
    assert_eq!(full.session_pair_changed(mini_is(true)), Outcome::default());
    assert_eq!(collapses(&full.control_pipe("sidebar-toggle")), vec![false]);
}

/// A full rail that knows no ready mini cannot tell which way a toggle went:
/// another client's instance may have collapsed its pane already. It looks
/// two ticks later, when the mini shows where the toggle left the tab.
#[test]
fn a_toggle_on_a_full_rail_without_its_mini_looks_two_ticks_later() {
    let toggled = || {
        let mut full = granted_runtime();
        let toggle = full.control_pipe("sidebar-toggle");
        assert_eq!(toggle.effects, vec![Effect::SetTimeout(Cadence::Fast)], "no flip, a tick armed");
        assert!(!looks(&full.timer_fast()), "one tick: the toggle may still be landing");
        let second = full.timer_fast();
        assert_eq!(second.effects, vec![Effect::WatchSession { selectable: true }]);
        assert_eq!(full.timer_chain.armed(), None, "nothing left to tick for");
        full
    };
    assert_eq!(collapses(&toggled().session_pair_changed(mini_is(false))), vec![true], "the mini came up");
    assert_eq!(collapses(&toggled().session_pair_changed(mini_is(true))), Vec::<bool>::new(), "the mini is down");
    assert_eq!(
        toggled().session_pair_changed(Pair::default()),
        Outcome { render: false, effects: vec![Effect::BroadcastGrantReady { now: false }] },
        "no ready mini: nothing moves, and the first manifest tells the minis the grant is cached"
    );
    // Its pane was collapsed by another client's instance, which knew the mini.
    let mut second_client = toggled();
    let row = second_client.session_pair_changed(Pair { collapsed: true, ..mini_is(false) });
    assert_eq!(collapses(&row), Vec::<bool>::new(), "already where the toggle left it");
}

#[test]
fn each_toggle_restarts_the_wait_for_the_look() {
    let mut full = granted_runtime();
    full.control_pipe("sidebar-toggle");
    assert!(!looks(&full.timer_fast()));
    full.control_pipe("sidebar-toggle");
    assert!(!looks(&full.timer_fast()), "one tick after the second toggle");
    assert!(looks(&full.timer_fast()));
    assert!(!looks(&full.timer_fast()), "one look per wait");
}

/// A layout without the mini: nothing to look for, and never a lost rail.
#[test]
fn a_full_rail_alone_in_its_tab_ignores_the_toggle() {
    let mut full = granted_runtime();
    full.pair_changed(Pair { alone: true, ..Pair::default() });
    assert_eq!(full.control_pipe("sidebar-toggle"), Outcome::default());
    assert!(!looks(&full.timer_fast()) && !looks(&full.timer_fast()));
}

/// A mini that has seen no manifest does not know where its pair stands: it
/// flips nothing, and settles from a manifest newer than the toggle.
#[test]
fn an_unsettled_mini_does_not_flip_on_a_toggle() {
    let mut mini = runtime_with_config(mini_config());
    mini.load(mini_config());
    assert!(looks(&mini.permission_result(true)));
    assert_eq!(collapses(&mini.control_pipe("sidebar-toggle")), Vec::<bool>::new());
    assert_eq!(mini.session_pair_changed(mini_row(false, true)), Outcome::default(), "asked for before the toggle");
    mini.timer_fast();
    assert!(looks(&mini.timer_fast()));
    assert_eq!(mini.session_pair_changed(mini_row(true, true)).effects, vec![Effect::SetCollapsed(false)]);
}

#[test]
fn a_collapsed_rail_paints_nothing() {
    let mut mini = granted_mini();
    assert!(!mini.tabs_changed(vec![tab(0, "a", true)]).render);
    let mut full = granted_runtime();
    assert!(full.tabs_changed(vec![tab(0, "a", true)]).render);
}

#[test]
fn a_click_on_the_toggle_cell_broadcasts_and_collapses_nothing_locally() {
    let mut full = full_with_mini();
    full.tabs_changed(vec![tab(0, "a", true)]);
    full.render(20, 32);
    assert_eq!(full.mouse_click(0, 30).effects, vec![Effect::BroadcastSidebarToggle]);
    assert_eq!(full.mouse_click(0, 31).effects, Vec::new(), "the border column is inert");

    let mut mini = granted_mini();
    mini.control_pipe("sidebar-toggle");
    mini.tabs_changed(vec![tab(0, "a", true)]);
    mini.render(20, 5);
    assert_eq!(mini.mouse_click(0, 1).effects, vec![Effect::BroadcastSidebarToggle]);
    assert_eq!(mini.mouse_click(1, 0).effects, vec![Effect::SwitchTab { position: 0 }]);
}

/// The column of `│` cells a rendered face draws, one entry per pane row.
fn border_column(ansi: &str, rows: usize, cols: usize, col: u16) -> Vec<String> {
    let screen = crate::render::test_util::screen(ansi, cols as u16);
    (0..rows as u16).map(|r| screen.cell(r, col).map(|c| c.contents()).unwrap_or_default()).collect()
}

#[test]
fn the_border_runs_the_full_height_of_every_face() {
    let edge = |rows| vec!["│".to_string(); rows];
    let mut full = full_with_mini();
    full.tabs_changed(vec![tab(0, "a", true), tab(1, "b", false)]);
    for density in ["cards", "compact"] {
        full.config_pipe(&format!(r#"{{"density":"{density}"}}"#));
        let ansi = full.render(20, 32);
        assert_eq!(border_column(&ansi, 20, 32, 31), edge(20), "{density}");
        assert_eq!(full.last_rendered.line_count(), 20, "{density}: targets in lockstep with the rows");
    }

    let mut onboarding = granted_runtime();
    let ansi = onboarding.render(12, 32);
    assert_eq!(border_column(&ansi, 12, 32, 31), edge(12));
    assert_eq!(onboarding.last_rendered.line_count(), 12);

    let mut blocked = runtime_with_config(config::Config::default());
    let ansi = blocked.render(12, 32);
    assert_eq!(border_column(&ansi, 12, 32, 31), edge(12));

    let mut mini = granted_mini();
    mini.control_pipe("sidebar-toggle");
    mini.tabs_changed(vec![tab(0, "a", true)]);
    let ansi = mini.render(10, 5);
    assert_eq!(border_column(&ansi, 10, 5, 4), edge(10));
}

#[test]
fn a_left_border_shifts_the_face_and_its_hotspots_one_column() {
    let mut full = full_with_mini();
    full.tabs_changed(vec![tab(0, "a", true)]);
    full.config_pipe(r#"{"border":"left"}"#);
    let ansi = full.render(20, 32);
    assert_eq!(border_column(&ansi, 20, 32, 0), vec!["│".to_string(); 20]);
    assert_eq!(full.mouse_click(0, 31).effects, vec![Effect::BroadcastSidebarToggle]);
    assert_eq!(full.mouse_click(0, 0).effects, Vec::new(), "the border column is inert");
}

#[test]
fn border_none_gives_the_face_every_column() {
    let mut full = full_with_mini();
    full.tabs_changed(vec![tab(0, "a", true)]);
    full.config_pipe(r#"{"border":"none"}"#);
    let ansi = full.render(20, 32);
    assert!(!border_column(&ansi, 20, 32, 31).iter().all(|c| c == "│"));
    assert_eq!(full.mouse_click(0, 31).effects, vec![Effect::BroadcastSidebarToggle]);
}

#[test]
fn the_border_never_overflows_a_narrow_pane() {
    // Twelve tabs in 8 rows fold into a `+NN` line, the mini's widest.
    for cols in 1..=5 {
        let mut mini = granted_mini();
        mini.control_pipe("sidebar-toggle");
        mini.tabs_changed((0..12).map(|i| tab(i, "t", i == 0)).collect());
        let ansi = mini.render(8, cols);
        let widest = ansi.split('\n').map(crate::render::visible_width).max().unwrap_or(0);
        let edge = border_column(&ansi, 8, cols, cols as u16 - 1);
        if cols >= 4 {
            assert_eq!(widest, cols, "cols {cols}: every line ends on the border");
            assert_eq!(edge, vec!["│".to_string(); 8], "cols {cols}");
        } else {
            assert!(!edge.contains(&"│".to_string()), "cols {cols}: too narrow for a border");
        }
    }
}

/// A tab whose attention verbs both rails would answer: tab 0 is this rail's,
/// tab 1 needs the user.
fn with_attention_tab(rt: &mut PluginRuntime) {
    rt.tabs_changed(vec![tab(0, "a", true), tab(1, "b", false)]);
    rt.radar.set_tab_panes_for_position(1, vec![pane(11)]);
    set_status(&mut rt.radar, 11, Status::Pending, "working", 1);
}

/// Zellij never sends a collapsed pane `Visible(false)`, and manifests reach
/// it in its tab: if it answered attention verbs, a tab's collapsed rail
/// would step again once the first `SwitchTab` lands there.
#[test]
fn a_collapsed_rail_never_answers_attention_verbs() {
    let mut mini = granted_mini();
    with_attention_tab(&mut mini);
    assert_eq!(mini.control(Verb::AttentionNext), Outcome::default());
    let mut full = full_with_mini();
    with_attention_tab(&mut full);
    full.control_pipe("sidebar-toggle");
    assert_eq!(full.control(Verb::AttentionNext), Outcome::default());
}

/// A rail expanded by a toggle while its tab is off screen gets no
/// `Visible` event: it stays hidden (no verbs, no paint) until a manifest or
/// `Visible(true)` shows it.
#[test]
fn a_rail_expanded_off_screen_stays_hidden_until_shown() {
    let mut full = full_with_mini();
    full.control_pipe("sidebar-toggle"); // collapse
    let expand = full.control_pipe("sidebar-toggle");
    assert_eq!(collapses(&expand), vec![false]);
    assert!(!expand.render);
    with_attention_tab(&mut full);
    assert_eq!(full.control(Verb::AttentionNext).effects, vec![Effect::SwitchTab { position: 1 }]);

    // The same for a rail another client's instance collapsed: the manifest
    // is all this one knows of it.
    let mut other = full_with_mini();
    with_attention_tab(&mut other);
    other.pair_changed(Pair { collapsed: true, ..mini_is(false) });
    assert_eq!(collapses(&other.control_pipe("sidebar-toggle")), vec![false]);
    assert_eq!(other.control(Verb::AttentionNext), Outcome::default());
}
