use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

fn fixture() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname='sample'\nversion='0.1.0'\nedition='2021'\n",
    )
    .unwrap();
    fs::write(dir.path().join("src/lib.rs"), "mod math;\n").unwrap();
    fs::write(
        dir.path().join("src/math.rs"),
        "pub fn twice(n: i32) -> i32 { n * 2 }\n",
    )
    .unwrap();
    dir
}

fn invoke(cwd: &Path, args: &[&str], expected: i32) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_agent-rust-stats"))
        .current_dir(cwd)
        .args(args)
        .output()
        .unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(expected), "{args:?}: {stderr}");
    if expected == 2 {
        assert!(out.stdout.is_empty());
        assert!(!stderr.trim().is_empty());
        stderr
    } else {
        assert!(stderr.is_empty(), "{stderr}");
        String::from_utf8(out.stdout).unwrap()
    }
}

#[test]
fn moving_embedded_tests_preserves_non_test_loc_and_clears_the_finding() {
    let fixture = fixture();
    let root = fixture.path();
    let production = "pub fn twice(n: i32) -> i32 { n * 2 }\n";
    let cases = "#[tokio::test]\nasync fn doubles() { assert_eq!(super::twice(2), 4); }\n";
    fs::write(
        root.join("rust-stats.toml"),
        "[embedded-tests]\nmax_embedded_test_loc=0\n",
    )
    .unwrap();
    fs::write(
        root.join("src/math.rs"),
        format!("{production}#[cfg(test)]\nmod cases {{\n{cases}}}\n"),
    )
    .unwrap();
    assert!(
        invoke(root, &["report", "src/math.rs", "--entity", "file"], 0)
            .contains("src/math.rs,6,6,1,5,2,1\n")
    );
    assert!(
        invoke(root, &["check", "--rule", "embedded-tests"], 1).contains("    src/math.rs,5,0,")
    );

    fs::create_dir(root.join("src/math")).unwrap();
    fs::write(root.join("src/math/cases.rs"), cases).unwrap();
    fs::write(
        root.join("src/math.rs"),
        format!("{production}#[cfg(test)]\nmod cases;\n"),
    )
    .unwrap();
    let project = invoke(root, &["report", "--entity", "file"], 0);
    assert!(project.contains("src/math.rs,3,3,1,2,1,0\n"));
    for scope in [None, Some("src/math"), Some("src/math/cases.rs")] {
        let mut args = vec!["report", "--entity", "file"];
        args.extend(scope);
        assert!(invoke(root, &args, 0).contains("src/math/cases.rs,2,2,0,2,1,1\n"));
    }
    assert_eq!(
        invoke(&root.join("src"), &["check"], 0),
        "findings:\n  embedded-tests[0]:\n"
    );
}

#[test]
fn failures_are_not_empty_reports() {
    let fixture = fixture();
    let root = fixture.path();
    invoke(root, &["report"], 0);
    invoke(root, &["check"], 2);
    invoke(root, &["report", "Cargo.toml"], 2);
    invoke(root, &["check", "--entity", "file"], 2);
    fs::write(root.join("other.toml"), "[large-file]\nmax_file_length=1\n").unwrap();
    assert_eq!(
        invoke(root, &["check", "--config", "other.toml"], 0),
        "findings:\n  large-file[0]:\n"
    );
    invoke(
        root,
        &["check", "--config", "other.toml", "--rule", "typo"],
        2,
    );
    fs::write(root.join("src/math.rs"), "fn broken(\n").unwrap();
    assert!(invoke(root, &["report"], 2).contains("math.rs"));
}
