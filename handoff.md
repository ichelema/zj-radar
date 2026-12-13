# Handoff — prossima sessione

Aggiornato il 2026-12-13. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #43 (ICH-710, la rail si ridisegna nel fire che toglie la selezione del ciclo senza
  commit), merge `ea1383d`. Dopo il merge su `main` ci sono solo commit di memoria, di metriche, di handoff e di
  `CLAUDE.md`.
- Nessuna issue in corso: nessun worktree di issue, nessun branch di issue, nessuna PR aperta su `ichelema/zj-radar`.
- Prossima in coda: ICH-713 (Todo, Bug), creata il 2026-12-13: alla prima pressione `session-prev` seleziona la
  sessione dopo la corrente, perché `Sessions::cycle` (`crates/plugin/src/sessions.rs`, ramo `(None, len)`) ignora la
  direzione. Dopo ICH-713 viene ICH-664 (pannello float) ([memory/piano.md](memory/piano.md)).
- ICH-680 è Blocked e aspetta il merge di zellij#6102 (fix di ICH-678 nel fork Zellij, `dist` `608bd1661`).
- Ultima suite: la CI di `main` su `ea1383d` (run `49017365356`) è `success` (`checks`, `test-macos`, `msrv`).
- Il job `deny` di ICH-679 non è ancora provato in CI: l'ultima run notturna nota (`48890606658`, dell'11 dicembre) è
  di prima del merge `93260fa`.
- Produzione: sulla VPS il plugin e la CLI sono dal 2026-12-12 la build release di `main` `ea1383d` (dotfiles
  `db6c166`). `/usr/local/bin/zellij` è dal 2026-12-08 la build di `dist` con il fix di ICH-678 (sha256 `3125a878…`).
  Sul PC il plugin resta vecchio finché non esegui lì `chezmoi git -- pull --ff-only` e
  `chezmoi apply ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Controlla il job `deny` nella prima run notturna di `ci.yml` dopo il merge `93260fa`
   (`gh run list -R ichelema/zj-radar --event schedule -L 1`). Se è verde, scrivilo in un commento su ICH-679 e
   togli la prima frase della voce ICH-679 da [memory/punti-aperti.md](memory/punti-aperti.md). Se è rosso, leggi il
   log: un'advisory nuova del database RustSec non è un difetto di ICH-679.
3. Leggi ICH-713 per intero. Due test di `crates/plugin/src/sessions.rs` fissano il comportamento attuale ("a first
   Prev tap selects the entry after `m` too" e "restart-fresh must ignore the stale direction"): la issue chiede di
   riscriverli. Fai il recall in Hindsight su ICH-713 (`Sessions::cycle`, `session-prev`, ciclo delle sessioni,
   `SelectionState`, `Sessions::tick`) e leggi le pagine «Decisions» e «Conventions».
4. Proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-713
   ```

5. Dopo il merge di ICH-713 viene ICH-664: cambia un non-goal di `docs/design.md` §12 (la issue dice §13) e serve un
   ADR, ma nel repository non c'è ancora una cartella per gli ADR. Il clone di zaag citato dalla issue
   (`/Dati/Sviluppo/Progetti/Vendor/zaag`) non esiste sulla VPS.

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
