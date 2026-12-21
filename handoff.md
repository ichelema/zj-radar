# Handoff — prossima sessione

Aggiornato il 2026-12-21. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #54 (ICH-786, il badge `N!` dell'header conta lo stesso totale del footer, peer in
  attesa compresi), merge `bcd5958`. ICH-786 è Done.
- Nessuna issue in corso: nessun worktree di issue, nessun branch di issue (locale o remoto), nessuna PR aperta.
- Prossima in coda: ICH-753, poi ICH-664 ([memory/piano.md](memory/piano.md)).
- ICH-680 è Blocked e aspetta il merge di zellij#6102.
- Ultima suite: la CI di `main` su `bcd5958` (run `50734160046`) è verde. Sul branch: CI verde su `39f860a`; in
  locale `CARGO_BUILD_JOBS=4 just ci` passa (959 test host, bats 18/18); e2e 39/39 su `f51449f`, i commit dopo
  toccano solo test e doc.
- Produzione: sulla VPS il plugin e la CLI sono la build release di `main` `4ad9942` (ICH-785 e ICH-761), dal
  2026-12-21: non contiene ICH-786. Sul PC plugin e CLI restano vecchi finché non esegui lì
  `chezmoi git -- pull --ff-only` e `chezmoi apply ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Leggi ICH-753 per intero, fai il recall in Hindsight su ICH-753 e leggi le pagine «Decisions» e «Conventions». Le
   scelte dell'utente del 2026-12-15 sono nella riga di ICH-753 di [memory/piano.md](memory/piano.md). Poi proponi il
   comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-753
   ```

3. Poi segui la coda di [memory/piano.md](memory/piano.md): prima di ICH-664 chiedi all'utente le decisioni della
   sezione sotto. Nella review lancia `review-gate.mjs status` sempre con `--repo ichelema/zj-radar`
   ([memory/lezioni.md](memory/lezioni.md), «Strumenti e sessione»).

## Decisioni che servono all'utente

- ICH-664: dove scrivere l'ADR (nella issue o in una cartella nuova di `docs/`) e su quale macchina lavorare, se serve
  il clone di zaag (`/Dati/Sviluppo/Progetti/Vendor/zaag` non esiste sulla VPS).
- Messa in produzione della build con ICH-786 (`main` `bcd5958`): solo su tua richiesta (regola 3).
