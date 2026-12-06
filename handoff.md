# Handoff — prossima sessione

Aggiornato il 2026-12-06. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #33 (ICH-657), merge `28d9972`. Dopo il merge su `main` ci sono solo commit di metriche
  e di documentazione.
- ICH-655, ICH-656 e ICH-657 sono Done e chiuse: nessun worktree di issue, nessun branch locale oltre `main`, nessuna
  PR aperta. Nessuna issue in corso.
- Prossima issue scelta dall'utente: ICH-660 (Todo), rimozione del ledger `─ earlier ─` e dell'opzione `ledger`.
- Ultima suite: la CI di `main` su `ad2a727` è verde (run `47603088487`). L'e2e di ICH-657 è 32/32 prima dei fix della
  review e non è stato rilanciato dopo; l'e2e di ICH-655 non è stato eseguito.
- Produzione: la build release di `ce86231` sul PC e sulla VPS (2026-12-05). ICH-655, ICH-656 e ICH-657 non sono in
  produzione.
- Hindsight: il retain `zj-radar-ich655-merge` è fallito (429 `credit_balance_exhausted` di OpenAI). I fatti di
  ICH-655 sono in `memory/` (commit `7913991`, `b28f2c7`) e nel commento Linear della issue.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Se il credito OpenAI è tornato, rifai il retain di ICH-655 con `document_id` `zj-radar-ich655-merge`: ricava il
   `content` da PR #31, dal commento Linear di ICH-655 e dalle voci ICH-655 di `memory/`. Se il retain fallisce
   ancora, dillo all'utente in una riga e prosegui.
3. Fai il recall in Hindsight su ICH-660 (ledger, `ledger.rs`, `minute_tag`, `desired_cadence`, bottom region,
   `rail-reference.md`), poi proponi all'utente il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-660
   ```

## Decisioni che servono all'utente

- La messa in produzione del wasm e della CLI di `main` (ICH-655, ICH-656, ICH-657).
- Se eseguire l'e2e su `main`: dopo i fix della review di ICH-657 non è stato rilanciato, e per ICH-655 non è mai
  stato eseguito. ICH-660 chiede `just test-e2e` verde: il suo e2e coprirà anche `main`.
