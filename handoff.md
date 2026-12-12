# Handoff — prossima sessione

Aggiornato il 2026-12-12. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #41 (ICH-701, una linea `─` in `Role::Muted` tra le sessioni del session tree), merge
  `cbbe6d6`. Dopo il merge su `main` ci sono solo commit di memoria, di metriche e di handoff.
- Nessuna issue in corso: nessun worktree di issue, nessun branch di issue (anche il remoto `improvments/ICH-701` è
  eliminato), nessuna PR aperta su `ichelema/zj-radar`.
- Prossima in coda: ICH-702 (badge delle sessioni: titolo e segno della sessione corrente nel colore di `spine_role`
  del tab attivo locale), poi ICH-664 (pannello float) ([memory/piano.md](memory/piano.md)).
- ICH-680 è Blocked e aspetta il merge di zellij#6102 (fix di ICH-678 nel fork Zellij, `dist` `608bd1661`).
- Ultima suite: la CI di `main` su `cbbe6d6` (run `49007561458`) era in coda alla chiusura. Sulla PR, `checks` e
  `msrv` erano verdi su `cdfc617`, mentre `test-macos` e `hermetic` erano ancora in coda al merge. In locale su
  `cdfc617`: fmt, `cargo test --workspace` 902 verdi, clippy `-D warnings`, build wasm, `just test-e2e` 36/36.
- Il job `deny` di ICH-679 non è ancora provato in CI: l'ultima run notturna (`48890606658`, dell'11 dicembre) è di
  prima del merge `93260fa`.
- Produzione: sulla VPS il plugin è dal 2026-12-12 la build release di `main` `9cf8faa`, senza ICH-679 e ICH-701.
  `/usr/local/bin/zellij` è dal 2026-12-08 la build di `dist` con il fix di ICH-678 (sha256 `3125a878…`). Sul PC il
  plugin resta vecchio finché non esegui lì `chezmoi git -- pull --ff-only` e
  `chezmoi apply ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Controlla la CI di `main` su `cbbe6d6` (run `49007561458`). Se `test-macos` è `cancelled` senza step, leggi la
   causa nelle annotazioni ([memory/ambiente.md](memory/ambiente.md), «CI») e rilancia con
   `gh run rerun 49007561458 --failed -R ichelema/zj-radar`.
3. Controlla il job `deny` nella prima run notturna di `ci.yml` dopo il merge `93260fa`
   (`gh run list -R ichelema/zj-radar --event schedule -L 1`). Se è verde, scrivilo in un commento su ICH-679 e
   togli la prima frase della voce ICH-679 da [memory/punti-aperti.md](memory/punti-aperti.md). Se è rosso, leggi il
   log: un'advisory nuova del database RustSec non è un difetto di ICH-679.
4. Leggi ICH-702 per intero, commenti compresi. Fai il recall in Hindsight su ICH-702 (badge delle sessioni,
   `render_session_badge`, `spine_role`, `Role::Accent`, `Role::Attention`, marker `•` e `▾`/`▸`). Apri in
   [memory/lezioni.md](memory/lezioni.md) «Codice del plugin» e «Scelte di design chiuse» (ICH-623, ICH-648, ICH-701).
5. Proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-702
   ```

## Decisioni che servono all'utente

- Mettere in produzione `main` `cbbe6d6`: porta ICH-679 (bump di `serde_json`, `url` e `libz-sys`) e ICH-701. Parte
  solo su tua richiesta (regola 3).
- ICH-701, seguito ([memory/punti-aperti.md](memory/punti-aperti.md)): con molte sessioni le linee tolgono righe alle
  card locali e al footer. Accettarlo o aprire una issue.
- ICH-691, limite dei due client ([memory/punti-aperti.md](memory/punti-aperti.md)): aprire o no una issue.
- ICH-693, seguiti ([memory/punti-aperti.md](memory/punti-aperti.md)): aprire o no una issue perché l'header `N!`
  conti anche i peer come il footer, e se provare dal vivo il doppio conteggio di un `zellij attach <peer>` annidato.
- ICH-692, seguiti ([memory/punti-aperti.md](memory/punti-aperti.md)): il finding #4 aperto (`track_commands true`)
  e due test host mancanti; aprire o no una issue.
