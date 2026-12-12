# Handoff — prossima sessione

Aggiornato il 2026-12-12. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #40 (ICH-679, CI notturna: advisory RustSec chiuse con `cargo update`, RUSTSEC-2026-0459
  ignorata in `deny.toml`, step della issue GitHub innocuo con le issue spente), merge `93260fa`. Dopo il merge su
  `main` ci sono solo commit di memoria, di metriche e di handoff.
- Nessuna issue in corso: nessun worktree di issue, nessun branch di issue (anche il remoto `bug/ICH-679` è
  eliminato), nessuna PR aperta su `ichelema/zj-radar`.
- Prossima in coda: ICH-701 (sidebar con `session_tree`: spazio costante e linea grigia tra le sessioni), poi
  ICH-664 (pannello float) ([memory/piano.md](memory/piano.md)).
- ICH-680 è Blocked e aspetta il merge di zellij#6102 (fix di ICH-678 nel fork Zellij, `dist` `608bd1661`).
- Ultima suite: la CI di `main` su `93260fa` (run `48999838515`) era in corso alla chiusura, con `msrv` verde. Sulla
  PR, `checks`, `msrv` e `hermetic` erano verdi su `08d7d32`; `test-macos` non ha avuto un runner macOS (su
  `23e83c7` è finito `cancelled`, su `08d7d32` era ancora in coda al merge). In locale su `23e83c7`:
  `CARGO_BUILD_JOBS=4 just ci` verde, `just test-e2e` 36/36, `cargo-deny` verde.
- Il job `deny` non è ancora provato in CI: lo prova la prima run notturna di `ci.yml` dopo il merge (criterio 3 di
  ICH-679).
- Produzione: sulla VPS il plugin è dal 2026-12-12 la build release di `main` `9cf8faa`, ancora con `serde_json`
  1.0.150. `/usr/local/bin/zellij` è dal 2026-12-08 la build di `dist` con il fix di ICH-678 (sha256 `3125a878…`).
  Sul PC il plugin resta vecchio finché non esegui lì `chezmoi git -- pull --ff-only` e
  `chezmoi apply ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Controlla la CI di `main` su `93260fa` (run `48999838515`). Se `test-macos` è `cancelled` senza step, leggi la
   causa nelle annotazioni ([memory/ambiente.md](memory/ambiente.md), «CI») e rilancia con
   `gh run rerun 48999838515 --failed -R ichelema/zj-radar`.
3. Controlla il job `deny` nella prima run notturna di `ci.yml` dopo il merge
   (`gh run list -R ichelema/zj-radar --event schedule -L 1`). Se è verde, scrivilo in un commento su ICH-679 e
   togli la prima frase della voce ICH-679 da [memory/punti-aperti.md](memory/punti-aperti.md). Se è rosso, leggi il
   log: un'advisory nuova del database RustSec non è un difetto di ICH-679.
4. Leggi ICH-701 per intero, commenti compresi. Fai il recall in Hindsight su ICH-701 (`session_tree`, separatore
   tra le sessioni, `Role::Muted`, bordo `│`, righe vuote dopo l'ultima card locale, `render_peer_children`). Apri in
   [memory/lezioni.md](memory/lezioni.md) le sezioni sul rendering della rail e «Scelte di design chiuse».
5. Proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-701
   ```

## Decisioni che servono all'utente

- ICH-679: mettere in produzione `main` `93260fa` (bump di `serde_json`, `url` e `libz-sys` nel wasm e nella CLI).
  Parte solo su tua richiesta (regola 3).
- ICH-691, limite dei due client ([memory/punti-aperti.md](memory/punti-aperti.md)): aprire o no una issue. Il rail
  di un client che ha lasciato un tab ancora guardato da un altro client gira a `spinner_fps` per lo spinner di un
  peer, e a 1 Hz per il battito di un peer.
- ICH-693, seguiti ([memory/punti-aperti.md](memory/punti-aperti.md)): aprire o no una issue perché l'header `N!`
  conti anche i peer come il footer, e se provare dal vivo il doppio conteggio di un `zellij attach <peer>` annidato.
- ICH-692, seguiti ([memory/punti-aperti.md](memory/punti-aperti.md)): il finding #4 aperto (`track_commands true`)
  e due test host mancanti; aprire o no una issue.
