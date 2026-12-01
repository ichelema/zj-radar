//! Pure Zellij-layout intelligence for `setup`/`run`: the canonical rail
//! fragments, layout analysis, the tailored snippet, and the injection transform.

/// The `default_tab_template` block (indented for nesting inside `layout {}`).
pub(crate) const DEFAULT_TAB_TEMPLATE: &str = r#"    default_tab_template {
        pane split_direction="vertical" {
            pane size=32 borderless=true {
                plugin location="radar"
            }
            pane size=5 borderless=true {
                plugin location="radar" {
                    mini true
                }
            }
            children
        }
        pane size=2 borderless=true {
            plugin location="zellij:status-bar"
        }
    }"#;

/// The `new_tab_template` block (indented for nesting inside `layout {}`).
pub(crate) const NEW_TAB_TEMPLATE: &str = r#"    new_tab_template {
        pane split_direction="vertical" {
            pane size=32 borderless=true {
                plugin location="radar"
            }
            pane size=5 borderless=true {
                plugin location="radar" {
                    mini true
                }
            }
            pane focus=true
        }
        pane size=2 borderless=true {
            plugin location="zellij:status-bar"
        }
    }"#;

/// The `tab_template name="ui"` block (indented for nesting inside `layout {}`).
pub(crate) const RAIL_UI_TEMPLATE: &str = r#"    tab_template name="ui" {
        pane split_direction="vertical" {
            pane size=32 borderless=true {
                plugin location="radar"
            }
            pane size=5 borderless=true {
                plugin location="radar" {
                    mini true
                }
            }
            children
        }
        pane size=2 borderless=true {
            plugin location="zellij:status-bar"
        }
    }"#;

/// The three `swap_tiled_layout` blocks (indented for nesting inside `layout {}`).
pub(crate) const SWAP_BLOCKS: &str = r#"    swap_tiled_layout name="vertical" {
        ui max_panes=5 {
            pane split_direction="vertical" {
                pane
                pane { children; }
            }
        }
        ui max_panes=8 {
            pane split_direction="vertical" {
                pane { children; }
                pane { pane; pane; pane; pane; }
            }
        }
        ui max_panes=12 {
            pane split_direction="vertical" {
                pane { children; }
                pane { pane; pane; pane; pane; }
                pane { pane; pane; pane; pane; }
            }
        }
    }

    swap_tiled_layout name="horizontal" {
        ui max_panes=4 {
            pane
            pane
        }
        ui max_panes=8 {
            pane {
                pane split_direction="vertical" { children; }
                pane split_direction="vertical" { pane; pane; pane; pane; }
            }
        }
        ui max_panes=12 {
            pane {
                pane split_direction="vertical" { children; }
                pane split_direction="vertical" { pane; pane; pane; pane; }
                pane split_direction="vertical" { pane; pane; pane; pane; }
            }
        }
    }

    swap_tiled_layout name="stacked" {
        ui min_panes=5 {
            pane split_direction="vertical" {
                pane
                pane stacked=true { children; }
            }
        }
    }"#;

/// The full rail layout (3 templates + swaps), assembled from the canonical
/// fragments. Kept byte-equal to `run_assets/radar.kdl`, which `run` embeds
/// directly; the drift-guard test enforces this.
pub(crate) fn full_layout() -> String {
    format!(
        "layout {{\n{DEFAULT_TAB_TEMPLATE}\n\n{NEW_TAB_TEMPLATE}\n\n{RAIL_UI_TEMPLATE}\n\n{SWAP_BLOCKS}\n\n    tab focus=true {{\n        pane\n    }}\n}}\n"
    )
}

/// Every byte-shape `setup` has written whole via `create_full_layout`: the
/// current [`full_layout`] plus historical variants. Uninstall recognizes a
/// marker-less layout as setup-authored by byte-equality against this set —
/// matching only the CURRENT shape would strand every older-CLI-created
/// layout on a dead `radar` alias after the alias strip. v0.1.3 named the
/// starter tab "shell" (removed in 0.1.4: an explicitly named tab reads as a
/// manual rename to the plugin's TabNamer and permanently disables smart
/// naming). Versions before the mini rail wrote no mini pane; the first ones
/// with it wrote a `size=4` mini, before the `│` border took a column.
pub(crate) fn setup_authored_layouts() -> [String; 6] {
    let current = full_layout();
    let mini = "            pane size=5 borderless=true {\n                plugin location=\"radar\" {\n                    mini true\n                }\n            }\n";
    let pre_mini = current.replace(mini, "");
    let mini_4 = current.replace("pane size=5 borderless=true {", "pane size=4 borderless=true {");
    let shell = |layout: &str| layout.replace("    tab focus=true {", "    tab name=\"shell\" focus=true {");
    // The v0.1.3 form keeps its upgraded twins (`add_mini`) so `--uninstall` still deletes them.
    [shell(&current), shell(&mini_4), shell(&pre_mini), current, mini_4, pre_mini]
}

/// Facts inferred from a raw layout string by pure substring scanning.
#[derive(Default)]
pub(crate) struct LayoutFacts {
    pub has_default_template: bool,
    pub has_swaps: bool,
    pub has_top_bar: bool,
    pub has_rail: bool,
    pub has_children_anchor: bool,
}

/// Analyze a raw KDL layout string and return its structural facts.
/// No parsing — substring/word scanning only.
pub(crate) fn analyze(layout: &str) -> LayoutFacts {
    LayoutFacts {
        has_default_template: layout.contains("default_tab_template"),
        has_swaps: layout.contains("swap_tiled_layout"),
        has_top_bar: layout.contains("zellij:tab-bar") || layout.contains("zellij:compact-bar"),
        has_rail: layout.contains(WRAP_BEGIN)
            || layout.contains(BLOCK_BEGIN)
            || layout
                .split("plugin location=\"")
                .skip(1)
                .any(|rest| rest.split('"').next().is_some_and(is_radar_location)),
        has_children_anchor: layout.split_whitespace().any(|tok| tok == "children" || tok.starts_with("children;")),
    }
}

/// Generate a situation-aware snippet for the user to paste into their Zellij
/// layout. If the rail is already present, returns a short "already integrated"
/// message. Otherwise assembles the minimal paste block from the canonical
/// fragments, annotated with notes about the user's specific situation.
pub(crate) fn tailored_snippet(facts: &LayoutFacts) -> String {
    if facts.has_rail {
        return "// already integrated, nothing to paste.".to_string();
    }

    let mut lines: Vec<&str> = Vec::new();

    // Situation notes go first so the user sees them before the paste block.
    if facts.has_top_bar {
        lines.push("// Note: the rail includes a status bar — replace your existing top bar pane.");
    }
    if facts.has_swaps {
        lines.push("// Note: swap layouts already present — route each entry through the \"ui\"");
        lines.push("// template below (`ui max_panes=N { ... }`), or Alt+[ / Alt+] cycling will");
        lines.push("// swap to layouts without the rail. See docs/troubleshooting.md.");
    } else {
        lines.push("// Note: swap layouts included below (enables Alt+] cycling between layouts).");
    }

    lines.push(DEFAULT_TAB_TEMPLATE);
    lines.push("");
    lines.push(NEW_TAB_TEMPLATE);
    lines.push("");
    lines.push(RAIL_UI_TEMPLATE);

    if !facts.has_swaps {
        lines.push("");
        lines.push(SWAP_BLOCKS);
    }

    lines.join("\n")
}

/// Marker pair fencing the rail split that *replaces* the `children` anchor.
/// `uninstall` COLLAPSES a wrap region back to a bare `children` token, so the
/// original anchor is restored exactly. Distinct from the block markers so the
/// two regions can be reversed differently.
const WRAP_BEGIN: &str = "// zj-radar:wrap begin";
const WRAP_END: &str = "// zj-radar:wrap end";

/// Marker pair fencing the *appended* additions (the `ui` template, the swap
/// blocks, and any added `new_tab_template`). `uninstall` DELETES a block region
/// entirely — these are pure insertions with no original content underneath.
const BLOCK_BEGIN: &str = "// zj-radar:block begin";
const BLOCK_END: &str = "// zj-radar:block end";

/// The rail vertical-split that wraps a tab's `children` anchor. Single source
/// of truth for the wrap shape — the full rail pane, the mini rail pane right
/// after it, and the `children` anchor they guard. It contains EXACTLY one
/// `children` token and adds no panes besides the two rail panes, so the splice
/// replaces only the anchor (never engulfing a user's status bar) and
/// `uninstall` can collapse the whole region back to that lone `children`.
/// Lines are joined and re-indented to the anchor's column at splice time.
const RAIL_PANE_WRAP: &[&str] = &[
    "pane split_direction=\"vertical\" {", "    pane size=32 borderless=true {", "        plugin location=\"radar\"",
    "    }", "    pane size=5 borderless=true {", "        plugin location=\"radar\" {", "            mini true",
    "        }", "    }", "    children", "}",
];

/// The mini rail pane, as inserted after an already-injected full rail pane.
const MINI_PANE: [&str; 5] =
    ["pane size=5 borderless=true {", "    plugin location=\"radar\" {", "        mini true", "    }", "}"];

/// Why an `inject` call declined to transform a layout. Injection is
/// fail-closed: any uncertainty about a layout's shape returns a `Refusal`
/// rather than risking a mangled config.
#[derive(Debug)]
pub(crate) enum Refusal {
    /// The layout is not valid KDL — the `kdl` parser rejected it.
    Unparseable(String),
    /// The layout parsed, but its shape isn't one we know how to transform
    /// safely (no `default_tab_template` and no top-level `children` anchor).
    Unrecognized(String),
}

/// Conservatively inject the rail into a user's Zellij layout.
///
/// Strategy: locate the `children` anchor via the KDL parser, then splice text
/// by byte offset so the rest of the file keeps its exact formatting. Two
/// distinct marker kinds let `uninstall` be a true inverse:
///   * WRAP markers (`// zj-radar:wrap …`) fence the split that *replaces* the
///     `children` anchor — `uninstall` collapses them back to a bare `children`.
///   * BLOCK markers (`// zj-radar:block …`) fence the *appended* additions —
///     `uninstall` deletes them entirely.
///
/// Fail-closed: an unparseable layout or an unrecognized shape returns a
/// `Refusal`; we never edit on uncertainty.
pub(crate) fn inject(layout: &str, facts: &LayoutFacts) -> Result<String, Refusal> {
    // Already integrated — exact no-op. This is what makes re-injection
    // idempotent: a second pass sees `has_rail` and returns the input verbatim.
    if facts.has_rail {
        return Ok(layout.to_string());
    }

    let doc = layout.parse::<kdl::KdlDocument>().map_err(|e| Refusal::Unparseable(e.to_string()))?;

    // Shape gate: the transform needs a template or a `children` anchor to wrap.
    // `analyze` already scanned for both; if neither is present this isn't a
    // shape we touch — fail-closed. (Checked post-parse so a malformed layout
    // is reported as `Unparseable`, not `Unrecognized`.)
    if !facts.has_children_anchor && !facts.has_default_template {
        return Err(Refusal::Unrecognized("no `default_tab_template` or `children` anchor to wrap".into()));
    }

    // The transform only knows the `layout { ... }` shape.
    let layout_node = doc
        .nodes()
        .iter()
        .find(|n| n.name().value() == "layout")
        .ok_or_else(|| Refusal::Unrecognized("no top-level `layout` node".into()))?;
    let body = layout_node.children().ok_or_else(|| Refusal::Unrecognized("`layout` has no body".into()))?;

    // We require a recognized shape: a `default_tab_template` whose body holds a
    // `children` anchor, or a top-level `children` anchor directly in `layout`.
    // Anything else (e.g. a hand-tiled tab) is refused — fail-closed.
    let anchor = body
        .nodes()
        .iter()
        .find(|n| n.name().value() == "default_tab_template")
        .and_then(|n| n.children())
        .and_then(find_children_anchor)
        .or_else(|| find_children_anchor(body))
        .ok_or_else(|| {
            Refusal::Unrecognized("no `default_tab_template` or top-level `children` anchor to wrap".into())
        })?;

    // Byte ranges to splice. KDL spans index into the original source, so we
    // can edit text directly and preserve every other byte.
    let anchor_span = anchor.span();
    let anchor_start = anchor_span.offset();
    let anchor_end = anchor_start + anchor_span.len();

    // The anchor's indentation = the run of spaces/tabs preceding it on its line.
    let indent = line_indent(layout, anchor_start);

    // The layout's closing `}` is the last byte of the layout node's span.
    let layout_span = layout_node.span();
    let close_brace = layout_span.offset() + layout_span.len() - 1;
    debug_assert_eq!(&layout[close_brace..close_brace + 1], "}");

    // 1. Wrap the `children` anchor in the rail vertical split, re-indented to
    //    the anchor's column. Reuses the canonical `RAIL_PANE_WRAP`, which holds
    //    exactly one `children` token and no sibling panes — so this replaces
    //    only the anchor and never engulfs an adjacent user pane (e.g. a status
    //    bar). Fenced with WRAP markers so `uninstall` can collapse it back to a
    //    bare `children`. The first line replaces the anchor in place (already at
    //    the right column); the rest are indented to the anchor.
    let wrap = indent_block(&wrap_fenced_lines(RAIL_PANE_WRAP), &indent);

    // 2. Assemble the additions appended before the closing brace: the `ui`
    //    template, the swap blocks, and a `new_tab_template` when absent. Fenced
    //    with BLOCK markers (pure insertions; `uninstall` deletes them whole).
    //
    //    Swap blocks are added ONLY when the layout has none of its own:
    //    appending ours next to existing `swap_tiled_layout` nodes would
    //    duplicate names AND leave the user's rail-less swaps in the Alt+[ ]
    //    cycle — swapping would silently pop the rail, the exact failure the
    //    `ui` template exists to prevent. We never rewrite swap bodies we
    //    didn't author (fail-closed), so with existing swaps the fix is the
    //    user's one-word edit: route each entry through the `ui` template we
    //    still inject (inert until referenced). The caller prints that
    //    guidance; docs/troubleshooting.md carries the full story.
    let mut additions =
        if facts.has_swaps { RAIL_UI_TEMPLATE.to_string() } else { format!("{RAIL_UI_TEMPLATE}\n\n{SWAP_BLOCKS}") };
    if !body.nodes().iter().any(|n| n.name().value() == "new_tab_template") {
        additions = format!("{NEW_TAB_TEMPLATE}\n\n{additions}");
    }
    let additions = block_fence(&additions);

    // Rebuild the source around the two edit points: replace the anchor with
    // the wrap, and insert the additions just before the closing brace. Both
    // offsets index the original `layout`, so a single forward pass is correct.
    let mut out = String::with_capacity(layout.len() + wrap.len() + additions.len() + 32);
    out.push_str(&layout[..anchor_start]);
    out.push_str(&wrap);
    // The wrap ends with the `// zj-radar:wrap end` marker comment, so any text
    // still on the anchor's own line (e.g. the closing `}` of an inline
    // `default_tab_template { children }`) would be commented out. Break it
    // onto its own line at the anchor's indentation.
    let rest = &layout[anchor_end..close_brace];
    let rest_first_line = rest.split('\n').next().unwrap_or("");
    if !rest_first_line.trim().is_empty() {
        out.push('\n');
        out.push_str(&indent);
    }
    out.push_str(rest);
    out.push('\n');
    out.push_str(&additions);
    out.push('\n');
    out.push_str(&layout[close_brace..]);

    // Fail-closed backstop: the splice is text-level, so any layout shape the
    // offsets above mis-model must surface as a refusal, never as a corrupt
    // file. Re-parse with the same (v1-fallback) parser Zellij's dialect needs.
    if let Err(e) = out.parse::<kdl::KdlDocument>() {
        return Err(Refusal::Unrecognized(format!(
            "injected result failed to re-parse ({e}); refusing to write — \
             add the rail pane manually (see docs/install.md)"
        )));
    }
    Ok(out)
}

use std::collections::BTreeMap;

/// A sibling as `add_mini`'s pairing walk sees it.
#[derive(Clone, Copy)]
enum Sibling {
    Full(usize),
    Mini,
    Other,
}

/// A plugin `location` that loads zj-radar: the alias, or the wasm itself (a
/// rail pane can name the file instead of going through
/// `plugins { radar location="file:…" }`).
fn is_radar_location(location: &str) -> bool {
    location == "radar" || location.ends_with(crate::WASM_FILE_NAME)
}

fn is_radar_plugin(plugin: &kdl::KdlNode) -> bool {
    plugin.name().value() == "plugin"
        && plugin.get("location").and_then(|entry| entry.as_string()).is_some_and(is_radar_location)
}

fn plugin_mini_enabled(plugin: &kdl::KdlNode) -> bool {
    // Zellij 0.46 processes properties first, then child nodes in order.
    // Match the plugin's `config::parse_bool` on the resulting value.
    let truthy = |value: &str| matches!(value.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes" | "on");
    if let Some(mini) =
        plugin.children().and_then(|children| children.nodes().iter().rfind(|node| node.name().value() == "mini"))
    {
        let value = mini.entries().first().map(|entry| entry.value());
        return match value {
            Some(kdl::KdlValue::Bool(enabled)) => *enabled,
            Some(kdl::KdlValue::Integer(number)) => *number == 1,
            Some(kdl::KdlValue::String(text)) => truthy(text),
            _ => mini.children().is_some_and(|children| truthy(&children.to_string())),
        };
    }
    // Properties use KDL v1's value Display, which retains string quotes
    // and integer radix (unlike Zellij's scalar conversion for children).
    plugin
        .entries()
        .iter()
        .rfind(|entry| entry.name().is_some_and(|key| key.repr().unwrap_or(key.value()) == "mini"))
        .is_some_and(|entry| {
            entry.value().as_bool() == Some(true)
                || (entry.value().as_integer() == Some(1)
                    && !entry.format().is_some_and(|format| format.value_repr.contains(['x', 'o', 'b'])))
        })
}

fn is_mini(node: &kdl::KdlNode) -> bool {
    node.name().value() == "pane"
        && node.children().is_some_and(|children| {
            children.nodes().iter().any(|plugin| is_radar_plugin(plugin) && plugin_mini_enabled(plugin))
        })
}

fn is_rail(node: &kdl::KdlNode) -> bool {
    node.name().value() == "pane"
        && node.children().is_some_and(|children| children.nodes().iter().any(is_radar_plugin))
}

// Disabled nodes live in formatting, not the AST. Reparse each candidate
// in its original comment context so ordinary comments cannot become nodes.
fn collect_disabled_minis(gap: &str, siblings: &mut Vec<Sibling>) {
    for (offset, _) in gap.match_indices("/-") {
        let mut fragment = gap.to_owned();
        fragment.replace_range(offset..offset + 2, "  ");
        if fragment.parse::<kdl::KdlDocument>().is_ok_and(|doc| doc.nodes().iter().any(is_mini)) {
            siblings.push(Sibling::Mini);
        }
    }
}

fn collect_unpaired(doc: &kdl::KdlDocument, canonical: &BTreeMap<usize, (usize, &str)>, result: &mut Vec<usize>) {
    let mut siblings = Vec::new();
    if let Some(format) = doc.format() {
        collect_disabled_minis(&format.leading, &mut siblings);
    }
    for node in doc.nodes() {
        if let Some(format) = node.format() {
            collect_disabled_minis(&format.leading, &mut siblings);
        }
        let offset = node.name().span().offset();
        siblings.push(if canonical.contains_key(&offset) {
            Sibling::Full(offset)
        } else if is_mini(node) {
            Sibling::Mini
        } else {
            Sibling::Other
        });
        if let Some(children) = node.children() {
            collect_unpaired(children, canonical, result);
        }
        if let Some(format) = node.format() {
            collect_disabled_minis(&format.trailing, &mut siblings);
        }
    }
    if let Some(format) = doc.format() {
        collect_disabled_minis(&format.trailing, &mut siblings);
    }
    for (i, sibling) in siblings.iter().enumerate() {
        let Sibling::Full(offset) = *sibling else { continue };
        let next_is_mini = matches!(siblings.get(i + 1), Some(Sibling::Mini));
        // In full/mini/full, keep the canonical forward pair.
        let prev_is_free_mini = i > 0
            && matches!(siblings[i - 1], Sibling::Mini)
            && !(i > 1 && matches!(siblings[i - 2], Sibling::Full(_)));
        if !next_is_mini && !prev_is_free_mini {
            result.push(offset);
        }
    }
}

/// The canonical pre-mini rail panes `add_mini` may rewrite: `start` offset →
/// (insertion offset, indentation). Found line by line so the insertion points
/// stay byte-preserving, and only where zj-radar may touch: inside a marker
/// region, or anywhere in a layout `setup` wrote whole.
fn canonical_rails(layout: &str) -> BTreeMap<usize, (usize, &str)> {
    let whole = setup_authored_layouts().iter().any(|l| l == layout);
    let lines: Vec<&str> = layout.split_inclusive('\n').collect();
    let mut canonical = BTreeMap::new();
    let mut in_region = whole;
    let mut offset = 0;
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim();
        // `contains`: an inline `children` anchor puts the marker mid-line.
        if t.contains(WRAP_BEGIN) || t.contains(BLOCK_BEGIN) {
            in_region = true;
        } else if !whole && (t.contains(WRAP_END) || t.contains(BLOCK_END)) {
            in_region = false;
        }
        // Keep the existing conservative, byte-preserving insertion points.
        if in_region
            && t == "}"
            && i >= 2
            && lines[i - 1].trim() == "plugin location=\"radar\""
            && lines[i - 2].trim() == "pane size=32 borderless=true {"
        {
            let start = offset - lines[i - 1].len() - lines[i - 2].trim_start().len();
            let indent = &line[..line.len() - line.trim_start().len()];
            canonical.insert(start, (offset + line.len(), indent));
        }
        offset += line.len();
    }
    canonical
}

/// Upgrade a layout written before the mini rail: insert the mini pane right
/// after every full rail pane that lacks one, inside a zj-radar marker region
/// or anywhere in a layout `setup` wrote whole (`setup_authored_layouts`),
/// leaving every other byte as it was (so `uninstall` still collapses/deletes
/// it). Other rail panes belong to the user and are never touched. `None`
/// when there is nothing to add: checking each pair, not the file, is what
/// makes re-injection idempotent and finishes a partial upgrade.
pub(crate) fn add_mini(layout: &str) -> Option<String> {
    let canonical = canonical_rails(layout);
    if canonical.is_empty() {
        return None;
    }
    let doc = layout.parse::<kdl::KdlDocument>().ok()?;
    let mut unpaired = Vec::new();
    collect_unpaired(&doc, &canonical, &mut unpaired);
    if unpaired.is_empty() {
        return None;
    }
    unpaired.sort_unstable();
    let mut out = String::with_capacity(layout.len() + 256);
    let mut cursor = 0;
    for start in unpaired {
        let (insert_at, indent) = canonical[&start];
        out.push_str(&layout[cursor..insert_at]);
        for mini in MINI_PANE {
            out.push_str(&format!("{indent}{mini}\n"));
        }
        cursor = insert_at;
    }
    out.push_str(&layout[cursor..]);
    Some(out)
}

/// Nodes that become a tab, or the panes of one. The plugin pairs a rail with
/// any tiled mini of its own tab, not with a neighbour (`pair_changed`), so
/// the count works per tab.
const TAB_SCOPES: [&str; 4] = ["tab", "default_tab_template", "new_tab_template", "tab_template"];

/// Rails in this tab scope with no mini to switch to, plus those of the
/// scopes nested in it. Disabled (`/-`) panes are not in the tree, so they
/// count as absent, as they are to Zellij; floating panes are not rails.
fn scope_rails_without_mini(scope: &kdl::KdlDocument) -> usize {
    fn tally(doc: &kdl::KdlDocument, rails: &mut usize, minis: &mut usize, nested: &mut usize) {
        for node in doc.nodes() {
            let name = node.name().value();
            if name == "floating_panes" {
                continue;
            }
            if TAB_SCOPES.contains(&name) {
                *nested += node.children().map_or(0, scope_rails_without_mini);
                continue;
            }
            if is_mini(node) {
                *minis += 1;
            } else if is_rail(node) {
                *rails += 1;
            }
            if let Some(children) = node.children() {
                tally(children, rails, minis, nested);
            }
        }
    }
    let (mut rails, mut minis, mut nested) = (0, 0, 0);
    tally(scope, &mut rails, &mut minis, &mut nested);
    nested + if minis == 0 { rails } else { 0 }
}

/// Rail panes whose tab has no mini rail, so `sidebar-toggle` has nothing to
/// switch to there: a rail the user edited (`add_mini` rewrites only the pane
/// it wrote), one pasted by hand, or one in a layout `setup` wrote whole and
/// the user then changed. The CLI reports the count instead of claiming the
/// layout is fully upgraded.
pub(crate) fn rails_without_mini(layout: &str) -> usize {
    layout.parse::<kdl::KdlDocument>().map_or(0, |doc| scope_rails_without_mini(&doc))
}

/// Reverse `inject`: a true inverse, not a blunt strip. Two marker kinds are
/// handled differently so the original layout comes back byte-for-byte:
///   * a WRAP region (`// zj-radar:wrap begin` … `// zj-radar:wrap end`) is
///     COLLAPSED back to a lone `children` token at the region's indentation —
///     restoring exactly the anchor that `inject` replaced;
///   * a BLOCK region (`// zj-radar:block begin` … `// zj-radar:block end`) is
///     DELETED entirely, since it was a pure insertion with nothing underneath.
///
/// Returns `Some(cleaned)` when any region was reversed, `None` when no markers
/// were found (nothing to do). Only complete begin/end pairs are touched; an
/// unmatched begin or end is left in place (fail-safe: better a stale comment
/// than a corrupted file). The two kinds never nest in `inject`'s output.
pub(crate) fn uninstall(layout: &str) -> Option<String> {
    let mut out = String::with_capacity(layout.len());
    let mut changed = false;
    let mut i = 0;
    let len = layout.len();

    while i < len {
        // Find the next region begin of either kind, whichever comes first.
        let wrap_at = layout[i..].find(WRAP_BEGIN).map(|r| i + r);
        let block_at = layout[i..].find(BLOCK_BEGIN).map(|r| i + r);
        let (abs_begin, begin_marker, end_marker, is_wrap) = match (wrap_at, block_at) {
            (Some(w), Some(b)) if w <= b => (w, WRAP_BEGIN, WRAP_END, true),
            (Some(_), Some(b)) => (b, BLOCK_BEGIN, BLOCK_END, false),
            (Some(w), None) => (w, WRAP_BEGIN, WRAP_END, true),
            (None, Some(b)) => (b, BLOCK_BEGIN, BLOCK_END, false),
            (None, None) => {
                // No more markers — append the rest verbatim.
                out.push_str(&layout[i..]);
                break;
            }
        };

        // Walk back to the start of this line to capture leading whitespace.
        let line_start = layout[..abs_begin].rfind('\n').map_or(0, |pos| pos + 1);
        let indent = &layout[line_start..abs_begin];
        // The whitespace before the marker must be only spaces/tabs (no content).
        if !indent.chars().all(|c| c == ' ' || c == '\t') {
            // Marker appears mid-line (unusual). Emit up to and past it, continue.
            out.push_str(&layout[i..abs_begin + begin_marker.len()]);
            i = abs_begin + begin_marker.len();
            continue;
        }

        // Look for the matching END of the same kind.
        let search_from = abs_begin + begin_marker.len();
        let Some(rel_end) = layout[search_from..].find(end_marker) else {
            // No matching END — leave everything as-is from here.
            out.push_str(&layout[i..]);
            break;
        };
        let abs_end_marker = search_from + rel_end;
        // Consume through the end of the END marker's line (including its \n).
        let after_end = abs_end_marker + end_marker.len();
        let end_of_line = layout[after_end..].find('\n').map_or(len, |pos| after_end + pos + 1);

        // Emit everything from current position up to the BEGIN line's indent.
        out.push_str(&layout[i..line_start]);
        if is_wrap {
            // Collapse the wrap region back to the bare `children` anchor it
            // replaced: re-emit the captured indentation + `children` + newline.
            // `end_of_line` already includes the trailing newline of the region's
            // last line, so this leaves the surrounding lines untouched.
            out.push_str(indent);
            out.push_str("children");
            out.push('\n');
        } else {
            // Block region: a pure insertion, deleted whole. `inject` prefixes the
            // block with one blank separator line; drop it too so the surrounding
            // text is restored byte-for-byte. Only a *blank* line is consumed —
            // a line with content (the user's own pane) is preserved.
            if out.ends_with("\n\n") {
                out.pop();
            }
        }
        i = end_of_line;
        changed = true;
    }

    if changed {
        Some(out)
    } else {
        None
    }
}

/// Find a bare `children` anchor (no args, no body) that is a **direct child**
/// of `block`. Only direct children are considered — a `children` that lives
/// inside a user-defined split pane is NOT a template/top-level anchor and must
/// not be wrapped (that would break the user's own layout). A `children` that
/// carries arguments or a child block is not a plain anchor and is skipped.
fn find_children_anchor(block: &kdl::KdlDocument) -> Option<&kdl::KdlNode> {
    block
        .nodes()
        .iter()
        .find(|node| node.name().value() == "children" && node.entries().is_empty() && node.children().is_none())
}

/// The `tab` nodes declared directly under `layout` whose body holds no node
/// at all (`tab focus=true`, `tab name="x"`, `tab {}`), labelled by name or
/// ordinal (`tab #N`, 1-based). A top-level `children` fills such a tab with
/// a default pane, but the rail's split nests `children` — and Zellij spawns
/// NO terminal for a nested placeholder with nothing to fill it
/// ([zellij#5618](https://github.com/zellij-org/zellij/issues/5618)), so the
/// tab opens with the rail alone. The doctor and `--inject` warn on these
/// (`docs/troubleshooting.md` → "Tab opens with only the rail"). Fail-safe:
/// an unparseable layout, or one without a `layout` node, reports none —
/// this is advice, not a gate. Only body-less tabs count: a body with any
/// node (a pane, a pane template, `floating_panes`) is the user's business.
pub(crate) fn empty_tab_bodies(layout: &str) -> Vec<String> {
    let Ok(doc) = layout.parse::<kdl::KdlDocument>() else { return Vec::new() };
    let Some(body) = doc.nodes().iter().find(|n| n.name().value() == "layout").and_then(|n| n.children()) else {
        return Vec::new();
    };
    body.nodes()
        .iter()
        .filter(|n| n.name().value() == "tab")
        .enumerate()
        .filter(|(_, tab)| tab.children().is_none_or(|c| c.nodes().is_empty()))
        .map(|(i, tab)| {
            tab.get("name")
                .and_then(|v| v.as_string())
                .map(|name| format!("\"{name}\""))
                .unwrap_or_else(|| format!("tab #{}", i + 1))
        })
        .collect()
}

/// The leading whitespace (spaces/tabs) on the line containing `offset`.
fn line_indent(src: &str, offset: usize) -> String {
    let line_start = src[..offset].rfind('\n').map_or(0, |i| i + 1);
    src[line_start..offset].chars().take_while(|c| *c == ' ' || *c == '\t').collect()
}

/// Fence the canonical wrap lines in the WRAP marker pair so the injected split
/// is recognized for idempotency and collapsed back to `children` on uninstall.
/// Returns the fenced block as individual lines for re-indentation.
fn wrap_fenced_lines<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let mut out = Vec::with_capacity(lines.len() + 2);
    out.push(WRAP_BEGIN);
    out.extend_from_slice(lines);
    out.push(WRAP_END);
    out
}

/// Join `lines`, prefixing each with `indent` (blank lines stay blank). The
/// first line is *not* prefixed — it replaces the anchor in place, which
/// already sits at the right column.
fn indent_block(lines: &[&str], indent: &str) -> String {
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            out.push('\n');
            if !line.is_empty() {
                out.push_str(indent);
            }
        }
        out.push_str(line);
    }
    out
}

/// Fence a block of appended text in the BLOCK marker pair so it is recognized
/// for idempotency and deleted whole on uninstall.
fn block_fence(block: &str) -> String {
    format!("{BLOCK_BEGIN}\n{block}\n{BLOCK_END}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_layout_has_templates_swaps_and_alias() {
        let l = full_layout();
        assert!(l.contains("default_tab_template"));
        assert!(l.contains("new_tab_template"));
        assert!(l.contains("tab_template name=\"ui\""));
        assert_eq!(l.matches("swap_tiled_layout").count(), 3);
        assert!(l.contains("plugin location=\"radar\""));
    }

    #[test]
    fn full_layout_starter_tab_is_unnamed_so_the_namer_can_rename_it() {
        // An explicitly named tab reads as a *manual* rename to the plugin's
        // TabNamer (which only overwrites Zellij's `Tab #N` default or its own
        // applied names), permanently disabling smart tab naming on the
        // starter tab of every setup-created layout and every `run` session.
        // The explicit tab NODE must stay (a default_tab_template drops a
        // tab's floating_panes) — only the name attribute must go.
        let l = full_layout();
        assert!(l.contains("tab focus=true"), "the explicit starter tab node must remain:\n{l}");
        assert!(!l.contains("tab name="), "a named starter tab permanently opts out of smart naming:\n{l}");
    }

    #[test]
    fn snippet_is_situation_aware() {
        let none = LayoutFacts {
            has_default_template: true,
            has_swaps: false,
            has_top_bar: false,
            has_rail: false,
            has_children_anchor: true,
        };
        let s = tailored_snippet(&none);
        assert!(s.contains("swap_tiled_layout"), "must include swaps when absent");

        let with_swaps = LayoutFacts { has_swaps: true, ..none };
        let s = tailored_snippet(&with_swaps);
        assert!(s.to_lowercase().contains("already"), "note existing swaps");
        assert!(!s.contains("swap_tiled_layout"), "never paste duplicate swap nodes");
        // The `ui` template still ships — it's the one-word fix for routing the
        // user's own swap entries through the rail.
        assert!(s.contains("tab_template name=\"ui\""), "ui template present with swaps");

        let with_bar = LayoutFacts { has_top_bar: true, ..none };
        assert!(tailored_snippet(&with_bar).to_lowercase().contains("replace"), "note the rail replaces the bar");

        let injected = LayoutFacts { has_rail: true, ..none };
        assert!(tailored_snippet(&injected).to_lowercase().contains("already integrated"));
    }

    #[test]
    fn analyze_detects_shape() {
        let clean =
            "layout {\n    default_tab_template {\n        children\n    }\n    tab {\n        pane\n    }\n}\n";
        let f = analyze(clean);
        assert!(f.has_default_template && f.has_children_anchor);
        assert!(!f.has_swaps && !f.has_rail);

        let with_bar = "layout {\n    default_tab_template {\n        pane size=1 { plugin location=\"zellij:compact-bar\" }\n        children\n    }\n}\n";
        assert!(analyze(with_bar).has_top_bar);

        let injected =
            format!("layout {{\n{}\n{}\n{}\n}}\n", super::BLOCK_BEGIN, super::RAIL_UI_TEMPLATE, super::BLOCK_END);
        assert!(analyze(&injected).has_rail);
    }

    /// The issue #46 shape: a `tab` with no body next to a rail split. Zellij
    /// spawns no terminal for it, so the doctor must name it; a tab with any
    /// body node is left alone, and garbage reports nothing (advice, not a gate).
    #[test]
    fn empty_tab_bodies_names_body_less_tabs_only() {
        let reporter = "layout {\n    default_tab_template {\n        children\n    }\n    tab focus=true\n}\n";
        assert_eq!(empty_tab_bodies(reporter), vec!["tab #1"]);

        let mixed = "layout {\n    tab name=\"work\" {\n        pane\n    }\n    tab name=\"scratch\"\n    tab {}\n    tab {\n        ui\n    }\n}\n";
        assert_eq!(empty_tab_bodies(mixed), vec!["\"scratch\"", "tab #3"]);

        assert!(empty_tab_bodies(&full_layout()).is_empty(), "our own starter tab has a pane");
        assert!(empty_tab_bodies("layout {\n    tab focus=true").is_empty(), "unparseable → no advice");
        assert!(empty_tab_bodies("tab focus=true\n").is_empty(), "no `layout` node → no advice");
    }

    #[test]
    fn inject_wraps_children_and_adds_marked_swaps() {
        let clean =
            "layout {\n    default_tab_template {\n        children\n    }\n    tab {\n        pane\n    }\n}\n";
        let out = inject(clean, &analyze(clean)).unwrap();
        assert!(out.contains(WRAP_BEGIN) && out.contains(WRAP_END), "must fence the wrap");
        assert!(out.contains(BLOCK_BEGIN) && out.contains(BLOCK_END), "must fence the additions");
        assert!(out.contains("plugin location=\"radar\""));
        assert!(out.contains("swap_tiled_layout"));
        // re-analyze the output: now has the rail.
        assert!(analyze(&out).has_rail);
    }

    /// A layout that declares its own `swap_tiled_layout` blocks: inject must
    /// wrap the rail and add the `ui` template, but NEVER append our swap
    /// blocks next to the user's — duplicate names plus rail-less swaps left
    /// in the Alt+[ ] cycle would pop the rail on swap. The user's swaps
    /// survive untouched (we don't rewrite bodies we didn't author) and
    /// uninstall still restores the original byte-for-byte.
    #[test]
    fn inject_with_existing_swaps_adds_ui_template_but_no_swap_blocks() {
        let original = "\
layout {
    default_tab_template {
        children
    }
    swap_tiled_layout name=\"vertical\" {
        tab_template {
            pane split_direction=\"vertical\" {
                pane
                pane
            }
        }
    }
    tab {
        pane
    }
}
";
        let facts = analyze(original);
        assert!(facts.has_swaps, "fixture must trip the swap gate");

        let out = inject(original, &facts).expect("existing swaps are a recognized shape");
        assert!(out.contains("plugin location=\"radar\""), "rail must be injected");
        assert!(out.contains("tab_template name=\"ui\""), "ui template must be added");
        assert_eq!(
            out.matches("swap_tiled_layout").count(),
            1,
            "the user's lone swap block must remain the only one: {out}"
        );
        out.parse::<kdl::KdlDocument>().expect("injected output must be valid KDL");

        let restored = uninstall(&out).expect("uninstall must reverse injection");
        assert_eq!(restored, original, "uninstall must restore the original byte-for-byte");
    }

    #[test]
    fn inject_is_idempotent() {
        let clean =
            "layout {\n    default_tab_template {\n        children\n    }\n    tab {\n        pane\n    }\n}\n";
        let once = inject(clean, &analyze(clean)).unwrap();
        let twice = inject(&once, &analyze(&once)).unwrap();
        assert_eq!(once, twice, "re-injecting must be a no-op");
    }

    #[test]
    fn inject_refuses_unparseable() {
        assert!(matches!(inject("layout { oops", &LayoutFacts::default()), Err(Refusal::Unparseable(_))));
    }

    #[test]
    fn inject_refuses_unrecognized_shape() {
        // No default_tab_template and no top-level children anchor.
        let weird = "layout {\n    tab { pane split_direction=\"vertical\" { pane; pane } }\n}\n";
        assert!(matches!(inject(weird, &analyze(weird)), Err(Refusal::Unrecognized(_))));
    }

    /// A realistic Zellij layout using bare booleans (`borderless=true`,
    /// `focus=true`) exactly as real users write them. Before the KDL v1-fallback
    /// fix this returned `Refusal::Unparseable` because the v2 parser rejects bare
    /// boolean values. After the fix it must succeed and produce valid KDL output.
    #[test]
    fn inject_realistic_layout_with_bare_booleans() {
        // Multi-line block style matches how Zellij layouts are actually written
        // (and what the kdl v1 parser accepts). Inline `{ pane }` is a kdl-v1
        // parser limitation, not a real Zellij layout style.
        let input = "\
layout {
    default_tab_template {
        pane size=1 borderless=true {
            plugin location=\"zellij:tab-bar\"
        }
        children
        pane size=2 borderless=true {
            plugin location=\"zellij:status-bar\"
        }
    }
    tab focus=true {
        pane
    }
}
";
        let facts = analyze(input);
        assert!(facts.has_default_template, "must detect default_tab_template");
        assert!(facts.has_children_anchor, "must detect children anchor");

        let out = inject(input, &facts).expect("inject must succeed on a realistic Zellij layout");

        assert!(out.contains(WRAP_BEGIN), "must contain wrap begin marker");
        assert!(out.contains(BLOCK_BEGIN), "must contain block begin marker");
        assert!(out.contains("plugin location=\"radar\""), "must inject radar plugin");
        assert!(out.contains("swap_tiled_layout"), "must inject swap layouts");

        // The output must be parseable by the same KDL parser (v1-fallback).
        out.parse::<kdl::KdlDocument>().expect("injected output must be valid KDL");
    }

    /// Regression: an INLINE anchor (`default_tab_template { children }`, valid
    /// KDL v2) used to append the template's closing `}` onto the trailing
    /// `// zj-radar:wrap end` comment line, commenting it out and writing an
    /// unparseable layout. The splice must now break the trailing text onto its
    /// own line — and whatever inject returns, the output must re-parse.
    #[test]
    fn inject_inline_children_anchor_produces_valid_kdl() {
        let input = "layout {\n    default_tab_template { children }\n}\n";
        let facts = analyze(input);
        let out = inject(input, &facts).expect("inline anchor is a recognized shape and must inject");
        out.parse::<kdl::KdlDocument>().expect("injected output must be valid KDL");
        assert!(out.contains(WRAP_BEGIN), "must contain wrap begin marker");
        assert!(out.contains("plugin location=\"radar\""), "must inject radar plugin");
    }

    /// The reparse backstop: inject must never RETURN text that fails the same
    /// parser it used to read the input — a mis-modeled shape must surface as a
    /// `Refusal`, not a corrupt Ok. Exercised over a grab-bag of odd-but-valid
    /// shapes; each either injects to valid KDL or refuses.
    #[test]
    fn inject_output_always_reparses_or_refuses() {
        let shapes = [
            "layout {\n    default_tab_template { children }\n}\n",
            "layout { default_tab_template { children } }\n",
            "layout {\n    children\n}\n",
            "layout {\n    default_tab_template {\n        children\n    }\n}\n",
        ];
        for input in shapes {
            let facts = analyze(input);
            if let Ok(out) = inject(input, &facts) {
                out.parse::<kdl::KdlDocument>()
                    .unwrap_or_else(|e| panic!("inject returned unparseable output for {input:?}: {e}"));
            }
        }
    }

    /// A layout whose only `children` anchor is nested inside a user-defined
    /// split pane — not a direct child of `default_tab_template` or `layout`.
    /// Injection must refuse with `Unrecognized` (fail-closed: wrapping the wrong
    /// node would silently corrupt the user's layout).
    #[test]
    fn inject_refuses_children_nested_in_user_split() {
        let weird = "\
layout {
    tab {
        pane split_direction=\"vertical\" {
            pane
            children
        }
    }
}
";
        // analyze sees the children token but there is no direct-child anchor.
        let facts = analyze(weird);
        assert!(facts.has_children_anchor, "analyze must see the nested children");
        assert!(!facts.has_default_template);

        assert!(
            matches!(inject(weird, &facts), Err(Refusal::Unrecognized(_))),
            "inject must refuse a layout whose only children is nested in a user split"
        );
    }

    /// `uninstall` is a *true inverse* of `inject`: for a clean template it
    /// restores the original byte-for-byte (the wrap collapses back to the lone
    /// `children` anchor, the appended block is deleted with its separator line).
    #[test]
    fn uninstall_round_trips_to_original() {
        let clean =
            "layout {\n    default_tab_template {\n        children\n    }\n    tab {\n        pane\n    }\n}\n";
        let injected = inject(clean, &analyze(clean)).unwrap();
        assert!(injected.contains(WRAP_BEGIN), "inject must add wrap markers");
        assert!(injected.contains(BLOCK_BEGIN), "inject must add block markers");

        let restored = uninstall(&injected).expect("uninstall must find and reverse markers");
        assert_eq!(restored, clean, "uninstall(inject(x)) must equal x byte-for-byte");
        // And the anchor must survive — not be deleted by a blunt strip.
        assert!(
            restored.split_whitespace().any(|t| t == "children"),
            "restored layout must still contain a `children` anchor"
        );
        // No markers or radar plugin remain.
        assert!(!restored.contains(WRAP_BEGIN) && !restored.contains(BLOCK_BEGIN));
        assert!(!restored.contains("plugin location=\"radar\""));
    }

    /// A realistic template with a top bar, `children`, and a bottom bar (bare
    /// booleans, as real users write them). `inject` must wrap ONLY the
    /// `children` anchor — never engulf the sibling bars — and `uninstall` must
    /// restore the original byte-for-byte, both bars intact.
    #[test]
    fn uninstall_preserves_user_panes() {
        let original = "\
layout {
    default_tab_template {
        pane size=1 borderless=true {
            plugin location=\"zellij:compact-bar\"
        }
        children
        pane size=2 borderless=true {
            plugin location=\"zellij:status-bar\"
        }
    }
    tab focus=true {
        pane
    }
}
";
        let injected = inject(original, &analyze(original)).expect("inject must succeed");
        // Both user bars survive injection (the wrap replaced only `children`).
        assert!(injected.contains("zellij:compact-bar"), "top bar must survive inject");
        assert!(injected.contains("zellij:status-bar"), "bottom bar must survive inject");
        assert!(injected.contains("plugin location=\"radar\""), "rail must be injected");

        let restored = uninstall(&injected).expect("uninstall must reverse injection");
        assert!(restored.contains("zellij:compact-bar"), "top bar must survive uninstall");
        assert!(restored.contains("zellij:status-bar"), "bottom bar must survive uninstall");
        assert!(
            restored.split_whitespace().any(|t| t == "children"),
            "a `children` anchor must remain after uninstall"
        );
        assert_eq!(restored, original, "uninstall must restore the original byte-for-byte");
    }

    /// inject → uninstall → inject must succeed (no `Unrecognized` from a broken
    /// intermediate) and reproduce the first inject's output. This is the exact
    /// failure the old blunt-strip uninstall caused: it deleted the `children`
    /// anchor, so the second inject had nothing to wrap.
    #[test]
    fn inject_uninstall_inject_is_idempotent() {
        let clean =
            "layout {\n    default_tab_template {\n        children\n    }\n    tab {\n        pane\n    }\n}\n";
        let first = inject(clean, &analyze(clean)).expect("first inject");
        let restored = uninstall(&first).expect("uninstall");
        let again = inject(&restored, &analyze(&restored)).expect("re-inject must not fail Unrecognized");
        assert_eq!(first, again, "inject→uninstall→inject must equal the first inject");
    }

    #[test]
    fn uninstall_leaves_an_unmatched_begin_in_place() {
        // A BEGIN with no matching END (hand-edited / truncated layout) must
        // not delete anything — better a stale comment than a corrupted file
        // (same fail-closed rule as detect.rs's unmatched alias BEGIN).
        let truncated = format!("layout {{\n    {WRAP_BEGIN}\n    pane\n    children\n}}\n");
        assert!(uninstall(&truncated).is_none(), "an unmatched BEGIN must reverse nothing, not drain to EOF");
        // Same for the block kind.
        let truncated = format!("layout {{\n    {BLOCK_BEGIN}\n    tab {{ pane }}\n}}\n");
        assert!(uninstall(&truncated).is_none());
    }

    #[test]
    fn uninstall_ignores_a_mid_line_marker() {
        // A marker with content before it on the same line is not a region we
        // authored (inject always emits markers on their own lines) — it must
        // be skipped verbatim, even when a well-formed END follows.
        let mid_line = format!("layout {{\n    pane {WRAP_BEGIN}\n    pane\n    {WRAP_END}\n    children\n}}\n");
        assert!(uninstall(&mid_line).is_none(), "a mid-line BEGIN must not anchor a removal");
    }

    #[test]
    fn uninstall_returns_none_when_no_markers() {
        let clean = "layout {\n    default_tab_template {\n        children\n    }\n}\n";
        assert!(uninstall(clean).is_none(), "no markers → must return None");
    }

    /// Remove every mini pane (5 lines each), reproducing what a version before
    /// the mini rail wrote.
    fn strip_mini(layout: &str) -> String {
        let mut lines = layout.split_inclusive('\n');
        let mut out = String::new();
        while let Some(line) = lines.next() {
            if line.trim() == "pane size=5 borderless=true {" {
                lines.by_ref().take(4).for_each(drop);
            } else {
                out.push_str(line);
            }
        }
        out
    }

    /// Every full rail pane is followed, right after its closing brace, by the mini pane.
    fn assert_mini_follows_each_rail(layout: &str, want: usize) {
        let lines: Vec<&str> = layout.lines().map(str::trim).collect();
        let rails: Vec<usize> = (0..lines.len()).filter(|&i| lines[i] == "pane size=32 borderless=true {").collect();
        assert_eq!(rails.len(), want, "{layout}");
        for i in rails {
            assert_eq!(lines[i + 2], "}", "{layout}");
            assert_eq!(lines[i + 3..i + 8], MINI_PANE.map(str::trim), "mini must follow the rail pane:\n{layout}");
        }
    }

    const USER_LAYOUT: &str = "layout {\n    default_tab_template {\n        pane size=2 borderless=true {\n            plugin location=\"zellij:status-bar\"\n        }\n        children\n    }\n    tab {\n        pane\n    }\n}\n";

    #[test]
    fn fresh_inject_and_full_layout_carry_the_mini_after_each_rail() {
        // wrap + new_tab_template + ui template
        assert_mini_follows_each_rail(&inject(USER_LAYOUT, &analyze(USER_LAYOUT)).unwrap(), 3);
        // default + new + ui
        assert_mini_follows_each_rail(&full_layout(), 3);
        assert_mini_follows_each_rail(&tailored_snippet(&LayoutFacts::default()), 3);
    }

    /// A layout injected by the version before the mini rail gains the mini
    /// pane after each injected rail pane, byte-for-byte otherwise; a second
    /// pass is a no-op and uninstall still restores the user's original.
    #[test]
    fn add_mini_upgrades_a_pre_mini_injection_and_is_idempotent() {
        let fresh = inject(USER_LAYOUT, &analyze(USER_LAYOUT)).unwrap();
        let pre_mini = strip_mini(&fresh);
        // The pre-mini wrap, as that version wrote it.
        assert!(pre_mini.contains(
            "        // zj-radar:wrap begin\n        pane split_direction=\"vertical\" {\n            \
             pane size=32 borderless=true {\n                plugin location=\"radar\"\n            }\n            \
             children\n        }\n        // zj-radar:wrap end\n"
        ));
        assert!(!pre_mini.contains("mini true") && analyze(&pre_mini).has_rail);

        let upgraded = add_mini(&pre_mini).expect("a pre-mini injection must be upgraded");
        assert_eq!(upgraded, fresh, "the upgrade must equal a fresh inject");
        upgraded.parse::<kdl::KdlDocument>().expect("upgraded output must be valid KDL");
        assert!(add_mini(&upgraded).is_none(), "re-running must be a no-op");
        assert!(add_mini(USER_LAYOUT).is_none(), "no markers → nothing to upgrade");
        assert_eq!(uninstall(&upgraded).unwrap(), USER_LAYOUT);
        assert_eq!(uninstall(&pre_mini).unwrap(), USER_LAYOUT, "a pre-mini injection still uninstalls");
    }

    /// An inline `children` anchor gets its wrap marker mid-line: the upgrade
    /// must still find that region's rail.
    #[test]
    fn add_mini_upgrades_an_inline_anchor_wrap() {
        let user = "layout {\n    default_tab_template { children }\n    tab { pane; }\n}\n";
        let fresh = inject(user, &analyze(user)).unwrap();
        assert_eq!(fresh.matches("mini true").count(), 3, "{fresh}");
        assert_eq!(add_mini(&strip_mini(&fresh)).as_deref(), Some(fresh.as_str()));
    }

    /// A rail pane the user pasted by hand (no markers, not a layout setup
    /// wrote whole) is theirs: never touched.
    #[test]
    fn add_mini_ignores_a_rail_outside_our_markers() {
        let manual = format!("// my own layout\n{}", strip_mini(&full_layout()));
        assert!(analyze(&manual).has_rail && add_mini(&manual).is_none());
    }

    /// The count the CLI reports: every rail left unpaired, wherever it is and
    /// whoever wrote it, and nothing that already has its mini.
    #[test]
    fn rails_without_mini_counts_every_rail_without_a_mini() {
        let fresh = inject(USER_LAYOUT, &analyze(USER_LAYOUT)).unwrap();
        let pre_mini = strip_mini(&fresh);
        assert_eq!(rails_without_mini(&fresh), 0, "an upgraded layout has every mini");
        assert_eq!(rails_without_mini(&pre_mini), 3, "a pre-mini injection has three unpaired rails");
        assert_eq!(rails_without_mini(&strip_mini(&full_layout())), 3, "setup-authored layouts count too");
        assert_eq!(rails_without_mini(USER_LAYOUT), 0, "no rail, nothing to report");
        assert_eq!(rails_without_mini("layout {\n  pane\n"), 0, "unparseable input claims nothing");
        // Any edit to a layout setup wrote whole drops it out of
        // `setup_authored_layouts`: the rails are still ours to report on, so a
        // change as small as one rail's `size` must not hide them.
        let edited_whole =
            strip_mini(&full_layout()).replacen("pane size=32 borderless=true {", "pane size=40 borderless=true {", 1);
        assert!(!setup_authored_layouts().contains(&edited_whole));
        assert_eq!(rails_without_mini(&edited_whole), 3);
        // A rail the user pasted by hand, outside any marker region.
        let manual = format!("// my own layout\n{pre_mini}");
        assert_eq!(rails_without_mini(&manual), 3);
        // A rail that already has its mini is paired wherever the mini is.
        let paired = fresh.replacen("pane size=32 borderless=true {", "pane size=40 borderless=true {", 1);
        assert_eq!(rails_without_mini(&paired), 0, "{paired}");
        // A rail pane that names the wasm instead of the alias is a rail too,
        // and `analyze` sees it: `--inject` must not add a second rail.
        let by_path = pre_mini
            .replace("plugin location=\"radar\"", "plugin location=\"file:~/.config/zellij/plugins/zj_radar.wasm\"");
        assert_eq!(rails_without_mini(&by_path), 3, "{by_path}");
        let only_by_path = "layout {\n    pane size=32 borderless=true {\n        plugin location=\"file:/opt/zj_radar.wasm\"\n    }\n    pane\n}\n";
        assert!(analyze(only_by_path).has_rail);
        assert_eq!(rails_without_mini(only_by_path), 1);
        // ...and a mini that names the wasm pairs a canonical rail.
        let mini_by_path = fresh.replace(
            "                plugin location=\"radar\" {\n",
            "                plugin location=\"file:~/.config/zellij/plugins/zj_radar.wasm\" {\n",
        );
        assert_ne!(mini_by_path, fresh);
        assert!(add_mini(&mini_by_path).is_none() && rails_without_mini(&mini_by_path) == 0, "{mini_by_path}");
    }

    /// The plugin pairs a rail with any tiled mini of its tab (`pair_changed`),
    /// so the count follows the tab, not the neighbour, and leaves out what
    /// Zellij never loads: floating panes, disabled (`/-`) panes.
    #[test]
    fn rails_without_mini_pairs_per_tab_like_the_plugin() {
        let tab = |body: &str| format!("layout {{\n    default_tab_template {{\n{body}    }}\n}}\n");
        let rail = "        pane size=32 borderless=true {\n            plugin location=\"radar\"\n        }\n";
        let mini = "        pane size=5 borderless=true {\n            plugin location=\"radar\" {\n                mini true\n            }\n        }\n";
        // Not adjacent, same tab: paired.
        assert_eq!(rails_without_mini(&tab(&format!("{rail}        children\n{mini}"))), 0);
        // Two rails share the tab's one mini, as at runtime.
        assert_eq!(rails_without_mini(&tab(&format!("{rail}{mini}{rail}"))), 0);
        // A mini in another tab does not count.
        let split = format!(
            "layout {{\n    default_tab_template {{\n{rail}    }}\n    new_tab_template {{\n{mini}    }}\n}}\n"
        );
        assert_eq!(rails_without_mini(&split), 1);
        // A floating radar pane is not a rail, even in a tab with no mini.
        let floating = format!("        floating_panes {{\n    {rail}        }}\n        children\n");
        assert_eq!(rails_without_mini(&tab(&floating)), 0, "{}", tab(&floating));
        // A disabled mini is no mini: Zellij never loads it.
        let disabled = format!("{rail}{}", mini.replacen("pane", "/-pane", 1));
        assert_eq!(rails_without_mini(&tab(&disabled)), 1, "{}", tab(&disabled));
    }

    /// `add_mini` still upgrades the canonical rails around an edited one and
    /// the count says how many edits need a hand; with every rail edited there
    /// is nothing to write and the report still names them.
    #[test]
    fn add_mini_leaves_edited_rails_and_rails_without_mini_reports_them() {
        let fresh = inject(USER_LAYOUT, &analyze(USER_LAYOUT)).unwrap();
        let pre_mini = strip_mini(&fresh);

        let one_edited = pre_mini.replacen("pane size=32 borderless=true {", "pane size=40 borderless=true {", 1);
        let upgraded = add_mini(&one_edited).expect("the untouched rails still upgrade");
        assert_eq!(upgraded.matches("mini true").count(), 2, "{upgraded}");
        assert_eq!(rails_without_mini(&upgraded), 1, "{upgraded}");
        assert!(upgraded.contains("pane size=40 borderless=true {"), "the edited rail stays as written");
        assert!(add_mini(&upgraded).is_none(), "re-running must be a no-op");

        let all_resized = pre_mini.replace("pane size=32 borderless=true {", "pane size=40 borderless=true {");
        assert!(add_mini(&all_resized).is_none(), "no canonical rail left to upgrade");
        assert_eq!(rails_without_mini(&all_resized), 3);
        // A trailing comment and an own plugin block are the other two shapes
        // the issue names: both make the rail unrecognisable to `add_mini`.
        let commented = pre_mini.replace(
            "                plugin location=\"radar\"\n",
            "                plugin location=\"radar\" // alias\n",
        );
        assert_eq!(rails_without_mini(&commented), 3, "{commented}");
        let blocky = pre_mini.replace(
            "                plugin location=\"radar\"\n",
            "                plugin location=\"radar\" {\n                    // mine\n                }\n",
        );
        assert_eq!(rails_without_mini(&blocky), 3, "{blocky}");
    }

    /// A layout `setup` wrote whole (no markers) before the mini rail is
    /// upgraded to the current one, the v0.1.3 form included, and stays
    /// recognised for whole-file uninstall.
    #[test]
    fn add_mini_upgrades_a_pre_mini_setup_authored_layout() {
        let pre_mini = strip_mini(&full_layout());
        assert_eq!(add_mini(&pre_mini).as_deref(), Some(full_layout().as_str()));
        let shell = |l: &str| l.replace("    tab focus=true {", "    tab name=\"shell\" focus=true {");
        let upgraded = add_mini(&shell(&pre_mini)).expect("the v0.1.3 form upgrades too");
        assert_eq!(upgraded, shell(&full_layout()));
        assert!(setup_authored_layouts().contains(&upgraded));
        assert!(add_mini(&full_layout()).is_none());
    }

    /// Idempotence is per pair: `mini true` in a comment proves nothing, and
    /// a partly upgraded layout gets only its missing mini panes.
    #[test]
    fn add_mini_checks_each_rail_not_the_file() {
        let fresh = inject(USER_LAYOUT, &analyze(USER_LAYOUT)).unwrap();
        let pre_mini = strip_mini(&fresh);
        let commented = format!("// see mini true in the docs\n{pre_mini}");
        assert_eq!(add_mini(&commented), Some(format!("// see mini true in the docs\n{fresh}")));
        // Keep the first rail's mini only: the other rails still need theirs.
        let first_mini = fresh.find("mini true").unwrap();
        let (head, tail) = fresh.split_at(first_mini);
        let partial = format!("{head}{}", strip_mini(tail));
        assert_eq!(add_mini(&partial).as_deref(), Some(fresh.as_str()));
        // A blank or comment line between a rail and its mini still pairs them.
        for gap in ["\n", "            // mini rail\n"] {
            let spaced = fresh.replacen(
                "            }\n            pane size=5",
                &format!("            }}\n{gap}            pane size=5"),
                1,
            );
            assert_ne!(spaced, fresh, "the fixture must hold a rail/mini pair at this indent");
            assert!(add_mini(&spaced).is_none(), "gap {gap:?} must not duplicate the mini");
        }

        let full = concat!(
            "            pane size=32 borderless=true {\n",
            "                plugin location=\"radar\"\n",
            "            }\n"
        );
        let mini = concat!(
            "            pane size=5 borderless=true {\n",
            "                plugin location=\"radar\" {\n",
            "                    mini true\n",
            "                }\n",
            "            }\n"
        );
        let pair = format!("{full}{mini}");
        assert!(fresh.contains(&pair));
        let pane_with_plugin = |plugin: &str| {
            format!("            pane size=5 borderless=true {{\n                {plugin}\n            }}\n")
        };
        let disabled = mini.replacen("pane", "/- pane", 1);
        let unrelated = disabled.replacen("location=\"radar\"", "location=\"other\"", 1);
        let variants = [
            ("block comment", format!("{full}            /* mini rail */\n{mini}")),
            ("multiline block comment", format!("{full}            /* mini\n               rail */\n{mini}")),
            ("trailing comment", format!("{full}{}", mini.replacen("{\n", "{ // mini rail\n", 1))),
            (
                "inline mini",
                format!(
                    "{full}            pane size=5 borderless=true {{ plugin location=\"radar\" {{ mini true; }}; }}\n"
                ),
            ),
            ("mini before full", format!("{mini}{full}")),
            ("disabled mini", format!("{full}{disabled}")),
            ("disabled mini before full", format!("{disabled}{full}")),
            ("disabled unrelated pane before active mini", format!("{full}{unrelated}{mini}")),
            ("string mini", format!("{full}{}", mini.replace("mini true", r#"mini "true""#))),
            ("integer mini", format!("{full}{}", mini.replace("mini true", "mini 1"))),
            ("integer mini property", format!("{full}{}", pane_with_plugin(r#"plugin location="radar" mini=1"#))),
            ("trimmed boolean alias", format!("{full}{}", mini.replace("mini true", r#"mini " YeS ""#))),
            ("mini property", format!("{full}{}", pane_with_plugin(r#"plugin location="radar" mini=true"#))),
            (
                "inline mini property",
                format!("{full}            pane size=5 borderless=true {{ plugin location=\"radar\" mini=true; }}\n"),
            ),
            (
                "child overrides false property",
                format!("{full}{}", pane_with_plugin(r#"plugin location="radar" mini=false { mini "on"; }"#)),
            ),
        ];
        let mut rewritten = Vec::new();
        for (name, replacement) in variants {
            let layout = fresh.replacen(&pair, &replacement, 1);
            assert_ne!(layout, fresh, "fixture: {name}");
            layout.parse::<kdl::KdlDocument>().unwrap_or_else(|error| panic!("invalid fixture {name}: {error}"));
            if add_mini(&layout).is_some() {
                rewritten.push(name);
            }
        }
        assert!(rewritten.is_empty(), "already paired layouts were rewritten: {rewritten:?}");

        let other = format!(
            "            // /- pane size=5 borderless=true {{ plugin location=\"radar\" {{ mini true; }}; }}\n{unrelated}"
        );
        let layout = fresh.replacen(&pair, &format!("{full}{other}"), 1);
        assert_eq!(add_mini(&layout), Some(fresh.replacen(&pair, &format!("{full}{mini}{other}"), 1)));

        for plugin in [
            r#"plugin location="radar" { mini false; }"#,
            r#"plugin location="radar" mini=true { mini false; }"#,
            r#"plugin location="radar" { mini true; mini false; }"#,
            r#"plugin location="radar" mini="true""#,
            r#"plugin location="radar" mini=0x1"#,
        ] {
            let other = pane_with_plugin(plugin);
            let layout = fresh.replacen(&pair, &format!("{full}{other}"), 1);
            assert_eq!(add_mini(&layout), Some(fresh.replacen(&pair, &format!("{pair}{other}"), 1)), "{plugin}");
        }
    }

    /// `[edited, mini, full]` in one tab: the plugin pairs both rails with the
    /// one mini, so `add_mini` adds nothing and nothing is reported.
    #[test]
    fn one_mini_serves_every_rail_of_its_tab() {
        let layout = concat!(
            "layout {\n",
            "    default_tab_template {\n",
            "        // zj-radar:wrap begin\n",
            "        pane split_direction=\"vertical\" {\n",
            "            pane size=40 borderless=true {\n",
            "                plugin location=\"radar\"\n",
            "            }\n",
            "            pane size=5 borderless=true {\n",
            "                plugin location=\"radar\" {\n",
            "                    mini true\n",
            "                }\n",
            "            }\n",
            "            pane size=32 borderless=true {\n",
            "                plugin location=\"radar\"\n",
            "            }\n",
            "            children\n",
            "        }\n",
            "        // zj-radar:wrap end\n",
            "    }\n",
            "}\n",
        );
        assert!(add_mini(layout).is_none());
        assert_eq!(rails_without_mini(layout), 0);
    }

    /// Whole-file uninstall must still recognise what the pre-mini setup wrote.
    #[test]
    fn setup_authored_layouts_include_the_pre_mini_full_layout() {
        let pre_mini = strip_mini(&full_layout());
        assert_ne!(pre_mini, full_layout());
        let all = setup_authored_layouts();
        assert!(all.contains(&pre_mini));
        assert!(all.contains(&pre_mini.replace("    tab focus=true {", "    tab name=\"shell\" focus=true {")));
        assert!(all.contains(&full_layout()));
    }

    /// ... and what the setup wrote while the mini rail was `size=4`.
    #[test]
    fn setup_authored_layouts_include_the_size_4_mini_full_layout() {
        let mini_4 = full_layout().replace("pane size=5 borderless=true {", "pane size=4 borderless=true {");
        assert_eq!(mini_4.matches("pane size=4 borderless=true {").count(), 3);
        let all = setup_authored_layouts();
        assert!(all.contains(&mini_4));
        assert!(all.contains(&mini_4.replace("    tab focus=true {", "    tab name=\"shell\" focus=true {")));
        assert_eq!(add_mini(&mini_4), None, "its rails already have a mini");
    }

    /// The example layout is load-bearing documentation (install.md and the
    /// troubleshooting swap entry both point at it): it must parse with the
    /// same v1-fallback parser Zellij's dialect needs, carry all three swap
    /// blocks routed through the `ui` template, and keep the two-template rule.
    #[test]
    fn example_layout_parses_and_carries_rail_swaps() {
        let example = include_str!("../../../examples/radar-sidebar.kdl");
        example.parse::<kdl::KdlDocument>().expect("example layout must be valid KDL");
        let f = analyze(example);
        assert!(f.has_default_template && f.has_swaps && f.has_rail && f.has_children_anchor);
        assert!(example.contains("new_tab_template"), "two-template rule");
        assert!(example.contains("tab_template name=\"ui\""), "swaps route through ui");
        assert_eq!(example.matches("swap_tiled_layout").count(), 3);
        // The mini rail rides right after the full rail in every rail-carrying template.
        let doc = example.parse::<kdl::KdlDocument>().unwrap();
        let layout = doc.nodes().iter().find(|n| n.name().value() == "layout").unwrap().children().unwrap();
        for name in ["default_tab_template", "new_tab_template", "tab_template"] {
            let node = layout
                .nodes()
                .iter()
                .find(|n| n.name().value() == name && (name != "tab_template" || n.get("name").is_some()))
                .unwrap_or_else(|| panic!("{name} missing"));
            let split = node.children().unwrap().nodes().first().unwrap().children().unwrap();
            let pane_sizes: Vec<String> =
                split.nodes().iter().filter_map(|p| p.get("size")).map(|v| v.to_string()).collect();
            assert_eq!(pane_sizes, ["32", "5"], "{name}: full rail then mini rail");
        }
        assert_mini_follows_each_rail(example, 3);
    }

    /// Drift guard: `full_layout()` must stay byte-equal to `run_assets/radar.kdl`
    /// — the file `run` embeds and materializes. If the fragment consts diverge
    /// from the file, this test breaks loudly so we fix one authoritative source
    /// instead of silently shipping two layouts that disagree.
    #[test]
    fn full_layout_matches_run_asset() {
        assert_eq!(
            full_layout(),
            include_str!("run_assets/radar.kdl"),
            "`full_layout()` must be byte-equal to src/cli/run_assets/radar.kdl; \
             adjust the fragment consts or the file to re-sync"
        );
    }
}
