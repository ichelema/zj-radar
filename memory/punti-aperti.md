# Punti aperti

Seguiti possibili, finding lasciati aperti e difetti sospetti che non sono issue. Quando un punto diventa una issue o
si chiude, rimuovi la sua voce. Una issue nuova parte solo con la conferma dell'utente (regola 10).

## Seguiti delle issue

- **ICH-753**: `docs/configuration.md` e `docs/design.md` §6 spiegano la riga locale non a schermo solo con l'altezza
  del rail. Vale anche sul mini: un tab con un pane al lavoro e uno in attesa disegna `◆`, e il timer resta a
  `min_spinner_fps` con un frame identico (provato dalla review, stesso limite accettato). Nessun test di una riga
  locale rallentata sul mini (solo la prova dal vivo) né del passaggio a rallentata nello stesso runtime.
- **ICH-761**: senza rientro (`session_tree` spento o una sola sessione) la riga di tab locale e la riga `+N more`
  sforano ancora la larghezza a 0–2 colonne (`▌◆ `, `▌└ `): difetto preesistente, lasciato per non cambiare l'output
  senza titolo. Il rientro non è provato dal vivo (solo test host ed e2e 39/39, che non controlla le colonne). La
  linea tra i tab e quella tra le sessioni partono da colonna 0 e si distinguono solo per il colore.
- **ICH-785**: non provato dal vivo il nuovo tentativo con una sessione peer appena avviata (solo test host). Nessun
  test runtime del nuovo tentativo sul mini (passa dallo stesso `ask_previews`). Un peer che esce e rientra dallo scan
  (risposta oltre 700 ms) perde stato e tentativi e riparte da zero, come prima di ICH-785.
- **ICH-788**: il test `run_print_cmd_emits_session_scoped_zellij_invocation` non asserisce che `--config` punti sotto
  `XDG_DATA_HOME`: un `run` che ignorasse `dirs::data_dir()` passerebbe lo stesso. `interrupted_download_leaves_no_partial_wasm`
  non controlla su stderr il motivo del fallimento. Osservazioni della review, preesistenti.
- **ICH-787**: in `demo/record.sh` `"${cargo_flags[@]}"` con l'array vuoto e `set -u` dovrebbe fallire su bash < 4.4
  (bash 3.2 di macOS) senza `--release`: detto dal deep-reasoner, non provato. Lo script sceglie la build solo con
  `rustup` o `nix`: sulla VPS (Rust di pacman, senza `rustup`, `nix` e `vhs`) si ferma con «install the wasm32-wasip1
  target … or nix» anche se `cargo` compila il target.
- **ICH-777**: nel mini la sessione corrente si distingue dai peer solo per il colore (bassa priorità).
- **ICH-752**: non provato dal vivo il toggle con un manifest in ritardo (`previews_owed`), coperto solo dai test host.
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
  al footer: in `compact` a 20 righe, con 8 peer compressi, non resta nessuna card locale. L'utente il 2026-12-19 ha
  scelto di lasciarlo così ([lezioni.md](lezioni.md), «Scelte di design chiuse»). Non provate dal vivo la resa della linea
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
  sorgenti, non dal vivo; da ICH-786 vale anche per il badge `N!` dell'header. Il battito dei peer è provato solo
  dai test host, non in e2e né dal vivo. Il limite dei due client di ICH-691 vale anche per il battito, a 1 Hz.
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

- Harness e2e: `ZellijSession::action_within` (`crates/plugin/tests/e2e/harness.rs`) non chiude lo stdin del comando
  (`Stdio::null()`): con uno stdin aperto 4 test dei mini cadono con qualunque wasm. Trovato a ICH-753, proposto
  all'utente come issue, senza risposta. Per ora si lancia con `< /dev/null`.
- In una sessione senza grant con più tab, il full rail di un tab non visitato trattiene ogni pipe CLI finché non si
  risponde anche lì (controllato dal vivo, preesistente, vale anche con un solo rail).
- Con `session_tree true` le card locali scendono quando crescono gli alberi dei peer che ordinano prima (punto di
  prodotto).
- `BgTasks.waiting` è sempre false in produzione: solo i test di render lo mettono a true.
- `compute_sha256` (`crates/cli/src/setup/download.rs`) tratta un tool di hash che esce con errore come «nessun tool»:
  `verify_checksum` avverte e l'install prosegue senza controllo del digest. Provato a ICH-788 con un `sha256sum` che
  fa `exit 1`: `setup zellij --download` installa il wasm.

## Fuori dal repository

- Keybind `sidebar-toggle` nei dotfiles dell'utente: solo su richiesta.
