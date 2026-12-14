//! `docker compose up -d` fails when a dependency of the test container is unhealthy: the container is then created but
//! never started, and `docker compose wait` reports 0 for it. A test script that ignores the status of `up` therefore
//! passes its gate without having run anything.
//!
//! Each script runs here from a scratch directory with a fake `docker` whose `up` fails and whose other commands
//! succeed, so no Docker daemon is needed.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

fn write_executable(path: &Path, content: &str) {
    fs::write(path, content).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn assert_fails_when_the_stack_does_not_start(script: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("gate-{}-{script}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    for file in [script, "stack_secrets.sh"] {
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
        "#!/bin/sh\necho \"$*\" >> docker.calls\ncase \" $* \" in *\" up \"*) exit 1 ;; esac\nexit 0\n",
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

    assert!(
        calls.contains(" up -d"),
        "the stack was never started: {context}"
    );
    assert!(!output.status.success(), "the gate passed: {context}");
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
