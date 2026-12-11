# Coda dei lavori

Lo stato di ogni issue è in Linear, progetto «Zj-radar». Il prossimo passo è in [handoff.md](../handoff.md). Il piano
della migrazione al modello OSC 7501 è finito il 2026-11-09 (ICH-430); da allora si lavorano le issue in Backlog e in
Todo, una alla volta, con il workflow di [CLAUDE.md](../CLAUDE.md).

## Ordine dei lavori

| Ordine | Issue | Cosa |
| --- | --- | --- |
| 1 | ICH-691 | Albero dei peer (`session_tree true`): colori di stato e spinner animato sulle righe dei peer, come nelle card locali; solo plugin, serve un predicato di cadenza per i peer (scelta dell'utente del 2026-12-11: le tre issue dei peer passano in testa) |
| 2 | ICH-693 | Footer e battito dell'header contano anche gli agenti dei peer con `session_tree true`; solo plugin, riusa il predicato di cadenza di ICH-691 |
| 3 | ICH-692 | Un agente idle di un peer conserva il segno del suo kind (`○ ✳`, non `○ ⦿`): Zellij non manda `app` per un pane idle, probabile cambio nel fork `dist`; lo spike del piano sceglie la fonte del dato |
| 4 | ICH-679 | CI notturna rossa: job `deny` con 5 advisory RustSec (`cargo update` di `serde_json`, `url`, `libz-sys`; ignore motivato di RUSTSEC-2026-0459) e step della issue GitHub che fallisce con le issue spente (scelta dell'utente del 2026-12-08) |
| 5 | ICH-664 | Pannello float con l'overview di agenti e sessioni, aperto da keybind; cambia un non-goal di `docs/design.md` §12, serve un ADR (scelta dell'utente del 2026-12-06) |

Dopo la coda, cerca con l'utente fra le issue Todo e Backlog del progetto che non sono in Blocked. I seguiti possibili
non aperti come issue sono in [punti-aperti.md](punti-aperti.md).

## Da chiudere

Nessuna.

## Bloccate

Stato Linear `Blocked`: issue in attesa di qualcosa fuori dal repository. In cima alla descrizione
«**Blocked — waiting for:** …» e «**Unblocks when:** …».

| Issue | Aspetta |
| --- | --- |
| ICH-429 | Prova dal vivo di Opencode e omp: non installati |
| ICH-432 | Opencode senza `done`/`error`: upstream opencode #60411 |
| ICH-462 | Merge di zellij#5906 e bump di `zellij-tile`; nei commenti c'è il test di regressione giusto. Non aprirla prima |
| ICH-680 | Merge (o chiusura) di zellij#6102: poi `docs/troubleshooting.md` cita la versione di Zellij che corregge il pane collassato fuori posto (seguito di ICH-678) |
| ICH-479 | Doppio salto quando un altro client guarda il tab di destinazione: serve in Zellij il client e il tab attivo sulla pipe |

## Non da fare

- ICH-477 (match esatto del client che preme): Canceled il 2026-11-15, decisione dell'utente. Serve un'azione
  dell'altro client entro 100 ms dalla pressione: caso troppo limite. Non riproporla. Una PR upstream per ICH-479
  (client id sulla pipe) chiuderebbe anche ICH-477 senza lavoro in più.
