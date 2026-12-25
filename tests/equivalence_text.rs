mod common;

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use common::{
    assert_excluded_and_different, assert_same_files, assert_same_output, fixtures, sh, suggest,
};

#[test]
fn useless_cat_suggestions_match_the_original() {
    let dir = fixtures("useless-cat");
    let originals = [
        "cat app.log | grep ERROR",
        "cat app.log | grep -ci error",
        "cat app.log | grep -n -v info",
        "cat app.log | grep -e warn -e ERROR",
        "cat app.log | grep -o 'disk full'",
        "cat 'my file.txt' | grep -w line",
        "cat app.log | head -n 2",
        "cat app.log | head -n3",
        "cat app.log | head -c 20",
        "cat app.log | tail -n 2",
        "cat app.log | tail -n +3",
        "cat app.log | tail -c 10",
        "cat app.log | sort",
        "cat app.log | sort -rn",
        "cat app.log | sort -t ' ' -k 2",
        "cat app.log | sort | uniq -c",
        "cat 'my file.txt' | sort -u",
        "cat app.log | uniq -c",
        "cat app.log | uniq -i -f 1",
        "cat app.log | grep warn | sort | head -n 1",
        "cat app.log | wc -l",
        "cat app.log | wc -w",
        "cat app.log | wc -c",
        "cat app.log | wc -m",
        "cat 'my file.txt' | wc -l",
        "cat my\\ file.txt | wc -l",
        "cat app.log | grep ERROR | wc -l",
        "cat app.log | cut -d ' ' -f 2",
        "cat app.log | cut -c 1-5",
        "cat app.log | cut -s -d , -f 1",
        "cat 'my file.txt' | cut -b 3-",
        "cat app.log | sed 's/ERROR/E/'",
        "cat app.log | sed -n '2,3p'",
        "cat app.log | sed -E 's/(warn) ([0-9]+)/\\2 \\1/'",
        "cat app.log | sed -n '$='",
        "cat app.log | sed '/error/,/warn 10/d'",
        "cat app.log | sed 's|ERROR|E/R|g'",
        "cat app.log | sed 3q | sort",
        "cat app.log | tr a-z A-Z",
        "cat app.log | tr -d 0-9",
        "cat app.log | tr -s ' '",
        "cat app.log | tr -cd 'a-z\\n'",
        "cat app.log | tr ' ' '\\n' | sort | uniq -c",
    ];
    assert_same_output(&dir, &originals);
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

#[test]
fn useless_cat_into_checksum_and_dump_tools_matches_the_original() {
    let dir = fixtures("useless-cat-checksums");
    let originals = [
        "cat app.log | shasum",
        "cat app.log | shasum -a 256",
        "cat 'my file.txt' | shasum -b",
        "cat app.log | sha1sum",
        "cat app.log | sha256sum",
        "cat app.log | md5sum",
        "cat app.log | md5",
        "cat app.log | md5 -q",
        "cat app.log | base64",
        "cat app.log | xxd",
        "cat app.log | xxd -p -c 8",
        "cat app.log | od -c",
        "cat app.log | od -A x -t x1 -N 16",
    ];
    // md5 is BSD only and xxd comes with vim; every other tool must be installed.
    let available: Vec<&str> = originals
        .into_iter()
        .filter(|original| {
            let tool = original
                .split(" | ")
                .nth(1)
                .and_then(|stage| stage.split(' ').next())
                .expect("a second stage");
            let installed = sh(&dir, &format!("command -v {tool}")).status.success();
            assert!(
                installed || ["md5", "xxd"].contains(&tool),
                "{tool} is missing"
            );
            installed
        })
        .collect();
    assert_same_output(&dir, &available);
    assert!(sh(&dir, "base64 < app.log > encoded").status.success());
    assert_same_output(&dir, &["cat encoded | base64 -d"]);
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

#[test]
fn useless_cat_into_awk_and_jq_matches_the_original() {
    let dir = fixtures("useless-cat-awk-jq");
    let records = "{\"name\":\"x\",\"n\":1}\n{\"name\":\"y\",\"n\":2}\n";
    fs::write(dir.join("records.json"), records).expect("write records.json");
    let originals = [
        "cat app.log | awk '{print $1}'",
        "cat app.log | awk -F ' ' '{print $2, NF}'",
        "cat numbers.txt | awk '{s += $1} END {print s, NR}'",
        "cat app.log | awk -v w=warn '$1 == w'",
        "cat app.log | awk '{print FILENAME \":\" FNR}'",
        "cat app.log | awk '$2 > 2 {print $2}'",
    ];
    assert_same_output(&dir, &originals);
    let excluded = [
        (
            "cat app.log | awk 'NR == 1 {system(\"head -n 1\")}'",
            "awk 'NR == 1 {system(\"head -n 1\")}' < app.log",
        ),
        (
            "cat app.log | awk '{print > \"copy.log\"}'",
            "awk '{print > \"copy.log\"}' < app.log",
        ),
        (
            "cat app.log | awk '{print \"a;\" > \"copy.log\"}'",
            "awk '{print \"a;\" > \"copy.log\"}' < app.log",
        ),
    ];
    for (original, rewrite) in excluded {
        assert_eq!(suggest(original), None, "{original:?}");
        assert_eq!(sh(&dir, rewrite).status.code(), Some(0), "{rewrite:?}");
    }
    // jq is not part of the base system everywhere.
    if sh(&dir, "command -v jq").status.success() {
        let originals = [
            "cat records.json | jq .name",
            "cat records.json | jq -r .name",
            "cat records.json | jq -cs 'map(.n)'",
            "cat records.json | jq input_filename",
        ];
        assert_same_output(&dir, &originals);
    }
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

#[test]
fn suggestions_with_redirects_write_the_same_files() {
    let originals = [
        "cat app.log | grep ERROR > errors.txt",
        "cat app.log | grep ERROR >> errors.txt",
        "cat app.log | grep ERROR 2>/dev/null",
        "cat app.log | grep ERROR > errors.txt 2>&1",
        "cat app.log | grep warn | sort > sorted.txt",
        "cat app.log | grep ERROR > errors.txt | wc -c",
        "cat app.log | head -n 2 > 'top lines.txt'",
        "cat app.log | wc -l > count.txt",
        "cat app.log | tr a-z A-Z 2> err.txt",
        "cat app.log | grep ERROR | tr a-z A-Z < case.txt",
        "sort app.log | uniq > unique.txt",
        "sort app.log | uniq >> unique.txt 2>&1",
        "sort app.log | uniq | head -n 2 > top.txt",
        "tr ' ' '\\n' < app.log | sort | uniq > words.txt",
    ];
    assert_same_files("redirect", &originals);
}

#[test]
fn excluded_flags_really_change_the_output() {
    let dir = fixtures("useless-cat-excluded");
    let pairs = [
        ("cat app.log | grep -H ERROR", "grep -H ERROR app.log"),
        ("cat app.log | grep -l ERROR", "grep -l ERROR app.log"),
    ];
    assert_excluded_and_different(&dir, &pairs);
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

#[test]
fn sort_uniq_suggestions_match_the_original() {
    let dir = fixtures("sort-uniq");
    let originals = [
        "sort app.log | uniq",
        "sort -r app.log | uniq",
        "sort -u app.log | uniq",
        "sort app.log 'my file.txt' | uniq",
        "sort case.txt | uniq",
        "sort numbers.txt | uniq",
        "grep -v info app.log | sort | uniq",
        "tr ' ' '\\n' < app.log | sort | uniq | wc -l",
    ];
    assert_same_output(&dir, &originals);
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

#[test]
fn sort_flags_that_change_equality_really_change_the_output() {
    let dir = fixtures("sort-uniq-excluded");
    let pairs = [
        ("sort -f case.txt | uniq", "sort -u -f case.txt"),
        ("sort -n numbers.txt | uniq", "sort -u -n numbers.txt"),
    ];
    assert_excluded_and_different(&dir, &pairs);
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

#[cfg(target_os = "linux")]
#[test]
fn wc_without_a_filename_is_silent() {
    let dir = fixtures("wc-padding");
    assert_eq!(suggest("cat app.log | wc"), None);
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

fn count(dir: &Path, command: &str) -> (String, Option<i32>) {
    let output = sh(dir, command);
    let stdout = String::from_utf8(output.stdout).expect("count is UTF-8");
    let unpadded = stdout.trim_start_matches(' ');
    (unpadded.to_string(), output.status.code())
}

#[test]
fn grep_count_suggestions_match_the_original_count() {
    let dir = fixtures("grep-count");
    let originals = [
        "grep ERROR app.log | wc -l",
        "grep -i error app.log | wc -l",
        "grep -v info app.log | wc -l",
        "grep -w line 'my file.txt' | wc -l",
        "grep -x a case.txt | wc -l",
        "grep -E 'warn|info' app.log | wc -l",
        "grep -F 'disk full' app.log | wc -l",
        "grep -e warn -e ERROR app.log | wc -l",
        "grep '' app.log | wc -l",
        "sort app.log | grep info | wc -l",
        "grep ERROR app.log | wc -l 2>/dev/null",
    ];
    for original in originals {
        let Some(suggestion) = suggest(original) else {
            panic!("tipun must suggest a rewrite for {original:?}");
        };
        let expected = count(&dir, original);
        assert_eq!(expected.1, Some(0), "original: {original:?}");
        assert_eq!(
            count(&dir, &suggestion),
            expected,
            "{original:?} vs {suggestion:?}"
        );
    }
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

#[test]
fn grep_count_without_matches_differs_only_in_exit_status() {
    let dir = fixtures("grep-count-no-match");
    let original = "grep missing app.log | wc -l";
    let suggestion = suggest(original).expect("tipun must suggest a rewrite");
    assert_eq!(count(&dir, original), ("0\n".to_string(), Some(0)));
    assert_eq!(count(&dir, &suggestion), ("0\n".to_string(), Some(1)));
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

#[test]
fn grep_flags_that_change_what_is_printed_really_change_the_count() {
    let dir = fixtures("grep-count-excluded");
    let pairs = [
        ("grep -o r app.log | wc -l", "grep -c -o r app.log"),
        (
            "grep -A 1 ERROR app.log | wc -l",
            "grep -c -A 1 ERROR app.log",
        ),
        (
            "grep ERROR app.log 'my file.txt' | wc -l",
            "grep -c ERROR app.log 'my file.txt'",
        ),
    ];
    for (original, rewrite) in pairs {
        assert_eq!(suggest(original), None, "original: {original:?}");
        assert_ne!(
            count(&dir, original).0,
            count(&dir, rewrite).0,
            "original: {original:?}"
        );
    }
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

const OH_MY_ZSH_GREP: &str =
    "grep --color=auto --exclude-dir={.bzr,CVS,.git,.hg,.svn,.idea,.tox,.venv,venv}";

fn with_grep_alias(command: &str) -> String {
    command.replace("grep ", &format!("{OH_MY_ZSH_GREP} "))
}

fn zsh(dir: &Path, command: &str) -> Vec<u8> {
    let output = Command::new("zsh")
        .args(["-f", "-c", command])
        .current_dir(dir)
        .output()
        .expect("zsh must be installed to run this test");
    assert_eq!(output.status.code(), Some(0), "command: {command:?}");
    output.stdout
}

fn zsh_on_terminal(dir: &Path, command: &str) -> Vec<u8> {
    let mut script = Command::new("script");
    if cfg!(target_os = "macos") {
        script.args(["-q", "/dev/null", "zsh", "-f", "-c", "eval \"$TIPUN_CMD\""]);
    } else {
        script.args([
            "-q",
            "-e",
            "-c",
            "zsh -f -c 'eval \"$TIPUN_CMD\"'",
            "/dev/null",
        ]);
    }
    let output = script
        .env("TIPUN_CMD", command)
        .env("TERM", "xterm-256color")
        .current_dir(dir)
        .stdin(std::process::Stdio::null())
        .output()
        .expect("failed to run script");
    assert_eq!(output.status.code(), Some(0), "command: {command:?}");
    output.stdout
}

#[test]
fn harmless_grep_alias_options_keep_suggestions_equivalent() {
    let dir = fixtures("grep-alias");
    let originals = [
        ("cat app.log | grep ERROR", true),
        ("cat app.log | grep -v info", false),
        ("cat 'my file.txt' | grep -w line", true),
        ("cat app.log | grep -e warn -e ERROR | sort", false),
    ];
    for (original, colored_on_terminal) in originals {
        let suggestion = suggest(original).expect("tipun must suggest a rewrite");
        let (original, suggestion) = (with_grep_alias(original), with_grep_alias(&suggestion));
        assert_eq!(
            zsh(&dir, &suggestion),
            zsh(&dir, &original),
            "{original:?} vs {suggestion:?}"
        );
        let colored = zsh_on_terminal(&dir, &original);
        assert_eq!(
            colored.windows(2).any(|pair| pair == b"\x1b["),
            colored_on_terminal,
            "color on a terminal: {original:?}"
        );
        assert_eq!(
            zsh_on_terminal(&dir, &suggestion),
            colored,
            "{original:?} vs {suggestion:?}"
        );
    }
    let counts = [
        "grep ERROR app.log | wc -l",
        "grep -i error app.log | wc -l",
    ];
    for original in counts {
        let suggestion = suggest(original).expect("tipun must suggest a rewrite");
        let (original, suggestion) = (with_grep_alias(original), with_grep_alias(&suggestion));
        let unpadded = |output: Vec<u8>| {
            let text = String::from_utf8(output).expect("count is UTF-8");
            text.replace(' ', "")
        };
        assert_eq!(
            unpadded(zsh(&dir, &suggestion)),
            unpadded(zsh(&dir, &original)),
            "{original:?} vs {suggestion:?}"
        );
        assert_eq!(
            unpadded(zsh_on_terminal(&dir, &suggestion)),
            unpadded(zsh_on_terminal(&dir, &original)),
            "{original:?} vs {suggestion:?}"
        );
    }
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

#[test]
fn rewrites_inside_and_chains_match_the_original() {
    let originals = [
        "cd src && cat main.txt | grep line",
        "cat app.log | grep ERROR > errors.txt && ls -a -F errors.txt",
        "mkdir out && cat app.log | sort | uniq > out/sorted.txt",
        "touch new.txt && ls -a -F src && cat app.log | wc -l",
        "cat app.log | grep warn && cat 'my file.txt' | grep line",
    ];
    assert_same_files("chain", &originals);
}

#[test]
fn merged_stages_stay_silent_before_the_end_of_a_chain() {
    let dir = fixtures("chain-error-path");
    let cases = [
        (
            "sort missing.txt | uniq && touch continued",
            "sort -u missing.txt && touch continued",
        ),
        (
            "cat missing.txt | sort && touch continued",
            "sort missing.txt && touch continued",
        ),
    ];
    for (original, rewrite) in cases {
        assert_eq!(suggest(original), None, "original: {original:?}");
        assert_eq!(
            sh(&dir, original).status.code(),
            Some(0),
            "original: {original:?}"
        );
        assert!(
            dir.join("continued").exists(),
            "{original:?} runs the rest of the chain"
        );
        fs::remove_file(dir.join("continued")).expect("remove marker");
        assert_ne!(
            sh(&dir, rewrite).status.code(),
            Some(0),
            "rewrite: {rewrite:?}"
        );
        assert!(
            !dir.join("continued").exists(),
            "{rewrite:?} skips the rest of the chain"
        );
    }
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

#[test]
fn rules_stay_silent_after_exec_redirects_later_output() {
    let dir = fixtures("exec-redirect");
    let written = |command: &str| {
        let output = zsh(&dir, command);
        assert!(output.is_empty(), "{command:?} writes to out, not stdout");
        fs::read(dir.join("out")).expect("read out")
    };
    for prefix in ["", "time "] {
        let original = format!("{prefix}exec > out && grep ERROR app.log | wc -l");
        let rewrite = format!("{prefix}exec > out && grep -c ERROR app.log");
        assert_eq!(suggest(&original), None, "original: {original:?}");
        let (expected, actual) = (written(&original), written(&rewrite));
        if cfg!(target_os = "macos") {
            assert_ne!(
                actual, expected,
                "BSD wc pads the count written by {original:?}"
            );
        }
        assert_eq!(String::from_utf8_lossy(&expected).trim(), "2");
    }
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

#[test]
fn grep_head_suggestions_print_the_same_lines() {
    let dir = fixtures("grep-head");
    let originals = [
        "grep ERROR app.log | head -n 1",
        "grep -v info app.log | head -n 2",
        "grep -in e app.log | head -2",
        "grep -x a case.txt | head -n1",
        "grep -E 'warn|info' app.log | head -n 2",
        "grep -F 'disk full' app.log | head -n 5",
        "grep -e warn -e ERROR app.log | head -n 1",
        "grep '' app.log | head",
        "grep -w line 'my file.txt' | head -n 1",
    ];
    assert_same_output(&dir, &originals);
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

#[test]
fn grep_head_without_matches_differs_only_in_exit_status() {
    let dir = fixtures("grep-head-no-match");
    let original = "grep missing app.log | head -n 2";
    let suggestion = suggest(original).expect("tipun must suggest a rewrite");
    let (expected, actual) = (sh(&dir, original), sh(&dir, &suggestion));
    assert_eq!(
        (expected.stdout.len(), expected.status.code()),
        (0, Some(0))
    );
    assert_eq!((actual.stdout.len(), actual.status.code()), (0, Some(1)));
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

#[test]
fn grep_head_excluded_flags_really_change_the_output() {
    let dir = fixtures("grep-head-excluded");
    fs::write(dir.join("repeated.txt"), "xx\n").expect("write repeated.txt");
    let pairs = [(
        "grep -o x repeated.txt | head -n 1",
        "grep -m 1 -o x repeated.txt",
    )];
    assert_excluded_and_different(&dir, &pairs);
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

#[test]
fn grep_v_merge_suggestions_drop_the_same_lines() {
    let dir = fixtures("grep-v-merge");
    let originals = [
        "grep -v info app.log | grep -v ERROR",
        "grep -vi error app.log | grep -iv warn",
        "grep -v info app.log | grep -v ERROR | grep -v disk",
        "grep -vw b 'my file.txt' | grep -vw first",
        "grep -vx a case.txt | grep -vx B",
        "grep -vF 'disk full' app.log | grep -vF info",
        "grep -vE 'warn|info' app.log | grep -vE '^e'",
        "cat app.log | grep -v info | grep -v ERROR | sort",
        "grep -v 2 < numbers.txt | grep -v 01",
    ];
    assert_same_output(&dir, &originals);
    for original in [
        "grep -v '' app.log | grep -v x",
        "grep -v e app.log | grep -v r",
    ] {
        let suggestion = suggest(original).expect("tipun must suggest a rewrite");
        let (expected, actual) = (sh(&dir, original), sh(&dir, &suggestion));
        assert_eq!(actual.stdout, expected.stdout, "{original:?}");
        assert_eq!(actual.status.code(), expected.status.code(), "{original:?}");
    }
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

#[test]
fn grep_v_merge_excluded_flags_really_change_the_output() {
    let dir = fixtures("grep-v-merge-excluded");
    let pairs = [
        (
            "grep -vn info app.log | grep -vn ERROR",
            "grep -vn -e info -e ERROR app.log",
        ),
        (
            "grep -v info app.log | grep -vi error",
            "grep -v -e info -e error app.log",
        ),
    ];
    assert_excluded_and_different(&dir, &pairs);
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

#[cfg(target_os = "macos")]
#[test]
fn bsd_grep_uses_the_last_of_e_and_f() {
    let dir = fixtures("grep-v-merge-e-f");
    fs::write(dir.join("dots.txt"), "a.b\naxb\nkeep\n").expect("write dots.txt");
    let pairs = [(
        "grep -vEF z dots.txt | grep -vFE a.b",
        "grep -vEF -e z -e a.b dots.txt",
    )];
    assert_excluded_and_different(&dir, &pairs);
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

#[test]
fn merged_greps_write_the_same_redirected_files() {
    let originals = [
        "grep -v info app.log | grep -v ERROR > out.txt",
        "grep -v info app.log | grep -v ERROR >> app.log.out",
        "grep -v info app.log | grep -v ERROR 2>/dev/null",
        "grep ERROR app.log | head -n 1 > out.txt",
        "grep ERROR app.log | head -n 1 2>/dev/null",
    ];
    assert_same_files("grep-redirects", &originals);
}

#[cfg(target_os = "linux")]
#[test]
fn gnu_grep_warnings_stay_out_of_a_merged_stdout() {
    let dir = fixtures("grep-stderr");
    let pairs = [
        (
            "grep -vE '*a' app.log | grep -vE z 2>&1",
            "grep -vE -e '*a' -e z app.log 2>&1",
        ),
        (
            "grep -E '*a|ERROR' app.log | head -n 1 2>&1",
            "grep -m 1 -E '*a|ERROR' app.log 2>&1",
        ),
    ];
    assert_excluded_and_different(&dir, &pairs);
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

#[test]
fn sed_reading_stdin_by_name_is_excluded() {
    let dir = fixtures("sed-stdin");
    for script in ["r /dev/stdin", "r /dev/fd/0"] {
        let original = format!("cat app.log | sed '{script}'");
        assert_eq!(suggest(&original), None, "{original:?}");
        let run = |command: &str| {
            let mut child = Command::new("/bin/sh")
                .args(["-c", command])
                .current_dir(&dir)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .expect("run sh");
            child
                .stdin
                .take()
                .expect("stdin is piped")
                .write_all(b"extra\n")
                .expect("write stdin");
            child.wait_with_output().expect("wait for sh").stdout
        };
        assert_ne!(run(&original), run(&format!("sed '{script}' app.log")));
    }
    fs::remove_dir_all(dir).expect("remove fixture dir");
}

#[test]
fn egrep_and_fgrep_match_grep_with_the_matcher_flag() {
    let dir = fixtures("egrep");
    let originals = [
        "egrep 'disk|warn' app.log",
        "egrep -i '^(error|info)' app.log",
        "egrep -c 'warn [0-9]+' app.log",
        "egrep -v 'a|b' case.txt 'my file.txt'",
        "fgrep 'warn 1' app.log",
        "fgrep -x a case.txt",
        "cat app.log | fgrep -v info | sort",
    ];
    assert_same_output(&dir, &originals);
    assert_same_files("egrep-redirect", &["egrep '0?1' numbers.txt > out"]);
    assert_eq!(suggest("egrep -V"), None);
    if cfg!(target_os = "macos") {
        assert_ne!(sh(&dir, "egrep -V").stdout, sh(&dir, "grep -E -V").stdout);
    }
    assert_eq!(suggest("egrep warn app.log 2>&1"), None);
    let warns = !sh(&dir, "egrep warn app.log").stderr.is_empty();
    let captured = |command| sh(&dir, command).stdout;
    assert_eq!(
        warns,
        captured("egrep warn app.log 2>&1") != captured("grep -E warn app.log 2>&1")
    );
    for original in ["egrep 'x|y' app.log", "fgrep -c a.b app.log"] {
        let suggestion = suggest(original).expect("tipun must suggest a rewrite");
        let (expected, actual) = (sh(&dir, original), sh(&dir, &suggestion));
        assert_eq!(actual.stdout, expected.stdout, "{original:?}");
        assert_eq!(actual.status.code(), expected.status.code(), "{original:?}");
    }
    fs::remove_dir_all(dir).expect("remove fixture dir");
}
