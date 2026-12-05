//! The `zj_radar.cmd.v1` imperative command vocabulary.
//!
//! Verbs arrive as bare strings on the command pipe (typically from a Zellij
//! `MessagePlugin` keybind); the internal `session-expand`/`session-collapse`
//! carry a click time and a session name after the verb. Unknown verbs are
//! `None` — the caller treats that as a silent no-op, matching the radar's
//! "parsing never fails" stance.

/// The imperative-command pipe. Payload is a single bare verb string (plus a
/// click time and a session name for the two fold verbs); breaking the verb
/// vocabulary means a new name.
pub(crate) const CMD_PIPE: &str = "zj_radar.cmd.v1";

/// A parsed command verb.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Verb {
    AttentionNext,
    AttentionPrev,
    SessionNext,
    SessionPrev,
    SidebarToggle,
    /// Internal: a full rail that holds the grant sends it so the minis ask
    /// for theirs (`Effect::BroadcastGrantReady`). Not a keybind verb.
    GrantReady,
    /// Internal: `GrantReady` from a tab opened in a session at rest; the
    /// mini asks with no wait.
    GrantReadyNow,
    /// Internal: a `▸`/`▾` click on one rail sets a session's fold on every
    /// rail of this session (`Effect::BroadcastSessionFold`). The payload is
    /// `session-expand <at_ms> <name>` or `session-collapse <at_ms> <name>`:
    /// the final state, never a flip, so a repeat or the clicked rail's own
    /// echo is a no-op. `at_ms` is the click's wall-clock time: two quick
    /// clicks spawn two `zellij pipe` runs that may land in either order, and
    /// a rail drops a fold older than the one it applied last.
    SessionFold {
        name: String,
        expanded: bool,
        at_ms: u64,
    },
}

impl Verb {
    /// The `session-expand`/`session-collapse` payload for one fold.
    pub(crate) fn session_fold(name: &str, expanded: bool, at_ms: u64) -> String {
        format!("{} {at_ms} {name}", if expanded { "session-expand" } else { "session-collapse" })
    }
}

/// Parse a bare verb string. Trims surrounding whitespace; case-sensitive
/// lowercase verbs. Returns `None` for unknown/empty input.
pub(crate) fn parse(s: &str) -> Option<Verb> {
    let s = s.trim();
    for (verb, expanded) in [("session-expand ", true), ("session-collapse ", false)] {
        let Some(rest) = s.strip_prefix(verb) else { continue };
        let (at_ms, name) = rest.split_once(' ')?;
        let at_ms = at_ms.parse().ok()?;
        return (!name.is_empty()).then(|| Verb::SessionFold { name: name.to_string(), expanded, at_ms });
    }
    match s {
        "attention-next" => Some(Verb::AttentionNext),
        "attention-prev" => Some(Verb::AttentionPrev),
        "session-next" => Some(Verb::SessionNext),
        "session-prev" => Some(Verb::SessionPrev),
        "sidebar-toggle" => Some(Verb::SidebarToggle),
        "grant-ready" => Some(Verb::GrantReady),
        "grant-ready-now" => Some(Verb::GrantReadyNow),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_known_verbs_trimmed() {
        assert_eq!(parse("attention-next"), Some(Verb::AttentionNext));
        assert_eq!(parse("  attention-prev\n"), Some(Verb::AttentionPrev));
    }

    #[test]
    fn rejects_unknown_and_empty() {
        assert_eq!(parse(""), None);
        assert_eq!(parse("attention-top"), None);
        assert_eq!(parse("ATTENTION-NEXT"), None);
    }

    #[test]
    fn session_cycle_verbs_parse() {
        assert_eq!(parse("session-next"), Some(Verb::SessionNext));
        assert_eq!(parse("session-prev"), Some(Verb::SessionPrev));
    }

    #[test]
    fn sidebar_toggle_verb_parses() {
        assert_eq!(parse("sidebar-toggle"), Some(Verb::SidebarToggle));
    }

    #[test]
    fn session_fold_verbs_carry_the_click_time_and_the_session_name() {
        let fold = |name: &str, expanded, at_ms| Some(Verb::SessionFold { name: name.into(), expanded, at_ms });
        assert_eq!(parse("session-expand 12 alpha"), fold("alpha", true, 12));
        assert_eq!(parse("session-collapse 7 my work\n"), fold("my work", false, 7));
        assert_eq!(parse(&Verb::session_fold("beta", true, 9)), fold("beta", true, 9), "the payload parses back");
        assert_eq!(parse(&Verb::session_fold("beta", false, 9)), fold("beta", false, 9));
        assert_eq!(parse("session-expand"), None, "a fold names its session");
        assert_eq!(parse("session-expand 12"), None);
        assert_eq!(parse("session-expand 12 "), None);
        assert_eq!(parse("session-expand alpha"), None, "a fold carries its click time");
    }

    #[test]
    fn grant_ready_verb_parses() {
        assert_eq!(parse("grant-ready"), Some(Verb::GrantReady));
        assert_eq!(parse("grant-ready-now"), Some(Verb::GrantReadyNow));
    }

    /// docs/configuration.md is where users copy their `MessagePlugin`
    /// keybinds from; a drifted verb or pipe name there is a silently dead
    /// keybind — the same failure class the bash-producer pipe-name pin in
    /// lib.rs guards against. Pin every documented cmd-pipe payload to the
    /// parser. (This crate isn't published to crates.io, so `include_str!`
    /// outside the crate dir is safe — same pattern as `reference_tests.rs`.)
    #[test]
    fn documented_cmd_pipe_verbs_parse() {
        let doc = include_str!("../../../docs/configuration.md");
        assert!(doc.contains(CMD_PIPE), "configuration.md must document the {CMD_PIPE} pipe by name");
        let bind = format!("name \"{CMD_PIPE}\"; payload \"");
        let mut checked = 0;
        for chunk in doc.split(bind.as_str()).skip(1) {
            let verb = chunk.split('"').next().expect("split yields at least one piece");
            assert!(
                parse(verb).is_some(),
                "configuration.md documents cmd verb {verb:?}, which control::parse rejects"
            );
            checked += 1;
        }
        assert!(
            checked >= 2,
            "expected configuration.md to document at least the two attention verbs \
             via `{bind}…\"` (found {checked}); if the doc changed shape, update this pin"
        );
    }

    /// The documented keybinds go in `config.kdl`, which every session reads,
    /// so they must broadcast: a `MessagePlugin` that names the plugin
    /// launches a new rail pane in a session whose layout has none (#107).
    /// Broadcasting is safe because `pipe()` dispatches on the message name.
    #[test]
    fn documented_keybinds_broadcast() {
        let doc = include_str!("../../../docs/configuration.md");
        let binds: Vec<&str> = doc.lines().map(str::trim).filter(|l| l.starts_with("MessagePlugin")).collect();
        assert!(binds.len() >= 2, "expected configuration.md to document MessagePlugin keybinds");
        for line in binds {
            assert!(
                line.starts_with("MessagePlugin {"),
                "configuration.md keybind {line:?} names a plugin; a targeted MessagePlugin \
                 launches a rail in sessions without one, so document the broadcast form"
            );
        }
    }
}
