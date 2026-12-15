//! MAIR-1406: the staging promotion runs the ZAP and k6 gates one job per module. It lists the modules with
//! `scripts/test-modules.sh zap|k6` and runs `security_test.sh` / `performance_test.sh` with `TEST_MODULES=<module>`.
//! The template has one module, `bff`, whose pass is today's single run. These tests hold the listing to the modules
//! the scripts loop over (`scripts/module-selection.sh`, shared by all three) without docker.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use regex::Regex;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn bash(args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut command = Command::new("bash");
    command
        .args(args)
        .current_dir(ROOT)
        .env_remove("TEST_MODULES");
    for (key, value) in env {
        command.env(key, value);
    }
    command.output().expect("bash")
}

fn lines(output: &Output) -> Vec<String> {
    String::from_utf8(output.stdout.clone())
        .expect("utf-8 stdout")
        .lines()
        .map(str::to_owned)
        .collect()
}

/// Sources the helper like the test scripts do and prints the MODULES they would loop over.
fn select(kind: &str, modules: &str) -> Output {
    bash(
        &[
            "-c",
            r#"source ./scripts/module-selection.sh && select_test_modules && printf '%s\n' "$MODULES""#,
        ],
        &[("TEST_KIND", kind), ("TEST_MODULES", modules)],
    )
}

#[test]
fn mair_1406_test_modules_sh_prints_only_the_module_names_the_scripts_loop_over() {
    let name = Regex::new("^[a-z0-9][a-z0-9-]*$").unwrap();
    for kind in ["zap", "k6"] {
        let output = bash(
            &["scripts/test-modules.sh", kind],
            &[("TEST_MODULES", "ignored")],
        );
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let printed = lines(&output);
        assert!(
            !printed.is_empty(),
            "{kind}: the template always has a module to test"
        );
        assert!(
            printed
                .iter()
                .all(|line| name.is_match(line) && line != "all"),
            "{kind}: {printed:?}"
        );
        // The same list as a run with TEST_MODULES unset or `all`: every module, today's single pass.
        let every = select(kind, "");
        assert!(every.status.success());
        assert_eq!(printed.join(" "), lines(&every).join(" "), "{kind}");
        assert_eq!(lines(&select(kind, "all")), lines(&every), "{kind}");
        assert_eq!(printed, ["bff"], "{kind}");
    }
}

#[test]
fn mair_1406_test_modules_sh_refuses_an_unknown_test_kind() {
    let output = bash(&["scripts/test-modules.sh", "newman"], &[]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
}

#[test]
fn mair_1406_test_modules_with_one_module_runs_that_module_alone() {
    for kind in ["zap", "k6"] {
        let output = select(kind, "bff");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(lines(&output), ["bff"], "{kind}");
        assert_eq!(lines(&select(kind, " bff, ")), ["bff"], "{kind}");
    }
}

#[test]
fn mair_1406_test_modules_refuses_an_unknown_module_by_name() {
    let output = select("zap", "bff,agenda");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Unknown module 'agenda'"), "{stderr}");
}

#[test]
fn mair_1406_an_unbalanced_quote_is_an_unknown_module_not_every_module() {
    let output = select("zap", "agenda'");
    assert!(!output.status.success(), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Unknown module 'agenda''"), "{stderr}");
}

#[test]
fn mair_1406_the_scripts_and_the_listing_read_the_same_selection() {
    let read = |file: &str| fs::read_to_string(Path::new(ROOT).join(file)).expect(file);
    for (script, kind) in [("security_test.sh", "zap"), ("performance_test.sh", "k6")] {
        let text = read(script);
        assert!(
            text.contains("source ./scripts/module-selection.sh"),
            "{script}"
        );
        assert!(
            text.contains(&format!("TEST_KIND={kind} select_test_modules")),
            "{script}"
        );
        assert!(text.contains("for module in $MODULES; do"), "{script}");
        assert!(
            text.contains("down -v --remove-orphans"),
            "{script}: each pass starts on a fresh stack"
        );
        assert!(
            text.contains("Module $module: exit code"),
            "{script}: a failed pass names its module"
        );
    }
    assert!(read("scripts/test-modules.sh").contains("source ./scripts/module-selection.sh"));
}
