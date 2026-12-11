# Handoff — prossima sessione

Aggiornato il 2026-12-11. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #36 (ICH-678, docs del pane collassato fuori posto), merge `fb2cb48`. Dopo il merge su
  `main` ci sono solo commit di memoria, di metriche e di handoff.
- Nessuna issue in corso: nessun worktree di issue, nessun branch oltre `main`, nessuna PR aperta su
  `ichelema/zj-radar`.
- Prossima in coda: ICH-691 (Backlog, `Feature`): colori di stato e spinner animato sulle righe dei peer con
  `session_tree true`. Poi ICH-693 (footer e battito dell'header contano anche i peer) e ICH-692 (agente idle di un
  peer riconoscibile, probabile cambio nel fork Zellij). Scelta dell'utente dell'11 dicembre 2026: le tre issue
  passano davanti a ICH-679 e a ICH-664 ([memory/piano.md](memory/piano.md)).
- Le tre issue nascono da una verifica dell'11 dicembre 2026: il rail mostra già lo stato degli agenti dei peer;
  mancano colori, animazione, segno dell'agente idle e conteggi globali. La sezione «Verifica» di ogni issue riporta i
  fatti controllati.
- ICH-680 è Blocked e aspetta il merge di zellij#6102 (fix di ICH-678 nel fork Zellij, `dist` `608bd1661`).
- Ultima suite: la CI di `main` su `fb2cb48` è verde (run `48014981667`). La CI notturna è rossa nel solo job `deny`
  (ultima run `48652891615` del 2026-12-10): è ICH-679, ora quarta in coda.
- Produzione sulla VPS: il plugin è la build release di `main` `0ecb668` dal 2026-12-07. `/usr/local/bin/zellij` è dal
  2026-12-08 la build di `dist` con il fix di ICH-678 (sha256 `3125a878…`). Sul PC il plugin resta `4cf11a0` finché non
  esegui lì `chezmoi git -- pull --ff-only` e
  `chezmoi apply ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Leggi ICH-691 per intero, comprese le sezioni «Decisioni aperte» e «Verifica». Fai il recall in Hindsight su ICH-691
   (`session_tree`, albero dei peer, `render_peer_children`, `spin_glyph`, `desired_cadence`, `needs_fast_ticks`,
   `current_render_key`, `Sessions::badge`). Apri in `memory/lezioni.md` le sezioni «Codice del plugin» e «Test ed
   e2e», e in `memory/zellij.md` la sezione «Eventi e attention».
3. Proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-691
   ```

## Decisioni che servono all'utente

- ICH-691, velocità dello spinner dei peer: velocità piena (`spinner_fps`) oppure un frame per tick (1 Hz, proposta
  della issue). La velocità piena ridisegna il rail più volte al secondo finché un agente di una qualunque sessione
  lavora.
- ICH-691, colore del testo delle righe dei peer: tutta l'etichetta nel colore di stato, come in locale (proposta
  della issue), oppure solo il glifo.
- ICH-679, criterio 4, quando arriva il suo turno: lo step che apre la issue GitHub dopo un fallimento notturno va
  reso innocuo con le issue spente oppure sostituito (per esempio da un avviso altrove). La scelta è tua.
