mod args;
mod expanded;
mod functions;
mod history;
mod lexer;
mod parser;
mod render;
mod report;
mod rules;
mod shell_words;
mod shortcuts;
mod slips;
mod tip;
mod update;

use std::env;
use std::fs;
use std::io::{self, IsTerminal};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{self, ExitCode};

use clap::{Parser, Subcommand, ValueEnum};

use expanded::AliasKind;
use lexer::{Redirect, Word};
use parser::Chain;

#[derive(Parser)]
#[command(name = "tipun", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Suggest {
        command: String,
    },
    Analyze {
        #[arg(long, allow_hyphen_values = true)]
        command: String,
        #[arg(long, allow_hyphen_values = true)]
        expanded: Option<String>,
        #[arg(long, allow_hyphen_values = true)]
        aliases: Option<String>,
        #[arg(long, default_value_t = 0)]
        exit_code: i32,
        #[arg(long)]
        columns: Option<String>,
    },
    Init {
        shell: Shell,
    },
    Update {
        #[arg(long)]
        quiet: bool,
    },
    Rules,
    Report {
        #[arg(long)]
        file: Option<PathBuf>,
        #[arg(long)]
        shell: Option<Shell>,
        #[arg(long, allow_hyphen_values = true)]
        aliases: Option<String>,
    },
}

#[derive(Clone, ValueEnum)]
enum Shell {
    Zsh,
    Bash,
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) if env::args().nth(1).as_deref() == Some("analyze") => {
            if debug() {
                eprintln!("{err}");
            }
            return ExitCode::SUCCESS;
        }
        Err(err) => err.exit(),
    };

    match cli.command {
        Command::Suggest { command } => suggest(&command),
        Command::Analyze {
            command,
            expanded,
            aliases,
            exit_code,
            columns,
        } => {
            let shell = ShellContext {
                expanded: expanded.as_deref(),
                aliases: aliases.as_deref(),
            };
            analyze(&command, &shell, exit_code, columns.as_deref());
            ExitCode::SUCCESS
        }
        Command::Init { shell } => {
            match shell {
                Shell::Zsh => print!("{}", include_str!("init.zsh")),
                Shell::Bash => print!("{}", include_str!("init.bash")),
            }
            ExitCode::SUCCESS
        }
        Command::Update { quiet } => update(quiet),
        Command::Rules => {
            print!("{}", list_rules());
            ExitCode::SUCCESS
        }
        Command::Report {
            file,
            shell,
            aliases,
        } => report(file, shell, aliases.as_deref()),
    }
}

fn report(file: Option<PathBuf>, shell: Option<Shell>, aliases: Option<&str>) -> ExitCode {
    let Some(shell) = shell.or_else(login_shell) else {
        eprintln!("tipun report: cannot tell the shell; pass --shell zsh or --shell bash");
        return ExitCode::from(1);
    };
    let default = || {
        let name = match shell {
            Shell::Zsh => ".zsh_history",
            Shell::Bash => ".bash_history",
        };
        env::var_os("HOME").map(|home| PathBuf::from(home).join(name))
    };
    let Some(path) = file
        .or_else(|| env::var_os("HISTFILE").map(PathBuf::from))
        .or_else(default)
    else {
        eprintln!("tipun report: HOME is not set; pass --file");
        return ExitCode::from(1);
    };
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(err) => {
            let path = report::visible(&path.display().to_string());
            eprintln!("tipun report: cannot read {path}: {err}");
            return ExitCode::from(1);
        }
    };
    let entries = history::entries(&bytes, &shell);
    let alias_list = aliases.and_then(expanded::alias_list);
    let alias_names = aliases.map(expanded::alias_names);
    let is_taken = |name: &str| {
        shell_words::is_shell_word(name)
            || alias_names
                .as_ref()
                .is_some_and(|names| names.iter().any(|alias| alias == name))
            || on_path(name)
    };
    let is_runnable = |name: &str| {
        shell_words::is_builtin(name, &shell)
            || alias_list.as_ref().is_some_and(|aliases| {
                aliases
                    .iter()
                    .any(|(kind, alias)| *kind == AliasKind::Command && alias == name)
            })
            || executable_on_path(name)
    };
    let git_aliases = git_aliases();
    let git_exec_path = git_exec_path();
    let is_alias = |name: &str| {
        alias_names
            .as_ref()
            .is_some_and(|names| names.iter().any(|alias| alias == name))
    };
    // An aliased `git` may not run git; zsh global aliases also replace the word after `git`.
    let is_git_command = |word: &str| {
        is_alias("git")
            || is_alias(word)
            || git_aliases
                .as_ref()
                .is_none_or(|aliases| aliases.iter().any(|alias| alias.eq_ignore_ascii_case(word)))
            || git_exec_path
                .as_ref()
                .is_none_or(|dir| is_executable(&dir.join(format!("git-{word}"))))
            || executable_on_path(&format!("git-{word}"))
    };
    let lookup = slips::Lookup {
        is_shell_name: &is_taken,
        is_runnable: &is_runnable,
        is_git_command: &is_git_command,
    };
    let summary = report::summarize(&entries, alias_list.as_deref(), &lookup, &skipped_rules());
    print!(
        "{}",
        report::render(
            &summary,
            &path.display().to_string(),
            &shell,
            alias_list.is_some()
        )
    );
    ExitCode::SUCCESS
}

fn on_path(name: &str) -> bool {
    env::var_os("PATH")
        .is_some_and(|path| env::split_paths(&path).any(|dir| dir.join(name).is_file()))
}

// None when git cannot be asked; then every git word may be an alias. Exit code 1 means none.
fn git_aliases() -> Option<Vec<String>> {
    let output = process::Command::new("git")
        .args(["config", "--get-regexp", r"^alias\."])
        .stdin(process::Stdio::null())
        .stderr(process::Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() && output.status.code() != Some(1) {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let aliases = text
        .lines()
        .filter_map(|line| line.strip_prefix("alias."))
        .map(|line| line.split_whitespace().next().unwrap_or(line).to_string())
        .collect();
    Some(aliases)
}

// git also runs `git-<word>` from its own exec path, which need not be on PATH.
fn git_exec_path() -> Option<PathBuf> {
    let output = process::Command::new("git")
        .arg("--exec-path")
        .stdin(process::Stdio::null())
        .stderr(process::Stdio::null())
        .output()
        .ok()?;
    let path = String::from_utf8(output.stdout).ok()?;
    let path = path.trim_end_matches('\n');
    (output.status.success() && !path.is_empty()).then(|| PathBuf::from(path))
}

fn executable_on_path(name: &str) -> bool {
    env::var_os("PATH")
        .is_some_and(|path| env::split_paths(&path).any(|dir| is_executable(&dir.join(name))))
}

fn is_executable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

fn login_shell() -> Option<Shell> {
    let shell = PathBuf::from(env::var_os("SHELL")?);
    match shell.file_name()?.to_str()? {
        "zsh" => Some(Shell::Zsh),
        "bash" => Some(Shell::Bash),
        _ => None,
    }
}

fn update(quiet: bool) -> ExitCode {
    let message = match update::run(quiet) {
        Ok(update::Outcome::UpToDate) => {
            format!("tipun {} is up to date", env!("CARGO_PKG_VERSION"))
        }
        Ok(update::Outcome::Updated(tag)) => format!("tipun updated to {tag}"),
        Err(update::UpdateError::NotInstalledByScript) => {
            if !quiet {
                eprintln!(
                    "tipun was not installed by install.sh; update it the way you installed it"
                );
            }
            return ExitCode::from(1);
        }
        Err(err) => {
            if !quiet {
                eprintln!("tipun update failed: {err}");
            }
            return ExitCode::from(1);
        }
    };
    if !quiet {
        println!("{message}");
    }
    ExitCode::SUCCESS
}

fn list_rules() -> String {
    let skip = skipped_rules();
    let mut examples = rules::examples();
    examples.sort();
    let mut out = String::new();
    for (name, example) in examples {
        // A test checks that every example gets a suggestion from its own rule.
        let Some((_, suggestion)) = parse(example).and_then(|chain| rules::rewrite(&chain, &[]))
        else {
            continue;
        };
        let skipped = if skip.iter().any(|skipped| skipped == name) {
            " (skipped by TIPUN_SKIP)"
        } else {
            ""
        };
        let rendered = render::render(&suggestion.chain);
        out.push_str(&format!(
            "{name}{skipped}\n        {example}  ->  {rendered}\n        {}\n",
            suggestion.explanation
        ));
    }
    out
}

// Rule names in TIPUN_SKIP, comma-separated. Unknown names are ignored.
fn skipped_rules() -> Vec<String> {
    let Some(value) = env::var_os("TIPUN_SKIP") else {
        return Vec::new();
    };
    let names: Vec<String> = value
        .to_string_lossy()
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(String::from)
        .collect();
    if debug() {
        let known = rules::examples();
        for name in &names {
            if !known.iter().any(|(rule, _)| rule == name) {
                eprintln!("TIPUN_SKIP: no rule named {}", report::visible(name));
            }
        }
    }
    names
}

fn suggest(command: &str) -> ExitCode {
    match parse(command).and_then(|chain| rules::rewrite(&chain, &skipped_rules())) {
        Some((_, rewrite)) => {
            println!("{}", render::render(&rewrite.chain));
            ExitCode::SUCCESS
        }
        None => ExitCode::from(1),
    }
}

// zsh passes the alias-expanded command, bash only its `alias` output; zsh also passes `alias -L`
// and `alias -Ls`.
struct ShellContext<'a> {
    expanded: Option<&'a str>,
    aliases: Option<&'a str>,
}

fn analyze(command: &str, shell: &ShellContext, exit_code: i32, columns: Option<&str>) {
    if env::var_os("CI").is_some() || env::var_os("TIPUN_DISABLE").is_some() {
        return;
    }
    if let Err(err) = update::in_background()
        && debug()
    {
        eprintln!("update check failed: {err}");
    }
    if exit_code != 0 {
        return;
    }
    let Some(chain) = parse(command) else {
        return;
    };
    let Some((_, rewrite)) = rules::rewrite(&chain, &skipped_rules()) else {
        return;
    };
    let from_aliases;
    let expanded = match (shell.expanded, shell.aliases) {
        (Some(expanded), _) => Some(expanded),
        (None, None) => None,
        (None, Some(aliases)) => {
            let Some(expanded) = expanded::expand_aliases(command, aliases) else {
                if debug() {
                    eprintln!("aliases cannot be expanded safely");
                }
                return;
            };
            from_aliases = expanded;
            Some(from_aliases.as_str())
        }
    };
    if let Some(expanded) = expanded
        && !expanded::matches_typed(command, expanded)
    {
        if debug() {
            eprintln!("expanded command differs: {expanded:?}");
        }
        return;
    }
    // A color alias is harmless while grep writes to a pipe, not once a rewrite makes it the end.
    if expanded.is_some_and(expanded::colors_grep)
        && pipelines_ending_in_grep(&rewrite.chain) > pipelines_ending_in_grep(&chain)
    {
        if debug() {
            eprintln!("grep would color the suggestion's output");
        }
        return;
    }
    let introduced = introduced_words(&chain, &rewrite.chain);
    let aliased = match shell.aliases.map(expanded::alias_list) {
        Some(Some(aliases)) => introduced
            .iter()
            .any(|&(word, at_command)| expanded::may_expand(&aliases, word, at_command)),
        // Global aliases, the only ones that replace arguments, exist only in zsh, which passes
        // its aliases; an unknown list still hides every new command word.
        Some(None) => !introduced.is_empty(),
        None => introduced.iter().any(|&(_, at_command)| at_command),
    };
    if aliased {
        if debug() {
            eprintln!("the suggestion adds {introduced:?}, which may be aliased");
        }
        return;
    }
    let suggestion = render::render(&rewrite.chain);
    eprint!(
        "{}",
        tip::render(&suggestion, &rewrite.explanation, terminal(columns))
    );
}

fn terminal(columns: Option<&str>) -> Option<tip::Terminal> {
    if !io::stderr().is_terminal() {
        return None;
    }
    let color = env::var_os("NO_COLOR").is_none_or(|value| value.is_empty())
        && env::var_os("TERM").is_none_or(|term| term != "dumb");
    Some(tip::Terminal {
        columns: columns.and_then(|columns| columns.parse().ok()),
        color,
    })
}

// Unquoted words of the suggestion, with whether each is a command word, that occur more often in
// it than unquoted in the same role in the typed command. Quoted words are never alias-expanded.
fn introduced_words<'a>(typed: &Chain, suggested: &'a Chain) -> Vec<(&'a str, bool)> {
    let mut typed: Vec<(&str, bool)> = unquoted_words(typed).collect();
    unquoted_words(suggested)
        .filter(|word| match typed.iter().position(|typed| typed == word) {
            Some(i) => {
                typed.swap_remove(i);
                false
            }
            None => true,
        })
        .collect()
}

fn unquoted_words(chain: &Chain) -> impl Iterator<Item = (&str, bool)> {
    chain
        .pipelines
        .iter()
        .flat_map(|pipeline| &pipeline.stages)
        .flat_map(|stage| {
            std::iter::once((&stage.name, true)).chain(stage.args.iter().map(|arg| (arg, false)))
        })
        .filter(|(word, _)| word.raw == word.value)
        .map(|(word, at_command)| (word.value.as_str(), at_command))
}

fn pipelines_ending_in_grep(chain: &Chain) -> usize {
    chain
        .pipelines
        .iter()
        .filter(|pipeline| {
            pipeline
                .stages
                .last()
                .is_some_and(|stage| stage.name.value == "grep")
        })
        .count()
}

fn parse(command: &str) -> Option<Chain> {
    let tokens = match lexer::lex(command) {
        Ok(tokens) => tokens,
        Err(err) => {
            if debug() {
                eprintln!("lex error: {err:?}");
            }
            return None;
        }
    };
    let chain = match parser::parse(tokens) {
        Ok(chain) => chain,
        Err(err) => {
            if debug() {
                eprintln!("parse error: {err:?}");
            }
            return None;
        }
    };
    if debug() {
        print_chain(&chain);
    }
    Some(chain)
}

fn debug() -> bool {
    env::var_os("TIPUN_DEBUG").is_some_and(|v| v == "1")
}

fn print_chain(chain: &Chain) {
    for (p, pipeline) in chain.pipelines.iter().enumerate() {
        for (i, stage) in pipeline.stages.iter().enumerate() {
            eprintln!("pipeline {} stage {}", p + 1, i + 1);
            print_command(stage);
        }
    }
    eprintln!("rendered {}", render::render(chain));
}

fn print_command(stage: &parser::Command) {
    eprintln!("  name {}", describe(&stage.name));
    for arg in &stage.args {
        eprintln!("  arg {}", describe(arg));
    }
    for redirect in &stage.redirects {
        let op = match redirect.op {
            Redirect::Out { fd } => format!("out fd={fd:?}"),
            Redirect::Append { fd } => format!("append fd={fd:?}"),
            Redirect::In => "in".to_string(),
            Redirect::Dup { fd, to } => format!("dup {fd}>&{to}"),
        };
        match &redirect.target {
            Some(target) => eprintln!("  redirect {op} target {}", describe(target)),
            None => eprintln!("  redirect {op}"),
        }
    }
}

fn describe(word: &Word) -> String {
    format!("raw={:?} value={:?}", word.raw, word.value)
}
