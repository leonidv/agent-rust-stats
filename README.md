# agent-rust-stats

**English** | [Русский](./README.ru.md)

See how much of a Rust project is implementation code and how much is test code. Use `report` for all metrics, or `check` to list only the files and functions that exceed your project's thresholds.

## Installation

You'll need [Rust and Cargo](https://rustup.rs/). To install from Git, replace `REPOSITORY_URL` with the HTTPS clone URL of the **agent-rust-stats** repository:

```sh
cargo install --git REPOSITORY_URL --locked
```

If you've already downloaded the source, run `cargo install --path . --locked` from the tool's directory instead.

Run `agent-rust-stats --version` to verify the installation. If your shell can't find the command, make sure Cargo's binary directory (by default `~/.cargo/bin` on Linux and macOS) is on your `PATH`.

## Your first report

Open a terminal in **the Cargo project you want to analyze** and request a file summary. No configuration is needed:

```sh
agent-rust-stats report --entity file
```

Each row shows the file's `path`, its lines of non-test code (`non_test_loc`), and its lines of test code (`test_loc`). See the [metrics reference](./METRICS.md) for the other fields.

To **find embedded tests to move into separate files**, add this to `rust-stats.toml` in the root of your workspace or standalone project:

```toml
[embedded-tests]
max_embedded_test_loc = 0
```

Run `agent-rust-stats check --rule embedded-tests`. Files with the most embedded test code appear first. Test modules that already live in separate files aren't listed.

## Usage

```text
agent-rust-stats init [--force]
agent-rust-stats report [FILE_OR_DIRECTORY] [--entity file|function] [--config PATH]
agent-rust-stats check  [FILE_OR_DIRECTORY] [--rule RULE[,RULE…]] [--config PATH]
```

| Argument | Meaning |
|---|---|
| `FILE_OR_DIRECTORY` | One optional path. A `.rs` file selects just that file; a directory selects project sources in that directory and its subdirectories. Omit the path to analyze the entire current Cargo project or workspace. |
| `--entity` | `report` only. Use `file` for file summaries or `function` for functions and methods. Without this filter, the report includes both groups and all their metrics. |
| `--rule` | `check` only. Select one rule or a comma-separated list. By default, all configured rules apply. |
| `--config` | For `report` and `check`, use this TOML file instead of `rust-stats.toml` in the project root. Selecting a file or directory doesn't change the configuration or module context. `report` can run without the default file and does not require thresholds; an explicitly selected config file must exist. |

```sh
agent-rust-stats init # create rust-stats.toml and install the agent skill
agent-rust-stats report
agent-rust-stats report --entity file
agent-rust-stats report src/parser.rs --entity function
agent-rust-stats check
agent-rust-stats report src/parser/ --entity function     # functions in the module directory
agent-rust-stats check crates/core/ --rule embedded-tests # embedded tests in the crate directory
agent-rust-stats check src/parser.rs --rule large-file,long-function --config refactor.toml
```

`init` creates a starter `rust-stats.toml` and installs the embedded skill at `.agents/skills/agent-rust-stats/SKILL.md` in the current directory. By default it refuses to overwrite either file. Use `init --force` to replace existing files with the embedded versions, saving the previous versions as `rust-stats.toml.bak` and `SKILL.md.bak` next to the originals. Each new backup replaces the previous one. A sample configuration is available at [`examples/rust-stats.toml`](./examples/rust-stats.toml).

Selection is by filesystem path, not Rust module or Cargo package name. If `src/parser.rs` and `src/parser/` sit side by side, selecting the file excludes the directory and vice versa.

## Rules and thresholds

Rules are built in. The configuration sets their thresholds:

```toml
[embedded-tests]
max_embedded_test_loc = 80
max_embedded_test_percent = 50

[large-file]
max_file_length = 100

[long-function]
max_function_length = 60

[complex-function]
max_cyclomatic_complexity = 10
count_try_operator = false

[deep-nesting]
max_nesting_depth = 3

[many-parameters]
max_parameter_count = 7
```

- `embedded-tests` selects implementation files by the number of embedded test lines or by their percentage of the file's `code_loc`. Exceeding either configured threshold is enough; percentages are compared without rounding. Set only `max_embedded_test_loc = 0` to find all files with embedded tests. Neither a separate test module nor its `mod tests;` declaration is itself a finding. Each file appears once, even if it exceeds both thresholds, with the largest embedded test blocks first.
- `large-file` compares a file's `non_test_loc` with `max_file_length`. With a maximum of 100, a file with 100 non-test lines is not listed; one with 101 is.
- `long-function` compares `code_loc` with `max_function_length`.
- `complex-function` compares `cyclomatic_complexity` with `max_cyclomatic_complexity`.
- `deep-nesting` compares the observed `max_nesting_depth` with the configured `max_nesting_depth`.
- `many-parameters` compares `parameter_count` with `max_parameter_count`.

These four function rules apply only to `non_test` functions and methods. A value equal to its threshold passes.

Omitted thresholds are not checked. If none are configured for the check, `check` reports a configuration error rather than claiming that all files meet the rules. Unknown rule names and configuration keys are errors too.

`[complex-function].count_try_operator` defaults to `false`. Set it to `true` to add one point per counted `?` in both `report` and `check`. It is not a threshold and does not enable `complex-function` on its own. See [how function metrics are counted](./METRICS.md#complexity-nesting-and-parameters).

## Output and exit codes

The [output reference](./OUTPUT.md) describes the tables, field types, and empty results. Standard output contains only TOON data; diagnostics go to standard error. Each `check` finding identifies the rule, file, function or method if applicable, measured value, and threshold exceeded.

| `check` exit code | Meaning |
|---|---|
| `0` | Nothing exceeded the selected thresholds. |
| `1` | At least one threshold was exceeded. Read the report from standard output. |
| `2` | The check could not complete, for example because of a configuration error. |

## License

`agent-rust-stats` is licensed under the [GNU General Public License, version 3 only](./LICENSE) (`GPL-3.0-only`).
