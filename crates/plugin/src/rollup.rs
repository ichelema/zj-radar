//! Tab Roll-Up: the per-pane → per-tab aggregation seam.
//!
//! Severity order `error > pending > running > done > idle`, with `done/total`
//! and `pending` counts and a highest-severity detail line. This is the domain
//! operation named "Tab Roll-Up" in `CONTEXT.md`: a deep, pure module that
//! turns a tab's panes plus a per-pane observation lookup into the `TabDisplay`
//! the rail renders. It owns the whole render-input vocabulary — `TabDisplay`,
//! `PaneDisplay`, `PrimaryDetail`, `ProgressCounts`, `ExitOutcome`, plus the
//! rail-row types `TabRow`/`LedgerLine` and the topology record
//! `TerminalPane` — so the arrows run one way: `radar_state` builds these,
//! `render` consumes them, and neither imports the other.
//!
//! Where a pane's observation comes from lives in the caller's `resolve`
//! closure — `roll_up` never learns about the source.

use crate::kind::Kind;
use crate::observation::{ObservationOrigin, TrackedObservation};
use crate::status::Status;
use crate::task::BgTasks;

/// One terminal pane of a tab's topology — the input record `roll_up`
/// aggregates and `RadarState` stores per tab.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TerminalPane {
    pub id: u32,
    pub title: String,
    /// Zellij's `PaneInfo::is_focused`: focused *in its layer* (tiled or
    /// floating), so a tab can hold two — resolve with [`effective_focus`].
    pub focused_in_tab: bool,
    /// A floating (not tiled) pane.
    pub floating: bool,
}

/// The one pane of a tab the user is actually in. Zellij reports focus per
/// layer, so a tab with a floating pane can report a focused tiled pane AND a
/// focused floating one; the floating layer holds the user's focus only while
/// it is shown (`TabInfo::are_floating_panes_visible`). A shown layer with no
/// focused floating *terminal* (a floating plugin, say) falls back to the
/// tiled focus.
pub(crate) fn effective_focus(panes: &[TerminalPane], floating_visible: bool) -> Option<u32> {
    let focused_in = |floating: bool| panes.iter().find(|p| p.focused_in_tab && p.floating == floating).map(|p| p.id);
    floating_visible.then(|| focused_in(true)).flatten().or_else(|| focused_in(false))
}

/// The end-result of a finished *command* pane, shown as a tag after the
/// activity (`cargo build exit 1`; `Ok` renders no tag — the line-1 status
/// glyph is the one done signal). Built in `rollup::roll_up`; agents never
/// carry one. Kept structured (not baked into
/// `msg`) so the renderer can reserve its width — the outcome survives
/// truncation while the command absorbs the squeeze — and color it
/// independently of the (dim) command text. The display methods
/// (`full`/`minimal`/`role`) live in `render`, since they encode glyphs and a
/// width-driven form; the enum here is pure semantics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExitOutcome {
    /// Exit 0 / returned to the shell with no failure evidence.
    Ok,
    /// Nonzero exit; `Some(code)` when known, `None` for a signal/no-code exit.
    Failed(Option<i32>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PrimaryDetail {
    pub msg: String,
    pub since_tick: u64,
    pub status: Status,
    pub kind: Kind,
    /// End-result tag for a finished command pane (None for agents/active).
    pub outcome: Option<ExitOutcome>,
    /// Wall-clock stamp of the waiting-on-you edge (Pending only) — the
    /// renderer turns it into the `· 12m` wait tag against its own
    /// `now_epoch_s`, so no epoch threads through the roll-up itself.
    pub pending_epoch_s: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PaneDisplay {
    Tracked {
        pane_id: u32,
        kind: Kind,
        origin: ObservationOrigin,
        status: Status,
        msg: String,
        since_tick: u64,
        outcome: Option<ExitOutcome>,
        /// Waiting-on-you stamp (Pending only) — see `PrimaryDetail`.
        pending_epoch_s: Option<u64>,
        /// Background tasks the agent started (`task.rs`, from OSC 7501 child records), rendered as
        /// `┊` sub-lines under the pane line.
        tasks: BgTasks,
    },
    Untracked {
        pane_id: u32,
        title: String,
    },
}

/// The label of a pane line with no status text: the pane title, or
/// `terminal` for a blank one. Local cards and peer trees share it.
pub(crate) fn title_label(title: &str) -> &str {
    if title.trim().is_empty() {
        "terminal"
    } else {
        title
    }
}

impl PaneDisplay {
    pub(crate) fn untracked(pane_id: u32, title: &str) -> Self {
        Self::Untracked { pane_id, title: title_label(title).to_string() }
    }

    /// Tracked only (an observation-backed row) — test vocabulary; production
    /// code branches on `status()` instead.
    #[cfg(test)]
    pub(crate) fn is_tracked(&self) -> bool {
        matches!(self, Self::Tracked { .. })
    }

    pub(crate) fn pane_id(&self) -> u32 {
        match self {
            Self::Tracked { pane_id, .. } | Self::Untracked { pane_id, .. } => *pane_id,
        }
    }

    pub(crate) fn status(&self) -> Option<Status> {
        match self {
            Self::Tracked { status, .. } => Some(*status),
            Self::Untracked { .. } => None,
        }
    }

    pub(crate) fn render_status(&self) -> Status {
        self.status().unwrap_or(Status::Idle)
    }

    pub(crate) fn kind(&self) -> Kind {
        match self {
            Self::Tracked { kind, .. } => *kind,
            Self::Untracked { .. } => Kind::Other,
        }
    }

    pub(crate) fn msg(&self) -> &str {
        match self {
            Self::Tracked { msg, .. } => msg,
            Self::Untracked { title, .. } => title,
        }
    }

    /// The tick this pane's status last changed (`None` for an untracked
    /// pane, which has no observation to date it from). Feeds `spin_glyph`'s
    /// long-runner easing in `render.rs`.
    pub(crate) fn since_tick(&self) -> Option<u64> {
        match self {
            Self::Tracked { since_tick, .. } => Some(*since_tick),
            Self::Untracked { .. } => None,
        }
    }

    pub(crate) fn outcome(&self) -> Option<ExitOutcome> {
        match self {
            Self::Tracked { outcome, .. } => *outcome,
            Self::Untracked { .. } => None,
        }
    }

    /// Waiting-on-you stamp (Pending only) — feeds `render::wait_tag`.
    pub(crate) fn pending_epoch_s(&self) -> Option<u64> {
        match self {
            Self::Tracked { pending_epoch_s, .. } => *pending_epoch_s,
            Self::Untracked { .. } => None,
        }
    }

    /// Background tasks (empty for untracked panes) — feeds
    /// `render`'s task sub-lines.
    pub(crate) fn tasks(&self) -> Option<&BgTasks> {
        match self {
            Self::Tracked { tasks, .. } if !tasks.is_empty() => Some(tasks),
            _ => None,
        }
    }

    /// A Program-origin pane waiting on the user: it earns the `✓` hotspot
    /// (the gesture marks it seen in Zellij, which then stops reporting it Pending).
    pub(crate) fn is_program_pending(&self) -> bool {
        matches!(self, Self::Tracked { status: Status::Pending, origin: ObservationOrigin::Program, .. })
    }

    pub(crate) fn is_status_origin(&self) -> bool {
        matches!(self, Self::Tracked { origin: ObservationOrigin::Program, .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TabDisplay {
    pub status: Status,
    pub progress: ProgressCounts,
    pub detail: Option<PrimaryDetail>,
    pub panes: Vec<PaneDisplay>,
    /// Any pane in this tab holds tick-driven motion —
    /// [`TrackedObservation::animating`], the same canonical term both stores'
    /// cadence predicates use, so the steady exclusion can never half-apply
    /// between cadence and paint. Render reads this for the header sweep
    /// instead of re-deriving it from `detail` (which would lean on the
    /// job-over-steady tie-break for correctness).
    pub animating: bool,
    /// Any pane in this tab is a *connected* remote session
    /// (`kind.is_remote() && status == Status::Running`) — not merely "was
    /// remote". Independent of the severity roll-up on purpose: a tab with a
    /// spinning agent and a live ssh session must show both, and the severity
    /// winner (`detail`) can only be one of them. Drives the tab's right-aligned
    /// `⇄` marker.
    pub remote: bool,
    /// The tab's focused terminal pane ([`effective_focus`]). `roll_up` knows
    /// only panes, not the tab's floating-layer visibility, so it leaves this
    /// `None` and `RadarState::tab_display_for` fills it. Render-only: the active tab's
    /// multi-pane roster paints this pane's line on the brighter surface so
    /// you can see which pane you're in. It never feeds status, counts, or
    /// severity — focus doesn't drive rail state (`CONTEXT.md`).
    pub focused_pane: Option<u32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ProgressCounts {
    pub done: usize,
    pub total: usize,
    pub pending: usize,
}

/// Most pane lines a tab renders before folding the remainder into a single
/// `+N more` line — the ⟦D6⟧ cap (rail-reference.md: high on purpose, so the
/// common case never folds). `roll_up` picks which panes draw and keeps the
/// titles of the folded ones out of the rows, so their retitles repaint nothing.
pub(crate) const MAX_PANE_LINES: usize = 6;

/// Roll a tab's panes up into a single `TabDisplay`.
///
/// `resolve` maps a pane id to its resolved observation, if any; this function
/// only sees "is there an observation for this pane?".
///
/// A pane with no observation — or one that has never been active — renders as an
/// untracked pane, labelled by its title, and does not count toward
/// `done/total`. `pending` is counted whenever an observation reports
/// `Pending`, active or not.
///
/// Past `MAX_PANE_LINES`, the panes with a live status draw first, then the
/// rest fill the cap, each group in position order; `panes` lists the drawn
/// ones first (in position order), then the folded ones.
pub(crate) fn roll_up<'a>(
    panes: &[TerminalPane],
    resolve: impl Fn(u32) -> Option<&'a TrackedObservation>,
) -> TabDisplay {
    let mut best: Option<PrimaryDetail> = None;
    let mut done = 0usize;
    let mut total = 0usize;
    let mut pending = 0usize;
    let mut animating = false;
    let mut remote = false;
    let mut pane_displays = Vec::with_capacity(panes.len());

    let live: Vec<bool> =
        panes.iter().map(|p| resolve(p.id).is_some_and(|s| s.ever_active && s.status != Status::Idle)).collect();
    let mut shown = vec![false; panes.len()];
    let mut room = MAX_PANE_LINES;
    for want_live in [true, false] {
        for (i, _) in live.iter().enumerate().filter(|&(_, &l)| l == want_live) {
            if room > 0 {
                shown[i] = true;
                room -= 1;
            }
        }
    }

    for (i, pane) in panes.iter().enumerate() {
        // A folded pane never draws, so its title stays out of the rows.
        let title = if shown[i] { pane.title.as_str() } else { "" };
        let Some(s) = resolve(pane.id) else {
            pane_displays.push(PaneDisplay::untracked(pane.id, title));
            continue;
        };

        if s.ever_active {
            total += 1;
            if s.status == Status::Done {
                done += 1;
            }
            // Counted with `total`/`done`, not outside the gate: a pane excluded
            // from `total` (never ever_active, e.g. a snapshot-loaded row) must
            // not inflate `pending`, or progress reads inconsistent (pending > total).
            if s.status == Status::Pending {
                pending += 1;
            }
            pane_displays.push(PaneDisplay::Tracked {
                pane_id: pane.id,
                kind: s.kind,
                origin: s.origin,
                status: s.status,
                msg: s.msg.clone(),
                since_tick: s.last_change_tick,
                outcome: pane_outcome(s),
                pending_epoch_s: s.pending_epoch_s,
                tasks: s.tasks.clone(),
            });
        } else {
            pane_displays.push(PaneDisplay::untracked(pane.id, title));
        }
        animating = animating || s.animating();
        remote = remote || (s.kind.is_remote() && s.status == Status::Running);
        // Most-urgent active pane wins; on equal severity a bounded *job*
        // outranks a *steady* row (a spinning build summarizes the tab better
        // than a dev server or an ssh session that is merely up —
        // `docs/activity-model.md` §3); remaining ties break by most-recent
        // change. `Status: Ord` ranks severity, so this is a single
        // lexicographic `(status, job, tick)` compare — `>=` keeps the last
        // pane on a full tie.
        if s.status.is_active() {
            let key = (s.status, !s.kind.is_steady(), s.last_change_tick);
            let wins = best.as_ref().is_none_or(|d| key >= (d.status, !d.kind.is_steady(), d.since_tick));
            if wins {
                best = Some(PrimaryDetail {
                    msg: s.msg.clone(),
                    since_tick: s.last_change_tick,
                    status: s.status,
                    kind: s.kind,
                    outcome: pane_outcome(s),
                    pending_epoch_s: s.pending_epoch_s,
                });
            }
        }
    }

    // An idle agent line with nothing to say borrows its pane's title, as the
    // peer tree does (`PeerSession::summary`). A folded line never draws, so
    // the title stays out of the rows there. The observation keeps its empty
    // msg, so the ledger never records the title.
    for ((display, pane), _) in pane_displays.iter_mut().zip(panes).zip(&shown).filter(|(_, &s)| s) {
        if let PaneDisplay::Tracked { origin: ObservationOrigin::Program, status: Status::Idle, msg, .. } = display {
            if msg.is_empty() {
                *msg = title_label(&pane.title).to_string();
            }
        }
    }

    // The drawn panes first, so the renderer's first `MAX_PANE_LINES` are them.
    let (drawn, folded): (Vec<_>, Vec<_>) = pane_displays.into_iter().zip(shown).partition(|&(_, s)| s);
    let pane_displays = drawn.into_iter().chain(folded).map(|(display, _)| display).collect();

    TabDisplay {
        status: best.as_ref().map_or(Status::Idle, |d| d.status),
        progress: ProgressCounts { done, total, pending },
        detail: best,
        panes: pane_displays,
        animating,
        remote,
        focused_pane: None,
    }
}

/// Derive the end-result outcome tag for a pane, scoped to *command-origin*
/// panes — agents (OSC 7501) keep their msg with no tag. Done → `Ok`
/// (no tag; the line-1 status glyph is the one done signal); Error →
/// `Failed(exit_code)` (`exit N`, or `✗` when the code is unknown). Returns
/// `None` for active/idle panes and all agents.
fn pane_outcome(s: &TrackedObservation) -> Option<ExitOutcome> {
    if s.origin != ObservationOrigin::Command {
        return None;
    }
    match s.status {
        Status::Done => Some(ExitOutcome::Ok),
        Status::Error => Some(ExitOutcome::Failed(s.exit_code)),
        _ => None,
    }
}

/// One rail row as the renderer consumes it: the tab's identity bits plus its
/// rolled-up [`TabDisplay`]. Built by `RadarState::rows`; `render_rail` never
/// reaches past it into state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TabRow {
    pub number: u32,
    pub name: String,
    pub active: bool,
    pub has_bell: bool,
    /// True while this tab is inside its ping window after a pane flipped
    /// from not-Pending to Pending (`RadarState::flash_until`; the window's
    /// length is `radar_state::FLASH_TICKS`) — the one-shot "ping" that
    /// outranks the active tint in `card_tint` in the renderer.
    pub flash: bool,
    pub display: TabDisplay,
}

impl TabRow {
    /// The 0-based tab position Zellij's switch/jump APIs speak — `number`
    /// is the rail's 1-based display ordinal. The one home for that
    /// conversion (`target_for_row`'s click targets, `own_counts`'s
    /// `attention_tab_position`), so the two consumers can never disagree
    /// off-by-one.
    pub(crate) fn tab_position(&self) -> usize {
        self.number.saturating_sub(1) as usize
    }
}

/// A ledger entry, resolved for rendering: the live tab position (or `None`
/// once that tab is gone, making the row click-inert) looked up fresh on every
/// call, rather than cached — the ledger itself only ever remembers the
/// `TabId` it happened in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LedgerLine {
    pub at_epoch_s: u64,
    pub error: bool,
    pub tab_name: String,
    pub label: String,
    pub tab_position: Option<usize>,
}

#[cfg(test)]
mod tests;
