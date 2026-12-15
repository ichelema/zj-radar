# Handoff — prossima sessione

Aggiornato il 2026-12-15. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #45 (ICH-749, linea scura tra i tab con la chiave `tab_separator`, default `true`),
  merge `4508978`. ICH-749 è Done. Dopo il merge, su richiesta dell'utente e senza issue, i commit `2712e28` e
  `8c2ea89` portano `TAB_RULE_BLEND` da 0.70 a 0.85 e poi a 0.90 (linea tra i tab più scura); gli altri commit sono
  di memoria, metriche e handoff.
- Nessuna issue in corso: nessun worktree di issue, nessun branch locale di issue, nessuna PR aperta su
  `ichelema/zj-radar`.
- Prossima in coda: ICH-752 (il mini rail mostra le sessioni e i tab dei peer). Dopo vengono ICH-753 (chiave
  `min_spinner_fps` per lo spinner rallentato) e ICH-664 (pannello float con l'overview di agenti e sessioni)
  ([memory/piano.md](memory/piano.md)).
- ICH-680 è Blocked e aspetta il merge di zellij#6102 (fix di ICH-678 nel fork Zellij, `dist` `608bd1661`).
- Ultima suite: la CI di `main` su `4508978` (run `49470628620`) è `success`. Controlla l'esito delle CI su `2712e28`
  (run `49495667116`) e su `8c2ea89`: `8c2ea89` è andato su `main` senza test, su richiesta dell'utente.
- Produzione: sulla VPS il plugin e la CLI sono dal 2026-12-15 la build release di `main` `8c2ea89` (dotfiles
  `b034630`; config con `tab_separator true` da `920fdba`); le sessioni Zellij aperte usano il plugin vecchio
  fino al riavvio.
  `/usr/local/bin/zellij` è dal 2026-12-08 la build di `dist` con il fix di ICH-678 (sha256 `3125a878…`). Nei
  dotfiles (`d9fa113`) `Alt+a` apre la modalità `tmux` del radar, con `density "compact"` e `session_tree true`. Sul
  PC plugin e config restano vecchi finché non esegui lì `chezmoi git -- pull --ff-only` e
  `chezmoi apply ~/.config/zellij/config.kdl ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Leggi ICH-752 per intero, fai il recall in Hindsight su ICH-752 e leggi le pagine «Decisions» e «Conventions».
   Le scelte dell'utente sono già nella issue. Poi proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-752
   ```

3. Dopo ICH-752 viene ICH-753, con lo stesso passo 2: le scelte dell'utente sono già nella issue, le assunzioni
   della issue si confermano nel piano.
4. Dopo ICH-753 viene ICH-664. Prima di ICH-664 chiedi all'utente le decisioni della sezione sotto.
   ICH-664 cambia un non-goal di `docs/design.md` §12 (la issue dice §13) e serve un ADR, ma nel repository non c'è
   ancora una cartella per gli ADR. Il clone di zaag citato dalla issue (`/Dati/Sviluppo/Progetti/Vendor/zaag`) non
   esiste sulla VPS.

## Decisioni che servono all'utente

- ICH-749, seguiti ([memory/punti-aperti.md](memory/punti-aperti.md)): quattro test suggeriti dalla review e il
  colore provato solo con il tema di default; aprire o no una issue.
- ICH-664: dove scrivere l'ADR (nella issue o in una cartella nuova di `docs/`) e su quale macchina lavorare, se
  serve il clone di zaag.
- ICH-701, seguito ([memory/punti-aperti.md](memory/punti-aperti.md)): con molte sessioni le linee tolgono righe alle
  card locali e al footer. Accettarlo o aprire una issue.
- ICH-691, limite dei due client ([memory/punti-aperti.md](memory/punti-aperti.md)): aprire o no una issue.
- ICH-693, seguiti ([memory/punti-aperti.md](memory/punti-aperti.md)): aprire o no una issue perché l'header `N!`
  conti anche i peer come il footer, e se provare dal vivo il doppio conteggio di un `zellij attach <peer>` annidato.
- ICH-692, seguiti ([memory/punti-aperti.md](memory/punti-aperti.md)): il finding #4 aperto (`track_commands true`)
  e due test host mancanti; aprire o no una issue.
