# Coda dei lavori

Lo stato di ogni issue è in Linear, progetto «Zj-radar». Il prossimo passo è in [handoff.md](../handoff.md). Il piano
della migrazione al modello OSC 7501 è finito il 2026-11-09 (ICH-430); da allora si lavorano le issue in Backlog e in
Todo, una alla volta, con il workflow di [CLAUDE.md](../CLAUDE.md).

## Ordine dei lavori

| Ordine | Issue | Cosa |
| --- | --- | --- |
| 1 | ICH-787 | Bug: SC2337 in `demo/record.sh` riga 29 fa fallire `just ci` (`test-bash`) sulla VPS; correzione di una riga |
| 2 | ICH-788 | Bug: `checksum_mismatch_refuses_to_install_the_wasm` e `run_print_cmd_emits_session_scoped_zellij_invocation` leggono l'ambiente reale; portarli in `sandboxed()` |
| 3 | ICH-785 | Bug: un peer appena partito resta senza tab fino al reveal (anteprima `tabs=[]`); nuova richiesta alla push successiva, al massimo 2 tentativi. Allarga la quarta eccezione push-driven: scelta dell'utente nel piano (regola 1) |
| 4 | ICH-761 | Albero delle sessioni con `session_tree`: riga di tab dei peer senza connettore, tab e pane di tutte le sessioni rientrati in colonna 2 sotto il nome (card locali solo con il titolo disegnato), frecce del fold dei peer in `Role::Accent` (variante «B2», scelte dell'utente del 2026-12-15) |
| 5 | ICH-786 | Bug: l'header `N!` non conta i peer in attesa che il footer conta; nel piano serve la scelta dell'utente sul conteggio |
| 6 | ICH-753 | Chiave `min_spinner_fps`: i frame al secondo dello spinner rallentato dopo 10 minuti di lavoro (giro di 10 glifi), mai sopra `spinner_fps`; senza la chiave resta il lampeggio a 2 glifi di oggi (scelte dell'utente del 2026-12-15) |
| 7 | ICH-664 | Pannello float con l'overview di agenti e sessioni, aperto da keybind; cambia un non-goal di `docs/design.md` §12, serve un ADR (scelta dell'utente del 2026-12-06) |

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
