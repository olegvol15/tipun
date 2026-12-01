use crate::lexer::Word;
use crate::parser::{Command, Pipeline};
use crate::rules::{Rewrite, word};

pub fn check(pipeline: &Pipeline) -> Option<Rewrite> {
    crate::rules::rewrite_each_stage(pipeline, rewrite)
}

fn rewrite(command: &Command) -> Option<(Command, String)> {
    let [log, rest @ ..] = command.args.as_slice() else {
        return None;
    };
    if command.name.value != "git" || log.value != "log" {
        return None;
    }
    let options_end = rest
        .iter()
        .position(|arg| arg.value == "--")
        .unwrap_or(rest.len());
    let options = &rest[..options_end];
    let is_pretty =
        |arg: &Word| matches!(arg.value.as_str(), "--pretty=oneline" | "--format=oneline");
    let is_abbrev = |arg: &Word| arg.value == "--abbrev-commit";
    let pretty = options.iter().filter(|arg| is_pretty(arg)).count();
    let abbrev = options.iter().filter(|arg| is_abbrev(arg)).count();
    if pretty != 1 || abbrev != 1 {
        return None;
    }
    let mut args = vec![log.clone()];
    let mut replaced = false;
    let mut operand_seen = false;
    for arg in options {
        if is_pretty(arg) || is_abbrev(arg) {
            // After a path git rejects options, so moving one in front of it hides the failure.
            if operand_seen {
                return None;
            }
            if !replaced {
                args.push(word("--oneline"));
                replaced = true;
            }
        } else if keeps_oneline(&arg.value) {
            operand_seen |= !arg.value.starts_with('-');
            args.push(arg.clone());
        } else {
            return None;
        }
    }
    args.extend_from_slice(&rest[options_end..]);
    let command = Command {
        name: command.name.clone(),
        args,
        redirects: command.redirects.clone(),
    };
    let explanation = "git log --oneline is short for --pretty=oneline --abbrev-commit.";
    Some((command, explanation.to_string()))
}

// Only options that take no separate value, so every other word is a revision or a path.
fn keeps_oneline(arg: &str) -> bool {
    if !arg.starts_with('-') {
        return !arg.is_empty();
    }
    if let Some(count) = arg.strip_prefix("-n").or_else(|| arg.strip_prefix('-'))
        && is_number(count)
    {
        return true;
    }
    if let Some(length) = arg.strip_prefix("--abbrev=") {
        return is_number(length);
    }
    matches!(
        arg,
        "--all"
            | "--graph"
            | "--reverse"
            | "--first-parent"
            | "--merges"
            | "--no-merges"
            | "--decorate"
            | "--decorate=short"
            | "--decorate=full"
            | "--decorate=no"
            | "--no-decorate"
    )
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::testing::{assert_explains, assert_rewrites, assert_silent, assert_stable};

    #[test]
    fn shortens_to_oneline() {
        let cases = [
            (
                "git log --pretty=oneline --abbrev-commit",
                "git log --oneline",
            ),
            (
                "git log --abbrev-commit --pretty=oneline",
                "git log --oneline",
            ),
            (
                "git log --format=oneline --abbrev-commit",
                "git log --oneline",
            ),
            (
                "git log --graph --pretty=oneline --all --abbrev-commit",
                "git log --graph --oneline --all",
            ),
            (
                "git log --pretty=oneline --abbrev-commit -5 main",
                "git log --oneline -5 main",
            ),
            (
                "git log --pretty=oneline --abbrev-commit -n3 --reverse",
                "git log --oneline -n3 --reverse",
            ),
            (
                "git log --pretty=oneline --abbrev-commit --decorate=short --abbrev=12",
                "git log --oneline --decorate=short --abbrev=12",
            ),
            (
                "git log --pretty=oneline --abbrev-commit --first-parent --no-merges",
                "git log --oneline --first-parent --no-merges",
            ),
            (
                "git log --pretty=oneline --abbrev-commit -- 'my file' -p",
                "git log --oneline -- 'my file' -p",
            ),
            (
                "git log --pretty=oneline --abbrev-commit > out",
                "git log --oneline > out",
            ),
            (
                "git log --pretty=oneline --abbrev-commit | head -n 3",
                "git log --oneline | head -n 3",
            ),
        ];
        assert_rewrites(check, &cases);
    }

    #[test]
    fn stays_silent_when_a_precondition_fails() {
        let cases = [
            "git log",
            "git log --oneline",
            "git log --pretty=oneline",
            "git log --abbrev-commit",
            "git log --pretty=oneline --pretty=oneline --abbrev-commit",
            "git log --pretty=oneline --abbrev-commit --abbrev-commit",
            "git log --pretty=oneline --format=oneline --abbrev-commit",
            "git log --pretty=oneline -- --abbrev-commit",
            "git log --pretty=oneline f --abbrev-commit",
            "git log f --pretty=oneline --abbrev-commit",
            "git log main --abbrev-commit --format=oneline",
            "git log --pretty=oneline --abbrev-commit --no-abbrev-commit",
            "git log --pretty=short --abbrev-commit",
            "git log --pretty=format:%h --abbrev-commit",
            "git log --pretty oneline --abbrev-commit",
            "git log --pretty=oneline --abbrev-commit --oneline",
            "git log --pretty=oneline --abbrev-commit --grep x",
            "git log --pretty=oneline --abbrev-commit -n 3",
            "git log --pretty=oneline --abbrev-commit -p",
            "git log --pretty=oneline --abbrev-commit --stat",
            "git log --pretty=oneline --abbrev-commit --abbrev=x",
            "git log --pretty=oneline --abbrev-commit --decorate=auto",
            "git log --pretty=oneline --abbrev-commit --color=always",
            "git log --pretty=oneline --abbrev-commit ''",
            "git -C dir log --pretty=oneline --abbrev-commit",
            "git show --pretty=oneline --abbrev-commit",
            "sudo git log --pretty=oneline --abbrev-commit",
        ];
        assert_silent(check, &cases);
    }

    #[test]
    fn explains_the_rewrite() {
        assert_explains(
            check,
            &[(
                "git log --pretty=oneline --abbrev-commit",
                "git log --oneline is short for --pretty=oneline --abbrev-commit.",
            )],
        );
    }

    #[test]
    fn suggestion_parses_again_and_is_not_rewritten_twice() {
        let inputs = [
            "git log --pretty=oneline --abbrev-commit",
            "git log --abbrev-commit --graph --format=oneline -3 > out",
        ];
        assert_stable(check, &inputs);
    }
}
