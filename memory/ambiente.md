# Ambiente

Progetto, macchine, produzione, Zellij installato, GitHub, CI, Linear e Hindsight. I comandi sono in
[comandi.md](comandi.md).

## Progetto e GitHub

- Fork `ichelema/zj-radar` (remote `origin`), upstream `marktoda/zj-radar` (remote `upstream`, sola lettura). `main`
  locale segue `origin/main`. Il crate su crates.io è di marktoda: il fork non pubblica lì.
- `upstream/main` ha commit non portati nel fork, per esempio 65b52cc «feat(shell): mark failed shell commands red
  (#111)»: usa `setup shell`, la pipe `zj_radar.exit.v1` e `CommandStore`, che il fork ha tolto. Non si porta.
- Release v0.13.0 pubblicata sul fork (tag annotato su `278e7f7`). `repository` di `Cargo.toml` e i default di
  `install.sh` e `funnel.sh` puntano a `ichelema/zj-radar`. Il tarball CLI della release non incorpora il wasm: serve
  `--download` o `--wasm`. `c724630` (via `setup --grant`) è un breaking change da citare nella prossima release.
- Nessuna chiave GPG su questa macchina: tag annotati con `git tag -a`, non `-s`.

## CI

- `ci.yml` (job `checks`, `test-macos`, `msrv`, `hermetic`; `deny` solo nel cron notturno) e `release.yml` sono
  attivi. `cancel-in-progress` vale fuori da `main`. Il job `deny` non gira mai sulle PR: un cambio a `Cargo.lock`
  o a `deny.toml` si prova in locale con `cargo-deny` ([comandi.md](comandi.md), «Strumenti»).
- Il fork ha le issue GitHub spente: dopo un fallimento notturno l'action `nightly-failure-issue` riceve il 410
  «Issues has been disabled» e scrive solo un warning nel run (ICH-679). L'avviso resta l'email di GitHub e il
  controllo della CI notturna alla ripresa.
- `e2e.yml` e `funnel.yml` sono `disabled_manually`: `e2e.yml` abilitato gira ogni notte. Prima di un tag
  abilitali tutti e due (`release.yml` li chiama con `workflow_call`; non è controllato se un workflow disabilitato si
  può chiamare), poi disabilitali. In auto mode il classificatore nega `gh workflow disable` («CI Bypass»): lo esegue
  l'utente.
- `e2e.yml`: su `pull_request` gira solo Ubuntu; `workflow_dispatch` gira Ubuntu e macOS. Scarica la release Zellij
  `ZELLIJ_VERSION: v0.46.0` (musl su Linux, darwin aarch64 su macOS), perché nixos-unstable non ha ancora 0.46: togli
  il download quando `flake.lock` arriva a 0.46.
- GitHub ha ritirato `macos-14`: `release.yml` usa `macos-latest`. `ubuntu-latest` non è più la 24.04: un binario
  compilato lì chiede GLIBC_2.43.
- Uno step senza `shell:` gira con `bash -e {0}`, senza pipefail; `shell: bash` aggiunge `-o pipefail`. Su macOS `tar`
  è bsdtar, che esce con 0 su un input vuoto.
- Una PR già aperta non riavvia i check dopo `gh workflow enable`: chiudi e riapri la PR o fai un push.
  `gh run view --log` non dà log finché tutta la run non è finita.
- `test-macos` può finire `cancelled` dopo 15 minuti senza nessuno step, e la run risulta `failure`: GitHub non ha
  assegnato un runner macOS (due run di fila a ICH-691). `gh run view --log` risponde «log not found»; la causa è nelle
  annotazioni: `gh api repos/ichelema/zj-radar/check-runs/<job-id>/annotations` («The job was not acquired by Runner
  of type hosted even after multiple attempts»). Non dipende dal diff: rilancia con
  `gh run rerun <run> --failed -R ichelema/zj-radar`.

## Macchine

| Macchina | Ruolo | Note |
| --- | --- | --- |
| `browserino` | Workstation CachyOS, checkout in `/Dati/Sviluppo/Progetti/Fork/20261104_zj_radar` | `just` 1.59.0, `bats` 1.14.0, `vhs` 0.12.1 e `gifsicle`; niente `nix` né `cargo-deny` |
| `ov-beb073` | VPS Arch (glibc 2.44), checkout in `/mnt/data/Sviluppo/Progetti/Fork/20261104_zj_radar` | Dal PC: `ssh infomaniak`. L'host `infomaniak-radar` ha una chiave con forced command: non usarlo per lo Zellij remoto |

- Il checkout della VPS si allinea dal PC con `rsync -a --delete --exclude=/target/` (`.git` e `.claude` compresi).
- Sulla VPS `claude` e `pi` sono nel PATH della shell di login, non in quello di `ssh host 'cmd'`.
- Una CLI compilata sulla VPS chiede GLIBC 2.39.

## Zellij installato

- `/usr/bin/zellij` sul PC: `zellij-git 0.46.0.r3.gd9df94c` (AUR), che dice `zellij 0.47.0` ma è v0.46.0 più 3 commit
  (2026-12-05). Gli e2e locali girano su questo binario. Un aggiornamento di `zellij-git` sostituisce le build locali;
  `/usr/bin/zellij.bak` è una copia del 2026-11-14.
- Sulla VPS gli e2e girano su `/usr/local/bin/zellij`: dal 2026-12-08 la build di `dist` con ICH-678 (`608bd1661`;
  `38ea613d0` aggiunge solo il CHANGELOG), compilata sul PC, sha256 `3125a878…`, dice `zellij 0.47.0`. 33/33 con
  ICH-670 sulla build precedente. L'harness avvisa che si aspetta 0.46.x: è solo un avviso. Le sessioni aperte prima
  dell'installazione usano il server vecchio fino al riavvio.
- Clone di Zellij: `/mnt/data/Sviluppo/Progetti/Fork/20261112_zellij` (remote `origin` = `ichelema/zellij`, `upstream`
  = `zellij-org/zellij`).
- PR upstream dell'utente: zellij#5906 (fork `ichelema/zellij`, branch `fix/report-program-status-record-changes`,
  head `2b13473c`), riaperta il 2026-11-15 dopo la chiusura automatica (regola 5); il testo l'ha riscritto l'utente:
  per cambiarlo parti da quello pubblicato. zellij#5874 (branch `fix/no-frames-boundaries-viewport-offset`). Le due
  PR aggiungono la riga del CHANGELOG nello stesso punto: quando una entra, l'altra va riallineata. zellij#6046
  (branch `fix/serialize-collapsed-pane-neighbors`, salvataggio in modalità mini) e zellij#6102 (branch
  `fix/collapsed-pane-new-neighbor`, ICH-678, aperta il 2026-12-08) toccano le stesse funzioni di
  `tiled_panes/mod.rs`: in `dist` convivono le due registrazioni (`places_beside_covered_panes`,
  `places_without_collapsed_panes`) e `geoms_with_spaces_given_back` resta quella di #6046.
- `dist` riceve `upstream/main` con un merge separato («Merge remote-tracking branch 'upstream/main' into dist»). I
  branch `fix/*` partono da `upstream/main`; un fix nuovo entra in `dist` da solo, con un cherry-pick, senza i commit
  upstream arrivati nel frattempo (scelta dell'utente, ICH-678). Dopo l'apertura della PR upstream, la riga del
  CHANGELOG va sul branch e in `dist` («docs(changelog): add PR #N»).
- La build release di Zellij sulla VPS esaurisce le risorse e ferma la sessione (2026-12-08): la compila l'utente sul
  PC e la copia con `scp target/release/zellij infomaniak:<path>`. I test di `zellij-server` (`cargo test -p
  zellij-server --lib`, prima build circa 3 min) girano sulla VPS senza problemi.

## Produzione

- Il wasm sta in `~/.config/zellij/plugins/zj_radar.wasm`, la CLI in `~/.local/bin/zj-radar`. Tutti e due sono gestiti
  da chezmoi (repository pubblico `ichelema/dotfiles`): cambia la sorgente (`chezmoi source-path <target>`), poi
  `chezmoi apply <target>` dei soli target, poi commit e push dei dotfiles. Non copiare solo sulla destinazione.
- Il grant in `~/.cache/zellij/permissions.kdl` è legato al path del wasm.
- Build in produzione al 2026-12-21: release di `main` `4ad9942` (ICH-785: anteprima fallita di un peer richiesta di
  nuovo a una push; ICH-761: righe delle sessioni rientrate sotto il titolo, frecce dei peer in accent, glifo `■` del
  servizio; wasm `ffc50b79…`, CLI `c4686fb0…` che incorpora quel wasm), compilata e applicata sulla VPS (dotfiles
  `2797cfe`). Il wasm release si chiama `target/wasm32-wasip1/release/zj_radar.wasm`. L'altra macchina la riceve con
  `chezmoi git -- pull --ff-only` e `chezmoi apply` dei due target (wasm, CLI). Backup delle build precedenti sulla
  VPS: `638ba11` in `~/.claude/tmp/zj-radar-bak-20261221-638ba11/`, `d1bdd02` in
  `~/.claude/tmp/zj-radar-bak-20261219-d1bdd02/`, `3c47344` in
  `~/.claude/tmp/zj-radar-bak-20261217-3c47344/`, `4508978` in
  `~/.claude/tmp/zj-radar-bak-20261215-2712e28/`, `2712e28` in
  `~/.claude/tmp/zj-radar-bak-20261215-2712e28-blend085/`, `8c2ea89` in `~/.claude/tmp/zj-radar-bak-20261215-8c2ea89/`.
  Le sessioni Zellij aperte usano il plugin vecchio fino al riavvio.
- Il repository dei dotfiles ha `pull.rebase=true`: con un file modificato da un'altra sessione,
  `chezmoi git -- pull --ff-only` fallisce («Eseguine il commit o lo stash») anche se il remoto non tocca quel file.
  Usa `chezmoi git -- fetch` e `chezmoi git -- merge --ff-only @{u}`, che lascia intatto il file, e committa solo i
  tuoi file per nome.
- Il blocco zsh di `setup shell` è attivo in `~/.config/zsh/.zshrc` tramite `.chezmoitemplates/zsh/zshrc.linux` (il
  `CLAUDE.md` del repository chezmoi dice «zsh solo Windows»: non è vero).
- `chezmoi apply` senza TTY si ferma con «has changed since chezmoi last wrote it» e non applica nessun target se
  la destinazione è cambiata fuori da chezmoi: controlla con `chezmoi diff` che la sola differenza sia la tua, poi
  `chezmoi apply --force <target>` (2026-12-15, `config.kdl`).
- `chezmoi diff` qui apre meld: usa `--use-builtin-diff --no-pager`. Un `chezmoi apply` completo toglie chiavi runtime
  da `~/.pi/agent/settings.json`: applica solo i target che servono.
- Keybind dell'utente per il radar (`config.kdl.tmpl`): la modalità `tmux`, aperta da `Alt+a` (blocco `shared`) o da
  `Alt+.` e poi `a`, ha ←/→ `attention-prev`/`attention-next`, ↑ `session-next`, ↓ `session-prev`, `b`
  `sidebar-toggle`.

## Linear

- Progetto «Zj-radar», id `11981daf-93fb-4ad8-a70b-a046125486eb`; team `ICH`, id
  `cfd58b01-0302-4be7-ae36-813de0c11a23`. Stato Backlog `9ffd5a87-06e5-4271-9d99-0ecb413bdab5`, stato Blocked
  `522b31b7-e10b-40c3-90c5-71d45130f665` (tipo backlog, creato il 2026-11-15 su richiesta dell'utente).
- Le issue del progetto non hanno label, tranne ICH-494 (`ready-for-agent`, `Feature`). La label `lang:en` non esiste.
- Client: `python3 /home/ichelema/.claude/skills/trinity/skills/linear/scripts/linear.py`. In auto mode le scritture
  passano solo se l'utente le chiede. Prima di riprovare una mutation, controlla che non sia già passata.
- Una magic word `Refs ICH-…` aggancia la issue alla PR: l'automazione la sposta a In Progress all'apertura e di nuovo
  al merge. Una magic word verso una issue già Done la riapre.

## Hindsight

- Bank `zj-radar`, server sulla VPS raggiunto con un tunnel SSH su `127.0.0.1:8888`. «mcp-remote: fetch failed» vuol
  dire tunnel caduto: `HINDSIGHT_SSH_TUNNEL=hindsight-vps bash /Dati/AI/Claude/Trinity/hooks/hindsight/hindsight-ensure-up.sh`,
  poi riprova il tool.
- In auto mode il classificatore ha negato un retain subito dopo `gh pr merge` («Merge Without Review»).
