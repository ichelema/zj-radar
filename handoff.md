# Handoff — prossima sessione

Aggiornato il 2026-12-06. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #34 (ICH-660), merge `4cf11a0`. Dopo il merge su `main` ci sono solo commit di memoria,
  di metriche e di handoff.
- ICH-660 è Done e chiusa: nessun worktree di issue, nessun branch locale oltre `main`, nessuna PR aperta. Nessuna
  issue in corso. La coda di [memory/piano.md](memory/piano.md) è vuota.
- Ultima suite: la CI di `main` su `4cf11a0` è verde (run `47614241574`). Su `ec6c1a9` (ultimo commit della PR, uguale
  al codice di `main`) `CARGO_BUILD_JOBS=4 just ci` è verde e `env -u HISTFILE just test-e2e` dà 32/32: l'e2e copre
  anche ICH-655, ICH-656 e ICH-657.
- Produzione: la build release di `ce86231` sul PC e sulla VPS (2026-12-05). ICH-655, ICH-656, ICH-657 e ICH-660 non
  sono in produzione.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. La coda è vuota: cerca con l'utente la prossima issue fra le Todo e le Backlog del progetto Linear «Zj-radar» che
   non sono in Blocked, e guarda i seguiti in [memory/punti-aperti.md](memory/punti-aperti.md).
3. Quando l'utente sceglie, fai il recall in Hindsight sulla issue, poi proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main <ID>
   ```

## Decisioni che servono all'utente

- La messa in produzione del wasm e della CLI di `main` (ICH-655, ICH-656, ICH-657, ICH-660).
- Togliere dai dotfiles chezmoi la riga `ledger false` di `~/.config/zellij/config.kdl`: il plugin ora la ignora.
- La prossima issue.
