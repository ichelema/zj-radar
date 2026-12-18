# Handoff — prossima sessione

Aggiornato il 2026-12-18. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #48 (ICH-776, un client che si stacca prima del settle dei suoi mini non lascia più tab
  senza rail), merge `ff946dd`. ICH-776 è Done.
- Nessuna issue in corso: nessun worktree di issue, nessun branch locale di issue, nessuna PR aperta. Il branch remoto
  `bug/ICH-776` (`863e98c`, già nel merge) esiste ancora: la sua cancellazione è in coda in Blast Radius.
- Prossima in coda: ICH-777, poi ICH-761, ICH-753 e ICH-664 ([memory/piano.md](memory/piano.md)).
- ICH-680 è Blocked e aspetta il merge di zellij#6102.
- Ultima suite: la CI di `main` su `ff946dd` (run `50377568566`) alla chiusura aveva `checks` e `msrv` verdi e
  `test-macos` in coda. Sul branch la CI dell'ultimo commit `863e98c` era tutta verde, `test-macos` compreso.
  `just test-e2e` sul branch: 38/38.
- Produzione: sulla VPS il plugin e la CLI sono ancora la build release di `main` `d1bdd02` (ICH-766, dotfiles
  `41497e5`): ICH-776 non è in produzione. `/usr/local/bin/zellij` è la build di `dist` con il fix di ICH-678. Sul PC
  plugin e CLI restano vecchi finché non esegui lì `chezmoi git -- pull --ff-only` e
  `chezmoi apply ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.
- La VPS si è riavviata il 2026-12-18 alle 20:21 dopo un blocco per pressione di memoria
  ([memory/lezioni.md](memory/lezioni.md), «Strumenti e sessione»). Non ho controllato lo stato della sessione `Agent`
  dopo il riavvio (prima del riavvio i tab Notcurses e Tab #5 avevano solo il full rail).

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md). Controlla
   l'esito della run `50377568566` su `main`; se è rossa per un motivo diverso dal runner macOS, apri prima
   [memory/punti-aperti.md](memory/punti-aperti.md) e la sezione «Test ed e2e» di [memory/lezioni.md](memory/lezioni.md).
2. Leggi ICH-777 per intero, fai il recall in Hindsight su ICH-777 e leggi le pagine «Decisions» e «Conventions». Poi
   proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-777
   ```

3. Dopo ICH-777 vengono ICH-761, ICH-753 e poi ICH-664. Prima di ICH-664 chiedi all'utente le decisioni della sezione
   sotto.

## Decisioni che servono all'utente

- Mettere in produzione ICH-776 (wasm e CLI sulla VPS, poi i dotfiles): solo su richiesta, procedura in
  [memory/ambiente.md](memory/ambiente.md).
- Branch remoto `bug/ICH-776`: approvare o scartare la cancellazione in coda in Blast Radius.
- ICH-664: dove scrivere l'ADR (nella issue o in una cartella nuova di `docs/`) e su quale macchina lavorare, se serve
  il clone di zaag (`/Dati/Sviluppo/Progetti/Vendor/zaag` non esiste sulla VPS).
- Seguiti senza issue in [memory/punti-aperti.md](memory/punti-aperti.md): ICH-766 (palette del mini persa prima
  della grant), ICH-752 (retry dell'anteprima, patch Zellij per la posizione dei tab), ICH-749, ICH-701, ICH-691,
  ICH-693, ICH-692, e l'avviso SC2337 che fa fallire `test-bash` sulla VPS. Aprire o no una issue.
