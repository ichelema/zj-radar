# Handoff — prossima sessione

Aggiornato il 2026-12-12. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #37 (ICH-691, colori di stato e spinner animato sulle righe dei peer), merge `75cefdb`.
  Dopo il merge su `main` ci sono solo commit di memoria, di metriche e di handoff.
- Nessuna issue in corso: nessun worktree di issue, nessuna PR aperta su `ichelema/zj-radar`. Controlla con
  `git ls-remote --heads origin` che il branch remoto `improvments/ICH-691` non esista più: la sua eliminazione
  aspettava la risposta dell'utente a Blast Radius. Se esiste ancora, dillo all'utente: è già unito in `main`.
- Prossima in coda: ICH-693 (Backlog, `Feature`): footer e battito dell'header contano anche gli agenti dei peer con
  `session_tree true`. Poi ICH-692 (agente idle di un peer riconoscibile, probabile cambio nel fork Zellij), ICH-679
  (CI notturna rossa nel job `deny`) e ICH-664 (pannello float) ([memory/piano.md](memory/piano.md)).
- ICH-680 è Blocked e aspetta il merge di zellij#6102 (fix di ICH-678 nel fork Zellij, `dist` `608bd1661`).
- Ultima suite: la CI di `main` su `75cefdb` è verde (run `48923793351`). La CI notturna è rossa nel solo job `deny`
  (ultima run `48890606658` del 2026-12-11): è ICH-679, ora terza in coda.
- Produzione: ICH-691 non è installata. Sulla VPS il plugin è la build release di `main` `0ecb668` dal 2026-12-07.
  `/usr/local/bin/zellij` è dal 2026-12-08 la build di `dist` con il fix di ICH-678 (sha256 `3125a878…`). Sul PC il
  plugin resta `4cf11a0` finché non esegui lì `chezmoi git -- pull --ff-only` e
  `chezmoi apply ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Leggi ICH-693 per intero, comprese le sezioni «Decisioni aperte» e «Verifica». Fai il recall in Hindsight su ICH-693
   (`session_tree`, footer, battito dell'header, `sessions::reported`, `Sessions::badge`, `PluginRuntime::peer_spin`,
   `RenderedRail::peer_spin`, `arm_after_render`, `desired_cadence`). Apri in `memory/lezioni.md` le sezioni «Codice
   del plugin», «Test ed e2e» e la riga di ICH-691 in «Scelte di design chiuse», e in `memory/zellij.md` la sezione
   «Eventi e attention».
3. Proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-693
   ```

## Decisioni che servono all'utente

- ICH-693, unità del conteggio del footer: somma mista (conteggio locale di oggi per tab, più i conteggi dei peer per
  pane; proposta della issue) oppure regola unica (il footer è la somma delle righe di sessione; il footer locale
  cambia, per esempio un dev server non conta più).
- ICH-693, formato del footer: un totale solo (`3 working · 1 need you`, proposta della issue) oppure parte locale e
  totale distinti.
- ICH-693, costo del battito: il battito porta il timer a Fast (1 Hz) finché un agente di una qualunque sessione
  lavora e il rail è a schermo. Se il costo non va bene, la issue si riduce al solo footer.
- ICH-691, messa in produzione: installare o no la build di `main` con ICH-691 sulla VPS e nei dotfiles (regola 3).
- ICH-691, limite dei due client ([memory/punti-aperti.md](memory/punti-aperti.md)): aprire o no una issue. Il rail
  di un client che ha lasciato un tab ancora guardato da un altro client gira a `spinner_fps` per lo spinner di un
  peer.
- ICH-679, criterio 4, quando arriva il suo turno: lo step che apre la issue GitHub dopo un fallimento notturno va
  reso innocuo con le issue spente oppure sostituito (per esempio da un avviso altrove). La scelta è tua.
