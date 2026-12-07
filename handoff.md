# Handoff — prossima sessione

Aggiornato il 2026-12-07. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #35 (ICH-670, niente lampo di «needs permission» con il grant in cache), merge `0ecb668`.
  Dopo il merge su `main` ci sono solo commit di memoria, di metriche e di handoff.
- ICH-670 è Done e chiusa: nessun worktree di issue, nessun branch locale oltre `main`, nessuna PR aperta. Nessuna
  issue in corso. La cancellazione del branch remoto `bug/ICH-670` è rimasta in coda a Blast Radius: se
  `git ls-remote --heads origin bug/ICH-670` lo mostra ancora, lo cancella l'utente.
- Prossima issue in coda ([memory/piano.md](memory/piano.md)): ICH-664 (Backlog), pannello float con l'overview di
  agenti e sessioni aperto da keybind, sul modello della lista «agents» di zaag. Le altre lavorabili sono ICH-665 e
  ICH-666 (bloccata da ICH-665).
- Ultima suite: la CI di `main` su `0ecb668` è verde (run `47760150463`). Sull'ultimo commit della PR (`49891a0`,
  uguale al codice di `main`) fmt, `cargo test --workspace`, clippy e `env -u HISTFILE just test-e2e` sono verdi:
  e2e 33/33 sulla VPS con `/usr/local/bin/zellij`.
- Produzione: la build release di `main` `4cf11a0` sul PC e sulla VPS (2026-12-06, dotfiles `d4bfaf0`). ICH-670 non è
  in produzione.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Fai il recall in Hindsight su ICH-664 (pannello float, `LaunchOrFocusPlugin` `floating true`, eventi `Key`, chiave
   `panel`, non-goal «Floating dashboard overlay» di `docs/design.md` §12, zaag `plugin/src/main.rs` modalità
   `picker`), poi proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-664
   ```

## Decisioni che servono all'utente

- Se mettere in produzione `main` con ICH-670 (regola 3: solo su richiesta dell'utente; procedura in
  [memory/ambiente.md](memory/ambiente.md)).
- Il prefisso del branch di ICH-664: la issue ha le label `Feature` e `adr`, nessun tipo esplicito; il command lo
  chiede se non è chiaro.
- Dove scrivere l'ADR di ICH-664: nella issue o in `docs/` (i criteri lasciano tutte e due le strade).
