# Comandi

Verifiche, e2e, prove dal vivo, produzione e strumenti, con le note per eseguirli. I comandi base del progetto sono
anche in [AGENTS.md](../AGENTS.md), «Commands». Ogni comando che avvia Zellij parte con `env -u HISTFILE` (regola 6).

## Verifiche

Da eseguire nel worktree della issue, al passo 2, a ogni round di fix e prima di ogni push:

```sh
just fmt                      # controlla l'exit code: con l'output nascosto un «command not found» non si vede
cargo fmt --all --check
cargo test --workspace
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo build --release --target wasm32-wasip1 -p zj-radar-plugin
env -u HISTFILE just test-e2e < /dev/null  # dal vivo, circa 190 s; base: 39/39 dopo ICH-753
```

- `just ci` raccoglie fmt, test, clippy, build wasm e `test-bash`. Con i job di default può morire per la memoria
  (exit 137, 11 GB): usa `CARGO_BUILD_JOBS=4 just ci`.
- Dopo uno spostamento di codice lancia `just ci` completo, non solo i test: un import usato solo dai test passa
  `cargo test` e fa fallire clippy (ICH-656).
- `just ci` fa clippy solo sull'host. `cargo clippy --release --target wasm32-wasip1 -p zj-radar-plugin -- -D warnings`
  dà 3 errori preesistenti in `lib.rs` (`u32::from(ids.client_id)`, due `col as usize`): non sono regressioni.
- `just review` accetta le modifiche volute agli snapshot insta. `cargo-insta` non è installato sulla VPS: uno
  snapshot nuovo si scrive con `INSTA_UPDATE=always cargo test -p zj-radar-plugin <test>`.
- Clippy dopo `touch` o `cargo clean -p zj-radar`: per conferma filtra l'output per `Checking zj-radar v`.

## Test fuori da cargo

- I binari dei test stanno in `target/debug/build/<crate>/<hash>/out/<test>-<hash>`, non in `target/debug/deps`. Il
  path esatto: `cargo test --no-run --message-format=json` (campo `executable`).
- Lanciato fuori da cargo, `assert_cmd::cargo_bin` non trova `zj-radar`: passa
  `CARGO_BIN_EXE_zj-radar=<target>/debug/zj-radar`.

## e2e

- `ZJR_E2E_PLUGIN_WASM=<path>` punta l'harness a un altro wasm, per esempio per un confronto con il wasm di `main`.
  Impostata vuota rompe il test: toglila con `env -u`. Con un `CARGO_TARGET_DIR` separato serve sempre: l'harness
  cerca il wasm in `<worktree>/target/wasm32-wasip1/release/zj_radar.wasm`, non nel target scelto.
- L'harness lascia una cartella `/tmp/zjradar-e2e-<sessione>` a ogni run.
- e2e in CI a mano (`e2e.yml` è spento, [ambiente.md](ambiente.md)):

  ```sh
  gh workflow enable e2e.yml -R ichelema/zj-radar
  gh workflow run e2e.yml -R ichelema/zj-radar --ref <branch>
  ```

  Poi l'utente esegue `gh workflow disable e2e.yml -R ichelema/zj-radar`. Per il funnel:
  `gh workflow run funnel.yml -R ichelema/zj-radar -f version=v0.13.0`.

## Prove dal vivo

- Sessione isolata che non tocca quelle dell'utente:

  ```sh
  env -u HISTFILE ZELLIJ_SOCKET_DIR=/tmp/zjrs tmux -L zjrs new-session -d -s a -x 160 -y 40 "zellij -s zjr-smoke"
  ```

  Aspetta « RADAR» o `Allow?` con un until-loop su `tmux -L zjrs capture-pane -p -t a` (il `sleep` in primo piano da
  solo è bloccato), poi `tmux -L zjrs kill-server` e `zellij delete-session` con lo stesso `ZELLIJ_SOCKET_DIR`.
- Senza grant, il prompt di Zellij compare nel pane del rail: prima `zellij action move-focus left`, poi `y`.
- Stato di prova nella shell dell'utente: un `printf` OSC 7501 digitato nel pane non arriva al rail, perché il prompt
  lancia comandi esterni e alla loro fine Zellij scarta i record transitori. Emetti lo stato da uno script che poi
  resta in primo piano (`printf …; sleep 20`), come fa un agente vero (provato il 2026-12-12).
- Una sessione `attach --create-background` senza client non mostra niente nei pane e non applica il layout dei tab
  nuovi: dai un client in una PTY
  (`sleep 30 | script -qfc "stty rows 40 cols 100; zellij ..." /dev/null`) o un client tmux.
- Con HOME o cache isolate passa lo stesso `XDG_CACHE_HOME` anche a `zellij ls` e `zellij action`: altrimenti `ls`
  mostra l'id della sessione al posto del nome. Non cambiare `XDG_DATA_HOME`: mise legge le installazioni da lì.
- Socket Zellij: path massimo 107 byte, usa una cartella corta in `/tmp`.
- Una sessione isolata lanciata da una shell che sta dentro Zellij (la sessione di Claude Code sulla VPS) va avviata
  senza `ZELLIJ`, `ZELLIJ_PANE_ID`, `ZELLIJ_SESSION_ID` e `ZELLIJ_SESSION_NAME` e con `--new-session-with-layout`:
  altrimenti `--layout` prova ad aprire il layout nella sessione corrente e risponde «There is no active session!».
- Prova di geometria della rail (ICH-678): tmux a 262 colonne, layout `zsh.kdl` dell'utente, toggle con
  `zellij -s <s> pipe --name zj_radar.cmd.v1 -- sidebar-toggle`, controllo che i terminali di
  `action list-panes -j -g` partano subito dopo la rail mostrata e arrivino a 262. Ripeti ogni caso più volte: con
  lo Zellij senza fix l'esito è casuale.
- Prima di riusare il nome di una sessione dopo `tmux kill-server`:
  `zellij kill-all-sessions -y; zellij delete-all-sessions -y` con lo stesso ambiente.
- Colori della rail dal vivo (ICH-702): `tmux -L <s> capture-pane -e -p` dà le SGR truecolor `38;2;r;g;b` che Zellij
  emette; leggile con `perl` (`grep -E` non riconosce `\x1b`) e confronta una riga con la cella `▌` dello stesso
  frame, non con un valore fisso. Un agente finto come pane `command="bash"` con `agent.sh <ctl>` (`tail -n0 -F` più
  un `printf` OSC 7501 per riga) tiene il primo piano costante. `session_tree` si accende dal vivo con
  `zellij -s <s> pipe --name zj_radar.config.v1 -- '{"session_tree":true}'`.
- La ricetta della verifica dal vivo di `2_work-verify` (HOME, cache e socket isolati, tmux `-L zjv`, permessi
  pre-concessi, pipe e colori) è nella skill `.claude/skills/verify/SKILL.md` del checkout principale, fuori da git
  (provata il 2026-12-15).
- Ricetta dell'ambiente dal vivo (le cartelle dello scratchpad delle sessioni vecchie non esistono più): una cartella
  con `run.sh <sessione>` e `layout.kdl` (tab «uno» e «due»), il wasm copiato in `radar.wasm` dopo la build, i permessi
  pre-concessi in `cache/zellij/permissions.kdl` (compreso `ReadPaneContents`), e
  `osc.sh state=working app=claude-code 'msg=Testo' [id=t1] [kind=permission] [progress=40]` per emettere OSC 7501.
  Avvio con `XDG_CACHE_HOME=<cartella>/cache ZELLIJ_SOCKET_DIR=/tmp/zjrad-sock` e tmux `-L zjrad`.
- Lettura dello stato: attention dei tab con `zellij action list-tabs -j | jq '.[].attention'`; schermo di un pane con
  `zellij action dump-screen -p terminal_N`; geometria con `zellij -s <s> action list-panes -g -s`.
- Config KDL: `zellij --config <file> setup --check` risponde «Well defined».
- Log del plugin: `eprintln!("ZJDBG …")` finisce in `/tmp/zellij-1001/zellij-log/zellij.log`, condiviso con le sessioni
  reali. Filtra per prefisso e togli i log prima del commit.
- Prove con gli agenti: Claude Code con `--permission-mode default --settings '{"disableAllHooks":true}' --model haiku`
  (l'utente ha la modalità auto e hook lenti). Codex 0.167 accetta `-a` solo `on-request|never`.

## Produzione

Solo su richiesta dell'utente (regola 3):

1. Build release di `main`: `cargo build --release --target wasm32-wasip1 -p zj-radar-plugin` e la CLI, che incorpora
   il wasm (controlla lo sha256 incorporato).
2. Backup del wasm e della CLI in `~/.claude/tmp/zj-radar-bak-<data>-<commit>/`.
3. Copia nelle sorgenti chezmoi (`chezmoi source-path ~/.config/zellij/plugins/zj_radar.wasm`,
   `chezmoi source-path ~/.local/bin/zj-radar`), poi `chezmoi apply` dei due target, commit e push dei dotfiles.
4. Sulla VPS: `chezmoi git pull` e `chezmoi apply` dei due target.
5. `zj-radar setup zellij --check` e la prova di fumo della sessione isolata («Prove dal vivo»).

## Strumenti

- `cargo-deny` non è installato: binario della release GitHub
  (`cargo-deny-<tag>-x86_64-unknown-linux-musl.tar.gz`) nello scratchpad, poi
  `cargo-deny --all-features --locked check advisories licenses sources`: sono gli argomenti di `cargo-deny-action`
  in CI. La 0.22.3 passa dopo ICH-679; resta il warning `yanked` di `pin-project-lite`. RUSTSEC-2026-0459 (`libsqlite3-sys` via `zellij-utils` 0.46.0) è ignorata in `deny.toml`:
  togli la voce al bump di `zellij-tile`. Un'advisory nuova si chiude con `cargo update -p <crate>` solo se la versione
  corretta è compatibile semver con i vincoli dell'albero (`cargo tree -i <crate>`); altrimenti serve il bump del
  crate che la tira dentro, oppure un `ignore` motivato in `deny.toml`.
- Demo: `./demo/record.sh --release` con `XDG_CACHE_HOME=<scratchpad>/demo-cache`, altrimenti lo script scrive il
  grant nel `permissions.kdl` reale.
- Compilare Zellij (binario release solo sul PC: sulla VPS esaurisce le risorse, vedi [ambiente.md](ambiente.md)):
  `openssl-sys` rifiuta OpenSSL 4.1 di sistema. Usa il pacchetto `openssl-3`:
  `PKG_CONFIG_PATH=/usr/lib/openssl-3/pkgconfig OPENSSL_LIB_DIR=/usr/lib/openssl-3 OPENSSL_INCLUDE_DIR=/usr/include/openssl-3 RUSTFLAGS="-C link-arg=-Wl,-rpath,/usr/lib/openssl-3"`.
  Binario release senza plugin da sorgente:
  `cargo build --release --no-default-features --features "vendored_curl,web_server_capability,terminal"` (circa
  15 min); `cargo xtask build --release` dura circa 19 min. `grid_tests::whole_screens_match_their_golden` fallisce
  anche su upstream pulito in questo ambiente.
- Versioni di Zellij in nixpkgs: leggi `pkgs/by-name/ze/zellij-unwrapped/package.nix` su raw.githubusercontent.com.
