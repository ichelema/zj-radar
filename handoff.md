# Handoff — prossima sessione

Aggiornato il 2026-12-12. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #42 (ICH-702, riga della sessione corrente del badge nel colore dello spine `▌` del tab
  attivo), merge `c2d7d2f`. Dopo il merge su `main` ci sono solo commit di memoria, di metriche e di handoff.
- Nessuna issue in corso: nessun worktree di issue, nessun branch di issue (anche il remoto `improvments/ICH-702` è
  eliminato), nessuna PR aperta su `ichelema/zj-radar`.
- Prossima in coda: ICH-664 (pannello float), poi ICH-710 (bug: grassetto che resta dopo l'annullamento del ciclo
  sulla sessione corrente, aperta il 2026-12-12) ([memory/piano.md](memory/piano.md)).
- ICH-680 è Blocked e aspetta il merge di zellij#6102 (fix di ICH-678 nel fork Zellij, `dist` `608bd1661`).
- Ultima suite: la CI di `main` su `c2d7d2f` (run `49012569036`) alla chiusura aveva `checks` e `msrv` verdi e
  `test-macos` in coda. La run su `cbbe6d6` (`49007561458`) è `failure` perché `test-macos` è stato cancellato due
  volte senza runner macOS. In locale su `024565e`: fmt, `cargo test --workspace` 905 verdi, clippy `-D warnings`,
  build wasm; `just test-e2e` 36/36 su `065a9c8`.
- Il job `deny` di ICH-679 non è ancora provato in CI: l'ultima run notturna (`48890606658`, dell'11 dicembre) è di
  prima del merge `93260fa`.
- Produzione: sulla VPS il plugin è dal 2026-12-12 la build release di `main` `9cf8faa`, senza ICH-679, ICH-701 e
  ICH-702. `/usr/local/bin/zellij` è dal 2026-12-08 la build di `dist` con il fix di ICH-678 (sha256 `3125a878…`). Sul
  PC il plugin resta vecchio finché non esegui lì `chezmoi git -- pull --ff-only` e
  `chezmoi apply ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Controlla la CI di `main` su `c2d7d2f` (run `49012569036`). Se `test-macos` è `cancelled` senza step, leggi la
   causa nelle annotazioni ([memory/ambiente.md](memory/ambiente.md), «CI») e rilancia con
   `gh run rerun 49012569036 --failed -R ichelema/zj-radar`. La run su `cbbe6d6` non serve più rilanciarla.
3. Controlla il job `deny` nella prima run notturna di `ci.yml` dopo il merge `93260fa`
   (`gh run list -R ichelema/zj-radar --event schedule -L 1`). Se è verde, scrivilo in un commento su ICH-679 e
   togli la prima frase della voce ICH-679 da [memory/punti-aperti.md](memory/punti-aperti.md). Se è rosso, leggi il
   log: un'advisory nuova del database RustSec non è un difetto di ICH-679.
4. Leggi ICH-664 per intero, commenti compresi: cambia un non-goal di `docs/design.md` §12 e serve un ADR. Fai il
   recall in Hindsight su ICH-664 (pannello float, overview di agenti e sessioni, keybind, `Panel`, ADR) e leggi le
   pagine «Decisions» e «Conventions». Se l'utente preferisce partire dal bug, la stessa preparazione vale per
   ICH-710 (fire del timer in `runtime.rs`, `Sessions::tick`, `RadarChange.render`).
5. Proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-664
   ```

## Decisioni che servono all'utente

- Ordine della coda: ICH-664 (feature con ADR) prima di ICH-710 (bug piccolo, priorità Low), o il contrario.
- Mettere in produzione `main` `c2d7d2f`: porta ICH-679 (bump di `serde_json`, `url` e `libz-sys`), ICH-701 e
  ICH-702. Parte solo su tua richiesta (regola 3).
- ICH-701, seguito ([memory/punti-aperti.md](memory/punti-aperti.md)): con molte sessioni le linee tolgono righe alle
  card locali e al footer. Accettarlo o aprire una issue.
- ICH-691, limite dei due client ([memory/punti-aperti.md](memory/punti-aperti.md)): aprire o no una issue.
- ICH-693, seguiti ([memory/punti-aperti.md](memory/punti-aperti.md)): aprire o no una issue perché l'header `N!`
  conti anche i peer come il footer, e se provare dal vivo il doppio conteggio di un `zellij attach <peer>` annidato.
- ICH-692, seguiti ([memory/punti-aperti.md](memory/punti-aperti.md)): il finding #4 aperto (`track_commands true`)
  e due test host mancanti; aprire o no una issue.
