# Zellij 0.46 e agenti

Fatti su Zellij 0.46 (sorgente del tag `v0.46.0` e prove dal vivo) e sugli agenti che emettono OSC 7501. Valgono per
il plugin e per le prove. Controlla un fatto sul sorgente prima di basarci un fix: una versione nuova può cambiarlo.

## Istanze, client e pipe

- Zellij tiene un'istanza di plugin per pane e per client (`PluginKey = (PluginId, ClientId)`): ogni attach crea
  istanze nuove, quindi lo stato «ultimo comando emesso» di un'istanza non è una verità (ICH-521).
- Le istanze girano su un pool di thread fissati per plugin id, in ordine di `HashMap` (fisso per server, arbitrario).
- Il collasso di un pane (`set_self_collapsed`) vale per il pane, non per il client: il collasso cieco al `load` del
  mini di un client che si collega chiude il mini anche per gli altri client. `PaneUpdate` arriva a un'istanza
  `(plugin, client)` solo se quel client guarda il tab (`targeted_plugin_ids` in `zellij-server/src/screen.rs`): se il
  client nuovo se ne va prima del `settle`, i tab che nessuno guarda restano senza rail fino a una visita (ICH-776,
  riprodotto dal vivo su 0.47.0).
- Una pipe senza destinazione (keybind `MessagePlugin` senza plugin, `zellij pipe`) passa da `pipe_to_all_plugins` e
  arriva alle istanze di tutti i client. `PipeSource::Keybind` non nomina il client.
- Le azioni del plugin (`switch_session`, `switch_tab_to`, `rebind_keys`) agiscono su `env.client_id` per i plugin non
  shared. Il mouse arriva solo all'istanza del client che clicca. Il plugin conosce il proprio client
  (`PluginIds.client_id`).
- Segnali per client: `Event::InputReceived` (`route.rs`, prima della pipe, permesso `ReadApplicationState`) arriva per
  ogni azione attribuita a un client, anche mouse, comandi plugin e azioni CLI attribuite all'ultimo client attivo
  (`get_last_active_client`). `UserAction` porta il client id ma vuole `InterceptInput`. `Visible` è per pane, non per
  client. `MessagePluginId <id>` instrada solo al client che preme, ma l'id esiste solo a runtime.
- `switch_tab_to` e `GetFocusedPaneInfo` vanno sulla stessa coda FIFO dello screen: una lettura fatta quando il rail
  gestisce la pipe non vale come stato al momento della pressione (ICH-479).
- Ogni `zellij pipe` lanciato con `run_command` è un task separato (`background_jobs.rs`, `runtime.spawn`): due
  broadcast ravvicinati possono arrivare in ordine inverso. Un verbo che porta uno stato porta anche un ordine (oggi
  l'ora del click, ICH-648).
- Un rail si sposta con `zellij action launch-or-focus-plugin --move-to-focused-tab <url>` senza ricaricarsi.

## Permessi

- La risposta «y» vale solo per il pane dove la dai. Un plugin in attesa del permesso trattiene eventi e pipe CLI.
  `WriteToPaneId` scarta l'input verso un pane che chiede permessi. `reload_plugin_with_id` lascia il prompt disegnato.
- `zellij action start-or-reload-plugin radar` non ricarica il rail del layout: Zellij 0.47.0 apre un pane `radar`
  nuovo nel tab corrente (provato il 2026-12-15; chiudilo con `zellij action close-pane -p plugin_<id>`).
- `permissions.kdl` viene riscritto a ogni grant in modo non atomico (`File::create` più `write!`): richieste
  concorrenti possono leggerlo vuoto (ICH-522). Zellij lo riscrive con un ordine diverso dei permessi.
- Le pipe arrivano anche a un plugin che non ha chiesto permessi; quelle verso un plugin in caricamento vengono
  accodate.
- Una sessione creata con `--create-background` riceve il grant (replay su `plugin_map.all_plugin_ids()`,
  `wasm_bridge.rs:1975`, ICH-440).
- `MessageToPlugin` chiede `MessageAndLaunchOtherPlugins`. L'evento `SessionPreview` richiede `ReadPaneContents`; il
  comando `get_session_preview` solo `ReadApplicationState`. Senza permesso il log scrive
  `Event 'SessionPreview' denied`.
- Senza grant Zellij mostra il proprio prompt (`Allow? (y/n)`) nel pane del rail al posto di `render()`. Al passo 6d
  della migrazione il prompt era leggibile a 34 colonne: i testi che lo dicono illeggibile (Zellij #4749) vanno
  controllati prima di cambiarli.

## Eventi e attention

- Fra gli eventi a cui il plugin è iscritto solo `PaneUpdate` porta `program_status`. `SessionUpdate` porta il
  manifest ma non segue un cambio di record, e il plugin non è iscritto. `get_pane_info` porta i record ma è bloccante.
- Salvare un record (`tracker.rs::on_signal`, ramo `ProgramStatus`) non marca il pane. `PaneUpdate` parte per cambi
  di attention risolta o frame marker di un pane, titolo, focus, layout o tab. Un figlio `working`/`done`/`idle` sotto
  un root già working non produce eventi; un figlio `blocked`/`error` alza il pane e arriva subito
  (`deciding_record`). Fix proposto: zellij#5906 (ICH-462).
- Le istanze nei tab nascosti non ricevono `PaneUpdate` né `TabUpdate` fino alla rivelazione; ricevono
  `PaneAttentionChanged` e `GlobalAttentionUpdate`. Alla rivelazione `PaneUpdate` può arrivare prima di `TabUpdate`.
- Un'istanza appena caricata può ricevere una push di `GlobalAttentionUpdate`, e a volte il primo manifest, prima del
  suo `PermissionRequestResult`. Ogni istanza nuova parte visibile, anche in un tab in background: solo il primo
  manifest prova che la rail è sullo schermo (`PluginRuntime.placed`, ICH-655).
- Prima della grant i permessi del plugin valgono `None` (`plugin_loader.rs`): `check_event_permission` scarta
  `ModeUpdate`, `TabUpdate`, `PaneUpdate` e `GlobalAttentionUpdate` (tutti `ReadApplicationState`), e la grant non
  li rimanda. Così si perdono lo snapshot di `GlobalAttentionUpdate` della `subscribe` del `load` e il primo
  `ModeUpdate` (ICH-766, sorgente di `dist`).
- Ogni `subscribe` che nomina `GlobalAttentionUpdate` fa rimandare lo snapshot (`last_global_attention`, ramo
  `PluginSubscribedToEvents` di `plugins/mod.rs`; lo stesso vale per `InitialKeybinds`, `HostTerminalThemeChanged`,
  `SessionHistoryUpdate`). `ModeUpdate` invece riparte solo con `RequestStateUpdateForPlugins` (load riuscito di un
  plugin), un cambio di modo o di tab, una rinomina o un reconfigure, e solo verso i tab con un client sopra: nessun
  comando del plugin lo chiede. In modo RenameSession `ModeUpdate` porta la bozza del nome
  (`displayed_session_name` in `screen.rs`); il nome nuovo arriva ai peer al giro successivo (fino a 5 s).
- Dopo una rinomina anche `GlobalAttention.current_session` (e `last_global_attention`, che il replay rimanda) resta
  vecchio fino al giro di `PeerAttentionService`: `rename_session` aggiorna `current_session_name` ma non sveglia il
  servizio, e `refresh_own_name` (`attention/peers.rs`) gira solo dopo uno scan (5 s) o un job (attention locale,
  cartella dei socket). Ritardo misurato: 0,65–2,74 s (ICH-777, sorgente di `dist` e prova dal vivo). La variabile
  `ZELLIJ_PEER_SCAN_INTERVAL_MS` del server (presente già in v0.46.0) cambia l'intervallo dello scan. I socket hanno
  il nome dell'id della sessione: la rinomina non tocca la cartella dei socket. `/proc/<pid>/environ` del server
  mostra ancora il `ZELLIJ_SESSION_NAME` di prima della rinomina, ma non è la fonte del nome.
- `GlobalAttention.current_session` (zellij-tile 0.46.0) è il nome della sessione corrente: è il nome che marca la
  voce `is_current`, ed è presente anche con l'attention disabilitata.
- Un Done o Error di un pane visibile è marcato «visto» subito: Working → Idle, e il Done resta solo in
  `PaneAttention.remembered` fino al `mark_seen` successivo. Per vedere una riga done metti il pane in un tab nascosto.
- Con un record root, un Done visto legge Idle con source diversa da `ProgramStatus`: la regola «record più grave»
  vale solo senza root (Opencode, pane child-only).
- `session_attention` mette negli items anche pane Idle (watched, remembered; muted, Quiet e NewOutput arrivano Idle).
  `GlobalAttentionUpdate` non porta i record. Zellij non riporta mai Working per `vim` o un comando full-screen.
- Un pane Idle ha `detail` vuoto (`resolve` in `tracker.rs`, ramo senza candidato): niente `app`, anche con un record
  root o un Done visto. Un comando della shell diventa item solo se fallisce, se dura oltre `done_threshold_secs`
  (default 10 s) con il pane non guardato, o mentre gira con `track_commands true`: un comando breve non lascia
  nessun item per i peer (ICH-692, provato dal vivo). Una rinomina di sessione manda ai peer il nome vecchio a `None`
  e poi il nome nuovo (`peers.rs`). L'inbox di `session-manager` con `show_quiet` elenca anche gli item idle.
- Il testo di attention include già etichetta e progress (`working 40%: …`, `needs approval: …`) e viene troncato.
- `Event::Visible` vale per plugin id, non per client: resta vero finché un client qualsiasi mostra il tab
  (`sync_plugin_visibility` in `zellij-server/src/screen.rs`). Il rail di un client che ha lasciato il tab non riceve
  `Visible(false)` se un altro client lo guarda ancora (ICH-691).
- Posizione dei tab di un peer (sorgente di `dist`, analisi di ICH-752, non provata dal vivo):
  - Gli item di `GlobalAttentionUpdate` portano `tab_id` (stabile negli spostamenti, riusabile dopo una chiusura)
    ma non la posizione. Zellij li ordina per stato e `since_ms`, non per tab.
  - `SessionPreview` elenca i tab in ordine di posizione, senza id né posizione esplicita.
  - Chiudere un tab senza item, spostare un tab o aprirne uno (va sempre in fondo) non manda push ai peer: la push
    parte solo se cambia `SessionAttention`.
  - Ogni server rilegge i peer ogni 5 s (`PEER_SCAN_INTERVAL`), ma una push uguale alla precedente non riparte.
- Peer appena partito (sorgente di `dist`, analisi di ICH-785, non provata dal vivo):
  - Lo scan lo vede appena nasce il socket, prima che abbia tab: la sua anteprima torna con errore, con `tabs=[]`,
    o con un tab senza pane (`NewTab` crea il tab prima di `ApplyLayout`; `session_preview` in `screen/popups.rs`
    elenca i tab anche senza pane).
  - I pane idle non entrano in `SessionAttention` (`AttentionCounts::add` ignora `Idle`): un peer con sole shell
    ferme non manda nessuna push dopo essere pronto, e `publish` scarta un global uguale al precedente.
  - Ogni `get_session_preview` gira in un thread a sé e manda un solo `Event::SessionPreview`
    (`background_jobs.rs`), con timeout di lettura di 1 s (`session_previews.rs`): niente risposte doppie.
- Le push verso i peer hanno un debounce di 150 ms (`PEER_PUSH_DEBOUNCE`, `zellij-server/src/attention/peers.rs`). Il
  `since_ms` di un pane di un peer è `record.updated_ms`: si sposta a ogni aggiornamento del record, non è l'inizio
  del lavoro (ICH-691).
- Un comando host mandato dentro `render` funziona solo prima di stampare il frame: comando e frame usano lo stesso
  stdout e Zellij legge tutto lo stdout scritto fin lì come comando (provato dal vivo su 0.47.0, ICH-691).

## Shell e comandi

- `track_commands` è spento di default in 0.46.0 (zellij#5850): senza `attention { track_commands true; }` nessun
  comando shell diventa Working. Solo `tracked_command_start` (`tracker.rs`) controlla l'opzione.
- Zellij 0.46.0 legge KDL v1: `attention { track_commands true }` su una riga non parte; serve il `;` o il blocco su
  più righe.
- Zellij legge OSC 133 (`attention/shell.rs` `parse_osc133`) ma non le inietta. Un pane che ha mandato una marcatura
  ha `reports_markers = true` per sempre e il tracking del foreground si spegne: un hook che smette di scrivere
  `D`/`A` lascia il pane in Running. `cmdline=` in `C` è obbligatorio.
- `foreground_changed` (`tracker.rs`) scarta i record transitori quando il primo piano passa da un comando a nessuno
  dopo uno status (causa di ICH-471).

## Pane, layout e mini

- `pane_frame_style` di default è `titles`. Fuori da `full`, `pane_content_offset` toglie 1 colonna (e 1 riga) a ogni
  pane che non tocca il bordo destro (o in basso), anche borderless: il rail `size=32` ha 31 colonne, un pane `size=4`
  ne ha 3.
- `ToggleBars`/`HideBars` non nascondono il rail: una «bar» è solo un pane a tutta larghezza in alto o in basso
  (`tab/mod.rs` `bar_pane_ids`). Il resize non sposta il bordo di un pane con `size` fisso; non esiste un'API per una
  larghezza esatta (passi di `RESIZE_PERCENT` = 5%).
- `set_self_collapsed(bool)` è un self command senza permessi; espandendo torna alla geometria del layout. Un pane
  collassato non riceve mai `Visible(false)`: trattalo come hidden. `PaneInfo` non porta le opzioni alias.
- In modalità mini la sessione si salva con tab vuoti (corretto nel fork, zellij#6046). Un pane collassato torna nel
  posto sbagliato dopo uno split, un pane nuovo (con o senza direzione) o una chiusura: conserva il posto del layout
  completo, gli altri pane vengono risolti senza di lui, e al ricalcolo il solver li ordina per colonna di partenza
  con i pareggi decisi dall'ordine di una `HashMap` (`pane_resizer.rs`, `spans_in_boundary`). Finché il tab ha lo
  swap layout `BASE` non damaged, il relayout rimette tutto a posto. Bug upstream, corretto in `dist` del fork e
  proposto come zellij#6102 (ICH-678); l'esito sul codice vecchio è casuale, quindi un test lo ripete per i due ordini
  dei `set_self_collapsed` della rail e della mini. Rimedio senza fix: tab nuovo.
- `zellij action list-panes` non elenca i pane plugin non selezionabili (rail e mini): la loro posizione si ricava da
  quella dei terminali o dallo schermo (` RADAR` a colonna 0).
- Il parser KDL conserva i nodi `/-` nella formattazione, non nell'albero. Zellij legge prima le proprietà del nodo
  `plugin`, poi i figli `mini`, che prevalgono; `mini "true"` come figlio è attivo, `mini="true"` come proprietà
  conserva le virgolette (ICH-523). Il plugin accoppia rail e mini per tab (`pair_changed`), non per adiacenza.
- `switch_session_with_focus` usa `tab_position` 1-based (`go_to_tab` fa `saturating_sub(1)`).
- Ctrl-D in un tab con un solo pane chiude il tab.

## Sessioni, file e piattaforme

- Il socket ha un id di sessione (12 cifre esadecimali); nome → id sta in
  `$XDG_CACHE_HOME/zellij/contract_version_1/session_index.sqlite`.
- Su macOS Zellij ignora XDG per cache e dati: `~/Library/Caches/org.Zellij-Contributors.Zellij` e
  `~/Library/Application Support/org.Zellij-Contributors.Zellij`.
- In una HOME vuota procedura guidata desktop, release notes e tips coprono il pane e mangiano `write-chars`.
  L'harness scrive `desktop_integration.json` = `{"flags":["SetupNeverShow"]}` e passa `show_release_notes false` e
  `show_startup_tips false`. Su v0.46.0 una sessione nuova apre la card «Welcome to Zellij»: Escape la chiude.
- In Zellij 0.46 il tema `default` è truecolor; solo `ansi` e `classic` sono a indici. In `DEFAULT_STYLES`
  `frame_highlight.base` e `exit_code_error.emphasis_0` valgono tutti e due GOLD: non usarli per due ruoli diversi.
  Zellij legge orange da `text_unselected.emphasis_0` (ICH-623).
- `zellij-tile` 0.46.0 su crates.io = tag `v0.46.0` (`aedee21`).

## Agenti e OSC 7501

- OSC 7501: coppie separate da `:` (`state=working:app=x`); `msg` e `title` in base64. Una chiave oltre 16 byte scarta
  la sequenza.
- Claude Code (binario vero `/opt/claude-code/bin/claude`; `/usr/bin/claude` è un wrapper) emette OSC 7501 solo se il
  probe `OSC 7501 ; ?` riceve risposta. Il probe non parte con `CLAUDE_CODE_DISABLE_TERMINAL_TITLE`, in una sessione
  bg o su un terminale che stampa le sequenze sconosciute (VTE < 0.53). Nessun controllo su `TMUX` o `TERM_PROGRAM`.
- Claude Code 2.1.325 riscrive solo i record cambiati e sotto un multiplexer il titolo non anima: nessun evento
  quando nasce o finisce un subagente. Un grep nel binario (330 MB) dura oltre 100 s: usa `grep -a -o -b` e `dd`.
- pi 1.5.0 emette OSC 7501 da solo e riporta `blocked` solo con un dialogo aperto; una domanda nel testo arriva come
  `done`. Il `permission-gate.ts` dell'utente rifiuta senza dialogo: con pi il ◆ non si vede.
- Opencode scrive solo record figli senza root: conta nella propria sessione ma non nei peer (limite in `design.md`
  §9); la riga in una rail nascosta resta ferma.
- Zellij stesso è un producer: un client annidato (`zellij attach <altra sessione>` in un pane) scrive al pane lo
  stato aggregato della sua sessione come OSC 7501 `app=zellij`, dopo che la sonda dell'host risponde
  (`ProgramStatusSupport`; `zellij-client/src/host_status.rs`, `HOST_STATUS_APP`, regola `host_program_status` in
  `zellij-server/src/screen/attention.rs`). Zellij rifiuta solo l'attach alla sessione corrente
  (`src/commands.rs`). Il plugin legge `app=zellij` come `Kind::Remote`. Controllato sui sorgenti del fork, non dal
  vivo (ICH-693).
