# Rust code metrics

**English** | [Русский](./METRICS.ru.md)

This reference explains what each report field means and how the tool calculates it. For commands and options, see the [user guide](./README.md).

## Counting rules

The tool does not expand macros. It counts the macro call in the source, but not the code the macro generates.

## Files

The report lists one entry per file, sorted by path relative to the project root.

| Field | Meaning |
|---|---|
| `path` | Path to the source file relative to the project root. |
| `total_lines` | All physical lines, including blank lines and comments. An empty file has 0 lines. A file containing just `x` has 1 line, whether or not `x` is followed by a final newline. |
| `code_loc` | Number of physical lines that contain code. Lines containing only whitespace or comments (including `///`, `//!`, and block comments) do not count. A line containing `}` or code before `//` counts. |
| `test_loc` | Lines of code used only for tests, including test attributes, imports, and helper code. |
| `non_test_loc` | All other lines of code. This is not a measure of business logic alone: it also includes regular imports, types, configuration, and so on. |
| `function_count` | Number of functions and methods with a body, regardless of role. Closures and declarations without a body do not count. |
| `test_case_count` | Number of those functions with a recognized test attribute, such as `#[test]`. A helper function is not a test case in its own right. |

Each line of code counts once: `code_loc = non_test_loc + test_loc`. If a physical line contains both test and non-test code, it counts toward `non_test_loc`.

## Functions and methods

The report lists one entry per function or method with a body, in source order. The `name` includes its context (for example, `Parser::parse` or `tests::fixture`). The `start_line` and `end_line` fields are 1-based and inclusive. The range covers the attributes, signature, and body through the closing brace. The same `code_loc` rules apply to functions as to files: blank lines inside a function increase its line range but not its lines of code.

The `has_docs` field tells you whether the function or method itself has Rust documentation (`///`, `/** … */`, or an explicit `#[doc = …]` attribute). Ordinary comments (`//` and `/* … */`) and documentation on the enclosing module do not count. For example, a function with `// TODO: check rounding` but no rustdoc has `has_docs` set to `false`. This field means the same thing for every role, including tests and fixtures.

| `role` | Meaning |
|---|---|
| `non_test` | An ordinary function or method. |
| `test_case` | A test case with a recognized test attribute, even outside a `tests` module. |
| `test_support` | A function in a test context without a test case attribute, such as a fixture constructor. |

A file's `code_loc` is not necessarily the sum of its functions' line counts: code can appear outside functions, and multiple functions can share one physical line.

### Complexity, nesting, and parameters

`report` includes these fields for functions and methods of every role. The corresponding `check` rules apply only to `non_test` functions and methods. The limits below are suggested starting points, not implicit thresholds. A value equal to the limit passes.

| Field | How to count it | Rule and suggested limit |
|---|---|---|
| `cyclomatic_complexity` | Start at 1. Add 1 for each `if` (including `if let` and `else if`), `while` (including `while let`), `for`, short-circuit AND or OR, and match guard. For each `match`, add the number of arms minus one, with a minimum contribution of zero. Plain `else` and unconditional `loop` add nothing. | `complex-function`: `max_cyclomatic_complexity = 10` |
| `max_nesting_depth` | Start at 0 in the function body. Each nested `if`, `match`, `for`, `while`, or `loop` adds one level. Count nesting in expressions as well as bodies, including control flow inside conditions. An `else if` or `else` stays at the level of its `if`; match arms and ordinary blocks add no extra level. Report the deepest level reached. | `deep-nesting`: `max_nesting_depth = 3` |
| `parameter_count` | Count each explicit parameter once, even if its pattern destructures a tuple. Exclude the method receiver, including a typed receiver such as `self: Box<Self>`. | `many-parameters`: `max_parameter_count = 7` |

Complexity and depth skip nested function and closure bodies. Macros are opaque to both metrics: neither the invocation's token contents nor its expansion are analyzed. The `[complex-function]` option `count_try_operator` defaults to `false`, so `?` adds nothing. With `true`, each counted `?` adds one. For example, `read()?; write()?; Ok(())` has complexity 1 or 3, respectively. The option affects both `report` and `check` but is not a threshold and does not enable the rule on its own.

## How the tool recognizes test cases

A function counts as a test case if it has one of these attributes:

- `#[test]` — a standard Rust test.
- `#[tokio::test]`, `#[async_std::test]` — a Tokio or async-std test.
- `#[actix_rt::test]`, `#[actix_web::test]` — an Actix test.
- `#[rstest::rstest]`, `#[rstest]` — an rstest test.

Attribute arguments and a leading `::` in the attribute path do not affect recognition. Declaring a function as `async fn` does not by itself make it a test:

```rust
#[tokio::test(flavor = "current_thread")]
async fn task_returns_value() {
    assert_eq!(tokio::spawn(async { 42 }).await.unwrap(), 42);
}
```

Even if this is the entire implementation file and there is no enclosing `#[cfg(test)]`, the result is `role = test_case`, `function_count = 1`, `test_case_count = 1`, `test_loc = 4`, and `non_test_loc = 0`.

`test_case_count` counts **functions in the source, not test runs**. A function with `#[rstest]` and several `#[case(...)]` attributes adds one to `test_case_count`. A function with both `#[rstest]` and `#[tokio::test]` also counts only once. A test case still counts if it has `#[ignore]`.

The tool uses the attribute name as written in the source. For example, it does not recognize `#[my_crate::test]` or `#[rt::test]` (when `tokio` has been renamed to `rt`) as test attributes. Without a recognized attribute, a function in a test module remains `test_support`; in an ordinary context, it remains `non_test`.

## Example: implementation and tests in one file

`src/math.rs` (the first line in the block is line 1):

```rust
// Arithmetic
pub fn twice(n: i32) -> i32 {
    n * 2 // double the input
}

#[cfg(test)]
mod tests {
    use super::twice;

    fn sample() -> i32 { 3 }

    #[test]
    fn doubles_sample() {
        assert_eq!(twice(sample()), 6);
    }
}
```

Line 1 is a comment; lines 5, 9, and 11 are blank. Of the 12 lines of code, lines 2–4 are implementation code and the other 9 are test code. The test module's count includes not only the function bodies but also `#[cfg(test)]`, the module declaration, the import, and the closing brace. Only one of the three functions is a test case.

File metrics:

```toon
files[1]{path,total_lines,code_loc,non_test_loc,test_loc,function_count,test_case_count}:
  src/math.rs,16,12,3,9,3,1
```

Function metrics:

```toon
path: src/math.rs
functions[3]{name,start_line,end_line,code_loc,role,has_docs,cyclomatic_complexity,max_nesting_depth,parameter_count}:
  twice,2,4,3,non_test,false,1,0,1
  "tests::sample",10,10,1,test_support,false,1,0,0
  "tests::doubles_sample",12,15,4,test_case,false,1,0,0
```

## What changes when you move the tests

Suppose you replace lines 6–16 of `src/math.rs` with just the declaration of an external module:

```rust
#[cfg(test)]
mod tests;
```

The metrics for `src/math.rs` are now `non_test_loc = 3`, `test_loc = 2`, `function_count = 1`, and `test_case_count = 0`. Those two lines are test code, but they are **not embedded test bodies**.

The report lists `src/math/tests.rs` separately. All of its `code_loc` counts toward `test_loc`, even if its helper functions have no attributes. The module declaration determines the context, not the file name. For conditional compilation, the tool recognizes a direct `#[cfg(test)]` attribute; it does not evaluate compound `cfg` conditions or `cfg_attr`. It counts files in an integration test target the same way. The ratio `test_loc / code_loc` shows how the source is split between test and non-test code, not how much code the tests cover.
