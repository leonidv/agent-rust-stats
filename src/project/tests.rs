use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Workspace(PathBuf);

impl Workspace {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let workspace = loop {
            let dir = std::env::temp_dir().join(format!(
                "rust-stats-project-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&dir) {
                Ok(()) => break Self(dir.canonicalize().unwrap()),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("cannot create fixture: {e}"),
            }
        };
        workspace.put(
            "Cargo.toml",
            "[workspace]\nmembers=['a','b']\nexclude=['a/vendor']\nresolver='2'\n",
        );
        workspace.put("a/Cargo.toml", "[package]\nname='a'\nversion='0.1.0'\nedition='2021'\n[[test]]\nname='integration'\npath='qa/suite.rs'\n");
        workspace.put(
            "b/Cargo.toml",
            "[package]\nname='b'\nversion='0.1.0'\nedition='2021'\n",
        );
        workspace.put("a/src/lib.rs", "mod engine; mod shared;");
        workspace.put("a/src/engine.rs", "#[cfg(test)] mod nested { mod r#type; } #[cfg(test)] #[path=\"alt\"] mod renamed { #[path=\"elsewhere.rs\"] mod x; }");
        workspace.put("a/src/engine/nested/type/mod.rs", "mod leaf;");
        workspace.put("a/src/engine/nested/type/leaf.rs", "");
        workspace.put("a/src/alt/elsewhere.rs", "mod nested;");
        workspace.put("a/src/alt/nested.rs", "");
        workspace.put(
            "a/qa/suite.rs",
            "mod helper; #[path=\"../src/shared.rs\"] mod also_shared;",
        );
        workspace.put("a/qa/helper.rs", "mod deeper;");
        workspace.put("a/qa/helper/deeper.rs", "");
        workspace.put("a/src/shared.rs", "");
        workspace.put("a/scratch/unlinked.rs", "");
        workspace.put("b/src/main.rs", "");
        workspace
    }

    fn put(&self, path: &str, source: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        if is_rs(&path) {
            fs::write(path, format!("{source}\nfn probe() {{}}\n")).unwrap();
        } else {
            fs::write(path, source).unwrap();
        }
    }

    fn project(&self) -> Project {
        Project::discover_from(&self.0.join("a/src")).unwrap()
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn selected(project: &Project, scope: Option<&Path>) -> Result<Vec<(String, bool)>> {
    Ok(project
        .analyze(scope, false)?
        .into_iter()
        .map(|f| (f.path, f.non_test_loc == 0))
        .collect())
}

#[test]
fn cargo_targets_and_module_context_are_independent_of_selection() {
    let ws = Workspace::new();
    let project = ws.project();
    assert_eq!(project.root, ws.0);
    let all = selected(&project, None).unwrap();
    let expected = [
        ("a/qa/helper.rs", true),
        ("a/qa/helper/deeper.rs", true),
        ("a/qa/suite.rs", true),
        ("a/scratch/unlinked.rs", false),
        ("a/src/alt/elsewhere.rs", true),
        ("a/src/alt/nested.rs", true),
        ("a/src/engine.rs", false),
        ("a/src/engine/nested/type/leaf.rs", true),
        ("a/src/engine/nested/type/mod.rs", true),
        ("a/src/lib.rs", false),
        ("a/src/shared.rs", false),
        ("b/src/main.rs", false),
    ];
    assert_eq!(all, expected.map(|(p, t)| (p.to_owned(), t)));
    for (file, test) in &all {
        assert_eq!(
            selected(&project, Some(&ws.0.join(file))).unwrap(),
            [(file.clone(), *test)]
        );
    }
    assert_eq!(
        selected(&project, Some(&ws.0.join("a/src/engine"))).unwrap(),
        all[7..9]
    );
}

#[test]
fn rejects_artifacts_nonmembers_and_non_source_files_even_when_named_explicitly() {
    let ws = Workspace::new();
    ws.put(
        "a/vendor/Cargo.toml",
        "[package]\nname='vendor'\nversion='0.1.0'\n",
    );

    let excluded = [
        "a/vendor/src/lib.rs",
        "a/output/debug/generated.rs",
        "a/target/debug/generated.rs",
        "a/.git/cached.rs",
        "stray.rs",
    ];
    for name in excluded {
        ws.put(name, "not a Rust item!");
    }
    ws.put("a/src/lib.rs", "#[path=\"../vendor/src/lib.rs\"] mod vendored; #[path=\"../output/debug/generated.rs\"] mod generated;");
    let mut project = ws.project();
    // Use a fixture-local artifact directory regardless of CARGO_TARGET_DIR.
    project.target_dir = ws.0.join("a/output");
    let all = selected(&project, None).unwrap();
    for name in excluded.into_iter().chain(["a/Cargo.toml"]) {
        assert!(!all.iter().any(|(p, _)| p == name));
        assert!(
            selected(&project, Some(&ws.0.join(name))).is_err(),
            "{name}"
        );
    }
    assert!(
        selected(&project, Some(&ws.0.join("a/vendor")))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn scoped_analysis_skips_unrelated_loose_files_and_module_free_leaves() {
    let ws = Workspace::new();
    ws.put("b/src/main.rs", "fn unfinished(");
    ws.put("a/scratch/wip.rs", "fn unfinished(");
    let project = ws.project();
    assert_eq!(
        selected(&project, Some(&ws.0.join("a/scratch/unlinked.rs")))
            .unwrap()
            .len(),
        1
    );
    assert!(
        selected(&project, Some(&ws.0.join("a/scratch")))
            .unwrap_err()
            .to_string()
            .contains("wip.rs")
    );
}
