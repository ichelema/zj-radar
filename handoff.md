# Handoff — prossima sessione

Aggiornato il 2026-12-12. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #39 (ICH-692, un agente idle di un peer conserva il segno del suo kind, ricordo per
  istanza nel plugin, senza fork), merge `9cf8faa`. Dopo il merge su `main` ci sono solo commit di memoria, di
  handoff e di metriche.
- Nessuna issue in corso: nessun worktree di issue, nessuna PR aperta su `ichelema/zj-radar`. Controlla con
  `git ls-remote --heads origin` che il branch remoto `improvments/ICH-692` non esista più: la sua eliminazione
  aspettava la risposta dell'utente a Blast Radius. Se esiste ancora, dillo all'utente: è già unito in `main`.
- Prossima in coda: ICH-679 (CI notturna rossa nel job `deny`), poi ICH-664 (pannello float)
  ([memory/piano.md](memory/piano.md)).
- ICH-680 è Blocked e aspetta il merge di zellij#6102 (fix di ICH-678 nel fork Zellij, `dist` `608bd1661`).
- Ultima suite: la CI della PR #39 su `040df80` è verde (run `48939799479`); la CI di `main` su `9cf8faa` (run
  `48940260407`) era in corso alla scrittura: controllala con `gh run view 48940260407 -R ichelema/zj-radar`.
  `just test-e2e` 36/36 su `040df80`. La CI notturna è rossa nel solo job `deny` (ultima run `48890606658` del
  2026-12-11): è ICH-679.
- Produzione: né ICH-691, né ICH-693, né ICH-692 sono installate. Sulla VPS il plugin è la build release di `main`
  `0ecb668` dal 2026-12-07. `/usr/local/bin/zellij` è dal 2026-12-08 la build di `dist` con il fix di ICH-678 (sha256
  `3125a878…`). Sul PC il plugin resta `4cf11a0` finché non esegui lì `chezmoi git -- pull --ff-only` e
  `chezmoi apply ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Leggi ICH-679 per intero, comprese le scelte dell'utente del 2026-12-08 e il criterio 4. Fai il recall in
   Hindsight su ICH-679 (job `deny`, `cargo deny`, advisory RustSec, `serde_json`, `url`, `libz-sys`,
   RUSTSEC-2026-0459, workflow notturno, step che apre la issue GitHub). Apri in `memory/ambiente.md` la sezione «CI»
   e in `memory/lezioni.md` le sezioni «Strumenti e sessione» e «Scelte di design chiuse».
3. Proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-679
   ```

## Decisioni che servono all'utente

- ICH-691, ICH-693 e ICH-692, messa in produzione: installare o no la build di `main` con le tre issue sulla VPS e nei
  dotfiles (regola 3).
- ICH-691, limite dei due client ([memory/punti-aperti.md](memory/punti-aperti.md)): aprire o no una issue. Il rail
  di un client che ha lasciato un tab ancora guardato da un altro client gira a `spinner_fps` per lo spinner di un
  peer, e a 1 Hz per il battito di un peer.
- ICH-693, seguiti ([memory/punti-aperti.md](memory/punti-aperti.md)): aprire o no una issue perché l'header `N!`
  conti anche i peer come il footer, e se provare dal vivo il doppio conteggio di un `zellij attach <peer>` annidato.
- ICH-692, seguiti ([memory/punti-aperti.md](memory/punti-aperti.md)): il finding #4 aperto (`track_commands true`)
  e due test host mancanti; aprire o no una issue.
- ICH-679, criterio 4, quando arriva il suo turno: lo step che apre la issue GitHub dopo un fallimento notturno va
  reso innocuo con le issue spente oppure sostituito (per esempio da un avviso altrove). La scelta è tua.
