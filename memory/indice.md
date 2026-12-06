# Indice della memoria

Memoria persistente di zj-radar: i fatti durevoli che servono a più sessioni. Ogni file tratta un solo tema. Leggi
questo indice, poi apri solo i file che servono. Le regole d'uso sono in [CLAUDE.md](../CLAUDE.md), sezione «Memoria
del progetto».

## Temi

| File | Contenuto |
|---|---|
| [regole.md](regole.md) | Le regole vincolanti 1–12: valgono per ogni issue e per ogni changeset, anche nelle review |
| [piano.md](piano.md) | Coda dei lavori: ordine, issue da chiudere, issue in Blocked, issue da non fare |
| [ambiente.md](ambiente.md) | Fork e GitHub, CI e workflow spenti, macchine, Zellij installato e PR upstream, produzione con chezmoi, Linear, Hindsight |
| [comandi.md](comandi.md) | Verifiche, test fuori da cargo, e2e, prove dal vivo, messa in produzione, strumenti |
| [zellij.md](zellij.md) | Fatti su Zellij 0.46 (istanze e client, permessi, eventi, attention, shell, pane, sessioni) e sugli agenti che emettono OSC 7501 |
| [lezioni.md](lezioni.md) | Insidie del codice del plugin, test ed e2e, review, strumenti della sessione, scelte di design chiuse |
| [punti-aperti.md](punti-aperti.md) | Seguiti delle issue, finding lasciati aperti e difetti sospetti che non sono issue |
| [metriche.jsonl](metriche.jsonl) | Record delle metriche delle PR, scritti da `5_remove-worktree` |

## Fuori da `memory/`

- `docs/plans/RIPRESA.md`, rimosso il 2026-12-06: il file di ripresa di prima, con lo stato e la storia delle PR fino a
  #33, la tabella «Fatto» della migrazione OSC 7501, gli incidenti (cronologia zsh di ICH-471) e le build in
  produzione passate. Il testo si legge con `git show 3023830:docs/plans/RIPRESA.md`.
- [docs/plans/native-program-status.md](../docs/plans/native-program-status.md): il piano della migrazione OSC 7501.
- [AGENTS.md](../AGENTS.md), [CONTEXT.md](../CONTEXT.md), [CONTRIBUTING.md](../CONTRIBUTING.md) e `docs/`: le regole e
  la documentazione pubblica del progetto, in inglese.
- Il bank Hindsight `zj-radar`: vedi [CLAUDE.md](../CLAUDE.md), sezione «Hindsight».
