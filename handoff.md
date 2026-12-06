# Handoff — prossima sessione

Aggiornato il 2026-12-06. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #33 (ICH-657), merge `28d9972`. Dopo il merge su `main` ci sono solo commit di metriche
  e di documentazione.
- ICH-655, ICH-656 e ICH-657 sono Done e chiuse: nessun worktree di issue, nessun branch locale oltre `main`, nessuna
  PR aperta. Nessuna issue in corso.
- Ultima suite: la CI di `main` su `ad2a727` è verde (run `47603088487`). L'e2e di ICH-657 è 32/32 prima dei fix della
  review e non è stato rilanciato dopo; l'e2e di ICH-655 non è stato eseguito.
- Produzione: la build release di `ce86231` sul PC e sulla VPS (2026-12-05). ICH-655, ICH-656 e ICH-657 non sono in
  produzione.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Scegli con l'utente la prossima issue ([memory/piano.md](memory/piano.md), «Ordine dei lavori»): cerca in Linear le
   issue Todo e Backlog del progetto «Zj-radar» che non sono in Blocked, e i seguiti di
   [memory/punti-aperti.md](memory/punti-aperti.md). Poi fai il recall sulla issue e proponi:

   ```text
   /trinity:workflow:1_create-worktree main <ID>
   ```

## Decisioni che servono all'utente

- La prossima issue: la coda è vuota.
- La messa in produzione del wasm e della CLI di `main` (ICH-655, ICH-656, ICH-657).
- Se eseguire l'e2e su `main`: dopo i fix della review di ICH-657 non è stato rilanciato, e per ICH-655 non è mai
  stato eseguito.
