// E2E tests: drive a real Zellij in a PTY, load the zj-radar plugin, and
// assert that the agent status a pane reports (OSC 7501, typed into the pane)
// renders in the sidebar.
//
// These are gated behind `--features e2e` and marked `#[ignore]` so that
// `cargo test` stays fast and hermetic. Run with:
//
//   cargo test --features e2e --test e2e -- --include-ignored
//
// or via:
//
//   just test-e2e
//
// Prerequisites:
//   - `zellij` 0.46.x on PATH
//   - The plugin wasm already built:
//     `cargo build --release --target wasm32-wasip1`

mod harness;

use harness::*;
use std::time::Duration;

/// Standard base64 (OSC 7501 wants `msg`/`title` values encoded).
fn b64(text: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in text.as_bytes().chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The OSC 7501 body of a `claude-code` root record: `state` is `working`,
/// `blocked`, `done`, `error` or `idle`; `msg` is the display text.
fn osc(state: &str, msg: &str) -> String {
    format!("state={state}:app=claude-code:msg={}", b64(msg))
}

/// The harness itself is an E2E dependency: every test must run on a private
/// Zellij server, even when the caller already has a live server and exports
/// XDG cache/config overrides. Prove the session exists through the harness's
/// socket while remaining invisible through an ordinary ambient CLI.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn harness_runs_on_a_private_zellij_server() {
    let wasm = plugin_wasm_path();
    assert!(wasm.exists(), "Plugin wasm not found at {:?}", wasm);
    let isolated = pre_grant_permissions(&wasm);
    let session_name = format!("zjr_isolation_{}", std::process::id());
    let session = ZellijSession::start(&session_name, &sidebar_layout(&wasm), &wasm, isolated);

    let private = session.isolated_session_names();
    assert!(
        private.iter().any(|name| name == &session_name),
        "private socket must list its own session; got {private:?}"
    );

    let ambient = ambient_session_names();
    assert!(
        ambient.iter().all(|name| name != &session_name),
        "E2E session leaked onto the ambient Zellij server; ambient={ambient:?}"
    );
}

/// The pane shells must never touch the caller's files through inherited
/// variables. A caller `HISTFILE` once reached the bash panes, which cut it
/// to its last 500 lines at startup and rewrote it with their commands on exit:
/// every E2E run truncated the developer's shell history. A 600-line
/// sentinel must come out of a session byte for byte.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn pane_shells_leave_the_callers_history_alone() {
    let wasm = plugin_wasm_path();
    assert!(wasm.exists(), "Plugin wasm not found at {:?}", wasm);
    let sentinel_dir = tempfile::TempDir::new().unwrap();
    let sentinel = sentinel_dir.path().join("history");
    let lines: String = (0..600).map(|n| format!("echo sentinel-{n}\n")).collect();
    std::fs::write(&sentinel, &lines).unwrap();

    // The server, and with it every pane, takes its environment at `start`.
    let previous = std::env::var_os("HISTFILE");
    std::env::set_var("HISTFILE", &sentinel);
    let session = ZellijSession::start(
        &format!("zjr_histfile_{}", std::process::id()),
        &sidebar_layout(&wasm),
        &wasm,
        pre_grant_permissions(&wasm),
    );
    match previous {
        Some(value) => std::env::set_var("HISTFILE", value),
        None => std::env::remove_var("HISTFILE"),
    }
    session.emit_program_status(&osc("working", "history"));
    drop(session);
    // A non-event: the startup cut already happened; give the killed panes'
    // shells time for their exit write too.
    std::thread::sleep(Duration::from_secs(2));

    let after = std::fs::read_to_string(&sentinel).unwrap();
    assert!(
        after == lines,
        "a pane shell rewrote the caller's HISTFILE: {} lines now, last: {:?}",
        after.lines().count(),
        after.lines().last()
    );
}

/// Smoke test: start Zellij with the plugin sidebar, report a working agent
/// over OSC 7501, and assert that its message appears in the rendered screen.
///
/// # How it works
/// 1. `pre_grant_permissions` seeds Zellij's `permissions.kdl` in a complete
///    isolated environment (never touches the real user cache).
/// 2. `ZellijSession::start` spawns Zellij with `--new-session-with-layout`
///    (works from inside an outer session) and a layout using `/tmp` as CWD
///    (avoids slow direnv/devenv init). It polls the PTY buffer until the
///    plugin's " RADAR" header appears. All Zellij subprocesses use the same
///    private HOME, XDG roots, and socket dir.
/// 3. `emit_program_status` types an OSC 7501 `printf` into the focused
///    terminal pane, so Zellij's own attention tracking sees the status and
///    hands it to the plugin in the pane manifest.
/// 4. We assert that "building" appears in the sidebar region, not the PTY
///    buffer (which also holds the terminal's own echo).
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn plugin_loads_and_renders_status() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {:?}. Build it first:\n  cargo build --release --target wasm32-wasip1",
        wasm
    );

    // Pre-grant plugin permissions so the modal prompt never fires.
    // Returns an isolated process environment — never touches the user's cache.
    let temp_home = pre_grant_permissions(&wasm);

    // Use a process-unique session name to avoid collisions on concurrent runs.
    let session_name = format!("zjr_smoke_{}", std::process::id());
    let layout = sidebar_layout(&wasm);

    eprintln!("[e2e] starting session '{}' with layout:\n{}", session_name, layout);
    let session = ZellijSession::start(&session_name, &layout, &wasm, temp_home);
    eprintln!("[e2e] plugin loaded (saw ' RADAR' in PTY)");

    session.emit_program_status(&osc("working", "building"));

    // Poll the vt100-parsed sidebar region (left 32 cols) for the agent's
    // activity, up to 5s. Asserting on the sidebar region — not pty_text() —
    // excludes the terminal scrollback, so a match is a real render, not a
    // false positive; and polling returns the instant the frame is ready
    // rather than fixed-sleeping.
    let appeared = session.wait_for_sidebar(32, "building", std::time::Duration::from_secs(5));
    let sidebar = sidebar_region(&session.screen(), 32);
    eprintln!("[e2e] sidebar region (32 cols):\n{}", sidebar);
    assert!(appeared, "sidebar should show the reported activity 'building';\nsidebar:\n{sidebar}");

    eprintln!("[e2e] PASS: found the reported status in the rendered sidebar");
}

/// `spinner_fps` (default 4) on the real frame: a running agent's spinner
/// must step several times a second, not once. Samples the rendered spinner
/// glyph every ~100ms for 2s and counts the changes: the 1 Hz spinner makes
/// ~2, the 4 Hz one ~8.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn spinner_steps_several_times_a_second_by_default() {
    let wasm = plugin_wasm_path();
    assert!(wasm.exists(), "Plugin wasm not found at {:?}", wasm);
    let temp_home = pre_grant_permissions(&wasm);
    let session_name = format!("zjr_fps_{}", std::process::id());
    let session = ZellijSession::start(&session_name, &sidebar_layout(&wasm), &wasm, temp_home);
    session.emit_program_status(&osc("working", "spinning"));
    assert!(session.wait_for_sidebar(32, "spinning", Duration::from_secs(5)), "the agent row must render");

    const SPINNER: [char; 10] = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
    let glyph = |s: &ZellijSession| {
        let screen = s.screen();
        let row = sidebar_row_index(&screen, 32, "spinning")?;
        sidebar_region(&screen, 32).lines().nth(row)?.chars().find(|c| SPINNER.contains(c))
    };
    let mut seen = Vec::new();
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_secs(2) {
        if let Some(g) = glyph(&session) {
            if seen.last() != Some(&g) {
                seen.push(g);
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let changes = seen.len().saturating_sub(1);
    eprintln!("[e2e] spinner sequence over 2s: {seen:?} ({changes} changes)");
    assert!(changes >= 5, "a 4 Hz spinner changes ~8 times in 2s (1 Hz: ~2); saw {changes}: {seen:?}");
}

/// Background tasks end to end through the real wasm plugin: an OSC 7501 child
/// record (`id=`) under a working agent must draw the `┊` task line, with the
/// record's `title` as its label — Zellij → manifest → merge → render on a
/// live rail, not the host-side renderer the insta snapshots pin.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn background_task_lines_render_on_the_live_rail() {
    let wasm = plugin_wasm_path();
    assert!(wasm.exists(), "Plugin wasm not found at {:?}", wasm);
    let isolated = pre_grant_permissions(&wasm);
    let session_name = format!("zjr_tasks_{}", std::process::id());
    let session = ZellijSession::start(&session_name, &sidebar_layout(&wasm), &wasm, isolated);
    let secs = std::time::Duration::from_secs(5);

    // Child first: Zellij sends PaneUpdate (the only carrier of the records)
    // only when the pane's resolved attention changes, and a child under a
    // root that is already working changes nothing. The root's Idle → Working
    // step then delivers both records in one PaneUpdate.
    session.emit_program_status(&format!("state=working:app=claude-code:id=b1:title={}", b64("Run tests")));
    session.emit_program_status(&osc("working", "fixing retries"));
    assert!(
        session.wait_for_sidebar(32, "┊", secs) && session.wait_for_sidebar(32, "Run tests", secs),
        "a child record should draw a task line;\nsidebar:\n{}\nterminal pane:\n{}",
        sidebar_region(&session.screen(), 32),
        session.dump_screen()
    );
}

/// Issue #46: a rail whose tab holds no terminal pane must not take the
/// session down. Zellij closes any tab with no selectable tiled pane
/// (`Screen::render` → `tabs_to_close`), and a `children` nested inside the
/// rail's split spawns no terminal when the tab body is empty (zellij#5618) —
/// so the pre-fix rail's load-time `set_selectable(false)` closed the only
/// tab, and the client printed "Bye from Zellij!" within ~50ms of the plugin
/// loading. The rail now stays selectable until a terminal shares its tab;
/// this drives the exact reporter layout, proves the session survives, then
/// opens a pane and proves the rail hands focus to it (goes passive).
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn rail_only_tab_keeps_the_session_alive() {
    let wasm = plugin_wasm_path();
    assert!(wasm.exists(), "Plugin wasm not found at {:?}", wasm);
    let temp_home = pre_grant_permissions(&wasm);
    let session_name = format!("zjr_railonly_{}", std::process::id());
    let layout = rail_only_tab_layout(&wasm);
    eprintln!("[e2e] starting rail-only session '{session_name}' with layout:\n{layout}");
    // `start` already waits for the rail's header, so the plugin has loaded
    // and rendered by the time this returns — the pre-fix crash landed within
    // ~50ms of that, so the steady-state check below is the assertion that
    // matters, not the start itself.
    let mut session = ZellijSession::start(&session_name, &layout, &wasm, temp_home);

    // A non-event ("the session stays up") can only be asserted by waiting it
    // out; 3s dwarfs the ~50-400ms the reporter and the local repro measured.
    std::thread::sleep(std::time::Duration::from_secs(3));
    let text = session.pty_text();
    assert!(
        session.is_alive() && !text.contains("Bye from Zellij"),
        "session died with only the rail in its tab; PTY tail:\n{}",
        text.chars().rev().take(400).collect::<String>().chars().rev().collect::<String>()
    );

    // Recovery path: opening a pane splits the (still selectable, focused)
    // rail. `new-pane` focuses the new pane itself, so this first probe only
    // proves a shell exists and the session still works. `$((1+1))` makes the
    // echoed OUTPUT distinguishable from the echoed keystrokes.
    session.run_action_checked(&["new-pane"]);
    let reached_shell = session.wait_until(std::time::Duration::from_secs(10), |s| {
        s.run_action(&["write-chars", "echo RAILONLY_$((1+1))"]);
        s.run_action(&["write", "13"]);
        std::thread::sleep(std::time::Duration::from_millis(500));
        s.pty_text().contains("RAILONLY_2")
    });
    assert!(
        reached_shell,
        "keystrokes never reached a shell after `new-pane`\nscreen:\n{}",
        screen_text(&session.screen())
    );

    // Passivity: the manifest has now shown the rail a terminal neighbor, so
    // it must have gone non-selectable. The rail is the LEFT pane of the
    // split; `move-focus left` would land on it if it were still selectable
    // and swallow the next probe. A passive pane refuses focus, so the shell
    // keeps it and echoes.
    session.run_action_checked(&["move-focus", "left"]);
    let rail_refused_focus = session.wait_until(std::time::Duration::from_secs(10), |s| {
        s.run_action(&["write-chars", "echo RAILONLY_$((2+2))"]);
        s.run_action(&["write", "13"]);
        std::thread::sleep(std::time::Duration::from_millis(500));
        s.pty_text().contains("RAILONLY_4")
    });
    assert!(
        rail_refused_focus,
        "after `move-focus left` keystrokes stopped reaching the shell — the rail is still selectable\nscreen:\n{}",
        screen_text(&session.screen())
    );

    // And the pre-fix contract holds: `exit` in the tab's LAST shell closes
    // the tab, and with it the only tab — the session ends. This is the arm a
    // level rule broke (rail flipped back to selectable on the emptied
    // manifest and out-raced Zellij's deferred tab-closing render); the latch
    // keeps the rail passive so Zellij's close wins.
    session.run_action(&["write-chars", "exit"]);
    session.run_action(&["write", "13"]);
    let ended = session.wait_until(std::time::Duration::from_secs(10), |s| s.pty_text().contains("Bye from Zellij"));
    assert!(
        ended && !session.is_alive(),
        "`exit` in the tab's last shell must end the single-tab session; it is still alive\nscreen:\n{}",
        screen_text(&session.screen())
    );
    eprintln!("[e2e] PASS: rail-only tab survived, went passive once a shell joined, and `exit` still closed it");
}

/// A real left click on the exact, one-based screen coordinate of the pending
/// glyph acknowledges through Zellij's mouse routing: the plugin asks Zellij to
/// mark the pane seen and the next manifest drops the hotspot. This is the
/// layer that the unreachable right-click implementation could never exercise
/// (zellij-org/zellij#5350).
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn clicking_pending_glyph_acknowledges_the_pane() {
    let wasm = plugin_wasm_path();
    let temp_home = pre_grant_permissions(&wasm);
    let session_name = format!("zjr_ack_glyph_{}", std::process::id());
    let session = ZellijSession::start(&session_name, &sidebar_layout(&wasm), &wasm, temp_home);
    session.emit_program_status(&osc("blocked", "approve glyph"));

    let ready =
        session.wait_until(std::time::Duration::from_secs(5), |s| sidebar_region(&s.screen(), 32).contains('✓'));
    let screen = session.screen();
    let sidebar = sidebar_region(&screen, 32);
    assert!(ready, "pending glyph must be visible before clicking; rail:\n{sidebar}");
    // The acknowledge hotspot sits on the first line that carries a `✓` (the
    // tab line; a tab hotspot acknowledges every pending pane in the tab).
    let row = sidebar.lines().position(|line| line.contains('✓')).expect("a line with the pending glyph");
    let glyph_col = sidebar
        .lines()
        .nth(row)
        .and_then(|line| {
            let prefix = line.split_once('✓')?.0;
            Some(unicode_width::UnicodeWidthStr::width(prefix))
        })
        .expect("the pane line's exact checkmark column") as u16
        + 1;

    // `click_at` is one-based screen space, whereas the runtime receives the
    // zero-based display-cell offset. The +1 is explicit at this boundary.
    let acknowledged = session.wait_until(std::time::Duration::from_secs(8), |s| {
        s.click_at(glyph_col, row as u16 + 1);
        !sidebar_region(&s.screen(), 32).contains('✓')
    });
    let after = sidebar_region(&session.screen(), 32);
    eprintln!("[e2e] pending glyph click col={}, row={} rail after:\n{}", glyph_col, row + 1, after);
    assert!(acknowledged, "exact glyph click must mark the pane seen and remove its hotspot; rail:\n{after}");
}

/// Multi-agent scenario: a working agent and a blocked ("needs-you") agent in
/// two different panes. Assert that the needs-you content ("approve") appears
/// in the rendered sidebar.
///
/// Uses a unique session name to avoid collisions with the smoke test when
/// both run in the same `cargo test` invocation.
///
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn multi_agent_needs_you_is_visible() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {:?}. Build it first:\n  cargo build --release --target wasm32-wasip1",
        wasm
    );

    let temp_home = pre_grant_permissions(&wasm);
    let session_name = format!("zjr_multi_{}", std::process::id());
    // Use a two-terminal layout so the plugin's tab_panes has TWO entries for
    // the tab, allowing both agents' states to aggregate and render.
    let layout = sidebar_layout_two_terminal(&wasm);

    eprintln!("[e2e] starting multi-agent session '{}' with two-terminal layout", session_name);
    let session = ZellijSession::start(&session_name, &layout, &wasm, temp_home);
    eprintln!("[e2e] plugin loaded");

    // A working agent in the focused pane, a blocked one in its sibling.
    session.emit_program_status(&osc("working", "building"));
    session.emit_program_status_in_next_pane(&osc("blocked", "approve?"));

    // Poll the vt100 sidebar region (not pty_text) for the needs-you agent's
    // activity — the pending pane is highest-severity, so its msg drives the
    // tab's detail line. Returns as soon as the frame is ready.
    let appeared = session.wait_until(std::time::Duration::from_secs(5), |s| {
        let sb = sidebar_region(&s.screen(), 32);
        sb.contains("approve")
    });
    let sidebar = sidebar_region(&session.screen(), 32);
    eprintln!("[e2e] sidebar region (32 cols):\n{}", sidebar);
    assert!(appeared, "pending (needs-you) agent must surface in the sidebar;\nsidebar:\n{sidebar}");

    eprintln!("[e2e] PASS: needs-you agent appeared in the rendered sidebar");
}

/// Line-per-pane structure test: two TRACKED panes in one tab must each render
/// as a distinct line in the sidebar (the redesign's doc scenario H).
///
/// Reports distinct statuses from both terminal panes and asserts — using
/// only the SIDEBAR REGION (left 32 columns of the vt100-parsed screen) — that
/// each pane's message appears on its own line. This avoids the false-positive
/// trap of checking `pty_text()`, which also contains the terminal panes'
/// scrollback.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn multi_pane_renders_one_line_per_pane() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {:?}. Build it first:\n  cargo build --release --target wasm32-wasip1",
        wasm
    );

    let temp_home = pre_grant_permissions(&wasm);
    let session_name = format!("zjr_lineper_{}", std::process::id());
    let layout = sidebar_layout_two_terminal(&wasm);

    eprintln!("[e2e] starting line-per-pane session '{}' with two-terminal layout", session_name);
    let session = ZellijSession::start(&session_name, &layout, &wasm, temp_home);
    eprintln!("[e2e] plugin loaded");

    // Pane A (focused) and pane B (its sibling) each report a distinct message.
    session.emit_program_status(&osc("working", "taska"));
    session.emit_program_status_in_next_pane(&osc("working", "taskb"));
    let five = std::time::Duration::from_secs(5);
    let _ = session.wait_for_sidebar(32, "taska", five) && session.wait_for_sidebar(32, "taskb", five);

    // Parse the final PTY frame through vt100 and extract the left 32 columns.
    let screen = session.screen();
    let sidebar = sidebar_region(&screen, 32);
    eprintln!("[e2e] sidebar region (32 cols):\n{}", sidebar);

    // Each row of the sidebar is a separate line in `sidebar`.
    // We look for: two different lines — one containing "taska", another
    // containing "taskb" — proving the line-per-pane layout.
    let lines: Vec<&str> = sidebar.lines().collect();

    let line_a = lines.iter().position(|l| l.contains("taska"));
    let line_b = lines.iter().position(|l| l.contains("taskb"));

    eprintln!("[e2e] pane-A message on sidebar row: {:?}", line_a);
    eprintln!("[e2e] pane-B message on sidebar row: {:?}", line_b);

    assert!(line_a.is_some(), "pane A (msg='taska') must appear in the sidebar region;\nsidebar:\n{}", sidebar);
    assert!(line_b.is_some(), "pane B (msg='taskb') must appear in the sidebar region;\nsidebar:\n{}", sidebar);
    assert_ne!(
        line_a, line_b,
        "pane A and pane B must appear on DIFFERENT sidebar lines (line-per-pane layout);\n\
         line_a={:?}, line_b={:?}\nsidebar:\n{}",
        line_a, line_b, sidebar
    );

    eprintln!("[e2e] PASS: two panes rendered on distinct sidebar lines (row {:?} vs row {:?})", line_a, line_b);
}

/// Focus cue, on the real frame: in the active multi-pane tab the focused
/// pane's line is painted on the header's bright band and its sibling on the
/// dimmer child band — and the cue follows `zellij action focus-next-pane`.
/// Also probes what focusing the rail itself does to the cue.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn focused_pane_line_is_highlighted_and_follows_focus() {
    let wasm = plugin_wasm_path();
    assert!(wasm.exists(), "Plugin wasm not found at {:?}", wasm);

    let temp_home = pre_grant_permissions(&wasm);
    let session_name = format!("zjr_focus_{}", std::process::id());
    let layout = sidebar_layout_two_terminal(&wasm);
    let session = ZellijSession::start(&session_name, &layout, &wasm, temp_home);

    session.emit_program_status(&osc("working", "taska"));
    session.emit_program_status_in_next_pane(&osc("working", "taskb"));
    assert!(
        session.wait_for_sidebar(32, "taska", Duration::from_secs(5))
            && session.wait_for_sidebar(32, "taskb", Duration::from_secs(5)),
        "both panes must render;\nsidebar:\n{}",
        sidebar_region(&session.screen(), 32)
    );

    // (row bg of pane A's line, row bg of pane B's line, row bg of the tab header)
    let bands = |s: &ZellijSession| {
        let screen = s.screen();
        let a = sidebar_row_index(&screen, 32, "taska").expect("taska row");
        let b = sidebar_row_index(&screen, 32, "taskb").expect("taskb row");
        let header = a.min(b) - 1;
        let bg = |row: usize| sidebar_row_bg_rgb(&screen, row as u16, 32);
        (bg(a), bg(b), bg(header), sidebar_region(&screen, 32))
    };

    // Pane A focused: A takes the header's band, B the dimmer child band.
    let lit_a = |s: &ZellijSession| {
        let (a, b, h, _) = bands(s);
        a == h && b != h
    };
    let ok = session.wait_until(Duration::from_secs(3), lit_a);
    let (a, b, h, sidebar) = bands(&session);
    eprintln!("[e2e] focus A: a={a:?} b={b:?} header={h:?}\n{sidebar}");
    assert!(ok, "focused pane A must share the header band, B must not: a={a:?} b={b:?} header={h:?}\n{sidebar}");

    // Move focus to B: the highlight must follow.
    session.run_action_checked(&["focus-next-pane"]);
    let lit_b = |s: &ZellijSession| {
        let (a, b, h, _) = bands(s);
        b == h && a != h
    };
    let ok = session.wait_until(Duration::from_secs(3), lit_b);
    let (a, b, h, sidebar) = bands(&session);
    eprintln!("[e2e] focus B: a={a:?} b={b:?} header={h:?}\n{sidebar}");
    assert!(ok, "after focus-next-pane, B must take the header band: a={a:?} b={b:?} header={h:?}\n{sidebar}");

    // Clicking an empty rail row must not blank the cue: the rail is
    // unselectable once a terminal shares its tab (`desired_selectable`), so
    // the click never moves focus off pane B.
    session.click_at(10, 22);
    std::thread::sleep(Duration::from_millis(800));
    let (a, b, h, sidebar) = bands(&session);
    eprintln!("[e2e] after rail click: a={a:?} b={b:?} header={h:?}\n{sidebar}");
    assert!(b == h && a != h, "a rail click must leave B highlighted: a={a:?} b={b:?} header={h:?}\n{sidebar}");

    // A floating pane: Zellij reports focus per layer, so tiled B keeps
    // `is_focused` while the floating pane is focused too. The shown floating
    // layer holds the user's focus — the cue must move to it.
    session.run_action_checked(&["new-pane", "--floating"]);
    std::thread::sleep(Duration::from_millis(800));
    session.emit_program_status(&osc("working", "taskf"));
    let bands3 = |s: &ZellijSession| {
        let screen = s.screen();
        let row = |needle| sidebar_row_index(&screen, 32, needle);
        let (a, b, f) = (row("taska")?, row("taskb")?, row("taskf")?);
        let bg = |r: usize| sidebar_row_bg_rgb(&screen, r as u16, 32);
        Some((bg(a), bg(b), bg(f), bg(a.min(b).min(f) - 1), sidebar_region(&screen, 32)))
    };
    let lit_f = |s: &ZellijSession| bands3(s).is_some_and(|(a, b, f, h, _)| f == h && a != h && b != h);
    let ok = session.wait_until(Duration::from_secs(4), lit_f);
    let state = bands3(&session);
    eprintln!("[e2e] floating focused: {state:?}");
    assert!(ok, "a focused, shown floating pane takes the cue: {state:?}");

    // Hide the floating layer: focus is back on tiled B.
    session.run_action_checked(&["toggle-floating-panes"]);
    let lit_b_again = |s: &ZellijSession| bands3(s).is_some_and(|(a, b, f, h, _)| b == h && a != h && f != h);
    let ok = session.wait_until(Duration::from_secs(4), lit_b_again);
    let state = bands3(&session);
    eprintln!("[e2e] floating hidden: {state:?}");
    assert!(ok, "with the floating layer hidden, tiled B holds the cue again: {state:?}");
}

/// Rendered-output fidelity: assert on the ACTUAL cells Zellij painted — both
/// text and color — not just substring match in the PTY stream.
///
/// After a working agent reports from the focused pane, the parsed sidebar must show:
///   1. the " RADAR" header on row 0;
///   2. the agent card as TWO rows — a tab row carrying the focus spine `▌` and a
///      running spinner glyph (one of `⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏`), and the next row carrying the
///      activity (`building`) and the Claude identity mark `✳` — proving the
///      two-line agent card layout survived the full plugin → Zellij → PTY
///      round-trip;
///   3. the focused card row painted with a truecolor surface band that DIFFERS
///      from the header's rail band — proving the Cards 3-tint hierarchy renders
///      end-to-end (the unit `tint_map` oracle, but on the real frame).
///
/// Robust to the spinner tick, pane-id assignment, and timing: it pins structure
/// and the color *relationship*, not exact RGB or a byte-for-byte frame.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn rendered_sidebar_paints_focused_card_with_text_and_tint() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {:?}. Build it first:\n  cargo build --release --target wasm32-wasip1",
        wasm
    );

    let temp_home = pre_grant_permissions(&wasm);
    let session_name = format!("zjr_render_{}", std::process::id());
    let layout = sidebar_layout(&wasm);
    let session = ZellijSession::start(&session_name, &layout, &wasm, temp_home);
    eprintln!("[e2e] plugin loaded");

    // Working agent on the focused pane → its tab is the active (focused) card.
    session.emit_program_status(&osc("working", "building"));
    let _ = session.wait_for_sidebar(32, "building", std::time::Duration::from_secs(5));

    let screen = session.screen();
    let sidebar = sidebar_region(&screen, 32);
    eprintln!("[e2e] sidebar region (32 cols):\n{}", sidebar);

    // (1) Header on row 0.
    let row0 = sidebar.lines().next().unwrap_or("");
    assert!(row0.contains("RADAR"), "row 0 must be the ' RADAR' header; got {row0:?}\nsidebar:\n{sidebar}");

    // (2) The agent card is two rows: a detail row carrying the activity +
    //     Claude mark, and the tab row above it carrying the focus spine + a
    //     running spinner glyph. Locate by the activity text (reliably rendered).
    let lines: Vec<&str> = sidebar.lines().collect();
    let detail_idx = sidebar_row_index(&screen, 32, "building")
        .unwrap_or_else(|| panic!("the agent activity 'building' must render in the sidebar;\nsidebar:\n{sidebar}"));
    assert!(
        lines[detail_idx].contains('✳'),
        "the Claude identity mark '✳' must render on the activity row; got {:?}\nsidebar:\n{sidebar}",
        lines[detail_idx]
    );
    let tab_idx = detail_idx.checked_sub(1).expect("the agent tab row must sit above its activity row");
    let tab_row = lines[tab_idx];
    assert!(
        tab_row.contains('▌'),
        "the focused agent's tab row must carry the focus spine '▌'; got {tab_row:?}\nsidebar:\n{sidebar}"
    );
    const SPINNER: [char; 10] = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
    assert!(
        tab_row.chars().any(|c| SPINNER.contains(&c)),
        "the running agent's tab row must carry a spinner glyph (one of {SPINNER:?}); got {tab_row:?}\nsidebar:\n{sidebar}"
    );

    // (3) The focused card row is painted with a truecolor surface band that
    //     differs from the header's rail band — the 3-tint hierarchy is visible
    //     in the real rendered frame.
    let card_bg = sidebar_row_bg_rgb(&screen, tab_idx as u16, 32);
    let header_bg = sidebar_row_bg_rgb(&screen, 0, 32);
    eprintln!("[e2e] focused-card bg={:?}, header bg={:?}", card_bg, header_bg);
    assert!(
        card_bg.is_some(),
        "focused card row must be painted with a truecolor surface in the real frame;\nsidebar:\n{sidebar}"
    );
    assert!(
        header_bg.is_some(),
        "header row must carry the truecolor rail band in the real frame;\nsidebar:\n{sidebar}"
    );
    assert_ne!(
        card_bg, header_bg,
        "the focused card tint must differ from the header rail band (3-tint hierarchy);\nsidebar:\n{sidebar}"
    );

    eprintln!("[e2e] PASS: focused card rendered with correct text + a distinct surface tint");
}

/// A completion (`final_state` with `final_msg`) on the focused pane, after a
/// working turn: Zellij reads the focused pane's completion as seen at once,
/// so the card's pane line goes Idle (`○`, still carrying the message) — and
/// no other row in the rail repeats it.
fn assert_seen_completion_leaves_no_other_row(session_tag: &str, final_state: &str, final_msg: &str) {
    let wasm = plugin_wasm_path();
    assert!(wasm.exists(), "Plugin wasm not found at {:?}", wasm);

    let temp_home = pre_grant_permissions(&wasm);
    let session_name = format!("{session_tag}_{}", std::process::id());
    let layout = sidebar_layout(&wasm);
    let session = ZellijSession::start(&session_name, &layout, &wasm, temp_home);

    session.emit_program_status(&osc("working", "turn in progress"));
    assert!(
        session.wait_for_sidebar(32, "turn in progress", Duration::from_secs(5)),
        "precondition: the working agent's activity must render first;\nsidebar:\n{}",
        sidebar_region(&session.screen(), 32)
    );

    // It finishes while the pane is still focused: the card's pane line
    // settles Idle with the message, and that is the only line carrying it.
    session.emit_program_status(&osc(final_state, final_msg));
    let only_the_idle_card_line = |s: &ZellijSession| {
        let sidebar = sidebar_region(&s.screen(), 32);
        let lines: Vec<&str> = sidebar.lines().filter(|l| l.contains(final_msg)).collect();
        lines.len() == 1 && lines[0].contains('○') && !sidebar.contains("turn in progress")
    };
    let settled = session.wait_until(Duration::from_secs(6), only_the_idle_card_line);
    let sidebar = sidebar_region(&session.screen(), 32);
    eprintln!("[e2e] post-{final_state} sidebar (32 cols):\n{sidebar}");
    assert!(settled, "a seen {final_state} must leave only its Idle card line;\nsidebar:\n{sidebar}");
    // And it stays that way: no later row repeats the message.
    let repeated = session.wait_until(Duration::from_secs(3), |s| !only_the_idle_card_line(s));
    let sidebar = sidebar_region(&session.screen(), 32);
    assert!(!repeated, "no other row may repeat the {final_state} message;\nsidebar:\n{sidebar}");
}

/// Behavior: a Done the user is WATCHING is seen at once and leaves no other row.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn focused_done_leaves_no_other_row() {
    assert_seen_completion_leaves_no_other_row("zjr_recede", "done", "deployed");
}

/// Behavior: an Error the user is watching is seen at once like a Done and
/// leaves no other row either.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn focused_error_leaves_no_other_row() {
    assert_seen_completion_leaves_no_other_row("zjr_errstay", "error", "tests failed");
}

/// THE headline interaction, end-to-end: a real mouse click on a tab's rail row
/// switches Zellij's active tab to that tab. Host tests pin the click→SwitchTab
/// resolution against the lockstep target map, but until now nothing exercised it
/// through an actual Zellij mouse event.
///
/// Setup: tab 1 carries the sidebar (from the layout). We open a second tab, give
/// each tab a tracked agent row (so both render a clickable rail line), then
/// return to tab 1 — the only tab showing the rail. We click tab 2's row and
/// assert Zellij switched the active tab, observed via `dump-screen` now showing
/// tab 2's terminal (its `ZPID=<pane2>` marker) — a signal *external* to the
/// rail's own rendering, so it proves the SwitchTab effect actually reached
/// Zellij rather than the rail merely repainting.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn click_on_a_tab_row_switches_the_active_tab() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {:?}. Build it first:\n  cargo build --release --target wasm32-wasip1",
        wasm
    );

    let temp_home = pre_grant_permissions(&wasm);
    let session_name = format!("zjr_click_{}", std::process::id());
    let layout = sidebar_layout(&wasm);
    let session = ZellijSession::start(&session_name, &layout, &wasm, temp_home);

    // Tab 1's terminal pane (echoes ZPID=<pane1>) + a tracked agent row ("alpha").
    let pane1 = session.discover_terminal_pane_id();
    eprintln!("[e2e] tab1 pane_id={}", pane1);
    session.emit_program_status(&osc("working", "alpha"));

    // Open tab 2 (default layout → no sidebar). new-tab focuses it; discover its
    // pane id (echoes ZPID=<pane2>), then give it a tracked row ("beta"). The
    // tab-1 plugin instance sees both tabs' panes via the global pane manifest,
    // so its rail renders a row for tab 2 even though tab 2 has no sidebar.
    session.run_action(&["new-tab"]);
    std::thread::sleep(std::time::Duration::from_millis(800));
    let pane2 = session.discover_terminal_pane_id();
    eprintln!("[e2e] tab2 pane_id={}", pane2);
    assert_ne!(pane1, pane2, "tab 2 must have a distinct terminal pane id");
    session.emit_program_status(&osc("working", "beta"));

    // Return to tab 1 — the only tab showing the rail we will click. go-to-tab is
    // fire-and-forget and can be dropped under load, so poll-retry it until
    // dump-screen confirms tab 1's terminal (ZPID=pane1) is focused. This both
    // performs the switch and serves as the precondition.
    let on_tab1 = session.wait_until(std::time::Duration::from_secs(8), |s| {
        s.run_action(&["go-to-tab", "1"]);
        s.dump_screen().contains(&format!("ZPID={pane1}"))
    });
    assert!(on_tab1, "could not return to tab 1 before the click");

    // Both tab rows must render in tab 1's rail before we can click tab 2's.
    // Retain the exact screen that satisfied the poll: a subsequent timer render
    // may otherwise make the row lookup observe a different frame.
    let mut screen = session.screen();
    let ready = session.wait_until(std::time::Duration::from_secs(6), |s| {
        screen = s.screen();
        let sb = sidebar_region(&screen, 32);
        sb.contains("alpha") && sb.contains("beta")
    });
    let sidebar = sidebar_region(&screen, 32);
    eprintln!("[e2e] rail before click (32 cols):\n{}", sidebar);
    assert!(ready, "both tab rows must render in tab 1's rail before clicking;\nsidebar:\n{sidebar}");

    // Click tab 2's rail row. Every rendered line of a tab's card carries that
    // tab's SwitchTab target, so the "beta" detail row is a valid click point.
    // Re-issue the click on each poll: a single synthetic mouse event can be
    // dropped under load, and re-clicking is idempotent (clicking tab 2 once it
    // is already active is a no-op). Assert the switch via dump-screen showing
    // tab 2's terminal — external to the rail's own rendering, so it proves the
    // SwitchTab effect reached Zellij.
    let row2 = sidebar_row_index(&screen, 32, "beta").expect("tab 2 row must be locatable in the rail");
    let click_row = (row2 + 1) as u16;
    eprintln!("[e2e] clicking tab 2 row at sidebar index {} (screen row {})", row2, click_row);
    let switched = session.wait_until(std::time::Duration::from_secs(8), |s| {
        s.click_at(3, click_row);
        s.dump_screen().contains(&format!("ZPID={pane2}"))
    });
    eprintln!("[e2e] dump-screen after click:\n{}", session.dump_screen());
    assert!(
        switched,
        "clicking tab 2's rail row must switch Zellij's active tab to tab 2 \
         (dump-screen should show ZPID={pane2})"
    );

    eprintln!("[e2e] PASS: a real rail click switched the active tab end-to-end");
}

/// A manual tab name must survive the user switching to another tab — i.e. to
/// another plugin instance. Pre-fix every instance held rename authority over
/// every tab, so a background instance could land a rename computed from a
/// stale snapshot on top of the user's name. Two tabs is the smallest
/// configuration with a foreign instance; the bug itself is a timing race that
/// does not reproduce deterministically, so this is a live probe of the
/// ownership path (the owner names its tab; a foreign instance never renames
/// it), not a regression pin — `sidebar_instance_never_renames_a_foreign_tab`
/// in the runtime tests is the pin.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn manual_tab_name_survives_switch_to_another_plugin_instance() {
    use std::time::{Duration, Instant};

    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );
    let isolated = pre_grant_permissions(&wasm);
    let session_name = format!("zjr_manual_name_{}", std::process::id());
    let layout = runtime_sidebar_tabs_layout(&wasm);
    let session = ZellijSession::start(&session_name, &layout, &wasm, isolated);

    // Tab 1 is active. Leave a terminal marker so the navigation back to it is
    // confirmed independently of either tab's mutable name.
    let pane1 = session.discover_terminal_pane_id();

    // Create tab 2 through `new_tab_template` and wait for its OWN instance to
    // auto-name it: a non-default name proves the new instance loaded and its
    // ownership resolved (the user renames a normal, fully-created tab).
    session.run_action(&["new-tab", "--cwd", "/home"]);
    let tab2_ready = session.wait_until(Duration::from_secs(10), |s| {
        let names = s.tab_names();
        names.len() == 2 && names.last().is_some_and(|name| !name.starts_with("Tab #"))
    });
    assert!(tab2_ready, "tab 2 never completed its initial auto-name; got {:?}", session.tab_names());

    // Rename tab 2 by its stable id, not the focused tab. `rename-tab` with no
    // id targets whatever tab the attached client has focused, and after
    // `new-tab` that focus can still be settling — the rename then lands on
    // nothing observable and the test flakes with "never landed" (issue #34).
    // Zellij tab ids are 0-based (the first tab is id 0), so the second tab is
    // id 1 — distinct from `go-to-tab`, which is 1-based by position.
    let manual_name = "keep-this-manual-name";
    session.run_action_checked(&["rename-tab", "--tab-id", "1", manual_name]);
    let (renamed, timeline) = session
        .sample_tab_names_until(Duration::from_secs(5), |names| names.get(1).is_some_and(|name| name == manual_name));
    assert!(renamed, "manual rename never landed; tab-name timeline (elapsed → names) was {timeline:?}");

    // Switch to tab 1 (a different instance) and hold on Zellij's authoritative
    // tab names for a few seconds: a rename from any instance would show here.
    let on_tab1 = session.wait_until(Duration::from_secs(8), |s| {
        s.run_action(&["go-to-tab", "1"]);
        s.dump_screen().contains(&format!("ZPID={pane1}"))
    });
    assert!(on_tab1, "could not navigate from tab 2 to tab 1");

    let deadline = Instant::now() + Duration::from_secs(3);
    let mut observed_preserved = false;
    let mut overwritten = None;
    let mut last_names = Vec::new();
    while Instant::now() < deadline {
        last_names = session.tab_names();
        match last_names.get(1) {
            Some(name) if name == manual_name => observed_preserved = true,
            Some(_) => {
                overwritten = Some(last_names.clone());
                break;
            }
            // `query-tab-names` can briefly return an empty successful response
            // while the client switches tabs. That is no observation, not proof
            // that the host replaced the name; keep polling for a full snapshot.
            None => {}
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(
        overwritten.is_none(),
        "switching tabs overwrote tab 2's manual name; names={:?};\nsidebar:\n{}",
        overwritten.unwrap_or_default(),
        sidebar_region(&session.screen(), 32)
    );
    assert!(
        observed_preserved,
        "query-tab-names never returned a complete post-switch snapshot; last names={last_names:?};\nsidebar:\n{}",
        sidebar_region(&session.screen(), 32)
    );
}

/// A pane's attention reaches the plugin instance in *every* tab, not just the
/// tab whose pane reported it: a status emitted in tab one must appear in tab
/// two's rail too (Zellij hands the new manifest to the instance of the tab
/// that becomes active).
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn native_attention_reaches_background_tab_instances() {
    use std::time::Duration;
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );
    let temp_home = pre_grant_permissions(&wasm);
    let session_name = format!("zjr_xclear_{}", std::process::id());
    let layout = two_sidebar_tabs_layout(&wasm);
    let session = ZellijSession::start(&session_name, &layout, &wasm, temp_home);

    // Discover each tab's terminal pane id. The rail lists ALL tab names on every
    // tab, so switches are confirmed by the per-tab `ZPID` echo (unique per pane),
    // not by rail text. go-to-tab is fire-and-forget, so retry until discovery
    // returns tab two's (distinct) pane id.
    let pane1 = session.discover_terminal_pane_id();
    let mut pane2 = pane1;
    for _ in 0..10 {
        session.run_action(&["go-to-tab", "2"]);
        std::thread::sleep(Duration::from_millis(500));
        let p = session.discover_terminal_pane_id();
        if p != pane1 && p != 0 {
            pane2 = p;
            break;
        }
    }
    eprintln!("[e2e] pane1(tab one)={pane1}  pane2(tab two)={pane2}");
    assert_ne!(pane1, pane2, "could not switch to tab two to discover its pane");

    // Back to tab one, then report a working agent from its terminal.
    let back1 = session.wait_until(Duration::from_secs(8), |s| {
        s.run_action(&["go-to-tab", "1"]);
        s.dump_screen().contains(&format!("ZPID={pane1}"))
    });
    assert!(back1, "could not return to tab one to report the status");
    session.emit_program_status(&osc("working", "elsewhere"));

    // Tab one's OWN instance must show it (baseline).
    let seen_on_1 = session.wait_for_sidebar(32, "elsewhere", Duration::from_secs(10));
    assert!(seen_on_1, "tab one's own rail should show the status;\n{}", sidebar_region(&session.screen(), 32));

    // THE QUESTION: switch to tab two and read ITS rail. Does the other
    // instance also show tab one's agent?
    let on2 = session.wait_until(Duration::from_secs(8), |s| {
        s.run_action(&["go-to-tab", "2"]);
        s.dump_screen().contains(&format!("ZPID={pane2}"))
    });
    assert!(on2, "could not switch to tab two to read its rail");
    let converged =
        session.wait_until(Duration::from_secs(6), |s| sidebar_region(&s.screen(), 32).contains("elsewhere"));
    let tab2 = sidebar_region(&session.screen(), 32);
    eprintln!("[e2e] tab-two rail (other instance):\n{tab2}");
    assert!(converged, "CONVERGENCE: tab two's instance does NOT show tab one's agent. tab-two rail:\n{tab2}");
}

/// The first-run grant path: with no cached grant, the rail itself calls
/// `request_permission` at load (no onboarding float, no deferral), so Zellij
/// shows its prompt in the rail pane. `ZellijSession::start` answers it the
/// way a user would (focus the rail, press `y`); the rail must then come up
/// past the `needs_permission` face, and the prompt must have listed every
/// requested permission, `ReadPaneContents` included.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn ungranted_rail_is_enabled_by_its_own_prompt() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );

    // Ungranted: an isolated HOME with nothing in permissions.kdl.
    let session_name = format!("zjr_grant_{}", std::process::id());
    let session = ZellijSession::start(&session_name, &sidebar_layout(&wasm), &wasm, isolated_temp_home());

    let pty = session.pty_text();
    assert!(pty.contains("Allow? (y/n)"), "an ungranted rail must prompt from its own pane");
    assert!(pty.contains("Read pane contents"), "the prompt must request ReadPaneContents");
    // A live rail lists the shell's pane (`⦿`): a rail still waiting for its
    // grant shows only its ` RADAR` header, which would pass the check below.
    let live = session.wait_until(Duration::from_secs(10), |s| sidebar_region(&s.screen(), 32).contains('⦿'));
    let rail = sidebar_region(&session.screen(), 32);
    assert!(live, "the answered prompt must bring the rail to life;\nsidebar:\n{rail}");
    eprintln!("[e2e] post-grant sidebar (32 cols):\n{rail}");
    assert!(!rail.contains("needs permission"), "the answered prompt must enable the rail;\nsidebar:\n{rail}");
}

/// A session created detached (`zellij attach --create-background`) loads its
/// rails with no client connected. On Zellij 0.45.1 the cached grant's
/// `PermissionRequestResult` was lost in that window and the rails stayed on
/// the `needs_permission` face forever. With a pre-seeded grant, once a client
/// attaches every rail must be live: both tabs' rails render the tab rows, and
/// a click on tab one's rail switches to tab two.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn background_created_session_rails_get_their_grant() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );
    let session_name = format!("zjr_bg_{}", std::process::id());
    let session =
        ZellijSession::start_background(&session_name, &two_sidebar_tabs_layout(&wasm), pre_grant_permissions(&wasm));

    let live = |s: &ZellijSession| {
        let rail = sidebar_region(&s.screen(), 32);
        rail.contains("one") && rail.contains("two") && !rail.contains("needs permission")
    };

    // Tab one's rail: granted, so it lists both tabs.
    let mut screen = session.screen();
    let one_live = session.wait_until(Duration::from_secs(10), |s| {
        screen = s.screen();
        live(s)
    });
    let rail = sidebar_region(&screen, 32);
    eprintln!("[e2e] tab-one rail after attach:\n{rail}");
    assert!(one_live, "tab one's rail must leave the needs-permission face after attach;\nsidebar:\n{rail}");

    // A real click on tab two's row must switch tabs: tab one's terminal
    // (ZPID=pane1) is no longer the focused pane.
    let pane1 = session.discover_terminal_pane_id();
    let row = sidebar_row_index(&session.screen(), 32, "two").expect("tab two's row must be in the rail");
    let switched = session.wait_until(Duration::from_secs(8), |s| {
        s.click_at(3, (row + 1) as u16);
        let p = s.discover_terminal_pane_id();
        p != 0 && p != pane1
    });
    assert!(switched, "clicking tab two's row must switch the active tab;\n{}", session.dump_screen());

    // Tab two's rail is a second instance with its own request.
    let two_live = session.wait_until(Duration::from_secs(10), live);
    let rail = sidebar_region(&session.screen(), 32);
    eprintln!("[e2e] tab-two rail:\n{rail}");
    assert!(two_live, "tab two's rail must leave the needs-permission face;\nsidebar:\n{rail}");
}

/// ICH-670: with the grant cached, a client's rails wait only for Zellij to
/// answer from its cache. The full rail used to paint its needs-permission
/// face in that window, a false alarm on every attach and session switch: a
/// second client attaching to a session with mini rails drew it. Neither
/// client may: the PTY buffer keeps every frame, so a single flashed frame
/// fails the test. It sees the full rail's text only: the mini's warning is
/// cut to ` ⚠…` and its pane is collapsed here, so the runtime unit tests
/// guard the mini. The flash depends on timing, so the test is a probabilistic
/// guard: with the wasm from before the fix it failed in most runs, not all.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn a_client_with_the_grant_cached_never_sees_needs_permission() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );
    let a = ZellijSession::start(
        &format!("zjr_flash_{}", std::process::id()),
        &mini_rail_tabs_layout(&wasm),
        &wasm,
        pre_grant_permissions(&wasm),
    );
    let wait = Duration::from_secs(10);
    let live = |s: &ZellijSession| {
        let rail = sidebar_region(&s.screen(), 32);
        rail.contains("one") && rail.contains("two")
    };

    assert!(a.wait_until(wait, live), "the first client's rail never came up:\n{}", sidebar_region(&a.screen(), 32));
    assert!(a.wait_until(wait, |s| ready_minis(s) == 2), "the mini rails never named their panes: {:?}", a.panes());
    // Declared after `a`, so it drops first; `a` owns the isolated root.
    let other = a.attach_client();
    assert!(
        other.wait_until(wait, live),
        "the second client's rail never came up:\n{}",
        sidebar_region(&other.screen(), 32)
    );
    // The flash would come before the minis' grants: past the last wait (2.1 s).
    std::thread::sleep(Duration::from_secs(5));
    for (who, client) in [("first", &a), ("second", &other)] {
        assert!(!client.pty_text().contains("needs permission"), "the {who} client saw the needs-permission face");
    }
    eprintln!("[e2e] PASS: no client saw needs-permission with the grant cached");
}

/// Regression pin: the rail paints every column of its pane, not just most of
/// it. Reported live (ghostty): the focused card's bright background band
/// appeared to stop 1-2 columns short of the rail pane's right edge. Reading
/// `crates/plugin/src/lib.rs::render` and `crates/plugin/src/render.rs`'s
/// `paint_card_line`/`render_header` showed every painted band is padded to
/// exactly the `width` Zellij hands the plugin — so a real shortfall could
/// only come from Zellij reporting fewer `cols` than the pane's true
/// on-screen width (an off-by-N upstream of the plugin).
///
/// This drives a REAL Zellij (`size=32 borderless=true` rail, mirroring the
/// live layout) with a focused, active card (`tab.active` selects
/// `surface_active` — the same tint implicated in the report) and reads the
/// OUTER vt100 screen — the terminal's own view of what Zellij emitted, not
/// anything internal to the plugin. It pins: painted-last-col ==
/// pane-last-col (30: under Zellij 0.46's default `pane_frame_style
/// "titles"`, a `size=32 borderless=true` pane that is not on the right edge
/// keeps column 31 for the boundary, so its content is columns `0..=30`) on
/// both the header row and the focused card's row.
///
/// A 41-outer-width sweep and live mid-session resizes were also run during
/// the investigation and found zero gap at every point; those aren't kept
/// here (too slow for CI). This test is the load-bearing pin: it proves the
/// plugin-output → outer-terminal seam is gap-free, so the live shortfall is
/// a ghostty-side presentation artifact, not a zj-radar under-paint bug.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn rail_paints_every_column_of_its_pane() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );

    let temp_home = pre_grant_permissions(&wasm);
    let session_name = format!("zjr_probe3_{}", std::process::id());
    // Mirrors the user's live layout shape: rail pane size=32 borderless=true
    // on the left, content pane on the right. This is exactly `sidebar_layout`.
    let layout = sidebar_layout(&wasm);
    eprintln!("[e2e] layout:\n{layout}");
    let session = ZellijSession::start(&session_name, &layout, &wasm, temp_home);
    eprintln!("[e2e] plugin loaded");

    // Active/working status on the sole tab's pane -> tab.active is true (only
    // one tab exists and it's the focused one) -> card_tint picks
    // theme.surface_active for its row (crates/plugin/src/render.rs card_tint).
    session.emit_program_status(&osc("working", "building"));
    let _ = session.wait_for_sidebar(40, "building", std::time::Duration::from_secs(5));

    let screen = session.screen();
    let (screen_rows, screen_cols) = screen.size();
    eprintln!("[e2e] outer vt100 screen size: rows={screen_rows} cols={screen_cols}");

    let sidebar = sidebar_region(&screen, 40);
    eprintln!("[e2e] left-40-col region:\n{sidebar}");

    // Locate the focused card's tab row (spine '▌' + spinner), same technique
    // as `rendered_sidebar_paints_focused_card_with_text_and_tint`.
    let detail_idx =
        sidebar_row_index(&screen, 40, "building").expect("the agent activity 'building' must render in the sidebar");
    let tab_idx = detail_idx.checked_sub(1).expect("the agent tab row must sit above its activity row") as u16;
    eprintln!("[e2e] header row=0, focused-card tab row={tab_idx}, detail row={detail_idx}");

    // Per-column background dump, columns 0..40, for both rows.
    fn dump_row_bg(screen: &vt100::Screen, row: u16, upto: u16) -> Vec<(u16, vt100::Color, String)> {
        (0..upto)
            .map(|c| {
                let cell = screen.cell(row, c);
                let bg = cell.map(|x| x.bgcolor()).unwrap_or(vt100::Color::Default);
                let ch = cell.map(|x| x.contents()).unwrap_or_default();
                (c, bg, ch)
            })
            .collect()
    }

    // End of the painted run that starts at col 0: since Zellij 0.46 the
    // sibling pane paints its own background, so "last painted col" overall
    // would land in the sibling.
    fn last_painted_col(dump: &[(u16, vt100::Color, String)]) -> Option<u16> {
        dump.iter().take_while(|(_, bg, _)| !matches!(bg, vt100::Color::Default)).last().map(|(c, _, _)| *c)
    }

    fn fmt_dump(dump: &[(u16, vt100::Color, String)]) -> String {
        dump.iter()
            .map(|(c, bg, ch)| {
                let bgs = match bg {
                    vt100::Color::Default => "default".to_string(),
                    vt100::Color::Idx(i) => format!("idx({i})"),
                    vt100::Color::Rgb(r, g, b) => format!("rgb({r},{g},{b})"),
                };
                let chs = if ch.trim().is_empty() { "' '".to_string() } else { format!("{ch:?}") };
                format!("  col={c:2} bg={bgs:<14} ch={chs}")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    let header_dump = dump_row_bg(&screen, 0, 40);
    let card_dump = dump_row_bg(&screen, tab_idx, 40);

    eprintln!("[e2e] === header row (0) per-column dump ===\n{}", fmt_dump(&header_dump));
    eprintln!("[e2e] === focused-card row ({tab_idx}) per-column dump ===\n{}", fmt_dump(&card_dump));

    let header_last = last_painted_col(&header_dump);
    let card_last = last_painted_col(&card_dump);

    // The rail pane is `size=32 borderless=true`. Under the default
    // `pane_frame_style "titles"` Zellij still reserves the pane's last column
    // for the boundary to the sibling (`pane_content_offset` in
    // zellij-server's tiled_panes), so the plugin gets 31 columns: [0, 30].
    const EXPECTED_PANE_LAST_COL: u16 = 30; // 0-indexed; 31 content columns.

    eprintln!(
        "[e2e] header last painted col = {:?} (expected pane last col = {})",
        header_last, EXPECTED_PANE_LAST_COL
    );
    eprintln!(
        "[e2e] focused-card last painted col = {:?} (expected pane last col = {})",
        card_last, EXPECTED_PANE_LAST_COL
    );

    // Report what's immediately to the right of the expected boundary, so we
    // can see whether col 32+ is sibling-pane content (proving the plugin's
    // own band stopped at 31) or still rail-colored (proving the plugin
    // painted further right than expected).
    eprintln!(
        "[e2e] columns 28..40 header:  {:?}",
        header_dump[28..40].iter().map(|(c, bg, ch)| format!("{c}:{bg:?}:{ch:?}")).collect::<Vec<_>>()
    );
    eprintln!(
        "[e2e] columns 28..40 card:    {:?}",
        card_dump[28..40].iter().map(|(c, bg, ch)| format!("{c}:{bg:?}:{ch:?}")).collect::<Vec<_>>()
    );

    // Decisive assertions, written so failures self-document the exact
    // shortfall (or confirm full coverage) in the panic message.
    assert_eq!(
        header_last,
        Some(EXPECTED_PANE_LAST_COL),
        "VERDICT DATA: header row's last painted column is {header_last:?}, expected \
         {EXPECTED_PANE_LAST_COL} (pane content's last column, size=32 borderless=true). \
         If this is Some(n) with n < {EXPECTED_PANE_LAST_COL}, the plugin/harness paints \
         exactly up to col n and the remaining columns up to {EXPECTED_PANE_LAST_COL} are \
         unpainted WITHIN the pane region as this outer terminal sees it -> plugin \
         under-paints relative to the pane. If None, no truecolor bg was found at all \
         (broken probe or theme). Full dumps above."
    );
    assert_eq!(
        card_last,
        Some(EXPECTED_PANE_LAST_COL),
        "VERDICT DATA: focused-card row's last painted column is {card_last:?}, expected \
         {EXPECTED_PANE_LAST_COL} (pane region's last column). Same interpretation as the \
         header assertion. Full dumps above."
    );

    eprintln!(
        "[e2e] VERDICT: painted span covers the full advertised pane width \
         (last col {EXPECTED_PANE_LAST_COL}) for both header and focused-card rows \
         in this PTY+vt100 harness. If this test PASSES, the plugin paints every \
         column Zellij hands it and the pane region is fully covered here — any \
         live-ghostty shortfall is not reproduced at the plugin-output/outer-terminal \
         seam this harness observes, pointing at a ghostty-side (or ghostty+font) \
         rendering artifact rather than a plugin under-paint bug."
    );
}

/// Cross-session e2e: TWO independently-started, real Zellij servers — not
/// two tabs of one server (that's `native_attention_reaches_background_tab_
/// instances`) — proving the whole cross-session feature works between
/// separate processes, WITHOUT any session-manager trigger: B's agent
/// attention (OSC 7501) reaches A's plugin through Zellij's
/// `GlobalAttentionUpdate`, A renders a badge line for B, and A's
/// `session-next` (+ idle-commit ~1s later) really calls Zellij's
/// `switch_session`, physically reattaching A's PTY client onto B.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn session_next_switches_to_the_session_with_attention() {
    use std::time::Duration;

    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );

    let temp_home = pre_grant_permissions(&wasm);
    let pid = std::process::id();
    let layout = sidebar_layout(&wasm);

    // `a` owns the isolated root (deletes it on drop); `b` is a sibling on the
    // SAME private server socket dir + cache root (see `start_sibling`'s doc) — the
    // two servers are otherwise completely independent processes, exactly
    // like two real terminal windows a user opened separately.
    let a = ZellijSession::start(&format!("zjr_xsess_a_{pid}"), &layout, &wasm, temp_home);
    eprintln!("[e2e] session A ({}) loaded", a.name);
    let b = a.start_sibling(&format!("zjr_xsess_b_{pid}"), &layout);
    eprintln!("[e2e] session B ({}) loaded (sibling of A, shared private server)", b.name);

    // Give B an agent needing attention, over OSC 7501: Zellij's attention
    // tracking reports it to A through `GlobalAttentionUpdate` (needs_you=1)
    // — the fact A's badge assertion below needs to have crossed sessions.
    // `msg` is base64 for "pick one".
    let pane_b = b.discover_terminal_pane_id();
    eprintln!("[e2e] B terminal pane_id={pane_b}");
    b.emit_program_status("state=blocked:app=claude-code:kind=question:msg=cGljayBvbmU=");

    // A `working` status in A's OWN terminal arms A's Fast cadence
    // (an active `Running` row animates every tick — see
    // `timer_should_continue`/`needs_fast_ticks`) without giving A any
    // attention of its own, so A's badge line stays bare and the needle
    // below can only match B's line. Attention no longer orders the badge.
    a.emit_program_status(&osc("working", "keep-fast"));

    // A's badge must show B's name TOGETHER WITH the attention glyph+count —
    // not just B's bare name — this needle also rules out the degenerate
    // case of a badge line with a name but zero counts.
    // `Status::Pending`'s Plain glyph (the `statuses!` table in crates/plugin/src/status.rs).
    let attention_glyph = '◆';
    let needle = format!("{} 1{attention_glyph}", b.name);
    let saw_badge = a.wait_until(Duration::from_secs(10), |s| sidebar_region(&s.screen(), 32).contains(&needle));
    eprintln!("[e2e] A's rail (32 cols):\n{}", sidebar_region(&a.screen(), 32));
    assert!(
        saw_badge,
        "A's badge never showed {needle:?}. Either Zellij never raised B's pane from the OSC 7501 \
         `blocked` record, or A's `GlobalAttentionUpdate` never reached the badge. See the \
         printed rail above.",
    );
    eprintln!("[e2e] PASS: A's badge shows B needing attention (GlobalAttentionUpdate)");

    // Cycle from A. `Sessions::ordered()` sorts every session by name and
    // the first tap selects the entry after the current one — B sorts right
    // after A, so a single `session-next` tap selects it outright.
    // The actual switch is a LATER idle-commit (`timer`'s `Sessions::tick`),
    // firing on the very next Fast tick after the tap (~1s here, since A's
    // `running` row above keeps Fast armed) — not an immediate effect of the
    // pipe call itself.
    a.run_action(&["pipe", "--name", "zj_radar.cmd.v1", "--", "session-next"]);

    // After the idle-commit fires, `Effect::SwitchSession` calls Zellij's
    // `switch_session_with_focus`, which reattaches A's OWN PTY CLIENT onto
    // session B — session "radar-a" itself keeps running (headless), so
    // `a.dump_screen()` (which explicitly targets session A BY NAME through
    // a fresh `--session radar-a action ...` connection) would keep dumping
    // A's own terminal FOREVER and could never observe this. Only A's raw
    // PTY buffer (`pty_text()`) reflects what the physical client is
    // actually attached to now. The marker `discover_terminal_pane_id`
    // already echoed into B's terminal (`ZPID=<pane_b>`) is still on B's
    // screen (nothing since has overwritten it), so it can only show up in
    // A's PTY stream if that PTY is now rendering B's screen — the same
    // marker-based external-signal technique `click_on_a_tab_row_switches_
    // the_active_tab` uses to confirm a real `SwitchTab`, applied here to a
    // real `SwitchSession`.
    let marker = format!("ZPID={pane_b}");
    let switched = a.wait_until(Duration::from_secs(8), |s| s.pty_text().contains(&marker));
    if !switched {
        let tail: String = a.pty_text().chars().rev().take(1000).collect::<String>().chars().rev().collect();
        eprintln!("[e2e] A's PTY tail after failed switch wait:\n{tail}");
    }
    assert!(
        switched,
        "session-next's idle-commit must switch_session A's client onto B; A's PTY never \
         showed B's marker {marker:?} (session-next tapped, ~1 Fast tick should commit it)"
    );
    eprintln!("[e2e] PASS: session-next committed and A's client switched onto B");
}

/// ICH-649: an expanded peer lists a tab that holds only an idle shell.
/// Zellij 0.46 sends no `GlobalAttentionUpdate` item for an idle pane never
/// seen active, so only the `SessionPreview` the expand asks for can show it.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn an_expanded_peer_lists_its_idle_only_tab() {
    use std::time::Duration;

    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );
    let temp_home = pre_grant_permissions(&wasm);
    let pid = std::process::id();
    let layout = sidebar_layout(&wasm);
    let tree_layout = layout.replacen(".wasm\"", ".wasm\" { session_tree true; }", 1);
    assert_ne!(tree_layout, layout, "the rail's plugin node must take the option");

    let a = ZellijSession::start(&format!("zjr_tree_a_{pid}"), &tree_layout, &wasm, temp_home);
    let b = a.start_sibling(&format!("zjr_tree_b_{pid}"), &layout);
    let idle_tab = "idle-only";
    b.run_action_checked(&["new-tab", "--name", idle_tab]);
    b.run_action_checked(&["go-to-tab", "1"]);

    // A lists B (collapsed) once the global update crosses sessions.
    let listed = a.wait_until(Duration::from_secs(10), |s| sidebar_region(&s.screen(), 32).contains(&b.name));
    assert!(listed, "A's rail never listed {}:\n{}", b.name, sidebar_region(&a.screen(), 32));
    assert!(!sidebar_region(&a.screen(), 32).contains(idle_tab), "a collapsed peer shows no tab");

    a.run_action(&["pipe", "--name", "zj_radar.cmd.v1", "--", &format!("session-expand 1 {}", b.name)]);
    let shown = a.wait_until(Duration::from_secs(10), |s| sidebar_region(&s.screen(), 32).contains(idle_tab));
    eprintln!("[e2e] A's rail (32 cols):\n{}", sidebar_region(&a.screen(), 32));
    assert!(
        shown,
        "the expanded peer never listed its idle-only tab {idle_tab:?}: no SessionPreview, or the merge \
         dropped it. See the printed rail above."
    );
    eprintln!("[e2e] PASS: the expanded peer lists its idle-only tab");
}

/// ICH-691: an expanded peer's working agent spins in its status color. A has
/// no work of its own, so only the peer's line on screen can keep A's timer
/// armed: a glyph that moves proves the arm the paint makes.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn an_expanded_peer_working_pane_spins_in_its_status_color() {
    use std::time::Duration;

    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );
    let temp_home = pre_grant_permissions(&wasm);
    let pid = std::process::id();
    let layout = sidebar_layout(&wasm);
    let tree_layout = layout.replacen(".wasm\"", ".wasm\" { session_tree true; }", 1);
    assert_ne!(tree_layout, layout, "the rail's plugin node must take the option");

    let a = ZellijSession::start(&format!("zjr_spin_a_{pid}"), &tree_layout, &wasm, temp_home);
    let b = a.start_sibling(&format!("zjr_spin_b_{pid}"), &layout);
    b.emit_program_status(&osc("working", "peer-job"));
    a.run_action(&["pipe", "--name", "zj_radar.cmd.v1", "--", &format!("session-expand 1 {}", b.name)]);

    // Every pane line with the Claude mark and a spinner on it, top to bottom:
    // the braille cell as `(glyph, bold, glyph fg, label fg)`. Only the peer's
    // line qualifies until A gets work of its own.
    let spinners = |s: &ZellijSession| -> Vec<(char, bool, vt100::Color, vt100::Color)> {
        let screen = s.screen();
        let rail = sidebar_region(&screen, 32);
        let marked = rail.lines().enumerate().filter(|(_, line)| line.contains('✳')).map(|(row, _)| row as u16);
        marked
            .filter_map(|row| {
                (0..32u16).find_map(|col| {
                    let cell = screen.cell(row, col)?;
                    let glyph = cell.contents().chars().next().filter(|c| ('\u{2800}'..='\u{28ff}').contains(c))?;
                    Some((glyph, cell.bold(), cell.fgcolor(), screen.cell(row, col + 4)?.fgcolor()))
                })
            })
            .collect()
    };
    let shown = a.wait_until(Duration::from_secs(10), |s| spinners(s).len() == 1);
    eprintln!("[e2e] A's rail (32 cols):\n{}", sidebar_region(&a.screen(), 32));
    assert!(shown, "A's rail never drew the peer's working pane line. See the printed rail above.");

    let (first, bold, glyph_fg, label_fg) = spinners(&a)[0];
    assert!(bold, "the glyph of a working peer pane is bold, like a local one");
    assert_ne!(glyph_fg, label_fg, "the glyph takes the status color, not the label's dim");

    let moved =
        a.wait_until(Duration::from_secs(10), |s| spinners(s).first().is_some_and(|&(glyph, ..)| glyph != first));
    assert!(moved, "the peer's spinner never left {first:?}: nothing armed A's timer after the paint");

    // The exact hue is a local working glyph's. A's own agent starts only
    // now, so the glyph that moved above was the peer's doing alone.
    a.emit_program_status(&osc("working", "own-job"));
    let both = a.wait_until(Duration::from_secs(10), |s| spinners(s).len() == 2);
    eprintln!("[e2e] A's rail with its own agent (32 cols):\n{}", sidebar_region(&a.screen(), 32));
    assert!(both, "A's rail never drew its own working pane line next to the peer's. See the printed rail above.");
    let hues: Vec<vt100::Color> = spinners(&a).iter().map(|&(_, _, fg, _)| fg).collect();
    assert_eq!(hues[0], hues[1], "the peer's glyph takes the hue of a local working glyph");
    eprintln!("[e2e] PASS: the peer's working pane spins in its status color");
}

/// ICH-693: with `session_tree true` the footer adds the peers' counts. A has
/// no work of its own, so the `1 working` in A's footer is the peer's agent,
/// counted while its session line stays folded.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn the_footer_counts_a_peer_agent_at_work() {
    use std::time::Duration;

    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );
    let temp_home = pre_grant_permissions(&wasm);
    let pid = std::process::id();
    let layout = sidebar_layout(&wasm);
    let tree_layout = layout.replacen(".wasm\"", ".wasm\" { session_tree true; }", 1);
    assert_ne!(tree_layout, layout, "the rail's plugin node must take the option");

    let a = ZellijSession::start(&format!("zjr_tally_a_{pid}"), &tree_layout, &wasm, temp_home);
    let b = a.start_sibling(&format!("zjr_tally_b_{pid}"), &layout);
    // The tally sits at column 0 of the footer: no other rail line starts so.
    let tally = |s: &ZellijSession, want: &str| sidebar_region(&s.screen(), 32).lines().any(|l| l.starts_with(want));

    let quiet =
        a.wait_until(Duration::from_secs(10), |s| tally(s, "0 working") && s.screen().contents().contains(&b.name));
    eprintln!("[e2e] A's rail before the peer works (32 cols):\n{}", sidebar_region(&a.screen(), 32));
    assert!(quiet, "A's rail never showed `0 working` with the peer's line. See the printed rail above.");

    b.emit_program_status(&osc("working", "peer-job"));
    let counted = a.wait_until(Duration::from_secs(10), |s| tally(s, "1 working"));
    eprintln!("[e2e] A's rail with the peer at work (32 cols):\n{}", sidebar_region(&a.screen(), 32));
    assert!(counted, "A's footer never counted the peer's agent at work. See the printed rail above.");
    eprintln!("[e2e] PASS: the footer counts a peer's agent at work");
}

/// ICH-692: an expanded peer's agent that goes idle keeps its Claude mark,
/// `○ ✳`, not a shell's `○ ⦿`: Zellij sends no `app` for an idle pane, so
/// A's rail keeps the kind it saw while the agent worked.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn an_expanded_peer_idle_agent_keeps_its_mark() {
    use std::time::Duration;

    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );
    let temp_home = pre_grant_permissions(&wasm);
    let pid = std::process::id();
    let layout = sidebar_layout(&wasm);
    let tree_layout = layout.replacen(".wasm\"", ".wasm\" { session_tree true; }", 1);
    assert_ne!(tree_layout, layout, "the rail's plugin node must take the option");

    let a = ZellijSession::start(&format!("zjr_idle_a_{pid}"), &tree_layout, &wasm, temp_home);
    let b = a.start_sibling(&format!("zjr_idle_b_{pid}"), &layout);
    b.emit_program_status(&osc("working", "peer-job"));
    a.run_action(&["pipe", "--name", "zj_radar.cmd.v1", "--", &format!("session-expand 1 {}", b.name)]);
    let working = a.wait_until(Duration::from_secs(10), |s| sidebar_region(&s.screen(), 32).contains("peer-job"));
    eprintln!("[e2e] A's rail with the peer at work (32 cols):\n{}", sidebar_region(&a.screen(), 32));
    assert!(working, "A's rail never drew the peer's working agent. See the printed rail above.");

    b.emit_program_status("state=idle:app=claude-code");
    let idle = a.wait_until(Duration::from_secs(10), |s| {
        let rail = sidebar_region(&s.screen(), 32);
        !rail.contains("peer-job") && rail.contains("○ ✳")
    });
    eprintln!("[e2e] A's rail with the peer's agent idle (32 cols):\n{}", sidebar_region(&a.screen(), 32));
    assert!(idle, "the peer's idle agent never showed `○ ✳`. See the printed rail above.");

    // A short shell command leaves Zellij no item for the pane, so the mark
    // stays: the limit `docs/using.md` states.
    b.run_in_shell("ls / >/dev/null");
    let cleared = a.wait_until(Duration::from_secs(3), |s| !sidebar_region(&s.screen(), 32).contains("○ ✳"));
    eprintln!(
        "[e2e] A's rail after a short command in the peer's pane (32 cols):\n{}",
        sidebar_region(&a.screen(), 32)
    );
    assert!(!cleared, "a short shell command cleared the idle agent's mark. See the printed rail above.");
    eprintln!("[e2e] PASS: the peer's idle agent keeps its mark");
}

/// Two clients on one session (ICH-452). Zellij gives each client its own
/// rail instance and hands a keybind's `MessagePlugin` to all of them, naming
/// no client; only the presser's instances get `InputReceived`. A keybind
/// `session-next` from one client must move that client alone. Both rails
/// first show B in the badge, so the other client's rail could commit the
/// same switch if it took the press.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn keybind_session_next_moves_only_the_pressing_client() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );

    let temp_home = pre_grant_permissions(&wasm);
    temp_home.append_config(
        r#"
keybinds {
    shared_except "locked" {
        bind "Alt y" {
            MessagePlugin { name "zj_radar.cmd.v1"; payload "session-next"; }
        }
    }
}
"#,
    );
    let pid = std::process::id();
    let layout = sidebar_layout(&wasm);
    let a = ZellijSession::start(&format!("zjr_2cl_a_{pid}"), &layout, &wasm, temp_home);
    let b = a.start_sibling(&format!("zjr_2cl_b_{pid}"), &layout);
    let pane_b = b.discover_terminal_pane_id();
    b.emit_program_status("state=blocked:app=claude-code:kind=question:msg=cGljayBvbmU=");
    // Keeps A's rails on Fast ticks, so a selection commits within ~1s.
    a.emit_program_status(&osc("working", "keep-fast"));
    // Declared after `b`, so it drops first (killing session A); `a` owns the root.
    let other = a.attach_client();

    let needle = format!("{} 1◆", b.name);
    for (who, client) in [("pressing", &a), ("other", &other)] {
        let saw = client.wait_until(Duration::from_secs(10), |s| sidebar_region(&s.screen(), 32).contains(&needle));
        assert!(saw, "the {who} client's rail never showed {needle:?}:\n{}", sidebar_region(&client.screen(), 32));
    }

    a.press("\x1by"); // Alt+y, bound to session-next above
    let marker = format!("ZPID={pane_b}");
    assert!(
        a.wait_until(Duration::from_secs(8), |s| s.pty_text().contains(&marker)),
        "the pressing client never switched onto B (marker {marker:?})"
    );
    // A rail that took the press would have committed on the same ~1s tick;
    // give it a few more.
    std::thread::sleep(Duration::from_secs(3));
    assert!(
        !other.pty_text().contains(&marker),
        "the other client followed the press onto B: a keybind verb ran on its rail too"
    );
    eprintln!("[e2e] PASS: a keybind session-next moved only the pressing client");
}

/// Two clients on different tabs (ICH-476). Client A leaves tab 1 for tab 3
/// while client B stays on tab 1, so A's rail on tab 1 gets no
/// `Visible(false)` and its view freezes with tab 1 active. A keybind
/// `attention-next` from A reaches both of A's rails: the one on tab 3 votes
/// tab 4, the frozen one would vote tab 2, and the last `SwitchTab` wins. A
/// must land on tab 4, the next attention tab after ITS tab, every time.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn keybind_attention_next_follows_the_pressing_clients_tab() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );

    let temp_home = pre_grant_permissions(&wasm);
    temp_home.append_config(
        r#"
keybinds {
    shared_except "locked" {
        bind "Alt y" {
            MessagePlugin { name "zj_radar.cmd.v1"; payload "attention-next"; }
        }
        bind "Alt 3" {
            GoToTab 3
        }
    }
}
"#,
    );
    let w = wasm.canonicalize().unwrap_or_else(|_| wasm.clone());
    let layout = format!(
        r#"layout {{
    default_tab_template {{
        pane split_direction="vertical" {{
            pane size=32 borderless=true {{
                plugin location="file:{}"
            }}
            children
        }}
    }}
    tab name="t1" focus=true {{
        pane focus=true cwd="/tmp"
    }}
    tab name="t2" {{
        pane focus=true cwd="/tmp"
    }}
    tab name="t3" {{
        pane focus=true cwd="/tmp"
    }}
    tab name="t4" {{
        pane focus=true cwd="/tmp"
    }}
}}"#,
        w.display()
    );
    let a = ZellijSession::start(&format!("zjr_tabs_{}", std::process::id()), &layout, &wasm, temp_home);

    // With A alone, CLI actions act on A: mark each tab's shell with its pane
    // id and leave an agent waiting on tabs 2 and 4.
    let mut panes: Vec<u32> = Vec::new();
    for tab in 1..=4 {
        if tab > 1 {
            a.run_action_checked(&["go-to-tab", &tab.to_string()]);
            std::thread::sleep(Duration::from_millis(500));
        }
        let id = a.discover_terminal_pane_id();
        assert!(!panes.contains(&id), "go-to-tab {tab} did not land: pane {id} again");
        if tab % 2 == 0 {
            a.emit_program_status("state=blocked:app=claude-code:kind=question:msg=cGljayBvbmU=");
        }
        panes.push(id);
    }
    let on = |client: &ZellijSession, tab: usize| {
        screen_text(&client.screen()).contains(&format!("ZPID={}", panes[tab - 1]))
    };
    assert!(
        a.wait_until(Duration::from_secs(8), |s| {
            s.run_action(&["go-to-tab", "1"]);
            on(s, 1)
        }),
        "A never got back to tab 1"
    );

    let other = a.attach_client();
    assert!(other.wait_until(Duration::from_secs(10), |s| on(s, 1)), "B did not attach on tab 1");
    a.press("\x1b3"); // Alt+3: A leaves tab 1 to B
    assert!(a.wait_until(Duration::from_secs(8), |s| on(s, 3)), "A never reached tab 3");
    assert!(
        a.wait_until(Duration::from_secs(10), |s| sidebar_region(&s.screen(), 32).matches('◆').count() >= 2),
        "A's rail never showed both waiting tabs:\n{}",
        sidebar_region(&a.screen(), 32)
    );

    for round in 1..=10 {
        a.press("\x1by"); // Alt+y, bound to attention-next above
        let settled = a.wait_until(Duration::from_secs(8), |s| on(s, 4) || on(s, 2));
        // The frozen rail's vote lands within milliseconds of the right one.
        std::thread::sleep(Duration::from_secs(1));
        assert!(settled && on(&a, 4), "round {round}: A did not land on tab 4 (tab 2 = the frozen rail's vote)");
        assert!(on(&other, 1), "round {round}: B left tab 1");
        a.press("\x1b3");
        assert!(a.wait_until(Duration::from_secs(8), |s| on(s, 3)), "round {round}: A never got back to tab 3");
    }
    eprintln!("[e2e] PASS: attention-next followed the pressing client's own tab 10 times");
}

/// The column a tab's terminal starts at, which is the width the rails take
/// on its left: 32 with the full rail, 5 with the mini (ICH-494).
fn terminal_x(s: &ZellijSession, tab: u64) -> Option<u64> {
    s.panes()
        .into_iter()
        .find_map(|p| (p["is_plugin"] == false && p["tab_position"] == tab).then(|| p["pane_x"].as_u64()).flatten())
}

/// How many mini rails have named their pane: what tells a full rail its
/// mini is ready, and so that a toggle will flip the pair.
fn ready_minis(s: &ZellijSession) -> usize {
    s.panes().iter().filter(|p| p["title"].as_str().is_some_and(|title| title.starts_with("zj-radar mini "))).count()
}

fn toggle_sidebar(s: &ZellijSession) {
    s.run_action_checked(&["pipe", "--name", "zj_radar.cmd.v1", "--", "sidebar-toggle"]);
}

/// ICH-494: `sidebar-toggle` swaps every tab between the full rail (32
/// columns) and the mini rail (5 columns), and a click on the mini rail's `»`
/// brings the full rail back through `zellij pipe` run by the plugin.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn sidebar_toggle_swaps_the_full_and_mini_rail_in_every_tab() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );
    let s = ZellijSession::start(
        &format!("zjr_mini_{}", std::process::id()),
        &mini_rail_tabs_layout(&wasm),
        &wasm,
        pre_grant_permissions(&wasm),
    );
    let wait = Duration::from_secs(10);

    assert!(s.wait_until(wait, |s| terminal_x(s, 0) == Some(32)), "full rail first: {:?}", s.panes());
    assert!(s.wait_until(wait, |s| ready_minis(s) == 2), "the mini rails never named their panes: {:?}", s.panes());
    let pane_one = s.discover_terminal_pane_id(); // tab one's shell prints ZPID=<id>

    toggle_sidebar(&s);
    assert!(s.wait_until(wait, |s| terminal_x(s, 0) == Some(5)), "toggle → mini: {:?}", s.panes());
    // Tab two was never on screen, so no manifest reaches its rails: its full
    // rail looks at the session to follow its mini (ICH-521).
    assert!(s.wait_until(wait, |s| terminal_x(s, 1) == Some(5)), "tab two, never visited: {:?}", s.panes());

    s.run_action_checked(&["go-to-tab", "2"]);
    toggle_sidebar(&s);
    assert!(s.wait_until(wait, |s| terminal_x(s, 1) == Some(32)), "toggle → full: {:?}", s.panes());
    toggle_sidebar(&s);
    assert!(s.wait_until(wait, |s| terminal_x(s, 1) == Some(5)), "toggle → mini again: {:?}", s.panes());

    // Each tab's number and glyph share one physical row of the 5-column
    // strip (no wrap), so the glyph cell clicks through to its own tab. The
    // `│` border closes every row and is click-inert, so it is cut off here.
    let row = |s: &ZellijSession, i: usize| {
        let line = sidebar_region(&s.screen(), 5).lines().nth(i).unwrap_or("").to_string();
        line.trim_end().trim_end_matches('│').trim_end().to_string()
    };
    let rows_ok = |s: &ZellijSession| {
        let (one, two) = (row(s, 1), row(s, 2));
        one.trim().starts_with('1') && one.trim().chars().count() >= 2 && two.trim().starts_with('2')
    };
    assert!(s.wait_until(wait, rows_ok), "mini grid:\n{}", sidebar_region(&s.screen(), 5));
    let glyph_col = row(&s, 1).trim_end().chars().count() as u16; // 1-based column of the last cell
    let tab_one = s.wait_until(wait, |s| {
        s.click_at(glyph_col, 2);
        s.dump_screen().contains(&format!("ZPID={pane_one}"))
    });
    assert!(tab_one, "a click on tab 1's glyph must open tab 1:\n{}", s.dump_screen());

    // `»` sits in the mini rail's top line, column 1 (1-based: col 2, row 1).
    s.click_at(2, 1);
    assert!(s.wait_until(wait, |s| terminal_x(s, 1) == Some(32)), "» click → full: {:?}", s.panes());
    assert!(s.wait_until(wait, |s| terminal_x(s, 0) == Some(32)), "» reaches tab one too: {:?}", s.panes());
    eprintln!("[e2e] PASS: sidebar-toggle and » swap the rails in every tab");
}

/// ICH-522: with no cached grant the user answers the prompt on the full rail
/// only; the collapsed mini shows none. A mini that asked at load stayed
/// parked at its unanswerable prompt, and Zellij held every CLI pipe for it.
/// The mini asks once its full rail holds the grant (`grant-ready`), so Zellij
/// answers it from its cache: pipes return and the toggle reaches the mini.
/// One tab: an unvisited tab's full rail would be parked at its own prompt.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn a_grant_answered_on_the_full_rail_reaches_the_mini() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );
    // Ungranted: `start` answers the full rail's prompt the way a user would.
    let s = ZellijSession::start(
        &format!("zjr_mini_grant_{}", std::process::id()),
        &mini_rail_layout(&wasm, &["one"]),
        &wasm,
        isolated_temp_home(),
    );
    let wait = Duration::from_secs(10);

    let pipe = s.action_within(&["pipe", "--name", "zj_radar.cmd.v1", "--", "attention-next"], Duration::from_secs(5));
    if let Err(e) = pipe {
        panic!("a CLI pipe must return after a grant on the full rail: {e}");
    }
    assert!(s.wait_until(wait, |s| ready_minis(s) == 1), "the mini never got its grant: {:?}", s.panes());
    toggle_sidebar(&s);
    assert!(s.wait_until(wait, |s| terminal_x(s, 0) == Some(5)), "toggle → mini: {:?}", s.panes());
    eprintln!("[e2e] PASS: a grant on the full rail reaches the mini");
}

/// `(names, every_tab)` for the many-tab grant tests: twelve tab names, and
/// whether every tab's terminal starts at column `x`.
fn twelve_tabs() -> (Vec<String>, impl Fn(&ZellijSession, u64) -> bool) {
    ((1..=12).map(|i| format!("t{i}")).collect(), |s: &ZellijSession, x: u64| {
        (0..12).all(|tab| terminal_x(s, tab) == Some(x))
    })
}

/// ICH-522 review: with the grant cached, every mini asks after
/// `grant-ready`. Zellij truncates `permissions.kdl` before it writes each
/// grant, so minis that asked together sometimes read it empty and parked at
/// a prompt nobody sees, holding every CLI pipe. Each now waits its own slot.
/// One run cannot show the race is gone; a parked mini fails it.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn the_minis_of_twelve_tabs_get_their_cached_grant() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );
    let (names, _) = twelve_tabs();
    let tabs: Vec<&str> = names.iter().map(String::as_str).collect();
    let s = ZellijSession::start(
        &format!("zjr_mini12_{}", std::process::id()),
        &mini_rail_layout(&wasm, &tabs),
        &wasm,
        pre_grant_permissions(&wasm),
    );

    assert!(s.wait_until(Duration::from_secs(30), |s| ready_minis(s) == 12), "a mini parked: {:?}", s.panes());
    let pipe = s.action_within(&["pipe", "--name", "zj_radar.cmd.v1", "--", "attention-next"], Duration::from_secs(5));
    if let Err(e) = pipe {
        panic!("a parked mini holds every CLI pipe: {e}");
    }
    eprintln!("[e2e] PASS: the minis of twelve tabs got their cached grant");
}

/// The same race on attach: a second client brings its own instance of every
/// rail, and its twelve minis ask after `grant-ready`. Every tab must stay on
/// the mini rail, and CLI pipes must keep returning.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn a_client_attaching_to_twelve_mini_tabs_keeps_every_mini() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );
    let (names, every_tab) = twelve_tabs();
    let tabs: Vec<&str> = names.iter().map(String::as_str).collect();
    let s = ZellijSession::start(
        &format!("zjr_mini12c_{}", std::process::id()),
        &mini_rail_layout(&wasm, &tabs),
        &wasm,
        pre_grant_permissions(&wasm),
    );
    let wait = Duration::from_secs(30);

    assert!(s.wait_until(wait, |s| ready_minis(s) == 12), "a mini parked: {:?}", s.panes());
    toggle_sidebar(&s);
    assert!(s.wait_until(wait, |s| every_tab(s, 5)), "toggle → mini in every tab: {:?}", s.panes());

    let _other = s.attach_client();
    std::thread::sleep(Duration::from_secs(5)); // past the last mini's wait (2.1 s)
    let pipe = s.action_within(&["pipe", "--name", "zj_radar.cmd.v1", "--", "attention-next"], Duration::from_secs(5));
    if let Err(e) = pipe {
        panic!("a parked mini of the second client holds every CLI pipe: {e}");
    }
    assert!(s.wait_until(wait, |s| every_tab(s, 5)), "a tab lost its mini rail: {:?}", s.panes());
    eprintln!("[e2e] PASS: a second client kept every mini of twelve tabs");
}

/// ICH-494: Zellij gives every client its own instance of each rail, and a
/// new mini instance collapses its pane at load, before it can know the
/// session shows its minis. A client that attaches or detaches must leave
/// every tab on the mini rail, the tab nobody visited included.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn mini_mode_survives_a_client_attaching_and_detaching() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );
    let s = ZellijSession::start(
        &format!("zjr_minic_{}", std::process::id()),
        &mini_rail_tabs_layout(&wasm),
        &wasm,
        pre_grant_permissions(&wasm),
    );
    let wait = Duration::from_secs(10);
    let every_tab = |s: &ZellijSession, x: u64| (0..2).all(|tab| terminal_x(s, tab) == Some(x));

    assert!(s.wait_until(wait, |s| ready_minis(s) == 2), "the mini rails never named their panes: {:?}", s.panes());
    toggle_sidebar(&s);
    assert!(s.wait_until(wait, |s| every_tab(s, 5)), "toggle → mini in both tabs: {:?}", s.panes());

    // The new instances' collapse shows for a moment; then it must hold.
    let mut other = s.attach_client();
    assert!(s.wait_until(wait, |s| every_tab(s, 5)), "a second client attached: {:?}", s.panes());
    std::thread::sleep(Duration::from_secs(3));
    assert!(every_tab(&s, 5), "a second client reset the mini rails: {:?}", s.panes());

    other.press("\x0fd"); // Ctrl-o d: detach
    let detached = std::time::Instant::now() + wait;
    while other.is_alive() && std::time::Instant::now() < detached {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(!other.is_alive(), "the second client never detached");
    std::thread::sleep(Duration::from_secs(2));
    assert!(every_tab(&s, 5), "a client detaching reset the mini rails: {:?}", s.panes());

    toggle_sidebar(&s);
    assert!(s.wait_until(wait, |s| every_tab(s, 32)), "toggle → full in both tabs: {:?}", s.panes());
    eprintln!("[e2e] PASS: mini mode held while a second client attached and detached");
}

/// ICH-776: the new mini instances of a client that attaches in mini mode
/// collapse their panes blind at load, and only their `settle`, after the
/// grant wait, brings them back. A client killed before that left every tab
/// with no rail, and the visits and toggles that followed split the session
/// between full and mini. The remaining client's mini brings back the tab it
/// shows at once, and a tab in the background on its first visit; a tab
/// still unvisited moves with the next toggles.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn a_client_killed_before_its_minis_settle_leaves_every_tab_mini() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );
    let s = ZellijSession::start(
        &format!("zjr_minik_{}", std::process::id()),
        &mini_rail_layout(&wasm, &["one", "two", "three"]),
        &wasm,
        pre_grant_permissions(&wasm),
    );
    let wait = Duration::from_secs(10);
    let every_tab = |s: &ZellijSession, x: u64| (0..3).all(|tab| terminal_x(s, tab) == Some(x));

    assert!(s.wait_until(wait, |s| ready_minis(s) == 3), "the mini rails never named their panes: {:?}", s.panes());
    toggle_sidebar(&s);
    assert!(s.wait_until(wait, |s| every_tab(s, 5)), "toggle → mini in every tab: {:?}", s.panes());

    // Killed once its minis have collapsed the background tabs, which no
    // manifest brings back, and before any of them can settle: on attach a
    // mini asks for its grant no sooner than 500 ms after `grant-ready`
    // (`grant_wait_ms`), and settles only once granted. A kill any later may
    // come after a settle, and the run would not reproduce the drop-off.
    let attached = std::time::Instant::now();
    let mut other = s.attach_client_now();
    let collapsed = |s: &ZellijSession| (1..3).all(|tab| terminal_x(s, tab) == Some(0));
    assert!(s.wait_until(wait, collapsed), "the new minis never collapsed their panes: {:?}", s.panes());
    other.kill_client();
    let lived = attached.elapsed().as_millis();
    assert!(lived < 500, "the second client lived {lived} ms: its minis may have settled before the kill");

    assert!(s.wait_until(wait, |s| terminal_x(s, 0) == Some(5)), "the shown tab lost its rail: {:?}", s.panes());
    std::thread::sleep(Duration::from_secs(3)); // past the late instances of the killed client
    assert_eq!(terminal_x(&s, 0), Some(5), "a late instance took the rail: {:?}", s.panes());
    // No settle of the killed client's minis brought a background tab back.
    assert!(collapsed(&s), "a background tab came back before its visit: {:?}", s.panes());

    s.run_action_checked(&["go-to-tab", "2"]);
    assert!(s.wait_until(wait, |s| terminal_x(s, 1) == Some(5)), "a visited tab came up with no mini: {:?}", s.panes());
    s.run_action_checked(&["go-to-tab", "1"]);
    toggle_sidebar(&s);
    assert!(s.wait_until(wait, |s| every_tab(s, 32)), "toggle → full in every tab: {:?}", s.panes());
    toggle_sidebar(&s);
    assert!(s.wait_until(wait, |s| every_tab(s, 5)), "toggle → mini in every tab: {:?}", s.panes());
    eprintln!("[e2e] PASS: a client killed {lived} ms after it attached, before its minis settled, left every tab on the mini rail");
}

/// ICH-494: a tab opened while the session shows its mini rails comes up on
/// the mini rail too, and the next toggle takes it along.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn a_tab_opened_in_mini_mode_comes_up_mini() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );
    let s = ZellijSession::start(
        &format!("zjr_minit_{}", std::process::id()),
        &mini_rail_tabs_layout(&wasm),
        &wasm,
        pre_grant_permissions(&wasm),
    );
    let wait = Duration::from_secs(10);
    let every_tab = |s: &ZellijSession, x: u64| (0..3).all(|tab| terminal_x(s, tab) == Some(x));

    assert!(s.wait_until(wait, |s| ready_minis(s) == 2), "the mini rails never named their panes: {:?}", s.panes());
    toggle_sidebar(&s);
    // Tab two, never visited, follows the toggle a second or two late.
    let both = |s: &ZellijSession| (0..2).all(|tab| terminal_x(s, tab) == Some(5));
    assert!(s.wait_until(wait, both), "toggle → mini: {:?}", s.panes());

    s.run_action_checked(&["new-tab"]);
    let opened = std::time::Instant::now();
    assert!(s.wait_until(wait, |s| terminal_x(s, 2) == Some(5)), "a tab opened in mini mode: {:?}", s.panes());
    // ICH-522: its mini asks on `grant-ready-now`, not after a grant slot
    // (500 ms at least); measured ~190 ms, as on main.
    let took = opened.elapsed().as_millis();
    assert!(took < 500, "the new tab's mini waited a grant slot: {took} ms on the full rail");
    toggle_sidebar(&s);
    assert!(s.wait_until(wait, |s| every_tab(s, 32)), "toggle → full in all three tabs: {:?}", s.panes());
    eprintln!("[e2e] PASS: a tab opened in mini mode came up on the mini rail");
}

/// `mini_rail_layout` with one tab and `session_tree true` on every rail,
/// full and mini, in both templates.
fn mini_tree_layout(wasm: &std::path::Path) -> String {
    let layout = mini_rail_layout(wasm, &["one"])
        .replace(".wasm\"\n", ".wasm\" { session_tree true; }\n")
        .replace("mini true", "mini true\n                    session_tree true");
    assert_eq!(layout.matches("session_tree true").count(), 4, "{layout}");
    layout
}

/// ICH-766: a mini asks for its grant late (ICH-522), so Zellij dropped the
/// `ModeUpdate` that names the session and the global attention snapshot.
/// Its badge stayed empty and the mini drew no session tree until a mode
/// change and a new global push. At its grant it now subscribes again for
/// the snapshot and takes the session name from it. Nothing between the
/// grant and the checks may change the mode or move a client between tabs:
/// both send a `ModeUpdate` that would hide the bug.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn a_mini_shows_the_session_tree_right_after_its_grant() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );
    // The mini cuts titles to its width, so the two names differ in their
    // first letters.
    let pid = std::process::id();
    let a = ZellijSession::start(&format!("alf_{pid}"), &mini_tree_layout(&wasm), &wasm, pre_grant_permissions(&wasm));
    let wait = Duration::from_secs(10);
    assert!(a.wait_until(wait, |s| ready_minis(s) == 1), "the mini never got its grant: {:?}", a.panes());

    let b = a.start_sibling(&format!("bet_{pid}"), &sidebar_layout(&wasm));
    let listed = a.wait_until(wait, |s| sidebar_region(&s.screen(), 32).contains(&b.name));
    assert!(listed, "A's full rail never listed {}:\n{}", b.name, sidebar_region(&a.screen(), 32));

    let tree = |s: &ZellijSession| {
        let mini = sidebar_region(&s.screen(), 5);
        mini.contains("alf") && mini.contains("───") && mini.contains("be")
    };
    toggle_sidebar(&a);
    assert!(a.wait_until(wait, |s| terminal_x(s, 0) == Some(5)), "toggle → mini: {:?}", a.panes());
    // Granted before B existed: the peer comes with B's push, the name only
    // from the snapshot this mini asked for again at its grant.
    assert!(a.wait_until(wait, tree), "tab one's mini shows no session tree:\n{}", sidebar_region(&a.screen(), 5));

    // A new tab's mini loads, and is granted, after every push so far.
    a.run_action_checked(&["new-tab"]);
    assert!(a.wait_until(wait, |s| terminal_x(s, 1) == Some(5)), "a tab opened in mini mode: {:?}", a.panes());
    let shown = a.wait_until(wait, tree);
    assert!(shown, "the new tab's mini shows no session tree:\n{}", sidebar_region(&a.screen(), 5));
    eprintln!("[e2e] PASS: a mini shows the session tree right after its grant");
}

/// ICH-777: after a rename the server's attention snapshot keeps the old
/// session name until its peer service wakes (a scan, at most 5 s, or a peer
/// event). A mini granted in that window took the old name from the snapshot
/// replayed at its grant, and kept it past every later push: a new session
/// with the old name then read as the current one and dropped out of the
/// tree. The slowed scan holds the window open until the sibling starts.
/// Nothing between the rename and the checks may change the mode or the tab,
/// or print in a pane: a `ModeUpdate` or a peer event would hide the bug.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn a_mini_granted_right_after_a_rename_takes_the_new_session_name() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );
    let pid = std::process::id();
    let mut isolated = pre_grant_permissions(&wasm);
    isolated.set_env("ZELLIJ_PEER_SCAN_INTERVAL_MS", "600000");
    let mut a = ZellijSession::start(&format!("alf_{pid}"), &mini_tree_layout(&wasm), &wasm, isolated);
    let wait = Duration::from_secs(10);
    assert!(a.wait_until(wait, |s| ready_minis(s) == 1), "the mini never got its grant: {:?}", a.panes());

    let renamed = format!("zed_{pid}");
    a.run_action_checked(&["rename-session", &renamed]);
    let listed = a.wait_until(wait, |s| s.isolated_session_names().contains(&renamed));
    assert!(listed, "the session was never renamed: {:?}", a.isolated_session_names());
    // `attach_client` and `Drop` go by `name`.
    let old = std::mem::replace(&mut a.name, renamed);

    // The new client's rails load fresh: its mini asks for its grant late and
    // misses the `ModeUpdate` that names the session.
    a.kill_client();
    let c = a.attach_client();
    toggle_sidebar(&c);
    assert!(c.wait_until(wait, |s| terminal_x(s, 0) == Some(5)), "toggle → mini: {:?}", c.panes());
    assert!(c.wait_for_sidebar(5, "»", wait), "the mini never drew:\n{}", sidebar_region(&c.screen(), 5));

    let b = c.start_sibling(&old, &sidebar_layout(&wasm));
    let tree = |s: &ZellijSession| {
        let mini = sidebar_region(&s.screen(), 5);
        mini.contains("al") && mini.contains("───") && mini.contains("ze")
    };
    let shown = c.wait_until(wait, tree);
    assert!(shown, "the mini lost {} or took it for itself:\n{}", b.name, sidebar_region(&c.screen(), 5));
    // The mini tells the current session only by its color, the accent of
    // `»`, and draws the local tabs under it.
    let screen = c.screen();
    let mini = sidebar_region(&screen, 5);
    let lines: Vec<&str> = mini.lines().collect();
    let row = |prefix: &str| lines.iter().position(|l| l.starts_with(prefix)).expect("a line of the mini");
    let fg = |row: usize, col: u16| screen.cell(row as u16, col).map(|cell| cell.fgcolor());
    let accent = fg(row(" »"), 1);
    assert_eq!(fg(row("ze"), 0), accent, "the renamed session is not the current one:\n{mini}");
    assert_ne!(fg(row("al"), 0), accent, "the session that took the old name reads as current:\n{mini}");
    assert!(
        lines[row("ze") + 1].trim_start().starts_with('1'),
        "the local tab is not under the current session:\n{mini}"
    );
    eprintln!("[e2e] PASS: a mini granted right after a rename takes the new session name");
}

/// ICH-494: with two rails per tab, a tab's collapsed rail gets no
/// `Visible(false)` when its tab leaves the screen; if it answered
/// `attention-next` with its frozen view it would step a second time once
/// the first `SwitchTab` landed on its tab. Each press must move one tab.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn attention_next_moves_one_tab_per_press_with_two_rails() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );
    let temp_home = pre_grant_permissions(&wasm);
    temp_home.append_config(
        r#"
keybinds {
    shared_except "locked" {
        bind "Alt y" {
            MessagePlugin { name "zj_radar.cmd.v1"; payload "attention-next"; }
        }
    }
}
"#,
    );
    let w = wasm.canonicalize().unwrap_or_else(|_| wasm.clone());
    let w = w.display();
    let layout = format!(
        r#"layout {{
    default_tab_template {{
        pane split_direction="vertical" {{
            pane size=32 borderless=true {{
                plugin location="file:{w}"
            }}
            pane size=5 borderless=true {{
                plugin location="file:{w}" {{
                    mini true
                }}
            }}
            children
        }}
    }}
    tab name="t1" focus=true {{
        pane focus=true cwd="/tmp"
    }}
    tab name="t2" {{
        pane focus=true cwd="/tmp"
    }}
    tab name="t3" {{
        pane focus=true cwd="/tmp"
    }}
    tab name="t4" {{
        pane focus=true cwd="/tmp"
    }}
}}"#
    );
    let s = ZellijSession::start(&format!("zjr_att2_{}", std::process::id()), &layout, &wasm, temp_home);

    // Visit every tab (so every rail has seen its tab active), mark each shell
    // with its pane id, and leave an agent waiting on tabs 2, 3 and 4.
    let mut panes: Vec<u32> = Vec::new();
    for tab in 1..=4 {
        if tab > 1 {
            s.run_action_checked(&["go-to-tab", &tab.to_string()]);
            std::thread::sleep(Duration::from_millis(500));
        }
        let id = s.discover_terminal_pane_id();
        assert!(!panes.contains(&id), "go-to-tab {tab} did not land: pane {id} again");
        if tab > 1 {
            s.emit_program_status("state=blocked:app=claude-code:kind=question:msg=cGljayBvbmU=");
        }
        panes.push(id);
    }
    let on = |s: &ZellijSession, tab: usize| screen_text(&s.screen()).contains(&format!("ZPID={}", panes[tab - 1]));
    assert!(
        s.wait_until(Duration::from_secs(8), |s| {
            s.run_action(&["go-to-tab", "1"]);
            on(s, 1)
        }),
        "never got back to tab 1"
    );
    assert!(
        s.wait_until(Duration::from_secs(10), |s| sidebar_region(&s.screen(), 31).matches('◆').count() >= 3),
        "the rail never showed the three waiting tabs:\n{}",
        sidebar_region(&s.screen(), 32)
    );

    for (press, want) in [2, 3, 4, 2, 3, 4, 2, 3, 4].into_iter().enumerate() {
        s.press("\x1by"); // Alt+y: attention-next
        assert!(s.wait_until(Duration::from_secs(8), |s| on(s, want)), "press {press}: never reached tab {want}");
        // A second, frozen rail's vote would land within milliseconds.
        std::thread::sleep(Duration::from_millis(800));
        assert!(on(&s, want), "press {press}: moved past tab {want}");
    }
    eprintln!("[e2e] PASS: attention-next moved one tab per press with two rails per tab");
}

/// Zellij runs one instance of each rail per client, and one `grant-ready`
/// reaches every client's mini at once. Twins that asked together raced
/// Zellij's rewrite of `permissions.kdl`: one parked at a prompt in its
/// collapsed pane, which froze the pane for every client and held every CLI
/// pipe. With a second client attached, each new tab's mini must get its grant
/// and CLI pipes must keep returning. One run cannot show the race is gone; a
/// parked mini fails it.
#[test]
#[ignore = "e2e: requires zellij + built wasm; run via `just test-e2e`"]
fn tabs_opened_with_two_clients_attached_keep_cli_pipes_returning() {
    let wasm = plugin_wasm_path();
    assert!(
        wasm.exists(),
        "Plugin wasm not found at {wasm:?}. Build it:\n  cargo build --release --target wasm32-wasip1 -p zj-radar-plugin"
    );
    let s = ZellijSession::start(
        &format!("zjr_twins_{}", std::process::id()),
        &mini_rail_layout(&wasm, &["t1", "t2", "t3"]),
        &wasm,
        pre_grant_permissions(&wasm),
    );
    let wait = Duration::from_secs(15);
    assert!(s.wait_until(wait, |s| ready_minis(s) == 3), "the minis never named their panes: {:?}", s.panes());

    let _other = s.attach_client();
    std::thread::sleep(Duration::from_secs(4)); // past the second client's grant slots (2.4 s)
    for tabs in 4..=7 {
        s.run_action_checked(&["new-tab"]);
        assert!(s.wait_until(wait, |s| ready_minis(s) == tabs), "tab {tabs}: its mini never named its pane");
        std::thread::sleep(Duration::from_secs(1)); // past both clients' asks (0.26 s at most)
        let pipe =
            s.action_within(&["pipe", "--name", "zj_radar.cmd.v1", "--", "attention-next"], Duration::from_secs(5));
        if let Err(e) = pipe {
            panic!("tab {tabs}: a parked mini holds every CLI pipe: {e}");
        }
    }
    eprintln!("[e2e] PASS: four tabs opened with two clients attached kept every CLI pipe returning");
}
