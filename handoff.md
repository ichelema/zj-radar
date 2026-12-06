# Handoff — prossima sessione

Aggiornato il 2026-12-06. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #33 (ICH-657), merge `28d9972`. ICH-657 è Done. Dopo il merge su `main` ci sono solo
  commit di metriche e di documentazione.
- Nessuna issue in corso e nessuna PR aperta. ICH-655 (PR #31, merge `c0d412f`) non è chiusa: il worktree
  `.claude/worktrees/improvments+ICH-655`, il branch locale `improvments/ICH-655` e il remoto esistono ancora, e manca
  il record delle metriche della PR #31.
- Ultima suite: la CI di `main` su `c3475cb` è verde (run `47597359262`). L'e2e di ICH-657 è 32/32 prima dei fix della
  review e non è stato rilanciato dopo.
- Produzione: la build release di `ce86231` sul PC e sulla VPS (2026-12-05). ICH-655, ICH-656 e ICH-657 non sono in
  produzione.
- Il workflow di ripresa è nuovo (2026-12-06): `CLAUDE.md`, `handoff.md` e `memory/` sostituiscono
  `docs/plans/RIPRESA.md` e stanno in git.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Chiudi ICH-655: proponi all'utente il comando e fermati.

   ```text
   /trinity:workflow:5_remove-worktree improvments+ICH-655
   ```

   La chiusura di ICH-655 non riscrive le lezioni di ICH-656 e ICH-657, già in `memory/`.
3. Scegli con l'utente la prossima issue ([memory/piano.md](memory/piano.md), «Ordine dei lavori»): cerca in Linear le
   issue Todo e Backlog del progetto «Zj-radar» che non sono in Blocked, e i seguiti di
   [memory/punti-aperti.md](memory/punti-aperti.md). Poi fai il recall sulla issue e proponi:

   ```text
   /trinity:workflow:1_create-worktree main <ID>
   ```

## Decisioni che servono all'utente

- La prossima issue: la coda è vuota.
- La messa in produzione del wasm e della CLI di `main` (ICH-655, ICH-656, ICH-657).
- Se rilanciare l'e2e su `main` dopo i fix della review di ICH-657.
