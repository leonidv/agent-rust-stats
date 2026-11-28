# Output format: TOON

**English** | [Русский](./OUTPUT.ru.md)

`report` returns metrics. `check` lists the files and functions that exceed your project's thresholds. Each completed report is a single TOON document written to `stdout`, with no terminal headings, Markdown fences, or diagnostics. [Usage and configuration](./README.md) · [How metrics are calculated](./METRICS.md).

## How to read a table

In `files[2]{path,...}:`, `files` is the collection name, `[2]` is the number of records, and the names in braces identify the columns in the order their values appear. Each row below the header is one record; the header itself doesn't count. An empty collection appears as `files[0]:` with no data rows. If a collection is missing, it wasn't requested. If it's present but empty, it was requested but has no records.

Paths and names are strings, counts and line numbers are integers, and `has_docs` is either `true` or `false`. Paths are relative to the project root, not the selected directory. Strings follow TOON quoting rules: for example, a path containing a comma appears as `"src/a,b.rs"`, and a double quote inside a quoted string is escaped as `\"`. Use a TOON decoder to process the output programmatically. Splitting rows on commas would misread paths like this one.

## `report`: files and functions

A full report for a project or directory contains two collections. In this example, one file contains a single function and the other contains only a constant:

```toon
files[2]{path,total_lines,code_loc,non_test_loc,test_loc,function_count,test_case_count}:
  src/math.rs,3,3,3,0,1,0
  src/units.rs,1,1,1,0,0,0
functions[1]{path,name,start_line,end_line,code_loc,role,has_docs,cyclomatic_complexity,max_nesting_depth,parameter_count}:
  src/math.rs,twice,1,3,3,non_test,false,1,0,1
```

- `files` has one row per file, sorted by path. After the path come the total number of physical lines, the number of lines of code, the breakdown of those lines into non-test and test code, the number of functions, and the number of test cases.
- `functions` has one row per function or method with a body, sorted by path and then by position in the file. `name` includes the function's context. `start_line` and `end_line` are 1-based and inclusive. `role` is one of `non_test`, `test_case`, or `test_support`. `has_docs` indicates whether the function or method has its own rustdoc documentation. The last three columns are the integer metrics `cyclomatic_complexity`, `max_nesting_depth`, and `parameter_count` for every role. See the [counting rules](./METRICS.md#complexity-nesting-and-parameters).
- With `--entity file`, the report contains only `files`; with `--entity function`, it contains only function data. A full report includes both collections, even if one is empty.

If you specify **a path to a single file**, the path for `functions` appears once in a top-level `path` field rather than in every row. The `files` table keeps the same format if requested. If you specify a directory, the functions table uses the `path` column even if the directory contains only one matching file.

```toon
path: src/math.rs
functions[1]{name,start_line,end_line,code_loc,role,has_docs,cyclomatic_complexity,max_nesting_depth,parameter_count}:
  twice,1,3,3,non_test,false,1,0,1
```

For example, `report src/parser.rs --entity function` can return:

```toon
path: src/parser.rs
functions[2]{name,start_line,end_line,code_loc,role,has_docs,cyclomatic_complexity,max_nesting_depth,parameter_count}:
  parse,4,38,31,non_test,true,12,4,7
  read_input,40,45,6,non_test,false,1,0,2
```

`count_try_operator` is a configuration option, not an output column. In both `report` and `check`, each counted `?` adds one to `cyclomatic_complexity` when the option is `true`, and adds nothing by default (`false`). Neither nesting depth nor parameter count changes.

Here's what you get if you request functions for a file that has none:

```toon
path: src/units.rs
functions[0]:
```

## `check`: which thresholds were exceeded?

The top-level `findings` field is an object with one collection per rule checked. Each collection is named after the rule's ID in the configuration, so you can see which rules ran even if they found nothing. Every row includes the path, even when checking a single file.

```toon
findings:
  embedded-tests[1]{path,embedded_test_loc,max_embedded_test_loc,embedded_test_percent,max_embedded_test_percent}:
    src/parser.rs,120,80,60,50
  large-file[1]{path,non_test_loc,max_file_length}:
    src/lexer.rs,135,100
  long-function[1]{path,name,start_line,end_line,code_loc,max_function_length}:
    src/lexer.rs,"Lexer::scan",14,90,70,60
```

- **`embedded-tests`**: One row per file. In the example, embedded tests account for 120 lines (maximum 80) and 60 percent of the file's code (maximum 50). The percentage is a number from 0 to 100 with no `%` sign. Both measured values appear even if only one threshold is configured. An unset threshold appears as `null`, not `0`, in its column. Rows are sorted by `embedded_test_loc` in descending order, with ties broken by path.
- **`large-file`**: One row per file, sorted by path. The example file has 135 lines of non-test code, above the maximum of 100.
- **`long-function`**: One row per function, sorted by path and then by position in the file. In the example, `Lexer::scan` has 70 lines of code, above the maximum of 60. The line range `14–90` tells you where to find the function; it isn't a substitute for `code_loc`.

For the `src/parser.rs` example above, `check src/parser.rs --rule complex-function,deep-nesting,many-parameters` with limits of 10, 3, and 7 reports:

```toon
findings:
  complex-function[1]{path,name,start_line,end_line,cyclomatic_complexity,max_cyclomatic_complexity}:
    src/parser.rs,parse,4,38,12,10
  deep-nesting[1]{path,name,start_line,end_line,max_nesting_depth,limit}:
    src/parser.rs,parse,4,38,4,3
  many-parameters[0]:
```

- **`complex-function`**: The last two columns are the observed `cyclomatic_complexity` (12) and the configured `max_cyclomatic_complexity` (10).
- **`deep-nesting`**: The `max_nesting_depth` column is the observed depth (4); `limit` is the configured `max_nesting_depth` (3).
- **`many-parameters`**: A nonempty collection uses `{path,name,start_line,end_line,parameter_count,max_parameter_count}`. Here `parse` has exactly seven parameters, so the collection is present but empty.

Function rules list only `non_test` functions and methods that strictly exceed their limits. A file can appear under more than one rule. A finding means only that a threshold was exceeded; there are no error or warning fields.

If `embedded-tests` was the only rule checked and no file exceeded a threshold, the result looks like this:

```toon
findings:
  embedded-tests[0]:
```

When processing `check` output, read the report for both exit code `0` (no findings) and exit code `1` (one or more findings). Exit code `2` means the check didn't finish. Read the diagnostics from `stderr` rather than treating missing data as an empty result.
