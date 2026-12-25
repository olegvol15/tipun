# Changelog

All notable changes to tipun are documented in this file. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and tipun follows
[Semantic Versioning](https://semver.org/).

## [1.0.0] - 2026-12-25

The first stable release: the rules, the shell integration, `tipun report`, `tipun rules` and
`TIPUN_SKIP` are settled, and no suggestion is known to be wrong.

### Added

- Commands with escaped spaces (`cat my\ file | grep x`) and commands split over several lines
  with a trailing `\` now get tips. Suggestions keep the backslash.

## [0.1.9] - 2026-12-22

### Added

- Every rule has a stable name, such as `useless-cat` or `git-checkout`. `tipun rules` lists them
  all with an example and the tip it gives, and `tipun report` shows the rule name with each tip.
- `TIPUN_SKIP` turns single rules off by name: `export TIPUN_SKIP=egrep,useless-cat`. It applies
  to the tip after a command, `tipun suggest` and `tipun report`; unknown names are ignored.

## [0.1.8] - 2026-12-22

### Added

- `tipun report` suggests aliases for commands you type 20 times or more (`alias gst='git status'`),
  with names that avoid shell builtins and keywords, commands on `PATH` and your own aliases.
- With `--aliases`, `tipun report` also suggests shell functions for commands you often run in a
  row (`gacp() { [ "$#" -gt 0 ] || return 1; git add . && git commit -m "$@" && git push; }`).
  A function that takes arguments refuses to run without them. Without `--aliases` the report
  prints the command to pass them.
- `tipun report` lists typos you fixed in the next command twice or more: a mistyped command
  name (`cluade` -> `claude`, or `св` -> `cd` typed in the Russian layout) gets an alias, and a
  mistyped git subcommand (`git puah` -> `git push`) is shown. Git aliases and `git-*` commands
  are never taken for typos. zsh users get a pointer to `setopt correct`.

### Fixed

- The zsh hook now passes suffix aliases too (`alias -L; alias -Ls`), and alias names zsh prints
  in quotes (`alias '['=:`) are read correctly, so tipun stays silent when one of them could
  change a command.

## [0.1.7] - 2026-12-18

### Added

- `tipun report` reads your zsh or bash history file and shows which tips your past commands
  would have got, how many of them tipun can read, and your most used commands. It runs only
  when you ask, writes nothing and sends nothing; the prompt hook still never reads history.
  Pick the file with `--file` and the format with `--shell zsh|bash`.

### Changed

- Commands with a leading `~` or `~/` (`cat ~/app.log | grep x`) now get tips. `~user`, `~+`,
  `~-` and a quoted `~` still get none.

## [0.1.6] - 2026-12-13

### Added

- `egrep 'a|b' file` -> `grep -E 'a|b' file`, and `fgrep` -> `grep -F`.
- `cat file | shasum` -> `shasum < file`, also for `sha1sum`, `sha256sum`, `md5sum`, `md5`,
  `base64`, `xxd` and `od`.
- `cat file | awk '{print $1}'` -> `awk '{print $1}' < file`, and `cat file | jq .name` ->
  `jq .name < file`. awk programs that run commands, redirect output or change their input list
  get no tip.

### Changed

- The zsh hook passes your aliases to tipun, as the bash hook already did. A tip that runs a
  command you did not type (`egrep` -> `grep -E`) is shown only when that command is not an alias.

## [0.1.5] - 2026-12-03

### Added

- `git stash apply && git stash drop` -> `git stash pop`, also with `-q` or a stash number.
- `git log --pretty=oneline --abbrev-commit` (or `--format=oneline`) -> `git log --oneline`.
- `git checkout .` -> `git restore .`.
- `git status -s -b` -> `git status -sb`.

### Changed

- `git checkout -b x`, `git checkout -- f` and `git checkout .` get no tip when stderr is
  redirected (`2>&1`, `2> log`), because checkout prints messages there that restore does not.

## [0.1.4] - 2026-11-23

### Added

- bash support: add `eval "$(tipun init bash)"` to the end of `~/.bashrc`. Works with bash 3.2
  (macOS) and later, keeps other `PROMPT_COMMAND` hooks, and stays silent when an alias changes
  the command. Login shells (macOS Terminal starts bash as one) read `~/.bash_profile` instead, so
  make sure it sources `~/.bashrc`.
- `git reset HEAD f` -> `git restore --staged f`.
- `mkdir a && mkdir a/b` -> `mkdir -p a/b`.
- `grep x file | head -n 5` -> `grep -m 5 x file` at the end of a chain. Unlike the original, the
  suggestion exits 1 when nothing matches.
- `grep -v x file | grep -v y` -> `grep -v -e x -e y file`.
- `cat file | cut ...` and `cat file | sed ...` -> `cut ... file`, `sed ... file`.

### Changed

- `grep x f | wc -l` gets no tip when a `grep --color=auto` alias is active or when `wc` redirects
  stderr (`2>&1`, `2> err`), because the suggested grep would then print color codes or its own
  warnings there.

## [0.1.3] - 2026-11-11

### Added

- Commands joined with `&&` are now understood, and tips apply to any part of the chain:
  `cd src && cat f | grep x` -> `cd src && grep x f`. `;`, `||` and `&` still keep tipun silent.
- Repeated commands are merged into one call: `touch a && touch b` -> `touch a b`, also for rm,
  mkdir, chmod, `cp a dir/`, `git add`, `git rm -q` and `git branch -d`.
- `cd .. && cd ..` -> `cd ../..`.
- `git branch x && git checkout x` (or `git switch x`) -> `git switch -c x`.

### Fixed

- Automatic updates run the install script from the new release's tag instead of `main`, and only
  one update runs at a time.
- Commands containing control characters or bidi overrides are ignored, so a printed tip can no
  longer send escape sequences to the terminal.

## [0.1.2] - 2026-11-08

### Added

- Tips are drawn in a box on the terminal, with the suggestion in bold green. `NO_COLOR=1` turns
  off colors. When the box does not fit or the output is not a terminal, tipun prints the plain
  two lines as before.
- Git tips: `git checkout -b x` -> `git switch -c x`, `git checkout -- f` -> `git restore f`, and
  the deprecated `git stash save msg` -> `git stash push -m msg`.

## [0.1.1] - 2026-11-07

### Added

- One-line install: `curl -fsSL https://raw.githubusercontent.com/olegvol15/tipun/main/install.sh | sh`.
  It downloads the binary for your platform, verifies its SHA-256 checksum and installs it to
  `~/.local/bin`. `TIPUN_VERSION` and `TIPUN_INSTALL_DIR` choose the release and the directory.
- Automatic updates for copies installed with the install script: once a day tipun checks GitHub
  for a newer release in the background, installs it, and shows `tipun updated to vX.Y.Z` on the
  next prompt. `tipun update` updates right away; `TIPUN_NO_UPDATE=1` turns it off. Copies
  installed with v0.1.0 or `cargo install` do not update themselves; rerun the install line once.
- Bundle separate short flags: `ls -l -a` -> `ls -la`, `rm -r -f dir` -> `rm -rf dir`,
  `git commit -a -m msg` -> `git commit -am msg`, also for cp, mv, mkdir, touch and grep.

### Changed

- tipun now contacts GitHub once a day to check for updates. It still sends no command text and
  uses no AI.

### Fixed

- Grep tips now appear when `grep` is aliased to add only `--color=auto` or `--exclude-dir=...`,
  as oh-my-zsh does. Other aliases still keep tipun silent.

## [0.1.0] - 2026-11-07

### Added

- zsh integration: `eval "$(tipun init zsh)"` in `~/.zshrc` shows a tip on stderr after a command
  that could be written more simply. tipun stays silent after failed commands, when `CI` or
  `TIPUN_DISABLE` is set, and when aliases change the command (for example `alias cat=bat`).
- `tipun suggest <CMD>` prints the suggested rewrite of a command, or exits 1 when there is none.
- `TIPUN_DEBUG=1` explains why tipun stayed silent.
- Rewrite `cat FILE | grep/head/tail/sort/uniq ...` to pass the file directly, and
  `cat FILE | wc -l` or `cat FILE | tr ...` to read it with `<`.
- Rewrite `sort ... | uniq` to `sort -u ...`.
- Rewrite `grep ... | wc -l` at the end of a pipeline to `grep -c ...`. Unlike the original, the
  suggestion exits 1 when nothing matches, and on macOS the count is printed without padding.
- Output redirects such as `> out.txt` and `2>/dev/null` are kept in the suggestion. tipun stays
  silent when a redirect could change the result, such as writing to the file being read.
- Prebuilt binaries for macOS (arm64, x86_64) and Linux (musl, x86_64 and arm64).

[1.0.0]: https://github.com/olegvol15/tipun/releases/tag/v1.0.0
[0.1.9]: https://github.com/olegvol15/tipun/releases/tag/v0.1.9
[0.1.8]: https://github.com/olegvol15/tipun/releases/tag/v0.1.8
[0.1.7]: https://github.com/olegvol15/tipun/releases/tag/v0.1.7
[0.1.6]: https://github.com/olegvol15/tipun/releases/tag/v0.1.6
[0.1.5]: https://github.com/olegvol15/tipun/releases/tag/v0.1.5
[0.1.4]: https://github.com/olegvol15/tipun/releases/tag/v0.1.4
[0.1.3]: https://github.com/olegvol15/tipun/releases/tag/v0.1.3
[0.1.2]: https://github.com/olegvol15/tipun/releases/tag/v0.1.2
[0.1.1]: https://github.com/olegvol15/tipun/releases/tag/v0.1.1
[0.1.0]: https://github.com/olegvol15/tipun/releases/tag/v0.1.0
