use super::*;

fn metrics(source: &str, external: bool) -> FileMetrics {
    measure(
        "src/example.rs".into(),
        source,
        &syn::parse_file(source).unwrap(),
        external,
    )
}

fn counts(m: &FileMetrics) -> (usize, usize, usize, usize) {
    (m.code_loc, m.non_test_loc, m.test_loc, m.embedded_test_loc)
}

#[test]
fn documented_example_and_external_module() {
    let source = "// arithmetic\npub fn twice(n: i32) -> i32 {\n    n * 2 // double\n}\n\n#[cfg(test)]\nmod tests {\n    use super::twice;\n\n    fn sample() -> i32 { 3 }\n\n    #[test]\n    fn doubles_sample() {\n        assert_eq!(twice(sample()), 6);\n    }\n}\n";
    let m = metrics(source, false);
    assert_eq!(m.path, "src/example.rs");
    assert_eq!(m.total_lines, 16);
    assert_eq!(counts(&m), (12, 3, 9, 9));
    let rows: Vec<_> = m
        .functions
        .iter()
        .map(|f| {
            (
                f.name.as_str(),
                f.start_line,
                f.end_line,
                f.code_loc,
                f.role,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("twice", 2, 4, 3, "non_test"),
            ("tests::sample", 10, 10, 1, "test_support"),
            ("tests::doubles_sample", 12, 15, 4, "test_case")
        ]
    );
    let m = metrics(
        "#[cfg(test)]\n#[path = \"test_impl.rs\"]\nmod tests;",
        false,
    );
    assert_eq!(counts(&m), (3, 0, 3, 0));
    let m = metrics(source, true);
    assert_eq!(counts(&m), (12, 0, 12, 0));
    assert_eq!(m.functions[0].role, "test_support");
}

#[test]
fn mixed_lines_use_token_boundaries_not_item_line_numbers() {
    let m = metrics(
        "fn été() {} /** docs\n * more\n */ #[test]\nfn prøve() {} fn prod() {}\n#[cfg(test)] mod other; #[test] fn second() {}",
        false,
    );
    assert_eq!(counts(&m), (4, 2, 2, 2));
    let f = &m.functions[1];
    assert_eq!(
        (f.start_line, f.end_line, f.code_loc, f.has_docs),
        (1, 4, 2, true)
    );
    assert_eq!(m.functions[2].code_loc, 1);
}

#[test]
fn lexes_comments_literals_and_explicit_docs_independently_of_the_ast() {
    let source = r####"//! module doc
/// function doc
/** block doc
 */
#[doc = r"explicit
attribute"]
fn documented() {
    /* outer /* nested */
       still comment */ let s = r###"/*
// not a comment

end"###; // comment
    let _ = (s, '/');
}
#[doc(hidden)]
fn hidden() {}"####;
    let m = metrics(source, false);
    assert_eq!(m.total_lines, 16);
    assert_eq!(counts(&m), (10, 10, 0, 0));
    let f = &m.functions[0];
    assert_eq!(
        (f.start_line, f.end_line, f.code_loc, f.has_docs),
        (2, 14, 8, true)
    );
    assert!(!m.functions[1].has_docs);
    let explicit = metrics(
        "#[doc = include_str!(\"docs.md\")]\nfn documented() {}",
        false,
    );
    assert!(explicit.functions[0].has_docs);
    assert_eq!(explicit.functions[0].code_loc, 2);
}

#[test]
fn methods_nested_items_and_opaque_macros() {
    let source = "mod m {\n//! module only\ntrait T { fn required(); fn defaulted() {} }\nstruct S;\nimpl S { /// method\nfn make() { fn local() {} let _ = || {}; } }\n#[cfg(test)] impl T for S { fn required() {} }\nextern \"C\" { fn foreign(); }\nmacro_rules! declare { () => { fn generated() {} } }\ndeclare!();\n}";
    let m = metrics(source, false);
    let names: Vec<_> = m
        .functions
        .iter()
        .map(|f| (f.name.as_str(), f.role, f.has_docs))
        .collect();
    assert_eq!(
        names,
        [
            ("m::T::defaulted", "non_test", false),
            ("m::S::make", "non_test", true),
            ("m::S::make::local", "non_test", false),
            ("m::<S as T>::required", "test_support", false)
        ]
    );
    assert_eq!(counts(&m), (10, 9, 1, 1));
    assert_eq!(m.functions[1].code_loc, 1);
}

#[test]
fn cfg_applies_to_nonfunction_items_and_restores_parent_context() {
    let source = "#[cfg(test)] use crate::a;\n#[cfg(test)] const N: usize = { fn local() {} 1 };\n#[cfg(test)] struct Helper;\ntrait T {\n#[cfg(test)] const C: ();\n#[cfg(test)] fn ignored();\n}\nimpl Helper {\n#[cfg(test)] type A = ();\nfn production() {\n#[cfg(test)] fn local() {}\n}\n}\nextern \"C\" {\n#[cfg(test)] static EXTERNAL: u8;\n}\n#[cfg(not(test))] fn regular() {}";
    let m = metrics(source, false);
    assert_eq!(counts(&m), (17, 9, 8, 8));
    let roles: Vec<_> = m.functions.iter().map(|f| f.role).collect();
    assert_eq!(
        roles,
        ["test_support", "non_test", "test_support", "non_test"]
    );
}

#[test]
fn recognizes_direct_test_gates_only() {
    for (gate, expected) in [
        ("cfg(test,)", true),
        ("cfg(feature = \"test\")", false),
        ("cfg(any(test, unix))", false),
        ("cfg_attr(test, inline)", false),
    ] {
        let file = syn::parse_file(&format!("#![{gate}]")).unwrap();
        assert_eq!(cfg_test(&file.attrs), expected, "{gate}");
    }
}

#[test]
fn file_gate_and_test_attributes() {
    let source = "#![cfg(test)]\n#[::tokio::test(flavor = \"current_thread\")]\n#[rstest]\nasync fn task() { fn helper() {} }\n#[my_crate::test] fn other() {}\nfn support() {}";
    let m = metrics(source, false);
    assert_eq!(counts(&m), (6, 0, 6, 6));
    let roles: Vec<_> = m.functions.iter().map(|f| f.role).collect();
    assert_eq!(
        roles,
        ["test_case", "test_support", "test_support", "test_support"]
    );
    for path in [
        "test",
        "::test",
        "actix_rt::test",
        "::actix_web::test",
        "async_std::test",
        "rstest::rstest",
    ] {
        let m = metrics(&format!("#[{path}] fn example() {{}}"), false);
        assert_eq!(
            (m.functions[0].role, m.test_loc),
            ("test_case", 1),
            "{path}"
        );
    }
    for path in ["rt::test", "unknown::tokio::test", "test::other", "ignore"] {
        let m = metrics(&format!("#[{path}] async fn example() {{}}"), false);
        assert_eq!((m.functions[0].role, m.test_loc), ("non_test", 0), "{path}");
    }
}

#[test]
fn physical_lines_and_parse_file_offsets() {
    for (source, lines, code) in [
        ("", 0, 0),
        ("\n\r\n", 2, 0),
        ("// fin", 1, 0),
        ("fn f() {}", 1, 1),
        ("fn f() {}\n", 1, 1),
    ] {
        let m = metrics(source, false);
        assert_eq!((m.total_lines, m.code_loc), (lines, code));
    }
    let m = metrics(
        "\u{feff}#!/usr/bin/env rust-script\r\n#[test]\r\nfn café() {} fn résumé() {}",
        false,
    );
    assert_eq!(counts(&m), (3, 2, 1, 1));
    assert_eq!((m.functions[0].start_line, m.functions[0].code_loc), (2, 2));
}
