# Handoff — prossima sessione

Aggiornato il 2026-12-06. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #34 (ICH-660), merge `4cf11a0`. Dopo il merge su `main` ci sono solo commit di memoria,
  di metriche e di handoff.
- ICH-660 è Done e chiusa: nessun worktree di issue, nessun branch locale oltre `main`, nessuna PR aperta. Nessuna
  issue in corso.
- Prossima issue scelta dall'utente: ICH-664 (Backlog), pannello float con l'overview di agenti e sessioni aperto da
  keybind, sul modello della lista «agents» di zaag. Le altre lavorabili sono ICH-665 e ICH-666 (bloccata da ICH-665).
- Ultima suite: la CI di `main` su `4cf11a0` è verde (run `47614241574`). Su `ec6c1a9` (ultimo commit della PR, uguale
  al codice di `main`) `CARGO_BUILD_JOBS=4 just ci` è verde e `env -u HISTFILE just test-e2e` dà 32/32: l'e2e copre
  anche ICH-655, ICH-656 e ICH-657.
- Produzione: la build release di `main` `4cf11a0` sul PC e sulla VPS (2026-12-06, dotfiles `d4bfaf0`); il checkout
  della VPS è allineato a `main` con rsync (senza `target/`).

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Fai il recall in Hindsight su ICH-664 (pannello float, `LaunchOrFocusPlugin` `floating true`, eventi `Key`, chiave
   `panel`, non-goal «Floating dashboard overlay» di `docs/design.md` §12, zaag `plugin/src/main.rs` modalità
   `picker`), poi proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-664
   ```

## Decisioni che servono all'utente

- Il prefisso del branch di ICH-664: la issue ha le label `Feature` e `adr`, nessun tipo esplicito; il command lo
  chiede se non è chiaro.
- Dove scrivere l'ADR di ICH-664: nella issue o in `docs/` (i criteri lasciano tutte e due le strade).
