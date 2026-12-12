# Handoff — prossima sessione

Aggiornato il 2026-12-12. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #43 (ICH-710, la rail si ridisegna nel fire che toglie la selezione del ciclo senza
  commit), merge `ea1383d`. Dopo il merge su `main` ci sono solo commit di memoria, di metriche e di handoff.
- Nessuna issue in corso: nessun worktree di issue, nessun branch locale di issue, nessuna PR aperta su
  `ichelema/zj-radar`. Il branch remoto `bug/ICH-710` (`cbd59b3`, già unito) può essere ancora presente:
  l'eliminazione è rimasta in coda nell'hook Blast Radius.
- Prossima in coda: ICH-664 (pannello float), l'unica della coda ([memory/piano.md](memory/piano.md)).
- ICH-680 è Blocked e aspetta il merge di zellij#6102 (fix di ICH-678 nel fork Zellij, `dist` `608bd1661`).
- Ultima suite: la CI di `main` su `ea1383d` (run `49017365356`) era in coda alla chiusura. La run su `c2d7d2f`
  (`49012569036`) è `failure` perché `test-macos` è stato cancellato (`checks` e `msrv` verdi). In locale su `cbd59b3`:
  fmt, `cargo test --workspace` 907 verdi, clippy `-D warnings`; build wasm e `just test-e2e` 36/36 su `ad1e7a1`
  (stesso codice del plugin).
- Il job `deny` di ICH-679 non è ancora provato in CI: l'ultima run notturna (`48890606658`, dell'11 dicembre) è di
  prima del merge `93260fa`.
- Produzione: sulla VPS il plugin e la CLI sono dal 2026-12-12 la build release di `main` `ea1383d` (dotfiles
  `db6c166`). `/usr/local/bin/zellij` è dal 2026-12-08 la build di `dist` con il fix di ICH-678 (sha256 `3125a878…`).
  Sul PC il plugin resta vecchio finché non esegui lì `chezmoi git -- pull --ff-only` e
  `chezmoi apply ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Controlla la CI di `main` su `ea1383d` (run `49017365356`). Se `test-macos` è `cancelled` senza step, leggi la
   causa nelle annotazioni ([memory/ambiente.md](memory/ambiente.md), «CI») e rilancia con
   `gh run rerun 49017365356 --failed -R ichelema/zj-radar`. Le run su `c2d7d2f` e `cbbe6d6` non servono più.
3. Controlla se il branch remoto `bug/ICH-710` esiste ancora (`git ls-remote --heads origin refs/heads/bug/ICH-710`).
   Se c'è ed è ancora `cbd59b3`, chiedi all'utente di eliminarlo:
   `git push --force-with-lease="refs/heads/bug/ICH-710:cbd59b386a11653837c1aad5467957151923c614" origin ":refs/heads/bug/ICH-710"`.
4. Controlla il job `deny` nella prima run notturna di `ci.yml` dopo il merge `93260fa`
   (`gh run list -R ichelema/zj-radar --event schedule -L 1`). Se è verde, scrivilo in un commento su ICH-679 e
   togli la prima frase della voce ICH-679 da [memory/punti-aperti.md](memory/punti-aperti.md). Se è rosso, leggi il
   log: un'advisory nuova del database RustSec non è un difetto di ICH-679.
5. Leggi ICH-664 per intero (non ha commenti): cambia un non-goal di `docs/design.md` §12 (la issue dice §13) e
   serve un ADR, ma nel repository non c'è ancora una cartella per gli ADR. Il clone di zaag citato dalla issue
   (`/Dati/Sviluppo/Progetti/Vendor/zaag`) non esiste sulla VPS. Fai il recall in Hindsight su ICH-664 (pannello
   float, overview di agenti e sessioni, keybind, `Panel`, ADR) e leggi le pagine «Decisions» e «Conventions».
6. Proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-664
   ```

## Decisioni che servono all'utente

- ICH-664: dove scrivere l'ADR (nella issue o in una cartella nuova di `docs/`) e su quale macchina lavorare, se
  serve il clone di zaag.
- ICH-701, seguito ([memory/punti-aperti.md](memory/punti-aperti.md)): con molte sessioni le linee tolgono righe alle
  card locali e al footer. Accettarlo o aprire una issue.
- ICH-691, limite dei due client ([memory/punti-aperti.md](memory/punti-aperti.md)): aprire o no una issue.
- ICH-693, seguiti ([memory/punti-aperti.md](memory/punti-aperti.md)): aprire o no una issue perché l'header `N!`
  conti anche i peer come il footer, e se provare dal vivo il doppio conteggio di un `zellij attach <peer>` annidato.
- ICH-692, seguiti ([memory/punti-aperti.md](memory/punti-aperti.md)): il finding #4 aperto (`track_commands true`)
  e due test host mancanti; aprire o no una issue.
