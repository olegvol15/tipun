<p align="center">
  <img src="assets/logo.svg" alt="tipun, a mint pixel creature with a terminal prompt face" width="160">
</p>

<h1 align="center">tipun</h1>

A small terminal coach. tipun watches the commands you run in your shell and occasionally
suggests a cleaner way to write the same command.

```
$ cat app.log | grep ERROR
...

╭ tipun ──────────────────────────────────────────╮
│ grep ERROR app.log                              │
│ grep can read the file itself, no need for cat. │
╰─────────────────────────────────────────────────╯
```

Set `NO_COLOR=1` to turn off colors. When the box does not fit the terminal, or the output is not
a terminal, tipun prints the same tip on two plain lines.

## Principles

- **No AI.** Suggestions come from hand-written rules, not from a model, and your commands never
  leave your machine.
- **Deterministic.** Suggestions come from parsing the command, not from guessing.
- **Silent when unsure.** tipun only suggests a rewrite when it is confident the behavior is the
  same. A missed tip is fine; a wrong one is not.
- **Short.** One tip on stderr after a command that could be written more simply, and nothing
  otherwise.

## Status

Early development, zsh and bash. tipun knows a small set of rewrites:

| You type | tipun suggests | Rule |
|---|---|---|
| `cat file \| grep x` | `grep x file` | `useless-cat` |
| `cat file \| wc -l`, `cat file \| shasum` | `wc -l < file`, `shasum < file` | `useless-cat` |
| `cat file \| awk '{print $1}'`, `cat file \| jq .name` | `awk '{print $1}' < file`, `jq .name < file` | `useless-cat` |
| `sort file \| uniq` | `sort -u file` | `sort-uniq` |
| `grep x file \| wc -l` | `grep -c x file` | `grep-count` |
| `grep x file \| head -n 5` | `grep -m 5 x file` | `grep-head` |
| `grep -v x file \| grep -v y` | `grep -v -e x -e y file` | `grep-v-merge` |
| `egrep 'a\|b' file`, `fgrep a.b file` | `grep -E 'a\|b' file`, `grep -F a.b file` | `egrep` |
| `ls -l -a`, `rm -r -f dir`, `git status -s -b` | `ls -la`, `rm -rf dir`, `git status -sb` | `bundle-flags` |
| `git checkout -b x`, `git checkout -- f`, `git checkout .` | `git switch -c x`, `git restore f`, `git restore .` | `git-checkout` |
| `git stash save wip` | `git stash push -m wip` | `git-stash` |
| `touch a && touch b`, `git add a && git add b` | `touch a b`, `git add a b` | `merge-repeated` |
| `cd .. && cd ..` | `cd ../..` | `cd-parent` |
| `mkdir a && mkdir a/b` | `mkdir -p a/b` | `mkdir-parents` |
| `git branch x && git checkout x` | `git switch -c x` | `git-branch-switch` |
| `git reset HEAD f` | `git restore --staged f` | `git-reset` |
| `git stash apply && git stash drop` | `git stash pop` | `git-stash-pop` |
| `git log --pretty=oneline --abbrev-commit` | `git log --oneline` | `git-log` |

## Install

On macOS or Linux:

```
curl -fsSL https://raw.githubusercontent.com/olegvol15/tipun/main/install.sh | sh
```

The script downloads the binary for your platform from the latest release, checks its SHA-256
checksum and installs it to `~/.local/bin`. Set `TIPUN_INSTALL_DIR` to install elsewhere, or
`TIPUN_VERSION` (for example `v0.1.0`) to pick a release.

To install by hand instead, download the archive for your platform from the
[latest release](https://github.com/olegvol15/tipun/releases/latest): macOS (`aarch64-apple-darwin`,
`x86_64-apple-darwin`) or Linux (`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`).
For example, on an Apple Silicon Mac:

```
curl -LO https://github.com/olegvol15/tipun/releases/download/v0.1.2/tipun-0.1.2-aarch64-apple-darwin.tar.gz
shasum -a 256 tipun-0.1.2-aarch64-apple-darwin.tar.gz
tar -xzf tipun-0.1.2-aarch64-apple-darwin.tar.gz
mkdir -p ~/.local/bin
mv tipun-0.1.2-aarch64-apple-darwin/tipun ~/.local/bin/
```

Compare the checksum with the `.sha256` file next to the archive, and make sure `~/.local/bin` is
on your `PATH`. With a Rust toolchain you can instead build from a checkout:
`cargo install --path .`.

Then add the hook to your shell's startup file:

```
echo 'eval "$(tipun init zsh)"' >> ~/.zshrc     # zsh
echo 'eval "$(tipun init bash)"' >> ~/.bashrc   # bash
```

In bash, keep the line at the end of `~/.bashrc`, after other tools that set `PROMPT_COMMAND`.
Login shells (macOS Terminal starts bash as one) read the first of `~/.bash_profile`,
`~/.bash_login` and `~/.profile` instead, so make sure that file sources `~/.bashrc`:
`[ -f ~/.bashrc ] && . ~/.bashrc`.
bash reads the command from history, so with `HISTCONTROL=ignoredups` (Ubuntu's default) a
command repeated right away gets no second tip, and history must be on.

## Usage

Open a new shell and type, for example, `sort file | uniq`. tipun stays silent after failed
commands, when `CI` is set, and when aliases change the command (for example `alias cat=bat`).
Aliases that only add `--color=auto` or `--exclude-dir=...` to `grep`, like the one oh-my-zsh
defines, are fine. A tip that swaps in another command (`egrep` -> `grep -E`) is skipped when that
command is an alias.
Set `TIPUN_DISABLE=1` to turn it off, or `TIPUN_DEBUG=1` to see why it stayed silent. To turn off
single rules, list their names (see `tipun rules`) in `TIPUN_SKIP`, for example
`export TIPUN_SKIP=egrep,useless-cat`; names tipun does not know are ignored.

To see which tips your past commands would have got, run:

```
tipun report
```

It reads your shell history (`~/.zsh_history` or `~/.bash_history`, or `$HISTFILE`; pass
`--file` and `--shell zsh|bash` for another one) and prints how many commands tipun can read,
each tip with its rule name and how often it applies, and your most used commands. It only prints: nothing is
saved or sent anywhere.

For commands you type 20 times or more, the report also suggests an alias, such as
`alias gcm='git commit -m'`. Its name is never a shell builtin or a command on your `PATH`. To
skip your own aliases too, pass them in: `tipun report --aliases "$(alias -L; alias -Ls)"` in zsh,
`tipun report --aliases "$(alias)"` in bash. Copy the lines you like into your shell config.

With your aliases passed in, the report also suggests a shell function for 2 or 3 commands you
run in a row 10 times or more, such as
`gacp() { [ "$#" -gt 0 ] || return 1; git add . && git commit -m "$@" && git push; }`. It runs
exactly what you typed, stops at the first command that fails, and does nothing when it needs
arguments and gets none. Commands with pipes or redirects, builtins that act differently inside a
function (`set`, `declare`, `source`) and your aliases are never part of one.

The report also lists typos you fixed in the next command twice or more: a command name that is
not a command (`cluade` -> `claude`, or `св` -> `cd` typed with the Russian keyboard layout) or a
git subcommand (`git puah` -> `git push`; your git aliases and `git-*` commands are skipped). A mistyped command name gets an alias such as
`alias cluade=claude`, and zsh users get a pointer to `setopt correct`.

## Updates

A copy installed with the install script updates itself. Once a day tipun checks GitHub for a
newer release in the background and installs it; the next prompt shows `tipun updated to vX.Y.Z`.
Run `tipun update` to update right away, or set `TIPUN_NO_UPDATE=1` to turn this off. Copies
installed with `cargo install` are not touched; update those with cargo.

To try a command without the hook:

```
tipun suggest 'cat app.log | grep ERROR'
```

`tipun rules` lists every rule by name, with an example and what it suggests.

## Building

Requires a Rust toolchain ([rustup](https://rustup.rs)).

```
cargo build
cargo test
```

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in
tipun by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any
additional terms or conditions.
