# Handoff — prossima sessione

Aggiornato il 2026-12-17. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #47 (ICH-766, il mini rail mostra l'albero delle sessioni subito dopo la grant), merge
  `d1bdd02`. ICH-766 è Done.
- Nessuna issue in corso: nessun worktree di issue, nessun branch di issue, nessuna PR aperta.
- Prossima in coda: ICH-776, poi ICH-777, ICH-761, ICH-753 e ICH-664 ([memory/piano.md](memory/piano.md)).
- Sessione `Agent` sulla VPS: il 2026-12-18 era divisa tra full e mini (ICH-776); chiusi i mini di Notcurses e Tab #5
  (`plugin_4`, `plugin_31`), quei due tab hanno solo il full rail fino a quando non li riapri.
- ICH-680 è Blocked e aspetta il merge di zellij#6102.
- Ultima suite: la CI di `main` su `d1bdd02` (run `50167243841`) era in coda alla chiusura della sessione. Sul branch
  la CI era verde salvo `test-macos`, annullato perché GitHub non ha assegnato il runner. Ultima CI verde su `main`:
  `83b8f0f` (run `50048018359`).
- Produzione: sulla VPS il plugin e la CLI sono la build release di `main` `d1bdd02` (ICH-766, dotfiles `41497e5`).
  `/usr/local/bin/zellij` è la build di `dist` con il fix di ICH-678. Le sessioni Zellij aperte usano il plugin
  vecchio fino al riavvio. Sul PC plugin e CLI restano vecchi finché non esegui lì `chezmoi git -- pull --ff-only` e
  `chezmoi apply ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md). Controlla
   l'esito della run `50167243841` su `main`; se è rossa per un motivo diverso dal runner macOS, apri prima
   [memory/punti-aperti.md](memory/punti-aperti.md) e la sezione «Test ed e2e» di [memory/lezioni.md](memory/lezioni.md).
2. Leggi ICH-776 per intero (causa radice e riproduzione sono nella issue), fai il recall in Hindsight su ICH-776 e
   leggi le pagine «Decisions» e «Conventions». Poi proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-776
   ```

3. Dopo ICH-776 vengono ICH-777, ICH-761, ICH-753 e poi ICH-664. Prima di ICH-664 chiedi all'utente le decisioni della
   sezione sotto.

## Decisioni che servono all'utente

- ICH-664: dove scrivere l'ADR (nella issue o in una cartella nuova di `docs/`) e su quale macchina lavorare, se serve
  il clone di zaag (`/Dati/Sviluppo/Progetti/Vendor/zaag` non esiste sulla VPS).
- Seguiti senza issue in [memory/punti-aperti.md](memory/punti-aperti.md): ICH-766 (palette del mini persa prima
  della grant), ICH-752 (retry dell'anteprima, patch Zellij per la posizione dei tab), ICH-749, ICH-701, ICH-691,
  ICH-693, ICH-692. Aprire o no una issue.
