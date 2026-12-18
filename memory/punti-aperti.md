# Punti aperti

Seguiti possibili, finding lasciati aperti e difetti sospetti che non sono issue. Quando un punto diventa una issue o
si chiude, rimuovi la sua voce. Una issue nuova parte solo con la conferma dell'utente (regola 10).

## Seguiti delle issue

- **ICH-766** (fuori perimetro, scelta dell'utente del 2026-12-17). Un rail che riceve la grant tardi perde anche la
  palette e il modo di input del primo `ModeUpdate`: il mini resta con i colori di default fino a un cambio di modo o
  di tab, o al load di un altro plugin. Nessuna API del plugin chiede un `ModeUpdate` ([zellij.md](zellij.md)); una
  strada è una patch al fork Zellij (`ModeUpdate` rimandato alla grant). Non provato dal vivo quanto si vede la
  differenza con il tema di default. La stessa patch chiuderebbe anche il ritardo del nome di ICH-777.
- **ICH-777** (fuori perimetro). Una patch al fork Zellij che sveglia `PeerAttentionService` alla rinomina toglierebbe
  il ritardo dello snapshot (fino a uno scan): oggi un mini con la grant in quella finestra mostra il nome vecchio
  fino al push successivo. Due difetti notati durante il lavoro, non aperti come issue:
  - un'anteprima chiesta mentre il peer sta partendo torna `tabs=[]` senza errore: il full rail resta con `▾ <peer>`
    senza tab, e il mini con il titolo del peer senza righe, fino a un reveal (visto dal vivo il 2026-12-18);
  - nel mini la sessione corrente si distingue dai peer solo per il colore.
- **ICH-752** (scelta dell'utente del 2026-12-15: niente issue per ora). Il numero del tab di un peer nel mini viene
  solo dall'anteprima. Due seguiti restano possibili.
  - (B) Dopo un'anteprima fallita, una nuova richiesta alla push successiva, al massimo 2 tentativi. Allarga la
    quarta eccezione push-driven: regola 1, 6 file di documentazione.
  - (C) Patch al fork Zellij perché ogni item porti la posizione del suo tab (`AttentionItem.tab_position`), oppure
    la push porti la lista ordinata dei tab. Va proposta upstream e serve un bump di `zellij-tile` (oggi
    `=0.46.0`). È l'unica strada al numero sempre giusto: oggi chiudere o spostare un tab senza agenti nel peer non
    manda push, e il numero resta vecchio fino al reveal successivo. Verificato sul sorgente di `dist` da due
    analisi indipendenti.

  Non provato dal vivo il toggle con un manifest in ritardo (`previews_owed`), coperto solo dai test host. Il mini
  con le sessioni ha un e2e e una prova dal vivo da ICH-766.
- **ICH-749**: test suggeriti dalla review e non scritti: lo stop alla prima sezione che non entra (peer sopra con
  albero tagliato), la precedenza delle card locali sul peer con `spare` per una sola sezione, la striscia `+N idle`
  con almeno due card e la linea, il passaggio dalla striscia a tutti i tab. Colore provato dal vivo solo con il
  tema di default (linea `72;72;72`, linea tra le sessioni `123;123;123`): non con un tema chiaro né senza RGB, né
  dove `rail_bg` è lontano da `text_background`. L'e2e non controlla la linea.
- **ICH-702**: l'e2e non controlla il colore della riga corrente del badge (solo i test host e la prova dal vivo del
  2026-12-12). Lo stato Error del tab attivo non si vede dal vivo, perché Zellij segna subito come visto l'errore di un
  pane a schermo: lo coprono solo i test host. La corrente compressa (`▸`) con il tab Pending è provata solo dal
  probe della review, non da un test del repository.
- **ICH-701**: con molte sessioni le linee tra le sessioni, riservate come i titoli, tolgono righe alle card locali e
  al footer: in `compact` a 20 righe, con 8 peer compressi, non resta nessuna card locale, mentre su `main` restavano
  tutte (candidato della review confutato perché conforme al criterio 3 e al piano). È una scelta di prodotto da
  proporre all'utente, vicina al difetto sospetto «le card locali scendono». Non provate dal vivo la resa della linea
  accanto al bordo `│` in un tema reale; l'e2e non controlla la linea.
- **ICH-679**: preesistente, da upstream: `listForRepo` dell'action restituisce anche le PR, quindi una PR aperta con il titolo
  «nightly failure: CI» riceverebbe il commento. Non controllato chi riceve l'email dei fallimenti schedulati.
- **ICH-692**: finding #4 LOW `PLAUSIBLE` lasciato aperto: con `track_commands true`, un agente lanciato come comando
  può arrivare come item Command dopo un Done visto e cancellare il kind ricordato. Il segno di un agente uscito
  mentre idle resta sulla shell finché Zellij non manda un item Command (limite accettato, scritto nelle docs).
  Mancano due test host: il ricordo raccolto con `session_tree` spento, e la catena `PeerSession::summary` →
  `Sessions::update_global` (i test di `sessions.rs` costruiscono `pane_kinds` a mano). Non provati dal vivo un peer
  senza client e un pane in un tab nascosto.
- **ICH-693**: il doppio conteggio di un `zellij attach <peer>` annidato (limite documentato) è controllato solo sui
  sorgenti, non dal vivo. L'header `N!` conta solo i tab locali mentre il footer conta anche i peer: con un peer in
  attesa il footer dice `· 1 need you` e l'header non mostra `1!` (fuori perimetro della issue). Il battito dei peer
  è provato solo dai test host, non in e2e né dal vivo. Il limite dei due client di ICH-691 vale anche per il
  battito, a 1 Hz.
- **ICH-691**: limite dei due client, scritto in `docs/design.md`: `Event::Visible` vale per plugin id, quindi il rail
  di un client che ha lasciato un tab ancora guardato da un altro client resta «visibile» e gira a `spinner_fps` per
  lo spinner di un peer (vicino a ICH-479). Un rail più stretto di 10 colonne mostra le righe dei peer senza colore,
  e alla rivelazione di un rail può partire uno scatto del timer in più (limiti accettati). Il comando host dentro
  `render` è provato dal vivo solo su Zellij 0.47.0 (build `dist`). Mancano due test runtime: il passaggio Full →
  Eased nello stesso runtime, e un fire di frame dopo la fine di uno spinner locale che non ridisegna.
- **ICH-678**: il codice del fix (zellij#6102) l'ha controllato solo la sessione che lo ha scritto: niente review
  (scelta dell'utente). In `dist` convivono due registrazioni dei posti dei pane accanto ai collassati (#6046 e
  #6102): si possono unificare quando le due PR sono decise upstream. `dist` è indietro di 12 commit su
  `upstream/main` (DevTools, upgrade delle dipendenze, cambi all'API dei plugin): il merge separato di upstream è da
  fare, con una prova del plugin zj-radar. Il pareggio in `spans_in_boundary` resta casuale per gli altri pane.
- **ICH-670**: l'e2e copre l'attach di un client, non il cambio sessione; l'e2e del lampo è probabilistico e non vede
  il mini. `scripts/funnel.sh` cerca `needs permission` come segno di rail ferma prima del grant: ora il warning
  compare solo dopo circa 4 s. Un mini che non riceve mai `grant-ready` resta sulla faccia neutra, senza diagnostica.
- **ICH-660**: Slow si arma per l'età di un task anche dove non si vede (rail sotto 20 colonne, righe compatte o
  ripiegate, task dietro `┊ +N more`): LOW lasciato aperto. Tag fermo a `59m` se l'ultimo lavoro Fast finisce
  nel secondo prima di 1h (clausola di render di `timer`, vale anche per i tag di attesa). Le immagini in
  `docs/media/` (`hero.gif`, screenshot) possono mostrare ancora `─ earlier ─`.
- **ICH-655**: e2e non eseguito. I fold scelti in una sessione non passano alla sessione in cui il client entra
  (servirebbe stato condiviso fra sessioni o persistenza).
- **ICH-657**: e2e non rilanciato dopo i fix della review. Un pane di un tab ripiegato in `+N idle` fa ancora repaint
  al cambio di titolo (limite accettato). I titoli dei peer restano vecchi fino all'anteprima successiva: un pane
  chiuso resta come riga idle fantasma. Con molti tab idle la rail può ripiegarli tutti in `+N idle` anche se prima
  entravano. I pane soppressi (edit dello scrollback) compaiono in locale ma non nell'anteprima dei peer.
- **ICH-656**: e2e del ripiego sul titolo; titolo con `✳` doppio (mark del tipo più glifo di Claude nel titolo).
- **ICH-649**: test del reveal da manifest (`manifest_reveals`) e della rail senza grant; e2e del click su un tab idle
  del peer; un tab chiuso nel peer resta visibile fino all'espansione o al reveal successivo (limite documentato).
- **ICH-648**: e2e del fold fra rail; stato di fold per i tab nuovi (un tab nuovo dopo il click parte dai default);
  due click nello stesso millisecondo da rail diverse.
- **ICH-623**: `demo/banner.sh` usa ANSI-16 fissi per la legenda (l'utente: non serve); e2e dark/light escluso
  dall'utente.
- **ICH-524**: `has_rail` vero anche per un pane radar `file:` solo floating (LOW lasciato aperto). Due definizioni di
  «ha un mini»: `add_mini` per adiacenza, il conteggio per tab; con `rail, children, mini` in una regione marker
  `add_mini` aggiunge un secondo mini.
- **ICH-523**: nessuna diagnostica per un KDL non analizzabile (LOW lasciato aperto).
- **ICH-522**: corsa residua rara su `permissions.kdl`; un mini ricaricato sul posto resta senza segnale fino a un tab
  nuovo.
- **ICH-494**: stato mini condiviso per i tab nuovi; verbi espliciti `sidebar-mini`/`sidebar-full`.
- **ICH-491**: fish (`conf.d`), marker indentati non riconosciuti, release con `setup shell`.
- **ICH-437**: `run` avvisa del prompt pendente solo nel run che scrive il grant; `session_is_live` conta anche le
  sessioni EXITED resuscitabili.

## Difetti sospetti

- In una sessione senza grant con più tab, il full rail di un tab non visitato trattiene ogni pipe CLI finché non si
  risponde anche lì (controllato dal vivo, preesistente, vale anche con un solo rail).
- Con `session_tree true` le card locali scendono quando crescono gli alberi dei peer che ordinano prima (punto di
  prodotto).
- Il test CLI `checksum_mismatch_refuses_to_install_the_wasm` fallisce se `TMPDIR` sta sotto un path che contiene
  `zj_radar`.
- `run_print_cmd_emits_session_scoped_zellij_invocation` (`cli_run.rs`) non isola PATH né `XDG_CACHE_HOME`: chiama il
  vero `zellij list-sessions` e legge il vero `permissions.kdl` (sola lettura).
- `BgTasks.waiting` è sempre false in produzione: solo i test di render lo mettono a true.
- `shellcheck` 0.12.0 della VPS segnala SC2337 in `demo/record.sh` riga 29 (`rustup target list --installed | grep
  -q`): `just ci` fallisce in `test-bash` sulla VPS prima di bats, non in CI. Preesistente, visto con ICH-776.

## Fuori dal repository

- Keybind `sidebar-toggle` nei dotfiles dell'utente: solo su richiesta.
