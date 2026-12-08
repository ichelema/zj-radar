# Handoff — prossima sessione

Aggiornato il 2026-12-08. Questo file dice solo cosa fare nella prossima sessione. Le regole di lavoro sono in
[CLAUDE.md](CLAUDE.md), la memoria del progetto in [memory/indice.md](memory/indice.md).

## Stato

- Ultimo merge su `main`: PR #35 (ICH-670, niente lampo di «needs permission» con il grant in cache), merge `0ecb668`.
  Dopo il merge su `main` ci sono solo commit di memoria, di metriche e di handoff.
- Nessuna issue in corso: nessun worktree di issue, nessun branch oltre `main`, nessuna PR aperta.
- Issue nuova del 2026-12-08: ICH-678 (Backlog, `Bug`), prima in coda ([memory/piano.md](memory/piano.md)). Dopo uno
  split nel tab, il `sidebar-toggle` rimette la rail o la mini in mezzo ai pane. Il bug è in Zellij
  (`zellij-server/src/panes/tiled_panes/mod.rs`, geometria del pane collassato), anche upstream; la issue ha la
  riproduzione A–D, i rimedi che non funzionano e i criteri. Dopo ICH-678 viene ICH-664.
- Ultima suite: la CI di `main` su `0ecb668` è verde (run `47760150463`); e2e 33/33 sulla VPS con
  `/usr/local/bin/zellij` sull'ultimo commit della PR #35.
- Produzione: la build release di `main` `0ecb668` è sulla VPS dal 2026-12-07. `/usr/local/bin/zellij` è il fork,
  `dist` `79a174446` (2026-12-01). Sul PC resta `4cf11a0` finché non esegui lì `chezmoi git -- pull --ff-only` e
  `chezmoi apply ~/.config/zellij/plugins/zj_radar.wasm ~/.local/bin/zj-radar`.

## Prossimo passo

1. Se non li hai già fatti, esegui i passi 1–5 di «Come riprendere il lavoro» in [CLAUDE.md](CLAUDE.md).
2. Leggi ICH-678 per intero. Fai il recall in Hindsight su ICH-678 (pane collassato, `set_self_collapsed`,
   `set_pane_collapsed`, `take_neighbors_off_collapsed_space`, split con direzione, mini rail, branch Zellij
   `fix/serialize-collapsed-pane-neighbors`, PR zellij#5874). Apri `memory/zellij.md` e la sezione «Test ed e2e» di
   `memory/lezioni.md`.
3. Chiedi all'utente le decisioni qui sotto, poi proponi il comando e fermati:

   ```text
   /trinity:workflow:1_create-worktree main ICH-678
   ```

## Decisioni che servono all'utente

- Come dividere il lavoro tra i due repository. Il fix sta nel clone Zellij
  `/mnt/data/Sviluppo/Progetti/Fork/20261112_zellij` (branch nuovo da `dist`, poi merge in `dist` come gli altri fix
  del fork); il worktree di zj-radar porta solo `docs/troubleshooting.md` e, se serve, un e2e. Va bene un worktree
  zj-radar con prefisso `bug` più un branch nel clone Zellij?
- Se e quando installare il binario Zellij corretto in `/usr/local/bin/zellij` e aprire la PR upstream verso
  `zellij-org/zellij`.
- Se serve un e2e in zj-radar per i casi A e B (regola 12): passa solo con il binario Zellij corretto.
