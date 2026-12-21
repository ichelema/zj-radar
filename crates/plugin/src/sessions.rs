//! Cross-session peer state + the Alt+[/] cycle state machine — pure: no
//! zellij-tile, no filesystem. The runtime feeds this module parsed facts
//! (the peers Zellij reports via `GlobalAttentionUpdate`, this session's own
//! counts) and it derives the ordered badge on demand, mirroring the
//! rows-derived-on-render doctrine (`CONTEXT.md`) rather than caching a
//! badge that could drift from `peers`/`own`.
//!
//! Zellij owns peer liveness: a session it reports is live, one it stops
//! reporting is gone, so there is no staleness grading here.
//!
//! Ordering is a single source of truth shared by `badge()` (what's shown)
//! and `cycle()` (what Alt+[/] steps through): every session, the current
//! one included, by name only, ignoring case.

use std::collections::{BTreeMap, BTreeSet};

use crate::radar_state::Direction;
use crate::status::Status;

pub(crate) const MAX_TABS: usize = 64;
pub(crate) const MAX_PANES_PER_TAB: usize = 16;
pub(crate) const MAX_LABEL_CHARS: usize = 96;
/// Panes kept per previewed tab: the join key; at most `MAX_PANES_PER_TAB`
/// of them draw.
const MAX_PREVIEW_PANES_PER_TAB: usize = 256;
/// How long an unanswered preview request blocks the next one for its peer.
/// Zellij always answers (an error after its 1 s socket timeout), so only a
/// lost event leaves one in flight; the next trigger past this asks again.
const PREVIEW_IN_FLIGHT_MS: u64 = 5_000;
/// How long after a failed answer a push may ask again (ICH-785). A peer
/// still starting fails in milliseconds while pushes from busy sessions come
/// fast, so a push right after the failure would spend the retry too early.
const PREVIEW_RETRY_AFTER_MS: u64 = 2_000;
/// The requests pushes may make after a failed answer, until a good answer,
/// an expand or a reveal gives them back (ICH-785).
const PREVIEW_PUSH_RETRIES: u8 = 2;

/// One tab of a peer as its `SessionPreview` lists it, in Zellij's order: the
/// only source of a tab whose panes `GlobalAttentionUpdate` never reports
/// (Zellij 0.46 sends no item for an idle pane never seen active).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PreviewTab {
    pub name: String,
    /// Terminal panes (plugin panes dropped: items never name them, and the
    /// tree never draws them).
    pub panes: Vec<PreviewPane>,
}

/// One terminal pane of a previewed tab: its id (the join key with the
/// items) and its title, the label of its line when no item names it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PreviewPane {
    pub id: u32,
    pub title: String,
}

impl PreviewTab {
    /// A peer's preview as the tree may hold it: plugin panes dropped, names
    /// and titles sanitized, at most `MAX_TABS` tabs. Each pane comes as
    /// `(id, title, is_plugin)`. The peer is another session, so this is a
    /// trust boundary.
    pub(crate) fn bounded(tabs: impl IntoIterator<Item = (String, Vec<(u32, String, bool)>)>) -> Vec<PreviewTab> {
        tabs.into_iter()
            .take(MAX_TABS)
            .map(|(name, panes)| PreviewTab {
                name: crate::payload::sanitize(&name, MAX_LABEL_CHARS),
                panes: panes
                    .into_iter()
                    .filter(|&(_, _, is_plugin)| !is_plugin)
                    .take(MAX_PREVIEW_PANES_PER_TAB)
                    .map(|(id, title, _)| PreviewPane { id, title: crate::payload::sanitize(&title, MAX_LABEL_CHARS) })
                    .collect(),
            })
            .collect()
    }

    fn has(&self, id: u32) -> bool {
        self.panes.iter().any(|p| p.id == id)
    }
}

/// What asks for peer previews (ICH-649). Nothing else does: no timer, no
/// hidden rail (the runtime checks that), at most one request in flight per peer.
pub(crate) enum PreviewTrigger<'a> {
    /// This peer was just expanded (a `▸` click or a `session-expand`).
    Expand(&'a str),
    /// The rail came back on screen (or first did, or a `config.v1` expanded
    /// peers): every expanded peer.
    Reveal,
    /// A `GlobalAttentionUpdate`: every expanded peer the cache cannot
    /// explain, every peer expanded by default with no cache yet, and every
    /// expanded peer whose last answer failed long enough ago, a few times.
    Push,
    /// A preview answer just landed: the same check as `Push`, for the items
    /// a push brought while it was in flight.
    Recheck,
}

/// One peer's preview state.
#[derive(Default)]
struct PeerPreview {
    /// The last good answer; `None` before it or after a failed one, and the
    /// tree is then the items' alone (ICH-648).
    tabs: Option<Vec<PreviewTab>>,
    /// When the request in flight left, if one is.
    asked_at_ms: Option<u64>,
    /// The incoherences the last answer could not explain: a push showing
    /// only these asks nothing, or a pane the preview misses would ask forever.
    settled: BTreeSet<(u32, String)>,
    /// A push came while the request was in flight: its answer may be older
    /// than those items, so it settles nothing and the next push check asks.
    pushed_in_flight: bool,
    /// When the last answer failed, until a good one. A peer that just
    /// started answers with no tab, or no pane yet, then sends no push of its
    /// own while its shells idle: a later push from any session asks again.
    failed_at_ms: Option<u64>,
    /// The requests pushes made since the last good answer, expand or reveal.
    push_retries: u8,
}

impl PeerPreview {
    /// Whether a push may ask again for this failed preview.
    fn retry_due(&self, now_ms: u64) -> bool {
        self.push_retries < PREVIEW_PUSH_RETRIES
            && self.failed_at_ms.is_some_and(|at| now_ms.saturating_sub(at) >= PREVIEW_RETRY_AFTER_MS)
    }
}

/// The `(pane id, tab name)` of every item the preview does not place in a
/// tab of that name: a pane it does not know, or a tab renamed since.
fn incoherent(items: &[SummaryTab], preview: &[PreviewTab]) -> BTreeSet<(u32, String)> {
    items
        .iter()
        .flat_map(|tab| tab.panes.iter().filter_map(move |pane| Some((pane.pane_id?, tab))))
        .filter(|(id, tab)| !preview.iter().any(|t| t.name == tab.name && t.has(*id)))
        .map(|(id, tab)| (id, tab.name.clone()))
        .collect()
}

/// A peer's tree from its preview and its items: every previewed tab in
/// Zellij's order, `position` its Zellij position, each listing every
/// previewed pane in Zellij's order: the pane's item (state from
/// `GlobalAttentionUpdate`) when there is one, else an idle `Other` line
/// labelled by the pane title. An item lands by pane id, else by a tab name
/// no other previewed tab shares (after the previewed panes); the rest of
/// each item tab (a tab newer than the preview) goes to a tab of its own
/// after the previewed ones. Item tabs are already capped at `MAX_TABS`, so
/// this adds at most as many. Over `MAX_PANES_PER_TAB`, the idle lines only
/// the preview lists give way first, from the last.
fn merge(items: &[SummaryTab], preview: &[PreviewTab]) -> Vec<SummaryTab> {
    let mut tabs: Vec<SummaryTab> = preview
        .iter()
        .enumerate()
        .map(|(position, t)| SummaryTab {
            position: Some(position),
            name: t.name.clone(),
            panes: Vec::new(),
            focus_pane: t.panes.first().map(|p| p.id),
        })
        .collect();
    for tab in items {
        let mut same_name = preview.iter().enumerate().filter(|(_, t)| t.name == tab.name).map(|(i, _)| i);
        let by_name = match (same_name.next(), same_name.next()) {
            (Some(i), None) => Some(i),
            _ => None, // no such tab, or an ambiguous name
        };
        let mut own_tab = None;
        for pane in &tab.panes {
            let by_id = pane.pane_id.and_then(|id| preview.iter().position(|t| t.has(id)));
            let slot = match by_id.or(by_name) {
                Some(i) => {
                    if by_id.is_some() {
                        tabs[i].name.clone_from(&tab.name); // the push is newer than the preview
                    }
                    i
                }
                None => *own_tab.get_or_insert_with(|| {
                    tabs.push(SummaryTab { name: tab.name.clone(), ..SummaryTab::default() });
                    tabs.len() - 1
                }),
            };
            tabs[slot].panes.push(pane.clone());
        }
    }
    for (tab, previewed) in tabs.iter_mut().zip(preview) {
        let mut items = std::mem::take(&mut tab.panes);
        // Items always show; idle rows take what the cap leaves, the first
        // ones first. `badge()` runs per event, so no row is built to be dropped.
        let mut room = MAX_PANES_PER_TAB.saturating_sub(items.len());
        let mut panes = Vec::new();
        for p in &previewed.panes {
            match items.iter().position(|item| item.pane_id == Some(p.id)) {
                Some(i) => panes.push(items.remove(i)),
                None if room > 0 => {
                    room -= 1;
                    panes.push(SummaryPane {
                        pane_id: Some(p.id),
                        kind: crate::kind::Kind::Other.as_source().to_string(),
                        status: Status::Idle.as_wire().to_string(),
                        label: crate::rollup::title_label(&p.title).to_string(),
                        since_s: 0,
                    });
                }
                None => {}
            }
        }
        panes.append(&mut items);
        panes.truncate(MAX_PANES_PER_TAB);
        tab.panes = panes;
    }
    for tab in tabs.iter_mut().skip(preview.len()) {
        tab.panes.truncate(MAX_PANES_PER_TAB);
    }
    tabs
}

/// An idle row with no kind of its own (an item without `app`, or a pane only
/// the preview lists) takes the agent kind its pane last reported (ICH-692):
/// Zellij sends no `app` for an idle pane. The row stays idle, so it counts
/// for nothing and still gives way first under a cut.
fn with_known_kinds(mut tabs: Vec<SummaryTab>, known: Option<&BTreeMap<u32, String>>) -> Vec<SummaryTab> {
    let Some(known) = known.filter(|k| !k.is_empty()) else { return tabs };
    let (idle, other) = (Status::Idle.as_wire(), crate::kind::Kind::Other.as_source());
    for pane in tabs.iter_mut().flat_map(|t| &mut t.panes) {
        if pane.status == idle && pane.kind == other {
            if let Some(kind) = pane.pane_id.and_then(|id| known.get(&id)) {
                pane.kind.clone_from(kind);
            }
        }
    }
    tabs
}

/// The badge's counting rule, for this session's row and every peer: a pane
/// counts unless it is Idle (a muted pane arrives Idle) or a
/// running shell command, which may run for hours (a dev server, a long build).
/// Zellij reports outward by nearly the same rule (`host_program_status`);
/// there a running `zellij run` pane still counts, here it is a command.
pub(crate) fn reported(status: Status, command: bool) -> bool {
    status != Status::Idle && !(command && status == Status::Running)
}

/// One pane's `(running, attention)` in the badge: Running from a program, or
/// waiting on the user (`needs_you()`, a failed command included).
pub(crate) fn counts(status: Status, command: bool) -> (usize, usize) {
    if !reported(status, command) {
        return (0, 0);
    }
    (usize::from(status == Status::Running), usize::from(status.needs_you()))
}

/// A bounded, display-only view of another session's tab tree.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(serde::Deserialize), serde(default))]
pub(crate) struct SummaryTab {
    /// The tab's Zellij position, known only from the peer's preview
    /// (`merge`): items carry no position, so a tab from the items alone, or
    /// one the preview does not list, has `None`.
    pub position: Option<usize>,
    pub name: String,
    pub panes: Vec<SummaryPane>,
    /// A previewed tab's first terminal pane: where a click on a tab with no
    /// listed pane lands, so a tab moved since the preview still lands right.
    pub focus_pane: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(serde::Deserialize), serde(default))]
pub(crate) struct SummaryPane {
    /// Zellij terminal pane id.
    pub pane_id: Option<u32>,
    pub kind: String,
    pub status: String,
    pub label: String,
    /// When a Running pane's work started, in epoch seconds: the peer tree's
    /// spinner eases on it (`render::EASE_AFTER_TICKS`). 0 for any other status.
    pub since_s: u64,
}

/// What the badge knows about one session (own or peer): its name and counts,
/// plus, for peers, a bounded tab tree.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(serde::Deserialize), serde(default))]
pub(crate) struct SessionSummary {
    pub session_name: String,
    pub running: usize,
    pub attention: usize,
    pub attention_tab_position: Option<usize>,
    pub tabs: Vec<SummaryTab>,
    /// A peer pane whose glyph spins: Running, not a shell command, and not
    /// a steady kind (`Kind::is_steady`), the rule of
    /// `TrackedObservation::animating`. Taken over every item, so a folded or
    /// capped tree keeps it; the header heartbeat runs on it. Always false
    /// for the own row: the local rows drive the local heartbeat.
    pub animating: bool,
    /// What each item says about the program in its pane, over every item
    /// like `animating`: `Some(kind)` for a program whose `app` names a kind,
    /// `None` for a shell command or another program (no agent runs there
    /// now); an item with no `app` says nothing. Zellij sends no
    /// `app` for an idle pane, so `Sessions` keeps the last kind per pane
    /// for the idle row (`known_kinds`). Empty for the own row.
    pub pane_kinds: Vec<(u32, Option<String>)>,
}

/// A row in the shared ordering: a [`SessionSummary`] (own or peer) plus whether
/// it's the current session. `own` contributes at most one of these (via
/// `set_own`); every peer in `peers` contributes one. A `SessionSummary` IS the
/// identity (its `session_name`) as well as the counts.
struct OrderedEntry<'a> {
    summary: &'a SessionSummary,
    is_current: bool,
}

/// One row of the cross-session badge, in display order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BadgeEntry {
    pub name: String,
    pub running: usize,
    pub attention: usize,
    pub attention_tab_position: Option<usize>,
    /// The pane to focus on arrival when no tab position is known
    /// ([`attention_pane`]).
    pub attention_pane_id: Option<u32>,
    pub is_current: bool,
    pub selected: bool,
    /// Folded by its `▸`/`▾` button: a peer shows no tree, the current
    /// session no local cards. Always false with `session_tree` off.
    pub collapsed: bool,
    pub tabs: Vec<SummaryTab>,
    /// The summary's [`animating`](SessionSummary::animating), folded or
    /// not. Always false without peer trees (`session_tree` off),
    /// so a peer's spin edge never repaints a rail that does not count it.
    pub animating: bool,
}

/// Where a committed cycle gesture lands — enough for the runtime to switch
/// sessions and then jump straight to the tab that needs attention there.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct CommitTarget {
    pub name: String,
    pub attention_tab_position: Option<usize>,
    pub attention_pane_id: Option<u32>,
}

/// The first pane waiting on the user in a peer's tree — the arrival focus
/// for a peer from `GlobalAttentionUpdate`, which knows pane ids but not tab
/// positions. `None` when a tab position is already known.
fn attention_pane(p: &SessionSummary) -> Option<u32> {
    if p.attention_tab_position.is_some() {
        return None;
    }
    let panes = p.tabs.iter().flat_map(|t| &t.panes);
    panes.filter(|pane| crate::status::Status::from_wire(&pane.status).needs_you()).find_map(|pane| pane.pane_id)
}

/// A pending (not yet committed) cycle selection. `name` identifies the
/// selected session directly rather than its position in the derived order —
/// `update_global`/`set_own` can reorder that list between the
/// `cycle()` tap and the commit `tick()` (e.g. a new session sorting ahead of
/// the selected one), and a positional index would then silently retarget
/// whatever session ended up at the old index. Re-resolved by name against
/// the fresh order on every `cycle()`/`tick()` call instead.
///
/// `taps_since_last_fire` replaces an earlier tick-counter comparison
/// (`now_tick > last_tap_tick`) that had two field-observed bugs: (a) a tap
/// landing just before an already-scheduled fire compared as "idle" and
/// committed instantly, and (b) taps arriving faster than the 1s tick grain
/// all shared one tick number, so the deadline never extended past the
/// FIRST tap in a burst. `cycle()` sets this flag on every tap; `tick()`
/// clears it and skips (no commit) whenever it's set, so a fire only ever
/// commits when its entire covered interval was tap-free — guaranteeing at
/// least one full quiet interval after the LAST tap, at the cost of at most
/// one extra (skipped) fire.
struct SelectionState {
    name: String,
    taps_since_last_fire: bool,
}

#[derive(Default)]
pub(crate) struct Sessions {
    peers: Vec<SessionSummary>,
    own: Option<SessionSummary>,
    selection: Option<SelectionState>,
    /// Mirrors the local `session_tree` option. Off, peer trees are dropped
    /// from the badge — and so from `update_global`'s change compare and the
    /// render key — so a peer's label edges never repaint a rail that
    /// doesn't draw them.
    show_trees: bool,
    /// Mirrors the local `autocompact` option, negated so the default keeps
    /// peers collapsed: set, every session without a fold starts expanded.
    expand_by_default: bool,
    /// Each session's `▸`/`▾` state, by name, once set by a click or a
    /// `session-expand`/`session-collapse` verb; unset, peers start collapsed
    /// (expanded with `autocompact false`) and the current session expanded
    /// (`is_expanded`). Memory only: every rail of the
    /// session converges through the broadcast verb. Each state keeps the
    /// click time it came from, so a late older fold cannot undo a newer one.
    expanded: BTreeMap<String, (bool, u64)>,
    /// Each live peer's `SessionPreview` state, once asked for (ICH-649).
    previews: BTreeMap<String, PeerPreview>,
    /// Each live peer's last agent kind by pane id, from its `pane_kinds`
    /// (ICH-692). Memory only, per rail: a rail loaded after the agent went
    /// idle has none, until the agent reports again. Zellij does not reuse
    /// a pane id within a session, so a closed pane needs no eviction.
    known_kinds: BTreeMap<String, BTreeMap<u32, String>>,
}

impl Sessions {
    /// Replace the peer set with every other session Zellij reports
    /// (`attention::PeerSession::summary`). Returns whether the badge changed.
    /// A peer gone from the report loses its fold and its preview.
    pub(crate) fn update_global(&mut self, mut peers: Vec<SessionSummary>) -> bool {
        let before = self.badge();
        // A pane still Running keeps the start it was first seen with: Zellij
        // moves it on every record update, and the spinner's ease counts from
        // the start of the work, as `NativePane::observation` keeps
        // `last_change_tick` for a local pane.
        let running = Status::Running.as_wire();
        for peer in &mut peers {
            let Some(old) = self.peers.iter().find(|p| p.session_name == peer.session_name) else { continue };
            // One index per peer: a lookup per pane stays cheap at the tree's caps.
            let started: BTreeMap<u32, u64> = old
                .tabs
                .iter()
                .flat_map(|t| &t.panes)
                .filter(|p| p.status == running)
                .filter_map(|p| Some((p.pane_id?, p.since_s)))
                .collect();
            for pane in peer.tabs.iter_mut().flat_map(|t| &mut t.panes).filter(|p| p.status == running) {
                if let Some(&since_s) = pane.pane_id.and_then(|id| started.get(&id)) {
                    pane.since_s = since_s;
                }
            }
        }
        for peer in &mut peers {
            let known = self.known_kinds.entry(peer.session_name.clone()).or_default();
            for (pane_id, kind) in std::mem::take(&mut peer.pane_kinds) {
                match kind {
                    Some(kind) => known.insert(pane_id, kind),
                    None => known.remove(&pane_id),
                };
            }
        }
        self.peers = peers;
        let own = self.own.as_ref().map(|o| o.session_name.as_str());
        let live = |name: &str| own == Some(name) || self.peers.iter().any(|p| p.session_name == name);
        self.expanded.retain(|name, _| live(name));
        self.previews.retain(|name, _| own != Some(name.as_str()) && live(name));
        self.known_kinds.retain(|name, _| own != Some(name.as_str()) && live(name));
        self.badge() != before
    }

    /// The peers to ask Zellij a `SessionPreview` of, for `trigger`, each
    /// marked in flight. Only an expanded live peer with trees on, and none
    /// with a request younger than [`PREVIEW_IN_FLIGHT_MS`]. A push asks only
    /// for a peer with a good preview that its items contradict in a way the
    /// last answer did not already show, for a peer expanded by default
    /// (`autocompact false`) never asked yet, which no click will expand,
    /// or for a peer whose answer failed at least [`PREVIEW_RETRY_AFTER_MS`]
    /// ago, [`PREVIEW_PUSH_RETRIES`] times at most until a good answer, an
    /// expand or a reveal. A recheck never retries a failure: only a push
    /// does.
    pub(crate) fn preview_requests(&mut self, trigger: PreviewTrigger<'_>, now_ms: u64) -> Vec<String> {
        if !self.show_trees {
            return Vec::new();
        }
        if matches!(trigger, PreviewTrigger::Push) {
            for preview in self.previews.values_mut().filter(|p| p.asked_at_ms.is_some()) {
                preview.pushed_in_flight = true;
            }
        }
        let own = self.own.as_ref().map(|o| o.session_name.as_str());
        let names: Vec<String> = self
            .peers
            .iter()
            .filter(|p| own != Some(p.session_name.as_str()))
            .filter(|p| self.is_expanded(&p.session_name, false))
            .filter(|p| match trigger {
                PreviewTrigger::Expand(name) => p.session_name == name,
                PreviewTrigger::Reveal => true,
                PreviewTrigger::Push | PreviewTrigger::Recheck => match self.previews.get(&p.session_name) {
                    Some(cached) => match cached.tabs.as_deref() {
                        Some(tabs) => !incoherent(&p.tabs, tabs).is_subset(&cached.settled),
                        None => matches!(trigger, PreviewTrigger::Push) && cached.retry_due(now_ms),
                    },
                    None => !self.expanded.contains_key(&p.session_name),
                },
            })
            .map(|p| p.session_name.clone())
            .collect();
        names
            .into_iter()
            .filter(|name| {
                let preview = self.previews.entry(name.clone()).or_default();
                // Even when the request in flight answers for it.
                if matches!(trigger, PreviewTrigger::Expand(_) | PreviewTrigger::Reveal) {
                    preview.push_retries = 0;
                }
                if preview.asked_at_ms.is_some_and(|at| now_ms.saturating_sub(at) < PREVIEW_IN_FLIGHT_MS) {
                    return false;
                }
                preview.asked_at_ms = Some(now_ms);
                if matches!(trigger, PreviewTrigger::Push) && preview.failed_at_ms.is_some() {
                    preview.push_retries += 1;
                }
                true
            })
            .collect()
    }

    /// A peer's `SessionPreview` answer at `now_ms`: its tabs, or `None` when
    /// Zellij could not get them (an error or a timeout). No tab, or no
    /// terminal pane in any (a session still starting), fails too. A failure
    /// drops the cache so the tree is the items' alone, and a later push may
    /// ask again (`preview_requests`). An answer for a peer gone since, or
    /// never asked for, is dropped. An answer that a push overtook settles
    /// nothing, so a push check right after it asks once more if the items
    /// still disagree. Returns whether the badge changed.
    pub(crate) fn preview_arrived(&mut self, name: &str, tabs: Option<Vec<PreviewTab>>, now_ms: u64) -> bool {
        let Some(peer) = self.peers.iter().find(|p| p.session_name == name) else {
            return false;
        };
        let Some(overtaken) = self.previews.get(name).map(|p| p.pushed_in_flight) else {
            return false;
        };
        let tabs = tabs.filter(|tabs| tabs.iter().any(|tab| !tab.panes.is_empty()));
        let settled = match tabs.as_deref() {
            Some(tabs) if !overtaken => incoherent(&peer.tabs, tabs),
            _ => BTreeSet::new(),
        };
        let before = self.badge();
        if let Some(preview) = self.previews.get_mut(name) {
            let (failed_at_ms, push_retries) = match tabs {
                Some(_) => (None, 0),
                None => (Some(now_ms), preview.push_retries),
            };
            *preview =
                PeerPreview { tabs, asked_at_ms: None, settled, pushed_in_flight: false, failed_at_ms, push_retries };
        }
        self.badge() != before
    }

    /// Expand or collapse one session's entry (`▸`/`▾`) as of the click at
    /// `at_ms`; a fold older than the one applied last is dropped. Returns
    /// whether the badge changed.
    pub(crate) fn set_expanded(&mut self, name: &str, on: bool, at_ms: u64) -> bool {
        if self.expanded.get(name).is_some_and(|&(_, last)| last > at_ms) {
            return false;
        }
        let before = self.badge();
        self.expanded.insert(name.to_string(), (on, at_ms));
        self.badge() != before
    }

    /// Sync the local `session_tree` option. Returns whether the badge changed.
    pub(crate) fn set_show_trees(&mut self, on: bool) -> bool {
        if self.show_trees == on {
            return false;
        }
        let before = self.badge();
        self.show_trees = on;
        self.badge() != before
    }

    /// Sync the local `autocompact` option. Returns whether the badge changed.
    pub(crate) fn set_autocompact(&mut self, on: bool) -> bool {
        if self.expand_by_default != on {
            return false;
        }
        let before = self.badge();
        self.expand_by_default = !on;
        self.badge() != before
    }

    /// Whether `name`'s entry is expanded: its fold once set, else the
    /// current session and, with `autocompact false`, every peer.
    fn is_expanded(&self, name: &str, is_current: bool) -> bool {
        self.expanded.get(name).map_or(is_current || self.expand_by_default, |&(on, _)| on)
    }

    /// Record this session's own counts (never taken from a peer — the
    /// current session knows its own state directly). The single path for own
    /// counts into the badge — the runtime calls this every time it
    /// re-derives them (`own_counts`), not just on a name change, so the own
    /// row stays live as running/attention move. Receives a counts-only
    /// `SessionSummary` (empty `tabs`): the current session's own tree is never
    /// rendered.
    pub(crate) fn set_own(&mut self, p: SessionSummary) -> bool {
        let before = self.badge();
        self.own = Some(p);
        self.badge() != before
    }

    /// Advance (or start) the cycle selection and arm its tap-since-fire
    /// flag (see `SelectionState`'s doc). Re-derives the shared ordering
    /// fresh each call, so a selection started before an
    /// `update_global`/`set_own` change always steps relative to the
    /// current membership, never a stale snapshot. The pending selection's
    /// *name* is re-resolved against that fresh order (not trusted as a
    /// stale index) before advancing from it.
    pub(crate) fn cycle(&mut self, dir: Direction) -> bool {
        let before = self.badge();
        let order = self.ordered();
        // A previously selected name that no longer appears among the
        // entries (its session closed) is treated the same as "nothing
        // selected" — restart below rather than advance from a position it
        // no longer occupies.
        let current_position =
            self.selection.as_ref().and_then(|sel| order.iter().position(|s| s.summary.session_name == sel.name));
        self.selection = match (current_position, order.len()) {
            (_, 0) => None,
            (None, len) => {
                // Nothing selected yet (or the selection vanished): start at
                // the entry next to the current session in the tap's
                // direction, wrapping (the first or last entry while own is
                // unknown). A lone current session selects nothing.
                let start = match (order.iter().position(|s| s.is_current), dir) {
                    (Some(i), Direction::Next) => (i + 1) % len,
                    (Some(i), Direction::Prev) => (i + len - 1) % len,
                    (None, Direction::Next) => 0,
                    (None, Direction::Prev) => len - 1,
                };
                (!order[start].is_current).then(|| SelectionState {
                    name: order[start].summary.session_name.clone(),
                    taps_since_last_fire: true,
                })
            }
            (Some(index), len) => {
                let next = match dir {
                    Direction::Next => (index + 1) % len,
                    Direction::Prev => (index + len - 1) % len,
                };
                Some(SelectionState { name: order[next].summary.session_name.clone(), taps_since_last_fire: true })
            }
        };
        self.badge() != before
    }

    /// Idle-commit: called on every timer fire while a selection is pending.
    /// A fire whose covered interval saw a tap (`taps_since_last_fire` set —
    /// by `cycle()`, possibly including THIS very fire's own tap) clears the
    /// flag and skips: the deadline resets, and only the NEXT, fully quiet
    /// fire may commit. The selected *name* is re-resolved against a
    /// freshly derived order rather than a remembered index, so a reorder
    /// between the tap and this tick can never retarget a different
    /// session; if the name is no longer live, the selection is dropped and
    /// nothing commits. Landing on the current session is the cancel
    /// gesture (`None`, no effect). Either way a commit (or drop) clears the
    /// pending selection.
    pub(crate) fn tick(&mut self) -> Option<CommitTarget> {
        let sel = self.selection.as_mut()?;
        if sel.taps_since_last_fire {
            sel.taps_since_last_fire = false;
            return None;
        }
        let name = sel.name.clone();
        self.selection = None; // committing, cancelling, or dropping a vanished selection all clear
        let order = self.ordered();
        let entry = order.iter().find(|s| s.summary.session_name == name)?; // vanished session: nothing to commit
        if entry.is_current {
            return None; // cancel gesture
        }
        Some(CommitTarget {
            name: entry.summary.session_name.clone(),
            attention_tab_position: entry.summary.attention_tab_position,
            attention_pane_id: attention_pane(entry.summary),
        })
    }

    /// The ordered badge: every session by name, the current one in its
    /// place (`ordered()`). Derived fresh from `peers`/`own` every
    /// call — never cached — so it can never drift from its inputs.
    pub(crate) fn badge(&self) -> Vec<BadgeEntry> {
        let order = self.ordered();
        let selected_name = self.selection.as_ref().map(|sel| sel.name.as_str());
        order
            .into_iter()
            .map(|s| {
                let name = s.summary.session_name.as_str();
                let collapsed = self.show_trees && !self.is_expanded(name, s.is_current);
                BadgeEntry {
                    name: name.to_string(),
                    running: s.summary.running,
                    attention: s.summary.attention,
                    attention_tab_position: s.summary.attention_tab_position,
                    attention_pane_id: attention_pane(s.summary),
                    is_current: s.is_current,
                    selected: selected_name == Some(name),
                    collapsed,
                    // The current session's own tree never renders (its tabs are
                    // the local cards); peer trees only when shown and expanded,
                    // so a collapsed peer's tree edges never repaint the rail.
                    // A peer with a good preview lists every tab (`merge`).
                    tabs: if s.is_current || !self.show_trees || collapsed {
                        Vec::new()
                    } else {
                        let tabs = match self.previews.get(name).and_then(|p| p.tabs.as_deref()) {
                            Some(preview) => merge(&s.summary.tabs, preview),
                            None => s.summary.tabs.clone(),
                        };
                        with_known_kinds(tabs, self.known_kinds.get(name))
                    },
                    animating: self.show_trees && s.summary.animating,
                }
            })
            .collect()
    }

    /// Whether a cycle selection is pending — the runtime keeps the Fast
    /// timer cadence armed while true, so the idle-commit in `tick()` fires
    /// promptly rather than waiting for the next Slow tick. Only the wasm
    /// runtime reads this in production; pinned by a host test
    /// (`wants_fast_cadence_tracks_pending_selection_through_commit_and_cancel`).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(crate) fn wants_fast_cadence(&self) -> bool {
        self.selection.is_some()
    }

    /// The shared ordering: every session — the current one (`own`, once
    /// known) included — by name only, ignoring case (the exact name breaks
    /// ties, so the order stays total), so switching session or an attention
    /// edge never moves a line. Both `badge()` and `cycle()` go through this so
    /// "what's shown" and "what Alt+[/] steps through" can never disagree.
    fn ordered(&self) -> Vec<OrderedEntry<'_>> {
        let own_name = self.own.as_ref().map(|p| p.session_name.as_str());
        // `own`'s counts come from set_own's direct knowledge — it must
        // always win a name collision, so a peer sharing our own session's
        // name is dropped outright rather than shown as a second line.
        let mut order: Vec<_> = self
            .own
            .iter()
            .map(|summary| OrderedEntry { summary, is_current: true })
            .chain(
                self.peers
                    .iter()
                    .filter(|p| own_name != Some(p.session_name.as_str()))
                    .map(|summary| OrderedEntry { summary, is_current: false }),
            )
            .collect();
        order.sort_by_cached_key(|e| (e.summary.session_name.to_lowercase(), e.summary.session_name.clone()));
        order
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::radar_state::Direction;

    fn peer_with_tree(label: &str) -> SessionSummary {
        let json = serde_json::json!({
            "session_name": "alpha", "running": 1, "attention": 0,
            "tabs": [{"name": "t", "panes": [
                {"pane_id": 3, "kind": "claude", "status": "running", "label": label},
                {"pane_id": 4, "kind": "test", "status": "running", "label": "cargo test"}
            ]}]
        });
        serde_json::from_value(json).unwrap()
    }

    /// ICH-691: Zellij moves a record's start on every update, so a pane
    /// still Running keeps the first one, and a start that moved alone
    /// repaints nothing.
    #[test]
    fn a_peer_pane_still_running_keeps_its_first_start() {
        let peer = |status: &str, since_s| SessionSummary {
            session_name: "alpha".into(),
            tabs: vec![SummaryTab {
                panes: vec![SummaryPane { pane_id: Some(7), status: status.into(), since_s, ..Default::default() }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut s = Sessions::default();
        s.set_show_trees(true);
        s.set_expanded("alpha", true, 1);
        let since = |s: &Sessions| s.badge()[0].tabs[0].panes[0].since_s;

        assert!(s.update_global(vec![peer("running", 100)]));
        assert!(!s.update_global(vec![peer("running", 160)]), "a moved start alone changes no line");
        assert_eq!(since(&s), 100);

        s.update_global(vec![peer("pending", 0)]);
        s.update_global(vec![peer("running", 200)]);
        assert_eq!(since(&s), 200, "a new run starts over");
    }

    /// `alpha` with one tab `t` of `panes`, each `(pane id, kind, status)`.
    fn peer_kinds(panes: &[(u32, &str, &str)], pane_kinds: &[(u32, Option<&str>)]) -> SessionSummary {
        SessionSummary {
            session_name: "alpha".into(),
            tabs: vec![SummaryTab {
                name: "t".into(),
                panes: panes
                    .iter()
                    .map(|&(id, kind, status)| SummaryPane {
                        pane_id: Some(id),
                        kind: kind.into(),
                        status: status.into(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
            pane_kinds: pane_kinds.iter().map(|&(id, kind)| (id, kind.map(Into::into))).collect(),
            ..Default::default()
        }
    }

    /// `alpha` expanded with trees on, current session `work`, no peer yet.
    fn trees_on() -> Sessions {
        let mut s = Sessions::default();
        s.set_show_trees(true);
        s.set_own(own("work"));
        s.set_expanded("alpha", true, 1);
        s
    }

    fn row_kinds(s: &Sessions) -> Vec<(u32, String)> {
        let entry = s.badge().into_iter().find(|e| e.name == "alpha").unwrap();
        entry.tabs.iter().flat_map(|t| &t.panes).map(|p| (p.pane_id.unwrap(), p.kind.clone())).collect()
    }

    /// ICH-692: Zellij sends no `app` for an idle pane, so a peer's idle
    /// agent keeps the kind its pane last reported, on an item and on a row
    /// only the preview lists; an idle shell stays `other`, and nothing counts.
    #[test]
    fn an_idle_peer_agent_keeps_the_kind_its_pane_last_reported() {
        let mut s = trees_on();
        s.update_global(vec![peer_kinds(&[(3, "claude", "running")], &[(3, Some("claude"))])]);
        assert!(
            s.update_global(vec![peer_kinds(&[(3, "other", "idle"), (4, "other", "idle")], &[])]),
            "the agent going idle repaints"
        );
        assert_eq!(row_kinds(&s), [(3, "claude".into()), (4, "other".into())], "an item with no app");

        s.update_global(vec![peer_kinds(&[], &[])]);
        assert_eq!(s.preview_requests(PreviewTrigger::Expand("alpha"), 0), ["alpha"]);
        assert!(s.preview_arrived("alpha", Some(preview(&[("t", &[3, 4])])), 0));
        assert_eq!(row_kinds(&s), [(3, "claude".into()), (4, "other".into())], "a row only the preview lists");
        let alpha = s.badge().into_iter().find(|e| e.name == "alpha").unwrap();
        assert_eq!((alpha.running, alpha.attention), (0, 0), "an idle agent counts for nothing");
    }

    /// ICH-692: a shell command in the pane means the agent left, and a
    /// session gone from the report forgets every pane; neither keeps a mark.
    #[test]
    fn a_shell_command_or_a_gone_session_forgets_the_kind() {
        let mut s = trees_on();
        let at_work = || peer_kinds(&[(3, "claude", "running")], &[(3, Some("claude"))]);
        let idle = || peer_kinds(&[(3, "other", "idle")], &[]);

        s.update_global(vec![at_work()]);
        s.update_global(vec![peer_kinds(&[(3, "command", "running")], &[(3, None)])]);
        s.update_global(vec![idle()]);
        assert_eq!(row_kinds(&s), [(3, "other".into())], "after a shell command");

        s.update_global(vec![at_work()]);
        s.update_global(vec![]);
        s.update_global(vec![idle()]);
        s.set_expanded("alpha", true, 2); // a gone peer loses its fold too
        assert_eq!(row_kinds(&s), [(3, "other".into())], "after the session left the report");
    }

    fn global_peer(name: &str, needs_you_pane: Option<u32>) -> SessionSummary {
        let panes = needs_you_pane
            .map(|id| SummaryPane {
                pane_id: Some(id),
                kind: "claude".into(),
                status: "pending".into(),
                ..Default::default()
            })
            .into_iter()
            .collect();
        SessionSummary {
            session_name: name.into(),
            attention: needs_you_pane.map_or(0, |_| 1),
            tabs: vec![SummaryTab { panes, ..Default::default() }],
            ..Default::default()
        }
    }

    #[test]
    fn reported_drops_idle_panes_and_running_commands() {
        for &st in Status::ALL {
            assert_eq!(reported(st, false), st != Status::Idle, "program {st:?}");
            assert_eq!(reported(st, true), !matches!(st, Status::Idle | Status::Running), "command {st:?}");
        }
        assert_eq!(counts(Status::Running, false), (1, 0));
        assert_eq!(counts(Status::Running, true), (0, 0), "a running command never counts");
        assert_eq!(counts(Status::Error, true), (0, 1), "a failed command waits on the user");
        assert_eq!(counts(Status::Done, false), (0, 0));
    }

    #[test]
    fn global_peers_focus_the_waiting_pane() {
        let mut s = Sessions::default();
        s.set_own(own("work"));
        assert!(s.update_global(vec![global_peer("alpha", Some(42))]));
        let badge = s.badge();
        let names: Vec<&str> = badge.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, vec!["alpha", "work"]);
        assert_eq!(badge[0].attention_pane_id, Some(42));
        s.cycle(Direction::Next);
        s.tick();
        let t = s.tick().unwrap();
        assert_eq!((t.name.as_str(), t.attention_tab_position, t.attention_pane_id), ("alpha", None, Some(42)));
    }

    #[test]
    fn a_known_tab_position_wins_over_the_attention_pane() {
        let mut p = global_peer("alpha", Some(42));
        p.attention_tab_position = Some(1);
        assert_eq!(attention_pane(&p), None);
        assert_eq!(attention_pane(&global_peer("beta", None)), None);
    }

    #[test]
    fn peer_tree_edges_do_not_change_the_badge_with_trees_off() {
        let mut s = Sessions::default();
        s.update_global(vec![peer_with_tree("one")]);
        assert!(!s.update_global(vec![peer_with_tree("two")]), "a label edge in a tree nobody shows must not repaint");
        assert!(s.badge().iter().all(|e| e.tabs.is_empty()));
    }

    #[test]
    fn expanded_peer_trees_keep_every_summary_pane() {
        let mut s = Sessions::default();
        s.update_global(vec![peer_with_tree("one")]);
        assert!(s.set_show_trees(true), "turning trees on changes the badge");
        assert!(s.set_expanded("alpha", true, 1), "expanding a peer shows its tree");
        let entry = s.badge().into_iter().find(|e| e.name == "alpha").unwrap();
        let kinds: Vec<&str> = entry.tabs[0].panes.iter().map(|p| p.kind.as_str()).collect();
        assert_eq!(kinds, ["claude", "test"], "the badge drops nothing from the summary's tree");
        assert!(s.update_global(vec![peer_with_tree("two")]), "an expanded tree's label edges repaint");
    }

    #[test]
    fn peers_start_collapsed_and_the_current_session_expanded() {
        let mut s = Sessions::default();
        s.set_show_trees(true);
        s.set_own(own("work"));
        s.update_global(vec![peer_with_tree("one")]);
        let folds: Vec<(String, bool)> = s.badge().into_iter().map(|e| (e.name, e.collapsed)).collect();
        assert_eq!(folds, [("alpha".to_string(), true), ("work".to_string(), false)]);
        assert!(s.badge()[0].tabs.is_empty(), "a collapsed peer carries no tree");
        assert!(!s.update_global(vec![peer_with_tree("two")]), "a collapsed tree's edges must not repaint");

        assert!(s.set_expanded("work", false, 1), "the current session folds its cards");
        assert!(s.badge()[1].collapsed);
        assert!(!s.set_expanded("work", false, 2), "the same state again is no change");
        assert!(s.set_expanded("alpha", true, 3));
        assert!(!s.badge()[0].collapsed && !s.badge()[0].tabs.is_empty());
    }

    #[test]
    fn a_late_older_fold_cannot_undo_a_newer_one() {
        let mut s = Sessions::default();
        s.set_show_trees(true);
        s.update_global(vec![peer_with_tree("one")]);
        // A double click: expand at 10, collapse at 20; the broadcasts land reversed.
        assert!(!s.set_expanded("alpha", false, 20), "already collapsed");
        assert!(!s.set_expanded("alpha", true, 10), "the older expand is dropped");
        assert!(s.badge()[0].collapsed, "the last click wins");
        assert!(s.set_expanded("alpha", true, 20), "a fold as new as the last applies");
    }

    #[test]
    fn nothing_is_collapsed_with_trees_off() {
        let mut s = Sessions::default();
        s.set_own(own("work"));
        s.update_global(vec![peer_with_tree("one")]);
        assert!(!s.set_expanded("work", false, 1), "with trees off a fold changes nothing on screen");
        assert!(s.badge().iter().all(|e| !e.collapsed && e.tabs.is_empty()));
    }

    #[test]
    fn a_vanished_session_forgets_its_fold() {
        let mut s = Sessions::default();
        s.set_show_trees(true);
        s.update_global(vec![peer_with_tree("one")]);
        s.set_expanded("alpha", true, 1);
        s.update_global(vec![]);
        s.update_global(vec![peer_with_tree("one")]);
        assert!(s.badge()[0].collapsed, "a session that comes back starts collapsed again");
    }

    #[test]
    fn with_autocompact_off_every_session_starts_expanded_until_a_fold() {
        let mut s = Sessions::default();
        s.set_show_trees(true);
        s.set_own(own("work"));
        s.update_global(vec![peer_with_tree("one")]);
        assert!(s.set_autocompact(false), "the peer expands");
        assert!(!s.set_autocompact(false), "the same state again is no change");
        let folds: Vec<(String, bool)> = s.badge().into_iter().map(|e| (e.name, e.collapsed)).collect();
        assert_eq!(folds, [("alpha".to_string(), false), ("work".to_string(), false)]);
        assert!(!s.badge()[0].tabs.is_empty(), "an expanded peer carries its tree");

        assert!(s.set_expanded("alpha", false, 1), "a collapse still folds the peer");
        assert!(s.badge()[0].collapsed);
        assert!(s.set_expanded("work", false, 2), "and the current session");
        assert!(s.badge()[1].collapsed);
        s.update_global(vec![]);
        s.update_global(vec![peer_with_tree("one")]);
        assert!(!s.badge()[0].collapsed, "a session that comes back starts expanded again");

        assert!(s.set_autocompact(true), "back on, the peer collapses");
        assert!(s.badge()[0].collapsed);
        s.set_show_trees(false);
        s.set_autocompact(false);
        assert!(s.badge().iter().all(|e| !e.collapsed && e.tabs.is_empty()), "no effect with trees off");
    }

    #[test]
    fn a_peer_expanded_by_default_is_asked_for_once_on_its_first_push() {
        let mut s = Sessions::default();
        s.set_show_trees(true);
        s.set_own(own("work"));
        s.update_global(vec![peer_with_tree("one")]);
        assert!(s.preview_requests(PreviewTrigger::Push, 0).is_empty(), "collapsed by default: no ask");
        s.set_autocompact(false);
        assert_eq!(s.preview_requests(PreviewTrigger::Reveal, 0), ["alpha"], "a reveal asks, as for a click");
        s.preview_arrived("alpha", Some(preview(&[("t", &[3, 4])])), 0);
        assert!(s.preview_requests(PreviewTrigger::Push, 10).is_empty(), "a cached preview that fits");

        s.update_global(vec![]);
        s.update_global(vec![peer_with_tree("one")]);
        assert_eq!(s.preview_requests(PreviewTrigger::Push, 20), ["alpha"], "never asked: the first push asks");
        s.preview_arrived("alpha", None, 20);
        assert!(s.preview_requests(PreviewTrigger::Push, 30).is_empty(), "a push right after a failed answer waits");
        assert_eq!(s.preview_requests(PreviewTrigger::Reveal, 40), ["alpha"], "a reveal does not");

        let mut s = Sessions::default();
        s.set_show_trees(true);
        s.set_own(own("work"));
        s.set_autocompact(false);
        s.update_global(vec![peer_with_tree("one")]);
        s.set_expanded("alpha", true, 1);
        assert!(s.preview_requests(PreviewTrigger::Push, 0).is_empty(), "an explicit expand asks on its click");
    }

    // -- Peer previews (ICH-649) ---------------------------------------------

    /// A preview whose pane `id` is titled `p<id>`.
    fn preview(tabs: &[(&str, &[u32])]) -> Vec<PreviewTab> {
        PreviewTab::bounded(
            tabs.iter()
                .map(|&(name, ids)| (name.to_string(), ids.iter().map(|&id| (id, format!("p{id}"), false)).collect())),
        )
    }

    /// `alpha` expanded, trees on, current session `work`: the shape every
    /// preview needs before it asks anything.
    fn expanded_alpha() -> Sessions {
        let mut s = Sessions::default();
        s.set_show_trees(true);
        s.set_own(own("work"));
        s.update_global(vec![peer_with_tree("one")]);
        s.set_expanded("alpha", true, 1);
        s
    }

    fn tree(s: &Sessions) -> Vec<(Option<usize>, String, Vec<u32>)> {
        let entry = s.badge().into_iter().find(|e| e.name == "alpha").unwrap();
        entry
            .tabs
            .into_iter()
            .map(|t| (t.position, t.name, t.panes.iter().filter_map(|p| p.pane_id).collect()))
            .collect()
    }

    #[test]
    fn a_preview_lists_every_tab_in_zellij_order_and_items_keep_their_state() {
        let mut s = expanded_alpha();
        assert_eq!(s.preview_requests(PreviewTrigger::Expand("alpha"), 0), ["alpha"]);
        let before = s.badge();
        assert!(s.preview_arrived("alpha", Some(preview(&[("idle", &[1]), ("t", &[3, 4, 5]), ("logs", &[])])), 0));
        assert_eq!(
            tree(&s),
            [(Some(0), "idle".into(), vec![1]), (Some(1), "t".into(), vec![3, 4, 5]), (Some(2), "logs".into(), vec![])],
            "idle tabs come in, at their Zellij position, with every previewed pane"
        );
        let entry = s.badge().into_iter().find(|e| e.name == "alpha").unwrap();
        assert_eq!(entry.tabs[1].panes[0].status, "running", "the state is still the item's");
        let idle = SummaryPane {
            pane_id: Some(5),
            kind: "other".into(),
            status: "idle".into(),
            label: "p5".into(),
            since_s: 0,
        };
        assert_eq!(entry.tabs[1].panes[2], idle, "a pane only the preview lists is an idle row with its title");
        let counts = |b: &[BadgeEntry]| b.iter().map(|e| (e.running, e.attention)).collect::<Vec<_>>();
        assert_eq!(counts(&s.badge()), counts(&before), "a preview never moves the counts");
    }

    #[test]
    fn an_item_the_preview_does_not_know_lands_by_name_or_after_the_previewed_tabs() {
        let items = [
            SummaryTab {
                name: "renamed".into(),
                panes: vec![SummaryPane { pane_id: Some(7), ..Default::default() }],
                ..Default::default()
            },
            SummaryTab {
                name: "shell".into(),
                panes: vec![SummaryPane { pane_id: Some(8), ..Default::default() }],
                ..Default::default()
            },
            SummaryTab {
                name: "new".into(),
                panes: vec![SummaryPane { pane_id: Some(9), ..Default::default() }],
                ..Default::default()
            },
        ];
        let merged = merge(&items, &preview(&[("old", &[7]), ("shell", &[2])]));
        let shape: Vec<(Option<usize>, &str, usize)> =
            merged.iter().map(|t| (t.position, t.name.as_str(), t.panes.len())).collect();
        assert_eq!(
            shape,
            [(Some(0), "renamed", 1), (Some(1), "shell", 2), (None, "new", 1)],
            "by id the push renames its tab; by name it joins one, after its previewed pane; else a tab of its own \
             goes last, with no Zellij position known"
        );
    }

    #[test]
    fn a_shared_tab_name_never_picks_a_tab_and_new_item_tabs_stay_apart() {
        let tab = |name: &str, id: u32| SummaryTab {
            name: name.into(),
            panes: vec![SummaryPane { pane_id: Some(id), ..Default::default() }],
            ..Default::default()
        };
        let merged =
            merge(&[tab("repo", 5), tab("new", 8), tab("new", 9)], &preview(&[("repo", &[1]), ("repo", &[2])]));
        let shape: Vec<(&str, Vec<u32>)> =
            merged.iter().map(|t| (t.name.as_str(), t.panes.iter().filter_map(|p| p.pane_id).collect())).collect();
        assert_eq!(
            shape,
            [("repo", vec![1]), ("repo", vec![2]), ("repo", vec![5]), ("new", vec![8]), ("new", vec![9])],
            "an ambiguous name guesses no tab; two new tabs sharing a name stay two"
        );
    }

    #[test]
    fn items_past_a_full_preview_keep_their_rows() {
        let full =
            PreviewTab::bounded((0..MAX_TABS as u32 + 6).map(|i| (format!("t{i}"), vec![(i, String::new(), false)])));
        let late = SummaryTab {
            name: "t69".into(),
            panes: vec![SummaryPane { pane_id: Some(69), ..Default::default() }],
            ..Default::default()
        };
        let merged = merge(&[late], &full);
        assert_eq!(merged.len(), MAX_TABS + 1);
        assert_eq!(merged[MAX_TABS].panes[0].pane_id, Some(69), "the item past the cap still shows");
    }

    #[test]
    fn one_request_in_flight_per_peer_until_its_answer_or_the_deadline() {
        let mut s = expanded_alpha();
        assert_eq!(s.preview_requests(PreviewTrigger::Expand("alpha"), 0), ["alpha"]);
        assert!(s.preview_requests(PreviewTrigger::Reveal, 100).is_empty(), "already in flight");
        assert_eq!(
            s.preview_requests(PreviewTrigger::Reveal, PREVIEW_IN_FLIGHT_MS),
            ["alpha"],
            "a lost answer stops blocking at the deadline"
        );
        s.preview_arrived("alpha", Some(preview(&[("t", &[3, 4])])), 0);
        assert_eq!(s.preview_requests(PreviewTrigger::Expand("alpha"), PREVIEW_IN_FLIGHT_MS + 1), ["alpha"]);
    }

    #[test]
    fn only_an_expanded_live_peer_with_trees_on_is_asked_for() {
        let mut s = expanded_alpha();
        assert!(s.preview_requests(PreviewTrigger::Expand("ghost"), 0).is_empty(), "not a peer");
        assert!(s.preview_requests(PreviewTrigger::Expand("work"), 0).is_empty(), "the current session");
        s.set_expanded("alpha", false, 2);
        assert!(s.preview_requests(PreviewTrigger::Reveal, 0).is_empty(), "collapsed");
        s.set_expanded("alpha", true, 3);
        s.set_show_trees(false);
        assert!(s.preview_requests(PreviewTrigger::Expand("alpha"), 0).is_empty(), "trees off");
    }

    #[test]
    fn a_push_asks_only_when_the_preview_cannot_explain_its_items_and_once_per_mismatch() {
        let mut s = expanded_alpha();
        assert!(s.preview_requests(PreviewTrigger::Push, 0).is_empty(), "no preview yet: nothing to contradict");
        s.preview_requests(PreviewTrigger::Expand("alpha"), 0);
        s.preview_arrived("alpha", Some(preview(&[("t", &[3, 4])])), 0);
        s.update_global(vec![peer_with_tree("two")]);
        assert!(s.preview_requests(PreviewTrigger::Push, 10).is_empty(), "a label edge fits the preview");

        let mut renamed = peer_with_tree("two");
        renamed.tabs[0].name = "t2".into();
        s.update_global(vec![renamed.clone()]);
        assert_eq!(s.preview_requests(PreviewTrigger::Push, 20), ["alpha"], "a renamed tab");
        // The answer still misses the rename (it raced the push): settled.
        s.preview_arrived("alpha", Some(preview(&[("t", &[3, 4])])), 0);
        s.update_global(vec![renamed.clone()]);
        assert!(s.preview_requests(PreviewTrigger::Push, 30).is_empty(), "the same mismatch asks no more");

        renamed.tabs[0].panes[0].pane_id = Some(99);
        s.update_global(vec![renamed]);
        assert_eq!(s.preview_requests(PreviewTrigger::Push, 40), ["alpha"], "an unknown pane is a new mismatch");
    }

    #[test]
    fn an_answer_a_push_overtook_settles_nothing_and_the_recheck_asks_once() {
        let mut s = expanded_alpha();
        s.preview_requests(PreviewTrigger::Expand("alpha"), 0);
        s.preview_arrived("alpha", Some(preview(&[("t", &[3, 4])])), 0);
        s.preview_requests(PreviewTrigger::Reveal, 10);
        // A new tab with an agent opens while that request is in flight.
        let mut grown = peer_with_tree("one");
        grown.tabs.push(SummaryTab {
            name: "new".into(),
            panes: vec![SummaryPane { pane_id: Some(9), ..Default::default() }],
            ..Default::default()
        });
        s.update_global(vec![grown]);
        assert!(s.preview_requests(PreviewTrigger::Push, 20).is_empty(), "in flight");
        // The answer was made before the tab opened.
        s.preview_arrived("alpha", Some(preview(&[("t", &[3, 4])])), 0);
        assert_eq!(s.preview_requests(PreviewTrigger::Recheck, 30), ["alpha"], "not settled: ask again");
        s.preview_arrived("alpha", Some(preview(&[("t", &[3, 4])])), 0);
        assert!(s.preview_requests(PreviewTrigger::Recheck, 40).is_empty(), "a fresh answer settles it");
    }

    #[test]
    fn a_failed_answer_keeps_the_item_tree_and_a_later_push_asks_again() {
        let mut s = expanded_alpha();
        let items_only = tree(&s);
        s.preview_requests(PreviewTrigger::Expand("alpha"), 0);
        s.preview_arrived("alpha", Some(preview(&[("idle", &[1]), ("t", &[3, 4])])), 0);
        let failed = PREVIEW_IN_FLIGHT_MS;
        s.preview_requests(PreviewTrigger::Reveal, failed);
        assert!(s.preview_arrived("alpha", None, failed), "the error drops the idle tab");
        assert_eq!(tree(&s), items_only, "the tree of ICH-648");
        assert!(!s.preview_arrived("alpha", Some(vec![]), failed), "an empty answer counts as a failure");
        assert!(!s.preview_arrived("alpha", Some(preview(&[("t", &[])])), failed), "so does a tab with no pane yet");

        let mut renamed = peer_with_tree("one");
        renamed.tabs[0].name = "t2".into();
        s.update_global(vec![renamed]);
        let due = failed + PREVIEW_RETRY_AFTER_MS;
        assert!(s.preview_requests(PreviewTrigger::Push, due - 1).is_empty(), "too soon after the failure");
        assert_eq!(s.preview_requests(PreviewTrigger::Push, due), ["alpha"], "a later push asks again");
    }

    /// ICH-785: a peer still starting answers with no tab, then sends no push
    /// of its own; pushes from any session retry it, spaced, twice at most.
    #[test]
    fn a_failed_answer_gets_two_push_retries_until_a_good_answer_an_expand_or_a_reveal() {
        let mut s = expanded_alpha();
        let push = |s: &mut Sessions, at| s.preview_requests(PreviewTrigger::Push, at);
        s.preview_requests(PreviewTrigger::Expand("alpha"), 0);
        s.preview_arrived("alpha", Some(vec![]), 0);
        s.preview_arrived("alpha", None, 0); // a late duplicate spends no retry
        let mut at = 0;
        for retry in 1..=PREVIEW_PUSH_RETRIES {
            at += PREVIEW_RETRY_AFTER_MS;
            assert_eq!(push(&mut s, at), ["alpha"], "retry {retry}");
            assert!(push(&mut s, at + 1).is_empty(), "retry {retry} is in flight");
            s.preview_arrived("alpha", Some(vec![]), at);
        }
        at += PREVIEW_RETRY_AFTER_MS;
        assert!(push(&mut s, at).is_empty(), "the retries are spent");

        for trigger in [PreviewTrigger::Reveal, PreviewTrigger::Expand("alpha")] {
            assert_eq!(s.preview_requests(trigger, at), ["alpha"], "an expand or a reveal still asks");
            s.preview_arrived("alpha", None, at);
            at += PREVIEW_RETRY_AFTER_MS;
            assert_eq!(push(&mut s, at), ["alpha"], "and gives the retries back");
            s.preview_arrived("alpha", None, at);
            at += PREVIEW_RETRY_AFTER_MS;
            assert_eq!(push(&mut s, at), ["alpha"]);
            s.preview_arrived("alpha", None, at);
            at += PREVIEW_RETRY_AFTER_MS;
            assert!(push(&mut s, at).is_empty());
        }

        // One retry spent, then a good answer: a later failure gets both back.
        s.preview_requests(PreviewTrigger::Reveal, at);
        s.preview_arrived("alpha", None, at);
        at += PREVIEW_RETRY_AFTER_MS;
        assert_eq!(push(&mut s, at), ["alpha"]);
        s.preview_arrived("alpha", Some(preview(&[("t", &[3, 4])])), at);
        let mut renamed = peer_with_tree("one");
        renamed.tabs[0].name = "t2".into();
        s.update_global(vec![renamed]);
        assert_eq!(push(&mut s, at + 1), ["alpha"], "a mismatch asks, as before ICH-785");
        s.preview_arrived("alpha", None, at + 1);
        for retry in 1..=PREVIEW_PUSH_RETRIES {
            at += PREVIEW_RETRY_AFTER_MS;
            assert_eq!(push(&mut s, at + 1), ["alpha"], "retry {retry} after the good answer");
            s.preview_arrived("alpha", None, at + 1);
        }
        assert!(push(&mut s, at + 1 + PREVIEW_RETRY_AFTER_MS).is_empty(), "and no more");
    }

    #[test]
    fn an_expand_or_a_reveal_gives_the_retries_back_even_while_a_request_is_in_flight() {
        for trigger in [PreviewTrigger::Reveal, PreviewTrigger::Expand("alpha")] {
            let mut s = expanded_alpha();
            s.preview_requests(PreviewTrigger::Expand("alpha"), 0);
            s.preview_arrived("alpha", None, 0);
            let mut at = PREVIEW_RETRY_AFTER_MS;
            assert_eq!(s.preview_requests(PreviewTrigger::Push, at), ["alpha"], "retry 1");
            assert!(s.preview_requests(trigger, at + 1).is_empty(), "retry 1 is in flight");
            s.preview_arrived("alpha", None, at);
            for retry in 1..=PREVIEW_PUSH_RETRIES {
                at += PREVIEW_RETRY_AFTER_MS;
                assert_eq!(s.preview_requests(PreviewTrigger::Push, at), ["alpha"], "retry {retry} after it");
                s.preview_arrived("alpha", None, at);
            }
        }
    }

    #[test]
    fn a_recheck_never_retries_a_failure_of_any_peer() {
        let mut s = expanded_alpha();
        let mut beta = peer_with_tree("one");
        beta.session_name = "beta".into();
        s.update_global(vec![peer_with_tree("one"), beta]);
        s.set_expanded("beta", true, 1);
        assert_eq!(s.preview_requests(PreviewTrigger::Reveal, 0), ["alpha", "beta"]);
        s.preview_arrived("alpha", None, 0);
        s.preview_arrived("beta", None, 0);
        // The answer of the one lands long after the failure of the other.
        assert!(s.preview_requests(PreviewTrigger::Recheck, PREVIEW_IN_FLIGHT_MS).is_empty(), "only a push retries");
        assert_eq!(s.preview_requests(PreviewTrigger::Push, PREVIEW_IN_FLIGHT_MS), ["alpha", "beta"]);
    }

    #[test]
    fn a_collapsed_peer_is_never_retried() {
        let mut s = expanded_alpha();
        s.preview_requests(PreviewTrigger::Expand("alpha"), 0);
        s.preview_arrived("alpha", None, 0);
        s.set_expanded("alpha", false, 2);
        assert!(s.preview_requests(PreviewTrigger::Push, PREVIEW_RETRY_AFTER_MS).is_empty());
    }

    #[test]
    fn a_vanished_peer_drops_its_preview_and_a_late_answer() {
        let mut s = expanded_alpha();
        s.preview_requests(PreviewTrigger::Expand("alpha"), 0);
        s.update_global(vec![]);
        assert!(!s.preview_arrived("alpha", Some(preview(&[("idle", &[1])])), 0), "gone: the answer is dropped");
        s.update_global(vec![peer_with_tree("one")]);
        s.set_expanded("alpha", true, 2);
        assert!(!s.preview_arrived("alpha", Some(preview(&[("idle", &[1])])), 0), "never asked since it came back");
        assert_eq!(tree(&s), [(None, "t".to_string(), vec![3, 4])], "the items alone know no tab position");
    }

    #[test]
    fn a_collapse_keeps_the_preview_for_the_next_expand() {
        let mut s = expanded_alpha();
        s.preview_requests(PreviewTrigger::Expand("alpha"), 0);
        s.preview_arrived("alpha", Some(preview(&[("idle", &[1]), ("t", &[3, 4])])), 0);
        s.set_expanded("alpha", false, 2);
        assert!(s.badge()[0].tabs.is_empty());
        s.set_expanded("alpha", true, 3);
        assert_eq!(tree(&s).len(), 2, "the cached tabs show at once");
        assert_eq!(s.preview_requests(PreviewTrigger::Expand("alpha"), 10), ["alpha"], "and a fresh one is asked for");
    }

    #[test]
    fn preview_tabs_are_bounded_and_sanitized() {
        let many = (0..MAX_TABS + 5).map(|i| {
            (format!("tab\u{1b}[31m{i}"), (0..300).map(|id| (id, "\u{1b}[31mzsh".to_string(), false)).collect())
        });
        let tabs = PreviewTab::bounded(many);
        assert_eq!(tabs.len(), MAX_TABS);
        assert_eq!(tabs[0].panes.len(), MAX_PREVIEW_PANES_PER_TAB);
        assert!(!tabs[0].name.contains('\u{1b}'), "a peer's tab name never carries escapes");
        assert!(!tabs[0].panes[0].title.contains('\u{1b}'), "nor does a pane title");
    }

    #[test]
    fn over_the_pane_cap_the_idle_preview_rows_give_way_first() {
        let item = |id| SummaryPane { pane_id: Some(id), status: "pending".into(), ..Default::default() };
        let items = [SummaryTab { name: "t".into(), panes: vec![item(15), item(19)], ..Default::default() }];
        let ids: Vec<u32> = (0..20).collect();
        let merged = merge(&items, &preview(&[("t", &ids)]));
        let shown: Vec<u32> = merged[0].panes.iter().filter_map(|p| p.pane_id).collect();
        let mut expected: Vec<u32> = (0..14).collect();
        expected.extend([15, 19]);
        assert_eq!(shown, expected, "both items stay; the last idle rows go");
    }

    #[test]
    fn a_previewed_plugin_pane_never_becomes_a_row() {
        let panes =
            vec![(0, "zj-radar".to_string(), true), (2, "zsh".to_string(), false), (3, "which-key".into(), true)];
        let tabs = PreviewTab::bounded([("Trinity".to_string(), panes)]);
        assert_eq!(tabs[0].panes, [PreviewPane { id: 2, title: "zsh".into() }], "only terminal panes are kept");
        let merged = merge(&[], &tabs);
        let labels: Vec<&str> = merged[0].panes.iter().map(|p| p.label.as_str()).collect();
        assert_eq!(labels, ["zsh"]);
    }

    fn own(name: &str) -> SessionSummary {
        SessionSummary {
            session_name: name.into(),
            running: 0,
            attention: 0,
            attention_tab_position: None,
            tabs: vec![],
            animating: false,
            pane_kinds: vec![],
        }
    }
    fn summary(name: &str, running: usize, attention: usize) -> SessionSummary {
        SessionSummary { session_name: name.into(), running, attention, ..Default::default() }
    }

    #[test]
    fn badge_orders_by_name_and_a_switch_moves_nothing() {
        let names = |s: &Sessions| s.badge().iter().map(|b| (b.name.clone(), b.is_current)).collect::<Vec<_>>();
        let mut s = Sessions::default();
        s.update_global(vec![summary("z", 1, 2), summary("a", 1, 0)]);
        s.set_own(SessionSummary { running: 3, ..own("m") });
        let expected =
            |current: &str| ["a", "m", "z"].iter().map(|n| (n.to_string(), *n == current)).collect::<Vec<_>>();
        assert_eq!(names(&s), expected("m"), "attention does not lift `z` above the others");
        // Switch to `z`: `m` becomes a peer, `z` the own session.
        s.update_global(vec![summary("m", 3, 0), summary("a", 1, 0)]);
        s.set_own(SessionSummary { attention: 2, ..own("z") });
        assert_eq!(names(&s), expected("z"), "the newly current session stays in its place");
    }

    #[test]
    fn badge_order_ignores_case_and_breaks_ties_by_exact_name() {
        let mut s = Sessions::default();
        s.update_global(vec![summary("Zeta", 0, 0), summary("alpha", 0, 0), summary("Work", 0, 0)]);
        s.set_own(own("work"));
        let names: Vec<String> = s.badge().into_iter().map(|b| b.name).collect();
        assert_eq!(names, ["alpha", "Work", "work", "Zeta"], "`alpha` before `Zeta`; `Work` < `work` on the tie");
    }

    #[test]
    fn first_cycle_tap_starts_next_to_the_current_session_in_its_direction_and_wraps() {
        let selected = |s: &Sessions| s.badge().into_iter().find(|b| b.selected).map(|b| b.name);
        let mut s = Sessions::default();
        s.update_global(vec![summary("a", 0, 0), summary("z", 0, 0)]);
        s.set_own(own("m"));
        s.cycle(Direction::Next);
        assert_eq!(selected(&s).as_deref(), Some("z"), "the entry after `m`");
        s.cycle(Direction::Next);
        assert_eq!(selected(&s).as_deref(), Some("a"), "wraps past the end");

        let mut s = Sessions::default();
        s.update_global(vec![summary("a", 0, 0), summary("b", 0, 0)]);
        s.set_own(own("z"));
        s.cycle(Direction::Next);
        assert_eq!(selected(&s).as_deref(), Some("a"), "a last current session wraps to the first entry");

        let mut s = Sessions::default();
        s.update_global(vec![summary("a", 0, 0), summary("z", 0, 0)]);
        s.set_own(own("m"));
        s.cycle(Direction::Prev);
        assert_eq!(selected(&s).as_deref(), Some("a"), "a first Prev tap selects the entry before `m`");
        s.cycle(Direction::Prev);
        assert_eq!(selected(&s).as_deref(), Some("z"), "later Prev taps step backward, wrapping");

        let mut s = Sessions::default();
        s.update_global(vec![summary("m", 0, 0), summary("z", 0, 0)]);
        s.set_own(own("a"));
        s.cycle(Direction::Prev);
        assert_eq!(selected(&s).as_deref(), Some("z"), "a first current session wraps to the last entry");
    }

    #[test]
    fn first_cycle_tap_with_the_current_session_unknown_starts_at_the_end_it_points_to() {
        let selected = |s: &Sessions| s.badge().into_iter().find(|b| b.selected).map(|b| b.name);
        let mut s = Sessions::default();
        s.update_global(vec![summary("a", 0, 0), summary("m", 0, 0), summary("z", 0, 0)]);
        s.cycle(Direction::Next);
        assert_eq!(selected(&s).as_deref(), Some("a"), "Next starts at the first entry");

        let mut s = Sessions::default();
        s.update_global(vec![summary("a", 0, 0), summary("m", 0, 0), summary("z", 0, 0)]);
        s.cycle(Direction::Prev);
        assert_eq!(selected(&s).as_deref(), Some("z"), "Prev starts at the last entry");
    }

    #[test]
    fn cycle_advances_and_wraps_and_tick_commits_after_idle() {
        let mut s = Sessions::default();
        s.set_own(own("work"));
        s.update_global(vec![summary("alpha", 0, 1), summary("beta", 1, 0)]);
        // Order by name: alpha, beta, work(current).
        s.cycle(Direction::Next); // select alpha
        assert_eq!(s.tick(), None, "the fire covering the tap must not commit — it clears the flag");
        s.cycle(Direction::Next); // skip to beta
        assert_eq!(s.tick(), None, "the fire covering THIS tap must not commit either");
        let t = s.tick().expect("a fully quiet fire commits");
        assert_eq!(t.name, "beta");
        assert_eq!(s.tick(), None, "committed selection is cleared");
    }

    #[test]
    fn committing_on_current_session_is_a_noop_cancel() {
        let mut s = Sessions::default();
        s.set_own(own("work"));
        s.update_global(vec![summary("alpha", 0, 0)]);
        s.cycle(Direction::Next); // alpha
        s.cycle(Direction::Next); // wraps to work (current)
        s.tick(); // the fire covering that tap: skip, clears the flag
        assert_eq!(s.tick(), None, "a quiet fire landing on the current session cancels");
    }

    #[test]
    fn commit_carries_attention_tab_position() {
        let mut s = Sessions::default();
        s.set_own(own("work"));
        s.update_global(vec![SessionSummary { attention_tab_position: Some(2), ..summary("alpha", 0, 1) }]);
        s.cycle(Direction::Next);
        s.tick(); // the fire covering the tap: skip, clears the flag
        assert_eq!(s.tick().unwrap().attention_tab_position, Some(2));
    }

    // -- Pinning: field bugs in the old tick-counter commit check ------------
    // The old `now_tick > last_tap_tick` comparison committed on the very
    // next fire after a tap (a tap landing just before an already-scheduled
    // fire compared as "idle" and committed instantly) and never extended
    // the deadline for taps faster than the 1s tick grain (they all shared
    // one tick number, so the commit landed ~1s after the FIRST tap, not
    // the last). The `taps_since_last_fire` flag fixes both.

    #[test]
    fn tap_then_immediate_fire_does_not_commit() {
        let mut s = Sessions::default();
        s.set_own(own("work"));
        s.update_global(vec![summary("alpha", 1, 0)]);
        s.cycle(Direction::Next); // selects alpha
                                  // A fire landing right after the tap must not commit instantly —
                                  // it covers the tap's interval and must reset the deadline instead.
        assert_eq!(s.tick(), None, "a fire landing right after the tap must not commit instantly");
        assert!(s.wants_fast_cadence(), "the selection survives that fire, still pending");
        let t = s.tick().expect("the next, fully quiet fire commits");
        assert_eq!(t.name, "alpha");
    }

    #[test]
    fn rapid_multi_tap_across_several_fires_commits_only_after_first_quiet_fire() {
        let mut s = Sessions::default();
        s.set_own(own("work"));
        s.update_global(vec![summary("alpha", 1, 0), summary("beta", 1, 0)]);
        // Order: alpha, beta, work(current). Several taps land, each one
        // arriving before the next fire — faster than the old 1-tick grain
        // could distinguish. Every fire covering a tap must skip, not just
        // the first.
        s.cycle(Direction::Next); // alpha
        assert_eq!(s.tick(), None);
        s.cycle(Direction::Next); // beta
        assert_eq!(s.tick(), None);
        s.cycle(Direction::Next); // wraps to work (current) — still just cycling
        assert_eq!(s.tick(), None, "a fire covering a tap must skip even on the 3rd consecutive tap");
        s.cycle(Direction::Prev); // back to beta — the LAST tap in this burst
        assert_eq!(s.tick(), None, "the fire covering the last tap still must not commit");
        let t = s.tick().expect("the first fully quiet fire after the burst commits");
        assert_eq!(t.name, "beta", "must commit to whatever the LAST tap selected, not an earlier one");
    }

    // -- Pinning: wants_fast_cadence() --------------------------------------
    // No wasm caller exercises this from a host test, so a refactor that
    // breaks the "armed while a selection is pending" contract would
    // otherwise go unnoticed until manual testing in Zellij.

    #[test]
    fn wants_fast_cadence_tracks_pending_selection_through_commit_and_cancel() {
        let mut s = Sessions::default();
        s.set_own(own("work"));
        s.update_global(vec![summary("alpha", 1, 0), summary("beta", 1, 0)]);
        assert!(!s.wants_fast_cadence(), "nothing selected initially");

        s.cycle(Direction::Next); // selects alpha
        assert!(s.wants_fast_cadence(), "a cycle tap arms a pending selection");

        s.tick(); // the fire covering the tap: skip, still pending
        assert!(s.wants_fast_cadence(), "a tap-covering fire must not clear the pending selection");
        s.tick(); // idle commit to alpha
        assert!(!s.wants_fast_cadence(), "a commit clears the pending selection");

        s.cycle(Direction::Next); // alpha
        s.cycle(Direction::Next); // beta
        s.cycle(Direction::Next); // wraps to work (current)
        assert!(s.wants_fast_cadence(), "still pending until the idle tick fires");

        s.tick(); // the fire covering the last tap: skip, still pending
        assert!(s.wants_fast_cadence());
        s.tick(); // cancel-commit (lands on current)
        assert!(!s.wants_fast_cadence(), "a cancel-commit also clears the pending selection");
    }

    // -- Pinning: content-compare returns ------------------------------------
    // Each mutator must report `true` only when the derived badge actually
    // differs, not merely because it was called. A refactor that starts
    // returning `true` unconditionally (or `false` unconditionally) would
    // make the runtime over- or under-repaint without any other test
    // noticing, since none of the tests above assert on the return value.

    #[test]
    fn update_global_reports_change_only_on_actual_content_change() {
        let mut s = Sessions::default();
        assert!(s.update_global(vec![summary("alpha", 1, 0)]), "first peer report changes the badge");
        assert!(!s.update_global(vec![summary("alpha", 1, 0)]), "identical peer report is not a change");
    }

    #[test]
    fn set_own_reports_change_only_on_actual_content_change() {
        let mut s = Sessions::default();
        let p = SessionSummary {
            session_name: "work".into(),
            running: 3,
            attention: 0,
            attention_tab_position: None,
            tabs: vec![],
            animating: false,
            pane_kinds: vec![],
        };
        assert!(s.set_own(p.clone()), "first own-count report changes the badge");
        assert!(!s.set_own(p), "an identical report is not a change");
    }

    #[test]
    fn cycle_reports_change_when_the_highlight_moves() {
        let mut s = Sessions::default();
        s.set_own(own("work"));
        s.update_global(vec![summary("alpha", 1, 0), summary("beta", 1, 0)]);
        assert!(s.cycle(Direction::Next), "starting a selection flips a `selected` flag in the badge");
        assert!(s.cycle(Direction::Next), "advancing the selection moves the `selected` flag");
    }

    // -- Selection identity (not positional index) ---------------------------
    // `SelectionState` must track the selected session by name, not by its
    // position in the derived order — a reorder between the cycle() tap and
    // the commit tick() must never silently retarget a different session.

    #[test]
    fn cycle_selection_survives_reordering_by_name_not_index() {
        let mut s = Sessions::default();
        s.set_own(own("work"));
        s.update_global(vec![summary("alpha", 1, 0), summary("beta", 1, 0)]);
        // Order by name: alpha, beta, work (current).
        s.cycle(Direction::Next); // selects alpha (wraps past work)

        // "aardvark" joins and sorts ahead of "alpha". A
        // positional-index selection (old index 1) would now point at
        // "aardvark" instead of "alpha". `update_global` REPLACES the
        // peer set wholesale, so this is the same "membership changed under
        // the selection" shape.
        s.update_global(vec![summary("aardvark", 1, 0), summary("alpha", 1, 0), summary("beta", 1, 0)]);

        s.tick(); // the fire covering the tap: skip, clears the flag
        let t = s.tick().expect("a quiet fire commits");
        assert_eq!(t.name, "alpha", "selection must follow the named session, not the reordered index");
    }

    #[test]
    fn selected_session_vanishing_before_tick_clears_selection_and_commits_nothing() {
        let mut s = Sessions::default();
        s.set_own(own("work"));
        s.update_global(vec![summary("alpha", 0, 0)]);
        s.cycle(Direction::Next); // selects alpha
        s.update_global(vec![]); // alpha's summary vanished before the idle tick

        s.tick(); // the fire covering the tap: skip, clears the flag (selection still pending)
        assert_eq!(s.tick(), None, "a vanished selection must not commit");
        assert!(!s.wants_fast_cadence(), "the cleared selection must not keep fast cadence armed");
    }

    // -- Pinning: cycle restart after vanish and no-op change report -----------
    // Cycle selection must restart fresh when the previously-selected session
    // disappears and a new cycle() call advances the selection. A no-op cycle
    // (nothing to select) must not set up a pending selection or report a
    // badge change.

    #[test]
    fn cycle_restarts_fresh_after_selected_session_vanishes() {
        let mut s = Sessions::default();
        s.set_own(own("work"));
        s.update_global(vec![summary("alpha", 1, 0), summary("beta", 1, 0), summary("gamma", 1, 0)]);
        // Order by name: alpha, beta, gamma, work (current).

        s.cycle(Direction::Next); // selects alpha (wraps past work)

        // alpha vanishes, leaving a fresh order with *two* non-current entries
        // (beta, gamma) — order: beta, gamma, work.
        s.update_global(vec![summary("beta", 1, 0), summary("gamma", 1, 0)]);

        // Cycling with Prev is what discriminates: restarting from the
        // current session in the tap's direction lands on gamma. Ignoring
        // the direction would land on beta, and stepping back from alpha's
        // stale index 0 would land on `work` itself.
        s.cycle(Direction::Prev);
        let badge = s.badge();
        let selected: Vec<&str> = badge.iter().filter(|b| b.selected).map(|b| b.name.as_str()).collect();
        assert_eq!(
            selected,
            vec!["gamma"],
            "restart-fresh must start from the current session in the tap's direction, \
             not from the vanished selection's stale index"
        );

        s.tick(); // the fire covering the last tap: skip, clears the flag
        let t = s.tick().expect("a quiet fire commits");
        assert_eq!(
            t.name, "gamma",
            "after vanished selection, cycle must restart and select the entry before the current one"
        );
    }

    // -- Pinning: a peer claiming our own name -------------------------------

    #[test]
    fn peer_claiming_own_name_does_not_duplicate_own_entry() {
        // `own` is this session's own direct knowledge (set_own's doc
        // comment) and must win outright — the peer here claims larger
        // counts, and must still lose.
        let mut s = Sessions::default();
        s.set_own(SessionSummary { running: 3, ..own("work") });
        s.update_global(vec![summary("work", 9, 9)]);
        let badge = s.badge();
        let work_entries: Vec<&BadgeEntry> = badge.iter().filter(|b| b.name == "work").collect();
        assert_eq!(work_entries.len(), 1, "a peer claiming our own name must not add a second badge line");
        assert!(work_entries[0].is_current, "the surviving line must be the own entry");
        assert_eq!(work_entries[0].running, 3, "own's own-known counts must win over a peer claiming the same name");
        assert_eq!(work_entries[0].attention, 0, "own's own-known counts must win over a peer claiming the same name");
    }

    #[test]
    fn cycle_returns_false_on_noop_with_only_current_session() {
        for dir in [Direction::Next, Direction::Prev] {
            let mut s = Sessions::default();
            s.set_own(own("work"));
            // No summaries, no peers — work is the only session.

            let changed = s.cycle(dir);
            assert!(!changed, "cycle {dir:?} with nothing to select must return false (no badge change)");
            assert!(
                !s.wants_fast_cadence(),
                "cycle {dir:?} with nothing to select must not set up a pending selection"
            );
        }
    }
}
