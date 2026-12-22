use std::cmp::Reverse;
use std::collections::HashMap;
use std::fmt::Write;

use crate::Shell;
use crate::expanded::AliasKind;
use crate::functions::{self, Function};
use crate::shortcuts::{self, Shortcut};
use crate::slips::{self, Lookup, Slip};

const TOP_COMMANDS: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub commands: usize,
    pub readable: usize,
    pub tips: Vec<TipCount>,
    pub names: Vec<(String, usize)>,
    pub shortcuts: Vec<Shortcut>,
    pub functions: Vec<Function>,
    pub slips: Vec<Slip>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipCount {
    pub rule: &'static str,
    pub explanation: String,
    pub count: usize,
    pub typed: String,
    pub suggestion: String,
}

// Functions are suggested only with a known alias list: an alias in a function body is expanded
// there, and one like `alias prep='set -- x'` would change the function's arguments.
pub fn summarize(
    entries: &[String],
    aliases: Option<&[(AliasKind, String)]>,
    lookup: &Lookup,
    skip: &[String],
) -> Report {
    let is_taken = lookup.is_shell_name;
    let mut readable = 0;
    let mut prefixes = HashMap::new();
    let mut steps = Vec::new();
    let mut tips: Vec<TipCount> = Vec::new();
    let mut names: HashMap<&str, usize> = HashMap::new();
    for entry in entries {
        if let Some(name) = entry.split_whitespace().next() {
            *names.entry(name).or_default() += 1;
        }
        // History is decoded lossily; a replaced byte would change a file name in the tip.
        let chain = if entry.contains(char::REPLACEMENT_CHARACTER) {
            None
        } else {
            crate::parse(entry)
        };
        let Some(chain) = chain else {
            steps.push(None);
            continue;
        };
        readable += 1;
        shortcuts::count_prefixes(&chain, &mut prefixes);
        steps.push(aliases.and_then(|aliases| functions::step(&chain, aliases)));
        let Some((rule, rewrite)) = crate::rules::rewrite(&chain, skip) else {
            continue;
        };
        // Without the shell's aliases, analyze hides a tip that adds a command word.
        let adds_command = crate::introduced_words(&chain, &rewrite.chain)
            .iter()
            .any(|&(_, at_command)| at_command);
        if adds_command {
            continue;
        }
        match tips
            .iter_mut()
            .find(|tip| tip.explanation == rewrite.explanation)
        {
            Some(tip) => tip.count += 1,
            None => tips.push(TipCount {
                rule,
                explanation: rewrite.explanation,
                count: 1,
                typed: entry.clone(),
                suggestion: crate::render::render(&rewrite.chain),
            }),
        }
    }
    tips.sort_by_key(|tip| Reverse(tip.count));
    let mut names: Vec<(String, usize)> = names
        .into_iter()
        .map(|(name, count)| (name.to_string(), count))
        .collect();
    names.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    names.truncate(TOP_COMMANDS);
    let shortcuts = shortcuts::suggest(&prefixes, is_taken);
    let functions = aliases.map_or_else(Vec::new, |aliases| {
        functions::suggest(&steps, aliases, |name| {
            is_taken(name) || shortcuts.iter().any(|shortcut| shortcut.name == name)
        })
    });
    let slips = slips::find(entries, lookup, |name| {
        is_taken(name)
            || shortcuts.iter().any(|shortcut| shortcut.name == name)
            || functions.iter().any(|function| function.name == name)
    });
    Report {
        commands: entries.len(),
        readable,
        tips,
        names,
        shortcuts,
        functions,
        slips,
    }
}

pub fn render(report: &Report, source: &str, shell: &Shell, aliases_known: bool) -> String {
    let mut out = String::new();
    let percent = (report.readable * 100)
        .checked_div(report.commands)
        .unwrap_or(0);
    let _ = writeln!(
        out,
        "{} in {}, tipun can read {} ({percent}%).",
        count(report.commands),
        visible(source),
        report.readable
    );
    let tipped: usize = report.tips.iter().map(|tip| tip.count).sum();
    if tipped == 0 {
        let _ = writeln!(out, "\nNo command here gets a tip.");
    } else {
        let _ = writeln!(out, "\nTips ({tipped} of {}):", count(report.commands));
        for tip in &report.tips {
            let _ = writeln!(out, "{:>6}  {}: {}", tip.count, tip.rule, tip.explanation);
            let _ = writeln!(out, "        {}  ->  {}", tip.typed, tip.suggestion);
        }
    }
    if !report.shortcuts.is_empty() {
        let _ = writeln!(
            out,
            "\nAliases for commands you type {} times or more:",
            shortcuts::MIN_USES
        );
        for shortcut in &report.shortcuts {
            let _ = writeln!(
                out,
                "        alias {}='{}'",
                shortcut.name, shortcut.command
            );
        }
    }
    if !report.functions.is_empty() {
        let _ = writeln!(
            out,
            "\nFunctions for commands you run in a row {} times or more:",
            functions::MIN_RUNS
        );
        for function in &report.functions {
            let _ = writeln!(out, "        {}", function.definition);
        }
    }
    if !report.slips.is_empty() {
        let _ = writeln!(
            out,
            "\nTypos you fixed in the next command, {} times or more:",
            slips::MIN_SLIPS
        );
        for slip in &report.slips {
            let _ = writeln!(out, "{:>6}  {} -> {}", slip.count, slip.typed, slip.meant);
            if slip.alias {
                let _ = writeln!(out, "        alias {}={}", slip.typed, slip.meant);
            }
        }
        if matches!(shell, Shell::Zsh) && report.slips.iter().any(|slip| slip.command) {
            let _ = writeln!(
                out,
                "        zsh can offer the fix for a mistyped command itself:\n        setopt correct"
            );
        }
    }
    if !report.names.is_empty() {
        let _ = writeln!(out, "\nMost used commands:");
        for (name, count) in &report.names {
            let _ = writeln!(out, "{count:>6}  {}", visible(name));
        }
    }
    let hint = match shell {
        Shell::Zsh => r#"tipun report --aliases "$(alias -L; alias -Ls)""#,
        Shell::Bash => r#"tipun report --aliases "$(alias)""#,
    };
    if !aliases_known {
        let _ = writeln!(
            out,
            "\nTo skip your own alias names and get function suggestions, run:\n        {hint}"
        );
    }
    out
}

// Paths and names from entries the parser rejected can hold escape sequences.
pub fn visible(text: &str) -> String {
    text.chars()
        .map(|c| if crate::lexer::is_hidden(c) { '?' } else { c })
        .collect()
}

fn count(commands: usize) -> String {
    match commands {
        1 => "1 command".to_string(),
        n => format!("{n} commands"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nothing(_: &str) -> bool {
        false
    }

    const NOTHING: Lookup = Lookup {
        is_shell_name: &nothing,
        is_runnable: &nothing,
        is_git_command: &nothing,
    };

    fn summarize_all(entries: &[String]) -> Report {
        summarize(entries, None, &NOTHING, &[])
    }

    fn entries(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|line| line.to_string()).collect()
    }

    #[test]
    fn counts_tips_and_commands() {
        let report = summarize_all(&entries(&[
            "cat app.log | grep x",
            "cat other.log | grep y",
            "sort f | uniq",
            "git status",
            "echo $HOME",
            "egrep x f",
            "cat \u{fffd} | grep x",
        ]));
        assert_eq!(report.commands, 7);
        assert_eq!(report.readable, 5);
        assert_eq!(
            report.tips,
            vec![
                TipCount {
                    rule: "useless-cat",
                    explanation: "grep can read the file itself, no need for cat.".to_string(),
                    count: 2,
                    typed: "cat app.log | grep x".to_string(),
                    suggestion: "grep x app.log".to_string(),
                },
                TipCount {
                    rule: "sort-uniq",
                    explanation: "sort -u drops duplicate lines itself, no need for uniq."
                        .to_string(),
                    count: 1,
                    typed: "sort f | uniq".to_string(),
                    suggestion: "sort -u f".to_string(),
                },
            ]
        );
        assert_eq!(
            report.names,
            vec![
                ("cat".to_string(), 3),
                ("echo".to_string(), 1),
                ("egrep".to_string(), 1),
                ("git".to_string(), 1),
                ("sort".to_string(), 1),
            ]
        );
    }

    #[test]
    fn keeps_the_most_used_commands() {
        let lines: Vec<String> = (0..15)
            .flat_map(|i| vec![format!("cmd{i:02}"); 15 - i])
            .collect();
        let report = summarize_all(&lines);
        assert_eq!(report.names.len(), TOP_COMMANDS);
        assert_eq!(report.names[0], ("cmd00".to_string(), 15));
        assert_eq!(report.names[9], ("cmd09".to_string(), 6));
    }

    #[test]
    fn renders_the_report() {
        let report = summarize_all(&entries(&["cat f | grep x", "ls"]));
        assert_eq!(
            render(&report, "hist", &Shell::Bash, true),
            "2 commands in hist, tipun can read 2 (100%).\n\
             \n\
             Tips (1 of 2 commands):\n     \
             1  useless-cat: grep can read the file itself, no need for cat.\n        \
             cat f | grep x  ->  grep x f\n\
             \n\
             Most used commands:\n     \
             1  cat\n     \
             1  ls\n"
        );
    }

    #[test]
    fn renders_aliases_for_frequent_commands() {
        let lines = vec!["git status".to_string(); 20];
        let gs = |name: &str| name == "gs";
        let lookup = Lookup {
            is_shell_name: &gs,
            is_runnable: &nothing,
            is_git_command: &nothing,
        };
        let report = summarize(&lines, None, &lookup, &[]);
        assert_eq!(
            render(&report, "hist", &Shell::Bash, false),
            "20 commands in hist, tipun can read 20 (100%).\n\
             \n\
             No command here gets a tip.\n\
             \n\
             Aliases for commands you type 20 times or more:\n        \
             alias gst='git status'\n\
             \n\
             Most used commands:\n    \
             20  git\n\
             \n\
             To skip your own alias names and get function suggestions, run:\n        \
             tipun report --aliases \"$(alias)\"\n"
        );
    }

    #[test]
    fn renders_functions_only_with_known_aliases() {
        let lines: Vec<String> = (0..10)
            .flat_map(|i| [format!("mkdir 'd{i}'"), "ls".to_string()])
            .collect();
        let report = summarize(&lines, Some(&[]), &NOTHING, &[]);
        assert_eq!(
            render(&report, "hist", &Shell::Bash, true),
            "20 commands in hist, tipun can read 20 (100%).\n\
             \n\
             No command here gets a tip.\n\
             \n\
             Functions for commands you run in a row 10 times or more:\n        \
             ml() { [ \"$#\" -gt 0 ] || return 1; mkdir \"$@\" && ls; }\n\
             \n\
             Most used commands:\n    \
             10  ls\n    \
             10  mkdir\n"
        );
        assert_eq!(summarize(&lines, None, &NOTHING, &[]).functions, vec![]);
    }

    #[test]
    fn renders_typos() {
        let lines: Vec<String> = ["cluade", "claude", "git puah", "git push"]
            .repeat(2)
            .iter()
            .map(|line| line.to_string())
            .collect();
        let claude = |name: &str| name == "claude";
        let lookup = Lookup {
            is_shell_name: &claude,
            is_runnable: &claude,
            is_git_command: &nothing,
        };
        let report = summarize(&lines, Some(&[]), &lookup, &[]);
        let typos = "Typos you fixed in the next command, 2 times or more:\n     \
                     2  cluade -> claude\n        \
                     alias cluade=claude\n     \
                     2  git puah -> git push\n";
        let zsh = render(&report, "hist", &Shell::Zsh, true);
        assert!(
            zsh.contains(&format!(
                "{typos}        zsh can offer the fix for a mistyped command itself:\n        \
                 setopt correct\n"
            )),
            "{zsh}"
        );
        let bash = render(&report, "hist", &Shell::Bash, true);
        assert!(bash.contains(typos) && !bash.contains("setopt"), "{bash}");
    }

    #[test]
    fn hides_terminal_controls() {
        let report = summarize_all(&entries(&["\u{1b}]52;c;eA==\u{7}x", "a\u{202e}b"]));
        assert_eq!(
            render(&report, "h\u{1b}[2J", &Shell::Bash, true),
            "2 commands in h?[2J, tipun can read 0 (0%).\n\
             \n\
             No command here gets a tip.\n\
             \n\
             Most used commands:\n     \
             1  ?]52;c;eA==?x\n     \
             1  a?b\n"
        );
    }

    #[test]
    fn renders_an_empty_history() {
        let report = summarize_all(&[]);
        assert_eq!(
            render(&report, "hist", &Shell::Bash, true),
            "0 commands in hist, tipun can read 0 (0%).\n\nNo command here gets a tip.\n"
        );
    }
}
