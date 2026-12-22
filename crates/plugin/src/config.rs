//! Plugin configuration parsed from the KDL `plugin { ... }` block. Pure — no
//! zellij-tile dependency. Parsing never fails: an unrecognized value leaves
//! the field as it was (the default on first load, the *current* value on a
//! live `config.v1` override — a typo must not clobber set state back to
//! default), and unknown keys are ignored (forward-compatible).

use std::collections::BTreeMap;

/// The live-override pipe. Payload is a JSON object of config keys (see
/// [`overrides_from_json`]); breaking the payload shape means a new name.
pub(crate) const CONFIG_PIPE: &str = "zj_radar.config.v1";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum NamingMode {
    /// Never rename tabs.
    Off,
    /// Rename only default ("Tab #N") or our own prior names (clobber guard).
    #[default]
    Managed,
    /// Rename any tab, overriding user-chosen names.
    Force,
}

/// Vertical density of the sidebar rail.
///
/// - `Compact`: flush rail — no blank lines between tabs (original behaviour).
/// - `Comfortable`: one blank separator line after each tab's content block.
/// - `Cards` (default): every tab is a card — a 256-color surface band keyed to
///   its class (idle dim / agent mid / focused-active bright), one blank rail
///   row between cards. The active tab keeps the accent spine + bold name.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Density {
    /// No blank lines between tabs.
    Compact,
    /// One blank separator line after each tab's content block.
    Comfortable,
    /// Default. Every tab is a card: a 256-color surface band keyed to its
    /// class (idle dim / agent mid / focused-active bright), one blank rail row
    /// between cards. The active tab keeps the accent spine + bold name.
    #[default]
    Cards,
}

impl Density {
    pub fn from_config(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "compact" => Some(Density::Compact),
            "comfortable" => Some(Density::Comfortable),
            "cards" => Some(Density::Cards),
            _ => None,
        }
    }
}

/// Whether the footer may advertise the `alt-[n] jump` chord. Zellij owns
/// keybinds, not the plugin, so only configs that actually bake the Alt-1..9 → GoToTab binds (the
/// `run`-owned config) may claim them. Everywhere else the footer omits the
/// hint line entirely rather than promising a dead chord.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum JumpHint {
    /// Alt-1..9 tab-jump binds are known to exist (run-owned configs only).
    AltN,
    /// Default: promise nothing about keybinds we didn't install.
    #[default]
    Hidden,
}

impl JumpHint {
    pub fn from_config(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "alt-n" | "alt" => Some(JumpHint::AltN),
            "hidden" | "off" => Some(JumpHint::Hidden),
            _ => None,
        }
    }

    /// True when the footer may render the `alt-[n] jump` hint line.
    pub fn shows(self) -> bool {
        self == JumpHint::AltN
    }
}

/// How an agent's background tasks (`core::task`) show under its pane row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TaskLines {
    /// Default: one `┊` line per task (the compact `+N` tag still takes over
    /// on a short or narrow rail).
    #[default]
    Lines,
    /// Always the compact `+N` count on the pane row, never task lines.
    Count,
    /// No task lines or count.
    Off,
}

impl TaskLines {
    pub fn from_config(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "lines" | "on" | "true" => Some(TaskLines::Lines),
            "count" => Some(TaskLines::Count),
            "off" | "false" | "hidden" => Some(TaskLines::Off),
            _ => None,
        }
    }
}

/// Which edge of the rail draws a one-column `│` separator. Zellij can't
/// frame one side of a pane, so the plugin draws it in its own last (or
/// first) column (`render::RenderedRail::with_border`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Border {
    /// Default: the edge facing the terminal panes of a left-hand sidebar.
    #[default]
    Right,
    /// For a sidebar placed on the right of the tab.
    Left,
    /// No separator: the rail uses every column.
    None,
}

impl Border {
    pub fn from_config(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "right" => Some(Border::Right),
            "left" => Some(Border::Left),
            "none" | "off" | "false" => Some(Border::None),
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Config {
    pub naming: NamingMode,
    pub header: bool,
    pub glyphs: crate::status::GlyphSet,
    pub density: Density,
    /// Whether the footer advertises the `alt-[n] jump` chord.
    pub jump_hint: JumpHint,
    /// How background tasks show under an agent's pane row.
    pub task_lines: TaskLines,
    /// Expand the cross-session badge into a session tree: each peer's tabs
    /// and agent rows under its heading (`render::render_peer_children`).
    /// Opt-in: off keeps the compact one-line-per-session badge.
    pub session_tree: bool,
    /// With `session_tree` on, start every peer collapsed (`▸`) until a fold
    /// says otherwise. Off, every session without a fold starts expanded.
    pub autocompact: bool,
    /// Draw a dark full-width `─` line between two tabs, local and inside an
    /// expanded peer's tree (`render::tab_rule`). The lines take only rows
    /// no content needs.
    pub tab_separator: bool,
    /// Show the current Zellij input mode flush right on the footer tally
    /// line (`render::footer_tally`). Opt-in: off renders and repaints
    /// exactly as if the mode were unknown, and a mode change costs nothing.
    pub show_mode: bool,
    /// Spinner frames per second while a visible rail has full-speed work
    /// spinning (`runtime::Cadence::Frame`). `1` is the plain 1 Hz tick;
    /// clamped to `1..=MAX_SPINNER_FPS`.
    pub spinner_fps: u32,
    /// Spinner frames per second of a row past `render::EASE_AFTER_TICKS` of
    /// work. `None` (no key, or `off`) keeps the slow two-frame blink. Kept
    /// as configured: read it through [`Config::eased_fps`], which caps it at
    /// `spinner_fps`.
    pub min_spinner_fps: Option<u32>,
    /// Which rail edge draws the `│` separator.
    pub border: Border,
    /// This instance is the 5-column mini rail (`mini true` on the layout
    /// pane). A load-only alias option: `config.v1` can't flip it, since the
    /// pane's width comes from the layout, not from this flag.
    pub mini: bool,
}

/// Default spinner rate: a 10-frame braille loop in 2.5s instead of 10s.
pub const DEFAULT_SPINNER_FPS: u32 = 4;
/// Ceiling for `spinner_fps`: each frame is a full rail repaint, and past
/// ~10 Hz a braille spinner reads as a blur rather than as motion.
pub const MAX_SPINNER_FPS: u32 = 10;

impl Default for Config {
    fn default() -> Self {
        Config {
            naming: NamingMode::default(),
            header: true,
            glyphs: crate::status::GlyphSet::default(),
            density: Density::default(),
            jump_hint: JumpHint::default(),
            task_lines: TaskLines::default(),
            session_tree: false,
            autocompact: true,
            tab_separator: true,
            show_mode: false,
            spinner_fps: DEFAULT_SPINNER_FPS,
            min_spinner_fps: None,
            border: Border::default(),
            mini: false,
        }
    }
}

impl Config {
    /// Frames per second of an eased spinner, never above `spinner_fps`;
    /// `None` for the tick-paced blink. Capped on every read, not when set,
    /// so the two keys can arrive in any order.
    pub(crate) fn eased_fps(&self) -> Option<u32> {
        self.min_spinner_fps.map(|fps| fps.min(self.spinner_fps))
    }
}

/// A whole frames-per-second value, clamped to `1..=MAX_SPINNER_FPS` (so `0`
/// means "slowest", not "never tick"). Non-numbers are rejected.
fn parse_fps(v: &str) -> Option<u32> {
    v.trim().parse::<u32>().ok().map(|n| n.clamp(1, MAX_SPINNER_FPS))
}

/// [`parse_fps`], or `off` for the blink: the way back on the config pipe,
/// where a key can be set but not removed.
fn parse_min_fps(v: &str) -> Option<Option<u32>> {
    match v.trim().to_ascii_lowercase().as_str() {
        "off" | "false" => Some(None),
        n => parse_fps(n).map(Some),
    }
}

fn parse_bool(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

impl NamingMode {
    pub fn from_config(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "off" => Some(NamingMode::Off),
            "managed" => Some(NamingMode::Managed),
            "force" => Some(NamingMode::Force),
            _ => None,
        }
    }
}

/// Generate `Config::from_map` and `Config::apply_overrides` from one field
/// table, so the KDL-load path and the live-override path parse the same keys
/// with the same parsers *by construction* — never by hand-kept agreement.
/// `from_map` is exactly "start from defaults, then apply the map", so an absent
/// key keeps the field default and the two paths can't interpret a value
/// differently. Adding a configurable field is one new row.
///
/// One parser contract: every parser is `fn(&str) -> Option<T>`, recognized
/// values only. A present-but-unparseable value leaves the field untouched —
/// the default on first load, the *current* value on a live override — so
/// enum typos and bool garbage degrade identically.
macro_rules! config_fields {
    ( $( $field:ident : $key:literal => $parser:path ),* $(,)? ) => {
        impl Config {
            /// Build from the flat key→value map of the KDL `plugin { ... }`
            /// block. Unlisted keys take the field default; unknown keys are
            /// ignored (forward-compatible).
            pub fn from_map(cfg: &BTreeMap<String, String>) -> Config {
                let mut config = Config::default();
                config.apply_overrides(cfg);
                // Load-only keys: outside the table, so `apply_overrides` never sees them.
                config.mini = cfg.get("mini").and_then(|v| parse_bool(v)).unwrap_or(false);
                config
            }

            /// Apply runtime overrides from a flat key→value map (e.g. parsed
            /// from a JSON pipe payload). Unknown keys are silently ignored;
            /// unrecognized values keep the current setting.
            pub fn apply_overrides(&mut self, kv: &BTreeMap<String, String>) {
                $( if let Some(v) = kv.get($key) {
                    if let Some(parsed) = $parser(v) {
                        self.$field = parsed;
                    }
                } )*
            }
        }
    };
}

config_fields! {
    naming:     "naming"     => NamingMode::from_config,
    density:    "density"    => Density::from_config,
    glyphs:     "glyphs"     => crate::status::GlyphSet::from_config,
    jump_hint:  "jump_hint"  => JumpHint::from_config,
    task_lines: "task_lines" => TaskLines::from_config,
    border:     "border"     => Border::from_config,
    header:              "header"              => parse_bool,
    session_tree:        "session_tree"        => parse_bool,
    autocompact:         "autocompact"         => parse_bool,
    tab_separator:       "tab_separator"       => parse_bool,
    show_mode:           "show_mode"           => parse_bool,
    spinner_fps:         "spinner_fps"         => parse_fps,
    min_spinner_fps:     "min_spinner_fps"     => parse_min_fps,
}

/// Flatten a JSON object of config overrides into the flat `BTreeMap<String,
/// String>` vocabulary `apply_overrides` consumes: string values pass through,
/// bools and numbers stringify, and nested/null values are dropped. Returns
/// `None` for non-JSON or a non-object payload. This is the wire-decoding sibling
/// of `from_map`/`apply_overrides`, kept here beside the parsers it feeds rather
/// than in the runtime — the runtime was otherwise the only module coupled to
/// `serde_json::Value`.
pub(crate) fn overrides_from_json(raw: &str) -> Option<BTreeMap<String, String>> {
    // Same pre-parse oversize rejection as the status pipe (`payload::parse`):
    // both pipes accept arbitrary broadcast input, and serde_json allocates a
    // full `Value` tree before we can inspect anything, so refuse over-cap
    // payloads up front rather than paying for them.
    if raw.len() > crate::payload::MAX_PAYLOAD_BYTES {
        return None;
    }
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    let obj = val.as_object()?;
    Some(
        obj.iter()
            .filter_map(|(k, v)| {
                let s = match v {
                    serde_json::Value::String(s) => Some(s.clone()),
                    serde_json::Value::Bool(b) => Some(if *b { "true" } else { "false" }.to_string()),
                    serde_json::Value::Number(n) => Some(n.to_string()),
                    _ => None,
                };
                s.map(|s| (k.clone(), s))
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_from_json_flattens_scalars_and_drops_the_rest() {
        let kv = overrides_from_json(r#"{"naming":"off","header":true,"density":1,"nested":{"x":1},"nul":null}"#)
            .expect("a JSON object yields Some");
        assert_eq!(kv.get("naming").map(String::as_str), Some("off"));
        assert_eq!(kv.get("header").map(String::as_str), Some("true"));
        assert_eq!(kv.get("density").map(String::as_str), Some("1"));
        assert!(!kv.contains_key("nested"), "nested objects are dropped");
        assert!(!kv.contains_key("nul"), "null is dropped");
        // Non-JSON and non-object payloads yield None (the runtime no-ops on these).
        assert!(overrides_from_json("not json").is_none());
        assert!(overrides_from_json("[1,2,3]").is_none());
    }

    #[test]
    fn overrides_from_json_rejects_oversized_payloads_before_parsing() {
        // Mirror of the status pipe's `MAX_PAYLOAD_BYTES` cap: an over-limit
        // config payload is dropped before serde_json allocates a Value tree.
        let over = format!(r#"{{"naming":"{}"}}"#, "x".repeat(crate::payload::MAX_PAYLOAD_BYTES));
        assert!(over.len() > crate::payload::MAX_PAYLOAD_BYTES, "sanity: fixture exceeds the cap");
        assert!(overrides_from_json(&over).is_none());
    }

    /// `mini` comes from the layout pane at load; a live override can't flip
    /// it, since the pane's width is the layout's.
    #[test]
    fn mini_is_read_at_load_only() {
        assert!(Config::from_map(&map(&[("mini", "true")])).mini);
        assert!(!Config::from_map(&map(&[])).mini);
        let mut c = Config::default();
        c.apply_overrides(&map(&[("mini", "true")]));
        assert!(!c.mini);
    }

    fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn empty_map_is_defaults() {
        let c = Config::from_map(&map(&[]));
        assert_eq!(c, Config::default());
        assert_eq!(c.naming, NamingMode::Managed);
        assert!(c.header);
        assert_eq!(c.glyphs, crate::status::GlyphSet::Plain);
    }

    #[test]
    fn parses_all_keys() {
        let c = Config::from_map(&map(&[("naming", "force"), ("header", "false"), ("glyphs", "nerd")]));
        assert_eq!(c.naming, NamingMode::Force);
        assert!(!c.header);
        assert_eq!(c.glyphs, crate::status::GlyphSet::Nerd);
    }

    #[test]
    fn glyphs_parses_and_defaults_to_plain() {
        assert_eq!(Config::from_map(&map(&[("glyphs", "nerd")])).glyphs, crate::status::GlyphSet::Nerd);
        // absent → default (Plain)
        assert_eq!(Config::from_map(&map(&[])).glyphs, crate::status::GlyphSet::Plain);
    }

    #[test]
    fn naming_is_case_insensitive_and_falls_back() {
        assert_eq!(Config::from_map(&map(&[("naming", "OFF")])).naming, NamingMode::Off);
        assert_eq!(Config::from_map(&map(&[("naming", "Force")])).naming, NamingMode::Force);
        // unknown value → default
        assert_eq!(Config::from_map(&map(&[("naming", "wat")])).naming, NamingMode::Managed);
    }

    #[test]
    fn bool_accepts_several_spellings() {
        for t in ["true", "1", "yes", "on", "ON", "Yes"] {
            assert!(Config::from_map(&map(&[("header", t)])).header);
        }
        for f in ["false", "0", "no", "off"] {
            assert!(!Config::from_map(&map(&[("header", f)])).header);
        }
        // garbage → default (true)
        assert!(Config::from_map(&map(&[("header", "maybe")])).header);
    }

    #[test]
    fn unknown_keys_ignored() {
        let c = Config::from_map(&map(&[("totally_unknown", "x"), ("naming", "off")]));
        assert_eq!(c.naming, NamingMode::Off);
        assert!(c.header);
    }

    #[test]
    fn border_parses_its_values_and_defaults_right() {
        assert_eq!(Config::from_map(&map(&[])).border, Border::Right);
        assert_eq!(Config::from_map(&map(&[("border", "LEFT")])).border, Border::Left);
        assert_eq!(Config::from_map(&map(&[("border", "none")])).border, Border::None);
        assert_eq!(Config::from_map(&map(&[("border", "off")])).border, Border::None);
        assert_eq!(Config::from_map(&map(&[("border", "top")])).border, Border::Right);
        let mut c = Config::from_map(&map(&[("border", "left")]));
        c.apply_overrides(&map(&[("border", "middle")]));
        assert_eq!(c.border, Border::Left, "a typo keeps the live value");
    }

    #[test]
    fn density_default_is_cards() {
        assert_eq!(Config::default().density, Density::Cards);
        // absent → Cards
        assert_eq!(Config::from_map(&map(&[])).density, Density::Cards);
    }

    #[test]
    fn density_parses_all_variants() {
        assert_eq!(Config::from_map(&map(&[("density", "compact")])).density, Density::Compact);
        assert_eq!(Config::from_map(&map(&[("density", "comfortable")])).density, Density::Comfortable);
        assert_eq!(Config::from_map(&map(&[("density", "cards")])).density, Density::Cards);
    }

    #[test]
    fn density_unknown_value_falls_back_to_cards() {
        assert_eq!(Config::from_map(&map(&[("density", "super-dense")])).density, Density::Cards);
        assert_eq!(Config::from_map(&map(&[("density", "")])).density, Density::Cards);
    }

    #[test]
    fn density_is_case_insensitive() {
        assert_eq!(Config::from_map(&map(&[("density", "COMPACT")])).density, Density::Compact);
        assert_eq!(Config::from_map(&map(&[("density", "Cards")])).density, Density::Cards);
    }

    #[test]
    fn apply_overrides_flips_two_fields_leaves_others_unchanged() {
        // Start from defaults: naming=Managed, density=Cards, header=true, glyphs=Plain
        let mut c = Config::default();
        let kv = map(&[("density", "cards"), ("naming", "managed")]);
        c.apply_overrides(&kv);
        // density must flip to Cards
        assert_eq!(c.density, Density::Cards);
        // naming stays Managed (was already Managed — value explicitly set)
        assert_eq!(c.naming, NamingMode::Managed);
        // header and glyphs must be unchanged
        assert!(c.header);
        assert_eq!(c.glyphs, crate::status::GlyphSet::Plain);
    }

    #[test]
    fn apply_overrides_unknown_key_ignored() {
        let mut c = Config::default();
        let kv = map(&[("totally_unknown_key", "something"), ("density", "compact")]);
        c.apply_overrides(&kv);
        assert_eq!(c.density, Density::Compact);
        // everything else is default
        assert_eq!(c.naming, NamingMode::Managed);
        assert!(c.header);
        assert_eq!(c.glyphs, crate::status::GlyphSet::Plain);
    }

    #[test]
    fn jump_hint_parses_and_defaults_to_hidden() {
        // Absent or unrecognized promises nothing — only the run-owned config (which binds Alt-1..9) may claim
        // the footer's alt-[n] jump hint.
        assert_eq!(Config::default().jump_hint, JumpHint::Hidden);
        assert!(!JumpHint::Hidden.shows());
        assert_eq!(Config::from_map(&map(&[])).jump_hint, JumpHint::Hidden);
        assert_eq!(Config::from_map(&map(&[("jump_hint", "alt-n")])).jump_hint, JumpHint::AltN);
        assert!(JumpHint::AltN.shows());
        assert_eq!(Config::from_map(&map(&[("jump_hint", "ALT-N")])).jump_hint, JumpHint::AltN);
        assert_eq!(Config::from_map(&map(&[("jump_hint", "banana")])).jump_hint, JumpHint::Hidden);
    }

    #[test]
    fn apply_overrides_all_four_fields() {
        let mut c = Config::default();
        let kv = map(&[("naming", "force"), ("density", "compact"), ("glyphs", "nerd"), ("header", "false")]);
        c.apply_overrides(&kv);
        assert_eq!(c.naming, NamingMode::Force);
        assert_eq!(c.density, Density::Compact);
        assert_eq!(c.glyphs, crate::status::GlyphSet::Nerd);
        assert!(!c.header);
    }

    #[test]
    fn naming_from_config_parses_all_variants() {
        assert_eq!(NamingMode::from_config("off"), Some(NamingMode::Off));
        assert_eq!(NamingMode::from_config("managed"), Some(NamingMode::Managed));
        assert_eq!(NamingMode::from_config("force"), Some(NamingMode::Force));
        // unknown → None (callers keep their current value)
        assert_eq!(NamingMode::from_config("wat"), None);
        // case-insensitive
        assert_eq!(NamingMode::from_config("OFF"), Some(NamingMode::Off));
        assert_eq!(NamingMode::from_config("Force"), Some(NamingMode::Force));
    }

    /// Same pin as `control::tests::documented_cmd_pipe_verbs_parse`: the pipe
    /// name users copy out of configuration.md must be the one we listen on.
    #[test]
    fn documented_config_pipe_name_matches() {
        let doc = include_str!("../../../docs/configuration.md");
        assert!(doc.contains(CONFIG_PIPE), "configuration.md must document the {CONFIG_PIPE} pipe by name");
    }

    #[test]
    fn apply_overrides_typo_never_clobbers_live_state() {
        // The property the single Option-parser contract exists to guarantee:
        // a typo'd value on the live config pipe leaves the current setting
        // alone instead of silently resetting it to the field default.
        let mut c = Config::default();
        c.apply_overrides(&map(&[("density", "compact"), ("naming", "off")]));
        assert_eq!(c.density, Density::Compact);
        assert_eq!(c.naming, NamingMode::Off);
        c.apply_overrides(&map(&[("density", "compct"), ("naming", "offf")]));
        assert_eq!(c.density, Density::Compact, "typo keeps the live value");
        assert_eq!(c.naming, NamingMode::Off, "typo keeps the live value");
    }

    #[test]
    fn from_map_agrees_with_apply_overrides_on_every_key() {
        // `from_map` is generated as "defaults, then apply_overrides", so both
        // config paths interpret every key identically by construction. Pin it
        // so a future hand-rewrite of either path can't silently let them drift
        // (the property the single `config_fields!` table exists to guarantee).
        let inputs = map(&[
            ("naming", "force"),
            ("density", "compact"),
            ("glyphs", "nerd"),
            ("header", "false"),
            ("min_spinner_fps", "2"),
            ("unknown_key", "ignored"),
        ]);
        let via_from_map = Config::from_map(&inputs);
        let mut via_apply = Config::default();
        via_apply.apply_overrides(&inputs);
        assert_eq!(via_from_map, via_apply);
    }

    /// The removed `ledger` option: an old config that still sets it loads
    /// and changes nothing, like any unknown key.
    #[test]
    fn retired_ledger_key_is_ignored() {
        for v in ["false", "true"] {
            assert_eq!(Config::from_map(&map(&[("ledger", v)])), Config::default(), "{v}");
            let mut c = Config::default();
            c.apply_overrides(&map(&[("ledger", v)]));
            assert_eq!(c, Config::default(), "{v}");
        }
    }

    #[test]
    fn task_lines_parse_and_default_to_lines() {
        assert_eq!(Config::default().task_lines, TaskLines::Lines);
        for (v, want) in [("lines", TaskLines::Lines), ("count", TaskLines::Count), ("off", TaskLines::Off)] {
            assert_eq!(Config::from_map(&map(&[("task_lines", v)])).task_lines, want, "{v}");
        }
        assert_eq!(Config::from_map(&map(&[("task_lines", "nope")])).task_lines, TaskLines::Lines);
    }

    #[test]
    fn session_tree_is_opt_in() {
        assert!(!Config::default().session_tree);
        assert!(Config::from_map(&map(&[("session_tree", "true")])).session_tree);
        assert!(!Config::from_map(&map(&[("session_tree", "garbage")])).session_tree);
    }

    #[test]
    fn autocompact_defaults_on() {
        assert!(Config::default().autocompact);
        assert!(!Config::from_map(&map(&[("autocompact", "false")])).autocompact);
        assert!(Config::from_map(&map(&[("autocompact", "garbage")])).autocompact);
        let mut c = Config::default();
        c.apply_overrides(&map(&[("autocompact", "false")]));
        assert!(!c.autocompact);
    }

    #[test]
    fn tab_separator_defaults_on_and_garbage_keeps_the_live_value() {
        assert!(Config::default().tab_separator);
        assert!(!Config::from_map(&map(&[("tab_separator", "false")])).tab_separator);
        assert!(Config::from_map(&map(&[("tab_separator", "garbage")])).tab_separator);
        let mut c = Config::default();
        c.apply_overrides(&map(&[("tab_separator", "false")]));
        assert!(!c.tab_separator, "the live override turns it off");
        c.apply_overrides(&map(&[("tab_separator", "garbage")]));
        assert!(!c.tab_separator, "garbage keeps the live value");
    }

    #[test]
    fn show_mode_is_opt_in_and_live_overridable() {
        assert!(!Config::default().show_mode);
        assert!(!Config::from_map(&map(&[])).show_mode, "absent → off");
        assert!(Config::from_map(&map(&[("show_mode", "true")])).show_mode);
        assert!(!Config::from_map(&map(&[("show_mode", "false")])).show_mode);
        assert!(!Config::from_map(&map(&[("show_mode", "garbage")])).show_mode);
        let mut c = Config::default();
        c.apply_overrides(&map(&[("show_mode", "true")]));
        assert!(c.show_mode, "the live override turns it on");
        c.apply_overrides(&map(&[("show_mode", "false")]));
        assert!(!c.show_mode, "and back off");
    }

    #[test]
    fn spinner_fps_defaults_on_and_clamps() {
        assert_eq!(Config::default().spinner_fps, DEFAULT_SPINNER_FPS);
        let fps = |v| Config::from_map(&map(&[("spinner_fps", v)])).spinner_fps;
        assert_eq!(fps("1"), 1, "opt-out: the plain 1 Hz tick");
        assert_eq!(fps("8"), 8);
        assert_eq!(fps("0"), 1, "0 clamps up, never 'no ticks'");
        assert_eq!(fps("999"), MAX_SPINNER_FPS);
        assert_eq!(fps("fast"), DEFAULT_SPINNER_FPS, "garbage keeps the default");
    }

    #[test]
    fn min_spinner_fps_is_unset_by_default_and_off_unsets_it() {
        assert_eq!(Config::default().min_spinner_fps, None);
        let fps = |v| Config::from_map(&map(&[("min_spinner_fps", v)])).min_spinner_fps;
        assert_eq!(fps("1"), Some(1));
        assert_eq!(fps("10"), Some(10));
        assert_eq!(fps("0"), Some(1), "clamped like `spinner_fps`: 0 is the slowest spin, not off");
        assert_eq!(fps("999"), Some(MAX_SPINNER_FPS));
        assert_eq!(fps("slow"), None, "garbage keeps the default");

        let mut c = Config::default();
        let mut set = |raw| {
            c.apply_overrides(&overrides_from_json(raw).unwrap());
            c.min_spinner_fps
        };
        assert_eq!(set(r#"{"min_spinner_fps":2}"#), Some(2));
        assert_eq!(set(r#"{"min_spinner_fps":"slow"}"#), Some(2), "garbage keeps the live value");
        assert_eq!(set(r#"{"min_spinner_fps":2.5}"#), Some(2), "so does a fraction");
        assert_eq!(set(r#"{"min_spinner_fps":"off"}"#), None);
        assert_eq!(set(r#"{"min_spinner_fps":"3"}"#), Some(3));
        assert_eq!(set(r#"{"min_spinner_fps":false}"#), None);
    }

    #[test]
    fn the_eased_rate_never_passes_spinner_fps_whatever_the_key_order() {
        let mut c = Config::default();
        assert_eq!(c.eased_fps(), None);
        c.apply_overrides(&map(&[("min_spinner_fps", "8")]));
        assert_eq!(c.eased_fps(), Some(DEFAULT_SPINNER_FPS));
        c.apply_overrides(&map(&[("spinner_fps", "10")]));
        assert_eq!(c.eased_fps(), Some(8), "the configured value was kept, not the capped one");
        c.apply_overrides(&map(&[("spinner_fps", "1")]));
        assert_eq!(c.eased_fps(), Some(1));
    }
}
