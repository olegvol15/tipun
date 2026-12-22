use std::collections::HashMap;
use std::iter;

pub const MIN_SLIPS: usize = 2;
const MAX_SLIPS: usize = 8;
const GIT_SUBCOMMANDS: &[&str] = &[
    "push", "pull", "status", "commit", "checkout", "add", "branch", "diff", "log", "merge",
    "rebase", "fetch", "stash", "switch", "restore", "reset", "clone", "remote", "tag", "show",
];
// The Russian ЙЦУКЕН layout on a QWERTY keyboard: `св` is `cd` typed with the wrong layout.
const LAYOUT: [(char, char); 26] = [
    ('й', 'q'),
    ('ц', 'w'),
    ('у', 'e'),
    ('к', 'r'),
    ('е', 't'),
    ('н', 'y'),
    ('г', 'u'),
    ('ш', 'i'),
    ('щ', 'o'),
    ('з', 'p'),
    ('ф', 'a'),
    ('ы', 's'),
    ('в', 'd'),
    ('а', 'f'),
    ('п', 'g'),
    ('р', 'h'),
    ('о', 'j'),
    ('л', 'k'),
    ('д', 'l'),
    ('я', 'z'),
    ('ч', 'x'),
    ('с', 'c'),
    ('м', 'v'),
    ('и', 'b'),
    ('т', 'n'),
    ('ь', 'm'),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slip {
    pub typed: String,
    pub meant: String,
    pub count: usize,
    pub command: bool,
    pub alias: bool,
}

pub struct Lookup<'a> {
    pub is_shell_name: &'a dyn Fn(&str) -> bool,
    pub is_runnable: &'a dyn Fn(&str) -> bool,
    pub is_git_command: &'a dyn Fn(&str) -> bool,
}

// A slip is an entry followed by the same entry with one word fixed: a command name that is not a
// command, or a git subcommand. Only bare words count, so a suggested alias is a literal name.
pub fn find(entries: &[String], lookup: &Lookup, is_taken: impl Fn(&str) -> bool) -> Vec<Slip> {
    let commands: Vec<Option<Vec<String>>> = entries.iter().map(|entry| words(entry)).collect();
    let mut counts: HashMap<(String, String, bool), usize> = HashMap::new();
    for pair in commands.windows(2) {
        let [Some(typed), Some(next)] = pair else {
            continue;
        };
        if let Some(slip) = slip(typed, next, lookup) {
            *counts.entry(slip).or_default() += 1;
        }
    }
    let mut frequent: Vec<((String, String, bool), usize)> = counts
        .into_iter()
        .filter(|&(_, count)| count >= MIN_SLIPS)
        .collect();
    frequent.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    frequent.truncate(MAX_SLIPS);
    let mut slips: Vec<Slip> = Vec::new();
    for ((typed, meant, command), count) in frequent {
        let alias = command
            && !is_taken(&typed)
            && !slips.iter().any(|slip| slip.alias && slip.typed == typed);
        slips.push(Slip {
            typed,
            meant,
            count,
            command,
            alias,
        });
    }
    slips
}

// The words of an entry that is one simple command, as typed; None for anything else.
fn words(entry: &str) -> Option<Vec<String>> {
    let chain = crate::parse(entry)?;
    let [pipeline] = chain.pipelines.as_slice() else {
        return None;
    };
    let [command] = pipeline.stages.as_slice() else {
        return None;
    };
    if !command.redirects.is_empty() {
        return None;
    }
    let words = iter::once(&command.name).chain(&command.args);
    Some(words.map(|word| word.raw.clone()).collect())
}

fn slip(typed: &[String], next: &[String], lookup: &Lookup) -> Option<(String, String, bool)> {
    if typed.len() != next.len() {
        return None;
    }
    let mut differing = (0..typed.len()).filter(|&i| typed[i] != next[i]);
    let (Some(i), None) = (differing.next(), differing.next()) else {
        return None;
    };
    let (wrong, right) = (typed[i].as_str(), next[i].as_str());
    if !is_bare(right) {
        return None;
    }
    match i {
        0 if (is_bare(wrong) && one_edit(wrong, right)) || in_layout(wrong) == right => {
            let slipped = !(lookup.is_shell_name)(wrong) && (lookup.is_runnable)(right);
            slipped.then(|| (wrong.to_string(), right.to_string(), true))
        }
        1 if typed[0] == "git"
            && is_bare(wrong)
            && one_edit(wrong, right)
            && GIT_SUBCOMMANDS.contains(&right)
            && !GIT_SUBCOMMANDS.contains(&wrong)
            && !(lookup.is_git_command)(wrong) =>
        {
            Some((format!("git {wrong}"), format!("git {right}"), false))
        }
        _ => None,
    }
}

fn is_bare(word: &str) -> bool {
    word.chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphanumeric() || first == '_')
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

// The word as typed with the Latin layout, or an empty string when it is not all layout letters.
fn in_layout(word: &str) -> String {
    let latin: Option<String> = word
        .chars()
        .map(|c| {
            LAYOUT
                .iter()
                .find(|&&(cyrillic, _)| cyrillic == c)
                .map(|&(_, latin)| latin)
        })
        .collect();
    latin.unwrap_or_default()
}

// One inserted, deleted or replaced character, or two neighbours swapped.
fn one_edit(a: &str, b: &str) -> bool {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (short, long) = if a.len() <= b.len() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    let start = short
        .iter()
        .zip(long.iter())
        .take_while(|(x, y)| x == y)
        .count();
    match long.len() - short.len() {
        0 if start < short.len() => {
            short[start + 1..] == long[start + 1..]
                || (start + 1 < short.len()
                    && short[start] == long[start + 1]
                    && short[start + 1] == long[start]
                    && short[start + 2..] == long[start + 2..])
        }
        1 => short[start..] == long[start + 1..],
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(name: &str) -> bool {
        matches!(name, "git" | "claude" | "cd" | "ls" | "gs" | "if")
    }

    fn runnable(name: &str) -> bool {
        matches!(name, "git" | "claude" | "cd" | "ls")
    }

    fn slips(history: &[&str], is_taken: impl Fn(&str) -> bool) -> Vec<Slip> {
        let entries: Vec<String> = history.iter().map(|entry| entry.to_string()).collect();
        let lookup = Lookup {
            is_shell_name: &known,
            is_runnable: &runnable,
            is_git_command: &|word| word == "lg",
        };
        find(&entries, &lookup, is_taken)
    }

    fn twice(pair: [&'static str; 2]) -> Vec<&'static str> {
        [pair, pair].concat()
    }

    #[test]
    fn knows_one_edit() {
        let cases = [
            ("puah", "push", true),
            ("cluade", "claude", true),
            ("gti", "git", true),
            ("gitt", "git", true),
            ("gt", "git", true),
            ("ab", "ba", true),
            ("git", "git", false),
            ("abc", "xyz", false),
            ("abcd", "badc", false),
            ("push", "pull", false),
        ];
        for (a, b, expected) in cases {
            assert_eq!(one_edit(a, b), expected, "{a:?} {b:?}");
        }
    }

    #[test]
    fn reads_the_russian_layout() {
        assert_eq!(in_layout("св"), "cd");
        assert_eq!(in_layout("пше"), "git");
        assert_eq!(in_layout("свx"), "");
        assert_eq!(in_layout("cd"), "");
    }

    #[test]
    fn finds_repeated_slips() {
        let history = [
            twice(["git puah", "git push"]),
            twice(["cluade --resume", "claude --resume"]),
            twice(["св ..", "cd .."]),
            vec!["gti status", "git status"],
        ]
        .concat();
        let found = slips(&history, |_| false);
        let lines: Vec<(&str, &str, usize, bool)> = found
            .iter()
            .map(|slip| {
                (
                    slip.typed.as_str(),
                    slip.meant.as_str(),
                    slip.count,
                    slip.alias,
                )
            })
            .collect();
        assert_eq!(
            lines,
            vec![
                ("cluade", "claude", 2, true),
                ("git puah", "git push", 2, false),
                ("св", "cd", 2, true),
            ]
        );
        let found = slips(&history, |name| name == "cluade");
        assert!(!found[0].alias);
    }

    #[test]
    fn ignores_what_is_not_a_slip() {
        let history = [
            twice(["git checkout feature1", "git checkout feature2"]),
            twice(["iff x", "if x"]),
            twice(["gs", "ls"]),
            twice(["-git status", "git status"]),
            twice(["/bin/lss", "/bin/ls"]),
            twice(["gti;id", "git;id"]),
            twice(["gti a", "git b"]),
            twice(["git puah", "git psuh"]),
            twice(["clade", "claudex"]),
            twice(["git lg", "git log"]),
            twice(["lss () { :; }", "ls () { :; }"]),
            twice(["git\npuah", "git\npush"]),
            twice(["lss > out", "ls > out"]),
            twice(["lss | wc", "ls | wc"]),
        ]
        .concat();
        assert_eq!(slips(&history, |_| false), vec![]);
    }
}
