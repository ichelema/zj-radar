use super::*;
use std::collections::HashMap;

fn pane(id: u32, title: &str) -> TerminalPane {
    TerminalPane { floating: false, id, title: title.to_string(), focused_in_tab: false }
}

fn obs(origin: ObservationOrigin, status: Status, tick: u64) -> TrackedObservation {
    TrackedObservation {
        origin,
        status,
        msg: "msg".into(),
        kind: if origin == ObservationOrigin::Command { Kind::Command } else { Kind::Build },
        last_change_tick: tick,
        ever_active: true,
        exit_code: None,
        completed_epoch_s: None,
        pending_epoch_s: None,
        tasks: Default::default(),
    }
}

fn command_obs(status: Status, exit_code: Option<i32>) -> TrackedObservation {
    let mut o = obs(ObservationOrigin::Command, status, 1);
    o.exit_code = exit_code;
    o
}

/// Build a resolver from a fixed map — the test-side seam, no RadarState.
fn resolver<'a>(map: &'a HashMap<u32, TrackedObservation>) -> impl Fn(u32) -> Option<&'a TrackedObservation> {
    move |id| map.get(&id)
}

#[test]
fn empty_panes_roll_up_to_idle() {
    let display = roll_up(&[], |_id| None);
    assert_eq!(display.status, Status::Idle);
    assert_eq!(display.progress, ProgressCounts::default());
    assert!(display.detail.is_none());
    assert!(display.panes.is_empty());
}

#[test]
fn roll_up_is_focus_blind() {
    // Focus is render-only and resolved by the caller (it needs the tab's
    // floating-layer visibility): focusing a pane changes nothing roll_up makes.
    let mut map = HashMap::new();
    map.insert(1, obs(ObservationOrigin::Program, Status::Running, 1));
    map.insert(2, obs(ObservationOrigin::Program, Status::Running, 2));
    let unfocused = [pane(1, "a"), pane(2, "b")];
    let focused = [pane(1, "a"), TerminalPane { focused_in_tab: true, ..pane(2, "b") }];
    assert_eq!(roll_up(&focused, resolver(&map)), roll_up(&unfocused, resolver(&map)));
}

#[test]
fn effective_focus_resolves_zellijs_per_layer_focus() {
    let tiled = TerminalPane { focused_in_tab: true, ..pane(1, "tiled") };
    let floating = TerminalPane { focused_in_tab: true, floating: true, ..pane(2, "float") };
    let both = [tiled.clone(), floating.clone()];
    // Two panes report focus (one per layer): the shown floating layer wins…
    assert_eq!(effective_focus(&both, true), Some(2));
    // …a hidden one never does, even though its pane still says focused.
    assert_eq!(effective_focus(&both, false), Some(1));
    // Shown floating layer with no focused floating terminal: tiled focus.
    assert_eq!(effective_focus(&[tiled, TerminalPane { floating: true, ..pane(3, "f") }], true), Some(1));
    assert_eq!(effective_focus(&[pane(1, "a")], true), None);
}

#[test]
fn untracked_panes_are_shown_but_not_counted() {
    let mut map = HashMap::new();
    map.insert(1, obs(ObservationOrigin::Program, Status::Running, 1));
    let panes = [pane(1, "codex"), pane(2, "shell")];

    let display = roll_up(&panes, resolver(&map));

    assert_eq!(display.status, Status::Running);
    assert_eq!(display.progress.total, 1, "only the tracked pane counts");
    assert_eq!(display.panes.len(), 2, "untracked pane is still displayed");
    assert_eq!(display.panes[0].pane_id(), 1);
    assert_eq!(display.panes[1].pane_id(), 2);
    assert!(!display.panes[1].is_tracked());
}

#[test]
fn severity_precedence_picks_highest_active() {
    let mut map = HashMap::new();
    map.insert(1, obs(ObservationOrigin::Command, Status::Done, 1));
    map.insert(2, obs(ObservationOrigin::Command, Status::Error, 1));
    let panes = [pane(1, "a"), pane(2, "b")];

    let display = roll_up(&panes, resolver(&map));

    assert_eq!(display.status, Status::Error, "error outranks done");
    let detail = display.detail.expect("an active pane sets the detail");
    assert_eq!(detail.status, Status::Error);
    assert_eq!(detail.outcome, Some(ExitOutcome::Failed(None)));
}

#[test]
fn tie_break_prefers_later_change_tick_over_position() {
    // Higher-tick pane comes FIRST; positional logic would pick the second.
    let mut map = HashMap::new();
    map.insert(1, obs(ObservationOrigin::Program, Status::Running, 9));
    map.insert(2, obs(ObservationOrigin::Program, Status::Running, 5));
    let panes = [pane(1, "a"), pane(2, "b")];

    let display = roll_up(&panes, resolver(&map));

    assert_eq!(display.status, Status::Running);
    assert_eq!(
        display.detail.expect("detail set").since_tick,
        9,
        "the most-recently-changed pane wins the tie, not the last in order"
    );
}

#[test]
fn counts_done_total_and_pending() {
    let mut map = HashMap::new();
    map.insert(1, obs(ObservationOrigin::Command, Status::Done, 1));
    map.insert(2, obs(ObservationOrigin::Command, Status::Running, 1));
    map.insert(3, obs(ObservationOrigin::Program, Status::Pending, 1));
    let panes = [pane(1, "a"), pane(2, "b"), pane(3, "c")];

    let display = roll_up(&panes, resolver(&map));

    assert_eq!(display.progress.total, 3);
    assert_eq!(display.progress.done, 1);
    assert_eq!(display.progress.pending, 1);
}

#[test]
fn pending_is_only_counted_for_tracked_panes() {
    // A pane rendered as untracked (never ever_active — reachable via a
    // snapshot/legacy load that stores ever_active verbatim) must not inflate the
    // `pending` count while being excluded from `total`. `pending` counts the
    // same set as `total`/`done`, never more, so progress stays internally
    // consistent (pending <= total).
    let mut map = HashMap::new();
    let mut stale = obs(ObservationOrigin::Program, Status::Pending, 1);
    stale.ever_active = false;
    map.insert(1, stale);
    let panes = [pane(1, "shell")];

    let display = roll_up(&panes, resolver(&map));

    assert_eq!(display.progress.total, 0, "an un-tracked pane is not in total");
    assert_eq!(display.progress.pending, 0, "pending must not count a pane excluded from total");
    assert!(!display.panes[0].is_tracked());
}

#[test]
fn pane_outcome_maps_finished_commands_only() {
    assert_eq!(pane_outcome(&command_obs(Status::Done, Some(0))), Some(ExitOutcome::Ok));
    assert_eq!(pane_outcome(&command_obs(Status::Error, Some(2))), Some(ExitOutcome::Failed(Some(2))));
    assert_eq!(pane_outcome(&command_obs(Status::Error, None)), Some(ExitOutcome::Failed(None)));
    // Active commands get no tag.
    assert_eq!(pane_outcome(&command_obs(Status::Running, None)), None);
    // Agents (status pipe) never get a tag, even when Done.
    let mut agent = command_obs(Status::Done, Some(0));
    agent.origin = ObservationOrigin::Program;
    assert_eq!(pane_outcome(&agent), None);
}

#[test]
fn tracked_pane_display_carries_last_change_tick_as_since_tick() {
    let panes = [pane(1, "shell")];
    let ob = obs(ObservationOrigin::Program, Status::Running, 42);
    let display = roll_up(&panes, |id| (id == 1).then_some(&ob));
    match &display.panes[0] {
        PaneDisplay::Tracked { since_tick, .. } => assert_eq!(*since_tick, 42),
        other => panic!("expected tracked pane, got {other:?}"),
    }
}

// ── Property tests ────────────────────────────────────────────────────────
//
// `roll_up` is a pure fold over a tab's panes. These properties pin the
// contracts the per-scenario tests only sample: count bounds, the 1:1 pane
// mapping, status == max-active, and order-independence of the aggregate.
use proptest::prelude::*;

/// One pane's optional observation: `None` = untracked. Tuple fields are
/// (origin, status, ever_active, last_change_tick, exit_code).
type Spec = Option<(ObservationOrigin, Status, bool, u64, Option<i32>)>;

fn arb_status() -> impl Strategy<Value = Status> {
    prop_oneof![
        Just(Status::Idle),
        Just(Status::Done),
        Just(Status::Running),
        Just(Status::Pending),
        Just(Status::Error),
    ]
}

fn pane_specs() -> impl Strategy<Value = Vec<Spec>> {
    let spec = proptest::option::of((
        prop_oneof![Just(ObservationOrigin::Program), Just(ObservationOrigin::Command)],
        arb_status(),
        any::<bool>(),
        0u64..50,
        proptest::option::of(any::<i32>()),
    ));
    proptest::collection::vec(spec, 0..8)
}

/// Build the (panes, resolver-map) pair from specs. Pane ids are 1-based and
/// distinct (a tab never has two panes with the same id).
fn build(specs: &[Spec]) -> (Vec<TerminalPane>, HashMap<u32, TrackedObservation>) {
    let mut panes = Vec::new();
    let mut map = HashMap::new();
    for (i, spec) in specs.iter().enumerate() {
        let id = i as u32 + 1;
        panes.push(pane(id, "t"));
        if let &Some((origin, status, ever_active, tick, exit_code)) = spec {
            map.insert(
                id,
                TrackedObservation {
                    origin,
                    status,
                    msg: "m".into(),
                    kind: if origin == ObservationOrigin::Command { Kind::Command } else { Kind::Build },
                    last_change_tick: tick,
                    ever_active,
                    exit_code,
                    completed_epoch_s: None,
                    pending_epoch_s: None,
                    tasks: Default::default(),
                },
            );
        }
    }
    (panes, map)
}

/// Deterministic Fisher–Yates shuffle (xorshift PRNG seeded by `seed`) — no
/// `rand`, fully reproducible for proptest shrinking.
fn shuffled<T: Clone>(items: &[T], mut seed: u64) -> Vec<T> {
    seed |= 1; // avoid the zero fixed-point
    let mut v = items.to_vec();
    for i in (1..v.len()).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let j = (seed % (i as u64 + 1)) as usize;
        v.swap(i, j);
    }
    v
}

proptest! {
    /// Invariants that hold for ANY tab shape.
    #[test]
    fn roll_up_invariants(specs in pane_specs()) {
        let (panes, map) = build(&specs);
        let d = roll_up(&panes, |id| map.get(&id));

        // Every input pane appears exactly once: the drawn ones (the first
        // `MAX_PANE_LINES`) then the folded ones, each group in input order,
        // and no live pane folds while an idle one draws.
        prop_assert_eq!(d.panes.len(), panes.len());
        let pos = |id: u32| panes.iter().position(|p| p.id == id).unwrap();
        let live = |id: u32| map.get(&id).is_some_and(|o| o.ever_active && o.status != Status::Idle);
        let (drawn, folded) = d.panes.split_at(panes.len().min(MAX_PANE_LINES));
        for group in [drawn, folded] {
            let order: Vec<usize> = group.iter().map(|p| pos(p.pane_id())).collect();
            prop_assert!(order.windows(2).all(|w| w[0] < w[1]), "group out of input order: {:?}", order);
        }
        let mut ids: Vec<u32> = d.panes.iter().map(PaneDisplay::pane_id).collect();
        ids.sort_unstable();
        let mut want: Vec<u32> = panes.iter().map(|p| p.id).collect();
        want.sort_unstable();
        prop_assert_eq!(ids, want);
        if folded.iter().any(|p| live(p.pane_id())) {
            prop_assert!(drawn.iter().all(|p| live(p.pane_id())), "an idle pane drew over a live one");
        }

        // Count bounds: done ≤ total ≤ #panes, pending ≤ #panes.
        prop_assert!(d.progress.done <= d.progress.total);
        prop_assert!(d.progress.total <= panes.len());
        prop_assert!(d.progress.pending <= panes.len());

        // The tab status mirrors the detail (Idle when no active pane).
        prop_assert_eq!(
            d.status,
            d.detail.as_ref().map_or(Status::Idle, |x| x.status)
        );

        // Status == the max active observation status (Status: Ord = severity).
        let expected_status = panes
            .iter()
            .filter_map(|p| map.get(&p.id))
            .map(|o| o.status)
            .filter(|s| s.is_active())
            .max()
            .unwrap_or(Status::Idle);
        prop_assert_eq!(d.status, expected_status);
        // A detail exists iff some pane is active.
        prop_assert_eq!(d.detail.is_some(), d.status.is_active());

        // total/done count exactly the ever_active (and Done) panes.
        let total = panes.iter().filter_map(|p| map.get(&p.id)).filter(|o| o.ever_active).count();
        let done = panes.iter().filter_map(|p| map.get(&p.id))
            .filter(|o| o.ever_active && o.status == Status::Done).count();
        let pending = panes.iter().filter_map(|p| map.get(&p.id))
            .filter(|o| o.ever_active && o.status == Status::Pending).count();
        prop_assert_eq!(d.progress.total, total);
        prop_assert_eq!(d.progress.done, done);
        prop_assert_eq!(d.progress.pending, pending);
    }

    /// Reordering a tab's panes never changes the aggregate status, the
    /// progress counts, or the detail's status — only the tie-break identity
    /// of `detail` may move, and only on an exact (status, tick) tie.
    #[test]
    fn roll_up_aggregate_is_order_independent(specs in pane_specs(), seed in any::<u64>()) {
        let (panes, map) = build(&specs);
        let d1 = roll_up(&panes, |id| map.get(&id));
        let d2 = roll_up(&shuffled(&panes, seed), |id| map.get(&id));

        prop_assert_eq!(d1.status, d2.status);
        prop_assert_eq!(d1.progress, d2.progress);
        prop_assert_eq!(
            d1.detail.as_ref().map(|x| x.status),
            d2.detail.as_ref().map(|x| x.status)
        );
    }
}

#[test]
fn animating_tracks_running_jobs_not_services_and_sits_outside_the_ever_active_gate() {
    // A running *job* is the animated set (the spinner) — the header sweep
    // arms; a running *service* holds the steady mark and must not
    // (docs/activity-model.md §3, TrackedObservation::animating).
    let panes = [pane(1, "p")];
    let mut map = HashMap::new();
    map.insert(1, obs(ObservationOrigin::Command, Status::Running, 1)); // Kind::Command — a job
    assert!(roll_up(&panes, resolver(&map)).animating, "a running job animates");
    map.insert(1, TrackedObservation { kind: Kind::Server, ..obs(ObservationOrigin::Command, Status::Running, 1) });
    assert!(!roll_up(&panes, resolver(&map)).animating, "a running service holds the steady mark — no sweep");

    // `animating` accrues OUTSIDE roll_up's ever_active gate — deliberate: a
    // snapshot-loaded Running row with ever_active=false renders untracked
    // (no spinner line, no counts) yet still arms the header sweep, because
    // the sweep must mirror the stores' cadence predicates
    // (TrackedObservation::animating has no ever_active gate) or cadence and
    // paint could disagree about whether anything is in motion. Pinned so a
    // refactor that moves the `animating` accrual inside the gate fails here.
    let mut stale = obs(ObservationOrigin::Program, Status::Running, 1);
    stale.ever_active = false;
    map.insert(1, stale);
    let display = roll_up(&panes, resolver(&map));
    assert_eq!(display.progress.total, 0, "not counted");
    assert!(!display.panes[0].is_tracked(), "renders untracked — no spinner row of its own");
    assert!(display.animating, "yet the sweep arms — `animating` sits outside the ever_active gate");
}

#[test]
fn primary_detail_tie_break_prefers_a_job_over_a_service() {
    // On equal severity a bounded job outranks a service — a spinning build
    // summarizes the tab better than a dev server that is merely up
    // (docs/activity-model.md §3). The service has the LATER tick, so this
    // pins the middle key of (status, job, tick): drop it and the recency
    // tie-break hands the header to the server's steady mark.
    let mut map = HashMap::new();
    let build = obs(ObservationOrigin::Command, Status::Running, 1);
    let server = TrackedObservation { kind: Kind::Server, ..obs(ObservationOrigin::Command, Status::Running, 9) };
    map.insert(1, build);
    map.insert(2, server);
    let panes = [pane(1, "build"), pane(2, "dev")];
    let display = roll_up(&panes, resolver(&map));
    assert_eq!(display.detail.unwrap().kind, Kind::Command);
    // Severity still wins over the job preference: a Pending service beats a
    // Running job outright.
    map.get_mut(&2).unwrap().status = Status::Pending;
    let display = roll_up(&panes, resolver(&map));
    assert_eq!(display.detail.unwrap().kind, Kind::Server);
}

#[test]
fn primary_detail_tie_break_prefers_a_job_over_a_remote_session() {
    // Same tie-break, remote flavor: a spinning build outranks a connected
    // ssh session for the tab's primary detail (docs/activity-model.md §3).
    let mut map = HashMap::new();
    let build = obs(ObservationOrigin::Command, Status::Running, 1);
    let remote = TrackedObservation { kind: Kind::Remote, ..obs(ObservationOrigin::Command, Status::Running, 9) };
    map.insert(1, build);
    map.insert(2, remote);
    let panes = [pane(1, "build"), pane(2, "ssh")];
    let display = roll_up(&panes, resolver(&map));
    assert_eq!(display.detail.unwrap().kind, Kind::Command);
}

#[test]
fn remote_field_set_only_while_a_remote_pane_is_running() {
    // `TabDisplay.remote` is a *connected* fact, independent of the severity
    // roll-up: a spinning job can win the primary detail while the remote
    // marker still shows a live ssh session in the same tab.
    let mut map = HashMap::new();
    let job = obs(ObservationOrigin::Command, Status::Running, 1);
    let remote = TrackedObservation { kind: Kind::Remote, ..obs(ObservationOrigin::Command, Status::Running, 2) };
    map.insert(1, job);
    map.insert(2, remote);
    let panes = [pane(1, "build"), pane(2, "ssh")];
    let display = roll_up(&panes, resolver(&map));
    assert!(display.remote, "a connected remote pane sets the tab-level fact");
    assert_eq!(display.detail.unwrap().kind, Kind::Command, "severity winner is unaffected");

    // Not merely "was remote": a Done remote session clears it.
    map.get_mut(&2).unwrap().status = Status::Done;
    let display = roll_up(&panes, resolver(&map));
    assert!(!display.remote, "a disconnected session clears the tab marker");
}

/// A tracked agent observation resting at `status` with no text of its own.
fn silent_agent(status: Status) -> TrackedObservation {
    TrackedObservation { msg: String::new(), ..obs(ObservationOrigin::Program, status, 1) }
}

#[test]
fn a_silent_idle_agent_in_a_roster_borrows_its_pane_title() {
    let mut map = HashMap::new();
    map.insert(1, silent_agent(Status::Idle));
    map.insert(2, obs(ObservationOrigin::Program, Status::Idle, 1));
    map.insert(3, silent_agent(Status::Idle));
    map.insert(4, TrackedObservation { msg: String::new(), ..command_obs(Status::Idle, None) });
    map.insert(5, silent_agent(Status::Running));
    let panes = [pane(1, "Claude Code"), pane(2, "titled"), pane(3, ""), pane(4, "zsh"), pane(5, "✳ busy")];

    let display = roll_up(&panes, resolver(&map));
    let msgs: Vec<&str> = display.panes.iter().map(PaneDisplay::msg).collect();

    assert_eq!(
        msgs,
        ["Claude Code", "msg", "terminal", "", ""],
        "title for a silent idle agent; its own text wins; an empty title reads `terminal`, \
         as an untracked pane's does; commands and non-idle rows keep their text"
    );
    assert_eq!(map[&1].msg, "", "the observation (the ledger's source) never takes the title");
}

#[test]
fn a_lone_idle_pane_is_labelled_by_its_title() {
    // Every pane has a line now (ICH-657), a lone one included: a silent idle
    // agent and a shell with no observation both show their pane title.
    let mut map = HashMap::new();
    map.insert(1, silent_agent(Status::Idle));
    let agent = roll_up(&[pane(1, "Claude Code")], resolver(&map));
    assert_eq!(agent.panes[0].msg(), "Claude Code");
    let shell = roll_up(&[pane(2, "/Dati/AI/Claude/Trinity")], resolver(&map));
    assert_eq!(shell.panes, [PaneDisplay::untracked(2, "/Dati/AI/Claude/Trinity")]);
    assert_eq!(shell.panes[0].kind(), Kind::Other);
}

#[test]
fn past_the_cap_a_live_pane_draws_before_the_idle_ones() {
    // Six idle shells, then an agent waiting on the user: the renderer draws
    // the first `MAX_PANE_LINES` panes, so the waiting one must be among them.
    let mut map = HashMap::new();
    let last = MAX_PANE_LINES as u32;
    map.insert(last, obs(ObservationOrigin::Program, Status::Pending, 1));
    let panes: Vec<TerminalPane> = (0..=last).map(|id| pane(id, "zsh")).collect();
    let display = roll_up(&panes, resolver(&map));
    let order: Vec<u32> = display.panes.iter().map(PaneDisplay::pane_id).collect();
    let mut expected: Vec<u32> = (0..last - 1).collect();
    expected.extend([last, last - 1]);
    assert_eq!(order, expected, "drawn panes first, in position order; the last idle shell folds");
    assert_eq!(display.panes[MAX_PANE_LINES].msg(), "terminal", "the folded shell keeps no title");
}

#[test]
fn titles_past_the_pane_line_cap_stay_out_of_the_rows() {
    // Panes past `MAX_PANE_LINES` fold into `+N more` and never draw, so a
    // retitle there must not change the rows (it would repaint the rail).
    let mut map = HashMap::new();
    let last = MAX_PANE_LINES as u32;
    map.insert(last, silent_agent(Status::Idle));
    let panes = |title: &str| -> Vec<TerminalPane> {
        (0..=last).map(|id| pane(id, if id + 1 >= last { title } else { "zsh" })).collect()
    };
    let a = roll_up(&panes("✳ a"), resolver(&map));
    assert_eq!(a.panes[MAX_PANE_LINES - 1].msg(), "✳ a", "the last drawn pane shows its title");
    assert_eq!(a.panes[MAX_PANE_LINES].msg(), "", "a silent agent past the cap borrows no title");
    let mut b = roll_up(&panes("✳ b"), resolver(&map));
    b.panes[MAX_PANE_LINES - 1] = a.panes[MAX_PANE_LINES - 1].clone();
    assert_eq!(a, b, "past the cap, a retitle changes nothing");
}
