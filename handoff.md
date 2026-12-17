# Handoff — prossima sessione

Aggiornato il 2026-12-17. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #46 (ICH-752, il mini rail mostra le sessioni e i tab dei peer), merge `3c47344`. ICH-752
  è Done.
- Nessuna issue in corso: nessun worktree di issue, nessun branch di issue, nessuna PR aperta.
- Prossima in coda: ICH-766 (bug, priorità High), aperta il 2026-12-17. Il mini rail di ICH-752 non mostra sessioni e
  tab dei peer: il mini chiede la grant dopo il load e perde lo snapshot di `GlobalAttentionUpdate` e il `ModeUpdate`
  iniziale (`badge=[]`). Causa, correzione provata con uno spike e criteri di accettazione sono nella issue; il recall
  in Hindsight la trova (documento `zj-radar-mini-sessions-grant-debug`). Dopo vengono ICH-761, ICH-753 e ICH-664
  ([memory/piano.md](memory/piano.md)).
- ICH-680 è Blocked e aspetta il merge di zellij#6102.
- Ultima suite: la CI di `main` su `83b8f0f` è verde (run `50048018359`).
- Produzione: sulla VPS il plugin e la CLI sono la build release di `main` `3c47344` (ICH-752), con il difetto di
  ICH-766. `/usr/local/bin/zellij` è la build di `dist` con il fix di ICH-678. Sul PC plugin e config restano vecchi
  finché non esegui lì `chezmoi git -- pull --ff-only` e
  `chezmoi apply ~/.config/zellij/config.kdl ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Leggi ICH-766 per intero, fai il recall in Hindsight su ICH-766 e leggi le pagine «Decisions» e «Conventions». Poi
   proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-766
   ```

3. Dopo ICH-766 vengono ICH-761, ICH-753 e poi ICH-664. Prima di ICH-664 chiedi all'utente le decisioni della sezione
   sotto.

## Decisioni che servono all'utente

- ICH-664: dove scrivere l'ADR (nella issue o in una cartella nuova di `docs/`) e su quale macchina lavorare, se serve
  il clone di zaag (`/Dati/Sviluppo/Progetti/Vendor/zaag` non esiste sulla VPS).
- Seguiti senza issue in [memory/punti-aperti.md](memory/punti-aperti.md): ICH-752 (retry dell'anteprima, patch Zellij
  per la posizione dei tab), ICH-749, ICH-701, ICH-691, ICH-693, ICH-692. Aprire o no una issue.
