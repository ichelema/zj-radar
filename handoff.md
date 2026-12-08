# Handoff — prossima sessione

Aggiornato il 2026-12-08. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #36 (ICH-678, docs del pane collassato fuori posto), merge `fb2cb48`. Dopo il merge su
  `main` ci sono solo commit di memoria, di metriche e di handoff.
- Nessuna issue in corso: nessun worktree di issue, nessun branch oltre `main`, nessuna PR aperta su
  `ichelema/zj-radar`.
- ICH-678 è Done. Il fix sta nel fork Zellij: `dist` `608bd1661` (più `38ea613d0`, CHANGELOG) e la PR upstream
  zellij#6102, aperta. Il seguito ICH-680 è Blocked e aspetta il merge di zellij#6102.
- Prossima in coda: ICH-679 (Backlog, `Bug`): la CI notturna di `main` fallisce nel job `deny` per 5 advisory RustSec,
  e lo step che apre la issue GitHub fallisce perché le issue sono spente. Dopo ICH-679 viene ICH-664
  ([memory/piano.md](memory/piano.md)).
- Ultima suite: la CI di `main` su `fb2cb48` è verde (run `48014981667`). La CI notturna è rossa per ICH-679.
- Produzione sulla VPS: il plugin è la build release di `main` `0ecb668` dal 2026-12-07 (ICH-678 non cambia il
  plugin). `/usr/local/bin/zellij` è dal 2026-12-08 la build di `dist` con il fix di ICH-678 (sha256 `3125a878…`). Le
  sessioni Zellij aperte prima di quell'ora usano il server vecchio fino al riavvio. Sul PC il plugin resta `4cf11a0`
  finché non esegui lì `chezmoi git -- pull --ff-only` e
  `chezmoi apply ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Leggi ICH-679 per intero e fai il recall in Hindsight su ICH-679 (cargo-deny, `deny.toml`, RUSTSEC-2026-0459,
   `serde_json`, `url`, `libz-sys`, `.github/actions/nightly-failure-issue`). Apri `memory/comandi.md`, sezione
   «Strumenti» (`cargo-deny` non è installato: binario della release nello scratchpad).
3. Proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-679
   ```

## Decisioni che servono all'utente

- ICH-679, criterio 4: lo step che apre la issue GitHub dopo un fallimento notturno va reso innocuo con le issue spente
  oppure sostituito (per esempio da un avviso altrove). La scelta è tua.
