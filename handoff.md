# Handoff — prossima sessione

Aggiornato il 2026-12-19. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #49 (ICH-777, un mini che riceve la grant subito dopo una rinomina prende il nome nuovo
  della sessione), merge `638ba11`. ICH-777 è Done.
- Nessuna issue in corso: nessun worktree di issue, nessun branch locale di issue, nessuna PR aperta. Il branch remoto
  `bug/ICH-777` (`7eda75e`, già nel merge) esiste ancora: la sua cancellazione è in coda in Blast Radius.
- Prossima in coda: ICH-761, poi ICH-753 e ICH-664 ([memory/piano.md](memory/piano.md)).
- ICH-680 è Blocked e aspetta il merge di zellij#6102.
- Ultima suite: la CI di `main` su `638ba11` (run `50410102926`) alla chiusura era in coda. La run precedente su
  `ff946dd` ha `checks` e `msrv` verdi e `test-macos` annullato senza runner (caso noto). Sul branch: test host 942,
  clippy, fmt, `just test-e2e` 39/39, verifica dal vivo PASS.
- Produzione: sulla VPS il plugin e la CLI sono ancora la build release di `main` `d1bdd02` (ICH-766, dotfiles
  `41497e5`): ICH-776 e ICH-777 non sono in produzione. `/usr/local/bin/zellij` è la build di `dist` con il fix di
  ICH-678. Sul PC plugin e CLI restano vecchi finché non esegui lì `chezmoi git -- pull --ff-only` e
  `chezmoi apply ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md). Controlla
   l'esito della run `50410102926` su `main`; se è rossa per un motivo diverso dal runner macOS, apri prima
   [memory/punti-aperti.md](memory/punti-aperti.md) e la sezione «Test ed e2e» di [memory/lezioni.md](memory/lezioni.md).
2. Leggi ICH-761 per intero, fai il recall in Hindsight su ICH-761 e leggi le pagine «Decisions» e «Conventions». Poi
   proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-761
   ```

3. Dopo ICH-761 vengono ICH-753 e poi ICH-664. Prima di ICH-664 chiedi all'utente le decisioni della sezione sotto.

## Decisioni che servono all'utente

- Mettere in produzione ICH-776 e ICH-777 (wasm e CLI sulla VPS, poi i dotfiles): solo su richiesta, procedura in
  [memory/ambiente.md](memory/ambiente.md).
- Branch remoto `bug/ICH-777`: approvare o scartare la cancellazione in coda in Blast Radius.
- ICH-664: dove scrivere l'ADR (nella issue o in una cartella nuova di `docs/`) e su quale macchina lavorare, se serve
  il clone di zaag (`/Dati/Sviluppo/Progetti/Vendor/zaag` non esiste sulla VPS).
- Seguiti senza issue in [memory/punti-aperti.md](memory/punti-aperti.md): ICH-777 (patch Zellij che sveglia il
  servizio dei peer alla rinomina; anteprima vuota di un peer che sta partendo; sessione corrente del mini
  riconoscibile solo dal colore), ICH-766 (palette del mini persa prima della grant), ICH-752 (retry dell'anteprima,
  patch Zellij per la posizione dei tab), ICH-749, ICH-701, ICH-691, ICH-693, ICH-692, e l'avviso SC2337 che fa
  fallire `test-bash` sulla VPS. Aprire o no una issue.
