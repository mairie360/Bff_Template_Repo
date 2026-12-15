//! `docker compose up -d` fails when a dependency of the test container is unhealthy: the container is then created but
//! never started, and `docker compose wait` reports 0 for it. A test script that ignores the status of `up` therefore
//! passes its gate without having run anything.
//!
//! A previous stack that cannot be removed must stop the run too: its rows would reach the new one.
//!
//! Each script runs here from a scratch directory with a fake `docker` in which one command fails, so no Docker daemon
//! is needed.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

fn write_executable(path: &Path, content: &str) {
    fs::write(path, content).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// Runs `script` with a fake `docker` whose `failing` command fails. Returns its success, the calls made to `docker`
/// and the whole context for assertion messages.
fn run_with_failing(script: &str, failing: &str) -> (bool, String, String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("gate-{failing}-{script}"));
    let _ = fs::remove_dir_all(&dir);
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(dir.join("scripts")).unwrap();
    for file in [script, "stack_secrets.sh", "scripts/module-selection.sh"] {
        fs::copy(root.join(file), dir.join(file)).unwrap();
    }
    // Stand-ins for the CICD checkout, so that no script clones it.
    for file in [
        "k6/coverage.js",
        "gdpr/marker/scan.mjs",
        "gdpr/marker/journey.mjs",
        "gdpr/marker/marker.mjs",
        "gdpr/simulation/simulate.mjs",
        "gdpr/simulation/sql.mjs",
        "gdpr/simulation/guard.mjs",
        "gdpr/simulation/personas.mjs",
        "gdpr/simulation/db.mjs",
        "gdpr/inventory.mjs",
        "gdpr/schema.sql",
        "gdpr/package.json",
        "gdpr/package-lock.json",
    ] {
        let path = dir.join("cicd-repo/tests").join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }
    write_executable(
        &bin.join("docker"),
        &format!(
            "#!/bin/sh\necho \"$*\" >> docker.calls\ncase \" $* \" in *\" {failing} \"*) exit 1 ;; esac\nexit 0\n"
        ),
    );
    // The GDPR simulation downloads its inventory.
    write_executable(&bin.join("curl"), "#!/bin/sh\nexit 0\n");

    let output = Command::new("bash")
        .arg(script)
        .current_dir(&dir)
        .env(
            "PATH",
            format!("{}:{}", bin.display(), std::env::var("PATH").unwrap()),
        )
        .env("IMAGE_REF", "image-under-test")
        .env("GDPR_SIMULATION", "test-stack")
        .env("GITHUB_ACTIONS", "true")
        .env_remove("CICD_VERSION")
        .env_remove("JWT_PRIVATE_KEY")
        .env_remove("JWT_PUBLIC_KEY")
        .output()
        .unwrap();

    let calls = fs::read_to_string(dir.join("docker.calls")).unwrap_or_default();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let context = format!("{script}\ndocker calls:\n{calls}\nstdout:\n{stdout}\nstderr:\n{stderr}");
    let _ = fs::remove_dir_all(&dir);

    (output.status.success(), calls, context)
}

fn assert_fails_when_the_stack_does_not_start(script: &str) {
    let (success, calls, context) = run_with_failing(script, "up");

    assert!(
        calls.contains(" up -d"),
        "the stack was never started: {context}"
    );
    assert!(!success, "the gate passed: {context}");
    let after_up = calls.split_once(" up -d").unwrap().1;
    assert!(
        !after_up.contains(" wait "),
        "the gate went on to wait: {context}"
    );
    assert!(
        after_up.contains(" down "),
        "the stack was left behind: {context}"
    );
}

#[test]
fn mair_1409_the_integration_gate_fails_when_the_stack_does_not_start() {
    assert_fails_when_the_stack_does_not_start("integration_test.sh");
}

#[test]
fn mair_1409_the_security_gate_fails_when_the_stack_does_not_start() {
    assert_fails_when_the_stack_does_not_start("security_test.sh");
}

#[test]
fn mair_1409_the_performance_gate_fails_when_the_stack_does_not_start() {
    assert_fails_when_the_stack_does_not_start("performance_test.sh");
}

#[test]
fn mair_1409_the_gdpr_marker_test_fails_when_the_stack_does_not_start() {
    assert_fails_when_the_stack_does_not_start("gdpr_marker_test.sh");
}

#[test]
fn mair_1409_the_gdpr_simulation_fails_when_the_stack_does_not_start() {
    assert_fails_when_the_stack_does_not_start("gdpr_simulation_test.sh");
}

#[test]
fn mair_1409_no_script_starts_on_a_previous_stack_it_could_not_remove() {
    for script in [
        "integration_test.sh",
        "security_test.sh",
        "performance_test.sh",
        "gdpr_marker_test.sh",
        "gdpr_simulation_test.sh",
    ] {
        let (success, calls, context) = run_with_failing(script, "down");

        assert!(!success, "the gate passed: {context}");
        assert!(
            !calls.contains(" up -d"),
            "the stack was started: {context}"
        );
    }
}
