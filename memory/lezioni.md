# Lezioni

Insidie emerse dalle issue, test ed e2e, review, strumenti della sessione e scelte di design chiuse. I fatti su Zellij
sono in [zellij.md](zellij.md).

## Codice del plugin

- Linea tra le sessioni (ICH-701): `render_body` la riserva nel budget come i titoli (`section_rules`). Quando segue un
  peer, la linea prende il posto del gap dell'ultima card: `plan_layout` conta un gap per ogni card, quindi le card
  pianificano con `body_budget + 1` e ripianificano sul budget normale se il piano non tiene il gap o ripiega la
  striscia. Una riga che ne sostituisce un'altra va detta a `plan_layout`, altrimenti il piano perde una riga (finding
  MEDIUM della review). `open_section` mette una riga vuota al posto di una linea che cade sull'ultima riga del rail,
  perché `render_rail` taglia dal fondo. Con il tree, nella finestra di ICH-525 `room` conta slot di 2 righe.
- Linee tra i tab (ICH-749): `render_body` le paga per ultime, con le righe (`spare`) che restano dopo card,
  striscia, footer e alberi dei peer; le quote dei peer si calcolano prima del disegno (`peer_lines`, lo stesso ciclo
  `later_live` di prima). Una riga decorativa nuova va pagata così, mai nel budget di `plan_layout`: le card
  pianificano senza contare il footer, quindi solo `child_budget` meno le righe dei peer dice cosa è libero. Una
  linea in `compact` costa una riga oltre il footer; in `comfortable`/`cards` prende il gap tra due card. Con la
  priorità stretta la monotonia vale solo a parità di contenuto: una riga in più che fa uscire i tab idle dalla
  striscia va a loro (finding #1 della review).
- Spinner dei peer (ICH-691): solo il disegno sa se una riga animata di un peer resta a schermo, perché il taglio
  dipende dalle altezze delle card. La riga porta `PeerSpin` (`Still`, `Beat`, `Eased`, `Full`), il frame lo riassume in
  `RenderedRail::peer_spin`, e `PluginRuntime::peer_spin` lo legge solo con `paints()` e `placed`.
  `arm_after_render` arma il timer dopo il disegno: `render` in `lib.rs` lo chiama prima di `print!`, perché comando
  host e frame escono dallo stesso stdout e Zellij legge tutto lo stdout scritto fin lì come comando.
- Battito dei peer (ICH-693): un peer compresso arriva al render senza albero, quindi `PeerSession::summary` calcola
  `SessionSummary::animating` su tutti gli item, anche oltre i limiti dell'albero. `render_header` marca la riga `═`
  con `PeerSpin::Beat` (`Eased` fino a ICH-753) e il percorso di ICH-691 arma Fast senza logica runtime nuova: un
  segnale animato nuovo di un peer basta marcarlo sulla `Line`, con un segno proprio se il suo passo è diverso. Il
  render filtra con `shows_peer_tree()`; il gate `show_trees` di `BadgeEntry::animating` serve solo a non ridisegnare
  un rail senza alberi, e un test lo fissa.
- Kind di un agente idle di un peer (ICH-692): `PeerSession::summary` riempie `SessionSummary::pane_kinds` su tutti
  gli item (`Some(kind)` per un `app` noto, `None` per un comando della shell o un `app` fuori da `kinds!`, niente per
  un item senza `app`). `Sessions::update_global` lo travasa in `known_kinds` e lo svuota prima di salvare i peer;
  `Sessions::badge` lo applica in un solo punto (`with_known_kinds`) alle righe idle `other`, da item o da anteprima.
  Un dato nuovo per le righe dei peer va applicato lì: copre item e `merge`, e il confronto `before`/`after` di
  `update_global` vede il cambio. Uno snapshot di render con il kind scritto a mano non protegge il ricordo: lo
  proteggono lo unit di `sessions.rs` e l'e2e.
- `frame_fire` salta `project`: ogni cosa che `project` tiene aggiornata va fatta anche lì (ora dell'evento in
  `last_now_epoch_s`, azzeramento del segno dello spinner su un rail che non disegna). `frame_fire` ridisegna solo se
  `spinner_rate()` è `Some`: uno spinner a velocità piena, oppure righe rallentate con `min_spinner_fps`.
- Due orologi per lo spinner (ICH-753): `frame` avanza a ogni fire, quindi il suo passo è la cadenza armata in quel
  momento e non si può scalare. La riga rallentata legge `PluginRuntime::eased_frame`, ricavato da `tick` più
  `subtick_elapsed_s`: fa N passi al secondo da sola, accanto a una riga veloce e quando N non divide `spinner_fps`.
  Con i due valori uguali legge `frame`, così le due righe mostrano lo stesso glifo. Un'animazione nuova con un passo
  proprio va ricavata allo stesso modo, senza stato nuovo. `fast_cadence` controlla `paints()` e il permesso prima di
  `spinner_rate()`, che scandisce i pane: ogni istanza nascosta passa di lì a ogni evento (finding della review).
- Il fire pieno di `timer` ridisegna solo per permesso in attesa, `timer_should_continue()`, fire Slow o una selezione
  del ciclo tolta senza commit (ICH-710). Uno stato visibile nuovo che cambia dentro il fire (come `Sessions::tick`)
  deve aggiungere la sua condizione a `render`: senza animazioni a schermo resta il frame vecchio fino al prossimo
  evento.
- Ora di inizio di un pane di un peer: `Sessions::update_global` conserva il primo `since_s` visto finché il pane
  resta Running, perché Zellij lo sposta a ogni aggiornamento del record ([zellij.md](zellij.md)). Un rail caricato
  dopo conta dall'ultimo aggiornamento; due lavori fusi in una push tengono l'inizio del primo.
- Cadenza Slow (ICH-660): la armano solo `pending_wait_unsaturated` e `running_task_unsaturated` (task Running con
  `task_lines lines`, non sul mini). Un'età nuova a minuti disegnata su una riga che non anima ha bisogno di un suo
  predicato in `desired_cadence`: prima il ledger teneva Slow armata per un'ora dopo ogni completion e nascondeva
  la mancanza. Il fire Slow ridisegna sempre (`is_slow_fire` in `timer`).
- Righe che crescono (ICH-657): aggiungere righe idle a una card o a un albero rompe ogni punto che taglia righe dal
  fondo (limite di 6, compressione di una card urgente, budget condiviso fra peer). Quando le righe idle crescono,
  controlla che a cedere siano loro.
- Fold dei peer (ICH-655): `Sessions::is_expanded` è l'unica regola del fold e la usano sia `badge()` sia
  `preview_requests`. Un peer espanso senza click deve chiedere la sua anteprima: ogni punto che cambia il fold di
  default (`autocompact`, `session_tree` acceso via `config.v1`, primo manifest) chiede le anteprime come un reveal.
  Dal 2026-12-15 (ICH-752) anche il mini tiene gli alberi dei peer e chiede le anteprime.
- Mini con le sessioni (ICH-752).
  - `render_mini` pianifica i tab locali come prima. Poi `mini_sessions` aggiunge titoli e linee solo senza `+N` e
    solo se entrano tutti; altrimenti, o sotto 3 colonne (`MINI_TREE_MIN_COLS`), resta la faccia di prima.
  - Le righe dei peer si dividono le righe con la regola `later_live` di `render_body`. `peer_tab_face` e
    `peer_tab_target` sono condivisi con `render_peer_children`.
  - `SummaryTab::position` è `Option`: è `Some` solo dall'anteprima (`merge`), mentre gli item non portano la
    posizione del tab.
  - Runtime: un mini il cui rail grande il manifest mostra ancora espanso (manifest in ritardo dopo un toggle) non
    chiede, e accende `previews_owed`. Il manifest successivo chiede come un reveal. Una richiesta `Reveal` che passa
    i controlli salda il debito in `ask_previews`, da qualunque percorso arrivi: il `||` in `manifest_reveals` da solo
    lasciava il debito acceso (finding #1 della review).
- Nuovo tentativo di un'anteprima fallita (ICH-785): `PeerPreview` tiene `failed_at_ms` e `push_retries`. Fallisce
  anche una lista senza pane terminali (`preview_arrived`). Solo il trigger `Push` riprova (`retry_due`: 2 s dopo il
  fallimento, al massimo 2 volte); `Recheck` mai, altrimenti la risposta di un peer fa richiedere un altro peer
  fallito. Expand e reveal azzerano i tentativi prima del controllo «in volo»: messo dopo, una richiesta già in volo
  li saltava (finding #1 della review). I tentativi contano le richieste partite, non le risposte.
- Rientro sotto il titolo (ICH-761): `render_body` calcola `indent = tree && !top_badge.is_empty()` (la riga della
  corrente è disegnata) e lo passa a `render_row_form` (forma piena e compatta) e a `render_strip`. Ogni ramo senza
  rientro deve dare i byte di prima: `tab_header_line` e `+N more` non passano da `prefixed_line` e senza rientro
  sforano ancora a 0–2 colonne (lasciato così); con il rientro ripiegano su una riga plain troncata. Una colonna di
  prefisso in più va contata anche nei minimi degli hotspot e nelle closure `plain`. Nei test una riga di tab di un
  peer non ha più connettore: la distingue da una riga di pane la colonna 2 (`├`/`└` = pane), non il target, perché
  `peer_tab_target` punta al primo pane.
- Nome della sessione corrente (ICH-766, ICH-777): due fonti. `learn_session_name` (da `ModeUpdate`) vince sempre e
  accende `session_name_confirmed` solo con un nome non vuoto; finché il flag è spento,
  `global_attention_with_current` sostituisce il nome con ogni `GlobalAttention.current_session` non vuoto. Nel ramo
  del cambio chiama `Sessions::set_own` prima di `update_global`: altrimenti, in quell'update, il peer che ha preso il
  nome vecchio resta la sessione propria (niente anteprima, kind ricordato perso). Ogni
  `permission_result(true)` emette `Effect::ReplayGlobalAttention` (la glue rifà la `subscribe`, Zellij rimanda lo
  snapshot). `global_attention_changed` è un wrapper `#[cfg(test)]` con il nome vuoto, usato dai test vecchi: per il
  percorso di produzione usa `global_attention_with_current`. Senza nome non funziona `MarkSeen` (click destro);
  `session-next` invece seleziona già il peer.
- `Sessions::badge()` gira a ogni evento (dentro `current_render_key`): `merge` è un percorso caldo, niente lavoro
  O(n²) lì.
- Un repaint parte da `RadarChange.render`; la `RenderKey` può solo scartare un frame identico. Un input nuovo che
  cambia il disegno (per esempio un colore) va in tutti e due (ICH-623).
- `PaneDisplay::Untracked` porta il titolo nelle righe: un cambio di titolo di un pane non tracciato ridisegna la rail.
- Lockstep: `rail.ansi.lines().count()` non è un controllo, perché non conta una riga finale vuota. Usa
  `rail.line_count()` e `rail.targets`.
- Ordine del badge: dopo un cambio d'ordine, le fixture fatte a mano con la corrente in cima (`render_with_badge`,
  matrici di `render/tests.rs`) testano in silenzio la riga sbagliata. Nei test runtime il peer si chiama `zeta` per
  restare sotto `work` (ICH-525).
- `naming_tab_id` si risolve una volta: per «su che tab sta il rail ora» usa `own_tab_position` più
  `RadarState::tab_id_at` (ICH-476).
- Bootstrap della cwd (ICH-445): i test in `radar_state/tests.rs` chiamano `own_tab(&mut radar, 0)`, altrimenti
  `cwd_bootstrap` è vuoto. `own_plugin_tab_changed` gira prima di `radar.panes_changed` nello stesso `PaneUpdate`.
- TabNamer: un rename mandato è «in volo» finché `tab.name` resta quello visto all'invio; solo un rename identico viene
  saltato. Dopo l'eco il nome applicato resta «giustificato»: i test unitari non lo vedono se non rifanno
  `tabs_changed` con il nome nuovo.
- Il badge senza `reported` (che esclude Idle) disegnerebbe righe vuote `○ ⦿` nell'albero dei peer (ICH-443).
- `kind_for_app` ricade su `Kind::from_source`: `app=build` e `app=server` mappano ancora a quei kind.
- `Status::ALL`, `Kind::ALL`, `TaskState::ALL`, `TaskState::is_ended` e `TrackedObservation::command` sono
  `#[cfg(test)]`; i tipi `SessionSummary*` derivano `Deserialize` solo nei test. Un uso in produzione toglie il
  `cfg(test)`.
- Nei nomi nuovi evita «presence»: il controllo `rg` della migrazione la cerca (case-sensitive).
- Facce del permesso (ICH-670): `PluginRuntime::shows_needs_permission` sceglie fra `needs_permission` e
  `awaiting_permission`. `ask()` azzera `requesting_ticks` a ogni ritentativo: uno stato che deve restare acceso
  guarda anche `permission_retries`. Prima del grant `collapsed`/`hidden` di un mini sono la stima cieca del `load`
  (nessun manifest li corregge): un ridisegno che deve arrivare a un pane forse mostrato da un altro client passa
  sopra il filtro di `paints()` in `project`.
- Pagine legate ai test, oltre alla tabella welded di `CONTRIBUTING.md`: titoli citati dal codice o dalla CLI
  (`design.md` «Why not SessionUpdate», `activity-model.md` «## 3. The state × class presentation matrix»,
  `install.md` «## Upgrading from a release with agent adapters», `producers.md` «## Writing your own producer»).
  `scripts/funnel.sh` rispecchia solo i 3 comandi del quick start del README.

## Test ed e2e

- `tab_separator` nei test (ICH-749): i fixture esistenti (`ro()`, `config()` dei test runtime,
  `make_state_with_tabs`, `click_mapping_compact_no_gaps`) fissano `false`, così la suite vecchia prova l'output
  invariato; un test sul rail di default accende la chiave. `body_line_count` e `natural_height` contano senza la
  chiave, perché l'altezza naturale resti un punto fisso; `docs/rail-reference.md` segue il default `true`. Con
  `Hues::default()` la linea tra i tab ha lo stesso SGR della linea tra le sessioni: per distinguerle serve una
  palette truecolor (`tab_line_palette` in `render/tests.rs`).
- Fixture dei peer nei test runtime (ICH-752): i JSON `ZETA` e `working_zeta` scrivono `"position":0`, che
  deserializza `Some(0)`. In produzione gli item danno `None`: per provare il `?` del mini usa un fixture senza
  `position`, o passa da `PeerSession::summary`.
- Colori nei test del mini (review di ICH-752): `mini_tree_opts` deriva da `ro()` con `Hues::default()`. Per fissare un
  colore dal tema serve `truecolor_palette().hues()`, come per ICH-702.
- Timer nei test runtime (ICH-691): la config condivisa fissa `spinner_fps: 1`. Il percorso di default (frame) si
  copre solo con `rt.config.spinner_fps = 4` e `fire(&mut rt, FRAME_S)`. Una rivelazione emette anche
  `RequestSessionPreview`: asserisci l'assenza di `SetTimeout`, non una lista di effetti vuota.
- Tempo delle anteprime nei test runtime (ICH-785): `session_preview` e `ask_previews` leggono l'orologio reale
  (`clock::now_ms`). Per provare un'attesa (i 2 s del nuovo tentativo) sposta indietro il fallimento con
  `rt.sessions.preview_arrived(name, None, 0)` invece di aspettare; i tempi esatti li provano i test di `sessions.rs`.
- Condizioni di ridisegno nei test runtime (review di ICH-710): asserisci anche `!out.render` sui fire che non devono
  ridisegnare. Con le sole asserzioni sugli effetti, due mutazioni della condizione di `timer` passavano la suite.
- Densità nei test runtime (ICH-693): la config condivisa è `Compact`, quindi c'è la riga `═` e un peer al lavoro
  tiene Fast per il battito anche compresso o tagliato. Un test che prova «una riga dell'albero non a schermo non arma
  niente» gira in `Cards`. Una fixture di peer con un agente Running e `animating` false descrive uno stato che
  `PeerSession::summary` non produce: `working_zeta` ricava il flag dal kind. La densità di default è `cards`:
  l'e2e con il layout di default non vede il battito.
- e2e del mini con i peer (ICH-766, `a_mini_shows_the_session_tree_right_after_its_grant`): il mini taglia i titoli a
  3 colonne, quindi i nomi delle sessioni devono differire nelle prime lettere (`alf_…`, `bet_…`). Un solo peer: con
  due peer basta metà del fix per avere 2 voci nel badge. `session_tree true` va su tutti i nodi plugin, anche in
  `new_tab_template`. Tra la grant e i controlli niente `go-to-tab`, cambi di modo o output: mandano un
  `ModeUpdate` o una push che nascondono il bug.
- e2e della rinomina (ICH-777, `a_mini_granted_right_after_a_rename_takes_the_new_session_name`): lo snapshot del
  server resta vecchio fino al giro del servizio dei peer, quindi il test rallenta lo scan con
  `IsolatedEnvironment::set_env("ZELLIJ_PEER_SCAN_INTERVAL_MS", "600000")`; senza, dipende da una finestra di 0–5 s.
  Dopo la rinomina metti `a.name` al nome nuovo prima di `attach_client` (attach e `Drop` vanno per nome). Dopo
  `kill_client` lo schermo da leggere è quello del client nuovo, e niente output nei pane: un `NewOutput` sveglia il
  servizio e nasconde il bug. Il mini distingue la sessione corrente solo dal colore (l'accent di `»`): controlla
  `fgcolor` delle celle, non solo il testo (finding #1 della review).
- e2e del client lampo (ICH-776, `a_client_killed_before_its_minis_settle_leaves_every_tab_mini`): `attach_client`
  aspetta il `»` del mini, cioè il `settle`; per un client che se ne va prima servono `attach_client_now` e
  `kill_client`. Il test fallisce se il client vive 500 ms o più dall'attach («the second client lived N ms»): su un
  attach in modo mini il full rail trova il mini già nominato e manda `grant-ready`, non `grant-ready-now`, quindi
  nessun mini nuovo ha la grant (e il `settle`) prima di 500 ms (`grant_wait_ms`). Sulla VPS il client vive 403–409 ms:
  su una macchina carica un fallimento sul tempo non è una regressione. Con il wasm di `main` fallisce su «the shown
  tab lost its rail».
- Un test e2e sul colore di una riga di un peer confronta il colore del glifo con quello di un agente locale al
  lavoro nella stessa sessione, non con un valore scritto a mano: il tema decide il colore.
- Colore di un ruolo nei test di render (ICH-702, review): `ro()` usa `Hues::default()`, dove `hues.sgr(role)` è
  uguale a `role.ansi()`. Un test che confronta con `Role::X.ansi()` passa anche se il codice ignora il tema. Per
  fissare che un colore venga da `opts.hues`, rendi con `Rc::new(truecolor_palette().hues())` e confronta con
  `hues.sgr(...)`.
- Un bordo dello stato (Done → Idle visto) si prova solo consegnando i due stati: una fixture che consegna solo lo
  stato finale passa anche sul codice vecchio (ICH-660, review). Il Done visto reale è attention Idle con source
  `Other` e record root `Done` conservato: una fixture senza record dà osservazione `None`, non una riga Idle.
- Per confrontare test su una copia di `main` nello scratchpad usa un `CARGO_TARGET_DIR` separato: con il target
  condiviso cargo riusa il binario dell'altra copia (fingerprint indipendente dal path).
- Un test e2e che digita un `printf` per record non riproduce il ritardo dei record figli: il comando cambia il titolo
  e il titolo manda già `PaneUpdate`. Riproduci con un solo processo che emette root, sleep, figlio, sleep, clear.
- Nei test e2e cerca le righe per glifo (per esempio `✓`), non per testo intero: Zellij tronca il testo di attention.
  Il test e2e del cross-session usa il glifo `'◆'` scritto a mano: un cambio del glifo si vede solo in e2e.
- e2e instabile (ICH-471): con lo stesso binario, fallimenti rari in cui il primo OSC 7501 scritto nella shell appena
  aperta non arriva entro il timeout. Sospetto: `emit_program_status` dorme 500 ms fissi senza aspettare la shell.
- Nel test del tab aperto in modalità mini, il tab mai visitato segue il toggle con 1–2 s di ritardo: non
  cronometrarlo.
- «`zellij action pipe …` still running after 5s» in 4 test dei mini (ICH-753): prima di pensare a una regressione
  controlla lo stdin. `ZellijSession::action_within` lascia al comando lo stdin della shell, e `zellij action pipe`
  aspetta la fine di uno stdin che resta aperto. Con `< /dev/null` passano, con una pipe aperta cadono, con qualunque
  wasm. Lancia l'e2e con lo stdin chiuso ([comandi.md](comandi.md), «Verifiche»).
- Prova di `min_spinner_fps` dal vivo senza aspettare 10 minuti (ICH-753): compila una copia dei sorgenti con
  `EASE_AFTER_TICKS` a 20 e conta i cambi di glifo con `tmux capture-pane` ogni 25 ms.
- Config KDL dell'e2e: `bind "…" { MessagePlugin {…} }` su una riga non si legge, scrivila su più righe.
- Prova a due client: `ZellijSession::attach_client` più `append_config`; wasm vecchio con `ZJR_E2E_PLUGIN_WASM`.
- Lampo di un fotogramma (ICH-670): `pty_text()` tiene tutto l'output del PTY, quindi un testo disegnato una volta
  resta nel buffer. Il lampo di `needs permission` si vede solo con i mini (`mini_rail_tabs_layout`) e un secondo
  client, e non a ogni run (wasm di prima del fix: 5 fallimenti su 7); due tab senza mini non lo mostrano. Il testo
  di un mini a 3 colonne non si legge nel PTY.
- Un controllo solo negativo («niente `needs permission`») non prova una rail viva: in attesa del grant la rail
  mostra solo ` RADAR`. Aspetta anche una riga viva, per esempio il glifo `⦿` del pane della shell.
- Nell'harness `zellij action toggle-session` non ha cambiato la sessione del client (ICH-670): un e2e di cambio
  sessione deve passare da un'altra strada (il test di `session-next` usa `switch_session_with_focus`).
- Test di `run` con uno `zellij` finto (`crates/cli/tests/cli_run.rs::sandboxed`): PATH = solo la cartella del finto;
  `ZJ_RADAR_WASM` punta a un wasm finto; `assert_cmd` mette stdin in pipe, quindi il prompt di consenso non si apre.
  Senza `ZJ_RADAR_WASM` e senza wasm incorporato, `run` scarica il wasm dalla rete anche con `--print-cmd`.
- Test di `setup zellij --download` (ICH-788): PATH solo sui finti, `HOME` e `XDG_CACHE_HOME` temporanei (`analyze`
  legge `permissions.kdl` dalla cache). Un `zellij` reale sul PATH scrive `zellij-<uid>/zellij-log/zellij.log` sotto
  `TMPDIR`. Il `sha256sum` finto usa solo builtin di `sh` e controlla di ricevere il `.wasm.part` con i byte del
  `curl` finto: un finto che stampa sempre lo stesso digest non vede una regressione su cosa viene hashato. Non
  filtrare i file residui per sottostringa del path: il path di `TMPDIR` può contenere `zj_radar` o `proj`.
- Per tracciare un test d'integrazione della CLI con `strace` lancia il binario di test a mano con
  `env "CARGO_BIN_EXE_zj-radar=<target>/debug/zj-radar"`: senza, `assert_cmd` va in panic.
- Test con shell vere: ambiente e cronologia isolati (ICH-471). `false` seguito da `exit` fa uscire la shell con 1: usa
  `exit 0`. Una shell interattiva che legge da una pipe esegue PS0, PROMPT_COMMAND, preexec e precmd: basta per
  provare gli hook senza Zellij. portable-pty 0.8.1 mette sempre in `SHELL` la shell di passwd.
- Un test basato su `0o555` fallisce da root: per far fallire `backup_then_write` occupa il path `.bak` con una
  directory.
- Render senza tab locali e senza albero dei peer (`session_tree` spento o un solo badge): `render` restituisce una
  stringa vuota, niente header né footer. Un helper che indicizza le righe (`header_and_tally` in
  `render/tests.rs`) deve trattare il frame vuoto (ICH-786).

## Review

- Il reviewer subagente non riesce a cancellare `.review-tmp/` (il sandbox mette in coda il suo `rm -rf`): la pulizia
  la fa l'orchestratore, con path assoluti. `.review-tmp/` è in `.git/info/exclude`, così `git worktree remove`
  riesce anche se la cartella resta. Meglio ancora: indica nel brief una cartella dello scratchpad.
- Il reviewer GPT non lancia l'e2e (l'harness crea i socket in `/tmp`).
- `litellm-bridge:reviewer` può uscire subito senza report (30 s, 0 tool): rilancia una volta con `trinity:reviewer`.
- Un reviewer in background sopravvive alla chiusura della sessione: si riprende con SendMessage all'agent id, che
  riusa il worktree di review (ICH-656).
- La sessione che implementa non si recensisce da sola: la review va a un subagente.
- Dopo i fix sul codice del timer conviene una seconda review: a ICH-691 la seconda ha trovato un residuo del fix
  della prima (`frame_fire` non azzerava il segno dello spinner e non salvava l'ora).

## Strumenti e sessione

- `.gitignore` esclude `/.claude/`: le skill del progetto (`zellij`, `verify`) stanno solo nel checkout principale
  e non entrano nelle PR (scelta dell'utente del 2026-12-15 per `verify`).
- `gh repo view` in questo clone risolve `marktoda/zj-radar`. Lo script `workflow-metrics` di `5_remove-worktree` usa
  `gh repo view` e ignora `GH_REPO`: con le PR #29 e #31 ha registrato `repo: marktoda/zj-radar`. Prima del primo
  lancio esegui `( cd <repo> && gh repo set-default ichelema/zj-radar )`, poi `gh repo set-default --unset`. Un
  secondo lancio con il repo giusto aggiunge un record e non sostituisce quello sbagliato: rimuovi a mano la riga con
  `marktoda/zj-radar` (PR #31).
- Lo status `trinity/review` è un check richiesto dal ruleset di `main`: senza, `gh pr merge` risponde «the base
  branch policy prohibits the merge». `review-gate.mjs status` senza `--repo` usa `gh repo view`, cerca la PR
  sull'upstream e risponde `"published":false`, «nessuna PR per il branch»: passa sempre `--repo ichelema/zj-radar`
  (PR #50, ICH-787).
- Lo shellcheck della VPS (0.12.0) è più nuovo di quello del devshell nix della CI: un avviso nuovo fa fallire
  `just test-bash` solo in locale (SC2337, ICH-787). Con `set -o pipefail` non scrivere `cmd | grep -q`: `grep` esce
  al primo match, `cmd` può morire di SIGPIPE e la condizione risulta falsa. Usa `grep -qFx <riga> < <(cmd)`.
- In zsh una variabile con più parole non si divide: `L="python3 …/linear.py"; $L mutation …` dà «command not found»,
  `env $ENV cmd` passa una sola parola, `for id in $ids` non divide per righe (usa `while IFS= read -r`). Scrivi i
  comandi per intero o usa un array.
- `rg -g '!glob'` fallisce in questa shell: filtra con `grep -v`.
- `sed` con `&` nella sostituzione inserisce la stringa trovata: per le mutazioni dei test usa uno script in un file.
  Un backup fatto dopo un sed fallito è già corrotto.
- Spostando codice sopra una funzione con il tool Edit, la prima riga del suo doc comment può finire sulla funzione
  nuova: rileggi le righe `///` sopra il punto d'inserimento.
- Il sandbox «Blast Radius» mette in coda per l'utente i comandi con `rm -rf` (anche dei worker e su cartelle dello
  scratchpad), `rm` di più file e il push che cancella un branch remoto: non rilanciarli, aspetta la risposta. Per i
  file tracciati usa `git rm`; per le prove crea cartelle nuove.
- Una sessione isolata in un worktree rifiuta heredoc e comandi `git` composti («too complex to verify»): un comando
  git per chiamata, file JSON per Linear scritti con Write.
- Un `Write` che fallisce dentro un batch di tool non ferma un `gh pr edit` nello stesso batch: la PR riceve il corpo
  vecchio.
- La skill `trinity:linear` lanciata con Skill gira come agente in background con i soli argomenti: mandale il brief
  completo con SendMessage, oppure usa direttamente `linear.py`. Il classificatore le ha bloccato `issueRelationCreate`.
- `fc -W` dal prompt `!` di Claude Code non scrive niente: va scritto in una zsh interattiva.
- `linear.py mutation` prende le variabili con `--variables '<json>'` o `--variables @file.json`: con un flag
  sbagliato esce senza mandare la mutation.
- Le copie fatte con `git archive` hanno la data del commit: con una `target/` condivisa cargo può riusare il binario
  di test di un'altra copia, e il confronto con `main` risulta nullo. Fai `touch` dei sorgenti o usa una `target/`
  nuova (review di ICH-701).
- Il 2026-12-18 la VPS (11 GiB di RAM, 511 MiB di swap) si è bloccata per pressione di memoria, senza OOM kill, ed è
  stata riavviata (`journalctl -b -1`, «Under memory pressure»). In parallelo giravano un `cargo build` senza
  `CARGO_BUILD_JOBS` di un'altra sessione, lo Zellij di `2_work-verify` e un `bun test`. Con più sessioni sulla VPS
  lancia build ed e2e uno alla volta, sempre con `CARGO_BUILD_JOBS=4`. Dopo un crash l'ultimo passo della sessione
  persa si legge nel suo transcript, `~/.claude/projects/<cartella del worktree>/<sessione>.jsonl`.

## Scelte di design chiuse

- Stato degli agenti solo dall'attention nativa di Zellij (OSC 7501, OSC 133): niente pipe `status.v1`, presence file,
  hook o adapter (migrazione ICH-418).
- ICH-477: non si fa (piano.md, «Non da fare»).
- ICH-491: per i comandi falliti in una shell senza OSC 133 la strada è `zj-radar setup shell [bash|zsh]`, niente
  codice nel plugin; l'opzione «solo doc» è scartata. Il porting di upstream 65b52cc è scartato.
- ICH-476: un verbo `cmd.v1` gira solo sul rail del tab attivo del suo client (terza eccezione push-driven); il doppio
  salto con un altro client sul tab di destinazione è un limite noto (ICH-479).
- ICH-522: nessuna diagnostica se `zellij` manca nel PATH del server.
- ICH-670: `⚠ needs permission` solo con il grant negato o con il primo ritentativo ancora senza risposta un tick vivo
  dopo (4 tick vivi dalla richiesta); prima, la faccia `awaiting_permission` (` RADAR` più `═`). Un mini in
  `Unprompted` resta sempre neutro: niente timer nuovo, che interferirebbe con l'attesa di `grant-ready`.
- ICH-525: le heading prima della corrente che non entrano si nascondono quanto basta a mettere `•` sull'ultima riga.
- ICH-623: tutti i colori dal tema Zellij attivo, di default (non opt-in), nessuna guardia di contrasto, Working giallo
  e Success verde, nessun e2e nuovo. Contrasto basso di Working con temi chiari accettato.
- ICH-627: bordo `│` della rail con chiave `border` (`right` di default, `left`, `none`); mini rail `size=5`.
- ICH-648: con `session_tree true` i peer partono compressi e la corrente espansa; stato di fold condiviso con i verbi
  interni `session-expand`/`session-collapse` che portano l'ora del click.
- ICH-655: opzione `autocompact` (default `true`); con `false` ogni sessione senza fold esplicito parte espansa. Un
  valore non valido nel pipe `config.v1` lascia il valore attuale. I fold non passano da una sessione all'altra (fuori
  perimetro: servirebbe stato condiviso o persistenza).
- ICH-660: niente ledger `─ earlier ─` né opzione `ledger` (una config vecchia la ignora); la bottom region è
  righe vuote più footer; zero tab senza peer tree porta all'onboarding. Slow resta anche per l'età dei task Running
  sotto una riga idle (scelta dell'utente dopo la review). Il tag a `59m` al confine di 1h con un fire Fast in volo è
  un limite accettato, comune ai tag di attesa.
- ICH-691 (scelte dell'utente dell'11 dicembre 2026): lo spinner delle righe dei peer gira a velocità piena
  (`spinner_fps`), non un frame per tick. Una riga pane di un peer ha i colori della riga pane locale: solo il glifo
  nel colore di stato e in grassetto, segno e testo in `dim_strong`, testo nel colore di attenzione per Pending, riga
  idle in `idle_text`. Un comando shell non servizio gira; servizio e sessione remota mostrano `■` (da ICH-761). Scartati: un tick
  di verifica a ogni repaint (lascia un fire sprecato con la riga tagliata) e un render nascosto in `project` (doppio
  render per evento).
- ICH-693 (scelte dell'utente del 12 dicembre 2026): con `session_tree true` il footer è la somma mista (tab locali
  per headline più `running` e `attention` delle righe dei peer, compressi compresi) in un totale solo; il battito
  dell'header batte anche per un agente di un peer (Running, non comando shell, kind non steady), a 1 Hz, mai a
  Frame. Scartate: la regola unica (cambierebbe il footer locale) e la parte locale distinta dal totale. In `cards`
  non c'è battito. Il doppio conteggio di un `zellij attach <peer>` annidato è un limite documentato in
  `docs/using.md` e `docs/design.md`.
- ICH-710 (scelta dell'utente del 12 dicembre 2026): una sola regola, il fire ridisegna quando toglie una selezione
  senza commit, sia per l'annullamento sia per una sessione sparita. Il paint di un frame identico nel caso della
  sessione sparita è accettato (finding #3 della review). Commit e tocco ripetuto non ridisegnano.
- ICH-692 (scelta dell'utente del 12 dicembre 2026): il kind di un agente idle di un peer viene solo dal plugin, che
  lo ricorda per istanza; nessun cambio nel fork di Zellij e nessuna issue per il fork. Limiti accettati e scritti in
  `docs/using.md` e `docs/design.md` §9: un rail caricato dopo, o un agente mai visto attivo, mostra `○ ⦿`; un agente
  uscito mentre idle tiene il segno finché Zellij non manda un item Command; una rinomina della sessione svuota i
  ricordi. Scartata l'opzione fork (`detail.app` sugli Idle e pane Idle con `app` come item in `session_attention`).
- ICH-656 e ICH-657: ogni pane terminale ha una riga, sempre attiva (niente opzione `all_panes`); un pane senza stato è
  una riga idle `○ ⦿ <titolo>` di tipo `Other`; la striscia `+N idle` resta invariata; i plugin sono esclusi.
- ICH-701 (scelte dell'utente del 2026-12-12): con `session_tree true` e almeno due sessioni, tra due sessioni
  esattamente una riga, la linea `─` a tutta larghezza in `Role::Muted` (il grigio del bordo), in ogni densità; il gap
  dopo l'ultima card sparisce se segue un peer. Scartate riga vuota più linea (2 righe) e linea fra due righe vuote
  (3 righe). Con la striscia `+N idle` il gap sopra la striscia resta e la linea va sotto; la riga vuota in fondo
  all'albero resta; sopra la corrente ogni titolo costa 2 righe, quindi la corrente può stare sulla penultima riga.
- ICH-702 (scelte dell'utente del 2026-12-12): con almeno due sessioni la riga della sessione corrente del badge,
  segno e titolo, ha un colore solo, quello dello spine `▌` del tab attivo locale (`spine_role`: accent, attention
  con il tab Pending o Error), con `session_tree` acceso e spento. Senza tab attivo resta accent. La corrente
  selezionata dal ciclo è in grassetto nello stesso colore. I peer restano in `idle_text`. Scartati: sempre
  `Role::Accent` e il colore solo con `session_tree true`. `render_body` ricava il colore dai `rows`, già nella
  `RenderKey`.
- ICH-713 (issue dell'utente del 2026-12-13): senza selezione la prima pressione di `session-next`/`session-prev`
  parte dalla voce vicina alla corrente nella direzione del verbo, con il giro; con la corrente non nota `next` parte
  dalla prima voce e `prev` dall'ultima. Una selezione sparita riparte allo stesso modo. Supera la regola del
  2026-11-17 «il primo tap ignora la direzione». Solo `docs/design.md` §9 descrive il punto di partenza.
- ICH-749 (scelte dell'utente del 2026-12-15): linea `─` a tutta larghezza tra due tab, locali e nell'albero di un
  peer espanso, chiave `tab_separator` (default `true`), colore `Hues::tab_rule` (base del testo verso lo sfondo con
  fattore 0.90 dal 2026-12-15, su richiesta dell'utente al posto di 0.70; `Role::Muted` senza RGB), andato in merge
  senza cambi. Le linee cedono per prime: tutte o nessuna
  per sezione, prima le card locali e poi i peer in ordine di disegno, stop alla prima sezione che non entra
  (priorità stretta; scartato «prima che entra»). Nel criterio 6 il «corpo» sono le righe sotto l'header meno
  quelle del footer. Scartate la sottolineatura (SGR 58), la linea rientrata nei peer, «le linee cedono solo alle
  righe vive» e «le linee restano sempre». Il mini rail non ha linee.
- ICH-752 (scelte dell'utente del 2026-12-15).
  - Variante «albero»: titolo di ogni sessione e una riga `NN ●` per tab dei peer.
  - Titolo tagliato netto, senza `…`.
  - Il mini visibile chiede le anteprime come il rail grande.
  - Prima i tab locali: le sessioni entrano solo senza `+N` e solo se titoli e linee entrano tutti.
  - Il glifo sul titolo di un peer compare quando una sua riga contata non è nel mini (compresso, tagliato, oltre i
    limiti dell'albero). Accendono il glifo solo gli stati contati: un tab Done tagliato non lo accende.
  - Senza posizione vera il numero è `?`. Scartati il numero ordinale e «niente righe».
  - Il mini ignora il fold della sessione corrente.
  - Il numero vecchio dopo una chiusura o uno spostamento di tab nel peer è un limite accettato (seguito C, sotto
    «Patch al fork Zellij»; il seguito B è diventato ICH-785).
- ICH-766 (scelte dell'utente del 2026-12-17): opzione A, lo snapshot di `GlobalAttentionUpdate` dà il nome della
  sessione solo finché nessun `ModeUpdate` lo dà (allentata da ICH-777, sotto) e `ModeUpdate` resta l'autorità.
  Scartata «vince l'ultimo arrivato»: il titolo
  oscillerebbe con la bozza della rinomina e tornerebbe al nome vecchio per fino a 5 s dopo una rinomina. Il replay
  vale per ogni grant concessa (rail grande e mini). Nessuna nuova eccezione push-driven: è una sottoscrizione, come
  `Effect::WatchSession`. La palette persa resta fuori perimetro ([punti-aperti.md](punti-aperti.md)).
- ICH-777 (scelte dell'utente del 2026-12-18): un nome che nessun `ModeUpdate` con nome non vuoto ha confermato
  segue ogni snapshot, non solo quando è vuoto. `ModeUpdate(None)` e una bozza di rinomina cancellata (`Some("")`)
  non confermano. Caso peggiore accettato: nome vecchio per al massimo uno scan dei peer dopo la rinomina. Scartate
  `SessionUpdate` alla grant (arriva solo al prossimo report di stato, payload pesante) e «nessun codice». I passi
  4–5 della riproduzione originale mostravano l'albero giusto letto male: nel mini la corrente si vede solo dal
  colore, e i peer prima di lei in ordine alfabetico stanno sopra.
- ICH-776 (scelta dell'utente del 2026-12-18): riparo alla visita. Dopo un client che si stacca prima del `settle` dei
  suoi mini, il mini del tab guardato da un client rimasto si riapre subito; un tab in background resta senza rail
  fino alla prima visita e lì torna in mini (criterio 1 riscritto). Un mini ricorda in `chose_shown` la propria
  ultima scelta, che i manifest non sovrascrivono: una regola su `collapsed` scattava con un manifest vecchio durante
  un toggle e divideva la sessione. Scartati: niente collasso cieco al `load` (il mini resta aperto accanto al full
  rail all'avvio e in ogni tab nuovo) e riparo attivo via pipe (i collassi tardivi del client staccato sfuggono a un
  solo sguardo).
- Patch al fork Zellij (scelta dell'utente del 2026-12-19): nessuna patch per i limiti di ICH-766, ICH-777 e ICH-752,
  che restano accettati. Non riproporle. I limiti: un rail con la grant tardi tiene la palette di default fino a un
  `ModeUpdate` (cambio di modo o tab, load di un plugin); dopo una rinomina il nome può restare vecchio per al massimo
  uno scan dei peer; il numero del tab di un peer resta vecchio dopo una chiusura o uno spostamento senza push, fino
  al reveal successivo. Le patch scartate: `ModeUpdate` rimandato alla grant, risveglio di `PeerAttentionService`
  alla rinomina, posizione del tab negli item (`AttentionItem.tab_position`).
- ICH-701 (scelta dell'utente del 2026-12-19): con molte sessioni e `session_tree`, titoli e linee dei peer possono
  togliere tutte le card locali (in `compact` a 20 righe con 8 peer): resta così, nessuna precedenza alle card locali.
- ICH-761 (scelte dell'utente del 2026-12-15 e del 2026-12-21): variante «B2». Con il titolo della sessione corrente
  disegnato, ogni sessione rientra sotto il suo nome: riga di tab di un peer senza connettore e glifo in colonna 2,
  righe dei pane con il connettore in colonna 2; le card locali spostano il testo di una colonna dopo lo spine e la
  striscia `+N idle ▾` parte da colonna 2. Sfondo delle card e linee `─` restano a tutta larghezza. Senza la riga
  della corrente (nome proprio non ancora noto) le card non rientrano. La freccia di un peer è in `Role::Accent`, il
  nome in `idle_text`. Il glifo fisso di servizio e sessione remota è `■` (scartati `◈`, vicino a `◆`, e `≡`): `▸`
  si confondeva con la freccia del fold. Il ripiego troncato alla larghezza vale solo con il rientro; senza titolo
  l'output resta quello di prima, compreso lo sforamento a 0–2 colonne (scartati «clamp sempre» e «pavimento a 4
  colonne»). Con il rientro il `✓` di conferma non entra a larghezza 6 (tab) e 8 (pane).
- ICH-785 (scelte dell'utente del 2026-12-21): quarta eccezione push-driven allargata. Un'anteprima fallita si
  richiede a una push che arriva almeno 2 s dopo il fallimento, al massimo 2 volte; un'anteprima buona, un expand o
  un reveal ridanno i tentativi. Un tab senza pane conta come «non pronto». Limite accettato: se tutte le sessioni
  restano ferme dopo il fallimento non arriva nessuna push, e i tab compaiono al reveal. Scartati: tentativo dal timer
  (viola «nessun timer»), patch a Zellij, sola documentazione, 2 tentativi alle push successive senza distanza (con
  push fitte finiscono prima che il peer sia pronto).
- ICH-786 (scelta dell'utente del 2026-12-21): con `session_tree true` il badge `N!` dell'header è lo stesso totale
  di `M need you` del footer (somma mista di ICH-693, sessione corrente esclusa); `·N` resta il numero dei tab
  locali, quindi il badge può superarlo (`·1 3!`). Un solo conteggio in `render.rs::rail_tally`: un nuovo numero di
  attesa della rail va lì. Il doppio conteggio di un `zellij attach <peer>` annidato vale anche per l'header ed è
  scritto in `docs/using.md` e `docs/design.md`. Scartata «header locale e differenza spiegata nei doc»: un agente di
  un peer in attesa non accenderebbe mai il segnale in cima.
- ICH-753 (scelte dell'utente del 15 e del 21 dicembre 2026): `min_spinner_fps` da 1 a 10, mai sopra `spinner_fps`
  (limite calcolato a ogni lettura, il valore salvato non cambia); senza la chiave resta il lampeggio a 2 glifi. `off`
  (o `false`) torna al lampeggio dal pipe; `0` vale 1 e un numero sopra 10 vale 10. Limite accettato: una riga locale
  rallentata fuori dallo schermo tiene il timer a `min_spinner_fps`, come già le righe veloci (scartato: segnare ogni
  riga locale disegnata). Scartati i default 1 fps e uguale a `spinner_fps`.
- Merge con `test-macos` senza runner (ICH-691, ICH-752, ICH-753): quando GitHub non assegna il runner macOS («not
  acquired by Runner») e gli altri job sono verdi, l'utente fa il merge lo stesso. Il ruleset di `main` richiede
  `test-macos`: serve `gh pr merge <n> -R ichelema/zj-radar --merge --admin`, che esegue l'utente.
- Lingua di Linear, PR e commit: regola 2 di [regole.md](regole.md).
