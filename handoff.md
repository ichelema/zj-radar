# Handoff — prossima sessione

Aggiornato il 2026-12-21. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #50 (ICH-787, `demo/record.sh` sceglie la build senza la race di `grep -q` con
  `pipefail`), merge `a474d6d`. ICH-787 è Done.
- Nessuna issue in corso: nessun worktree di issue, nessun branch di issue (locale o remoto), nessuna PR aperta.
- Prossima in coda: ICH-788, poi ICH-785, ICH-761, ICH-786, ICH-753 e ICH-664 ([memory/piano.md](memory/piano.md)).
- ICH-680 è Blocked e aspetta il merge di zellij#6102.
- Ultima suite: la CI di `main` su `a474d6d` (run `50706581105`) alla chiusura era in corso. Sul branch: CI verde su
  `aeac218` (`checks`, `hermetic`, `msrv`, `test-macos`); in locale `CARGO_BUILD_JOBS=4 just ci` passa (943 test host,
  bats 18/18). e2e non eseguito: il plugin non è cambiato.
- Produzione: sulla VPS il plugin e la CLI sono la build release di `main` `638ba11` (ICH-776 e ICH-777, dotfiles
  `f147d0f`), dal 2026-12-19. ICH-787 tocca solo `demo/record.sh`: non serve una build nuova.
  `/usr/local/bin/zellij` è la build di `dist` con il fix di ICH-678. Sul PC plugin e CLI restano vecchi finché non
  esegui lì `chezmoi git -- pull --ff-only` e `chezmoi apply ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md). Controlla
   l'esito della run `50706581105` su `main`; se è rossa, apri prima [memory/punti-aperti.md](memory/punti-aperti.md)
   e la sezione «Test ed e2e» di [memory/lezioni.md](memory/lezioni.md).
2. Leggi ICH-788 per intero, fai il recall in Hindsight su ICH-788 e leggi le pagine «Decisions» e «Conventions». Poi
   proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-788
   ```

3. Poi segui la coda di [memory/piano.md](memory/piano.md). ICH-785 e ICH-786 chiedono una scelta dell'utente nel
   piano. Prima di ICH-664 chiedi all'utente le decisioni della sezione sotto. Nella review lancia
   `review-gate.mjs status` sempre con `--repo ichelema/zj-radar` ([memory/lezioni.md](memory/lezioni.md),
   «Strumenti e sessione»).

## Decisioni che servono all'utente

- ICH-664: dove scrivere l'ADR (nella issue o in una cartella nuova di `docs/`) e su quale macchina lavorare, se serve
  il clone di zaag (`/Dati/Sviluppo/Progetti/Vendor/zaag` non esiste sulla VPS).
