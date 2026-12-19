use std::collections::HashMap;
use std::iter;

use crate::expanded::{self, AliasKind};
use crate::parser::Chain;
use crate::shell_words;
use crate::shortcuts;

pub const MIN_RUNS: usize = 10;
const MAX_FUNCTIONS: usize = 5;
const RUN_LENGTHS: [usize; 2] = [2, 3];
// Builtins that change scope or shell state (declare, set, source, ...) act differently in a body.
const SAME_IN_A_FUNCTION: &[&str] = &["cd", "pushd", "popd", "echo", "pwd"];
const GUARD: &str = r#"[ "$#" -gt 0 ] || return 1;"#;
const GUARD_WORDS: [(&str, bool); 6] = [
    ("[", true),
    ("-gt", false),
    ("0", false),
    ("]", false),
    ("return", true),
    ("1", false),
];

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Step {
    words: Vec<String>,
    takes_args: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    pub name: String,
    pub definition: String,
}

// One command without pipes or redirects whose plain words the shell would not alias-expand. The
// words after the plain ones become the function's arguments.
pub fn step(chain: &Chain, aliases: &[(AliasKind, String)]) -> Option<Step> {
    let [pipeline] = chain.pipelines.as_slice() else {
        return None;
    };
    let [command] = pipeline.stages.as_slice() else {
        return None;
    };
    let name = command.name.raw.as_str();
    if !command.redirects.is_empty()
        || (shell_words::is_default_word(name) && !SAME_IN_A_FUNCTION.contains(&name))
    {
        return None;
    }
    let words: Vec<&str> = iter::once(&command.name)
        .chain(&command.args)
        .map(|word| word.raw.as_str())
        .collect();
    let plain = words
        .iter()
        .take_while(|word| shortcuts::is_plain(word))
        .count();
    let prefix = &words[..plain];
    let expands = prefix
        .iter()
        .enumerate()
        .any(|(i, word)| expanded::may_expand(aliases, word, i == 0));
    if plain == 0 || expands {
        return None;
    }
    Some(Step {
        words: prefix.iter().map(|word| word.to_string()).collect(),
        takes_args: plain < words.len(),
    })
}

// `steps` follows the history; None is an entry that cannot be a step and ends a run. A step
// repeated right after itself counts once. A run gives way to a longer one that contains it and
// covers 3 of its 4 uses, and to a more frequent chosen run it shares two steps with (another
// slice of the same cycle, such as `git push && git status && git add .`).
pub fn suggest(
    steps: &[Option<Step>],
    aliases: &[(AliasKind, String)],
    is_taken: impl Fn(&str) -> bool,
) -> Vec<Function> {
    let guarded = !GUARD_WORDS
        .iter()
        .any(|&(word, at_command)| expanded::may_expand(aliases, word, at_command));
    let mut counts: HashMap<Vec<&Step>, usize> = HashMap::new();
    for segment in steps.split(Option::is_none) {
        let mut segment: Vec<&Step> = segment.iter().flatten().collect();
        segment.dedup();
        for len in RUN_LENGTHS {
            for run in segment.windows(len) {
                *counts.entry(run.to_vec()).or_default() += 1;
            }
        }
    }
    let mut frequent: Vec<(Vec<&Step>, usize)> = counts
        .into_iter()
        .filter(|(run, count)| {
            let with_args = run.iter().filter(|step| step.takes_args).count();
            *count >= MIN_RUNS
                && (with_args == 0 || (with_args == 1 && guarded))
                && name(run, &is_taken).is_some()
        })
        .collect();
    frequent.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.0.len().cmp(&a.0.len()))
            .then_with(|| a.0.cmp(&b.0))
    });
    let mut functions: Vec<Function> = Vec::new();
    let mut chosen: Vec<&[&Step]> = Vec::new();
    for (run, count) in &frequent {
        let covered = frequent.iter().any(|(longer, uses)| {
            longer.len() > run.len()
                && longer.windows(run.len()).any(|part| part == run.as_slice())
                && uses * 4 >= count * 3
        });
        let overlaps = chosen
            .iter()
            .any(|other| run.iter().filter(|step| other.contains(step)).count() >= 2);
        if covered || overlaps || functions.len() == MAX_FUNCTIONS {
            continue;
        }
        let name = name(run, |name| {
            is_taken(name) || functions.iter().any(|function| function.name == name)
        });
        if let Some(name) = name {
            functions.push(Function {
                definition: definition(&name, run),
                name,
            });
            chosen.push(run);
        }
    }
    functions
}

// The first step's command and subcommand, then each later step's subcommand (or its command
// when it has none): `git add .`, `git commit -m`, `git push` -> gacp.
fn name(run: &[&Step], is_taken: impl Fn(&str) -> bool) -> Option<String> {
    let mut words: Vec<&str> = run[0].words.iter().take(2).map(String::as_str).collect();
    for step in &run[1..] {
        words.push(step.words.get(1).unwrap_or(&step.words[0]));
    }
    shortcuts::short_name(&words, is_taken)
}

fn definition(name: &str, run: &[&Step]) -> String {
    let guard = if run.iter().any(|step| step.takes_args) {
        format!("{GUARD} ")
    } else {
        String::new()
    };
    let body: Vec<String> = run
        .iter()
        .map(|step| {
            let words = step.words.join(" ");
            if step.takes_args {
                format!(r#"{words} "$@""#)
            } else {
                words
            }
        })
        .collect();
    format!("{name}() {{ {guard}{}; }}", body.join(" && "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(history: &[&str], aliases: &[(AliasKind, String)]) -> Vec<Option<Step>> {
        history
            .iter()
            .map(|entry| crate::parse(entry).and_then(|chain| step(&chain, aliases)))
            .collect()
    }

    fn definitions(history: &[&str], aliases: &str) -> Vec<String> {
        let aliases = expanded::alias_list(aliases).expect("aliases parse");
        suggest(&steps(history, &aliases), &aliases, |name| name == "taken")
            .into_iter()
            .map(|function| function.definition)
            .collect()
    }

    fn repeat(run: &[&'static str], times: usize) -> Vec<&'static str> {
        run.iter()
            .copied()
            .cycle()
            .take(run.len() * times)
            .collect()
    }

    #[test]
    fn reads_a_step_from_one_plain_command() {
        let cases = [
            ("git push", Some((vec!["git", "push"], false))),
            (
                "git commit -m 'fix it'",
                Some((vec!["git", "commit", "-m"], true)),
            ),
            ("cd src", Some((vec!["cd", "src"], false))),
            ("cd 'my dir'", Some((vec!["cd"], true))),
            ("git log | head", None),
            ("make > log", None),
            ("make && make test", None),
            ("declare -x MODE=test", None),
            (". setup.sh", None),
            ("'git' push", None),
            ("ll -a", None),
        ];
        let aliases = expanded::alias_list("alias ll='ls -l'\n").expect("aliases parse");
        for (entry, expected) in cases {
            let chain = crate::parse(entry).expect("parses");
            let expected = expected.map(|(words, takes_args)| Step {
                words: words.into_iter().map(str::to_string).collect(),
                takes_args,
            });
            assert_eq!(step(&chain, &aliases), expected, "{entry:?}");
        }
    }

    #[test]
    fn suggests_a_function_for_a_repeated_run() {
        let messages: Vec<String> = (0..10).map(|i| format!("git commit -m 'm{i}'")).collect();
        let mut history = Vec::new();
        for message in &messages {
            history.extend(["git add .", message.as_str(), "git push"]);
        }
        assert_eq!(
            definitions(&history, ""),
            vec![
                r#"gacp() { [ "$#" -gt 0 ] || return 1; git add . && git commit -m "$@" && git push; }"#
            ]
        );
    }

    #[test]
    fn suggests_one_function_for_a_repeated_cycle() {
        let history = repeat(
            &["git status", "git add .", "git commit -m 'm'", "git push"],
            12,
        );
        assert_eq!(
            definitions(&history, ""),
            vec![
                r#"gacp() { [ "$#" -gt 0 ] || return 1; git add . && git commit -m "$@" && git push; }"#
            ]
        );
    }

    #[test]
    fn suggests_a_function_without_arguments() {
        let history = repeat(&["npm install", "npm run build"], 10);
        assert_eq!(
            definitions(&history, ""),
            vec!["nir() { npm install && npm run build; }"]
        );
    }

    #[test]
    fn stays_silent_on_rare_broken_or_unsafe_runs() {
        let silent: [(Vec<&str>, &str); 7] = [
            (repeat(&["git add .", "git push"], 9), ""),
            (repeat(&["git status"], 30), ""),
            (repeat(&["make > out", "deploy out"], 10), ""),
            (repeat(&["declare -x MODE=test", "run-tests"], 10), ""),
            (repeat(&["cd 'a b'", "touch 'c d'"], 10), ""),
            (
                repeat(&["envsetup", "make"], 10),
                "alias envsetup='source setup.sh'\n",
            ),
            (repeat(&["cd 'a b'", "make"], 10), "alias return=true\n"),
        ];
        for (history, aliases) in silent {
            assert_eq!(
                definitions(&history, aliases),
                Vec::<String>::new(),
                "{history:?}"
            );
        }
        let global = repeat(&["cd 'a b'", "make"], 10);
        assert_eq!(
            definitions(&global, "alias -g -- -gt=-ge\n"),
            Vec::<String>::new()
        );
        let suffix = repeat(&["make", "notes.txt"], 10);
        assert_eq!(
            definitions(&suffix, "alias -s txt=less\n"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_pipe_between_steps_breaks_the_run() {
        let history = repeat(&["git add .", "git log | head", "git push"], 10);
        assert_eq!(definitions(&history, ""), Vec::<String>::new());
    }

    #[test]
    fn picks_a_free_name() {
        let history = repeat(&["make", "taken"], 10);
        let aliases = Vec::new();
        let functions = suggest(&steps(&history, &aliases), &aliases, |name| {
            matches!(name, "mt" | "mta")
        });
        assert_eq!(functions[0].name, "mtak");
        assert_eq!(functions[0].definition, "mtak() { make && taken; }");
    }
}
