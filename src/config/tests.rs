use super::*;

#[test]
fn parse_and_select_thresholds() {
    let config = "[long-function]\nmax_function_length = 7\n[embedded-tests]\nmax_embedded_test_percent = 50\nmax_embedded_test_loc = 0\n[large-file]\nmax_file_length = 100";
    let all = Rules::parse(config).unwrap().select(&[]).unwrap();
    assert_eq!(all.embedded.max_embedded_test_percent, Some(50.0));
    assert_eq!(all.embedded.max_embedded_test_loc, Some(0));
    assert_eq!(all.max_file_length, Some(100));
    assert_eq!(all.max_function_length, Some(7));

    let subset = all
        .select(&["long-function".into(), "large-file".into()])
        .unwrap();
    assert!(!subset.embedded.enabled());
    assert_eq!(subset.max_file_length, Some(100));
    assert_eq!(subset.max_function_length, Some(7));
    assert!(
        Rules::parse(config)
            .unwrap()
            .select(&["typo".into()])
            .is_err()
    );
    assert!(
        Rules::parse("[large-file]\nmax_file_length = 2")
            .unwrap()
            .select(&["embedded-tests".into()])
            .is_err()
    );
}

#[test]
fn selecting_rules_keeps_the_metric_option_but_requires_a_threshold() {
    let rules = Rules::parse(
        "[complex-function]\ncount_try_operator = true\n[deep-nesting]\nmax_nesting_depth = 0",
    )
    .unwrap();
    assert!(rules.select(&["complex-function".into()]).is_err());
    let rules = Rules::parse(include_str!("../../examples/rust-stats.toml")).unwrap();
    assert!(!rules.count_try_operator);
    assert_eq!(rules.max_cyclomatic_complexity, Some(10));
    assert_eq!(rules.max_nesting_depth, Some(3));
    assert_eq!(rules.max_parameter_count, Some(7));
    let selected = Rules::parse("[complex-function]\ncount_try_operator = true\nmax_cyclomatic_complexity = 10\n[deep-nesting]\nmax_nesting_depth = 0").unwrap().select(&["deep-nesting".into()]).unwrap();
    assert!(selected.count_try_operator);
    assert_eq!(selected.max_cyclomatic_complexity, None);
    assert_eq!(selected.max_nesting_depth, Some(0));
}

#[test]
fn rejects_malformed_tables_keys_and_thresholds() {
    for text in [
        "[broken",
        "[unknown]",
        "large-file = [3]",
        "large-file = []",
        "[large-file]\nmax_file_length = 1\nmax_file_length = 2",
        "[embedded-tests]\nmax_file_length = 2",
        "[large-file]\ntypo = 2",
        "[long-function]\nmax_function_length = '2'",
        "[large-file]\nmax_file_length = -1",
        "[embedded-tests]\nmax_embedded_test_loc = 0.5",
        "[embedded-tests]\nmax_embedded_test_percent = false",
        "[embedded-tests]\nmax_embedded_test_percent = nan",
        "[embedded-tests]\nmax_embedded_test_percent = inf",
        "[embedded-tests]\nmax_embedded_test_percent = -1",
        "[embedded-tests]\nmax_embedded_test_percent = 100.1",
        "[complex-function]\ncount_try_operator = 'true'",
        "[complex-function]\nmax_cyclomatic_complexity = -1",
        "[deep-nesting]\nlimit = 3",
        "[many-parameters]\nmax_parameter_count = 1.5",
    ] {
        assert!(Rules::parse(text).is_err(), "unexpectedly accepted: {text}");
    }
    for p in ["0", "0.01", "100"] {
        assert!(
            Rules::parse(&format!(
                "[embedded-tests]\nmax_embedded_test_percent = {p}"
            ))
            .is_ok()
        );
    }
}

#[test]
fn explicit_config_validation_does_not_require_enabled_rules() {
    let path = std::env::temp_dir().join(format!(
        "agent-rust-stats-config-test-{}.toml",
        std::process::id()
    ));
    fs::File::create_new(&path).unwrap();
    assert!(Rules::read(&path, false).is_ok());
    assert!(Rules::load(&path, &[]).is_err());
    fs::write(
        &path,
        "[large-file]\nmax_file_length = 0\n[long-function]\nwrong = 1",
    )
    .unwrap();
    assert!(Rules::read(&path, true).is_err());
    assert!(Rules::load(&path, &["large-file".into()]).is_err());
    fs::remove_file(&path).unwrap();
    assert!(Rules::read(&path, false).is_err());
    assert!(!Rules::read(&path, true).unwrap().count_try_operator);
}
