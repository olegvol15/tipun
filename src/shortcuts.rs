use std::collections::HashMap;
use std::iter;

use crate::parser::Chain;

pub const MIN_USES: usize = 20;
const MAX_WORDS: usize = 4;
const MAX_SHORTCUTS: usize = 8;
const MIN_SAVED: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    pub name: String,
    pub command: String,
}

pub fn count_prefixes(chain: &Chain, counts: &mut HashMap<String, usize>) {
    for command in chain.pipelines.iter().flat_map(|pipeline| &pipeline.stages) {
        let words: Vec<&str> = iter::once(&command.name)
            .chain(&command.args)
            .map(|word| word.raw.as_str())
            .take_while(|word| is_plain(word))
            .take(MAX_WORDS)
            .collect();
        for len in 2..=words.len() {
            *counts.entry(words[..len].join(" ")).or_default() += 1;
        }
    }
}

// A prefix gives way to a longer one that can get a name and covers at least 3 of its 4 uses, so
// `git commit -m` wins over `git commit`.
pub fn suggest(counts: &HashMap<String, usize>, is_taken: impl Fn(&str) -> bool) -> Vec<Shortcut> {
    let mut frequent: Vec<(&str, usize)> = counts
        .iter()
        .filter(|&(prefix, &count)| count >= MIN_USES && alias_name(prefix, &is_taken).is_some())
        .map(|(prefix, &count)| (prefix.as_str(), count))
        .collect();
    frequent.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    let mut shortcuts: Vec<Shortcut> = Vec::new();
    for &(command, count) in &frequent {
        let covered = frequent
            .iter()
            .any(|&(longer, uses)| extends(longer, command) && uses * 4 >= count * 3);
        if covered || shortcuts.len() == MAX_SHORTCUTS {
            continue;
        }
        let name = alias_name(command, |name| {
            is_taken(name) || shortcuts.iter().any(|shortcut| shortcut.name == name)
        });
        if let Some(name) = name {
            shortcuts.push(Shortcut {
                name,
                command: command.to_string(),
            });
        }
    }
    shortcuts
}

// Plain words stay the same inside single quotes and unquoted in a function body.
pub fn is_plain(word: &str) -> bool {
    !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:=+@%,".contains(c))
}

fn extends(longer: &str, prefix: &str) -> bool {
    longer
        .strip_prefix(prefix)
        .is_some_and(|rest| rest.starts_with(' '))
}

// None when the free name saves too little typing.
fn alias_name(command: &str, is_taken: impl Fn(&str) -> bool) -> Option<String> {
    let words: Vec<&str> = command.split(' ').collect();
    short_name(&words, is_taken).filter(|name| command.len() >= name.len() + MIN_SAVED)
}

// The initials of the words, then more letters of the last word while the name is taken:
// `git status` -> gs, gst, gsta.
pub fn short_name(words: &[&str], is_taken: impl Fn(&str) -> bool) -> Option<String> {
    let parts: Vec<Vec<char>> = words
        .iter()
        .map(|word| {
            word.chars()
                .filter(char::is_ascii_alphanumeric)
                .map(|c| c.to_ascii_lowercase())
                .collect::<Vec<char>>()
        })
        .filter(|part| !part.is_empty())
        .collect();
    let (last, rest) = parts.split_last()?;
    let initials: String = rest.iter().map(|part| part[0]).collect();
    (1..=last.len())
        .map(|len| format!("{initials}{}", last[..len].iter().collect::<String>()))
        .find(|name| !is_taken(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(commands: &[(&str, usize)]) -> HashMap<String, usize> {
        let mut counts = HashMap::new();
        for &(command, times) in commands {
            let chain = crate::parse(command).expect("parses");
            for _ in 0..times {
                count_prefixes(&chain, &mut counts);
            }
        }
        counts
    }

    fn free(_: &str) -> bool {
        false
    }

    #[test]
    fn counts_word_prefixes() {
        let counts = counts(&[
            ("git commit -m 'fix it'", 1),
            ("cd src && git status", 1),
            ("cat f | grep x", 1),
            ("cd ~/dev", 1),
            ("ls", 1),
            ("a b c d e f", 1),
        ]);
        let mut prefixes: Vec<&str> = counts.keys().map(String::as_str).collect();
        prefixes.sort();
        assert_eq!(
            prefixes,
            vec![
                "a b",
                "a b c",
                "a b c d",
                "cat f",
                "cd src",
                "git commit",
                "git commit -m",
                "git status",
                "grep x",
            ]
        );
    }

    #[test]
    fn suggests_aliases_for_frequent_commands() {
        let messages: Vec<String> = (0..30).map(|i| format!("git commit -m m{i}")).collect();
        let mut commands: Vec<(&str, usize)> = messages.iter().map(|m| (m.as_str(), 1)).collect();
        commands.extend([
            ("git commit --amend", 5),
            ("git status", 25),
            ("git push", 19),
            ("npm run dev", 20),
        ]);
        assert_eq!(
            suggest(&counts(&commands), free),
            vec![
                Shortcut {
                    name: "gcm".to_string(),
                    command: "git commit -m".to_string(),
                },
                Shortcut {
                    name: "gs".to_string(),
                    command: "git status".to_string(),
                },
                Shortcut {
                    name: "nrd".to_string(),
                    command: "npm run dev".to_string(),
                },
            ]
        );
    }

    #[test]
    fn keeps_a_prefix_that_longer_commands_do_not_cover() {
        let counts = counts(&[("git add .", 20), ("git add -p", 20)]);
        let commands: Vec<String> = suggest(&counts, free)
            .into_iter()
            .map(|shortcut| format!("{} {}", shortcut.name, shortcut.command))
            .collect();
        assert_eq!(
            commands,
            vec!["ga git add", "gap git add -p", "gad git add ."]
        );
    }

    #[test]
    fn keeps_a_prefix_when_the_longer_one_gets_no_name() {
        let messages: Vec<String> = (0..20).map(|i| format!("git commit -m m{i}")).collect();
        let commands: Vec<(&str, usize)> = messages.iter().map(|m| (m.as_str(), 1)).collect();
        let shortcuts = suggest(&counts(&commands), |name| name == "gcm");
        let names: Vec<(&str, &str)> = shortcuts
            .iter()
            .map(|shortcut| (shortcut.name.as_str(), shortcut.command.as_str()))
            .collect();
        assert_eq!(names, vec![("gc", "git commit")]);
    }

    #[test]
    fn picks_a_free_name() {
        let counts = counts(&[("git status", 20)]);
        let taken = |name: &str| matches!(name, "gs" | "gst");
        assert_eq!(suggest(&counts, taken)[0].name, "gsta");
        assert_eq!(suggest(&counts, |_| true), vec![]);
    }

    #[test]
    fn stays_silent_on_short_or_rare_commands() {
        assert_eq!(suggest(&counts(&[("l -a", 50)]), free), vec![]);
        assert_eq!(suggest(&counts(&[("git status", 19)]), free), vec![]);
        let many = [
            "a run", "b run", "c run", "d run", "e run", "f run", "g run", "h run", "i run",
        ]
        .map(|c| (c, 20));
        assert_eq!(suggest(&counts(&many), free).len(), MAX_SHORTCUTS);
    }
}
