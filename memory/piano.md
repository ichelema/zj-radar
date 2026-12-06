# Coda dei lavori

Lo stato di ogni issue è in Linear, progetto «Zj-radar». Il prossimo passo è in [handoff.md](../handoff.md). Il piano
della migrazione al modello OSC 7501 è finito il 2026-11-09 (ICH-430); da allora si lavorano le issue in Backlog e in
Todo, una alla volta, con il workflow di [CLAUDE.md](../CLAUDE.md).

## Ordine dei lavori

Al 2026-12-06, dopo ICH-657, nessuna issue è in coda. Per la prossima, cerca con l'utente fra le issue Todo e Backlog
del progetto che non sono in Blocked. I seguiti possibili non aperti come issue sono in [punti-aperti.md](punti-aperti.md).

## Da chiudere

| Issue | Stato | Cosa manca |
| --- | --- | --- |
| ICH-655 | PR #31, merge `c0d412f` | Stadio 5: il worktree `improvments+ICH-655`, il branch locale e il remoto esistono ancora; record delle metriche della PR #31 assente |

## Bloccate

Stato Linear `Blocked`: issue in attesa di qualcosa fuori dal repository. In cima alla descrizione
«**Blocked — waiting for:** …» e «**Unblocks when:** …».

| Issue | Aspetta |
| --- | --- |
| ICH-429 | Prova dal vivo di Opencode e omp: non installati |
| ICH-432 | Opencode senza `done`/`error`: upstream opencode #60411 |
| ICH-462 | Merge di zellij#5906 e bump di `zellij-tile`; nei commenti c'è il test di regressione giusto. Non aprirla prima |
| ICH-479 | Doppio salto quando un altro client guarda il tab di destinazione: serve in Zellij il client e il tab attivo sulla pipe |

## Non da fare

- ICH-477 (match esatto del client che preme): Canceled il 2026-11-15, decisione dell'utente. Serve un'azione
  dell'altro client entro 100 ms dalla pressione: caso troppo limite. Non riproporla. Una PR upstream per ICH-479
  (client id sulla pipe) chiuderebbe anche ICH-477 senza lavoro in più.
