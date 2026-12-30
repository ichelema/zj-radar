# CLAUDE.md — zj-radar

zj-radar è una sidebar per Zellij (Rust → `wasm32-wasip1`) con una CLI `zj-radar` lato host. Questo repository è il fork
`ichelema/zj-radar` di `marktoda/zj-radar`. Questo file contiene le regole di lavoro; le regole vincolanti sono in
[memory/regole.md](memory/regole.md). Il prossimo passo è in [handoff.md](handoff.md), i fatti del progetto sono in
[memory/indice.md](memory/indice.md). Comandi, regole non negoziabili e docs del progetto, in inglese, sono in
[AGENTS.md](AGENTS.md), importato qui:

@AGENTS.md

## Struttura delle cartelle

| Percorso | Contenuto |
|---|---|
| `crates/plugin/` | Plugin wasm `zj-radar-plugin`: i moduli di dominio si testano sull'host (`zellij-tile` è solo wasm) |
| `crates/cli/` | CLI `zj-radar`: `setup zellij`, `setup shell`, `run`, upgrade dei layout |
| `docs/` | Documentazione pubblica. Alcune pagine sono input dei test: tabella «Welded files» di `CONTRIBUTING.md` |
| `docs/plans/native-program-status.md` | Piano della migrazione al modello OSC 7501, finita il 2026-11-09 |
| `demo/`, `examples/` | Demo (`record.sh`, `agent.sh`) e layout di esempio `radar-sidebar.kdl` (welded) |
| `scripts/` | `install.sh`, `funnel.sh`, `drive_zellij.py`, test bats in `scripts/tests/` |
| `.github/workflows/` | `ci.yml` e `release.yml` attivi; `e2e.yml` e `funnel.yml` `disabled_manually` ([memory/ambiente.md](memory/ambiente.md)) |
| `handoff.md` | Cosa fare nella prossima sessione |
| `memory/` | Memoria del progetto, con l'indice in `memory/indice.md`. `memory/metriche.jsonl` lo scrive `5_remove-worktree` |
| `plans/` | Piani vecchi del fork (PR #1 e #2), ignorati da git |
| `hindsight.config.json` | Missioni, mental model e pagine del bank Hindsight, escluso da git con `.git/info/exclude` |
| `.claude/skills/zellij/` | Skill Zellij: config, layout, CLI e API dei plugin (docs 0.45.x) |
| `.claude/skills/hindsight-zj-radar/` | Skill Hindsight: paragrafo «Stato del lavoro» del retain di chiusura e configurazione del bank |
| `.claude/worktrees/` | Worktree del workflow: delle issue (`<prefisso>+<ID>`) e delle review (`review+…`, detached) |

## Come riprendere il lavoro

Quando l'utente chiede di riprendere o di continuare (per esempio: riprendi, continua, vai):

1. Controlla di essere nel checkout principale su `main`. Se la sessione è aperta nel worktree di una issue in corso,
   salta il passo 2 e ai passi 3 e 6 usa `handoff.md` del checkout principale. Se il checkout principale è su un altro
   branch, o la sessione è in un worktree detached, fermati e chiedi all'utente.
2. Porta `main` in pari con `git pull --ff-only origin main`.
3. Leggi [handoff.md](handoff.md) per intero. Confronta lo stato che descrive con git (`git worktree list`, branch
   locali), le PR aperte (`gh pr list -R ichelema/zj-radar`), la CI e Linear. Una sessione degli stadi 1–3 può non
   aggiornare `handoff.md`. Se lo stato non coincide, vale lo stato reale: dillo all'utente in una riga.
4. Se il prossimo passo apre una issue nuova (`1_create-worktree` o `2_work-issue`), fai il recall in Hindsight sulla
   issue (sezione «Hindsight»). Se il prossimo passo chiude una issue o ne controlla la chiusura, non fare il recall:
   per sapere se il retain è stato fatto basta `mcp__hindsight__list_operations` con `{"type": "retain", "limit": 5}`.
   Negli altri casi fai il recall solo se il prossimo passo ne ha bisogno.
5. Leggi per intero [memory/regole.md](memory/regole.md) e [memory/piano.md](memory/piano.md). Prima di cambiare il
   core leggi anche `CONTEXT.md` (AGENTS.md, «Read first»). Apri gli altri file di `memory/` solo quando `handoff.md`
   li cita, oppure quando [memory/indice.md](memory/indice.md) te li indica. La storia delle issue sta in git, nelle
   PR e in Linear.
6. Esegui il prossimo passo dello stato reale. Di solito è il «Prossimo passo» di `handoff.md`. Se al passo 3 lo stato
   non coincide, ricavalo dallo stato reale: per esempio, con il worktree della issue già creato, il passo del
   workflow che segue.

## Workflow di una issue

Si lavora una issue alla volta, in un worktree, un branch e una PR. Le issue sono nel progetto Linear «Zj-radar» (team
`ICH`). Per leggere una issue usa `python ~/.claude/skills/trinity/skills/linear/scripts/linear.py issue ICH-123`;
per cercarle o cambiarle usa la skill `trinity:linear`, che avvia un agente separato, o il client `linear.py`
([memory/ambiente.md](memory/ambiente.md), «Linear»). La coda è in [memory/piano.md](memory/piano.md). Le regole
vincolanti sono in [memory/regole.md](memory/regole.md): leggile per intero prima di `2_work-issue`. Valgono come regole
di questo file, anche per le review. I comandi di verifica e di prova sono in [memory/comandi.md](memory/comandi.md).

### Comandi

I command sono in `/home/ichelema/.claude/skills/trinity/commands/workflow/` e hanno
`disable-model-invocation: true`: li lancia l'utente. Proponi il comando con i suoi argomenti in un blocco di codice e
fermati. Se l'utente ti chiede uno stadio senza lanciarlo, leggi il file del command e seguine i passi.

| Passo | Comando | Cosa fa |
|---|---|---|
| 1 | `/trinity:workflow:1_create-worktree main <ID>` | Crea il branch `<prefisso>/<ID>` e il worktree `.claude/worktrees/<prefisso>+<ID>`. Prefisso `bug` o `improvments` dal tipo della issue; se il tipo non è chiaro il command chiede |
| 2 | `/trinity:workflow:2_work-issue <ID>` | Nella stessa sessione del passo 1: porta la issue a In Progress, scrive il piano, implementa e apre la PR, senza merge |
| 3 | `/trinity:workflow:2_work-simplify <ID>` | Semplifica il codice della PR |
| 4 | `/trinity:workflow:3_independent-review <ID> model=fable-high verify=deepseek` | Review avversaria in sola lettura (l'ex `soft`: reviewer e verify si passano sempre per esteso). Con dei finding, correggi quelli che sceglie l'utente sullo stesso branch, con le verifiche |
| 5 | `/trinity:workflow:4_review-fix-loop <ID> [round=N] [model=…] [model2=…] [lastcheck=…]` | Al posto del passo 4, se l'utente lo sceglie: due review in parallelo (di default Fable e GPT) e fix in al massimo 3 round (o `round=N`, da 1 a 5) |
| 6 | Merge della PR | Lo fa l'utente, alle condizioni della regola «Merge» |
| 7 | `/trinity:workflow:5_remove-worktree <prefisso>+<ID>` | Rimuove worktree e branch, salva le metriche ed esegue «Chiusura dopo il merge» |

Da ICH-648 a ICH-657 i passi 1–7 sono girati in una sola sessione, per scelta dell'utente. Senza un'indicazione
dell'utente, apri una sessione nuova per la review.

### Regole

- **Memoria nel piano**: aggiungi al piano di `2_work-issue` una sezione «Memoria consultata». Scrivi nella sezione:
  - la query del recall in Hindsight (sezione «Hindsight») e i fatti utili trovati, con la data, oppure «nessun
    fatto utile». Vale anche un recall fatto prima nella stessa sessione, se la query copriva la issue;
  - i file di `memory/` aperti per la issue e cosa dicono per questa issue. Apri sempre le sezioni di
    [memory/lezioni.md](memory/lezioni.md) e di [memory/zellij.md](memory/zellij.md) che toccano il codice della issue;
  - le pagine del bank che toccano la issue, di solito «Decisions» e «Conventions» (sezione «Hindsight», «Pagine»).

  Copia questi fatti nel prompt dei subagenti: i subagenti non leggono Hindsight.
- **Prima di una domanda all'utente**: cerca la risposta in «Scelte di design chiuse» di
  [memory/lezioni.md](memory/lezioni.md) e nella pagina «Decisions» del bank; se la sessione le ha già lette per il
  piano, usa quel testo senza rileggerle. Fai un recall sul tema della domanda solo se la domanda riguarda una scelta
  che potrebbe essere già stata fatta (una convenzione, una preferenza, un approccio già scartato) e le due fonti non
  rispondono. Se una scelta chiusa risponde già per questo caso, applicala e dillo all'utente in una riga, con la
  fonte. Se la memoria non risponde, chiedi e scrivi nella domanda cosa hai trovato, oppure «niente in memoria».
- **Una issue alla volta**: ogni issue parte da `main` aggiornato, dopo il merge della precedente.
- **Commit**: Conventional Commits in inglese con scope (per esempio `fix(plugin): ...`), `git add` solo di file
  espliciti, `just fmt` prima di ogni commit.
- **Diff prima del commit**: non rileggere per intero il diff del codice che hai scritto nella sessione. Per
  controllare file e perimetro bastano `git diff --stat origin/main` e `git status --short`; apri il diff di un solo
  file solo per un dubbio preciso. Il diff completo lo rileggono `2_work-simplify` e la review.
- **Verifiche** (passo 2, ogni round di fix, prima di ogni push): esegui dentro il worktree le verifiche di
  [memory/comandi.md](memory/comandi.md), «Verifiche». Il worktree ha una `target/` propria: la prima build dura
  qualche minuto. L'e2e (`env -u HISTFILE just test-e2e`) serve quando la issue cambia il plugin; se lo salti, scrivilo
  nella PR e in `handoff.md`.
- **Fallimento inatteso**: quando un test, l'e2e o la CI falliscono per un motivo che il diff non spiega, prima del
  debug apri [memory/punti-aperti.md](memory/punti-aperti.md), la sezione «Test ed e2e» di
  [memory/lezioni.md](memory/lezioni.md) e fai un recall sul sintomo (nome del test, messaggio d'errore, job della
  CI). Se il fallimento è già noto, segui quello che dice la memoria.
- **PR**: titolo e corpo in inglese, con `gh pr create -R ichelema/zj-radar`. Magic word secondo la regola 5 di
  [memory/regole.md](memory/regole.md). Dopo ogni evento della PR controlla lo stato della issue in Linear.
- **Linear**: commento in italiano alla fine di `2_work-issue` (cosa, scelte del piano, fatti verificati) e dopo la
  review (stato finale). Gli stati li muove l'automazione GitHub → Linear (In Progress, In Review, Done): non toccarli
  a mano.
- **CI**: prima della review e prima di chiedere il merge, segui la CI dell'ultimo commit spinto con
  `gh pr checks <n> -R ichelema/zj-radar --watch`. Alla fine di `2_work-issue` non aspettarla: scrivi all'utente che la
  CI è in corso, con il link della run. L'e2e non gira in CI (`e2e.yml` è spento).
- **Merge**: chiedi il merge all'utente solo con la CI verde sull'ultimo commit della PR e nessun finding BLOCKER o
  HIGH aperto della review. Il classificatore dei permessi blocca il merge fatto dal modello: chiedi all'utente di
  eseguire `gh pr merge <n> -R ichelema/zj-radar --merge`.
- **Acceptance criteria**: se un criterio si rivela sbagliato o impossibile, non cambiarlo da solo. Proponi il testo
  nuovo all'utente e, dopo la conferma, aggiorna la issue su Linear.
- **Review**: crea tu il worktree detached `.claude/worktrees/review+<nome>` e passalo al reviewer come
  `<review-path>`; nel brief indica una cartella dello scratchpad per i file di appoggio e per `CARGO_TARGET_DIR`.
  Dopo la review controlla che `.review-tmp/` non esista, poi `git worktree remove`. Dopo i fix aggiorna il testo della
  PR e scrivi il commento Linear con lo stato finale.
- **Delega**: puoi passare l'implementazione a un worker (`trinity:fast-worker` o `trinity:implementer`) con un brief
  preciso che dice «niente commit né `git add`». Poi rifai tu le verifiche.

### Chiusura dopo il merge

`5_remove-worktree` esegue questa procedura dopo il merge, per intero e in ordine, senza aspettare che l'utente la
chieda. La chiusura si può eseguire anche da sola da una sessione nel checkout principale: in questo caso porta prima
`main` in pari con `git pull --ff-only origin main`. Prima di scrivere, controlla che il checkout principale sia su
`main`, allineato a `origin/main`, e che `git status` sia vuoto. Se una condizione manca, non scrivere e non
committare: segnala all'utente che la chiusura resta da fare.

1. Controlla in Linear che la issue sia Done. Se la PR usava `Refs`, chiedi all'utente lo stato da dare alla issue.
2. Le decisioni dell'utente della issue in un commento sulla issue Linear, se `2_work-issue` o la review non le hanno
   già scritte.
3. Le lezioni durevoli nel file del tema in `memory/`. I seguiti possibili e i finding lasciati aperti in
   [memory/punti-aperti.md](memory/punti-aperti.md). In [memory/piano.md](memory/piano.md) togli la issue dalla coda.
4. Committa i file di `memory/` del passo 3 con `docs(memory): <ID> ... [skip ci]` e fai il push.
5. Fai il retain in Hindsight (sezione «Hindsight»), compreso il paragrafo «Stato del lavoro».
6. Riscrivi [handoff.md](handoff.md) (sezione «Come scrivere handoff.md»).
7. Fermati e di' all'utente di aprire una sessione nuova.

La sezione «Metriche» di `5_remove-worktree` usa `gh repo view` nella cartella del progetto: dopo il salvataggio
controlla che il record nuovo di `memory/metriche.jsonl` abbia `"repo": "ichelema/zj-radar"`
([memory/lezioni.md](memory/lezioni.md), «Strumenti e sessione»).

### Come scrivere handoff.md

[handoff.md](handoff.md) dice solo cosa fare nella prossima sessione. Riscrivilo per intero quando l'utente chiude la
sessione e alla fine di «Chiusura dopo il merge». Scrivilo nel checkout principale, su `main`: la sessione nuova legge
quel file. Committalo da solo con `docs(handoff): <stato in breve> [skip ci]` e fai il push. Se la sessione è in un
worktree e non può scrivere nel checkout principale, mostra all'utente il testo nuovo e chiedigli di salvarlo da una
sessione nel checkout principale. Tre sezioni:

- **Stato**: data, ultimo merge su `main` (PR e commit), issue, branch, worktree e PR in corso, ultima suite (la CI di
  `main` sull'ultimo merge, con run ed esito, oppure le ultime verifiche se una issue è in corso), build in produzione.
- **Prossimo passo**: passi numerati, con il comando da proporre all'utente. Il primo passo rimanda ai passi 1–5 di
  «Come riprendere il lavoro» e comincia con «Se non li hai già fatti».
- **Decisioni che servono all'utente**: le domande aperte, oppure «Nessuna».

Non scrivere in `handoff.md` la storia del lavoro (è in git, in Linear e nelle PR) né i fatti durevoli (vanno in
`memory/`).

## Memoria del progetto

- [memory/indice.md](memory/indice.md) è l'indice: un tema per file, una riga per file. Leggi l'indice e apri solo i
  file che servono.
- La memoria è un consiglio, non la fonte di verità: controlla ogni fatto mutabile su codice, test, git, CI e Linear.
  Fa eccezione [memory/regole.md](memory/regole.md): le sue regole sono vincolanti.
- Scrivi solo fatti durevoli e controllati sul codice, con un test o dal vivo.
- Aggiorna il file del tema e non creare duplicati. Per un tema nuovo crea un file e aggiungi la sua riga all'indice.
- Quando un fatto cambia, correggi la riga: la storia resta in git.
- Non scrivere in `memory/` il prossimo passo (va in `handoff.md`), le regole di lavoro (vanno in questo file) e i
  segreti. Le regole vincolanti stanno solo in `memory/regole.md`.
- Bug nuovi e lavoro futuro vanno in Linear, con la conferma dell'utente. In
  [memory/punti-aperti.md](memory/punti-aperti.md) stanno solo i seguiti e i difetti sospetti che non sono ancora
  issue: quando un punto diventa una issue o si chiude, rimuovi la sua voce.
- Il repository è pubblico: niente segreti, token o dati personali in `memory/` e in `handoff.md`.

## Hindsight

Hindsight è la memoria a lungo termine tra le sessioni: tiene cause radice, decisioni, approcci scartati e trappole
che non stanno nel repository. Per il formato completo carica la skill `trinity:hindsight`.

- Il bank è `zj-radar`: lo shim MCP lo ricava dal remote `origin`. Usa i tool `mcp__hindsight__*`, non comandi shell.
  L'unica eccezione è la configurazione del bank (punto «Configurazione»).
- Recall e retain automatici sono spenti: li chiami tu.
- **Recall** (`mcp__hindsight__recall`) all'inizio di ogni issue, con una query sulla issue, sul codice e sui
  componenti; alla ripresa solo nei casi del passo 4 di «Come riprendere il lavoro». Riportane l'esito nel piano di
  `2_work-issue` (regola «Memoria nel piano»):

  ```json
  {"query": "<issue, file e componenti>", "budget": "high", "max_tokens": 2500, "tags": ["claude-code", "repo:zj-radar"], "tags_match": "any"}
  ```

  Fai un recall anche davanti a un fallimento inatteso, con una query sul sintomo, e prima di una domanda all'utente
  solo nei casi della regola «Prima di una domanda all'utente».

- **Pagine**: si leggono con `mcp__hindsight__get_page` e il loro id:

  | Pagina | `page_id` |
  | --- | --- |
  | Decisions | `kp-195e9d9fe3f6461fbcdbeed6a1bc09f4` |
  | Conventions | `kp-a38fa638487a42ea8a7c47c40c39dad7` |
  | Feature Work | `kp-9edfc035f98a4180b4f061500ab2e8e4` |
  | Components | `kp-158fca2a86dc4fc78d24c687df263337` |
  | Concepts | `kp-b907fda8766d477d95c26f243e2a8887` |

  Se `get_page` risponde che la pagina non esiste, trova l'id con `mcp__hindsight__search_pages` e correggi questa
  tabella. Come il recall, una pagina è un consiglio da controllare sul codice.

- **Configurazione**: missioni, mental model e pagine del bank sono in `hindsight.config.json`, che non arriva da solo
  nel bank. Dopo ogni modifica del file applicala al bank come dice «Configurazione del bank» di
  `.claude/skills/hindsight-zj-radar/SKILL.md`. I mental model si leggono e si rigenerano dalla root del repository
  con `bash /Dati/AI/Claude/Trinity/hooks/hindsight/ops/hindsight-mental-models.sh list|show|refresh`.
- **Retain** (`mcp__hindsight__retain`) al passo 5 della chiusura e alla fine di ogni task significativo fuori dal
  workflow: cause radice, correzioni (file e funzione), decisioni dell'utente con la motivazione, approcci scartati e
  trappole dei test. Il retain è asincrono: restituisce un `operation_id`. Al passo 5 della chiusura chiudi il
  `content` con il paragrafo «Stato del lavoro» di `.claude/skills/hindsight-zj-radar/SKILL.md`.
  - `document_id`: `zj-radar-<id minuscolo>-<fase>`, per esempio `zj-radar-ich657-merge`.
  - `context`: una sola riga, che inizia con `Claude Code riferisce il proprio lavoro:` e nomina il dominio, per
    esempio `Claude Code riferisce il proprio lavoro: zj-radar, ICH-657 (righe dei pane senza stato)`.
  - `content`: testo ricco e concreto, in italiano, in forma attiva, con soggetto `Claude Code`. Comandi, path, nomi
    di funzioni, hash e numeri di issue restano alla lettera.
  - `tags`: `["claude-code", "repo:zj-radar"]`. Aggiungi `branch:<nome>` solo per un fatto valido su un solo branch;
    per un fatto valido in tutti i progetti usa solo `claude-code`. Nessun altro tag.
- Non salvare segreti, stato della sessione, output grezzo dei tool, fatti già nel codice o nella storia git, o
  regole già scritte in questo file o in `memory/regole.md`.
- **Reflect** (`mcp__hindsight__reflect`) quando serve una sintesi o un giudizio su molte memorie, non un fatto
  singolo:
  - negli studi di design, prima del piano, per mettere insieme misure, decisioni e approcci scartati;
  - quando l'utente chiede un approfondimento più esaustivo («cosa sai di…», «ricostruisci tutto su…»), dopo le
    ricerche larghe e mirate di `references/consultare-memoria.md` della skill `trinity:hindsight`.

  ```json
  {"query": "<domanda>", "context": "<perché serve>", "budget": "mid", "max_tokens": 2000, "tags": ["claude-code", "repo:zj-radar"], "tags_match": "any"}
  ```

  Fai sempre prima il recall: reflect costa più chiamate LLM. Confronta la risposta con i fatti dei recall: reflect
  mette ordine, non aggiunge fatti. Controlla sul codice ogni fatto mutabile. Per un fatto singolo bastano recall e
  pagine.
- Se il server non risponde («mcp-remote: fetch failed»), il tunnel SSH verso la VPS è caduto: riaprilo con il comando
  di [memory/ambiente.md](memory/ambiente.md), «Hindsight». Se non torna, prosegui e dillo in una riga.
