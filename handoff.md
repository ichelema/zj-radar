# Handoff — prossima sessione

Aggiornato il 2026-12-15. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #44 (ICH-713, la prima pressione del ciclo delle sessioni segue la direzione del verbo),
  merge `765e08e`. Dopo il merge su `main` ci sono solo commit di metriche, di memoria e di handoff. La PR è andata
  in merge senza `2_work-simplify` e senza review indipendente, per scelta dell'utente.
- Nessuna issue in corso: nessun worktree di issue, nessun branch locale di issue, nessuna PR aperta su
  `ichelema/zj-radar`.
- Prossima in coda: ICH-749 (linea scura tra i tab, chiave `tab_separator`). Dopo vengono ICH-752 (il mini rail
  mostra le sessioni e i tab dei peer), ICH-753 (chiave `min_spinner_fps` per lo spinner rallentato) e ICH-664
  (pannello float con l'overview di agenti e sessioni) ([memory/piano.md](memory/piano.md)). ICH-749, ICH-752 e
  ICH-753 sono state create il 2026-12-15.
- ICH-680 è Blocked e aspetta il merge di zellij#6102 (fix di ICH-678 nel fork Zellij, `dist` `608bd1661`).
- Ultima suite: la CI di `main` su `765e08e` (run `49061575005`) è `success` (`checks`, `test-macos`, `msrv`).
- Produzione: sulla VPS il plugin e la CLI sono dal 2026-12-13 la build release di `main` `765e08e` (dotfiles
  `5fd5291`); le sessioni Zellij aperte usano il plugin vecchio fino al riavvio. `/usr/local/bin/zellij` è dal
  2026-12-08 la build di `dist` con il fix di ICH-678 (sha256 `3125a878…`). Nei dotfiles (`d9fa113`) `Alt+a` apre la
  modalità `tmux` del radar, con `density "compact"` e `session_tree true`. Sul PC plugin e config restano vecchi
  finché non esegui lì `chezmoi git -- pull --ff-only` e
  `chezmoi apply ~/.config/zellij/config.kdl ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Leggi ICH-749 per intero, fai il recall in Hindsight su ICH-749 e leggi le pagine «Decisions» e «Conventions».
   Le scelte dell'utente sono già nella issue. Poi proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-749
   ```

3. Dopo la chiusura di ICH-749 viene ICH-752, con lo stesso passo 2: le scelte dell'utente sono già nella issue.
4. Dopo ICH-752 viene ICH-753, con lo stesso passo 2: le scelte dell'utente sono già nella issue, le assunzioni
   della issue si confermano nel piano.
5. Dopo ICH-753 viene ICH-664. Prima di ICH-664 chiedi all'utente le decisioni della sezione sotto.
   ICH-664 cambia un non-goal di `docs/design.md` §12 (la issue dice §13) e serve un ADR, ma nel repository non c'è
   ancora una cartella per gli ADR. Il clone di zaag citato dalla issue (`/Dati/Sviluppo/Progetti/Vendor/zaag`) non
   esiste sulla VPS.

## Decisioni che servono all'utente

- ICH-749: il colore della linea tra i tab (fattore di partenza 0.70) va confermato dal vivo prima del merge.
- ICH-664: dove scrivere l'ADR (nella issue o in una cartella nuova di `docs/`) e su quale macchina lavorare, se
  serve il clone di zaag.
- ICH-701, seguito ([memory/punti-aperti.md](memory/punti-aperti.md)): con molte sessioni le linee tolgono righe alle
  card locali e al footer. Accettarlo o aprire una issue.
- ICH-691, limite dei due client ([memory/punti-aperti.md](memory/punti-aperti.md)): aprire o no una issue.
- ICH-693, seguiti ([memory/punti-aperti.md](memory/punti-aperti.md)): aprire o no una issue perché l'header `N!`
  conti anche i peer come il footer, e se provare dal vivo il doppio conteggio di un `zellij attach <peer>` annidato.
- ICH-692, seguiti ([memory/punti-aperti.md](memory/punti-aperti.md)): il finding #4 aperto (`track_commands true`)
  e due test host mancanti; aprire o no una issue.
