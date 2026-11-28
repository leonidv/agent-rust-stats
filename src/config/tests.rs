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
    assert!(Rules::validate_file(&path).is_ok());
    assert!(Rules::load(&path, &[]).is_err());
    fs::write(
        &path,
        "[large-file]\nmax_file_length = 0\n[long-function]\nwrong = 1",
    )
    .unwrap();
    assert!(Rules::validate_file(&path).is_err());
    assert!(Rules::load(&path, &["large-file".into()]).is_err());
    fs::remove_file(&path).unwrap();
    assert!(Rules::validate_file(&path).is_err());
}
