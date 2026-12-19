use std::cmp::Reverse;
use std::collections::HashMap;
use std::fmt::Write;

use crate::shortcuts::{self, Shortcut};

const TOP_COMMANDS: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub commands: usize,
    pub readable: usize,
    pub tips: Vec<TipCount>,
    pub names: Vec<(String, usize)>,
    pub shortcuts: Vec<Shortcut>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipCount {
    pub explanation: String,
    pub count: usize,
    pub typed: String,
    pub suggestion: String,
}

pub fn summarize(entries: &[String], is_taken: impl Fn(&str) -> bool) -> Report {
    let mut readable = 0;
    let mut prefixes = HashMap::new();
    let mut tips: Vec<TipCount> = Vec::new();
    let mut names: HashMap<&str, usize> = HashMap::new();
    for entry in entries {
        if let Some(name) = entry.split_whitespace().next() {
            *names.entry(name).or_default() += 1;
        }
        // History is decoded lossily; a replaced byte would change a file name in the tip.
        if entry.contains(char::REPLACEMENT_CHARACTER) {
            continue;
        }
        let Some(chain) = crate::parse(entry) else {
            continue;
        };
        readable += 1;
        shortcuts::count_prefixes(&chain, &mut prefixes);
        let Some(rewrite) = crate::rules::rewrite(&chain) else {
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
    Report {
        commands: entries.len(),
        readable,
        tips,
        names,
        shortcuts: shortcuts::suggest(&prefixes, is_taken),
    }
}

pub fn render(report: &Report, source: &str, alias_hint: Option<&str>) -> String {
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
            let _ = writeln!(out, "{:>6}  {}", tip.count, tip.explanation);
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
        if let Some(hint) = alias_hint {
            let _ = writeln!(
                out,
                "        Names that are commands are skipped; to skip your aliases too, run:\n        {hint}"
            );
        }
    }
    if !report.names.is_empty() {
        let _ = writeln!(out, "\nMost used commands:");
        for (name, count) in &report.names {
            let _ = writeln!(out, "{count:>6}  {}", visible(name));
        }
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

    fn summarize_all(entries: &[String]) -> Report {
        summarize(entries, |_| false)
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
                    explanation: "grep can read the file itself, no need for cat.".to_string(),
                    count: 2,
                    typed: "cat app.log | grep x".to_string(),
                    suggestion: "grep x app.log".to_string(),
                },
                TipCount {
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
            render(&report, "hist", None),
            "2 commands in hist, tipun can read 2 (100%).\n\
             \n\
             Tips (1 of 2 commands):\n     \
             1  grep can read the file itself, no need for cat.\n        \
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
        let report = summarize(&lines, |name| name == "gs");
        assert_eq!(
            render(&report, "hist", Some("tipun report --aliases \"$(alias)\"")),
            "20 commands in hist, tipun can read 20 (100%).\n\
             \n\
             No command here gets a tip.\n\
             \n\
             Aliases for commands you type 20 times or more:\n        \
             alias gst='git status'\n        \
             Names that are commands are skipped; to skip your aliases too, run:\n        \
             tipun report --aliases \"$(alias)\"\n\
             \n\
             Most used commands:\n    \
             20  git\n"
        );
    }

    #[test]
    fn hides_terminal_controls() {
        let report = summarize_all(&entries(&["\u{1b}]52;c;eA==\u{7}x", "a\u{202e}b"]));
        assert_eq!(
            render(&report, "h\u{1b}[2J", None),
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
            render(&report, "hist", None),
            "0 commands in hist, tipun can read 0 (0%).\n\nNo command here gets a tip.\n"
        );
    }
}
