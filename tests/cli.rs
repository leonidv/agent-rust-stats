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
fn init_creates_embedded_config_and_skill_without_overwriting() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();

    let output = invoke(root, &["init"], 0);
    assert!(output.contains("Created "));
    let config = fs::read_to_string(root.join("rust-stats.toml")).unwrap();
    assert!(config.contains("[embedded-tests]"));
    assert!(config.contains("[large-file]"));
    assert!(config.contains("[long-function]"));
    assert!(config.contains("[complex-function]"));
    assert!(config.contains("[deep-nesting]"));
    assert!(config.contains("[many-parameters]"));
    let skill = fs::read_to_string(root.join(".agents/skills/agent-rust-stats/SKILL.md")).unwrap();
    assert!(skill.contains("# Analyze Rust code with agent-rust-stats"));

    fs::write(root.join("rust-stats.toml"), "keep me").unwrap();
    let error = invoke(root, &["init"], 2);
    assert!(error.contains("refusing to overwrite"));
    assert_eq!(
        fs::read_to_string(root.join("rust-stats.toml")).unwrap(),
        "keep me"
    );
}

#[test]
fn init_force_replaces_both_files_and_keeps_only_the_latest_backups() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    let config = root.join("rust-stats.toml");
    let skill = root.join(".agents/skills/agent-rust-stats/SKILL.md");
    let config_backup = root.join("rust-stats.toml.bak");
    let skill_backup = root.join(".agents/skills/agent-rust-stats/SKILL.md.bak");

    invoke(root, &["init", "--force"], 0);
    assert!(!config_backup.exists());
    assert!(!skill_backup.exists());
    let config_template = fs::read(&config).unwrap();
    let skill_template = fs::read(&skill).unwrap();

    for (previous_config, previous_skill) in [
        ("custom config", "custom skill"),
        ("new config", "new skill"),
    ] {
        fs::write(&config, previous_config).unwrap();
        fs::write(&skill, previous_skill).unwrap();
        invoke(root, &["init", "--force"], 0);
        assert_eq!(fs::read(&config).unwrap(), config_template);
        assert_eq!(fs::read(&skill).unwrap(), skill_template);
        assert_eq!(fs::read_to_string(&config_backup).unwrap(), previous_config);
        assert_eq!(fs::read_to_string(&skill_backup).unwrap(), previous_skill);
    }

    fs::remove_file(&skill).unwrap();
    invoke(root, &["init", "--force"], 0);
    assert_eq!(fs::read(&skill).unwrap(), skill_template);
    assert_eq!(fs::read_to_string(&skill_backup).unwrap(), "new skill");
}

#[test]
fn init_force_does_not_replace_a_backup_directory() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    invoke(root, &["init"], 0);
    let config = root.join("rust-stats.toml");
    let skill = root.join(".agents/skills/agent-rust-stats/SKILL.md");
    fs::write(&config, "custom config").unwrap();
    fs::write(&skill, "custom skill").unwrap();
    let backup = skill.with_extension("md.bak");
    fs::create_dir(&backup).unwrap();

    assert!(invoke(root, &["init", "--force"], 2).contains("backup directory"));
    assert!(backup.is_dir());
    assert!(!root.join("rust-stats.toml.bak").exists());
    assert_eq!(fs::read_to_string(&config).unwrap(), "custom config");
    assert_eq!(fs::read_to_string(&skill).unwrap(), "custom skill");
}

#[test]
fn report_and_check_use_the_same_try_operator_option() {
    let fixture = fixture();
    let root = fixture.path();
    fs::write(
        root.join("src/math.rs"),
        "fn run(a: bool) -> Result<(), ()> { if a { read()?; } Ok(()) }\n",
    )
    .unwrap();
    let report = ["report", "src/math.rs", "--entity", "function"];
    let columns = "path: src/math.rs\nfunctions[1]{name,start_line,end_line,code_loc,role,has_docs,cyclomatic_complexity,max_nesting_depth,parameter_count}:\n";
    let expected = |complexity| format!("{columns}  run,1,1,1,non_test,false,{complexity},1,1\n");
    assert_eq!(invoke(root, &report, 0), expected(2));

    fs::write(
        root.join("rust-stats.toml"),
        "[complex-function]\nmax_cyclomatic_complexity = 2\ncount_try_operator = true\n[deep-nesting]\nmax_nesting_depth = 0\n[many-parameters]\nmax_parameter_count = 1\n",
    )
    .unwrap();
    assert_eq!(invoke(root, &report, 0), expected(3));
    assert_eq!(
        invoke(
            &root.join("src"),
            &["report", "math.rs", "--entity", "function"],
            0
        ),
        expected(3)
    );
    assert_eq!(
        invoke(root, &["check", "src/math.rs"], 1),
        concat!(
            "findings:\n  complex-function[1]{path,name,start_line,end_line,cyclomatic_complexity,max_cyclomatic_complexity}:\n    src/math.rs,run,1,1,3,2\n",
            "  deep-nesting[1]{path,name,start_line,end_line,max_nesting_depth,limit}:\n    src/math.rs,run,1,1,1,0\n",
            "  many-parameters[0]:\n",
        )
    );
    fs::write(
        root.join("other.toml"),
        "[complex-function]\nmax_cyclomatic_complexity = 2\n",
    )
    .unwrap();
    assert_eq!(
        invoke(
            root,
            &[
                "report",
                "src/math.rs",
                "--entity",
                "function",
                "--config",
                "other.toml"
            ],
            0
        ),
        expected(2)
    );
    assert_eq!(
        invoke(
            root,
            &[
                "check",
                "--config",
                "other.toml",
                "--rule",
                "complex-function"
            ],
            0
        ),
        "findings:\n  complex-function[0]:\n"
    );
    fs::write(
        root.join("other.toml"),
        "[complex-function]\ncount_try_operator = true\n",
    )
    .unwrap();
    assert_eq!(
        invoke(
            root,
            &[
                "report",
                "src/math.rs",
                "--entity",
                "function",
                "--config",
                "other.toml"
            ],
            0
        ),
        expected(3)
    );
    assert!(
        invoke(root, &["check", "--config", "other.toml"], 2).contains("no thresholds configured")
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
