use crate::args::{self, Spec};
use crate::parser::{Command, Pipeline};
use crate::rules::{Rewrite, word};

// No matcher flags (`-E`, `-F`, `-G`, `-P`) and no `-V`, which prints the program's own name.
const GREP: Spec = Spec {
    flags: "chHilLnoqrRsvwx",
    with_value: "eABCm",
};

pub fn check(pipeline: &Pipeline) -> Option<Rewrite> {
    crate::rules::rewrite_each_stage(pipeline, rewrite)
}

fn rewrite(command: &Command) -> Option<(Command, String)> {
    let (name, flag) = match command.name.value.as_str() {
        "egrep" => ("egrep", "-E"),
        "fgrep" => ("fgrep", "-F"),
        _ => return None,
    };
    // GNU egrep and fgrep warn on stderr that they are obsolescent; grep -E does not.
    if args::split(&command.args, &GREP).is_none() || crate::rules::redirects_stderr(command) {
        return None;
    }
    let mut args = vec![word(flag)];
    args.extend_from_slice(&command.args);
    let command = Command {
        name: word("grep"),
        args,
        redirects: command.redirects.clone(),
    };
    let explanation = format!("{name} is obsolescent; grep {flag} does the same.");
    Some((command, explanation))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::testing::{assert_explains, assert_rewrites, assert_silent, assert_stable};

    #[test]
    fn rewrites_to_grep_with_a_matcher_flag() {
        let cases = [
            ("egrep 'a|b' f", "grep -E 'a|b' f"),
            ("fgrep a.b f", "grep -F a.b f"),
            ("egrep -i 'a|b' f g", "grep -E -i 'a|b' f g"),
            ("egrep -c x f", "grep -E -c x f"),
            ("egrep -e a -e b f", "grep -E -e a -e b f"),
            ("egrep x", "grep -E x"),
            ("egrep x f > out", "grep -E x f > out"),
            ("egrep x f 2>/dev/null", "grep -E x f 2> /dev/null"),
            ("egrep -eFOO f", "grep -E -eFOO f"),
            ("egrep -rn -A 2 x dir", "grep -E -rn -A 2 x dir"),
            ("cat f | egrep 'a|b'", "cat f | grep -E 'a|b'"),
            ("egrep x f | sort", "grep -E x f | sort"),
        ];
        assert_rewrites(check, &cases);
    }

    #[test]
    fn stays_silent_when_a_precondition_fails() {
        let cases = [
            "grep -E x f",
            "egrep -E x f",
            "egrep -F x f",
            "fgrep -E x f",
            "egrep -iF x f",
            "egrep -G x f",
            "egrep -P x f",
            "egrep --color=auto x f",
            "egrep --fixed-strings x f",
            "egrep -- x f",
            "egrep -V",
            "fgrep -V",
            "egrep -iV x f",
            "egrep --version",
            "egrep -Z x f",
            "egrep x f -i",
            "egrep x -",
            "egrep x f 2>&1",
            "egrep x f 2> err",
            "egrep x f 2>&1 | wc -l",
            "egrep x f > out 2>&1",
            "rgrep x",
            "zegrep x f",
            "sudo egrep x f",
        ];
        assert_silent(check, &cases);
    }

    #[test]
    fn explains_the_rewrite() {
        let cases = [
            ("egrep x f", "egrep is obsolescent; grep -E does the same."),
            ("fgrep x f", "fgrep is obsolescent; grep -F does the same."),
        ];
        assert_explains(check, &cases);
    }

    #[test]
    fn suggestion_parses_again_and_is_not_rewritten_twice() {
        let inputs = ["egrep 'a|b' 'my file'", "cat f | fgrep -i x > out"];
        assert_stable(check, &inputs);
    }
}
