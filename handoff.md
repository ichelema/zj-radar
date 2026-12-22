# Handoff — prossima sessione

Aggiornato il 2026-12-22. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #55 (ICH-753, chiave `min_spinner_fps` per lo spinner rallentato), merge `edd9aea`.
  ICH-753 è Done.
- Nessuna issue in corso: nessun worktree di issue, nessun branch di issue (locale o remoto), nessuna PR aperta.
- Prossima in coda: ICH-664, l'ultima della coda ([memory/piano.md](memory/piano.md)).
- ICH-680 è Blocked e aspetta il merge di zellij#6102.
- Ultima suite: la CI di `main` su `edd9aea` (run `50936580977`) era in corso alla chiusura. `test-macos` può restare
  senza runner ([memory/ambiente.md](memory/ambiente.md), «CI»). Sul branch, `5baa01d`: `checks`, `hermetic` e `msrv`
  verdi, `test-macos` annullato per mancanza di runner (verde su `c2c0fe6`); in locale `CARGO_BUILD_JOBS=4 just ci`
  passa (968 test host, bats 18/18) ed e2e 39/39.
- Produzione: sulla VPS il plugin e la CLI sono la build release di `main` `3088526`, senza ICH-753, dal 2026-12-21
  (dotfiles `bdf1384`). Sul PC plugin e CLI restano vecchi finché non esegui lì
  `chezmoi git -- pull --ff-only` e `chezmoi apply ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md). Controlla la
   run `50936580977`: se `test-macos` è `cancelled` senza runner, rilancia con
   `gh run rerun 50936580977 --failed -R ichelema/zj-radar`.
2. Chiedi all'utente le decisioni della sezione sotto. Leggi ICH-664 per intero, fai il recall in Hindsight su ICH-664
   e leggi le pagine «Decisions» e «Conventions». Poi proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-664
   ```

3. Lancia l'e2e sempre con lo stdin chiuso, `env -u HISTFILE just test-e2e < /dev/null`
   ([memory/lezioni.md](memory/lezioni.md), «Test ed e2e»). Nella review lancia `review-gate.mjs status` sempre con
   `--repo ichelema/zj-radar` (stesso file, «Strumenti e sessione»).

## Decisioni che servono all'utente

- ICH-664: dove scrivere l'ADR (nella issue o in una cartella nuova di `docs/`) e su quale macchina lavorare, se serve
  il clone di zaag (`/Dati/Sviluppo/Progetti/Vendor/zaag` non esiste sulla VPS).
- Harness e2e: aprire una issue per lo stdin non chiuso di `ZellijSession::action_within`? La voce è in
  [memory/punti-aperti.md](memory/punti-aperti.md), «Difetti sospetti».
- Produzione: mettere in produzione `main` con ICH-753? Parte solo su richiesta (regola 3).
