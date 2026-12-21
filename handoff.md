# Handoff — prossima sessione

Aggiornato il 2026-12-21. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #53 (ICH-761, righe delle sessioni rientrate sotto il titolo con `session_tree`, frecce
  dei peer in accent, glifo `■` per servizi e sessioni remote), merge `4ad9942`. ICH-761 è Done.
- Nessuna issue in corso: nessun worktree di issue, nessun branch di issue (locale o remoto), nessuna PR aperta.
- Prossima in coda: ICH-786, poi ICH-753 e ICH-664 ([memory/piano.md](memory/piano.md)).
- ICH-680 è Blocked e aspetta il merge di zellij#6102.
- Ultima suite: la CI di `main` su `4ad9942` (run `50727957484`) alla chiusura era in corso. Sul branch: CI verde su
  `9c34d6e` (`checks`, `hermetic`, `msrv`, `test-macos`); in locale `CARGO_BUILD_JOBS=4 just ci` passa (956 test host,
  bats 18/18); e2e 39/39 su `1f6f6da`, prima della semplificazione, che non cambia i byte del rail.
- Produzione: sulla VPS il plugin e la CLI sono la build release di `main` `638ba11` (ICH-776 e ICH-777, dotfiles
  `f147d0f`), dal 2026-12-19. ICH-785 e ICH-761 cambiano il plugin: l'utente ha chiesto di mettere in produzione la
  build nuova dopo ICH-761 (regola 3, procedura in [memory/comandi.md](memory/comandi.md), «Produzione»).
  `/usr/local/bin/zellij` è la build di `dist` con il fix di ICH-678. Sul PC plugin e CLI restano vecchi finché non
  esegui lì `chezmoi git -- pull --ff-only` e `chezmoi apply ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md). Controlla
   l'esito della run `50727957484` su `main`; se è rossa, apri prima [memory/punti-aperti.md](memory/punti-aperti.md)
   e la sezione «Test ed e2e» di [memory/lezioni.md](memory/lezioni.md).
2. Chiedi all'utente se mettere ora in produzione la build release di `main` `4ad9942` (ICH-785 e ICH-761). Se sì,
   segui «Produzione» di [memory/comandi.md](memory/comandi.md) e aggiorna «Produzione» di
   [memory/ambiente.md](memory/ambiente.md).
3. Leggi ICH-786 per intero, fai il recall in Hindsight su ICH-786 e leggi le pagine «Decisions» e «Conventions». Poi
   proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-786
   ```

4. Poi segui la coda di [memory/piano.md](memory/piano.md): ICH-786 chiede una scelta dell'utente nel piano; prima di
   ICH-664 chiedi all'utente le decisioni della sezione sotto. Nella review lancia `review-gate.mjs status` sempre con
   `--repo ichelema/zj-radar` ([memory/lezioni.md](memory/lezioni.md), «Strumenti e sessione»).

## Decisioni che servono all'utente

- Messa in produzione della build con ICH-785 e ICH-761 (plugin cambiato dopo `638ba11`): rimandata dall'utente a
  dopo ICH-761, cioè adesso.
- ICH-786: come contare nell'header `N!` i peer in attesa.
- ICH-664: dove scrivere l'ADR (nella issue o in una cartella nuova di `docs/`) e su quale macchina lavorare, se serve
  il clone di zaag (`/Dati/Sviluppo/Progetti/Vendor/zaag` non esiste sulla VPS).
