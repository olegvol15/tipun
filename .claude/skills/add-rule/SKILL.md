---
name: add-rule
description: Add a new command-rewrite rule to tipun safely, with its precondition checklist, unit tests and differential tests. Use when the user wants tipun to suggest a new transformation, such as "add a rule for X | Y".
---

# Add rule

A rule turns a parsed `Pipeline` into a better `Pipeline`, or returns `None`. In an `&&` chain,
`rules::rewrite` tries the rules on each pipeline up to the first shell-state builtin (`exec`,
`set`, `export`, ...) and rewrites only the first match; rules in `LAST_PIPELINE_RULES` only see
the last pipeline. A wrong suggestion destroys trust, so every rule must prove its preconditions.
Read the "Rule safety" section of `CLAUDE.md` first.

If `src/rules/` does not exist yet, stop and tell the user the parser and rules milestones come
first.

## 1. Decide whether the rule is safe

Before writing code, write down for the user:
- The original form and the suggested form, with two or three concrete examples.
- Every way the two could differ: stdin vs file input, filenames in output, multiple files, flags
  that change meaning, flags that take an argument, `-` and `--`, output padding, exit status,
  BSD vs GNU behavior.
- The resulting precondition list. Anything not on the allow-list makes the rule return `None`.

If behavior cannot be preserved for the common case, recommend not adding the rule and stop. Do
not suggest third-party tools in v0.1.

## 2. Write the tests first

In the rule's `#[cfg(test)] mod tests`, add table-driven cases:
- positive: plain case, quoted file names, flags that are allowed, rest of the pipeline kept
- negative: one case per precondition, each showing that breaking it keeps tipun silent
- edge: `-`, `--`, file names starting with `-`, empty pattern, no spaces around `|`
- intentionally silent: look-alike commands where a rewrite would be wrong

Also check that the suggestion parses again and that the rule returns `None` on its own output.

## 3. Implement

- One file per rule, in the folder for its area: `src/rules/text/` (text filters such as cat,
  sort, grep), `src/rules/git/`, or `src/rules/` for rules that span areas. One plain function
  `fn check(pipeline: &Pipeline) -> Option<Rewrite>`. A rule that rewrites a single command uses
  `rewrite_each_stage` from `src/rules/mod.rs`; a rule that folds a stage into the one before it
  (`grep | head` -> `grep -m`) builds the new arguments and calls `absorb`, which moves the
  redirects and rejects unsafe ones. A rule that joins several pipelines of an `&&`
  chain is `fn check(chain: &Chain, usable: usize) -> Option<Suggestion>` in `CHAIN_RULES`: it may
  only rewrite the first `usable` pipelines (those before a shell-state builtin) but sees the
  whole chain. Test it with the `assert_chain_*` helpers.
- Unit tests use the helpers in `src/rules/testing.rs`: `assert_rewrites`, `assert_silent`,
  `assert_explains` and `assert_stable` take the rule and a table of cases.
- No precondition comment: each precondition is an early `return None` in the code, and each one
  has a silent test.
- Command knowledge (allowed flags) lives in the rule file. Reuse the shared argument helper if it
  exists; do not add a global capability table.
- Build the new pipeline from the original words' `raw` text so quoting is preserved; only
  inserted words (like `-c`) are new.
- Register the rule in the `RULES` list, ordered by priority, as
  `named("kebab-name", "example command", module::check)`. The name is stable (users skip rules
  by it), so pick it once; the example must get its suggestion from this rule. A rule whose suggestion can exit
  with a different status, even on an error path, goes in `LAST_PIPELINE_RULES`: in `a && b`, the
  status decides if `b` runs. Merging pipeline stages always can (`cat missing | sort` exits 0).
- Write a short, plain explanation string for the tip (no emoji).
- Add a row to the README table (`You type | tipun suggests | Rule`). `rules::tests` checks every
  row and example against the rules and fails if a registered rule has no row.

## 4. Differential test

Add the positive cases to the equivalence test file for the rule's area
(`tests/equivalence_text.rs`, `tests/equivalence_git.rs` or `tests/equivalence_files.rs`), using
the shared helpers in `tests/common/mod.rs` (`assert_same_output`, `assert_same_files`,
`assert_same_git_state`): run the original and the suggestion with `/bin/sh -c` on the fixtures
and compare stdout, files and exit status. Add at least one "proof of
exclusion" case showing an excluded variant really does produce different output.

## 5. Finish

Run the `check` skill. Report the rule's preconditions, the documented exceptions (if any) and
the test counts. Do not commit unless the user asks.
