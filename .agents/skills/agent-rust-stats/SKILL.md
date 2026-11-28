---
name: agent-rust-stats
description: Use agent-rust-stats to obtain Rust code metrics for a project, files, or functions, or to check them against configured thresholds. Describes how to run the tool and how to identify its output structure.
---

# Analyze Rust code with agent-rust-stats

When a user asks to measure Rust code or check a project against thresholds, use `agent-rust-stats` rather than counting manually.

Run commands from the Cargo project or workspace to analyze. Do not run the tool in its own repository unless the user explicitly asks to analyze that repository.

## Commands

- `agent-rust-stats report` — metrics for the current Cargo project/workspace.
- `agent-rust-stats report --entity file` — file metrics only.
- `agent-rust-stats report --entity function` — function and method metrics only.
- `agent-rust-stats report PATH --entity function` — functions in a selected `.rs` file or directory.
- `agent-rust-stats check` — check all configured rules.
- `agent-rust-stats check PATH --rule RULE[,RULE…]` — check a selected path against specified rules.
- `--config PATH` — for `report` and `check`, use the specified TOML file instead of `rust-stats.toml` in the project root.

`report` can run when the default config is absent and does not require thresholds. An explicitly selected config file must exist. `[complex-function].count_try_operator` defaults to `false`. Setting it to `true` adds one point per counted `?` to cyclomatic complexity in `report` and `check`; it is not a threshold.

Available rules are `embedded-tests`, `large-file`, `long-function`, `complex-function`, `deep-nesting`, and `many-parameters`. `check` requires thresholds to be configured for the selected rules. If configuration is missing, report that the check could not complete; do not present it as a successful check. Do not invent thresholds or create configuration unless the user asks.

Path selection is filesystem-based: a `.rs` file selects that file, a directory selects sources in that directory and its subdirectories, and omitting the path selects the current Cargo project/workspace.

## Output format

Completed output is a single TOON document on `stdout`; diagnostics are written to `stderr`. Preserve the TOON structure when presenting or processing output. Do not parse rows by naively splitting on commas: quoted strings can contain commas or escaped quotes.

### `report`

A full report has `files` and `functions` collections, including a collection with zero records when it was requested but has no entries. `--entity file` returns only `files`; `--entity function` returns only function data. A missing collection was not requested.

The file collection has one row per source file, sorted by path:

```toon
files[COUNT]{path,total_lines,code_loc,non_test_loc,test_loc,function_count,test_case_count}:
```

Fields, in order:

- `path`: source path relative to the project root (string).
- `total_lines`: physical line count (integer).
- `code_loc`: physical lines containing code (integer).
- `non_test_loc`: lines of code not used only for tests (integer).
- `test_loc`: lines of code used only for tests (integer).
- `function_count`: functions and methods with bodies (integer).
- `test_case_count`: recognized test functions (integer).

The function collection has one row per function or method with a body, in source order within each file. For project or directory selection, rows include the `path` column:

```toon
functions[COUNT]{path,name,start_line,end_line,code_loc,role,has_docs,cyclomatic_complexity,max_nesting_depth,parameter_count}:
```

For a single-file selection, `path` is a top-level field, and the rows omit the path column:

```toon
path: src/example.rs
functions[COUNT]{name,start_line,end_line,code_loc,role,has_docs,cyclomatic_complexity,max_nesting_depth,parameter_count}:
```

Function fields are:

- `name`: function or method name, including context where applicable (string).
- `start_line`, `end_line`: 1-based inclusive source-line range (integers).
- `code_loc`: lines of code for the function (integer).
- `role`: `non_test`, `test_case`, or `test_support`.
- `has_docs`: whether the function or method has its own Rust documentation (`true` or `false`).
- `cyclomatic_complexity`: decision count plus one (integer).
- `max_nesting_depth`: deepest control-flow nesting, starting at zero (integer).
- `parameter_count`: explicit parameters, excluding the method receiver (integer).

A collection header such as `functions[0]:` denotes an empty requested collection. In a TOON table header, the number in brackets is the record count and the names in braces give column order. Strings, counts, line numbers, and booleans are represented as their corresponding TOON values; quoted strings may contain escaped characters.

### `check`

`check` returns a top-level `findings` object with one collection for each checked rule. The collection is present even when that rule has no findings. Each rule collection is named by its rule ID:

```toon
findings:
  embedded-tests[COUNT]{path,embedded_test_loc,max_embedded_test_loc,embedded_test_percent,max_embedded_test_percent}:
  large-file[COUNT]{path,non_test_loc,max_file_length}:
  long-function[COUNT]{path,name,start_line,end_line,code_loc,max_function_length}:
  complex-function[COUNT]{path,name,start_line,end_line,cyclomatic_complexity,max_cyclomatic_complexity}:
  deep-nesting[COUNT]{path,name,start_line,end_line,max_nesting_depth,limit}:
  many-parameters[COUNT]{path,name,start_line,end_line,parameter_count,max_parameter_count}:
```

Rule row fields:

- `embedded-tests`: `path`, `embedded_test_loc`, `max_embedded_test_loc`, `embedded_test_percent`, `max_embedded_test_percent`.
- `large-file`: `path`, `non_test_loc`, `max_file_length`.
- `long-function`: `path`, `name`, `start_line`, `end_line`, `code_loc`, `max_function_length`.
- `complex-function`: `path`, `name`, `start_line`, `end_line`, `cyclomatic_complexity`, `max_cyclomatic_complexity`.
- `deep-nesting`: `path`, `name`, `start_line`, `end_line`, observed `max_nesting_depth`, configured `limit` (the `max_nesting_depth` setting).
- `many-parameters`: `path`, `name`, `start_line`, `end_line`, `parameter_count`, `max_parameter_count`.

Function rules list only `non_test` functions and methods that strictly exceed the threshold.

Paths and names are strings; counts, percentages, and line numbers are numeric. An unset threshold is `null`. The embedded-test percentage is numeric and has no `%` suffix. A finding row identifies the rule through its enclosing collection; there are no separate error or warning fields. Each collection's header gives the record count and its column order, as in report tables.

### Exit codes

For `check`, interpret the process status only as completion status:

- `0`: the check completed and no selected threshold was exceeded.
- `1`: the check completed and at least one threshold was exceeded; its TOON findings are still a completed result.
- `2`: the check could not complete, for example because of a configuration error. Read diagnostics from `stderr`; do not treat missing findings as an empty result.

If the executable is unavailable, tell the user; do not claim the analysis ran.

## Evidence-based assessment

Use metrics and configured findings to identify areas worth examining and to support an assessment tailored to the user's question. Inspect relevant source code and tests before drawing conclusions about quality, redundancy, or maintainability, and ground recommendations in the observed behavior and context.

Treat line counts, test-to-logic ratios, and threshold findings as signals rather than verdicts. Explain what the measurements show, distinguish observations from inferences, and state relevant limitations or uncertainty. Preserve useful test coverage when suggesting ways to simplify or reorganize tests.
