# Regole vincolanti

Le regole valgono per ogni issue e per ogni modifica al codice: leggile per intero prima di `2_work-issue`. Sono
vincolanti, non un consiglio come il resto della memoria, e valgono anche per le review. Vengono dalla sezione «Regole»
e dalle trappole di `RIPRESA.md` (fino al 2026-12-06) e dalle regole non negoziabili di [AGENTS.md](../AGENTS.md).
Piani, commit e PR citano le regole per numero: non rinumerarle. Una regola nuova prende il numero successivo.

1. Le regole non negoziabili di [AGENTS.md](../AGENTS.md) valgono per ogni changeset: `just fmt`, push-driven con le
   sole quattro eccezioni scritte, rail lockstep, welded files (tabella in `CONTRIBUTING.md`). Una eccezione nuova
   alla regola push-driven richiede la scelta dell'utente e va scritta in `AGENTS.md`, `README.md`, `CONTRIBUTING.md`,
   `docs/design.md` §1, §5 e §10 e `docs/smart-tabs-postmortem.md` (ICH-476, ICH-649).
2. Lingua (scelta dell'utente del 2026-11-30): issue, descrizioni e commenti su Linear in italiano (label di progetto
   `lang:it`); commit, titolo e corpo delle PR in inglese (`git:en`). `CLAUDE.md`, `handoff.md` e `memory/` restano in
   italiano; `AGENTS.md` e `docs/` restano in inglese.
3. Il merge di una PR lo fa solo l'utente. Anche la messa in produzione di wasm e CLI e i commit nel repository
   `ichelema/dotfiles` partono solo su richiesta dell'utente; la procedura è in [ambiente.md](ambiente.md).
4. Upstream `marktoda/zj-radar` è in sola lettura. Ogni comando `gh` passa `-R ichelema/zj-radar`: senza, in questo
   clone `gh` risolve il remote `upstream` (ICH-525, ICH-649).
5. Nel corpo della PR scrivi `Fixes <ID>` solo se la PR chiude la issue, altrimenti `Refs <ID>`. Nei testi di PR,
   commit e commenti non scrivere «fix», «fixes», «close», «resolve» e simili subito prima di un riferimento o di un
   link a una issue o PR che non va chiusa: GitHub la chiude al merge, anche in un altro repository (zellij#5906
   chiusa dal merge di zj-radar #13). Per citare usa «see» o «refs». Una PR di follow-up dopo il merge non usa magic
   word né l'ID nel titolo: «Follow-up to #N». Una issue bloccata non va citata con una magic word.
6. Ogni comando che avvia Zellij (e2e, prove dal vivo, spike) parte con `env -u HISTFILE` (ICH-471: una bash che
   eredita `HISTFILE` ha troncato la cronologia zsh dell'utente a 500 righe).
7. Prima di sovrascrivere un file di configurazione, fai un backup fuori dal repository, in `$HOME/.claude/tmp/`.
8. Prima di proporre all'utente «solo documentazione» per un limite di Zellij, cerca nei sorgenti di Zellij tutti gli
   eventi e i segnali per client (`grep -n 'Some(client_id)' route.rs`): a ICH-452 un elenco incompleto ha fatto
   scegliere male l'utente.
9. Una scelta con due letture valide spetta all'utente: chiedi con AskUserQuestion. Se hai dubbi, fermati e chiarisci
   con l'utente.
10. Una issue tocca solo il proprio codice. Se un fix richiede un cambio che appartiene a un'altra issue, fermati e
    chiedi all'utente. Un difetto nuovo o un seguito diventa una issue nuova solo con la conferma dell'utente; fino ad
    allora sta in [punti-aperti.md](punti-aperti.md).
11. Un permesso nuovo del plugin cambia nello stesso commit la lista `PermissionType::` del plugin,
    `REQUIRED_PLUGIN_PERMISSIONS` della CLI e le fixture «grant completo» (`run.rs`, `setup/analyze.rs`,
    `setup/preseed.rs`, `tests/cli_setup.rs`): il test welded «Grant probe» le confronta. Un permesso nuovo rende
    parziali le grant già date: chiedi all'utente prima di aggiungerlo.
12. Una issue che cambia il comportamento del plugin ha almeno un test che fallisce sul codice di `main` (unit, insta,
    proptest o e2e): scrivi nella PR come lo hai controllato. È la prassi dei lavori da ICH-436.
