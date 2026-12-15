# Handoff — prossima sessione

Aggiornato il 2026-12-15. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #46 (ICH-752, il mini rail mostra le sessioni e i tab dei peer), merge `3c47344`. ICH-752
  è Done. Dopo il merge c'è il commit di memoria `b3e2979`.
- Nessuna issue in corso: nessun worktree di issue, nessuna PR aperta. Il branch remoto `improvments/ICH-752` è ancora
  su `origin`: la sua cancellazione è rimasta in coda nel sandbox. Se c'è ancora, cancellalo con il comando del passo 2.
- Prossima in coda: ICH-761 (albero delle sessioni con `session_tree`, variante «B2»). Dopo vengono ICH-753 (chiave
  `min_spinner_fps`) e ICH-664 (pannello float) ([memory/piano.md](memory/piano.md)).
- ICH-680 è Blocked e aspetta il merge di zellij#6102.
- Ultima suite: la CI di `main` su `3c47344` (run `49652489288`) era in coda alla chiusura: controllane l'esito. Sulla
  PR, `test-macos` è finito `cancelled` due volte perché GitHub non ha assegnato il runner macOS; gli altri job erano
  verdi. In locale, sull'ultimo commit della PR: `cargo test --workspace` (933 test), clippy, wasm e `just test-e2e`
  (36/36) verdi.
- Produzione: sulla VPS il plugin e la CLI sono la build release di `main` `8c2ea89` (dotfiles `b034630`). ICH-752 non
  è in produzione. `/usr/local/bin/zellij` è la build di `dist` con il fix di ICH-678. Sul PC plugin e config restano
  vecchi finché non esegui lì `chezmoi git -- pull --ff-only` e
  `chezmoi apply ~/.config/zellij/config.kdl ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Se il branch remoto `improvments/ICH-752` esiste ancora (`git ls-remote --heads origin improvments/ICH-752`),
   proponi all'utente di cancellarlo:

   ```bash
   git push origin :refs/heads/improvments/ICH-752
   ```

3. Leggi ICH-761 per intero, fai il recall in Hindsight su ICH-761 e leggi le pagine «Decisions» e «Conventions». Le
   scelte dell'utente sono già nella issue. Poi proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-761
   ```

4. Dopo ICH-761 vengono ICH-753 e poi ICH-664. Prima di ICH-664 chiedi all'utente le decisioni della sezione sotto.

## Decisioni che servono all'utente

- Messa in produzione di ICH-752 (regola 3): solo se l'utente la chiede.
- ICH-664: dove scrivere l'ADR (nella issue o in una cartella nuova di `docs/`) e su quale macchina lavorare, se serve
  il clone di zaag (`/Dati/Sviluppo/Progetti/Vendor/zaag` non esiste sulla VPS).
- Seguiti senza issue in [memory/punti-aperti.md](memory/punti-aperti.md): ICH-752 (retry dell'anteprima, patch Zellij
  per la posizione dei tab), ICH-749, ICH-701, ICH-691, ICH-693, ICH-692. Aprire o no una issue.
