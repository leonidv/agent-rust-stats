use std::{borrow::Cow, cmp::Reverse, fmt::Write};

use crate::{config::Rules, metrics::FileMetrics};

fn string(value: &str) -> Cow<'_, str> {
    let quote = value.is_empty()
        || value.trim() != value
        || matches!(value, "true" | "false" | "null")
        || value.starts_with('-')
        || value.parse::<f64>().is_ok()
        || value.contains([',', ':', '"', '\\', '[', ']', '{', '}'])
        || value.chars().any(char::is_control);
    if !quote {
        return Cow::Borrowed(value);
    }
    let mut escaped = String::from("\"");
    for c in value.chars() {
        match c {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            _ => escaped.push(c),
        }
    }
    escaped.push('"');
    Cow::Owned(escaped)
}

fn header(out: &mut String, name: &str, count: usize, columns: &str) {
    write!(out, "{name}[{count}]").unwrap();
    if count > 0 {
        write!(out, "{{{columns}}}").unwrap();
    }
    out.push_str(":\n");
}

pub fn report(files: &[FileMetrics], single: Option<&str>, entity: Option<&str>) -> String {
    let mut out = String::new();
    if entity != Some("function") {
        header(
            &mut out,
            "files",
            files.len(),
            "path,total_lines,code_loc,non_test_loc,test_loc,function_count,test_case_count",
        );
        for file in files {
            let cases = file
                .functions
                .iter()
                .filter(|f| f.role == "test_case")
                .count();
            writeln!(
                out,
                "  {},{},{},{},{},{},{}",
                string(&file.path),
                file.total_lines,
                file.code_loc,
                file.non_test_loc,
                file.test_loc,
                file.functions.len(),
                cases
            )
            .unwrap();
        }
    }
    if entity != Some("file") {
        let columns = if let Some(path) = single {
            writeln!(out, "path: {}", string(path)).unwrap();
            "name,start_line,end_line,code_loc,role,has_docs"
        } else {
            "path,name,start_line,end_line,code_loc,role,has_docs"
        };
        header(
            &mut out,
            "functions",
            files.iter().map(|file| file.functions.len()).sum(),
            columns,
        );
        for file in files {
            let path = single.is_none().then(|| string(&file.path));
            for f in &file.functions {
                out.push_str("  ");
                if let Some(path) = &path {
                    write!(out, "{path},").unwrap();
                }
                writeln!(
                    out,
                    "{},{},{},{},{},{}",
                    string(&f.name),
                    f.start_line,
                    f.end_line,
                    f.code_loc,
                    f.role,
                    f.has_docs
                )
                .unwrap();
            }
        }
    }
    out
}

fn embedded_percent(file: &FileMetrics) -> f64 {
    if file.code_loc == 0 {
        0.0
    } else {
        (100 * file.embedded_test_loc as u128) as f64 / file.code_loc as f64
    }
}

fn limit<T: ToString>(n: Option<T>) -> String {
    n.map_or_else(|| "null".into(), |n| n.to_string())
}

pub fn check(files: &[FileMetrics], rules: &Rules) -> (String, bool) {
    let mut out = String::from("findings:\n");
    let mut found = false;
    let embedded = &rules.embedded;
    if embedded.enabled() {
        let loc = embedded.max_embedded_test_loc;
        let percent = embedded.max_embedded_test_percent;
        let mut rows: Vec<_> = files
            .iter()
            .filter(|file| {
                loc.is_some_and(|max| file.embedded_test_loc > max)
                    || percent.is_some_and(|max| embedded_percent(file) > max)
            })
            .collect();
        rows.sort_unstable_by_key(|file| (Reverse(file.embedded_test_loc), &file.path));
        found |= !rows.is_empty();
        header(
            &mut out,
            "  embedded-tests",
            rows.len(),
            "path,embedded_test_loc,max_embedded_test_loc,embedded_test_percent,max_embedded_test_percent",
        );
        let (loc, percent) = (limit(loc), limit(percent));
        for file in rows {
            writeln!(
                out,
                "    {},{},{loc},{},{percent}",
                string(&file.path),
                file.embedded_test_loc,
                embedded_percent(file)
            )
            .unwrap();
        }
    }
    if let Some(max) = rules.max_file_length {
        let rows: Vec<_> = files.iter().filter(|f| f.non_test_loc > max).collect();
        found |= !rows.is_empty();
        header(
            &mut out,
            "  large-file",
            rows.len(),
            "path,non_test_loc,max_file_length",
        );
        for file in rows {
            writeln!(
                out,
                "    {},{},{max}",
                string(&file.path),
                file.non_test_loc
            )
            .unwrap();
        }
    }
    if let Some(max) = rules.max_function_length {
        let rows: Vec<_> = files
            .iter()
            .flat_map(|file| {
                file.functions
                    .iter()
                    .filter(|f| f.role == "non_test" && f.code_loc > max)
                    .map(move |f| (&file.path, f))
            })
            .collect();
        found |= !rows.is_empty();
        header(
            &mut out,
            "  long-function",
            rows.len(),
            "path,name,start_line,end_line,code_loc,max_function_length",
        );
        for (path, f) in rows {
            writeln!(
                out,
                "    {},{},{},{},{},{max}",
                string(path),
                string(&f.name),
                f.start_line,
                f.end_line,
                f.code_loc
            )
            .unwrap();
        }
    }
    (out, found)
}

#[cfg(test)]
mod tests;
