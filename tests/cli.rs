use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

type Vars<'a> = &'a [(&'a str, &'a str)];

fn tipun(args: &[&str]) -> Output {
    tipun_with_env(args, &[])
}

fn tipun_with_env(args: &[&str], vars: Vars) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tipun"))
        .args(args)
        .env_remove("TIPUN_DEBUG")
        .env_remove("TIPUN_DISABLE")
        .env_remove("TIPUN_SKIP")
        .env_remove("CI")
        .env_remove("HISTFILE")
        .env("TIPUN_NO_UPDATE", "1")
        .envs(vars.iter().copied())
        .output()
        .expect("failed to run tipun")
}

fn state_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tipun-state-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create state dir");
    dir
}

fn tipun_with_updates(args: &[&str], state: &Path, vars: Vars) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tipun"))
        .args(args)
        .env_remove("TIPUN_DEBUG")
        .env_remove("TIPUN_DISABLE")
        .env_remove("TIPUN_SKIP")
        .env_remove("TIPUN_NO_UPDATE")
        .env_remove("CI")
        .env("TIPUN_STATE_DIR", state)
        .envs(vars.iter().copied())
        .output()
        .expect("failed to run tipun")
}

#[test]
fn analyze_records_the_daily_update_check() {
    let state = state_dir("check");
    let output = tipun_with_updates(&["analyze", "--command", "ls"], &state, &[]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    assert!(state.join("last-update-check").exists());
    fs::remove_dir_all(state).expect("remove state dir");
}

#[test]
fn analyze_skips_the_update_check_when_disabled() {
    let cases: [Vars; 3] = [
        &[("TIPUN_NO_UPDATE", "1")],
        &[("CI", "true")],
        &[("TIPUN_DISABLE", "1")],
    ];
    for vars in cases {
        let state = state_dir("disabled");
        let output = tipun_with_updates(&["analyze", "--command", "ls"], &state, vars);
        assert_eq!(output.status.code(), Some(0), "env: {vars:?}");
        assert!(!state.join("last-update-check").exists(), "env: {vars:?}");
        fs::remove_dir_all(state).expect("remove state dir");
    }
}

#[test]
fn analyze_prints_the_update_notice_once() {
    let state = state_dir("notice");
    fs::write(state.join("last-update-check"), "").expect("write stamp");
    fs::write(state.join("updated"), "v9.9.9\n").expect("write notice");
    let first = tipun_with_updates(&["analyze", "--command", "ls"], &state, &[]);
    assert_eq!(
        String::from_utf8_lossy(&first.stderr),
        "tipun updated to v9.9.9\n"
    );
    assert!(!state.join("updated").exists());
    let second = tipun_with_updates(&["analyze", "--command", "ls"], &state, &[]);
    assert!(second.stderr.is_empty());
    fs::remove_dir_all(state).expect("remove state dir");
}

#[test]
fn update_refuses_copies_not_installed_by_the_script() {
    let state = state_dir("refuse");
    let elsewhere = state.join("elsewhere");
    fs::create_dir_all(&elsewhere).expect("create dir");
    for recorded in [None, Some(&elsewhere)] {
        if let Some(dir) = recorded {
            fs::write(state.join("install-path"), dir.display().to_string()).expect("write");
        }
        let output = tipun_with_updates(&["update"], &state, &[]);
        assert_eq!(output.status.code(), Some(1), "recorded: {recorded:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            "tipun was not installed by install.sh; update it the way you installed it\n"
        );
        let quiet = tipun_with_updates(&["update", "--quiet"], &state, &[]);
        assert_eq!(quiet.status.code(), Some(1), "recorded: {recorded:?}");
        assert!(quiet.stderr.is_empty() && quiet.stdout.is_empty());
    }
    fs::remove_dir_all(state).expect("remove state dir");
}

#[test]
fn suggest_prints_the_rewrite() {
    let output = tipun(&["suggest", "cat 'my file' | grep ERROR"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"grep ERROR 'my file'\n");
    assert!(output.stderr.is_empty());
    let output = tipun(&["suggest", "cd src&&cat f | grep x"]);
    assert_eq!(output.stdout, b"cd src && grep x f\n");
    let output = tipun(&["suggest", "cat my\\ file \\\n  | grep ERROR"]);
    assert_eq!(output.stdout, b"grep ERROR my\\ file\n");
}

#[test]
fn suggest_is_silent_without_a_rewrite() {
    let commands = [
        "ls | grep x",
        "echo $HOME",
        "",
        "FOO=1 cat f",
        "ls >",
        "cd src && ls",
        "cd src; cat f | grep x",
        "false || cat f | grep x",
        "cat f | grep x &",
        "cd src &&",
        "cat my\\file | grep x",
        "ca\\\nt f | grep x",
    ];
    for command in commands {
        let output = tipun(&["suggest", command]);
        assert_eq!(output.status.code(), Some(1), "command: {command:?}");
        assert!(output.stdout.is_empty(), "command: {command:?}");
        assert!(output.stderr.is_empty(), "command: {command:?}");
    }
}

#[test]
fn analyze_prints_the_tip_on_stderr() {
    let cases: [&[&str]; 6] = [
        &["analyze", "--command", "cat app.log | grep ERROR"],
        &[
            "analyze",
            "--command=cat app.log | grep ERROR",
            "--expanded=cat app.log | grep --color=auto --exclude-dir={.bzr,CVS,.git,.hg,.svn,.idea,.tox,.venv,venv} ERROR",
        ],
        &[
            "analyze",
            "--command=cat  app.log|grep ERROR",
            "--expanded=cat app.log | grep 'ERROR'",
        ],
        &[
            "analyze",
            "--command=cat app.log | grep ERROR",
            "--expanded=cat app.log | grep ERROR",
        ],
        &[
            "analyze",
            "--command",
            "cat app.log | grep ERROR",
            "--exit-code",
            "0",
        ],
        &["analyze", "--command=cat app.log | grep ERROR"],
    ];
    for args in cases {
        let output = tipun(args);
        assert_eq!(output.status.code(), Some(0), "args: {args:?}");
        assert!(output.stdout.is_empty(), "args: {args:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            "tipun tip: grep ERROR app.log\n  grep can read the file itself, no need for cat.\n",
            "args: {args:?}"
        );
    }
}

#[test]
fn analyze_is_silent_when_aliases_change_the_command() {
    let command = "--command=cat app.log | grep ERROR";
    for expanded in [
        "--expanded=bat app.log | grep ERROR",
        "--expanded=cat app.log | grep --color=always ERROR",
        "--expanded=cat app.log | grep -v ERROR",
        "--expanded=cat app.log | grep ERROR | less",
        "--expanded=cat app.log | grep ERROR > out",
        "--expanded=cat $LOG | grep ERROR",
        "--expanded=",
    ] {
        let output = tipun(&["analyze", command, expanded]);
        assert_eq!(output.status.code(), Some(0), "{expanded:?}");
        assert!(output.stdout.is_empty(), "{expanded:?}");
        assert!(output.stderr.is_empty(), "{expanded:?}");
    }
}

#[test]
fn analyze_is_silent_when_a_color_alias_would_reach_the_terminal() {
    let command = "--command=grep ERROR app.log | head -n 2";
    let tip = "tipun tip: grep -m 2 ERROR app.log\n  grep -m stops after the first matching lines, no need for head.\n";
    let cases = [
        ("--expanded=grep ERROR app.log | head -n 2", tip),
        ("--expanded=grep --color=auto ERROR app.log | head -n 2", ""),
        (
            "--expanded=grep --colour=auto ERROR app.log | head -n 2",
            "",
        ),
        ("--aliases=alias grep='grep --color=auto'\n", ""),
    ];
    for (expanded, expected) in cases {
        let output = tipun(&["analyze", command, expanded]);
        assert_eq!(output.status.code(), Some(0), "{expanded:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            expected,
            "{expanded:?}"
        );
    }
    let count = [
        "analyze",
        "--command=grep ERROR app.log | wc -l",
        "--expanded=grep --color=auto ERROR app.log | wc -l",
    ];
    assert!(tipun(&count).stderr.is_empty());
}

#[test]
fn analyze_expands_bash_aliases() {
    let command = "--command=cat app.log | grep ERROR";
    let tip = "tipun tip: grep ERROR app.log\n  grep can read the file itself, no need for cat.\n";
    let cases = [
        ("--aliases=", tip),
        (
            "--aliases=alias grep='grep --color=auto'\nalias ll='ls -alF'\n",
            tip,
        ),
        ("--aliases=alias cat='bat'\n", ""),
        ("--aliases=alias grep='grep -v'\n", ""),
        ("--aliases=alias cat='cat '\n", ""),
        ("--aliases=not alias output", ""),
    ];
    for (aliases, expected) in cases {
        let output = tipun(&["analyze", command, aliases]);
        assert_eq!(output.status.code(), Some(0), "{aliases:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            expected,
            "{aliases:?}"
        );
    }
    let both = [
        "analyze",
        command,
        "--expanded=cat app.log | grep ERROR",
        "--aliases=",
    ];
    let output = tipun(&both);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&output.stderr), tip);
}

#[test]
fn analyze_is_silent_when_the_suggestion_runs_a_command_that_may_be_aliased() {
    let command = "--command=egrep x f";
    let expanded = "--expanded=egrep x f";
    let tip = "tipun tip: grep -E x f\n  egrep is obsolescent; grep -E does the same.\n";
    let cases: [(&[&str], &str); 10] = [
        (&[], ""),
        (&["--aliases="], tip),
        (&["--aliases=alias ll='ls -l'\n"], tip),
        (&["--aliases=alias grep='grep -v'\n"], ""),
        (&[expanded], ""),
        (
            &[expanded, "--aliases=alias ll=ls\nalias -g G='| less'\n"],
            tip,
        ),
        (&[expanded, "--aliases=alias grep=ugrep\n"], ""),
        (&[expanded, "--aliases=alias -g grep=ugrep\n"], ""),
        (&[expanded, "--aliases=alias q='a\nb'\n"], ""),
        (&[expanded, "--aliases=alias -g -- -E=-v\n"], ""),
    ];
    for (extra, expected) in cases {
        let args = [&["analyze", command][..], extra].concat();
        let output = tipun(&args);
        assert_eq!(output.status.code(), Some(0), "{extra:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            expected,
            "{extra:?}"
        );
    }
}

#[test]
fn zsh_hook_passes_its_aliases() {
    let bin = Path::new(env!("CARGO_BIN_EXE_tipun"))
        .parent()
        .expect("binary has a directory");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let run = |aliases: &str| {
        let script = format!(
            "eval \"$(tipun init zsh)\"; {aliases} \
             _tipun_preexec 'egrep x f' '' 'egrep x f'; _tipun_precmd"
        );
        let output = Command::new("zsh")
            .args(["-f", "-c", &script])
            .env("PATH", &path)
            .env("TIPUN_NO_UPDATE", "1")
            .env_remove("TIPUN_DEBUG")
            .env_remove("TIPUN_DISABLE")
            .env_remove("TIPUN_SKIP")
            .env_remove("CI")
            .output()
            .expect("failed to run zsh");
        String::from_utf8_lossy(&output.stderr).into_owned()
    };
    assert!(run("").contains("tipun tip: grep -E x f"));
    assert_eq!(run("alias grep='grep -v';"), "");
    assert_eq!(run("alias -g -- -E=-v;"), "");
}

#[test]
fn a_quoted_command_does_not_vouch_for_the_one_a_suggestion_adds() {
    let output = tipun(&[
        "analyze",
        "--command='grep' x f && egrep x f",
        "--aliases=alias grep='grep -v'\n",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty(), "{:?}", output.stderr);
    let repeated = tipun(&[
        "analyze",
        "--command=grep x f && egrep -r x dir",
        "--aliases=alias grep='grep --exclude-dir=skip'\n",
    ]);
    assert!(repeated.stderr.is_empty(), "{:?}", repeated.stderr);
    let unaliased = tipun(&["analyze", "--command='grep' x f && egrep x f", "--aliases="]);
    assert_eq!(
        String::from_utf8_lossy(&unaliased.stderr),
        "tipun tip: 'grep' x f && grep -E x f\n  egrep is obsolescent; grep -E does the same.\n"
    );
}

#[test]
fn init_zsh_prints_the_hooks() {
    let output = tipun(&["init", "zsh"]);
    assert_eq!(output.status.code(), Some(0));
    let script = String::from_utf8_lossy(&output.stdout);
    assert!(script.contains("add-zsh-hook preexec _tipun_preexec"));
    assert!(script.contains("add-zsh-hook precmd _tipun_precmd"));
    assert!(script.contains(r#"--aliases="$(alias -L; alias -Ls)""#));
    assert!(output.stderr.is_empty());
}

#[test]
fn init_bash_prints_the_prompt_command() {
    let output = tipun(&["init", "bash"]);
    assert_eq!(output.status.code(), Some(0));
    let script = String::from_utf8_lossy(&output.stdout);
    assert!(script.contains("_tipun_prompt() {"));
    assert!(script.contains("_tipun_snapshot() {"));
    assert!(output.stderr.is_empty());
}

#[test]
fn init_rejects_unknown_shells() {
    for args in [&["init", "fish"][..], &["init"]] {
        let output = tipun(args);
        assert_eq!(output.status.code(), Some(2), "args: {args:?}");
        assert!(output.stdout.is_empty(), "args: {args:?}");
    }
}

#[test]
fn analyze_is_silent_and_exits_zero() {
    let command = "cat app.log | grep ERROR";
    let clear_screen = "cat app.log | grep '\x1b[2J\x1b[H'";
    let cases: [(&[&str], Vars); 10] = [
        (&["analyze", "--command", "ls | grep x"], &[]),
        (&["analyze", "--command", clear_screen], &[]),
        (&["analyze", "--command", "echo $HOME"], &[]),
        (&["analyze", "--command", ""], &[]),
        (&["analyze", "--command", "-rf"], &[]),
        (&["analyze", "--command", command, "--exit-code", "1"], &[]),
        (&["analyze", "--command", command], &[("CI", "true")]),
        (
            &["analyze", "--command", command],
            &[("TIPUN_DISABLE", "1")],
        ),
        (&["analyze"], &[]),
        (&["analyze", "--command", command, "--exit-code", "x"], &[]),
    ];
    for (args, vars) in cases {
        let output = tipun_with_env(args, vars);
        assert_eq!(
            output.status.code(),
            Some(0),
            "args: {args:?} env: {vars:?}"
        );
        assert!(output.stdout.is_empty(), "args: {args:?} env: {vars:?}");
        assert!(output.stderr.is_empty(), "args: {args:?} env: {vars:?}");
    }
}

#[test]
fn report_counts_tips_in_a_history_file() {
    let dir = state_dir("report-file");
    let history = dir.join("history");
    fs::write(
        &history,
        ": 1700000000:0;cat app.log | grep x\n: 1700000001:0;git status\n: 1700000002:0;echo $HOME\n",
    )
    .expect("write history");
    let path = history.to_str().expect("utf-8 path");
    let output = tipun(&["report", "--shell", "zsh", "--file", path]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success());
    assert!(stdout.starts_with(&format!("3 commands in {path}, tipun can read 2 (66%).\n")));
    assert!(stdout.contains("cat app.log | grep x  ->  grep x app.log\n"));
    assert!(stdout.contains("Most used commands:\n"));
    assert!(
        fs::read_dir(&dir).expect("read dir").count() == 1,
        "report must not write files"
    );
    fs::remove_dir_all(dir).expect("remove dir");
}

#[test]
fn report_finds_the_history_file() {
    let dir = state_dir("report-default");
    fs::write(dir.join(".bash_history"), "#1700000000\nsort f | uniq\n").expect("write");
    fs::write(dir.join("custom"), "ls\nls\n").expect("write");
    let home = dir.to_str().expect("utf-8 path");
    let custom = dir.join("custom");
    let custom = custom.to_str().expect("utf-8 path");

    let output = tipun_with_env(&["report"], &[("HOME", home), ("SHELL", "/bin/bash")]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with("1 command in "), "stdout: {stdout}");
    assert!(
        stdout.contains("sort f | uniq  ->  sort -u f"),
        "stdout: {stdout}"
    );

    let output = tipun_with_env(
        &["report", "--shell", "bash"],
        &[("HOME", home), ("HISTFILE", custom)],
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with("2 commands in "), "stdout: {stdout}");

    let output = tipun_with_env(&["report"], &[("HOME", home), ("SHELL", "/bin/fish")]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--shell"));
    fs::remove_dir_all(dir).expect("remove dir");
}

#[test]
fn report_suggests_aliases_for_frequent_commands() {
    let dir = state_dir("report-aliases");
    let bin = dir.join("bin");
    fs::create_dir(&bin).expect("create bin");
    fs::write(bin.join("gs"), "").expect("write command");
    fs::write(dir.join("history"), "git status\n".repeat(20)).expect("write history");
    let history = dir.join("history");
    let history = history.to_str().expect("utf-8 path");
    let path = bin.to_str().expect("utf-8 path");
    let args = ["report", "--shell", "zsh", "--file", history];

    let output = tipun_with_env(&args, &[("PATH", path)]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("        alias gst='git status'\n"),
        "stdout: {stdout}"
    );
    assert!(
        stdout.contains(r#"tipun report --aliases "$(alias -L; alias -Ls)""#),
        "stdout: {stdout}"
    );

    let with_aliases = [&args[..], &["--aliases", "alias gst='git stash'"]].concat();
    let output = tipun_with_env(&with_aliases, &[("PATH", path)]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("        alias gsta='git status'\n"),
        "stdout: {stdout}"
    );
    assert!(!stdout.contains("--aliases"), "stdout: {stdout}");
    fs::remove_dir_all(dir).expect("remove dir");
}

#[test]
fn report_never_suggests_a_shell_builtin_name() {
    let dir = state_dir("report-builtins");
    let empty = dir.join("empty");
    fs::create_dir(&empty).expect("create empty dir");
    fs::write(dir.join("history"), "docker image rm stale\n".repeat(20)).expect("write history");
    let history = dir.join("history");
    let history = history.to_str().expect("utf-8 path");
    let path = empty.to_str().expect("utf-8 path");
    let output = tipun_with_env(
        &["report", "--shell", "bash", "--file", history],
        &[("PATH", path)],
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("        alias dirst='docker image rm stale'\n"),
        "stdout: {stdout}"
    );
    assert!(
        stdout.contains(r#"tipun report --aliases "$(alias)""#),
        "stdout: {stdout}"
    );
    fs::remove_dir_all(dir).expect("remove dir");
}

#[test]
fn report_suggests_functions_that_need_their_arguments() {
    let dir = state_dir("report-functions");
    let history: String = (0..10).map(|i| format!("mkdir 'd{i}'\nls\n")).collect();
    fs::write(dir.join("history"), history).expect("write history");
    let history = dir.join("history");
    let history = history.to_str().expect("utf-8 path");
    let output = tipun(&[
        "report",
        "--shell",
        "bash",
        "--file",
        history,
        "--aliases",
        "",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let definition = stdout
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("ml() {"))
        .unwrap_or_else(|| panic!("no function in {stdout}"));
    assert!(
        !stdout.contains("tipun report --aliases"),
        "stdout: {stdout}"
    );

    for shell in [["bash", "--norc"], ["zsh", "-f"]] {
        let work = dir.join(shell[0]);
        fs::create_dir(&work).expect("create work dir");
        let script = format!("{definition}\nml; echo \"rc=$?\"\nml 'new dir' > /dev/null\n");
        let output = std::process::Command::new(shell[0])
            .args([shell[1], "-c", &script])
            .current_dir(&work)
            .output()
            .expect("run shell");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "rc=1\n",
            "{shell:?}"
        );
        let created: Vec<_> = fs::read_dir(&work)
            .expect("read work dir")
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        assert_eq!(created, vec!["new dir"], "{shell:?}");
    }
    fs::remove_dir_all(dir).expect("remove dir");
}

#[test]
fn report_finds_typos_in_the_wrong_keyboard_layout() {
    let dir = state_dir("report-slips");
    fs::write(dir.join("history"), "св ..\ncd ..\nсв ..\ncd ..\n").expect("write history");
    let history = dir.join("history");
    let history = history.to_str().expect("utf-8 path");
    let output = tipun(&["report", "--shell", "zsh", "--file", history]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("     2  св -> cd\n        alias св=cd\n"),
        "stdout: {stdout}"
    );
    assert!(
        stdout.contains("        setopt correct\n"),
        "stdout: {stdout}"
    );
    fs::remove_dir_all(dir).expect("remove dir");
}

#[test]
fn report_skips_git_aliases_that_look_like_typos() {
    let dir = state_dir("report-git-aliases");
    fs::write(dir.join("history"), "git lg -1\ngit log -1\n".repeat(2)).expect("write history");
    fs::write(dir.join("with"), "[alias]\n\tlg = log\n").expect("write git config");
    fs::write(dir.join("without"), "").expect("write git config");
    let exec_path = dir.join("exec");
    fs::create_dir(&exec_path).expect("create exec path");
    fs::write(exec_path.join("git-lg"), "#!/bin/sh\n").expect("write git-lg");
    fs::set_permissions(exec_path.join("git-lg"), fs::Permissions::from_mode(0o755))
        .expect("make git-lg executable");
    let exec_path = exec_path.to_str().expect("utf-8 path");
    let history = dir.join("history");
    let history = history.to_str().expect("utf-8 path");
    let typo = "     2  git lg -> git log\n";
    let cases = [
        ("with", "", None, false),
        ("without", "", None, true),
        ("without", "alias -g lg=log", None, false),
        ("without", "alias git=echo", None, false),
        ("without", "", Some(exec_path), false),
    ];
    for (config, aliases, exec_path, reported) in cases {
        let config = dir.join(config);
        let mut command = Command::new(env!("CARGO_BIN_EXE_tipun"));
        command
            .args(["report", "--shell", "zsh", "--file", history])
            .arg(format!("--aliases={aliases}"))
            .current_dir(&dir)
            .env("PATH", "/usr/bin:/bin")
            .env("GIT_CONFIG_GLOBAL", &config)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CEILING_DIRECTORIES", &dir)
            .env_remove("GIT_DIR")
            .env_remove("GIT_EXEC_PATH");
        if let Some(exec_path) = exec_path {
            command.env("GIT_EXEC_PATH", exec_path);
        }
        let output = command.output().expect("failed to run tipun");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(stdout.contains(typo), reported, "stdout: {stdout}");
    }
    fs::remove_dir_all(dir).expect("remove dir");
}

#[test]
fn skipped_rules_give_no_tip() {
    let command = "cat app.log | grep ERROR";
    let cases: [(&str, &str); 4] = [
        ("", "grep ERROR app.log\n"),
        ("useless-cat", ""),
        (" egrep , useless-cat ", ""),
        ("egrep,nope", "grep ERROR app.log\n"),
    ];
    for (skip, stdout) in cases {
        let output = tipun_with_env(&["suggest", command], &[("TIPUN_SKIP", skip)]);
        assert_eq!(String::from_utf8_lossy(&output.stdout), stdout, "{skip:?}");
        let output = tipun_with_env(
            &["analyze", "--command", command, "--aliases="],
            &[("TIPUN_SKIP", skip)],
        );
        assert_eq!(output.stderr.is_empty(), stdout.is_empty(), "{skip:?}");
    }
    let dir = state_dir("report-skip");
    fs::write(dir.join("history"), format!("{command}\n")).expect("write history");
    let history = dir.join("history");
    let history = history.to_str().expect("utf-8 path");
    let output = tipun_with_env(
        &["report", "--shell", "bash", "--file", history],
        &[("TIPUN_SKIP", "useless-cat")],
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("No command here gets a tip."), "{stdout}");
    fs::remove_dir_all(dir).expect("remove dir");
    let output = tipun_with_env(&["rules"], &[("TIPUN_SKIP", "egrep")]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("\negrep (skipped by TIPUN_SKIP)\n"),
        "{stdout}"
    );
}

#[test]
fn rules_lists_every_rule_with_an_example() {
    let output = tipun(&["rules"]);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains(
            "useless-cat\n        cat file | grep x  ->  grep x file\n        \
             grep can read the file itself, no need for cat.\n"
        ),
        "stdout: {stdout}"
    );
    assert_eq!(stdout.lines().count(), 16 * 3, "stdout: {stdout}");
}

#[test]
fn report_fails_on_a_missing_file() {
    let output = tipun(&["report", "--shell", "zsh", "--file", "/nonexistent/history"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot read /nonexistent/history"));
}
