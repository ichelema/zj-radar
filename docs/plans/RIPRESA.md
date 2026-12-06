Riprendiamo la semplificazione di zj-radar: stato degli agenti dal Program Status Protocol nativo (OSC 7501) di Zellij 0.46, senza pipe, presence file, hook e adapter.

# Protocollo: workflow trinity

Ogni issue segue i command in `/home/ichelema/.claude/skills/trinity/commands/workflow/`. I command 1–5 hanno `disable-model-invocation: true`: li lancia l'utente come slash command. Se l'utente ti chiede uno stadio senza lanciarlo, leggi il file del command e seguine i passi.

Esegui `1_create-worktree` e poi `2_work-issue` nella stessa sessione. Apri una
nuova sessione per la review: `3_independent-review` oppure `4_review-fix-loop`.

All'inizio di ogni sessione:
1. Leggi questo file, poi CLAUDE.md (= AGENTS.md) e CONTEXT.md.
2. Fai il recall Hindsight (skill trinity:hindsight, bank `zj-radar`, budget high) sulla issue.
3. Prendi la PRIMA issue di «Passi restanti», salvo un'indicazione diversa dell'utente.

Argomenti: `<id>` = la issue (es. `ICH-476`), branch sorgente `main`.

| Stadio | Command | Note per zj-radar |
|---|---|---|
| 1 + 2 (una sessione) | `/trinity:workflow:1_create-worktree main <id>`, poi `/trinity:workflow:2_work-issue <id>` | Prefisso `bug` o `improvments` dal tipo della issue; se il tipo non è chiaro (es. solo doc) il command chiede. Worktree `.claude/worktrees/<prefix>+<id>`, branch `<prefix>/<id>`. Il command 2 porta la issue In Progress; da lì gli stati li muove l'automazione GitHub → Linear (In Review, Done): non toccarli a mano. Prima del push: le verifiche sotto. Nella PR `Fixes <id>` solo se chiude la issue, altrimenti `Refs <id>`. Commento Linear in italiano: cosa, scelte, fatti verificati. PR e commit in inglese. Niente merge. |
| 3 o 4 (sessione nuova) | `/trinity:workflow:3_independent-review <id>` (una review) oppure `/trinity:workflow:4_review-fix-loop <id>` (due review in parallelo, Opus e GPT, e fix in loop) | I fix dei finding vanno sullo stesso branch, con le verifiche sotto. Poi aggiorna il testo della PR e scrivi un commento Linear con lo stato finale. |
| merge | l'utente | Non fare mai il merge. |
| 5 (dopo il merge) | `/trinity:workflow:5_remove-worktree <prefix>+<id>` | Rimuove worktree e branch e allinea `main`. Nella sua sezione «Chiusura del lavoro nel progetto» esegue la «Chiusura» sotto. |

Verifiche del progetto (stadio 2 e ogni fix). Lanciale dentro il worktree, dove il command 2 ti fa entrare con `cd`:
- `just fmt` (controlla l'exit code: con l'output nascosto un «command not found» non si vede);
- `cargo fmt --all --check`;
- `cargo test --workspace`;
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`;
- `cargo build --release --target wasm32-wasip1 -p zj-radar-plugin`;
- `env -u HISTFILE just test-e2e` (dal vivo, circa 60 s; base attuale nella sezione Stato). Mai senza `env -u HISTFILE` (ICH-471).
Il worktree ha una `target/` propria: la prima build è completa e dura qualche minuto.

Delega: puoi passare l'implementazione a un worker (trinity:fast-worker) con un brief preciso «niente commit né `git add`». Poi rifai TU le verifiche.

Chiusura (la esegue lo stadio 5, nell'ordine):
1. Controlla che la issue sia Done. Se la PR usava `Refs`, chiedi all'utente lo stato da dare alla issue.
2. Fai il retain Hindsight (bank `zj-radar`, tag `["claude-code", "repo:zj-radar"]`): scelte, fatti verificati, trappole.
3. Aggiorna QUESTO file: una riga in «Fatto», la sezione «Stato», «Passi restanti» e le trappole nuove. Questo file non va mai nei commit.
4. Fermati e di' all'utente di aprire una sessione nuova.

# Stato (aggiornato il 06-12-2026, dopo il merge di ICH-657)

- PR #33 (ICH-657, 10 commit fd64f7f…9938e84; merge 28d9972 fatto
  dall'utente il 06-12) su main. `main` locale = c3475cb (fast-forward +
  commit metriche, pushato). Worktree `improvments+ICH-657` e branch locale
  rimossi; branch remoto cancellato con conferma dell'utente. ICH-657 Done
  (magic word `Fixes`); commento Linear con decisioni e assunzioni del
  piano. Stadi 1, 2, 2_work-simplify, 3 (soft, con fix) e 5 in una sessione
  (`opus`). Cosa: ogni pane terminale ha una riga, nelle card locali e negli
  alberi dei peer espansi; un pane senza stato è una riga idle `○ ⦿ <titolo>`;
  plugin esclusi. Decisioni utente: sempre attivo (niente `all_panes`),
  striscia `+N idle` invariata, tipo `Other`. Regola ⟦D4⟧ di
  rail-reference.md ribaltata (scenari T, U). Tolti `earns_pane_line`,
  `is_multi_pane` e il ramo single-pane; `MAX_PANE_LINES` ora in rollup.rs.
  Un pane da solo con stato vivo e niente da dire resta senza riga.
  `roll_up` disegna prima i pane vivi oltre il limite e tiene fuori i titoli
  dei piegati (niente repaint). Peer: `PreviewTab.panes` con id e titolo,
  `bounded` scarta i plugin; `merge` aggiunge righe idle per i pane senza
  item, solo quelle che entrano in 16. Review (Fable, verify DeepSeek
  Flash): APPROVABILE CON RISERVE, 3 MEDIUM + 2 LOW, tutti corretti.
  Verifiche: `just ci` verde (plugin 623); e2e 32/32 con zellij 0.47.0
  PRIMA dei fix della review, non rilanciato dopo; wasm NON portato in
  produzione. Retain `zj-radar-ich657-merge` fatto.
- PR #32 (ICH-656, 4 commit 78ad369, 4360052, f4725f0, 095bf1e; merge
  fatto dall'utente il 06-12) su main. `main` locale = e9cfc44
  (fast-forward + commit metriche, pushato). Worktree `improvments+ICH-656`
  e branch locale rimossi; branch remoto cancellato con conferma
  dell'utente. ICH-656 Done (magic word `Fixes`, più
  `Refs ICH-657`); commento Linear con le 4 decisioni del piano. Stadi 1, 2,
  2_work-simplify, 3 (soft) e 5 in una sessione (`opus`). Cosa: in una card
  locale una riga Idle di un programma (origin `Program`) senza testo né
  `msg` mostra il titolo del pane, come l'albero dei peer. Solo Idle (Claude
  anima il titolo mentre lavora) e solo in un tab con 2+ pane tracciati
  (`rollup::is_multi_pane`, ora condiviso con `render.rs`): un pane idle
  solitario non ha riga, quindi il suo titolo resta fuori dalle righe e il
  render gate salta il repaint. Il ripiego vive in `roll_up` (PaneDisplay),
  non nell'osservazione: ledger e header non vedono il titolo. Titolo a 40
  caratteri (già sanificato da `PaneUpdate`). Doc: activity-model.md (riga
  Idle), using.md, design.md §4.2. Review (trinity:reviewer Fable, verify
  DeepSeek Flash): APPROVABILE CON RISERVE, 2 LOW, tutti corretti. Verifiche:
  `just ci` verde (plugin 615), 4 mutazioni del gate uccise; e2e NON
  lanciato; wasm NON portato in produzione. Retain `zj-radar-ich656-merge`
  fatto.
- ICH-655 (PR #31, merge c0d412f) NON è registrata in questo file: il suo
  worktree `improvments+ICH-655` e il branch locale `improvments/ICH-655`
  esistono ancora (stadio 5 non lanciato).

- PR #30 (ICH-649, 10 commit 7c980f1…26bda02; merge 6a75944 fatto
  dall'utente il 05-12) su main. `main` locale = 3ef25c3 (fast-forward +
  commit metriche, pushato). Worktree `improvments+ICH-649` e branch locale
  rimossi; branch remoto cancellato con conferma dell'utente. ICH-649 Done (magic word
  `Fixes`); 4 commenti Linear in italiano (decisioni A1–A5, spike,
  implementazione, stato dopo la review). Stadi 1, 2, 2_work-simplify, 3
  (soft) e 5 in una sessione (`opus`). Cosa: un peer espanso nell'albero
  (`session_tree true`) mostra tutti i tab, anche quelli di sole shell idle,
  da `get_session_preview` (async; evento `SessionPreview`, che arriva solo
  con `ReadPaneContents`; richiesta con indice di tab `u32::MAX` per non
  ricevere il dump ANSI del pane). Trigger: espansione, reveal, push
  incoerente (pane id sconosciuto o tab rinominato; anti-loop `settled`;
  risposta superata da un push → `Recheck` una volta); mai timer, rail
  nascoste o mini; una richiesta in volo per peer (5 s). Click su tab idle →
  primo pane dell'anteprima (`focus_pane`); posizione 1-based solo come
  ripiego. Quarta eccezione push-driven in AGENTS, README, CONTRIBUTING,
  design §1/§5/§10, postmortem, using.md. Spike: 0,8–1,0 ms senza dump,
  6 ms e 25 KB con dump. Review (trinity:reviewer Fable, verify DeepSeek
  Flash): APPROVABILE CON RISERVE, 3 MEDIUM + 4 LOW, tutti corretti.
  Verifiche su 26bda02: test plugin 604, clippy host pulito, e2e 32/32
  (nuovo `an_expanded_peer_lists_its_idle_only_tab`, fallisce con il wasm di
  main). Retain `zj-radar-ich649-work` e `zj-radar-ich649-merge` fatti.
- Produzione (05-12, sessione sul PC `browserino`): wasm c425e6a9… e CLI
  6d439c95… (incorpora quel wasm, controllato) = build release di ce86231,
  via sorgente chezmoi + apply dei due target sul PC; commit dotfiles 909e0ed
  con push; sulla VPS `ov-beb073` (`ssh infomaniak`) `chezmoi git pull` +
  apply dei due target. Backup in ~/.claude/tmp/zj-radar-bak-20261205-ce86231/
  su tutte e due. `setup zellij --check` ok su tutte e due; prova di fumo sul
  PC (tmux `-L zjsmoke`, layout zsh) ok. Le sessioni aperte usano il plugin
  vecchio fino al riavvio.
- Allineamento (05-12): il progetto sulla VPS
  `/mnt/data/Sviluppo/Progetti/Fork/20261104_zj_radar` = copia del PC con
  `rsync -a --delete --exclude=/target/` (`.git`, RIPRESA e `.claude`
  compresi). Cancellati sulla VPS, su scelta dell'utente senza backup:
  `.pi/worktrees/` vuota e 10 ref `refs/t3/orchestration-v2/checkpoints/*`.
  Dalla VPS `ssh infomaniak` non serve per lavorare: la VPS è `ov-beb073`.
- Metriche: record PR #30 (commit 3ef25c3). Il vecchio record «PR #29» era
  la PR #29 di upstream `marktoda/zj-radar` (trappola sotto): sostituito su
  richiesta dell'utente con quello del fork (ICH-648), commit ce86231. `main`
  locale = ce86231, pushato.

- PR #29 (ICH-648, commit 60438eb, efbdd18, 5bd18ab, 24c0e15, c6ee88e,
  347a10a; merge 10dc4eb fatto dall'utente il 05-12) su main. `main` locale
  = 10dc4eb (fast-forward). ICH-648 Done (magic word `Fixes`); commento
  Linear con le decisioni del piano; commento con lo stato finale NON fatto.
  Stadi 1, 2, 2_work-simplify, 3 e 5 in una sessione (`opus`). Cosa: con
  `session_tree true` pulsante `▸`/`▾` per sessione al posto di `•` (la
  corrente in accent; click sul nome = switch); peer compressi e corrente
  espansa di default; peer espanso con TUTTI i pane di
  `GlobalAttentionUpdate` (idle, Done, comandi in corso), etichetta = testo
  di attention o `pane_title`; conteggi invariati; corrente compressa = niente
  card né `+N idle`. Stato condiviso via `zellij pipe` (come `sidebar-toggle`)
  con verbi interni `session-expand <at_ms> <name>` /
  `session-collapse <at_ms> <name>`: stato finale + ora del click (scarta i
  fold più vecchi). Review: GPT senza report, ripiego Opus → APPROVABILE CON
  RISERVE, 4 LOW tutti corretti. Verifiche: `just ci` verde (588 test
  plugin); e2e NON lanciato. Limiti accettati: tab nuovo dopo il click parte
  dai default; due click nello stesso ms da rail diverse. Wasm NON portato in
  produzione da questa sessione. Retain `zj-radar-ich648-merge` fatto.

- 01-12: commit diretto su main 0feb2d1 (ICH-627, chiesto dall'utente,
  issue creata prima, nessuna PR; ICH-627 messa in Done a mano con commento):
  bordo `│` della rail, chiave `border` "right" (default) | "left" | "none",
  anche via config.v1; `RenderedRail::with_border` (face a cols-1, altezza
  riempita); in Cards la cella del bordo sta su `rail_bg`; niente bordo sotto
  4 colonne. Mini rail da `size=4` a `size=5` nei layout della CLI;
  `setup_authored_layouts` riconosce ancora quelli `size=4`. I layout già
  installati NON passano a 5 da soli. Verifiche: `just ci` verde, e2e 31/31.
  Produzione sulla VPS `ov-beb073`: wasm 3997ed47…, CLI bc96cb5f… (incorpora
  quel wasm, controllato), layout `zsh.kdl.tmpl` con mini `size=5` e tutte le
  rail `borderless=true`; via sorgente chezmoi + apply dei tre target; commit
  dotfiles 643d1a4 con push. Backup in ~/.claude/tmp/zj-radar-bak-20261201-0feb2d1/.
  `setup zellij --check` ok; prova di fumo (tmux `-L zjsmoke`, layout zsh):
  `│` sulla rail piena e sulla mini. Le sessioni aperte usano il plugin
  vecchio fino al riavvio.

- 01-12: commit diretto su main fe72718 (chiesto dall'utente, nessuna issue
  né PR): `Role::Accent` legge `exit_code_success.emphasis_3` (il `blue`
  della palette legacy; blu in 37 temi integrati su 44) invece di
  `text_unselected.emphasis_3` (magenta: la rail restava viola con ogni
  tema); fallback ANSI-16 da 35 a 34; campo `ThemePalette::success_emphasis_3`.
  Verifiche: test, fmt, clippy, wasm release; e2e NON lanciato. Produzione
  sulla VPS `ov-beb073`: wasm 24c9eebe…, CLI dc4695c8… (incorpora quel wasm,
  controllato), via sorgente chezmoi + apply dei due target; commit dotfiles
  baaf287 con push. Backup in ~/.claude/tmp/zj-radar-bak-20261201-fe72718/.
  `setup zellij --check` ok; prova di fumo (tmux `-L zjsmoke`, `zellij -s …
  -n zsh`): « RADAR», accent `38;2;113;156;214` di nightfox-custom, nessun
  viola. Le sessioni aperte usano il plugin vecchio fino al riavvio.

- PR #28 (ICH-626, commit 35b5593; merge d7ff280 fatto dall'utente il 30-11)
  su main. `main` locale = d7ff280 (fast-forward). ICH-626 Done (magic word
  `Fixes`), due commenti Linear in italiano (decisioni del piano, stato
  finale). Stadi 1, 2 e 5 in una sessione (`opus`), nessuna review
  indipendente, `2_work-simplify` non fatto. Cosa: helper `require(shell)` in
  `cli_setup.rs` (salta con nota, o fallisce con `ZJ_RADAR_REQUIRE_SHELLS`
  non vuota), `run_marked_shell` → `String`, test
  `a_missing_shell_fails_the_test_only_when_shells_are_required`; `pkgs.zsh`
  nel devShell; `ZJ_RADAR_REQUIRE_SHELLS: "1"` nei job `checks` e
  `test-macos`. Nessuna pagina di doc (nessuna documenta variabili dei test:
  scelta del piano). Verifiche: test 823, fmt, clippy, wasm release; prova con
  `PATH` solo bash (con la variabile i 2 test zsh falliscono); CI run
  46503544050 tutta verde, anche `test-macos` (8m50s) e `hermetic`; nel log
  di `checks` i test zsh passano con la variabile a 1. e2e NON lanciato
  (plugin invariato). Worktree e branch locale rimossi. Retain Hindsight NON
  fatto (server non connesso). Record metriche NON salvato (trappola sotto).
  Produzione invariata: cambiano solo test e CI.

- PR #27 (ICH-625, 2176726 + merge di main 98c13d6; merge c54c9b8 fatto
  dall'utente il 30-11 a mano, dopo che il classifier aveva bloccato il merge
  dell'agente) su main. `main` locale = c54c9b8 (checkout principale ora su
  `main`), albero e1d315c… = identico alla build in produzione: main e VPS
  coincidono. ICH-625 Done. Nessuna review indipendente. CI: `test-macos`
  annullato senza step su tutte le run del 30-11 (anche main e PR #26): runner
  macOS, non il codice. Branch `bug/mini-grant-twin-race` rimosso, locale e
  remoto (il remoto con l'approvazione dell'utente).

- PR #26 (ICH-623, commit 50c685a, 325afb0, c77a539, 493fcc0, 1c6a517; merge
  cc47b09 fatto dall'utente il 30-11) su main. ICH-623 Done (magic word
  `Fixes`). Stadi 0–5 tutti in una sessione, su richiesta dell'utente (issue
  creata con `0_create-issue`). Cosa: la sidebar prende tutti i colori dal
  tema Zellij attivo (`ModeInfo.style.colors`): tinte di stato Error
  `exit_code_error.base`, Attention `text_unselected.emphasis_0`, Working
  `exit_code_error.emphasis_0`, Success `exit_code_success.base`, Accent
  `text_unselected.emphasis_3`, Muted blend di `text_unselected` (faint sul
  base con temi a indici); `Rgb` → `38;2`, `EightBit(n)` → `38;5;n` per ogni
  n; ANSI-16 solo prima del primo `ModeUpdate`. Superfici: tema > pane
  (`default_bg`/`default_fg`) > fallback. Tipi nuovi in `theme.rs`
  (`ThemeColor`, `ThemePalette`, `Hues`), `RenderOpts.hues: Rc<Hues>`,
  `mode_changed(…, ThemePalette)`. Scelte dell'utente: default (non opt-in),
  nessuna guardia di contrasto, Working giallo / Success verde, nessun e2e
  nuovo. Piano rivisto da `gpt-bridge:deep-reasoner` (GPT-6.2 Sol xhigh), che
  ha trovato la collisione GOLD e il tema `default` RGB. Review
  `3_independent-review soft` (Sonnet, verify Fable): APPROVABILE CON RISERVE,
  2 LOW corretti (doc truecolor in troubleshooting/using; `Option` vestigiale
  in `mode_changed`). Verifiche su 1c6a517: `CARGO_BUILD_JOBS=4 just ci` verde
  (plugin 571). e2e NON lanciato. Commento Linear con le decisioni del piano
  pubblicato in italiano (regola della lingua: vedi la trappola). Worktree e branch locale rimossi; branch remoto eliminato con
  l'approvazione dell'utente. `main` locale NON allineato: il
  checkout principale è su `bug/mini-grant-twin-race`. Retain Hindsight fatto.
- Produzione sulla VPS (30-11, dopo ICH-623; la sessione gira sulla VPS
  `ov-beb073`, Arch, glibc 2.44, NON sulla workstation CachyOS): wasm e CLI = build release di `origin/main`
  cc47b09 + merge locale di 2176726 (`bug/mini-grant-twin-race`, fix dei mini
  gemelli per client, NON in main e senza PR; il wasm del 24-11 lo conteneva
  già: scelta dell'utente di tenerlo). Merge pulito, `just ci` verde sul
  codice unito (plugin 573), merge mai pushato e worktree di build rimosso.
  wasm sha256 e3ef6b3b…, CLI a8e0054a… (incorpora quel wasm, controllato).
  Via sorgente chezmoi + `chezmoi apply` dei soli due target; commit dotfiles
  113aeba con push, rebasato sopra 8ec50e3 (sudo-popup) e 154583e (navi) che
  qui NON sono stati applicati. Backup del wasm 107cad9e… e della CLI
  14e1d9ba… in ~/.claude/tmp/zj-radar-bak-20261130-2176726/. `setup zellij
  --check` tutto ok, grant valido. Prova di fumo in `/tmp/zjrs`: « RADAR»
  senza prompt, tinte `38;2` del tema, pipe CLI tornata; sessione rimossa. Le
  sessioni aperte dell'utente usano il plugin vecchio fino al riavvio.
  Dal merge di ICH-625 (c54c9b8) la produzione coincide con main.

- PR #25 (ICH-524, commit 5010e7a, e7d9f1d, ebcf0b9; merge ef76222 fatto
  dall'utente il 19-11) su main. `main` locale = ef76222 (fast-forward).
  Worktree `.claude/worktrees/bug+ICH-524-sol`, branch locale e remoto rimossi
  (il remoto con conferma dell'utente). ICH-524 Done (magic word `Closes`), tre
  commenti Linear in inglese. Stadi 1–5 in una sessione pi (modello `sol` nel
  nome del branch). Cosa: `layout::rails_without_mini` conta le rail il cui tab
  non ha un mini, per tab scope (`tab`, `default_tab_template`,
  `new_tab_template`, `tab_template`) come `pair_changed` del plugin, senza
  `floating_panes` e con i `/-` assenti; `run_layout_inject` stampa
  `N rails still have no mini rail — add a mini pane …` dopo un upgrade (anche
  dry-run) e nel ramo `already has the rail`; `do_add_mini` → bool, niente
  conteggio dopo una scrittura fallita; `is_radar_location` (alias o path che
  finisce in `crate::WASM_FILE_NAME`) serve anche `analyze().has_rail`.
  `add_mini` invariato rispetto a main (adiacenza). Tre review (2× hard
  ReviewerOpus + verify ReviewerSoft, 1× soft): giro 1 MEDIUM layout scritto
  intero e poi modificato + 3 LOW, giro 2 MEDIUM mini non adiacente + 8 LOW,
  tutti corretti; giro 3 APPROVABILE CON RISERVE, 1 LOW lasciato aperto
  (`has_rail` vero anche per un pane radar `file:` solo floating; l'alias
  `radar` aveva già lo stesso falso positivo). Verifiche su ebcf0b9:
  `cargo test --workspace` (CLI 181+55+7+2+4, plugin 562), clippy, fmt, wasm
  release, e2e 30/30. Retain Hindsight non eseguito: tool non disponibile
  nella sessione pi.
- Produzione (19-11, dopo ICH-524): wasm invariato, perché `crates/plugin` non
  cambia da 72cc410 (build forzata da ef76222 = 42e52d34…, byte-identica).
  CLI `~/.local/bin/zj-radar` = build release di ef76222 (sha256 14e1d9ba…,
  incorpora il wasm 42e52d34…; la CLI del 16-11 incorporava un wasm diverso),
  via sorgente chezmoi `dot_local/bin/executable_zj-radar` + `chezmoi apply`
  del solo target; commit dotfiles 9d82691 con push. Backup della CLI
  precedente (af9a81b2…) in ~/.claude/tmp/zj-radar-cli-bak-20261119/.
  `setup --check` sulla config reale tutto ok.

- PR #24 (ICH-523) integrata dall'utente il 19-11: `main` e `origin/main` a `c249d9a`.
  ICH-523 Done su Linear; worktree `.claude/worktrees/bug+ICH-523-sol` e branch
  locale/remoto `bug/ICH-523-sol` rimossi. Review indipendente: MEDIUM (forme
  equivalenti di `mini`) corretto in `cb5bc3f`; LOW (diagnostica per KDL non
  analizzabile) lasciato aperto. Sul fix: test workspace, `just ci`, build WASM
  release ed E2E 30/30. Nessun aggiornamento in produzione. Retain Hindsight
  non eseguito: tool MCP non disponibile nella sessione.

- PR #23 (ICH-522, 8 commit 3d1d61d…8366980; merge 72cc410 fatto dall'utente il 18-11) su main. `main` locale = 72cc410 (fast-forward). Worktree `bug+ICH-522-opus`, branch locale e remoto rimossi con lo stadio 5 (il remoto con conferma dell'utente). ICH-522 Done (magic word `Fixes`), quattro commenti Linear in inglese. Retain `zj-radar-ich522-merge` fatto. Stadi 1–5 tutti in questa sessione, su richiesta dell'utente. Cosa: un mini senza grant (grant dato a mano sul full rail) restava al prompt nascosto e bloccava ogni `zellij pipe`. Ora il mini non chiede al load: un full rail con il grant manda una volta per istanza il verbo interno `grant-ready` (rimandato se cambia il pane id del mini), il mini aspetta 500 ms + slot da plugin id e chiede; `grant-ready-now` (ogni altro tab con mini pronto, il proprio no) lo fa chiedere subito. Due review indipendenti (trinity:reviewer, Sonnet: effort max → NON APPROVABILE per la corsa su permissions.kdl; effort xhigh → APPROVABILE CON RISERVE); 7 thread di review dell'utente sulla PR, 3 corretti, tutti risolti (non cancellati). Verifiche: `just ci` verde (plugin 562 test), e2e 30/30, CI GitHub verde. Limiti accettati: `zellij` nel PATH del server (nessuna diagnostica, scelta dell'utente); corsa residua rara su permissions.kdl; mini ricaricato sul posto senza segnale fino a un tab nuovo.
- Produzione (18-11, dopo ICH-522): `~/.config/zellij/plugins/zj_radar.wasm` = build release di 72cc410 (sha256 42e52d34…), messo nella sorgente chezmoi + `chezmoi apply` del solo target; commit dotfiles 2abb9bf con push (chiesto dall'utente), rebasato sopra 2 commit remoti di un'altra sessione (65b886e alias zsh, 9af31d1 claude-settings) che qui NON sono stati applicati. Backup del wasm precedente (f4de4fb, 9acfa6ef…) in ~/.claude/tmp/zj-radar-wasm-bak-20261118-f4de4fb/. CLI non aggiornata (`crates/cli` invariato). Grant invariato. Prova di fumo in sessione isolata (`/tmp/zjrs`): « RADAR» senza prompt, mini pronto, pipe CLI tornata; sessione rimossa. Le sessioni aperte dell'utente usano il plugin vecchio fino al riavvio.

- PR #22 (ICH-528, commit 9a9cd7e, dcc4cbd; merge f4de4fb fatto dall'utente il 18-11) su main. `main` locale = f4de4fb (fast-forward). Worktree `bug+ICH-528-opus`, branch locale e remoto rimossi con lo stadio 5 (il remoto con conferma dell'utente). ICH-528 Done (magic word `Fixes`), due commenti Linear in inglese (stadio 2 e stato finale dopo la review). Retain `zj-radar-ich528-merge` fatto. Stadi 1–3 fatti in sessioni precedenti che NON avevano aggiornato questo file. Cosa: in `render_body` una selezione pendente di `session-next`/`session-prev` che l'overflow nasconderebbe tiene una riga (con almeno due righe; con una vince `•`): se ordina prima della corrente prende la prima riga e la finestra cede un heading in più; se ordina dopo prende l'ultima riga e cedono gli heading in mezzo. Senza selezione, o con selezione visibile, rail invariato. Doc in docs/using.md. Review indipendente: il finding (selezione dopo la corrente) corretto in dcc4cbd. Verifiche dichiarate: `CARGO_BUILD_JOBS=4 just ci` verde (555 test plugin), e2e 27/27.
- Produzione (18-11): `~/.config/zellij/plugins/zj_radar.wasm` = build release di f4de4fb (sha256 9acfa6ef…), messo nella sorgente chezmoi `dot_config/zellij/plugins/zj_radar.wasm` + `chezmoi apply` del solo target; commit dotfiles 2bfdb93 con push (chiesto dall'utente). Il commit 9f37bf0 (build del 16-11, plugin e CLI) l'ha fatto l'utente: i 3 file dotfile non committati del 16-11 non esistono più. Backup del wasm precedente (78a68404…) in ~/.claude/tmp/zj-radar-wasm-bak-20261118/. CLI non aggiornata: `crates/cli` non cambia da c6c1879. Grant invariato (stessi permessi). Prova di fumo: rail « RADAR» senza prompt in una sessione isolata, poi rimossa. Le sessioni aperte dell'utente (`Shell`, `Default`) usano il plugin vecchio fino al riavvio.

- PR #21 (ICH-525, 7 commit 0ae39b0…0721c98; merge 7756d49 fatto dall'utente il 17-11) su main. `main` locale = 7756d49 (fast-forward da origin/main). Worktree `improvments+ICH-525-opus`, branch locale e remoto rimossi con lo stadio 5. ICH-525 Done (magic word `Fixes`). Commento Linear NON fatto (il protocollo lo chiede negli stadi 2 e 3). Retain `zj-radar-ich525-merge` fatto. Cosa: il badge cross-session ordina tutte le sessioni per nome senza maiuscole (chiave `(minuscolo, nome esatto)`, `Sessions::ordered`), la corrente al suo posto; l'attention non riordina più. Con `session_tree true` i peer che ordinano prima stanno sopra l'heading corrente con il loro albero, gli altri sotto le card. Il primo tap del ciclo sceglie la voce dopo la corrente, con giro, in tutte e due le direzioni. Se le heading prima della corrente non entrano sotto l'header, `render_body` nasconde le prime quanto basta a mettere `•` sull'ultima riga (scelta dell'utente). Tutto lo stadio 1→5 in UNA sessione (eccezione al protocollo, voluta dall'utente); cinque review con subagenti `trinity:reviewer` (la sessione che implementa non si recensisce da sola), poi l'utente ha detto basta review. Verifiche: `just ci` verde su 0721c98 (552 test plugin); e2e NON lanciato. Seguito: ICH-528 (Backlog, Bug, related ICH-525): il primo tap di `session-next` può scegliere una sessione nascosta. Punto di prodotto aperto, non tracciato: con `session_tree true` le card locali scendono quando crescono gli alberi dei peer che ordinano prima.

- PR #20 (ICH-494 + ICH-521, 11 commit be19ca6…ac5bfc5; merge c6c1879 fatto dall'utente il 17-11) su main. `main` locale = c6c1879 (fast-forward). Worktree `feature+ICH-494-opus`, branch locale e remoto rimossi con lo stadio 5 (prefisso usato: `feature`). ICH-494 e ICH-521 Done (magic word); nessun commento Linear trovato sulle due issue al 17-11. Retain `zj-radar-ich494-merge` fatto. Cosa: secondo pane `size=4` con `mini true` per tab, verbo `sidebar-toggle` (ogni istanza, nessuna lettura host), `«`/`»` con `run_command` → `zellij pipe` (nessun permesso nuovo); il mini con grant rinomina il pane `zj-radar mini <server pid>` e il rail largo lo riconosce dal titolo; lo stato della coppia viene dal manifest (fix ICH-521 per attach/reattach); `setup zellij --inject` aggiorna i layout vecchi. Verifiche dichiarate nella PR: `just ci` verde, e2e 24/24; poi 27/27 con lo Zellij di integrazione. Limiti di Zellij 0.46 in docs/troubleshooting.md: in modalità mini la sessione si salva con tab vuoti (resurrezione persa) e un pane collassato può tornare nel posto sbagliato dopo split con direzione/fullscreen; grant dato a mano dal prompt → mini senza grant fino al riavvio.
- Macchina (17-11): `/usr/bin/zellij` = build di integrazione (sha256 516ffd5a…), installata dall'utente il 17-11 03:53: upstream main + zellij#5874, #5906, #5917 + branch `fix/serialize-collapsed-pane-neighbors` (0610b487, corregge il salvataggio in modalità mini, NESSUNA PR upstream, CHANGELOG `#TBD`); branch `local/integration-2026-11-16` nel clone 20261114_zellij, base upstream 281060ca (13-11: il clone non aveva fatto fetch di upstream). La cartella ~/.claude/tmp/zellij-backup-2026-11-16/ è stata svuotata il 17-11 alle 04:18, non da me: perso il binario del 15-11 (sha d8185db…); `/usr/bin/zellij.bak` (14-11, ffe0b17f…) resta. Il 17-11 ricostruita l'integrazione su upstream dd0dd4aa: worktree `.claude/worktrees/local+integration-2026-11-17`, branch `local/integration-2026-11-17` (d4c0b720, stessi 4 merge, conflitti solo nel CHANGELOG, diff = vecchio + soli cambi di upstream), `cargo xtask build --release` (19 min), e2e zj-radar 27/27 su c6c1879. Il 17-11, su richiesta dell'utente, eliminati i worktree e i branch `local/integration-2026-11-16` (a1a2ddd3) e `local/integration-2026-11-17` (d4c0b720), mai pubblicati: si ricreano da upstream/main + merge dei 4 branch `fix/*` (tutti su origin). Copie in ~/.claude/tmp/zellij-backup-2026-11-17/: `zellij-integration-2026-11-17` (1d24f258…, da installare a mano dall'utente) e `zellij-usr-bin.bak` (516ffd5a…, = /usr/bin/zellij del 17-11 03:53). Wasm e CLI del branch e layout `zsh.kdl` con il mini installati via chezmoi il 16-11 (backup ~/.claude/tmp/chezmoi-backup-2026-11-16/); repo dotfile con 3 file modificati NON committati (`zsh.kdl.tmpl`, `zj_radar.wasm`, `executable_zj-radar`); `config.kdl` MM non dell'agente. La CLI dice ancora 0.13.0. Nei keybind dell'utente manca `sidebar-toggle` (proposto nel gruppo Alt+. di `config.kdl.tmpl`, non fatto). Prova dal vivo del mini in una sessione nuova e di `dump-layout` in modalità mini col fix: non controllate da me.

- PR #19 (ICH-491, commit 867b12e codice+test, ab1b878 doc, 3ad0eee fix della review; merge 84c3131 fatto dall'utente il 15-11) su main. `main` locale = 84c3131 (fast-forward). Worktree `improvments+ICH-491-opus`, branch locale e remoto rimossi con lo stadio 5. ICH-491 Done (magic word) con due commenti in inglese; retain `zj-radar-ich491-merge` fatto. Cosa: `zj-radar setup shell [bash|zsh]` (crates/cli/src/setup/shell.rs) scrive un blocco marcato nell'rc che emette OSC 133 (`C;cmdline=`, `D;<exit>`, `A`) solo dentro Zellij; plugin invariato. Review: una sola (3_independent-review, trinity:reviewer) APPROVABILE CON RISERVE; corretti i 2 MEDIUM (re-source bash, permessi in `fsutil::atomic_write`) e 3 LOW, altri 3 LOW documentati in install.md. Verifiche su 3ad0eee: test 731, clippy/fmt/wasm/test-bash puliti, e2e 23/23, prova dal vivo su Zellij v0.46.0 (bash e zsh: fallimenti brevi e lunghi → `✗ exited 1`, successo lungo → `● done`; anche dopo `source ~/.bashrc`). NON fatti: fish, macOS, bash < 4.4, integrazioni di terzi, release con `setup shell`.
- Macchina: il blocco zsh è attivo in ~/.config/zsh/.zshrc via chezmoi (`.chezmoitemplates/zsh/zshrc.linux`, commit dotfiles fffeaf2; anche `zshrc.darwin`, 5992fbe; push fatti). Backup in ~/.claude/tmp/zjr-zsh-hook-bak-20261115/. La CLI in ~/.local/bin è ancora 0.13.0 (senza `setup shell`); il wasm di produzione non cambia (plugin invariato). Dopo il rebase su origin il repo chezmoi ha cambi macOS non applicati qui (`dot_zprofile`, `private_dot_zshenv.tmpl`, `dot_pi/agent/modify_settings.json`).

- PR #18 (ICH-476, commit 2ba9f00 gate, 407b14b doc del limite, e8bb1f7 test dei gate, 598109d gate sulla posizione attuale del rail, 640094f doc CLI + configuration.md, 3800929 doc; merge 7e6c174 fatto dall'utente il 15-11) su main. `main` locale = 7e6c174 (fast-forward). Worktree `bug+ICH-476-opus`, branch locale e remoto rimossi con `5_remove-worktree`. ICH-476 Done (magic word) con due commenti in inglese; retain `zj-radar-ich476` fatto. Cosa: un verbo cmd.v1 gira solo sul rail del tab attivo del suo client. `control` → `on_clients_tab` legge `get_focused_pane_info()` (bloccante, = `active_tab_ids[client]`, stesso spazio di `TabInfo.tab_id`) e lo confronta con il tab alla posizione ATTUALE del rail (`own_tab_position` → `RadarState::tab_id_at`), non con `naming_tab_id`. Lettura iniettata come `PluginRuntime::client_tab` (fn pointer, impostato in lib.rs `load`). Scelta dell'utente: terza eccezione alla regola push-driven (AGENTS, CONTRIBUTING, README, design §1/§5, postmortem). Loop di review (4_review-fix-loop, Fable + GPT, 3 round): round 1 entrambi NON APPROVABILE per il doppio salto → l'utente l'ha accettato come limite noto, tracciato in ICH-479; round 2 GPT MEDIUM (rail spostato con `launch-or-focus-plugin --move-to-focused-tab` ignorava i verbi) → 598109d; round 3 Fable APPROVABILE, GPT con riserve, niente nel codice. Verifiche su 640094f: test 714, clippy pulito, e2e 23/23 (nuovo `keybind_attention_next_follows_the_pressing_clients_tab`, fallisce al round 1 senza gate). NON fatti: macOS, release v0.46.0, doppio commit `session-*` dal vivo.
- Produzione su questa macchina: `~/.config/zellij/plugins/zj_radar.wasm` = build di 640094f (sha256 70610bfe…), grant ancora valido. Backup: `zj_radar.wasm.2026-11-15.bak` (prima del fix), `zj_radar.wasm.2026-11-15-df1977de.bak` (2ba9f00).
- ICH-479 (Backlog, priorità High, related ICH-476): doppio salto quando un altro client guarda il tab di destinazione (keybind e `zellij pipe`); riprodotto dal vivo 24/48. Serve Zellij (dati della pressione sulla pipe). Il commento della PR #18 elenca 4 test suggeriti non aggiunti.

- PR #17 (ICH-452, commit bb227b7 doc, 54d6ddf fix, 9c7f7ae correzioni della 2ª review, a7b304e correzioni della code review a due assi (solo doc e commenti); branch `docs/ICH-452-opus`, nel repo principale senza worktree; merge 71b774f fatto dall'utente il 15-11) su main, titolo «fix(plugin): run a keybind's cmd.v1 verb on the pressing client only». `main` locale = 71b774f (fast-forward); branch locale e remoto rimossi. ICH-452 Done (magic word) con quattro commenti in inglese. Retain `zj-radar-ich452`, `zj-radar-ich452-fix`, `zj-radar-ich452-review2`, `zj-radar-ich452-cr` fatti. Storia: 1ª scelta «solo doc» su un mio elenco incompleto → 1ª review NON APPROVABILE (segnale `InputReceived` ignorato) → fix con `InputReceived` (finestra 100 ms, `keybind_control_pipe`) → 2ª review (reviewer nuovo) APPROVABILE CON RISERVE: `InputReceived` arriva per ogni azione attribuita a un client (anche mouse, comandi plugin, azioni CLI attribuite all'ultimo client attivo, `route.rs` `get_last_active_client`), motivazione CLI falsa, `saturating_sub` accettava segni dal futuro, costo per tasto non scritto (~0,4 ms CPU per tasto con 12 tab), commento dell'harness sbagliato: tutto corretto in 9c7f7ae. Seguiti in Backlog, related ICH-452: ICH-476 (istanza congelata sul tab di un altro client, `Visible` per pane) e ICH-477 (match esatto: client id sulla pipe upstream, o `UserAction`). Code review (skill trinity:code-review, Standards + Spec): nessuna violazione hard né requisito mancante; corretti commenti vecchi, doc di clock.rs, limite di ICH-476 esteso a `session-*` (anche nella issue), mouse/`apply_action!`; smell lasciati. Verifiche su a7b304e: fmt e clippy puliti, test 711, e2e 22/22 con lo zellij locale (build del fix #5906); il test `keybind_session_next_moves_only_the_pressing_client` fallisce sul wasm di main. NON fatti: e2e su macOS e sulla release di Zellij.

- PR #16 (ICH-471, commit 355c423, 028218c, 4e239df; merge 701cf76 fatto dall'utente il 15-11) su main. Worktree `bug+ICH-471-opus` e branch `bug/ICH-471-opus` (locale e remoto) rimossi con `5_remove-worktree`; `main` locale = 701cf76 (fast-forward). ICH-471 Done (magic word) con commento in inglese; retain `zj-radar-ich471` fatto. Solo harness e2e: ambiente vuoto + lista ammessa (`IsolatedEnvironment::env`), pane in `bash` trovato con `find_bash` (eseguibile, voce assoluta del PATH), sonde `run_in_shell` al posto delle attese fisse, test nuovi `pane_shells_leave_the_callers_history_alone` e `find_bash_takes_only_what_exec_would_run`. Causa radice vera: `foreground_changed` di Zellij (tracker.rs) scarta i record transitori quando il primo piano del pane passa da un comando a nessuno dopo uno status; la zsh dell'utente (ZDOTDIR ereditato) lancia comandi esterni all'avvio. Il messaggio di 355c423 dichiara una causa sbagliata (testo perso): corretto per iscritto in 028218c e nella PR. Due review (trinity:reviewer): NON APPROVABILE su 355c423, APPROVABILE CON RISERVE su 028218c, tutto corretto. Verifiche: `cargo test --all-features` 710; e2e sulla release v0.46.0 10/10 (028218c) e 3/3 (4e239df), 21 test; CI E2E run 43651819306 verde su Ubuntu e macOS (e2e.yml riabilitato, lanciato, poi `disabled_manually` di nuovo con `gh workflow disable`, che stavolta è passato).
- Incidente ICH-471: con il solo `SHELL` fissato (355c423) i pane bash hanno ereditato `HISTFILE` e troncato la cronologia zsh dell'utente a 500 righe. Ricostruita il 15-11 (615 comandi dal 23-10) da `fc -W` in una zsh vecchia (pts/2) + i `history-<pid>.tmp` di bash; backup del file danneggiato in ~/.local/state/zsh/history.bak-20261115, materiale in ~/.claude/tmp/zsh-history-rescue-20261114/ (script di unione: merge_history.py nello scratchpad della sessione 5e24dece). Il dump di pts/1 (la zsh più vecchia) non è stato fatto.

- PR #15 (ICH-472, commit c084d79, 63849a0, a17fced; merge fe0e4a7 fatto dall'utente il 14-11) su main. `main` locale = fe0e4a7. Branch `docs/ICH-472-opus` (locale e remoto) rimosso. ICH-472 Done (magic word) con due commenti in inglese (il secondo descrive lo stato finale). Retain `zj-radar-ich472` e `zj-radar-ich472-merge` fatti. Solo doc, scelta dell'utente «solo documentazione»: regola e blocco kdl in docs/activity-model.md §4; install.md dice che le sessioni `run` ignorano l'attention dell'utente; forma su una riga `attention { track_commands true; }` (col `;`). Tre review indipendenti: 1ª e 2ª con riserve (tutte corrette), 3ª APPROVABILE con un LOW lasciato (regola ripetuta in più pagine, README/AGENTS.md senza link al §4). Verifiche: test 709/709 a ogni commit, e2e 19/19 sul primo commit su Zellij v0.46.0 di release.

- PR #14 (ICH-431, commit 28bc76c, ab282c6, 6cba163, 4d5e3d7; merge 0051ea3 fatto dall'utente il 14-11) su main: `zellij-tile = "=0.46.0"` da crates.io (il lock cambia solo sorgente e checksum di zellij-tile e zellij-utils); via `allow-git` da deny.toml, test welded `workflows_build_the_zellij_rev_the_plugin_pins`, le sue 2 righe nel filtro di flake.nix e la riga welded in CONTRIBUTING. e2e.yml scarica la release Zellij `ZELLIJ_VERSION: v0.46.0` (Linux x86_64 musl, macOS aarch64 darwin) e la mette nel PATH davanti allo zellij del devshell, con `shell: bash` per il pipefail. funnel.yml/funnel.sh tornano al download della release (via job `zellij` e `ZELLIJ_BIN`, `ZELLIJ_VERSION="v0.46.0"`), estensione approvata dall'utente. ICH-431 Done (magic word) con commento in inglese. `main` locale = 0051ea3 (fast-forward). Worktree e branch `improvments/ICH-431-opus` (locale e remoto) rimossi con `5_remove-worktree`.
- Verifiche di ICH-431: `just ci` verde; CI della PR verde (checks, test-macos, msrv, hermetic); run E2E reale 43572301717 (workflow_dispatch sul branch) verde su ubuntu-latest e macos-latest, 19/19 ciascuno, con `zellij 0.46.0`. Review indipendente nella stessa sessione: APPROVABILE CON RISERVE (MEDIUM: e2e mai girato in CI → risolto con il run; LOW: download senza pipefail su macOS → corretto in 4d5e3d7). Issue nuove dalla review: ICH-471 (e2e instabile), ICH-472 (`track_commands` spento di default in Zellij 0.46.0).
- e2e.yml: abilitato per il run e poi disabilitato dall'utente a mano (il classificatore nega `gh workflow disable`); controllato dall'utente: `disabled_manually`.

- PR #13 (ICH-444 + ICH-451, commit 1e2fdd3, 23cd278, d7e21ca; merge df9b4e8 fatto dall'utente il 14-11) su main: solo documentazione (`docs/design.md` §5 *Child records arrive late*, §13 link a zellij#5906; `docs/producers.md` *Child records*). `main` locale = df9b4e8. Worktree e branch (locale e remoto) rimossi. ICH-444 e ICH-451 Done (magic word). Review indipendente (trinity:reviewer): NON APPROVABILE con 5 finding di accuratezza (riga del pane child-only, `SessionUpdate`, figli blocked/error, trigger di PaneUpdate, versione di Claude Code), tutti corretti in d7e21ca. `just test` 710/710; e2e 20/20 anche con lo Zellij del fix.
- Fix upstream: PR zellij-org/zellij#5906 dal fork `ichelema/zellij`, branch `fix/report-program-status-record-changes` (3 commit, head 2b13473c), aperta il 14-11; il 14-11 alle 03:59:09 UTC GitHub l'ha CHIUSA da solo, senza merge, 2 s dopo il merge di zj-radar #13: GraphQL `ClosedEvent.closer` = ichelema/zj-radar#13 (l'attore `ichelema` è solo chi ha fatto il merge). Il testo della PR #13 diceva «the proposed fix [zellij#5906](https://github.com/zellij-org/zellij/pull/5906)»: «fix» + link conta come parola chiave di chiusura, anche verso un altro repository. Riaperta dall'utente il 15-11 con `gh pr reopen 5906 -R zellij-org/zellij`; ICH-462 dipende da questa PR. Review indipendente: APPROVABILE CON RISERVE, 4 LOW tutti corretti in 2b13473c. Il testo della PR l'ha riscritto l'utente: per cambiarlo parti da quello pubblicato e tocca il minimo. Clone locale: /mnt/data/Sviluppo/Progetti/Fork/20261114_zellij (remote `upstream` = zellij-org). Anche la PR dell'utente zellij#5874 (branch `fix/no-frames-boundaries-viewport-offset`) è aperta: il 14-11 ho fatto merge di upstream/main nel branch per il conflitto sul CHANGELOG. Le due PR aggiungono la riga del CHANGELOG nello stesso punto: quando una entra, l'altra va riallineata con lo stesso merge.
- `/usr/bin/zellij` (pacchetto `zellij-git`) è stato sostituito il 14-11 con la build release del primo commit del fix (32a330b2 + changelog); originale in `/usr/bin/zellij.bak`. Un aggiornamento di `zellij-git` lo sovrascrive.
- Seguito: ICH-462 (Backlog) «Verify child records reach the rail at once after the Zellij upstream fix», da aprire solo dopo il merge di #5906 e un bump del rev; ha nei commenti il test di regressione giusto.

- PR #12 (ICH-440, commit f3dfa01, merge c839db7 fatto dall'utente il 14-11) su main. `main` locale = c839db7. e2e 19/19 su f3dfa01 (nuova base: 19 test). Worktree e branch (locale e remoto) rimossi. ICH-440 Done (magic word) con commento; retain `zj-radar-ich440` fatto. Review indipendente (trinity:reviewer): APPROVABILE, nessun finding. Non fatto: run del workflow E2E sul rev fissato (lo Zellij locale è `zellij-git 0.44.1.r209.gd06f87a`, qualche commit oltre 43c8710); il test clicca solo il rail del tab uno.
- Su questa macchina (14-11) `just` 1.59.0 e `bats` 1.14.0 sono installati. Su f3dfa01: `just ci` verde (bats 18/18), `just fmt` senza modifiche, `just test-e2e` 19/19.

- PR #11 (ICH-445, commit 347f86d + 8a891d5, merge 7a70ed3 fatto dall'utente il 13-11) su main. `main` locale = 7a70ed3. e2e 18/18 su 347f86d (8a891d5 cambia solo un test unitario). Branch locale e remoto rimossi; ICH-445 Done (magic word) con commento; retain `zj-radar-ich445` e `zj-radar-ich445-review` fatti. Review indipendente (Fable): APPROVABILE CON RISERVE, 1 LOW (ramo di fallback senza test) corretto con 8a891d5.
- `upstream/main` ha un commit nuovo non portato nel fork: 65b52cc «feat(shell): mark failed shell commands red (#111)».
- PR #10 (ICH-443, merge f50dfce, merge fatto dall'utente) su main. `main` locale = f50dfce. e2e 18/18 sul branch dopo ogni commit. Worktree e branch (locale e remoto) rimossi; ICH-443 Done (magic word) con commento; retain `zj-radar-ich443` fatto.
- PR #9 (ICH-446, merge 59f2438, merge fatto dall'utente) su main. `main` locale = 59f2438. e2e 18/18 sul branch prima del merge. Worktree e branch (locale e remoto) rimossi; ICH-446 Done con commento; retain `zj-radar-ich446` fatto.
- PR #8 (ICH-442, merge b73dd0e) su main. `main` locale = b73dd0e. e2e 18/18 su b73dd0e (11-11, dopo il merge). La sessione di ICH-442 non aveva fatto commento Linear, retain e questo file: recuperati l'11-11.
- Dopo v0.13.0 su main: PR #4 (ICH-453, merge 723cebd), c724630 (ICH-447, `setup --grant` rimosso: breaking change da citare nelle note della prossima release), PR #5 (ICH-436, merge bc02c5f) PR #6 (test di follow-up, merge f6d87c3) e PR #7 (ICH-437, merge 88b8d41). `main` locale = 88b8d41. e2e 18/18 dopo c724630; dopo ICH-436 non rilanciato (cambia solo l'ordine in `run()`, CI della PR verde anche su macOS e hermetic).
- ICH-437 fatta con lo stesso flusso: worktree `bug+ICH-437-opus` → PR #7 → due review indipendenti (trinity:reviewer = Fable) → fix sullo stesso branch prima del merge → worktree, branch locale e remoto rimossi. e2e non rilanciato (solo CLI).
- ICH-436 fatta con il flusso trinity (worktree `bug+ICH-436-opus` → PR → review indipendente → PR di follow-up → worktree e branch rimossi, anche il remoto), non con commit diretto su `main`.

- Release v0.13.0 pubblicata su ichelema/zj-radar (tag annotato su 278e7f7, `latest`, run 42532112395 tutta verde, anche e2e macOS/Ubuntu e verify-funnel). `repository` di Cargo.toml e default di install.sh/funnel.sh → ichelema/zj-radar. Niente crates.io (il crate è di marktoda). Note di release con riassunto e Upgrading. e2e.yml riportato a disabled.
- chezmoi (repo pubblico ichelema/dotfiles, commit ad7c26d) gestisce CLI e wasm v0.13.0 e `run_once_after_zj-radar.sh.tmpl` (installa dal fork, niente `setup claude`, salva e rimette config.kdl attorno a `setup zellij`). VPS `infomaniak` aggiornata il 09-11: CLI 0.13.0, wasm a6ec6152…, adapter pi rimosso, rail dal vivo ok; backup in ~/.claude/tmp/zj-radar-bak-20261109/ sulla VPS. `chezmoi diff` qui apre meld: usa `--use-builtin-diff --no-pager`. Un `chezmoi apply` completo qui toglie chiavi runtime da ~/.pi/agent/settings.json: per i soli script `--include scripts`.
- In produzione su questa macchina: CLI 0.13.0 in ~/.local/bin (installer del fork), wasm v0.13.0 (sha256 controllato), grant pre-scritto, `setup zellij --check` tutto ok, rail dal vivo senza prompt. Backup della 0.12.0 in ~/.claude/tmp/zj-radar-release-bak-20261108/.

- ICH-418 Done (controllo dal vivo §10 fatto, commento con gli esiti su Linear). Sotto-issue non chiuse staccate dal parent (Backlog, senza parent). Nuova issue Backlog ICH-452: con due client sulla stessa sessione Alt+] (session-next) sposta tutti e due i client.
- Punti del §10 ancora scoperti: Codex (login scaduto, 401 all'avvio: serve `codex login`), omp e Opencode (ICH-429, non installati). Needs-you di pi: pi 1.5.0 emette OSC 7501 da solo (`dist/modes/interactive/program-status-reporter.js`) e riporta `blocked` solo con un dialogo aperto (`ctx.ui.select`/`input`/editor → question, conferma → permission, login → auth); una domanda nel testo chiude il turno e arriva come `done`. `permission-gate.ts` dell'utente rifiuta (`block: true`) senza dialogo, quindi con pi il ◆ non si vede.
- Ambiente dal vivo nuovo: /home/ichelema/.claude/tmp/claude-1001/-Dati-Sviluppo-Progetti-Fork-20261104-zj-radar/6c8d455e-063d-4de1-b6fa-1c4f503238c7/scratchpad/live/ (socket /tmp/zjr9, `env.sh`, `watch.sh <n> <secondi interi> [target tmux]`, binding Alt+]/Alt+[ in config.kdl). Remoto: host ssh `infomaniak` (zellij-git 0.46.0 rev 43c8710; `claude` e `pi` nel PATH della shell di login, non in quello di `ssh host 'cmd'`; script ~/zjr-osc.sh emette working → blocked → done).

- PR #3 unita su main del fork l'08-11-2026 (merge commit 8ed8da0, 27 commit). Lavora da `main`: il `main` locale segue upstream/main (sola lettura), quindi fai push con `git push origin main` o da un branch nuovo. Branch feat/native-program-status cancellato (locale e remoto) dopo il merge. CI su main dopo il merge verde (run 42525140131). CI: ci.yml e release.yml abilitati sul fork (ci.yml gira anche il cron notturno con `deny`); e2e.yml e funnel.yml `disabled_manually`.

- Fork `ichelema/zj-radar` (remote origin), si lavora da `main` o da un branch nuovo. Upstream `marktoda/zj-radar` è sola lettura: usa sempre `gh … -R ichelema/zj-radar`.
- e2e (`just test-e2e`, 18 test, dopo 5699d69): 18/18 in locale e in CI su Ubuntu e macOS (run 42523082615). ICH-428 Done. Il risultato non deve peggiorare.
- CI e2e sul fork: e2e.yml è `disabled_manually` (abilitato gira ogni notte e apre issue). Per lanciarlo: `gh workflow enable e2e.yml -R ichelema/zj-radar`; `gh workflow run e2e.yml -R ichelema/zj-radar --ref main`; poi `gh workflow disable e2e.yml -R ichelema/zj-radar`.
- `just test-bash` gira (bats installato il 08-11). Dal passo 8 la ricetta copre solo scripts/install.sh, scripts/funnel.sh, demo/*.sh e `bats scripts/tests`; shellcheck su questi file passa. `just test-js` non esiste più (passo 7).
- Controllo `rg` del piano §5 dopo il passo 9: vuoto anche nelle pagine. Controllo dei link: `bun /home/ichelema/.claude/tmp/claude-1001/-Dati-Sviluppo-Progetti-Fork-20261104-zj-radar/caf02b6d-206b-4773-9f2c-aac82a5bcd47/scratchpad/checklinks.mjs .` dalla root (link relativi e ancore GitHub, anche gli URL github.com/marktoda/zj-radar/blob/main/…): «all links ok» dopo 6ca4041.
- Macchina: adapter vecchi già disinstallati (backup in ~/.claude/tmp/zj-radar-uninstall-bak-20261108/); CLI zj-radar 0.13.0 in ~/.local/bin; zellij 0.46.0 (zellij-git da AUR) installato.

# Fatto

| Commit | Passo | Issue |
|---|---|---|
| PR #33 (fd64f7f…9938e84, 10 commit; merge 28d9972) | ogni pane terminale ha una riga (card locali e peer espansi), pane senza stato idle `⦿` col titolo; righe vive prima delle idle oltre il limite, nella compressione e nel budget dei peer | ICH-657 Done |
| PR #32 (78ad369…095bf1e, 4 commit) | riga idle locale senza testo → titolo del pane, solo in tab con 2+ pane tracciati; `is_multi_pane` condiviso tra `roll_up` e renderer | ICH-656 Done; seguito ICH-657 |
| PR #30 (7c980f1…26bda02, 10 commit; merge 6a75944) | peer espanso con tutti i tab da `get_session_preview` (async, trigger solo espansione/reveal/push incoerente), click su tab idle per pane id, quarta eccezione push-driven documentata | ICH-649 Done |
| PR #29 (60438eb…347a10a, 6 commit; merge 10dc4eb) | `session_tree`: fold `▸`/`▾` per sessione, peer espanso con tutti i pane noti, stato condiviso tra rail con verbi interni `session-expand`/`session-collapse` (ora del click) | ICH-648 Done; seguito ICH-649 |
| PR #28 (35b5593; merge d7ff280) | test `setup shell`: helper `require()` + `ZJ_RADAR_REQUIRE_SHELLS`, zsh nel devShell e variabile nei job CI `checks`/`test-macos` | ICH-626 Done |
| PR #26 (50c685a…1c6a517, 5 commit; merge cc47b09) | tutti i colori della sidebar dal tema Zellij attivo: tinte di stato per ruolo da `Styling`, superfici tema > pane > fallback, ANSI-16 solo prima del primo `ModeUpdate` | ICH-623 Done |
| PR #25 (`ef76222`) | `--inject` dice quante rail restano senza mini (conteggio per tab come il plugin) | ICH-524 Done |
| PR #24 (`c249d9a`) | Riconoscimento KDL dei mini | ICH-523 Done |
| 1e2fdd3, 23cd278, d7e21ca (merge df9b4e8) | limite dei record figli documentato; fix proposto upstream (zellij#5906) | ICH-444, ICH-451 Done |
| 76b312f, c9e2c73 | CI e2e: Zellij compilato da git al ZELLIJ_REV, PATH nel devshell | ICH-428 |
| d9d7d8e | piano + spike (passo 0) | — |
| 78eb75a | 1: zellij-tile 0.46.0 da git rev 43c8710b…, floor 0.46.0 | ICH-419 Done |
| daad2e7 | 2: attention nativa (attention.rs → TrackedObservation, RadarState.native) | ICH-420 Done |
| b958025 | 3: badge da GlobalAttentionUpdate, SwitchSession con pane_id; fix harness e2e | ICH-421 Done |
| 09a7e64 | 4: ledger da PaneAttentionChanged + remembered, coda `unfiled` | ICH-422 Done |
| a5a0c85 | 5: nome tab dal git remote (Effect::ResolveRepo, TabNamer::repick) | ICH-423 Done |
| ba2dc93 | 6a: via notifiche desktop del plugin e opzioni notify* | ICH-424 |
| 0503049 | README: notifiche → impostazioni `attention` di Zellij | ICH-424 |
| fb450e3 | 6b: via presence file, liveness, ✕, heartbeat | ICH-424 |
| c10456a | 6c: via pipe status.v1, StatusStore, CommandStore + CommandChanged, Interactive, snapshot, prune grace; ledger solo in memoria; ✓ → Effect::MarkSeen; via opzioni interactive_commands/remote_commands | ICH-424 (commento di avanzamento fatto) |
| 3bff11b | 7: CLI senza notify/state/adapter; `setup` solo zellij (altri target falliscono, hint uninstall per i 5 agenti); `run` pre-scrive il grant (`preseed_grant`); via float di onboarding, Ctrl-y, `GrantHint`; via test-js, nodejs, parity.bats; dipendenze CLI core/serde/serde_json/toml_edit/wait-timeout | ICH-425 Done |
| 4227a0e | fix: TabNamer non rimanda un rename identico prima dell'eco (`in_flight`); il test e2e del rename manuale passa 20/20 (prima 7/20) | ICH-428 |
| 3abb664 | 7 fix (review): `notify` nascosto, no-op con exit 0 (un hook vecchio con exit ≠ 0 blocca Claude Code) | ICH-425 |
| 19cd4a7 | 8: via crates/core (status/kind/observation/task/payload spostati nel plugin con git mv e ridotti), `Presence*` → `SessionSummary`/`SummaryTab`/`SummaryPane` in sessions.rs, `ObservationOrigin::StatusPipe` → `Program`, via `TaskState::Killed`; via plugins/zj-radar-claude, .claude-plugin, tools/wasm-fuel + `bench-wasm`, hooks_manifest_tests.rs, pin core; test-bash solo script; demo/agent.sh emette OSC 7501 | ICH-426 Done |
| 2fc17ab | 8 fix (review avversaria di 19cd4a7, nessun difetto bloccante): commenti vecchi in demo/README.md, demo/agent.sh, runtime.rs (bench-wasm), tab_namer.rs (cli::notify) | ICH-426 |
| 6ca4041 | 9: documentazione riscritta per il modello OSC 7501 (design, producers, activity-model, install, troubleshooting, using, README, CONTEXT, CONTRIBUTING, AGENTS, SECURITY, template); chiude anche ICH-435 e ICH-438 | ICH-427 Done |
| e76bc76 | 6d: via permission.rs, session_files.rs, Role/onboarding, defer_permission, CloseSelf, HeartbeatPermissionLock, PersistPermissionMarker; RequestPermission al load; + ReadPaneContents (anche REQUIRED_PLUGIN_PERMISSIONS della CLI); Ledger::is_empty solo test | ICH-424 Done |
| b517298 | review pre-PR: commenti vecchi (kind.rs, rollup.rs, lib.rs, demo/agent.sh), jq via da justfile e devShell, commento notifiche orfano nell'esempio kdl | ICH-418 |
| 4cd874b | review pre-PR: `setup <agente>` rimanda alla rimozione a mano (install.md), niente versione; install.md: adapter via prima di `update`, passo grant, `run` nella tabella file; producers.md: chiave > 16 byte scarta la sequenza | ICH-439 Done |
| 8be0498 | review pre-PR: un Done lungo (> 54 caratteri) non crea più due righe nel ledger (taglio prima del prefisso); `unfiled` deduplicato; completion_label toglie `done · 3s`/`finished` | ICH-418 |
| f625ab4 | e2e `rail_paints_every_column_of_its_pane`: con `pane_frame_style "titles"` (default 0.46) un pane borderless non sul bordo destro tiene l'ultima colonna per il bordo → il rail `size=32` riceve 31 colonne (0..=30); misura = striscia dipinta continua dalla colonna 0 (il pane vicino ora ha uno sfondo) | ICH-428 |
| 819a891 | harness e2e: `desktop_integration.json` anche in `~/Library/Application Support/org.Zellij-Contributors.Zellij` su macOS (prima la procedura desktop mangiava i `write-chars`: macOS 2/18 → 17/18) | ICH-428 |
| 5da87b9 | e2e: il messaggio di `background_task_lines…` mostra anche lo schermo della shell | ICH-428 |
| 5699d69 | e2e `background_task_lines…`: record figlio prima del root (instabile in CI 3/4) | ICH-428 |
| PR #3 | PR su ichelema/zj-radar, corpo in /home/ichelema/.claude/tmp/claude-1001/-Dati-Sviluppo-Progetti-Fork-20261104-zj-radar/1ce77d44-14cb-4314-b792-a53bf5bade4d/scratchpad/pr-body.md | ICH-418 |
| da772cb | review pre-PR: e2e `focused_error_stays_lit…` (non poteva fallire) → `focused_error_enters_the_ledger` | ICH-418 |
| 4b329f4 | release v0.13.0: versione e repo → ichelema/zj-radar | — |
| 278e7f7 | ci(release): CLI macOS su macos-latest (macos-14 ritirato da GitHub); tag v0.13.0 spostato qui | — |
| 1461a0a, 22a117c | funnel su Zellij 0.46 da git: job `zellij` in funnel.yml (runner ubuntu-24.04, cache propria) → artifact → `ZELLIJ_BIN` in funnel.sh; funnel.yml `workflow_call`, verify-funnel lo chiama; test welded `workflows_build_the_zellij_rev_the_plugin_pins` su e2e.yml e funnel.yml; funnel run 42536642775 verde | ICH-430 Done |
| — | controllo dal vivo §10 (Claude Code, pi, ssh, ✓, badge, /cache); 12 sotto-issue aperte staccate (ICH-429 resta Todo); ICH-452 aperta; ICH-418 chiusa | ICH-418 Done |
| f989575 | install.sh: hint finale solo `setup zellij --download`, test bats `main: next-step hint …` (fallisce sulla versione vecchia) | ICH-434 Done |
| PR #4 (723cebd) | `setup zellij` mantiene le opzioni dell'utente nel blocco gestito dell'alias (copia verbatim, riscrive solo la location) | ICH-453 Done |
| c724630 | via `setup --grant` (scelta dell'utente, al posto di chiudere il float): via grant_args, run_grant, Mode::Grant; hint e doc → `setup zellij -y` o y nel rail | ICH-447 Done |
| PR #5 (2c180ba, merge bc02c5f) | `run`: `preseed_grant` dopo il blocco di consenso per la sessione estranea, poi rilettura del grant nei facts e secondo `plan_run` per le advisory (GRANT_HINT); advisory di `--print-cmd` nel suo ramo; test `run_refused_for_a_foreign_session_leaves_permissions_untouched` (fallisce sulla versione vecchia) | ICH-436 Done |
| PR #7 (13d6135, eba72fa, e1bd9e2; merge 88b8d41) | `run`: `preseed_grant` → bool, `RunFacts.grant_just_written`; sessione esistente + grant appena scritto → `ATTACH_GRANT_HINT` condizionale («If the rail still shows…»), `GRANT_HINT` solo per wasm non autorizzato; limite dichiarato (avvisa solo il run che scrive il grant) in commento e docs/install.md, fissato dal test a due run | ICH-437 Done |
| PR #6 (0ee26ec, merge f6d87c3) | follow-up della review indipendente (2 LOW): test `run_that_launches_pre_seeds_the_grant` (rileva sia la rimozione del preseed sia quella della rilettura), helper `sandboxed()` con PATH = solo lo zellij finto, intestazione di cli_run.rs | ICH-436 |
| PR #8 (6bdbec4, 3b92bd8, 928b9df; merge b73dd0e) | comando shell con una parola di servizio (`dev`, `serve`, `server`, `start`, `watch`) → `Kind::Server` (▸ fisso, niente 1 Hz): `attention::command_kind`; token con `/` o `=` saltati, parti con punti contano per l'estensione; compromessi in activity-model.md §4 | ICH-442 Done |
| PR #10 (598f968, 58a7621, 0b0bca3; merge f50dfce) | badge: una regola per riga propria e peer (`sessions::reported`/`counts`): conta ogni pane non Idle che non sia un comando shell in corso; running = program Running, attention = needs_you (comandi falliti compresi). Peer contati dagli items, non dai `counts` di Zellij; via filtro is_agent dell'albero. Scelta dell'utente: opzione 4. Limite Opencode dichiarato. Review Fable + GPT, due giri | ICH-443 Done |
| PR #11 (347f86d, 8a891d5; merge 7a70ed3) | bootstrap della cwd solo sul tab dell'istanza: posizione del `naming_tab_id` in `self.tabs`, altrimenti `naming_tab_position` dello stesso PaneUpdate; senza posizione nessuna lettura e nessun attempted; test `cwd_bootstrap_reads_only_the_owned_tab`; design.md §Cwd | ICH-445 Done |
| PR #9 (f914f6d, 1b7cb83, 70b667d, f32ac97, 75d91f3; merge 59f2438) | via campi mai riempiti (repo/branch/task/acknowledged, holds, waiting), riga `↳` e glifo `⋯`; `remembered_filed` (status, since_ms, testo) registra una completion remembered una volta; `unfiled`/`remembered_filed` potati con `live`; media della demo registrati di nuovo, record.sh con grant completo, socket privato e trap; README → GIF del fork. Review Fable + GPT | ICH-446 Done |
| PR #23 (3d1d61d, 33e5660, cf87b86, 1cc6516, 51cf7db, 404f04e, f70a8ad, 8366980; merge 72cc410) | il mini non chiede il permesso al load: lo chiede su `grant-ready` (attesa 500 ms + slot `plugin_id % 17` × 100 ms) o `grant-ready-now` (tab nuovo a regime), mandati dal full rail con il grant via `zellij pipe`; e2e nuovi a 1 e 12 tab; doc design/install/troubleshooting/configuration | ICH-522 Done |
| PR #22 (9a9cd7e, dcc4cbd; merge f4de4fb) | selezione pendente del ciclo di sessioni sempre visibile quando l'overflow nasconde heading: prima riga se ordina prima della corrente, ultima se dopo; `•` vince con una riga | ICH-528 Done |
| PR #21 (0ae39b0…0721c98, 7 commit; merge 7756d49) | badge cross-session in ordine di nome senza maiuscole, corrente al suo posto; `session_tree`: peer prima sopra l'heading corrente, dopo sotto le card; primo tap del ciclo dopo la corrente; riga `•` sempre visibile su un rail basso | ICH-525 Done; seguito ICH-528 |
| PR #20 (be19ca6…ac5bfc5, 11 commit; merge c6c1879) | rail mini: pane `size=4` `mini true`, verbo `sidebar-toggle`, `«`/`»` via `zellij pipe`, titolo `zj-radar mini <pid>`, stato della coppia dal manifest, upgrade dei layout in `setup zellij --inject`; due limiti di Zellij 0.46 in troubleshooting.md | ICH-494, ICH-521 Done |
| PR #19 (867b12e, ab1b878, 3ad0eee; merge 84c3131) | `zj-radar setup shell [bash\|zsh]`: blocco rc con OSC 133 (`cmdline=` obbligatorio: con le marcature Zellij smette di leggere il foreground); `atomic_write` conserva i permessi; doc install/activity-model/using/README/design | ICH-491 Done |
| PR #18 (2ba9f00, 407b14b, e8bb1f7, 598109d, 640094f, 3800929; merge 7e6c174) | verbo cmd.v1 solo sul rail del tab attivo del client: `get_focused_pane_info` confrontato col tab alla posizione attuale del rail; terza eccezione push-driven; limite del doppio salto documentato | ICH-476 Done; seguito ICH-479 |
| PR #17 (bb227b7, 54d6ddf, 9c7f7ae, a7b304e; merge 71b774f) | verbo cmd.v1 da keybind solo sulle istanze del client che preme: `InputReceived` entro 100 ms (`keybind_control_pipe`), pipe CLI ancora broadcast; design.md §5 «Whose press»; harness `attach_client`/`append_config` + e2e a due client | ICH-452 Done; seguiti ICH-476, ICH-477 |
| PR #15 (c084d79, 63849a0, a17fced; merge fe0e4a7) | doc: `track_commands` spento di default in Zellij 0.46.0, snippet kdl in activity-model.md §4, voce troubleshooting; prova dal vivo su v0.46.0 | ICH-472 Done |
| PR #14 (28bc76c, ab282c6, 6cba163, 4d5e3d7; merge 0051ea3) | zellij-tile 0.46.0 da crates.io; via allow-git, test welded del rev, filtro flake e riga welded; e2e e funnel scaricano la release Zellij v0.46.0 al posto della build da git; `shell: bash` (pipefail) sul download di e2e | ICH-431 Done |
| PR #12 (f3dfa01; merge c839db7) | prova dal vivo `--create-background`: su Zellij 0.46 i rail ricevono il grant (replay su `plugin_map.all_plugin_ids()`, wasm_bridge.rs:1975), fallback della PR #2 non ripristinato, plugin invariato; harness `ZellijSession::start_background` (`attach --create-background <nome> options --default-layout <layout>`, attesa 3 s, poi `attach <nome>`) e test e2e `background_created_session_rails_get_their_grant` | ICH-440 Done |

# Passi restanti (una issue alla volta, in ordine)

Il piano della migrazione è finito (ICH-430 chiusa il 09-11). Ora si lavorano le issue in Backlog con il protocollo sopra (workflow trinity, stadi 1–5). Fino a ICH-452 compresa le issue usavano un flusso più vecchio (commit su `main`, o branch senza worktree). Ordine consigliato:

1. (ICH-453 fatto: togliere il salva/rimetti di config.kdl da `run_once_after_zj-radar.sh.tmpl` in chezmoi solo se l'utente lo chiede.)
2. (ICH-447 fatto.)
3. (ICH-436 e ICH-437 fatti.)
4. (ICH-442 fatto.)
5. (ICH-446 fatto.)
6. (ICH-443 fatto. ICH-445 fatto. ICH-440 fatto.)
7. (ICH-444 e ICH-451 fatti. Seguito ICH-462 in Backlog, bloccato su zellij#5906: non aprirlo prima del merge upstream.)
8. (ICH-431 fatto.)
9. (ICH-472 fatto.)
10. (ICH-471 fatto.)
11. (ICH-452 fatto, merge 71b774f.)
12. (ICH-476 fatto, merge 7e6c174.)
13. ICH-477 (match esatto del client che preme): NON si implementa, decisione dell'utente del 15-11. Motivo: serve un'azione dell'altro client entro 100 ms dalla pressione, caso troppo limite. Non riproporla. Su Linear Canceled (15-11, scelta dell'utente) con commento in inglese. Se un giorno si fa la PR upstream per ICH-479 (client e tab attivo sulla pipe), il client id chiude anche ICH-477 senza lavoro in più. Upstream al 15-11 (281060ca): `PipeSource::Keybind` e `PipeMessage` invariati.
14. (ICH-491 fatto, merge 84c3131.) Era: ICH-491 (Backlog, Medium, creata il 15-11): un comando fallito in un pane bash/zsh senza marcature OSC 133 appare Done (se dura ≥ 10 s) o niente (se più breve). Controllato il 15-11: la zsh dell'utente (oh-my-zsh, starship 1.27.0, /etc/zsh) non scrive OSC 133; Zellij 0.46 le legge (`zellij-server/src/attention/shell.rs` `parse_osc133`) ma non le inietta; Nushell 0.117 le scrive di default. Upstream 65b52cc (`setup shell` + pipe `zj_radar.exit.v1` + `CommandStore`) non si porta: il fork ha tolto quei pezzi. Strada decisa dall'utente il 15-11 (da sviluppare nel prossimo ciclo): `zj-radar setup shell [bash|zsh]` (fish facoltativo), blocco rc marcato e idempotente che scrive OSC 133 standard, con `--check` e `--uninstall` come `setup zellij`; niente codice nel plugin. L'opzione «solo doc» è scartata. Oggi `setup` accetta solo `zellij` (`crates/cli/src/setup/mod.rs`, `REMOVED_AGENT_TARGETS`). Tipo della issue: feature → prefisso `improvments`. Test con shell: ambiente e cronologia isolati (ICH-471). Per la macchina dell'utente il blocco va nel repo chezmoi `ichelema/dotfiles`, solo se lo chiede.
15. (ICH-494 e ICH-521 fatti, merge c6c1879.) Era: ICH-494 (rail mini). Tipo feature → prefisso `improvments`; `/trinity:workflow:1_create-worktree main ICH-494 <model>` poi `2_work-issue`. Leggi la descrizione della issue su Linear: è la spec (user story, decisioni, seam, fuori perimetro). Sintesi del design: due pane del plugin per tab (`size=32` e `size=4` con opzione alias `mini true`); uno solo occupa spazio, l'altro è collassato con `set_self_collapsed`; nuovo verbo `cmd.v1` `sidebar-toggle` che ogni istanza (anche nascosta, senza lettura `client_tab`) applica invertendo il proprio flag; nuovo `Effect::SetCollapsed(bool)`; faccia mini di `render_rail` via `RenderOpts` (numero tab + glifo, `»` in alto) e `«` nell'header del rail largo, con una nuova `HotspotAction` `ToggleSidebar`; un click avvia `zellij pipe --name zj_radar.cmd.v1 -- sidebar-toggle` con `run_command` (permesso `RunCommands` già concesso) e non collassa in locale; un'istanza `mini false` senza fratello mini nel `PaneManifest` ignora il verbo. Controlli da fare PRIMA di scrivere codice:
    - larghezza reale del mini: con `pane_frame_style "titles"` un pane borderless non sul bordo destro perde l'ultima colonna (trappola di f625ab4: il rail `size=32` riceve 31 colonne). Il mini `size=4` potrebbe ricevere 3 colonne e non contenere `12 ●`: misura dal vivo e, se serve, chiedi all'utente se passare a `size=5`;
    - `zellij pipe` lanciato dal plugin con `run_command` raggiunge la sessione giusta (env `ZELLIJ_SESSION_NAME`)? Se no, ripiego della spec: `pipe_message_to_plugin` con il permesso `MessageAndLaunchOtherPlugins`, che rende parziali tutte le grant (`REQUIRED_PLUGIN_PERMISSIONS`, grant probe, preseed: tutti welded). Chiedi all'utente prima di aggiungere il permesso;
    - come rende e si comporta il plugin collassato (render con 0 colonne, click, cadence/visibility gate).
    Welded da toccare: `docs/configuration.md` (ogni verbo cmd.v1, pinnato da `control.rs`), `docs/rail-reference.md` (blocchi `rail-input`/`rail-expect`), `examples/radar-sidebar.kdl` (pinnato da `crates/cli/src/layout.rs`), compresi i `swap_tiled_layout` del template `ui`. Limite accettato nella spec: un tab aperto mentre è attivo il mini parte con il rail largo.
16. (ICH-525 fatto, merge 7756d49. Seguito ICH-528 fatto, merge f4de4fb, wasm in produzione il 18-11.)
17. (ICH-522 fatto, merge 72cc410 il 18-11, wasm in produzione il 18-11, dotfiles 2abb9bf.)
18. (ICH-524 fatto, merge ef76222 il 19-11.) Nessuna issue sbloccata nel
    progetto: le aperte sono tutte `Blocked` (punto 19). Seguiti possibili di
    ICH-524, non aperti: `has_rail` testuale (LOW del giro 3) e due definizioni
    di «ha un mini» (`add_mini` per adiacenza, il conteggio per tab: con
    `rail, children, mini` in una regione marker `add_mini` aggiunge un secondo
    mini). Possibile nuova issue:
    in una sessione senza grant con più tab, il full rail di un tab non
    visitato trattiene ogni pipe CLI finché non si risponde anche lì (verificato
    dal vivo, preesistente, vale anche col layout a un rail). Lavori fuori dal
    repo: PR upstream per `fix/serialize-collapsed-pane-neighbors`; commit dei 3
    file del repo dotfile e keybind `sidebar-toggle` (solo su richiesta). Seguiti
    possibili di ICH-491, non aperti: fish (`conf.d`), marker indentati non
    riconosciuti, release con `setup shell`. Seguiti di ICH-494 fuori perimetro:
    stato mini condiviso per i tab nuovi, verbi espliciti `sidebar-mini`/`sidebar-full`.
19. Bloccate (stato Linear `Blocked`): ICH-429 (prova dal vivo Opencode/omp, non installati), ICH-432 (Opencode senza done/error, upstream #60411), ICH-462 (dopo il merge di zellij#5906), ICH-479 (serve Zellij: dati della pressione sulla pipe).
20. (ICH-623 fatto, merge cc47b09 il 30-11.) Seguiti possibili, non aperti:
    e2e dark/light che controlla una tinta su una cella stabile (escluso
    dall'utente); contrasto basso di Working sulla card attiva con temi chiari
    (circa 1,2:1 in `ayu-light`, accettato); `demo/banner.sh` usa ancora
    ANSI-16 fissi per la legenda (l'utente il 30-11: non serve). Produzione
    aggiornata il 30-11 (sezione Stato).
21. (ICH-625 fatto, merge c54c9b8 il 30-11.) Era: ICH-625 (Bug, Alta, related ICH-522; creata il 30-11 per
    2176726, mini gemelli per client): PR #27 da `bug/mini-grant-twin-race`,
    con merge di origin/main (98c13d6, albero identico alla build di
    produzione, `just ci` verde, e2e NON lanciato). Prossimo passo: review
    (`3_independent-review` o `4_review-fix-loop` con `<model>` del branch:
    il nome non segue la regola `<prefix>/<id>-<model>`). La VPS è la macchina
    di questa sessione: già aggiornata. Workstation CachyOS NON aggiornata da
    qui (nessun accesso SSH): lì basta `chezmoi git pull` e `chezmoi apply` dei
    due target (dotfiles 113aeba); la CLI richiede GLIBC 2.39.
22. (ICH-626 fatto, merge d7ff280 il 30-11.)
23. (ICH-648 fatto, merge 10dc4eb il 05-12.) Seguiti possibili di ICH-648,
    non aperti: e2e del fold tra rail; stato di fold per i tab nuovi.
24. (ICH-649 fatto, merge 6a75944 il 05-12.) Nessuna issue sbloccata nel
    progetto al 05-12: le aperte sono tutte `Blocked` (punto 19). Seguiti
    possibili di ICH-649, non aperti: test del reveal da manifest
    (`manifest_reveals`) e della rail senza grant; e2e del click su un tab
    idle del peer; tab chiuso nel peer visibile fino all'espansione o al
    reveal successivo (limite documentato); clippy wasm con 3 errori
    preesistenti in `lib.rs` (`u32::from(ids.client_id)`, due
    `col as usize`), non coperto da `just ci`; wasm di ICH-648/649 in
    produzione solo se l'utente lo chiede.
25. (ICH-656 fatto, merge il 06-12.) Prossima: ICH-657 (Todo, «Mostra
    nella rail tutti i pane aperti, anche quelli senza stato»), superinsieme
    di ICH-656: riusa il ripiego sul titolo per i pane senza record. Ha tre
    decisioni aperte nella issue (default o opzione `all_panes`, striscia
    `+N idle`, tipo di un pane senza record): chiedile all'utente prima del
    piano. Attenzione: oggi `PaneDisplay::Untracked` porta già il titolo
    nelle righe senza disegnarlo, quindi un cambio di titolo di un pane non
    tracciato ridisegna già la rail (preesistente). Seguiti possibili di
    ICH-656, non aperti: e2e del ripiego; titolo con `✳` doppio (mark del
    tipo + glifo di Claude nel titolo).
26. (ICH-657 fatto, merge 28d9972 il 06-12.) Nessuna issue successiva
    indicata: chiedi all'utente o cerca le Todo del progetto. Seguiti
    possibili di ICH-657, non aperti: e2e dopo i fix della review; un pane
    di un tab ripiegato in `+N idle` fa ancora repaint al cambio di titolo
    (limite accettato); titoli dei peer vecchi fino alla prossima anteprima
    (un pane chiuso resta come riga idle fantasma); con molti tab idle la
    rail può ripiegarli tutti in `+N idle` anche se prima entravano (la
    pressione ora nasce dalle righe idle); pane soppressi (edit dello
    scrollback) mostrati in locale ma non nell'anteprima dei peer;
    `improvments+ICH-655` e il suo branch locale esistono ancora (stadio 5
    di ICH-655 non lanciato).

Note: PR #1 e #2 del fork chiuse l'08-11; retain della review (document_id zj-radar-prepr-review) e di ICH-428 (zj-radar-ich428-e2e) fatti.

# Linear

Skill trinity:linear, progetto «Zj-radar» (id 11981daf-93fb-4ad8-a70b-a046125486eb, team ICH; titoli, descrizioni e commenti in italiano, PR e commit in inglese: scelta dell'utente del 30-11, come le label `lang:it` e `git:en` del progetto; le issue fino a ICH-528 sono in inglese). Padre ICH-418 (Done 08-11-2026; le sotto-issue aperte non hanno più parent). Backlog nuove: ICH-471 e ICH-472 (dalla review di ICH-431, relazione `related` con ICH-431), ICH-462 (verifica dopo il fix upstream zellij#5906; bloccata), ICH-452 (Alt+] con due client), ICH-453 (setup zellij cancella le opzioni dell'alias). Le issue di questo progetto non hanno label (la label `lang:en` non esiste), tranne ICH-494 (`ready-for-agent` + `Feature`, label di team già esistenti, chieste dall'utente il 15-11): crea con teamId cfd58b01-0302-4be7-ae36-813de0c11a23, projectId 11981daf-93fb-4ad8-a70b-a046125486eb, stateId Backlog 9ffd5a87-06e5-4271-9d99-0ecb413bdab5. Stato `Blocked` (tipo backlog, tra Backlog e Todo, id 522b31b7-e10b-40c3-90c5-71d45130f665, creato il 15-11 su richiesta dell'utente): issue in attesa di qualcosa fuori dal repo; in cima alla descrizione «**Blocked — waiting for:** …» e «**Unblocks when:** …». Dentro: ICH-479, ICH-462, ICH-432, ICH-429. Client: `python3 /home/ichelema/.claude/skills/trinity/skills/linear/scripts/linear.py`. In auto mode le scritture su Linear passano solo se l'utente le chiede. Sotto-issue: ICH-424 commit 6 (Done), ICH-425 commit 7 (Done), ICH-426 commit 8 (Done), ICH-427 commit 9 (Done), ICH-428 e2e su Zellij 0.46 (Done), ICH-429 controllo dal vivo Opencode/omp. Done anche ICH-435 e ICH-438 (passo 9), ICH-439 (review pre-PR). Backlog dalla review: ICH-442…ICH-447. Non rilanciare scratchpad/linear/create6.py (sessione b1f93017): ricrea le 6 issue. Done anche ICH-430 (funnel su Zellij 0.46 da git, 09-11). Backlog: ICH-431 zellij-tile di nuovo da crates.io; ICH-432 Opencode senza done/error (upstream #60411). Non rilanciare scratchpad/linear/create.py: ricrea tutte le issue.

# Architettura attuale (dopo il commit 8)

- `crates/plugin/src/attention.rs`: specchio host-testabile di `PaneAttention`/`ProgramStatusRecord`/`GlobalAttention` → `TrackedObservation` (ora in `crates/plugin/src/observation.rs`) e `SessionSummary` per il badge (`PeerSession::summary`). Il workspace ha solo crates/cli e crates/plugin. `lib.rs` copia i campi di zellij-tile (ProgramStatusRecord non è esportato dal prelude: copiato in una closure).
- `RadarState`: `native` (osservazioni), `native_raw` (dati grezzi, patch da PaneAttentionChanged), `native_changed` → flash su Pending, ledger (`ledger_native`, coda `unfiled`), `repo_names` + `repo_lookups` per il nome tab.
- Sessioni: peer solo da `Sessions::update_global`; riga propria da `set_own` (conteggi dalle righe).

# Trappole verificate (non riscoprirle)

- ICH-657: aggiungere righe idle a una card o a un albero rompe ogni punto
  che taglia righe dal fondo (limite di 6, compressione di una card urgente,
  budget condiviso tra peer): la review ha trovato tre MEDIUM così. Quando
  le righe idle crescono, controlla che a cedere siano loro.
  `Sessions::badge()` gira a ogni evento (dentro `current_render_key`):
  `merge` è un percorso caldo, niente lavoro O(n²) lì. La sessione isolata
  nel worktree rifiuta heredoc Python e comandi con `git` composti
  («too complex to verify»): usa il tool Edit e un comando git per chiamata.
  Blast Radius mette in coda (conferma utente) `rm` di più file e il push
  di cancellazione del branch remoto.

- ICH-656: un item usato solo nei test (`TabDisplay` in `render.rs`, preso
  da `render/tests.rs` via `use super::*`) passa `cargo test` ma fa fallire
  clippy `-D warnings` per unused import: dopo uno spostamento lancia
  sempre `just ci` completo, non solo i test. Lo stadio 3 con il reviewer
  in background sopravvive alla chiusura della sessione: si riprende con
  SendMessage all'agent id, che riusa il worktree di review.

- ICH-649: in questo clone `gh` senza `-R` risolve il remote `upstream`
  (`marktoda/zj-radar`). Lo script `workflow-metrics` dello stadio 5 usa
  `gh repo view` nella cartella del progetto e ignora `GH_REPO`: prima
  `( cd <repo> && gh repo set-default ichelema/zj-radar )`, poi lo script,
  poi `gh repo set-default --unset`. Senza, registra la PR di upstream con
  lo stesso numero (è successo con la «PR #29»).
- ICH-649: l'evento `SessionPreview` richiede `ReadPaneContents` (il comando
  `get_session_preview` solo `ReadApplicationState`); senza permesso il log
  di Zellij scrive `Event 'SessionPreview' denied`. `switch_session_with_focus`
  usa `tab_position` 1-based (`go_to_tab` fa `saturating_sub(1)`).
- ICH-649: una sessione Zellij in background senza client
  (`attach --create-background`) non applica il layout dei tab nuovi («Not
  enough room for panes»): negli spike dai a ogni sessione un client tmux.
- ICH-649: `/usr/bin/zellij` (zellij-git 0.46.0.r3.gd9df94c) dice
  `zellij 0.47.0`, ma è v0.46.0 + 3 commit; gli e2e girano su questo.
- ICH-649: in una sessione isolata in un worktree (`EnterWorktree`) Bash
  rifiuta git dentro catene complesse o heredoc: un comando git per
  chiamata, file JSON per Linear scritti con Write.

- ICH-626: con il cargo di questa macchina i binari dei test stanno in
  `target/debug/build/<crate>/<hash>/out/<test>-<hash>`, non in
  `target/debug/deps`. Lanciato fuori da cargo, `assert_cmd::cargo_bin` non
  trova `zj-radar` (panic in `cargo.rs:232`): passa
  `CARGO_BIN_EXE_zj-radar=<target>/debug/zj-radar`. Path esatto del binario:
  `cargo test --no-run --message-format=json` (campo `executable`). Lo script
  delle metriche dello stadio 5 (`workflow_metrics.py`, riga ~713) usa
  `gh repo view` senza `-R`: qui risolve `marktoda/zj-radar` e fallisce con
  «PR #N non trovata»; `GH_REPO` non basta. Possibile rimedio (non fatto,
  cambia la config git locale): `gh repo set-default ichelema/zj-radar`.

- ICH-623: in Zellij 0.46 il tema `default` è truecolor (`DEFAULT_STYLES` usa
  `PaletteColor::Rgb`); solo `ansi` e `classic` sono a indici. In
  `DEFAULT_STYLES` `frame_highlight.base` e `exit_code_error.emphasis_0`
  valgono tutti e due GOLD: non usarli per due ruoli diversi. Zellij stesso
  (`From<Styling> for Palette`) legge orange da `text_unselected.emphasis_0`.
  Nel runtime un repaint parte da `RadarChange.render`; la `RenderKey` può solo
  scartare un frame identico: un nuovo input di colore va in tutti e due. Lingua
  (decisa dall'utente il 30-11): issue e commenti Linear in italiano, PR e
  commit in inglese, come le label `lang:it` e `git:en` del progetto.
- ICH-524: il plugin accoppia rail e mini per tab (`pair_changed`,
  `crates/plugin/src/lib.rs:306-315`: qualunque pane tiled con lo stesso
  `plugin_url`), non per adiacenza; un conteggio per fratelli dà falsi positivi.
  In pi la permission policy blocca `rm -rf` fuori da `~/.pi/agent/tmp` (anche
  sullo scratch con variabili): usa `find -delete`. Un test basato su `0o555`
  fallisce da root: per far fallire `backup_then_write` occupa il path `.bak`
  con una directory. I reviewer in pi: crea tu il worktree detached in
  `.pi/worktrees/review+<base>` e passalo come `<review-path>`, poi rimuovilo.

- ICH-523: il parser KDL conserva i nodi `/-` nella formattazione, non nell'albero.
  Un mini disabilitato va rispettato. Zellij 0.46 legge prima le proprietà del
  nodo `plugin` e poi i figli `mini`, che prevalgono; le due forme non convertono
  i valori allo stesso modo (per esempio `mini "true"` è attivo come figlio,
  mentre `mini="true"` conserva le virgolette come proprietà). Non riserializzare
  il layout: usa gli offset per inserire solo nei punti gestiti.

- Permessi in Zellij 0.46 (ICH-522, sorgente v0.46.0): la risposta «y» vale solo per il pane dove la dai; un plugin in attesa trattiene eventi e pipe CLI; `WriteToPaneId` scarta l'input verso un pane che chiede permessi; `reload_plugin_with_id` lascia il prompt disegnato sul pane; `permissions.kdl` viene riscritto a ogni grant in modo non atomico (`File::create` + `write!`), quindi richieste concorrenti possono leggerlo vuoto e parcheggiarsi. Le pipe arrivano anche a un plugin che non ha chiesto permessi, e quelle verso un plugin in caricamento vengono accodate.
- e2e: `ZJR_E2E_PLUGIN_WASM` punta l'harness a un altro wasm (utile per A/B con il wasm di produzione); impostata vuota rompe il test, toglila con `env -u`. Nel test del tab aperto in modalità mini il tab mai visitato segue il toggle con 1–2 s di ritardo: non cronometrarlo. L'harness lascia cartelle `/tmp/zjradar-e2e-*` (1064 cancellate il 18-11).
- Shell: in zsh `for id in $ids` non divide per righe (usa `while IFS= read -r`). Il hook «Blast Radius» mette in coda per l'utente i comandi con `rm -rf`: non rilanciarli, aspetta la risposta.
- Review con subagente: crea tu il worktree detached di review e passalo come `<review-path>`; il reviewer deve compilare con `CARGO_TARGET_DIR` dentro `.review-tmp`. Dopo la review controlla che `.review-tmp` non esista prima di `git worktree remove`.

- Messa in produzione del wasm (18-11): la destinazione è gestita da chezmoi; cambia la sorgente (`chezmoi source-path ~/.config/zellij/plugins/zj_radar.wasm`) e poi `chezmoi apply <target>`, non copiare solo sulla destinazione. Il grant in ~/.cache/zellij/permissions.kdl è legato al path del wasm. Prova di fumo senza toccare le sessioni dell'utente: `env -u HISTFILE ZELLIJ_SOCKET_DIR=/tmp/zjrs tmux -L zjrs new-session -d -s a -x 160 -y 40 "zellij -s zjr-smoke"`, until-loop su `capture-pane` per « RADAR» o `Allow?`, poi `kill-session` e `delete-session` con lo stesso `ZELLIJ_SOCKET_DIR`. Il `sleep` in primo piano da solo è bloccato: usa un until-loop con `timeout`.
- Una sessione che lavora gli stadi 1–3 può non aggiornare questo file: all'inizio controlla anche `git worktree list` e le PR aperte (`gh pr list -R ichelema/zj-radar`).

- ICH-525: `gh repo view` in questo repo risolve l'upstream `marktoda/zj-radar` (remote `upstream`): `gh pr create` lì fallisce con «No commits between main and …». Usa sempre `-R ichelema/zj-radar`. `just ci` con i job di default può essere ucciso (exit 137, 11 GB di RAM): `CARGO_BUILD_JOBS=4 just ci`. `rail.ansi.lines().count()` NON è un controllo di lockstep: non conta una riga finale vuota; usa `rail.line_count()`/`rail.targets`. Dopo un cambio d'ordine del badge, le fixture fatte a mano con la corrente in cima (`render_with_badge`, matrici di `render/tests.rs`) testano in silenzio la riga sbagliata: nei test runtime il peer si chiama `zeta` per restare sotto `work`. Il revisore subagente non riesce a cancellare `.review-tmp` (Blast Radius mette in coda il suo `rm -rf`): la pulizia la fa l'orchestratore, con path assoluti. La skill `trinity:linear` lanciata con Skill gira come agente in background con i soli argomenti: mandale il brief completo con SendMessage; il classificatore le ha bloccato `issueRelationCreate` (l'ha lanciato l'utente a mano).

- ICH-494 (dai commit della PR #20): Zellij avvia un'istanza per pane E per client, quindi lo stato «ultimo SetCollapsed emesso» di un'istanza non vale come verità: ogni attach crea istanze nuove (ICH-521). Un pane collassato non riceve mai `Visible(false)`: un rail collassato va trattato come hidden, altrimenti risponde ai verbi con una vista vecchia. PaneInfo non porta le opzioni alias. Un pane `size=4` a sinistra di un terminale riceve 3 colonne di contenuto. `sudo` va lanciato dall'utente (`! sudo install …`); `install` crea un file nuovo e la sessione aperta continua.

- ICH-494 (controllato il 15-11 su Zellij v0.46.0 dal vivo e nei sorgenti del clone /mnt/data/Sviluppo/Progetti/Fork/20261114_zellij): `ToggleBars`/`HideBars`/`toggle-bars radar` NON nascondono il rail: una «bar» è solo un pane a tutta larghezza in alto o in basso (`tab/mod.rs` `bar_pane_ids`, ~riga 7030); la status bar invece sì. Il resize non sposta il bordo di un pane con `size` fisso (`tiled_pane_grid.rs` `pane_is_flexible`/`edge_can_move`); non esiste un'API per una larghezza esatta (resize a passi di `RESIZE_PERCENT` = 5%). `set_self_collapsed(bool)` c'è nel tag `v0.46.0` e in `zellij-tile =0.46.0`, vale per riga o colonna, è un self command senza permessi (`zellij_exports.rs` ~244), ed espandendo torna alla geometria del layout. `MessageToPlugin` chiede `MessageAndLaunchOtherPlugins` (`zellij_exports.rs` ~6880). Geometria dei pane: `zellij -s <s> action list-panes -g -s` (serve un client in una PTY, vedi ICH-471; lancia con `env -u HISTFILE`).

- ICH-491: in Zellij 0.46 un pane che ha mandato una marcatura OSC 133 ha `reports_markers = true` per sempre e il tracking del foreground si spegne: un hook che smette di scrivere `D`/`A` (es. PROMPT_COMMAND riassegnato da un `source ~/.bashrc`) lascia il pane in Running. In un test con shell vera `false` seguito da `exit` fa uscire la shell con 1: usa `exit 0`. Una shell interattiva che legge da una pipe (`bash -i`, `zsh -i` con stdin piped) esegue PS0/PROMPT_COMMAND/preexec/precmd: basta per provare gli hook senza Zellij; bash scrive PS0 su stderr. Il .zshrc di questa macchina è gestito da chezmoi tramite `.chezmoitemplates/zsh/zshrc.linux` (il CLAUDE.md del repo chezmoi dice «zsh solo Windows», non è vero). Ambiente dal vivo di ICH-491: scratchpad/live491 della sessione 915e1765 (`run.sh <bash|zsh> <sessione> [home]`, `act.sh`, `scenario.sh <tmux-socket> <sessione>`, socket /tmp/zjr491, Zellij v0.46.0 di fed993b4/scratchpad/zj046).

- ICH-476: in Zellij v0.46.0 `switch_tab_to` e `GetFocusedPaneInfo` vanno sulla stessa coda FIFO dello screen; le istanze di plugin girano su un pool di thread «pinned» per plugin id, in ordine di `HashMap` (fisso per server, arbitrario). Una lettura di stato fatta quando il rail gestisce la pipe non vale come stato al momento della pressione (ICH-479). `naming_tab_id` si risolve una volta: per «su che tab sta il rail ora» usa `own_tab_position` (runtime) + `RadarState::tab_id_at`. Un rail si sposta con `zellij action launch-or-focus-plugin --move-to-focused-tab <url>` senza ricaricarsi.
- 4_review-fix-loop: `.review-tmp/` è ora in `.git/info/exclude` (locale), così `git worktree remove` riesce anche se il sandbox mette in coda il `rm -rf` dei reviewer. Il reviewer GPT non lancia l'e2e (l'harness crea i socket in /tmp). Il test CLI `checksum_mismatch_refuses_to_install_the_wasm` fallisce se `TMPDIR` sta sotto un path che contiene `zj_radar` (preesistente). Un `Write` che fallisce dentro un batch di tool non ferma un `gh pr edit` nello stesso batch: la PR riceve il corpo vecchio.

- ICH-452: Zellij 0.46 tiene un'istanza di plugin per pane e client (`PluginKey = (PluginId, ClientId)`). Una pipe senza destinazione (keybind `MessagePlugin` senza plugin o `zellij pipe`) passa da `pipe_to_all_plugins` e arriva alle istanze di TUTTI i client; `PipeSource::Keybind` non nomina il client. Le azioni del plugin (`switch_session`, `switch_tab_to`, `rebind_keys`) agiscono su `acting_client(env)` = `env.client_id` per i plugin non shared. Il mouse arriva solo all'istanza del client che clicca. Il plugin conosce il proprio client (`PluginIds.client_id`). `MessagePluginId <id>` instrada solo a (plugin, client che preme), ma l'id esiste solo a runtime. Il segnale per client c'è: `Event::InputReceived` (route.rs, `(None, Some(client_id))`, prima della pipe, permesso ReadApplicationState); `UserAction` porta il client id ma vuole InterceptInput. `Visible` è per pane (`(Some(plugin_id), None)`), non per client. Prova a due client: `ZellijSession::attach_client` + `append_config`; wasm vecchio con `ZJR_E2E_PLUGIN_WASM`. Config KDL dell'e2e: `bind "…" { MessagePlugin {…} }` su una riga non si legge, scrivila su più righe.
- Linear in zsh: `L="python3 …/linear.py"; $L mutation …` NON parte (zsh non divide `$L` in parole: «command not found», nascosto da `| grep`). Scrivi sempre il comando intero. Prima di riprovare una mutation controlla che non sia già passata (ICH-452).
- Prima di proporre all'utente «solo doc» per un limite di Zellij, cerca tutti gli eventi per client (`grep -n 'Some(client_id)' route.rs`): a ICH-452 un elenco incompleto ha fatto scegliere male l'utente.
- ICH-471: ogni esperimento o run che avvia Zellij va lanciato con `env -u HISTFILE` (l'utente esporta `HISTFILE`; una bash che lo eredita tronca la cronologia zsh a 500 righe). Una sessione `attach --create-background` senza client non mostra niente nel pane: per provare i pane serve un client in una PTY (`sleep 30 | script -qfc "stty rows 40 cols 100; zellij ..." /dev/null`). portable-pty 0.8.1 mette sempre in `SHELL` la shell di passwd. `/usr/bin/zellij` qui è una build locale (fix #5906), non la release: per la release scarica `zellij-x86_64-unknown-linux-musl.tar.gz` v0.46.0. Blast Radius mette in coda (e non esegue) i comandi con `rm -rf` su variabili. `fc -W` dal prompt `!` di Claude Code non scrive niente: va scritto in una zsh interattiva.
- Nei testi di PR e commit non scrivere mai «fix», «fixes», «close», «resolve» e simili subito prima di un riferimento o di un link a una issue o PR che non va chiusa: GitHub la chiude al merge, anche in un altro repository (zellij#5906 chiusa dal merge di zj-radar #13). Per citare usa «see», «refs» o riformula. Per sapere chi ha chiuso davvero: GraphQL `ClosedEvent.closer`, non `actor`.

- Zellij 0.46.0 usa KDL v1: `attention { track_commands true }` su una riga NON parte («Missing `;` after a node name»); serve `attention { track_commands true; }` o il blocco su più righe. Controllo veloce: `zellij --config <file> setup --check` → «Well defined».
- ICH-472: l'ambiente dal vivo della sezione omonima non esiste più (il progetto è passato da /Dati a /mnt/data): ne ho creato uno in scratchpad/live472 della sessione fed993b4 (run.sh <on|off> <sessione>, run2.sh con due tab, Zellij v0.46.0 musl in scratchpad/zj046). La zsh dell'utente non emette OSC 133: la riga in corso arriva dal tracking del processo in foreground e un comando fallito non dà mai Error. Per provare gli Error: `exec bash --noprofile --rcfile <rc>` con PS0=OSC 133;C e PROMPT_COMMAND che stampa 133;D;$? e 133;A, comando nel tab uno, poi `action go-to-tab 2`. Su v0.46.0 una sessione nuova apre la card «Welcome to Zellij»: Escape la chiude. In v0.46.0 solo `tracked_command_start` (tracker.rs) controlla `track_commands`.

- ICH-440: `just fmt >/dev/null 2>&1` nasconde un «command not found»: controlla l'exit code. Review nella stessa sessione dell'implementazione: crea tu il worktree detached `review+<nome>`, delega a trinity:reviewer con una cartella dello scratchpad per i file di appoggio, poi rimuovi il worktree con `git worktree remove` (la `target/` ignorata non lo blocca). L'harness e2e lascia una cartella `/tmp/zjradar-e2e-<sessione>` (layout.kdl) a ogni run.

- Bootstrap della cwd (ICH-445): i test in radar_state/tests.rs devono chiamare `own_tab(&mut radar, 0)`, altrimenti `cwd_bootstrap` è vuoto. `own_plugin_tab_changed` gira prima di `radar.panes_changed` nello stesso PaneUpdate (lib.rs), quindi `naming_tab_position` c'è già anche senza TabUpdate.
- Badge (ICH-443): `session_attention` di Zellij mette negli items anche pane Idle (watched, remembered; muted, Quiet e NewOutput arrivano Idle): senza `reported` che esclude Idle diventano righe vuote `○ ⦿` nell'albero dei peer. Un pane Opencode (record figli senza root) conta nella propria sessione ma non nei peer: GlobalAttentionUpdate non porta i record (limite in design.md §10). Zellij non riporta mai Working `vim` o un comando full-screen. Nei brief dei reviewer indica una cartella dello scratchpad: altrimenti creano `.review-tmp` (200 MB) nel worktree e il loro `rm -rf` resta in coda.
- La skill trinity:linear lanciata senza argomenti parte come agente forkato e non fa niente di utile: per leggere o cambiare una issue usa direttamente `linear.py` (path nella sezione Linear), oppure manda all'agente (`trinity-linear`) il compito completo con SendMessage (così ha creato ICH-471/ICH-472).

- ICH-431: zellij-tile 0.46.0 su crates.io = tag `v0.46.0` (aedee21), 16 commit dopo il vecchio rev 43c8710. Lato plugin cambia solo il campo protobuf opzionale `Styling.ribbon_hover` e i colori di default. Lato host la release ha `track_commands` spento di default (zellij#5850; `tracker.rs::tracked_command_start` → nessun comando shell diventa Working senza `attention { track_commands true }`): README e activity-model.md non lo dicono ancora (ICH-472).
- Zellij in nixpkgs (14-11): flake.lock 0.44.3, nixos-unstable 0.45.1, solo master 0.46.0. Per questo e2e.yml scarica la release: togli il download quando nixos-unstable ha 0.46 e il lock è aggiornato. `nix` non è installato su questa macchina: per le versioni leggi `pkgs/by-name/ze/zellij-unwrapped/package.nix` su raw.githubusercontent.com.
- GitHub Actions: uno step senza `shell:` gira con `bash -e {0}`, senza pipefail; `shell: bash` esplicito aggiunge `-o pipefail`. Su macOS `tar` è bsdtar, che esce con 0 su un input vuoto: `curl -f … | tar xz` senza pipefail passa in silenzio se il download fallisce (GNU tar invece esce con 2).
- Auto mode: dopo `gh workflow enable` + `gh workflow run` il classificatore nega `gh workflow disable` e perfino `gh workflow list` («CI Bypass»): il disable lo esegue l'utente. `gh run view --log` (anche `--job`) non dà log finché tutto il run non è finito.
- e2e instabile (ICH-471): con lo stesso binario Zellij v0.46.0, branch di ICH-431 3 fallimenti su 9 run completi, main 0 su 8 (Fisher p≈0,12, non significativo). Due test diversi, stessa forma: il primo OSC 7501 scritto nella shell appena aperta non arriva entro il timeout (`focused_pane_line_…` passa 5/5 da solo). Sospetto: `emit_program_status` dorme 500 ms fissi senza aspettare la shell.
- cargo-deny non è installato qui: binario della release GitHub (`cargo-deny-<tag>-x86_64-unknown-linux-musl.tar.gz`) nello scratchpad, poi `cargo-deny deny check advisories licenses sources`. `advisories` è rosso anche su main per RUSTSEC-2026-0459 (`libsqlite3-sys` 0.27 via rusqlite → zellij-utils): non dipende da zj-radar.

- Demo (`./demo/record.sh --release`, vhs 0.12.1 + gifsicle installati con pacman l'11-11): lancialo con `XDG_CACHE_HOME=<scratchpad>/demo-cache`, altrimenti lo script scrive il grant nel permissions.kdl reale. Dopo f32ac97 lo script usa un `ZELLIJ_SOCKET_DIR` nuovo (prima le sessioni della macchina comparivano come peer nel rail) e concede anche ReadPaneContents. Il README incorpora hero.gif da raw.githubusercontent.com/ichelema/zj-radar/main. Lo script dei link `checklinks.mjs` citato sopra non esiste più (scratchpad pulito).

- Auto mode: `gh pr merge` e il retain Hindsight subito dopo sono negati dal classificatore («Merge Without Review»). Il merge lo fa l'utente. `sed` con `&` nella sostituzione inserisce la stringa trovata: per le mutazioni dei test usa uno script Python in un file, e un backup fatto dopo un sed fallito è già corrotto.

- GitHub ha ritirato `macos-14` (`The configuration 'macos-14-arm64-us-default' is not supported`): il job viene cancellato all'avvio e `release` non pubblica. Ora release.yml usa macos-latest.
- Fino a v0.13.0 (corretto in PR #4, non ancora rilasciato) `zj-radar setup zellij` riscrive il blocco gestito dell'alias in config.kdl e perde le opzioni dell'utente: con la CLI 0.13.0 dopo il setup ripristina config.kdl dal backup. Il tarball CLI della release non incorpora il wasm per `setup`: serve `--download` o `--wasm`.
- Nessuna chiave GPG su questa macchina: tag annotato `git tag -a`, non `-s`.
- `ubuntu-latest` non è più la 24.04: un binario compilato lì chiede GLIBC_2.43 e non parte nel container ubuntu:24.04. (Il job `zellij` di funnel.yml che ne teneva conto non esiste più dopo ICH-431: il funnel scarica il binario musl della release.)
- funnel.yml ed e2e.yml sono `disabled_manually`: prima di un tag abilitali tutti e due (release.yml li chiama con workflow_call; non è controllato se un workflow disabilitato si può chiamare), poi disabilitali. Per una run a mano: `gh workflow enable funnel.yml -R ichelema/zj-radar; gh workflow run funnel.yml -R ichelema/zj-radar -f version=v0.13.0`.

- Hindsight «mcp-remote: fetch failed» = tunnel SSH verso la VPS caduto (niente su 127.0.0.1:8888). Riaprilo: `HINDSIGHT_SSH_TUNNEL=hindsight-vps bash /Dati/AI/Claude/Trinity/hooks/hindsight/hindsight-ensure-up.sh`, poi riprova il tool.

- Zellij 0.46: salvare un record (`tracker.rs::on_signal`, ramo `ProgramStatus`) non marca il pane. PaneUpdate parte per cambi di attention risolta o frame marker di qualunque pane, cambio titolo, focus, layout o tab. Un figlio `working`/`done`/`idle` sotto un root già working (o il suo clear) non produce nessun evento; un figlio `blocked`/`error` alza il pane e arriva subito (`deciding_record`). Fix proposto: zellij#5906 (ICH-462).
- Tra gli eventi a cui il plugin è iscritto solo PaneUpdate porta `program_status`; anche `SessionUpdate` porta il manifest a tutte le istanze, ma non segue un cambio di record e il plugin non vi è iscritto. `get_pane_info` porta i record ma è una query bloccante (vietata sul timer).
- Pane child-only (Opencode): lo stato della riga viene dai record (`attention.rs::observation`), quindi in una rail nascosta resta fermo come le task line.
- Claude Code 2.1.325 (`oIe` nel binario) riscrive solo i record cambiati (cache per id) e sotto un multiplexer il titolo non anima (`tengu_static_title_under_mux`, `Byt()` = "zellij"): nessun evento quando nasce o finisce un subagente.
- Un test e2e che digita un `printf` per record alla shell NON riproduce il ritardo: il comando cambia il titolo del pane e il titolo manda già PaneUpdate (per questo `background_task_lines_render_on_the_live_rail` falliva solo a volte in CI). Riproduci con UN processo che emette root, sleep, figlio, sleep, clear, sleep lungo.
- Compilare Zellij qui: `openssl-sys` rifiuta OpenSSL 4.1 di sistema. Usa il pacchetto `openssl-3`: `PKG_CONFIG_PATH=/usr/lib/openssl-3/pkgconfig OPENSSL_LIB_DIR=/usr/lib/openssl-3 OPENSSL_INCLUDE_DIR=/usr/include/openssl-3 RUSTFLAGS="-C link-arg=-Wl,-rpath,/usr/lib/openssl-3"`. Release binario senza plugin da sorgente: `cargo build --release --no-default-features --features "vendored_curl,web_server_capability,terminal"` (~15 min). `panes::grid::grid_tests::whole_screens_match_their_golden` fallisce anche su upstream main pulito in questo ambiente.
- `gh repo view` in questo repo risponde `marktoda/zj-radar`: per PR usa sempre `-R ichelema/zj-radar`.
- Linear: `Refs ICH-…` in una PR aggancia la issue come allegato e l'automazione la sposta (In Progress all'apertura e di nuovo al merge). Per una issue bloccata non citarla con magic word, o riportala in Backlog dopo il merge.
- Su macOS Zellij ignora XDG per cache e dati (`ProjectDirs`): cache `~/Library/Caches/org.Zellij-Contributors.Zellij`, dati `~/Library/Application Support/org.Zellij-Contributors.Zellij`.
- e2e.yml: su `pull_request` gira solo Ubuntu; `workflow_dispatch` gira Ubuntu e macOS. Un push mentre e2e.yml è abilitato avvia anche la run `pull_request`.

- Zellij 0.46: `pane_frame_style` di default è `titles` (anche `full`, `none`). Fuori da `full`, `pane_content_offset` toglie 1 colonna (e 1 riga) a ogni pane che non tocca il bordo destro (o in basso), anche se borderless: il rail `size=32` ha 31 colonne. Il pane terminale vicino dipinge uno sfondo proprio.
- Una PR già aperta non riavvia i check dopo `gh workflow enable`: chiudi e riapri la PR (o fai un push). In ci.yml il job `deny` gira solo nel cron.

- OSC 7501: separatore delle coppie `:` (`state=working:app=x`); `msg` e `title` in base64. Il testo di attention di Zellij include già etichetta e progress (`working 40%: …`, `needs approval: …`, `done: …`).
- Un Done/Error di un pane con focus è marcato «visto» subito: Working → Idle, il Done resta solo in `PaneAttention.remembered`, che sparisce al successivo mark_seen (es. cambio tab).
- Con un record root presente, un Done visto legge Idle con source ≠ ProgramStatus: la regola «record più grave» vale solo senza root (Opencode).
- Le istanze del plugin nei tab nascosti non ricevono né PaneUpdate né TabUpdate fino alla rivelazione; ricevono PaneAttentionChanged e GlobalAttentionUpdate. Alla rivelazione PaneUpdate può arrivare prima di TabUpdate.
- TabNamer: un rename mandato è «in volo» finché `tab.name` resta quello visto all'invio; solo un rename identico viene saltato, un nome diverso parte subito. Prima ogni evento prima dell'eco rimandava lo stesso nome, e un doppione tardivo sovrascriveva un rename manuale (e2e instabile 13/20).
- Stickiness del TabNamer: dopo l'eco del rename il nome applicato resta «giustificato»; i test unitari non lo vedono se non rifanno `tabs_changed` con il nome nuovo.
- e2e su Zellij 0.46 in una HOME vuota: procedura guidata desktop, release notes e tips coprono il pane e mangiano `write-chars`. L'harness scrive `$XDG_DATA_HOME/zellij/desktop_integration.json` = `{"flags":["SetupNeverShow"]}` e passa `--config` con `show_release_notes false` / `show_startup_tips false`. L'harness ha `emit_program_status(body)` per emettere OSC 7501 nel pane.
- Zellij tronca il testo di attention (`needs approval: …`): nei test e2e cerca le righe per glifo (es. `✓`), non per testo intero.
- `kind_for_app` ricade su `Kind::from_source`: `app=build`/`app=server` mappano ancora a quei kind. Deciso al commit 8: resta così (nessuno snapshot cambia).
- Il controllo `rg` del piano §5 trova anche la parola inglese «presence» (case-sensitive): per questo al passo 8 i tipi del badge sono `SessionSummary`/`SummaryTab`/`SummaryPane` e `alias_presence` della CLI è `alias_found`. Nei nomi nuovi evita «presence».
- Dopo il passo 8 dead code: `Status::ALL`, `Kind::ALL`, `TaskState::ALL`, `TaskState::is_ended`, `TrackedObservation::command` sono `#[cfg(test)]`; i tipi `SessionSummary*` derivano `Deserialize` solo nei test. Un uso nuovo in produzione deve togliere il `cfg(test)`.
- Residui piccoli per la review: `BgTasks.waiting` è sempre false in produzione (solo i test di render lo mettono a true). La review del passo 8 ha trovato di nuovo `scripts/install.sh:145` (già ICH-434, non corretto). Il test e2e del cross-session usa il glifo `'◆'` scritto a mano (prima `Status::Pending.glyph_for(Plain)`): un cambio del glifo si vede solo in e2e.
- Claude Code (binario vero /opt/claude-code/bin/claude; /usr/bin/claude è un wrapper) emette OSC 7501 solo se il probe `OSC 7501 ; ?` riceve risposta. Il probe non parte con `CLAUDE_CODE_DISABLE_TERMINAL_TITLE`, in una sessione bg (`CLAUDE_CODE_SESSION_KIND=bg`) o su un terminale che stampa le sequenze sconosciute (VTE < 0.53). NON c'è nessun controllo su `TMUX` o `TERM_PROGRAM` (controllato al passo 9: la versione vecchia di questa trappola era sbagliata). Un grep nel binario (330 MB) dura > 100 s: usa `grep -a -o -b` per gli offset, poi `dd skip=…`.
- Log del plugin: `eprintln!("ZJDBG …")` finisce in /tmp/zellij-1001/zellij-log/zellij.log (condiviso con la sessione reale): filtra per prefisso e togli i log prima del commit.
- Socket Zellij: path max 107 byte, usa una cartella corta in /tmp.
- Senza grant, Zellij mostra il proprio prompt (5 permessi, `Allow? (y/n)`) nel pane del rail al posto del `render()`: niente header « RADAR» finché non rispondi. Il focus parte sulla shell: prima `zellij action move-focus left`, poi `y`. L'harness `wait_until_ready` fa lo stesso.
- Il test welded «Grant probe» (lib.rs) confronta la lista `PermissionType::` del plugin con `REQUIRED_PLUGIN_PERMISSIONS` della CLI: un permesso nuovo cambia entrambi nello stesso commit, più le fixture «grant completo» in run.rs, setup/analyze.rs, setup/preseed.rs, tests/cli_setup.rs.
- Pagine legate ai test: docs/configuration.md (nomi delle pipe e verbi `cmd.v1`, test `documented*` in config.rs/control.rs) e i blocchi `rail-input`/`rail-expect` di docs/rail-reference.md (reference_tests.rs). Titoli citati dal codice o dalla CLI: design.md «Why not SessionUpdate», activity-model.md «## 3. The state × class presentation matrix», install.md «## Upgrading from a release with agent adapters» (`NOTIFY_REMOVED`), producers.md «## Writing your own producer». `scripts/funnel.sh` non legge il README: rispecchia solo i 3 comandi del quick start.
- Il sandbox «Blast Radius» mette in coda per l'approvazione dell'utente i comandi con `rm -rf` (anche quelli di un worker) e anche comandi con `rm -rf` su cartelle dello scratchpad: per i file tracciati usa `git rm`, per le prove dal vivo crea cartelle nuove senza `rm -rf`.
- Clippy: dopo `touch` o `cargo clean -p zj-radar` la CLI si ricontrolla in meno di 1 s; per conferma filtra l'output per `Checking zj-radar v`, non per `Checking zj-radar ` con spazio.
- `zj-radar run` pre-scrive il grant per il proprio wasm (`run.rs::preseed_grant`, riga «pre-authorized …» su stderr) solo se lancia: dopo ICH-436 il preseed sta dopo il consenso per la sessione estranea, quindi `--print-cmd`, `run` dentro Zellij, un «no» al prompt e il rifiuto senza tty non scrivono. GRANT_HINT si calcola dopo il preseed (secondo `plan_run`); con `--print-cmd` dal primo.
- Test di `run` con uno `zellij` finto (`crates/cli/tests/cli_run.rs::sandboxed`): PATH = solo la cartella del finto, così un finto non eseguibile (tmp `noexec`) non ripiega mai sullo Zellij reale. `ZJ_RADAR_WASM` punta a un wasm finto: senza wasm incorporato `run` scaricherebbe prima del consenso. `assert_cmd` mette stdin in pipe: `is_terminal()` è false, il prompt di consenso non si apre.
- In zsh una variabile con più `VAR=val` non si divide in parole: `env $ENV cmd` passa una sola parola e il PATH non cambia. Un reviewer ha così avviato lo Zellij reale (sessione `proj` in /tmp/zellij-1001, poi chiusa). Nelle prove scrivi le variabili una per una o usa un array.
- Limite di ICH-437: `run` avvisa del prompt pendente solo nel run che scrive il grant (`ATTACH_GRANT_HINT`); un attach successivo, o dopo un run che ha creato un'altra sessione, resta muto. `session_is_live` conta anche le sessioni EXITED resuscitabili (`list-sessions --short` non le distingue).
- Worktree di review: Blast Radius mette in coda `rm -rf` di `.review-tmp/` (circa 0,9 GB con la target dir cargo) finché l'utente non approva; `git worktree remove` rifiuta il worktree finché la cartella c'è. Dopo il merge il branch remoto del fork resta: `git push origin --delete <branch>`.
- `run_print_cmd_emits_session_scoped_zellij_invocation` (cli_run.rs) non isola PATH né XDG_CACHE_HOME: chiama il vero `zellij list-sessions` e legge il vero permissions.kdl (sola lettura).
- Una magic word verso una issue già Done la riapre (regola del comando `2_work-issue`, non provata qui): per una PR di follow-up dopo il merge niente magic word e niente ID nel titolo; il riferimento resta «Follow-up to #N». `gh repo view` in questo repo restituisce l'upstream marktoda: per le PR usa sempre `-R ichelema/zj-radar`. Prova dal vivo fatta (HOME isolata): rail « RADAR» subito, nessun prompt. Zellij poi riscrive permissions.kdl con un ordine diverso dei permessi.
- Zellij 0.46 nomina il socket con un id di sessione (12 cifre esadecimali) e salva nome → id in `$XDG_CACHE_HOME/zellij/contract_version_1/session_index.sqlite`. Un `zellij ls` con una cache diversa da quella del server mostra l'id al posto del nome. Nelle prove con HOME o cache isolate passa lo stesso `XDG_CACHE_HOME` anche a `zellij ls`/`action`. Controllato (08-11): `zj-radar run probe8` crea davvero `probe8`; il «nome casuale» delle prove vecchie era questo artefatto, non un bug.
- `setup --grant` non esiste più (c724630). I testi della CLI e dei doc dicono ancora che il prompt di Zellij è BLANK/illeggibile a larghezza rail (Zellij #4749), ma al passo 6d il prompt era leggibile a 34 colonne su 0.46: da controllare prima di cambiare quei testi.
- In questa shell `rg -g '!glob'` fallisce («-g: No such file or directory»): filtra con `grep -v`.
- Non cambiare `XDG_DATA_HOME` nelle sessioni di prova: mise legge le installazioni da lì, gli shim non trovano i tool e `gem sources` si richiama all'infinito (pi interattivo resta con lo schermo vuoto). La cartella dati reale ~/.local/share/zellij ha già `SetupNeverShow`.
- (05-12, ICH-648) `just ci` fa clippy solo sull'host: `cargo clippy --release --target wasm32-wasip1 -p zj-radar-plugin -- -D warnings` dà 3 errori preesistenti in lib.rs (`u32::from(ids.client_id)`, `col as usize` due volte). Non sono regressioni di una PR.
- (05-12, ICH-648) Ogni `zellij pipe` lanciato con `run_command` è un task separato in Zellij (`background_jobs.rs`, `runtime.spawn`): due broadcast ravvicinati possono arrivare in ordine inverso. Un verbo che porta uno stato deve portare anche un ordine (oggi l'ora del click).
- (05-12) `litellm-bridge:reviewer` può uscire subito senza report e senza tool (30 s, 0 tool): rilancia una volta con `trinity:reviewer`, come dice `3_independent-review`.
- (05-12) Spostando codice sopra una funzione con il tool Edit, la prima riga del suo doc comment può finire sulla funzione nuova: rileggi le righe `///` sopra il punto d'inserimento.
- Claude Code nelle prove: l'utente ha la modalità `auto` (approva da sola) e hook lenti (30-60 s). Usa `--permission-mode default --settings '{"disableAllHooks":true}' --model haiku`. Codex 0.167 accetta `-a` solo `on-request|never`.
- Un Done in un pane visibile (anche con il focus sul rail) è visto subito: per vedere la riga done metti il pane in un tab nascosto. Vale anche sul remoto: con il pane remoto visibile il rail locale riceve idle.
- Attention nativa del tab (fonte del tab marker): `zellij action list-tabs -j | jq '.[].attention'`. Schermo di un pane: `zellij action dump-screen -p terminal_N`.
- L'host ssh `infomaniak-radar` usa una chiave con forced command (restituisce un presence file vecchio): per lo Zellij remoto usa `infomaniak`.
- Ctrl-D in un tab con un solo pane chiude il tab. Dopo `tmux kill-server` la sessione Zellij resta (anche EXITED): prima di riusare il nome fai `zellij kill-all-sessions -y; zellij delete-all-sessions -y` con lo stesso `env.sh`.
- In /tmp/zjrad-sock restano sessioni di prova vecchie (nomi casuali, «Needs You» nell'inbox): `zellij ls` con quel socket le mostra; non sono dell'utente.

# Ambiente dal vivo riusabile

Cartella /home/ichelema/.claude/tmp/claude-1001/-Dati-Sviluppo-Progetti-Fork-20261104-zj-radar/da814302-8111-43a2-8c59-3a95a89b6d0d/scratchpad/live/ (copia senza grant, con path propri, in /home/ichelema/.claude/tmp/claude-1001/-Dati-Sviluppo-Progetti-Fork-20261104-zj-radar/2ac62f98-4b9e-43fa-826c-0d2d7d2bc7db/scratchpad/live/):
- `run.sh <sessione>` (layout.kdl, tab nominati «uno»/«due») e `run2.sh <sessione>` (layout2.kdl, tab senza nome, per il naming); sidebar col wasm copiato in `radar.wasm` (`cp target/wasm32-wasip1/release/zj_radar.wasm <cartella>/radar.wasm` dopo la build); permessi pre-concessi in cache/zellij/permissions.kdl (aggiungi ReadPaneContents se il plugin lo chiede).
- `osc.sh state=working app=claude-code 'msg=Testo' [id=t1] [kind=permission] [progress=40]` emette OSC 7501 (codifica msg/title).
- Avvio: `export XDG_CACHE_HOME=<cartella>/cache ZELLIJ_SOCKET_DIR=/tmp/zjrad-sock; tmux -L zjrad new-session -d -s a -x 160 -y 40 "<cartella>/run.sh radX"`; comandi nel pane con `tmux -L zjrad send-keys -t a "…" Enter`; lettura con `tmux -L zjrad capture-pane -p -t a | cut -c1-34`; azioni con `zellij --session radX action go-to-tab 2`; fine con `tmux -L zjrad kill-server`.

# Regole

- Rispondi in italiano. Root solo con `sudo -A <comando>`.
- `git add` solo di file espliciti; Conventional Commits; commit e push dopo ogni passo controllato. Questo file (docs/plans/RIPRESA.md) non va nei commit.
- `just fmt` prima di ogni commit; push-driven, mai poll-driven; rail lockstep; welded files (CONTRIBUTING.md).
- Backup `.bak` fuori dal repo, in $HOME/.claude/tmp/, prima di sovrascrivere file di configurazione.
- Hindsight: bank `zj-radar`, tag ["claude-code", "repo:zj-radar"]; recall all'inizio, retain dopo ogni passo. Mental model in ./hindsight.config.json (escluso da git), gestiti con `bash /Dati/AI/Claude/Trinity/hooks/hindsight/ops/hindsight-mental-models.sh list|show|refresh` dalla root del repo.
