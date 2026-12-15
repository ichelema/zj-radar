//! Every color the sidebar paints, taken from the active Zellij theme.
//!
//! Two kinds of color, both read off [`ThemePalette`] (the host copy of
//! `ModeInfo.style.colors`, which rides every `ModeUpdate`):
//!
//! - *Status hues* ([`Hues`]): one foreground SGR per [`Role`], picked from
//!   the theme as-is (see [`ThemePalette::hues`] for the mapping). Until the
//!   first `ModeUpdate` lands they are the ANSI-16 codes of [`Role::ansi`]
//!   ([`Hues::default`]), which the terminal renders in its own palette.
//! - *Panel colors* ([`DerivedColors`]): the card surfaces and dim greys,
//!   truecolor and derived from a bg/fg pair so they sit correctly against
//!   whatever theme is in use. Sources, highest precedence first (resolved in
//!   `PluginRuntime`):
//!   1. the theme's `text_unselected` background/base, when both are
//!      truecolor and far enough apart ([`ThemePalette::surfaces`]);
//!   2. a pane's reported `default_bg`/`default_fg` (`PaneInfo`). Zellij
//!      fills these only on an OSC 10/11 from the pane's program or a layout
//!      override, so on most setups they are `null` (issue #85);
//!   3. the neutral-dark [`FALLBACK_BG`]/[`FALLBACK_FG`].

use crate::status::Role;

/// An (r, g, b) color triple — the vocabulary every derived color in this
/// module (and the renderer's truecolor escapes) is spelled in.
pub type Rgb = (u8, u8, u8);

/// Parse a hex color string (`"#rrggbb"` or `"rrggbb"`) into an (r, g, b) triple.
/// Returns `None` for anything that isn't exactly six hex digits (optionally
/// prefixed with `#`).
pub fn parse_hex(s: &str) -> Option<Rgb> {
    let h = s.strip_prefix('#').unwrap_or(s);
    if h.len() != 6 {
        return None;
    }
    // All-ASCII-hexdigit or bust: these strings arrive untrusted (the
    // terminal's reported default colors), and byte-slicing a multibyte char
    // below would panic on a non-boundary — a wasm panic blanks the rail.
    if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some((r, g, b))
}

/// Linear per-channel blend: t=0 → a, t=1 → b.
pub fn blend(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let ch = |ac: u8, bc: u8| (ac as f32 + (bc as f32 - ac as f32) * t).round().clamp(0.0, 255.0) as u8;
    (ch(a.0, b.0), ch(a.1, b.1), ch(a.2, b.2))
}

/// Surface + dim colors derived from the terminal's background/foreground.
///
/// The sidebar is a cohesive DARK PANEL: `rail_bg` is the panel base (a "crust"
/// one step darker than the terminal bg), and the three card surfaces form a
/// subtle ladder UP from it — so cards read as *barely-there* steps within the
/// panel rather than light-grey bars on a dark rail. Only `surface_active` ever
/// climbs above the terminal bg, so the focused card gently pops.
///
/// The status hues are separate: see [`Hues`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DerivedColors {
    /// The dark panel base — the whole sidebar column sits on this.
    pub rail_bg: Rgb,
    /// Card surface when idle (barely above the panel — idle recedes).
    pub surface_idle: Rgb,
    /// Card surface when an agent is running
    pub surface_agent: Rgb,
    /// Card surface when the row is active/focused (the only one brighter than bg).
    pub surface_active: Rgb,
    /// Card surface for the one-shot "ping" flash on a not-Pending → Pending
    /// flip — one step brighter than `surface_active`, so the glance-catcher
    /// outranks the focus tint for its brief window.
    pub surface_flash: Rgb,
    /// Strong dim: detail location / spinner line
    pub dim_strong: Rgb,
    /// Idle text dim: row name when idle
    pub idle_text: Rgb,
}

impl DerivedColors {
    /// Derive the panel ladder + dims from the terminal's bg/fg.
    ///
    /// The panel base recedes by darkening the terminal bg. The *depth* is
    /// polarity-aware: a deep crust on a dark terminal, but only a gentle step
    /// on a light one — darkening a near-white bg by 30% slaps a muddy mid-grey
    /// slab on the terminal and collapses the dims' contrast (which blend fg→bg).
    /// A gentle step keeps a light terminal's panel light, so its dark dims stay
    /// legible. The design requires "legible on light"; the dark path is
    /// unchanged (`dim_text_keeps_contrast_against_its_surface_in_both_polarities`).
    pub fn from_bg_fg(bg: Rgb, fg: Rgb) -> Self {
        let is_dark = luminance(bg) <= luminance(fg);
        let recede = if is_dark { 0.30 } else { 0.08 };
        let rail_bg = blend(bg, (0, 0, 0), recede);
        DerivedColors {
            rail_bg,
            // A ladder from the panel toward the terminal bg, so cards are subtle
            // steps. Only `surface_active` steps past bg (toward fg).
            surface_idle: blend(rail_bg, bg, 0.30),
            surface_agent: blend(rail_bg, bg, 0.72),
            surface_active: blend(bg, fg, 0.18),
            surface_flash: blend(bg, fg, 0.30),
            dim_strong: blend(fg, bg, 0.28),
            idle_text: blend(fg, bg, IDLE_TEXT_BLEND),
        }
    }
}

/// How far `idle_text` (and the theme's `Muted` hue) recedes from fg toward bg.
const IDLE_TEXT_BLEND: f32 = 0.45;

/// How far the line between two tabs (`Hues::tab_rule`) recedes from the
/// theme's text base toward its background: past `Muted`, so it reads as a
/// quieter line than the one between two sessions, on dark and light themes.
const TAB_RULE_BLEND: f32 = 0.90;

/// Minimum channel-sum distance between a theme palette's text base and its
/// background for the pair to stand in for the terminal's bg/fg. Below this
/// the pair can't say which side is the background (say, near-white text on
/// a near-white `text_unselected` background), so the polarity guess in
/// [`DerivedColors::from_bg_fg`] would be a coin flip and the next source is
/// the safer answer.
const MIN_PALETTE_CONTRAST: u32 = 192;

impl DerivedColors {
    /// Derive from the active Zellij theme's palette (`text_unselected`
    /// background → bg, base → fg), or `None` when the pair is too close to
    /// tell bg from fg (see [`MIN_PALETTE_CONTRAST`]). A theme's
    /// `text_unselected` background is its UI-chrome shade, a near neighbour
    /// of the terminal bg rather than the bg itself: close enough for a panel
    /// that is derived *from* the bg anyway.
    pub fn from_theme_palette(bg: Rgb, fg: Rgb) -> Option<Self> {
        (luminance(bg).abs_diff(luminance(fg)) >= MIN_PALETTE_CONTRAST).then(|| DerivedColors::from_bg_fg(bg, fg))
    }
}

/// Channel-sum luminance — a cheap brightness proxy, enough to tell a dark
/// terminal theme (bg darker than fg) from a light one.
fn luminance((r, g, b): Rgb) -> u32 {
    r as u32 + g as u32 + b as u32
}

/// Neutral-dark fallback used until the terminal reports its own colors. A
/// generic dark — NOT branded — so an unthemed/unreported terminal still gets a
/// reasonable dark panel.
pub const FALLBACK_BG: Rgb = (26, 27, 38);
pub const FALLBACK_FG: Rgb = (192, 202, 220);

impl Default for DerivedColors {
    fn default() -> Self {
        DerivedColors::from_bg_fg(FALLBACK_BG, FALLBACK_FG)
    }
}

/// One Zellij palette color (`PaletteColor`): truecolor, or an index into
/// the terminal's 256-color palette whose RGB the plugin cannot see.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeColor {
    Rgb(Rgb),
    Indexed(u8),
}

impl ThemeColor {
    fn rgb(self) -> Option<Rgb> {
        match self {
            ThemeColor::Rgb(rgb) => Some(rgb),
            ThemeColor::Indexed(_) => None,
        }
    }

    /// The SGR foreground parameters, without `ESC [` and `m`. Every index
    /// goes through `38;5`, low ones included: the theme names a 256-color
    /// slot, not an ANSI-16 role.
    fn fg_params(self) -> String {
        match self {
            ThemeColor::Rgb((r, g, b)) => format!("38;2;{r};{g};{b}"),
            ThemeColor::Indexed(n) => format!("38;5;{n}"),
        }
    }
}

/// The fields of Zellij's theme (`Styling`) the rail reads, each named after
/// its `Styling` path. `lib.rs` fills it by a plain field copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemePalette {
    /// `text_unselected.base`
    pub text_base: ThemeColor,
    /// `text_unselected.background`
    pub text_background: ThemeColor,
    /// `text_unselected.emphasis_0`
    pub text_emphasis_0: ThemeColor,
    /// `exit_code_error.base`
    pub error_base: ThemeColor,
    /// `exit_code_error.emphasis_0`
    pub error_emphasis_0: ThemeColor,
    /// `exit_code_success.base`
    pub success_base: ThemeColor,
    /// `exit_code_success.emphasis_3`: the theme's blue (Zellij fills it
    /// from a legacy palette's `blue`); blue-ish in 37 of the 44 built-in
    /// themes at a mid lightness that reads as text on dark and light alike.
    pub success_emphasis_3: ThemeColor,
}

impl ThemePalette {
    /// The status hues, one theme color per role, used as the theme gives
    /// them (no contrast guard):
    ///
    /// | Role | `Styling` field |
    /// |---|---|
    /// | `Error` | `exit_code_error.base` |
    /// | `Attention` | `text_unselected.emphasis_0` |
    /// | `Working` | `exit_code_error.emphasis_0` |
    /// | `Success` | `exit_code_success.base` |
    /// | `Accent` | `exit_code_success.emphasis_3` |
    /// | `Muted` | `text_unselected.base` receded toward `.background` |
    ///
    /// `Muted` blends base toward background by the `idle_text` factor when
    /// both are truecolor. Otherwise the blend has no RGB to work on, so it
    /// is `text_unselected.base` with the faint attribute (`2;38;5;N` or
    /// `2;38;2;r;g;b`). The tab line (`Hues::tab_rule`, not a status role)
    /// blends the same pair further, by [`TAB_RULE_BLEND`], and falls back to
    /// `Muted` the same way.
    pub fn hues(&self) -> Hues {
        let sgr = |c: ThemeColor| format!("\x1b[{}m", c.fg_params());
        let recede = |factor| match (self.text_base.rgb(), self.text_background.rgb()) {
            (Some(base), Some(bg)) => sgr(ThemeColor::Rgb(blend(base, bg, factor))),
            _ => format!("\x1b[2;{}m", self.text_base.fg_params()),
        };
        Hues {
            error: sgr(self.error_base),
            attention: sgr(self.text_emphasis_0),
            working: sgr(self.error_emphasis_0),
            success: sgr(self.success_base),
            muted: recede(IDLE_TEXT_BLEND),
            accent: sgr(self.success_emphasis_3),
            tab_rule: recede(TAB_RULE_BLEND),
        }
    }

    /// The panel colors from `text_unselected` background/base: `None` unless
    /// both are truecolor and pass [`DerivedColors::from_theme_palette`].
    pub fn surfaces(&self) -> Option<DerivedColors> {
        DerivedColors::from_theme_palette(self.text_background.rgb()?, self.text_base.rgb()?)
    }
}

/// The status hues the renderer paints with: one precomputed foreground SGR
/// per [`Role`]. [`Default`] is ANSI-16 ([`Role::ansi`]), the rail's colors
/// before the first `ModeUpdate`; [`ThemePalette::hues`] builds the rest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hues {
    error: String,
    attention: String,
    working: String,
    success: String,
    muted: String,
    accent: String,
    tab_rule: String,
}

impl Hues {
    pub fn sgr(&self, role: Role) -> &str {
        match role {
            Role::Error => &self.error,
            Role::Attention => &self.attention,
            Role::Working => &self.working,
            Role::Success => &self.success,
            Role::Muted => &self.muted,
            Role::Accent => &self.accent,
        }
    }

    /// The line between two tabs: `Muted` receded further toward the
    /// background (`ThemePalette::hues`), or `Muted` itself without RGB.
    pub fn tab_rule(&self) -> &str {
        &self.tab_rule
    }
}

impl Default for Hues {
    fn default() -> Self {
        let ansi = |r: Role| r.ansi().to_string();
        Hues {
            error: ansi(Role::Error),
            attention: ansi(Role::Attention),
            working: ansi(Role::Working),
            success: ansi(Role::Success),
            muted: ansi(Role::Muted),
            accent: ansi(Role::Accent),
            tab_rule: ansi(Role::Muted),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blend_at_zero_returns_a() {
        let a = (10u8, 20u8, 30u8);
        let b = (100u8, 150u8, 200u8);
        assert_eq!(blend(a, b, 0.0), a);
    }

    #[test]
    fn blend_at_one_returns_b() {
        let a = (10u8, 20u8, 30u8);
        let b = (100u8, 150u8, 200u8);
        assert_eq!(blend(a, b, 1.0), b);
    }

    #[test]
    fn blend_at_half_returns_midpoint() {
        let a = (0u8, 0u8, 0u8);
        let b = (100u8, 200u8, 50u8);
        let mid = blend(a, b, 0.5);
        assert_eq!(mid.0, 50);
        assert_eq!(mid.1, 100);
        assert_eq!(mid.2, 25);
    }

    // ── parse_hex ──

    #[test]
    fn parse_hex_with_hash() {
        assert_eq!(parse_hex("#1a1b26"), Some((0x1a, 0x1b, 0x26)));
    }

    #[test]
    fn parse_hex_without_hash() {
        assert_eq!(parse_hex("c0cadc"), Some((0xc0, 0xca, 0xdc)));
    }

    #[test]
    fn parse_hex_uppercase() {
        assert_eq!(parse_hex("#FF00AA"), Some((255, 0, 170)));
    }

    #[test]
    fn parse_hex_bad_input_is_none() {
        assert_eq!(parse_hex(""), None);
        assert_eq!(parse_hex("#fff"), None); // too short
        assert_eq!(parse_hex("#1a1b2"), None); // 5 digits
        assert_eq!(parse_hex("#1a1b266"), None); // 7 digits
        assert_eq!(parse_hex("#gggggg"), None); // non-hex
        assert_eq!(parse_hex("rgb(1,2,3)"), None);
        // Non-ASCII input that is exactly 6 BYTES long: byte-slicing &h[0..2]
        // would land mid-char and panic ("not a char boundary") — and a wasm
        // panic blanks the rail. These values arrive straight from the
        // terminal's reported default_bg/default_fg, so they are untrusted.
        assert_eq!(parse_hex("aébcd"), None); // 5 chars, 6 bytes ('é' is 2)
        assert_eq!(parse_hex("#aébcd"), None);
        assert_eq!(parse_hex("ＡＢ"), None); // 2 fullwidth chars, 6 bytes
    }

    fn lum(c: Rgb) -> u32 {
        c.0 as u32 + c.1 as u32 + c.2 as u32
    }

    #[test]
    fn dim_text_keeps_contrast_against_its_surface_in_both_polarities() {
        // The truecolor dims (idle row name / detail line) must stay legible
        // against the card surface they sit on, whether the terminal is dark or
        // light. The design requires "legible on light"; a fixed dark-panel
        // derivation darkens a near-white terminal into a muddy mid-grey slab,
        // collapsing the contrast. Channel-sum luminance distance is a coarse but
        // stable proxy — the dark path clears this comfortably.
        const MIN_DELTA: u32 = 250;
        let check = |bg, fg, who: &str| {
            let d = DerivedColors::from_bg_fg(bg, fg);
            let delta = lum(d.surface_idle).abs_diff(lum(d.idle_text));
            assert!(
                delta >= MIN_DELTA,
                "{who}: idle-name contrast {delta} < {MIN_DELTA} \
                 (surface {:?}, text {:?})",
                d.surface_idle,
                d.idle_text
            );
        };
        check((26, 27, 38), (192, 202, 220), "dark");
        check((250, 250, 250), (40, 40, 40), "light");
    }

    #[test]
    fn rail_bg_is_darker_than_terminal_bg() {
        // The panel base is a "crust" one step darker than the terminal bg.
        let d = DerivedColors::from_bg_fg(FALLBACK_BG, FALLBACK_FG);
        assert!(lum(d.rail_bg) < lum(FALLBACK_BG), "rail_bg {:?} must be darker than bg {:?}", d.rail_bg, FALLBACK_BG);
    }

    #[test]
    fn surface_ladder_is_ordered_up_from_rail() {
        // Cards are subtle steps UP from the dark panel: rail_bg ≤ idle < agent,
        // and the active card is the only one brighter than the terminal bg.
        let d = DerivedColors::from_bg_fg(FALLBACK_BG, FALLBACK_FG);
        assert!(
            lum(d.rail_bg) <= lum(d.surface_idle),
            "idle {:?} must sit at or above rail_bg {:?}",
            d.surface_idle,
            d.rail_bg
        );
        assert!(
            lum(d.surface_idle) < lum(d.surface_agent),
            "agent {:?} must be brighter than idle {:?}",
            d.surface_agent,
            d.surface_idle
        );
        assert!(
            lum(d.surface_active) > lum(FALLBACK_BG),
            "active {:?} must be brighter than terminal bg {:?}",
            d.surface_active,
            FALLBACK_BG
        );
        assert!(
            lum(d.surface_flash) > lum(d.surface_active),
            "flash {:?} must be one step brighter than active {:?} — it's the glance-catcher",
            d.surface_flash,
            d.surface_active
        );
    }

    #[test]
    fn dims_are_between_fg_and_bg() {
        let bg = FALLBACK_BG;
        let fg = FALLBACK_FG;
        let d = DerivedColors::from_bg_fg(bg, fg);
        // dims blend fg toward bg, so they should be dimmer than fg but brighter than bg
        let l_bg = lum(bg);
        let l_fg = lum(fg);
        for &dim in &[d.dim_strong, d.idle_text] {
            let l = lum(dim);
            assert!(l > l_bg, "dim {:?} not brighter than bg", dim);
            assert!(l < l_fg, "dim {:?} not dimmer than fg", dim);
        }
    }

    // ── from_theme_palette ──

    #[test]
    fn theme_palette_light_theme_takes_the_light_path() {
        // catppuccin-latte's text_unselected (background, base): the rail must
        // follow it to the light derivation, not the dark fallback (#85).
        let d = DerivedColors::from_theme_palette((220, 224, 232), (76, 79, 105)).expect("legible pair");
        assert_eq!(d, DerivedColors::from_bg_fg((220, 224, 232), (76, 79, 105)));
        assert!(lum(d.rail_bg) > lum(FALLBACK_BG) * 3, "light theme keeps a light panel, got {:?}", d.rail_bg);
    }

    #[test]
    fn theme_palette_dark_theme_derives_from_its_colors() {
        // catppuccin-frappe
        let d = DerivedColors::from_theme_palette((41, 44, 60), (198, 208, 245)).expect("legible pair");
        assert_eq!(d, DerivedColors::from_bg_fg((41, 44, 60), (198, 208, 245)));
        assert_ne!(d, DerivedColors::default());
    }

    #[test]
    fn theme_palette_without_contrast_is_rejected() {
        // Near-white base on a near-white background (channel sums 702 vs
        // 756): polarity is unknowable, so fall through to the next source.
        assert_eq!(DerivedColors::from_theme_palette((231, 234, 237), (252, 252, 252)), None);
        assert_eq!(DerivedColors::from_theme_palette((40, 40, 40), (40, 40, 40)), None);
    }

    // ── ThemePalette → Hues / surfaces ──

    fn rgb_palette() -> ThemePalette {
        ThemePalette {
            text_base: ThemeColor::Rgb((200, 200, 200)),
            text_background: ThemeColor::Rgb((20, 20, 20)),
            text_emphasis_0: ThemeColor::Rgb((250, 150, 50)),
            success_emphasis_3: ThemeColor::Rgb((180, 120, 240)),
            error_base: ThemeColor::Rgb((240, 80, 90)),
            error_emphasis_0: ThemeColor::Rgb((230, 200, 60)),
            success_base: ThemeColor::Rgb((90, 210, 120)),
        }
    }

    #[test]
    fn truecolor_palette_maps_every_role_to_its_styling_field() {
        let hues = rgb_palette().hues();
        assert_eq!(hues.sgr(Role::Error), "\x1b[38;2;240;80;90m");
        assert_eq!(hues.sgr(Role::Attention), "\x1b[38;2;250;150;50m");
        assert_eq!(hues.sgr(Role::Working), "\x1b[38;2;230;200;60m");
        assert_eq!(hues.sgr(Role::Success), "\x1b[38;2;90;210;120m");
        assert_eq!(hues.sgr(Role::Accent), "\x1b[38;2;180;120;240m");
        // Muted recedes like `idle_text`: blend((200,200,200), (20,20,20), 0.45) = 119.
        assert_eq!(hues.sgr(Role::Muted), "\x1b[38;2;119;119;119m");
        // The tab line recedes further: blend((200,200,200), (20,20,20), 0.90) = 38.
        assert_eq!(hues.tab_rule(), "\x1b[38;2;38;38;38m");
    }

    /// "Darker" means nearer the background on a light theme too: the tab
    /// line sits closer to the theme background than `Muted` does.
    #[test]
    fn tab_rule_sits_nearer_the_background_than_muted_on_dark_and_light_themes() {
        let channel = |sgr: &str| -> i32 { sgr.trim_end_matches('m').rsplit(';').next().unwrap().parse().unwrap() };
        for (base, bg) in [(200u8, 20u8), (40, 240)] {
            let p = ThemePalette {
                text_base: ThemeColor::Rgb((base, base, base)),
                text_background: ThemeColor::Rgb((bg, bg, bg)),
                ..rgb_palette()
            };
            let hues = p.hues();
            let dist = |sgr: &str| (channel(sgr) - i32::from(bg)).abs();
            assert!(dist(hues.tab_rule()) < dist(hues.sgr(Role::Muted)), "base {base} bg {bg}");
        }
    }

    #[test]
    fn indexed_palette_maps_every_role_to_256_color_sgr() {
        let p = ThemePalette {
            text_base: ThemeColor::Indexed(7),
            text_background: ThemeColor::Indexed(0),
            text_emphasis_0: ThemeColor::Indexed(9),
            success_emphasis_3: ThemeColor::Indexed(5),
            error_base: ThemeColor::Indexed(1),
            error_emphasis_0: ThemeColor::Indexed(3),
            success_base: ThemeColor::Indexed(2),
        };
        let hues = p.hues();
        // Low indexes stay `38;5;n`, never folded back to ANSI-16 codes.
        assert_eq!(hues.sgr(Role::Error), "\x1b[38;5;1m");
        assert_eq!(hues.sgr(Role::Attention), "\x1b[38;5;9m");
        assert_eq!(hues.sgr(Role::Working), "\x1b[38;5;3m");
        assert_eq!(hues.sgr(Role::Success), "\x1b[38;5;2m");
        assert_eq!(hues.sgr(Role::Accent), "\x1b[38;5;5m");
        assert_eq!(hues.sgr(Role::Muted), "\x1b[2;38;5;7m", "no RGB to blend: faint base");
        assert_eq!(hues.tab_rule(), hues.sgr(Role::Muted), "no RGB to blend: the tab line is Muted");
        assert_eq!(p.surfaces(), None, "indexed colors carry no RGB to derive a panel from");
    }

    #[test]
    fn muted_is_faint_truecolor_base_when_only_the_background_is_indexed() {
        let p = ThemePalette { text_background: ThemeColor::Indexed(0), ..rgb_palette() };
        assert_eq!(p.hues().sgr(Role::Muted), "\x1b[2;38;2;200;200;200m");
        assert_eq!(p.surfaces(), None);
    }

    #[test]
    fn default_hues_are_the_ansi16_role_codes() {
        let hues = Hues::default();
        for role in [Role::Error, Role::Attention, Role::Working, Role::Success, Role::Muted, Role::Accent] {
            assert_eq!(hues.sgr(role), role.ansi(), "{role:?}");
        }
        assert_eq!(hues.tab_rule(), Role::Muted.ansi());
    }

    #[test]
    fn palette_surfaces_come_from_text_unselected_background_and_base() {
        assert_eq!(rgb_palette().surfaces(), DerivedColors::from_theme_palette((20, 20, 20), (200, 200, 200)));
        assert!(rgb_palette().surfaces().is_some());
    }

    #[test]
    fn default_derives_from_neutral_fallback() {
        // The fallback theme matches deriving from the neutral-dark bg/fg.
        let d = DerivedColors::default();
        let expected = DerivedColors::from_bg_fg(FALLBACK_BG, FALLBACK_FG);
        assert_eq!(d.rail_bg, expected.rail_bg);
        assert_eq!(d.surface_active, expected.surface_active);
    }
}
