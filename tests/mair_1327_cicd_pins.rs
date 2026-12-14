//! A BFF created from the template inherits its workflows: every mairie360/CICD reference
//! (reusable workflow and `cicd_version` input, in every workflow) is the same commit SHA with its
//! release tag in a comment, so no workflow is left on an older release (`auto-approve.yml` and
//! `gdpr-pr.yml` stayed on v5.14.3 while `cicd.yml` moved to v5.16.1) and a moved tag cannot change
//! the code that runs with the repository's secrets. The local stack scripts clone mairie360/CICD
//! at the tag of that comment.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn workflows() -> Vec<(String, String)> {
    let dir = root().join(".github/workflows");
    let mut found: Vec<(String, String)> = fs::read_dir(&dir)
        .unwrap_or_else(|err| panic!("{}: {err}", dir.display()))
        .map(|entry| entry.expect("workflow entry").path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext == "yml" || ext == "yaml")
        })
        .map(|path| {
            let name = path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let text = fs::read_to_string(&path).unwrap_or_else(|err| panic!("{name}: {err}"));
            (name, text)
        })
        .collect();
    found.sort();
    found
}

fn is_sha(value: &str) -> bool {
    value.len() == 40
        && value
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

/// The `vX.Y.Z` of a `# vX.Y.Z` comment, if the comment is exactly that.
fn release_of(comment: &str) -> Option<String> {
    let version = comment.trim().strip_prefix("# v")?;
    let parts: Vec<&str> = version.split('.').collect();
    (parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit())))
    .then(|| format!("v{version}"))
}

/// Every pin of mairie360/CICD found in a workflow, as (value, comment) pairs.
fn cicd_pins(text: &str) -> Vec<(String, String)> {
    let split = |rest: &str| {
        let (value, comment) = rest.split_once(" #").unwrap_or((rest, ""));
        (
            value.trim().trim_matches('"').to_owned(),
            if comment.is_empty() {
                String::new()
            } else {
                format!("#{comment}")
            },
        )
    };
    let mut pins = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(rest) = line
            .strip_prefix("uses: mairie360/CICD/")
            .or_else(|| line.strip_prefix("- uses: mairie360/CICD/"))
        {
            pins.push(split(rest.split_once('@').map_or("", |(_, r)| r)));
        } else if let Some(rest) = line.strip_prefix("cicd_version:") {
            pins.push(split(rest));
        }
    }
    pins
}

/// The single (SHA, release) every workflow pins mairie360/CICD to.
fn the_pin() -> (String, String) {
    let mut all = Vec::new();
    for (name, text) in workflows() {
        for (value, comment) in cicd_pins(&text) {
            assert!(
                is_sha(&value),
                "{name}: mairie360/CICD pinned to `{value}`, not a commit SHA"
            );
            let release = release_of(&comment).unwrap_or_else(|| {
                panic!("{name}: the SHA {value} has no `# vX.Y.Z` comment (got `{comment}`)")
            });
            all.push((name.clone(), value, release));
        }
    }
    let (_, sha, release) = all
        .first()
        .cloned()
        .expect("no workflow calls mairie360/CICD");
    for (name, value, tag) in &all {
        assert!(
            *value == sha && *tag == release,
            "{name}: mairie360/CICD pinned to {value} # {tag}, the other workflows to {sha} # {release}"
        );
    }
    (sha, release)
}

#[test]
fn mair_1327_every_workflow_pins_the_same_cicd_release_by_sha() {
    let (_, release) = the_pin();
    for name in ["auto-approve.yml", "gdpr-pr.yml", "cicd.yml"] {
        let text = fs::read_to_string(root().join(".github/workflows").join(name))
            .unwrap_or_else(|err| panic!("{name}: {err}"));
        assert_eq!(
            cicd_pins(&text).len(),
            2,
            "{name}: expected the `uses:` ref and the `cicd_version` input"
        );
    }
    assert_ne!(
        release, "v5.14.3",
        "the template is back on an older release"
    );
}

#[test]
fn mair_1327_pin_reader_refuses_tags_bare_shas_and_mixed_releases() {
    let sha = "8eb6151f5ac29bcd0c5ec058617e80e5a741ecd0";
    let pins = cicd_pins(&format!(
        "    uses: mairie360/CICD/.github/workflows/x.yml@v5.14.3\n      cicd_version: \"{sha}\"\n      cicd_version: \"{sha}\" # v5.16.1\n"
    ));
    assert_eq!(pins.len(), 3);
    assert!(!is_sha(&pins[0].0), "a tag is not a SHA");
    assert!(
        is_sha(&pins[1].0) && release_of(&pins[1].1).is_none(),
        "a bare SHA has no release"
    );
    assert_eq!(release_of(&pins[2].1).as_deref(), Some("v5.16.1"));
    assert_eq!(release_of("# v5.16.1, same release"), None);
}

/// The `sed` program a stack script runs on `cicd.yml` to find the release to clone.
fn script_sed_programs(script: &Path) -> Vec<String> {
    let text =
        fs::read_to_string(script).unwrap_or_else(|err| panic!("{}: {err}", script.display()));
    text.lines()
        .filter_map(|line| {
            let start = line.find("sed -n ")?;
            let rest = &line[start..];
            let end = rest.find(" .github/workflows/cicd.yml")?;
            Some(rest[..end].to_owned())
        })
        .collect()
}

#[test]
fn mair_1327_stack_scripts_clone_the_release_of_the_sha_pin() {
    let (_, release) = the_pin();
    for script in [
        "security_test.sh",
        "performance_test.sh",
        "gdpr_marker_test.sh",
        "gdpr_simulation_test.sh",
    ] {
        let programs = script_sed_programs(&root().join(script));
        assert!(!programs.is_empty(), "{script}: no read of cicd_version");
        for program in programs {
            let out = Command::new("sh")
                .arg("-c")
                .arg(format!("{program} .github/workflows/cicd.yml | head -n 1"))
                .current_dir(root())
                .output()
                .expect("run sh");
            assert_eq!(
                String::from_utf8_lossy(&out.stdout).trim(),
                release,
                "{script}: `{program}` does not read the release of the pin"
            );
        }
    }
}
