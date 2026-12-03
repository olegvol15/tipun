mod common;

use std::fs;

use common::{GIT_INIT, GIT_STATE, assert_same_git_state, fixtures, sh, suggest, worktree};

#[test]
fn bundled_git_commit_flags_commit_the_same() {
    let setup =
        "git init -q -b main && git add -A && git commit -q -m init && echo more >> app.log";
    let originals = [
        "git commit -a -m fix",
        "git commit -a -q -m 'fix bug'",
        "git commit -a -mfix",
    ];
    for (i, original) in originals.iter().enumerate() {
        let suggestion = suggest(original).expect("tipun must suggest a rewrite");
        let before = fixtures(&format!("bundle-git-original-{i}"));
        let after = fixtures(&format!("bundle-git-suggestion-{i}"));
        let state = "git log --format='%H %s' && git status --porcelain";
        for (dir, command) in [(&before, *original), (&after, suggestion.as_str())] {
            assert_eq!(sh(dir, setup).status.code(), Some(0), "setup");
            assert_eq!(
                sh(dir, command).status.code(),
                Some(0),
                "command: {command:?}"
            );
        }
        assert_eq!(
            sh(&after, state).stdout,
            sh(&before, state).stdout,
            "{original:?} vs {suggestion:?}"
        );
        fs::remove_dir_all(before).expect("remove fixture dir");
        fs::remove_dir_all(after).expect("remove fixture dir");
    }
}

#[test]
fn bundled_git_status_flags_print_the_same() {
    let changed = format!(
        "{GIT_INIT} && echo changed >> app.log && echo new > new.txt && git add new.txt \
         && echo untracked > other.txt"
    );
    let cases = [
        "git status -s -b",
        "git status -b -s",
        "git status -s -b -z",
        "git status -s -v",
        "git status -s -b src",
    ]
    .map(|original| (changed.as_str(), original));
    assert_same_git_state("bundle-git-status", &cases);
}

#[test]
fn git_switch_and_restore_match_checkout() {
    let remote = format!(
        "{GIT_INIT} && git remote add origin https://example.invalid/tipun.git \
         && git update-ref refs/remotes/origin/feature HEAD"
    );
    let changed = format!("{GIT_INIT} && echo changed >> app.log && echo x >> 'my file.txt'");
    let deleted = format!("{GIT_INIT} && rm app.log src/main.txt && echo new > new.txt");
    let staged = format!("{GIT_INIT} && echo a >> app.log && git add app.log && echo b >> app.log");
    let cases = [
        (GIT_INIT, "git checkout -b feature"),
        (GIT_INIT, "git checkout -B main"),
        (GIT_INIT, "git checkout -b feature main"),
        (remote.as_str(), "git checkout -b feature origin/feature"),
        (changed.as_str(), "git checkout -- app.log"),
        (changed.as_str(), "git checkout -- app.log 'my file.txt'"),
        (changed.as_str(), "git checkout -- ."),
        (changed.as_str(), "git checkout ."),
        (deleted.as_str(), "git checkout ."),
        (staged.as_str(), "git checkout ."),
    ];
    assert_same_git_state("git-checkout", &cases);
}

#[test]
fn git_restore_dot_fails_like_checkout_dot() {
    assert_eq!(suggest("git checkout .").as_deref(), Some("git restore ."));
    let untracked = "git init -q -b main";
    for setup in [untracked, "true"] {
        let mut results = Vec::new();
        for (i, command) in [
            "git checkout . && touch after",
            "git restore . && touch after",
        ]
        .iter()
        .enumerate()
        {
            let dir = fixtures(&format!("git-checkout-dot-{i}"));
            assert_eq!(sh(&dir, setup).status.code(), Some(0), "setup");
            let code = sh(&dir, command).status.code();
            results.push((code, dir.join("after").exists(), worktree(&dir)));
            fs::remove_dir_all(dir).expect("remove fixture dir");
        }
        assert_ne!(results[0].0, Some(0), "setup: {setup:?}");
        assert_eq!(results[1], results[0], "setup: {setup:?}");
    }
}

#[test]
fn checkout_dot_with_captured_stderr_is_not_rewritten() {
    let original = "git checkout . 2>&1";
    assert_eq!(suggest(original), None);
    let setup = format!("{GIT_INIT} && echo changed >> app.log");
    let mut outputs = Vec::new();
    for (i, command) in [original, "git restore . 2>&1"].iter().enumerate() {
        let dir = fixtures(&format!("git-checkout-stderr-{i}"));
        assert_eq!(sh(&dir, &setup).status.code(), Some(0), "setup");
        outputs.push(sh(&dir, &format!("export LC_ALL=C; {command}")).stdout);
        fs::remove_dir_all(dir).expect("remove fixture dir");
    }
    assert_eq!(
        outputs,
        [b"Updated 1 path from the index\n".to_vec(), Vec::new()]
    );
}

#[test]
fn git_stash_push_matches_stash_save() {
    let changed = format!("{GIT_INIT} && echo changed >> app.log");
    let cases = [
        (changed.as_str(), "git stash save"),
        (changed.as_str(), "git stash save wip"),
        (changed.as_str(), "git stash save 'fix the bug'"),
    ];
    assert_same_git_state("git-stash", &cases);
}

#[test]
fn git_stash_pop_matches_apply_and_drop() {
    let one = format!("{GIT_INIT} && echo changed >> app.log && git stash -q");
    let two = format!("{one} && echo other >> case.txt && git stash -q");
    let staged = format!("{GIT_INIT} && echo new > new.txt && git add new.txt && git stash -q");
    let cases = [
        (one.as_str(), "git stash apply && git stash drop"),
        (one.as_str(), "git stash apply -q && git stash drop -q"),
        (two.as_str(), "git stash apply 1 && git stash drop 1"),
        (
            two.as_str(),
            "git stash apply && git stash drop && git stash list",
        ),
        (staged.as_str(), "git stash apply && git stash drop"),
    ];
    assert_same_git_state("git-stash-pop", &cases);
}

#[test]
fn git_log_oneline_prints_the_same_history() {
    let history = format!(
        "{GIT_INIT} && git tag v1 && git switch -q -c side && echo s >> case.txt \
         && git commit -q -am side && git switch -q main && echo m >> app.log \
         && git commit -q -am main && git merge -q --no-edit side && git tag -a v2 -m v2"
    );
    let cases = [
        "git log --pretty=oneline --abbrev-commit",
        "git log --abbrev-commit --format=oneline",
        "git log --graph --pretty=oneline --all --abbrev-commit",
        "git log --pretty=oneline --abbrev-commit --decorate",
        "git log --pretty=oneline --abbrev-commit --decorate=full --abbrev=12",
        "git log --pretty=oneline --abbrev-commit --no-decorate --reverse",
        "git log --pretty=oneline --abbrev-commit --first-parent -2",
        "git log --pretty=oneline --abbrev-commit --merges",
        "git log --pretty=oneline --abbrev-commit --no-merges -n1 side",
        "git log --pretty=oneline --abbrev-commit v1..main -- case.txt",
        "git log --pretty=oneline --abbrev-commit > out",
    ]
    .map(|original| (history.as_str(), original));
    assert_same_git_state("git-log", &cases);
}

#[test]
fn git_log_options_after_a_path_are_not_moved_in_front_of_it() {
    let original = "git log --pretty=oneline app.log --abbrev-commit && touch after";
    assert_eq!(suggest(original), None);
    for (i, command) in [original, "git log --oneline app.log && touch after"]
        .iter()
        .enumerate()
    {
        let dir = fixtures(&format!("git-log-path-{i}"));
        assert_eq!(sh(&dir, GIT_INIT).status.code(), Some(0), "setup");
        let failed = sh(&dir, command).status.code() != Some(0);
        assert_eq!(failed, !dir.join("after").exists(), "command: {command:?}");
        assert_eq!(failed, i == 0, "command: {command:?}");
        fs::remove_dir_all(dir).expect("remove fixture dir");
    }
}

#[test]
fn merged_git_commands_change_the_repository_the_same() {
    let new_files = format!("{GIT_INIT} && echo one > new1 && echo two > 'new 2'");
    let branches = format!("{GIT_INIT} && git branch a && git branch b");
    let cases = [
        (new_files.as_str(), "git add new1 && git add 'new 2'"),
        (GIT_INIT, "git rm -q case.txt && git rm -q app.log"),
        (GIT_INIT, "git rm -r -q src && git rm -r -q numbers.txt"),
        (branches.as_str(), "git branch -d b && git branch -d a"),
    ];
    assert_same_git_state("merge-git", &cases);
}

#[test]
fn excluding_pathspecs_and_noisy_git_rm_are_not_merged() {
    let pairs = [
        (
            "git add new1 && git add new2 ':!new1'",
            "git add new1 new2 ':!new1'",
        ),
        (
            "git rm -q app.log && git rm -q case.txt ':!app.log'",
            "git rm -q app.log case.txt ':!app.log'",
        ),
        (
            "git rm case.txt && git rm app.log",
            "git rm case.txt app.log",
        ),
    ];
    let setup = format!("{GIT_INIT} && echo one > new1 && echo two > new2");
    let state = "git status --porcelain";
    for (i, (original, merged)) in pairs.iter().enumerate() {
        assert_eq!(suggest(original), None, "original: {original:?}");
        let (before, after) = (
            fixtures(&format!("merge-git-excluded-{i}")),
            fixtures(&format!("merge-git-merged-{i}")),
        );
        let mut results = Vec::new();
        for (dir, command) in [(&before, *original), (&after, *merged)] {
            assert_eq!(sh(dir, &setup).status.code(), Some(0), "setup");
            let output = sh(dir, command);
            assert_eq!(output.status.code(), Some(0), "command: {command:?}");
            results.push((output.stdout, sh(dir, state).stdout));
        }
        assert_ne!(results[0], results[1], "{original:?} vs {merged:?}");
        fs::remove_dir_all(before).expect("remove fixture dir");
        fs::remove_dir_all(after).expect("remove fixture dir");
    }
}

#[test]
fn git_switch_c_creates_and_switches_like_branch_and_checkout() {
    let detached = format!("{GIT_INIT} && git checkout -q --detach");
    let upstream = format!(
        "{GIT_INIT} && git remote add origin https://example.invalid/tipun.git \
         && git update-ref refs/remotes/origin/main HEAD && git branch -q -u origin/main"
    );
    let cases = [
        (GIT_INIT, "git branch feature && git checkout feature"),
        (GIT_INIT, "git branch fix/a && git switch fix/a"),
        (
            detached.as_str(),
            "git branch feature && git checkout feature",
        ),
        (
            upstream.as_str(),
            "git branch feature && git checkout feature",
        ),
    ];
    assert_same_git_state("branch-switch", &cases);
}

#[test]
fn git_switch_c_leaves_a_dirty_tree_the_same_but_does_not_list_it() {
    let (original, suggestion) = (
        "git branch feature && git checkout feature",
        "git switch -c feature",
    );
    assert_eq!(suggest(original).as_deref(), Some(suggestion));
    let setup = format!("{GIT_INIT} && echo more >> app.log");
    let (before, after) = (
        fixtures("branch-switch-dirty-original"),
        fixtures("branch-switch-dirty-suggestion"),
    );
    let mut outputs = Vec::new();
    for (dir, command) in [(&before, original), (&after, suggestion)] {
        assert_eq!(sh(dir, &setup).status.code(), Some(0), "setup");
        let output = sh(dir, command);
        assert_eq!(output.status.code(), Some(0), "command: {command:?}");
        outputs.push(output.stdout);
    }
    assert_eq!(outputs, [b"M\tapp.log\n".to_vec(), Vec::new()]);
    assert_eq!(sh(&after, GIT_STATE).stdout, sh(&before, GIT_STATE).stdout);
    assert_eq!(worktree(&after), worktree(&before));
    fs::remove_dir_all(before).expect("remove fixture dir");
    fs::remove_dir_all(after).expect("remove fixture dir");
}

#[test]
fn branches_from_a_tracked_start_point_are_not_switched() {
    let (original, switched) = (
        "git branch feature origin/feature && git checkout feature",
        "git switch -c feature origin/feature",
    );
    assert_eq!(suggest(original), None);
    let setup = format!(
        "{GIT_INIT} && git remote add origin https://example.invalid/tipun.git \
         && git update-ref refs/remotes/origin/feature HEAD"
    );
    let (before, after) = (
        fixtures("branch-switch-start-original"),
        fixtures("branch-switch-start-switched"),
    );
    let mut outputs = Vec::new();
    for (dir, command) in [(&before, original), (&after, switched)] {
        assert_eq!(sh(dir, &setup).status.code(), Some(0), "setup");
        let output = sh(dir, command);
        assert_eq!(output.status.code(), Some(0), "command: {command:?}");
        outputs.push(output.stdout);
    }
    assert_ne!(outputs[0], outputs[1]);
    fs::remove_dir_all(before).expect("remove fixture dir");
    fs::remove_dir_all(after).expect("remove fixture dir");
}

#[test]
fn git_switch_refuses_during_an_unfinished_merge() {
    let setup = format!(
        "{GIT_INIT} && git checkout -q -b other && echo b > new && git add new \
         && git commit -q -m b && git checkout -q main && git merge -q --no-commit --no-ff other"
    );
    let originals = [
        "git branch feature && git checkout feature",
        "git checkout -b feature",
    ];
    for chained in [
        "git branch feature && git checkout feature && touch marker",
        "git checkout -b feature && touch marker",
    ] {
        assert_eq!(suggest(chained), None, "{chained:?} would skip touch");
    }
    for (i, original) in originals.iter().enumerate() {
        let suggestion = suggest(original).expect("tipun must suggest a rewrite");
        let (before, after) = (
            fixtures(&format!("switch-merging-original-{i}")),
            fixtures(&format!("switch-merging-suggestion-{i}")),
        );
        let mut codes = Vec::new();
        for (dir, command) in [(&before, *original), (&after, suggestion.as_str())] {
            assert_eq!(sh(dir, &setup).status.code(), Some(0), "setup");
            codes.push(sh(dir, command).status.code());
        }
        assert_eq!(
            codes,
            [Some(0), Some(128)],
            "{original:?} vs {suggestion:?}"
        );
        fs::remove_dir_all(before).expect("remove fixture dir");
        fs::remove_dir_all(after).expect("remove fixture dir");
    }
}

#[test]
fn git_restore_staged_unstages_like_reset() {
    let staged =
        format!("{GIT_INIT} && echo more >> app.log && echo x >> 'my file.txt' && git add -A");
    let new_file = format!("{GIT_INIT} && echo n > new && git add new");
    let conflict = format!(
        "{GIT_INIT} && git checkout -q -b other && echo o > case.txt && git commit -q -am o \
         && git checkout -q main && echo m > case.txt && git commit -q -am m \
         && {{ git merge -q other > /dev/null 2>&1 || true; }}"
    );
    let cases = [
        (staged.as_str(), "git reset -q HEAD app.log"),
        (staged.as_str(), "git reset -q HEAD 'my file.txt'"),
        (staged.as_str(), "git reset -q HEAD ."),
        (new_file.as_str(), "git reset HEAD new"),
        (conflict.as_str(), "git reset -q HEAD case.txt"),
    ];
    assert_same_git_state("reset-restore", &cases);
}

#[test]
fn git_restore_staged_does_not_list_the_unstaged_changes() {
    let (original, suggestion) = ("git reset HEAD app.log", "git restore --staged app.log");
    assert_eq!(suggest(original).as_deref(), Some(suggestion));
    let setup = format!("{GIT_INIT} && echo more >> app.log && git add app.log");
    let (before, after) = (
        fixtures("reset-restore-listing-original"),
        fixtures("reset-restore-listing-suggestion"),
    );
    let mut outputs = Vec::new();
    for (dir, command) in [(&before, original), (&after, suggestion)] {
        assert_eq!(sh(dir, &setup).status.code(), Some(0), "setup");
        let output = sh(dir, command);
        assert_eq!(output.status.code(), Some(0), "command: {command:?}");
        outputs.push(output.stdout);
    }
    assert_eq!(
        outputs,
        [
            b"Unstaged changes after reset:\nM\tapp.log\n".to_vec(),
            Vec::new()
        ]
    );
    assert_eq!(sh(&after, GIT_STATE).stdout, sh(&before, GIT_STATE).stdout);
    assert_eq!(worktree(&after), worktree(&before));
    fs::remove_dir_all(before).expect("remove fixture dir");
    fs::remove_dir_all(after).expect("remove fixture dir");
}

#[test]
fn git_restore_staged_fails_on_unknown_paths_so_it_must_end_the_chain() {
    assert_eq!(suggest("git reset HEAD missing && touch marker"), None);
    let (original, suggestion) = ("git reset HEAD missing", "git restore --staged missing");
    assert_eq!(suggest(original).as_deref(), Some(suggestion));
    let (before, after) = (
        fixtures("reset-restore-unknown-original"),
        fixtures("reset-restore-unknown-suggestion"),
    );
    let mut codes = Vec::new();
    for (dir, command) in [(&before, original), (&after, suggestion)] {
        assert_eq!(sh(dir, GIT_INIT).status.code(), Some(0), "setup");
        codes.push(sh(dir, command).status.code());
    }
    assert_eq!(codes, [Some(0), Some(1)], "{original:?} vs {suggestion:?}");
    fs::remove_dir_all(before).expect("remove fixture dir");
    fs::remove_dir_all(after).expect("remove fixture dir");
}

#[test]
fn several_paths_and_captured_listings_are_not_unstaged_with_restore() {
    let pairs = [
        (
            "git reset HEAD app.log missing",
            "git restore --staged app.log missing",
        ),
        (
            "git reset HEAD app.log > report",
            "git restore --staged app.log > report",
        ),
        (
            "git reset HEAD app.log | tee report",
            "git restore --staged app.log | tee report",
        ),
    ];
    let setup = format!("{GIT_INIT} && echo more >> app.log && git add app.log");
    for (i, (original, restored)) in pairs.iter().enumerate() {
        assert_eq!(suggest(original), None, "original: {original:?}");
        let (before, after) = (
            fixtures(&format!("reset-restore-excluded-{i}")),
            fixtures(&format!("reset-restore-restored-{i}")),
        );
        let mut results = Vec::new();
        for (dir, command) in [(&before, *original), (&after, *restored)] {
            assert_eq!(sh(dir, &setup).status.code(), Some(0), "setup");
            let output = sh(dir, command);
            let report = fs::read(dir.join("report")).unwrap_or_default();
            results.push((output.stdout, report, sh(dir, GIT_STATE).stdout));
        }
        assert_ne!(results[0], results[1], "{original:?} vs {restored:?}");
        fs::remove_dir_all(before).expect("remove fixture dir");
        fs::remove_dir_all(after).expect("remove fixture dir");
    }
}

#[test]
fn git_restore_staged_runs_the_post_checkout_hook() {
    let (original, suggestion) = ("git reset -q HEAD app.log", "git restore --staged app.log");
    assert_eq!(suggest(original).as_deref(), Some(suggestion));
    let setup = format!(
        "{GIT_INIT} && echo more >> app.log && git add app.log \
         && printf '#!/bin/sh\\necho hook\\nexit 3\\n' > .git/hooks/post-checkout \
         && chmod +x .git/hooks/post-checkout"
    );
    let (before, after) = (
        fixtures("reset-restore-hook-original"),
        fixtures("reset-restore-hook-suggestion"),
    );
    let mut results = Vec::new();
    for (dir, command) in [(&before, original), (&after, suggestion)] {
        assert_eq!(sh(dir, &setup).status.code(), Some(0), "setup");
        let output = sh(dir, command);
        results.push((output.status.code(), output.stdout, output.stderr));
    }
    let hook = (Some(3), Vec::new(), b"hook\n".to_vec());
    assert_eq!(results, [(Some(0), Vec::new(), Vec::new()), hook]);
    assert_eq!(sh(&after, GIT_STATE).stdout, sh(&before, GIT_STATE).stdout);
    fs::remove_dir_all(before).expect("remove fixture dir");
    fs::remove_dir_all(after).expect("remove fixture dir");
}

#[test]
fn reset_with_a_separator_is_not_unstaged_with_restore_before_the_first_commit() {
    let (original, restored) = ("git reset HEAD -- app.log", "git restore --staged app.log");
    assert_eq!(suggest(original), None);
    let setup = "git init -q -b main && git add app.log";
    let (before, after) = (
        fixtures("reset-restore-unborn-original"),
        fixtures("reset-restore-unborn-restored"),
    );
    let mut results = Vec::new();
    for (dir, command) in [(&before, original), (&after, restored)] {
        assert_eq!(sh(dir, setup).status.code(), Some(0), "setup");
        let code = sh(dir, command).status.code();
        results.push((code, sh(dir, "git diff --cached --name-only").stdout));
    }
    assert_eq!(
        results,
        [(Some(0), Vec::new()), (Some(128), b"app.log\n".to_vec())]
    );
    fs::remove_dir_all(before).expect("remove fixture dir");
    fs::remove_dir_all(after).expect("remove fixture dir");
}

#[test]
fn git_stash_pop_fails_on_a_conflict_like_apply() {
    let setup = format!(
        "{GIT_INIT} && echo stashed >> app.log && git stash -q && echo local >> app.log && git commit -qam local"
    );
    let original = "git stash apply && git stash drop && echo after";
    let suggestion = suggest(original).expect("tipun must suggest a rewrite");
    let mut results = Vec::new();
    for (i, command) in [original, suggestion.as_str()].iter().enumerate() {
        let dir = fixtures(&format!("git-stash-pop-conflict-{i}"));
        assert_eq!(sh(&dir, &setup).status.code(), Some(0), "setup");
        let output = sh(&dir, &format!("export LC_ALL=C; {command}"));
        let state = String::from_utf8_lossy(&sh(&dir, GIT_STATE).stdout).into_owned();
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        results.push((output.status.code(), state, stdout));
        fs::remove_dir_all(dir).expect("remove fixture dir");
    }
    let [
        (original_code, original_state, original_out),
        (code, state, out),
    ] = &results[..]
    else {
        unreachable!("two runs");
    };
    assert_eq!((code, state), (original_code, original_state));
    assert_ne!(*original_code, Some(0));
    let kept = "The stash entry is kept in case you need it again.\n";
    assert_eq!(out.strip_suffix(kept), Some(original_out.as_str()));
}

#[test]
fn quiet_apply_with_a_noisy_drop_is_not_popped() {
    let original = "git stash apply -q && git stash drop";
    assert_eq!(suggest(original), None);
    let setup = format!("{GIT_INIT} && echo changed >> app.log && git stash -q");
    let mut outputs = Vec::new();
    for (i, command) in [original, "git stash pop -q"].iter().enumerate() {
        let dir = fixtures(&format!("git-stash-pop-quiet-{i}"));
        assert_eq!(sh(&dir, &setup).status.code(), Some(0), "setup");
        outputs.push(sh(&dir, command).stdout);
        fs::remove_dir_all(dir).expect("remove fixture dir");
    }
    assert_ne!(outputs[0], outputs[1]);
}
