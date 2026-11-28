use super::*;

fn file(path: &str, code: usize, embedded: usize) -> FileMetrics {
    FileMetrics {
        path: path.into(),
        total_lines: code,
        code_loc: code,
        non_test_loc: code - embedded,
        test_loc: embedded,
        embedded_test_loc: embedded,
        functions: vec![],
    }
}

fn function(name: &str, role: &'static str) -> Function {
    Function {
        name: name.into(),
        start_line: 1,
        end_line: 3,
        code_loc: 2,
        role,
        has_docs: true,
        cyclomatic_complexity: 5,
        max_nesting_depth: 2,
        parameter_count: 4,
    }
}

#[test]
fn quotes_strings_without_changing_their_type_or_row_boundaries() {
    for s in [
        "", "true", "false", "null", "01", "1e3", "-list", "a,b", "a:b", "a[b]", "{x}", " a", "a ",
    ] {
        assert_eq!(string(s), format!("\"{s}\""));
    }
    assert_eq!(string("Δ path.rs"), "Δ path.rs");
    assert_eq!(string("a\\\"\r\n\tb"), r#""a\\\"\r\n\tb""#);
}

#[test]
fn report_scope_and_entity_control_shape_not_cardinality() {
    let path = "src/a,b.rs";
    let mut f = file(path, 3, 2);
    f.functions = vec![
        function("case", "test_case"),
        function("helper", "test_support"),
    ];
    let files = [f];
    let summary = "files[1]{path,total_lines,code_loc,non_test_loc,test_loc,function_count,test_case_count}:\n  \"src/a,b.rs\",3,3,1,2,2,1\n";
    let compact = concat!(
        "path: \"src/a,b.rs\"\n",
        "functions[2]{name,start_line,end_line,code_loc,role,has_docs,cyclomatic_complexity,max_nesting_depth,parameter_count}:\n",
        "  case,1,3,2,test_case,true,5,2,4\n  helper,1,3,2,test_support,true,5,2,4\n",
    );
    let expanded = concat!(
        "functions[2]{path,name,start_line,end_line,code_loc,role,has_docs,cyclomatic_complexity,max_nesting_depth,parameter_count}:\n",
        "  \"src/a,b.rs\",case,1,3,2,test_case,true,5,2,4\n  \"src/a,b.rs\",helper,1,3,2,test_support,true,5,2,4\n",
    );
    assert_eq!(
        report(&files, Some(path), None),
        format!("{summary}{compact}")
    );
    assert_eq!(report(&files, Some(path), Some("file")), summary);
    assert_eq!(report(&files, None, Some("function")), expanded);
    assert_eq!(report(&[], None, None), "files[0]:\nfunctions[0]:\n");
    assert_eq!(
        report(&[file(path, 1, 0)], Some(path), Some("function")),
        "path: \"src/a,b.rs\"\nfunctions[0]:\n"
    );
}

#[test]
fn check_orders_rows_and_compares_each_rules_own_metric() {
    let mut files = [file("a.rs", 3, 1), file("b.rs", 8, 1), file("c.rs", 10, 3)];
    files[1].functions = vec![
        function("test", "test_case"),
        function("fixture", "test_support"),
        Function {
            cyclomatic_complexity: 4,
            ..function("A::run", "non_test")
        },
        Function {
            start_line: 4,
            end_line: 4,
            code_loc: 1,
            max_nesting_depth: 1,
            ..function("later", "non_test")
        },
    ];
    files[2].functions = vec![Function {
        code_loc: 1,
        parameter_count: 3,
        ..function("next_file", "non_test")
    }];
    let mut rules = Rules {
        max_file_length: Some(2),
        max_function_length: Some(1),
        max_cyclomatic_complexity: Some(4),
        max_nesting_depth: Some(1),
        max_parameter_count: Some(3),
        ..Rules::default()
    };
    rules.embedded.max_embedded_test_loc = Some(0);
    rules.embedded.max_embedded_test_percent = Some(30.0);
    assert_eq!(check(&files, &rules), (concat!(
        "findings:\n  embedded-tests[3]{path,embedded_test_loc,max_embedded_test_loc,embedded_test_percent,max_embedded_test_percent}:\n",
        "    c.rs,3,0,30,30\n    a.rs,1,0,33.333333333333336,30\n    b.rs,1,0,12.5,30\n",
        "  large-file[2]{path,non_test_loc,max_file_length}:\n    b.rs,7,2\n    c.rs,7,2\n",
        "  long-function[1]{path,name,start_line,end_line,code_loc,max_function_length}:\n    b.rs,\"A::run\",1,3,2,1\n",
        "  complex-function[2]{path,name,start_line,end_line,cyclomatic_complexity,max_cyclomatic_complexity}:\n    b.rs,later,4,4,5,4\n    c.rs,next_file,1,3,5,4\n",
        "  deep-nesting[2]{path,name,start_line,end_line,max_nesting_depth,limit}:\n    b.rs,\"A::run\",1,3,2,1\n    c.rs,next_file,1,3,2,1\n",
        "  many-parameters[2]{path,name,start_line,end_line,parameter_count,max_parameter_count}:\n    b.rs,\"A::run\",1,3,4,3\n    b.rs,later,4,4,4,3\n",
    ).into(), true));
}

#[test]
fn check_keeps_enabled_function_rules_when_empty_and_omits_disabled_rules() {
    let mut f = file("f.rs", 3, 0);
    f.functions.push(function("run", "non_test"));
    let mut rules = Rules {
        max_function_length: Some(2),
        max_cyclomatic_complexity: Some(5),
        max_nesting_depth: Some(2),
        max_parameter_count: Some(4),
        ..Rules::default()
    };
    let files = [f];
    assert_eq!(
        check(&files, &rules),
        (
            "findings:\n  long-function[0]:\n  complex-function[0]:\n  deep-nesting[0]:\n  many-parameters[0]:\n".into(),
            false,
        )
    );
    rules = Rules {
        max_parameter_count: Some(0),
        ..Rules::default()
    };
    assert_eq!(
        check(&files, &rules),
        (
            "findings:\n  many-parameters[1]{path,name,start_line,end_line,parameter_count,max_parameter_count}:\n    f.rs,run,1,3,4,0\n".into(),
            true,
        )
    );
}

#[test]
fn percentages_are_not_rounded_for_selection_and_missing_limits_are_null() {
    let files = [file("empty.rs", 0, 0), file("f.rs", 3, 1)];
    let mut rules = Rules::default();
    rules.embedded.max_embedded_test_percent = Some(33.33333333333333);
    let (text, found) = check(&files, &rules);
    assert!(found);
    assert!(text.ends_with("    f.rs,1,null,33.333333333333336,33.33333333333333\n"));
    rules.embedded.max_embedded_test_percent = None;
    rules.embedded.max_embedded_test_loc = Some(0);
    assert!(
        check(&files, &rules)
            .0
            .ends_with("    f.rs,1,0,33.333333333333336,null\n")
    );
    rules.embedded.max_embedded_test_loc = Some(1);
    rules.embedded.max_embedded_test_percent = Some(50.0);
    assert_eq!(
        check(&files, &rules),
        ("findings:\n  embedded-tests[0]:\n".into(), false)
    );
}
