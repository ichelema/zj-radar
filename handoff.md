# Handoff — prossima sessione

Aggiornato il 2026-12-12. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #38 (ICH-693, footer e battito dell'header contano anche gli agenti dei peer con
  `session_tree true`), merge `06f031e`. Dopo il merge su `main` ci sono solo commit di memoria, di handoff e di
  metriche.
- Nessuna issue in corso: nessun worktree di issue, nessuna PR aperta su `ichelema/zj-radar`. Controlla con
  `git ls-remote --heads origin` che il branch remoto `improvments/ICH-693` non esista più: la sua eliminazione
  aspettava la risposta dell'utente a Blast Radius. Se esiste ancora, dillo all'utente: è già unito in `main`.
- Prossima in coda: ICH-692 (Backlog, «Albero dei peer: un agente idle conserva il segno del suo kind»): Zellij non
  manda `app` per un pane idle, probabile cambio nel fork `dist`. Poi ICH-679 (CI notturna rossa nel job `deny`) e
  ICH-664 (pannello float) ([memory/piano.md](memory/piano.md)).
- ICH-680 è Blocked e aspetta il merge di zellij#6102 (fix di ICH-678 nel fork Zellij, `dist` `608bd1661`).
- Ultima suite: la CI di `main` su `06f031e` è verde (run `48933799737`). La CI notturna è rossa nel solo job `deny`
  (ultima run `48890606658` del 2026-12-11): è ICH-679.
- Produzione: né ICH-691 né ICH-693 sono installate. Sulla VPS il plugin è la build release di `main` `0ecb668` dal
  2026-12-07. `/usr/local/bin/zellij` è dal 2026-12-08 la build di `dist` con il fix di ICH-678 (sha256
  `3125a878…`). Sul PC il plugin resta `4cf11a0` finché non esegui lì `chezmoi git -- pull --ff-only` e
  `chezmoi apply ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Leggi ICH-692 per intero, comprese le decisioni aperte (fonte del dato dell'agente idle: fork, memoria nel plugin
   o tutte e due). Fai il recall in Hindsight su ICH-692 (agente idle di un peer, `detail.app`, `session_attention` in
   `zellij-server/src/attention/tracker.rs`, `PeerSession::summary`, `kind_for_app`, fork `dist`). Apri in
   `memory/lezioni.md` le sezioni «Codice del plugin», «Test ed e2e» e le righe di ICH-691 e ICH-693 in «Scelte di
   design chiuse», in `memory/zellij.md` le sezioni «Eventi e attention» e «Agenti e OSC 7501», e in
   `memory/ambiente.md` le parti sul fork Zellij e sulla build per la VPS.
3. Proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-692
   ```

## Decisioni che servono all'utente

- ICH-691 e ICH-693, messa in produzione: installare o no la build di `main` con le due issue sulla VPS e nei
  dotfiles (regola 3).
- ICH-691, limite dei due client ([memory/punti-aperti.md](memory/punti-aperti.md)): aprire o no una issue. Il rail
  di un client che ha lasciato un tab ancora guardato da un altro client gira a `spinner_fps` per lo spinner di un
  peer, e a 1 Hz per il battito di un peer.
- ICH-693, seguiti ([memory/punti-aperti.md](memory/punti-aperti.md)): aprire o no una issue perché l'header `N!`
  conti anche i peer come il footer, e se provare dal vivo il doppio conteggio di un `zellij attach <peer>` annidato
  (oggi limite documentato, controllato solo sui sorgenti).
- ICH-679, criterio 4, quando arriva il suo turno: lo step che apre la issue GitHub dopo un fallimento notturno va
  reso innocuo con le issue spente oppure sostituito (per esempio da un avviso altrove). La scelta è tua.
