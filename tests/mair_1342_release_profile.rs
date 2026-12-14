//! MAIR-1342: the release profile links with thin LTO, one codegen unit and no symbols, and keeps `panic = unwind`.

const MANIFEST: &str = include_str!("../Cargo.toml");

/// The `key = value` lines of `[profile.release]`, without comments, quoted keys or CRLF endings.
fn release_profile_of(manifest: &str) -> Vec<String> {
    manifest
        .lines()
        .map(|line| line.split('#').next().unwrap_or_default().trim())
        .skip_while(|line| *line != "[profile.release]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| format!("{} = {}", key.trim().trim_matches('"'), value.trim()))
        .collect()
}

fn release_profile() -> Vec<String> {
    let profile = release_profile_of(MANIFEST);
    assert!(
        !profile.is_empty(),
        "Cargo.toml has a [profile.release] section"
    );
    profile
}

#[test]
fn mair_1342_the_release_profile_enables_lto_one_codegen_unit_and_strip() {
    let profile = release_profile();
    for setting in [
        "opt-level = 3",
        "lto = \"thin\"",
        "codegen-units = 1",
        "strip = true",
    ] {
        assert!(
            profile.iter().any(|line| line == setting),
            "{setting} missing from {profile:?}"
        );
    }
}

#[test]
fn mair_1342_a_panicking_handler_does_not_abort_the_process() {
    assert!(
        !release_profile()
            .iter()
            .any(|line| line.starts_with("panic")),
        "actix answers 500 to a panicking handler only with panic = unwind"
    );
}

#[test]
fn mair_1342_the_profile_reader_accepts_comments_crlf_and_quoted_keys() {
    let manifest = "[profile.release]\r\nlto = \"thin\" # why\r\n\"panic\" = \"abort\"\r\n[other]\r\nstrip = true\r\n";
    assert_eq!(
        release_profile_of(manifest),
        ["lto = \"thin\"", "panic = \"abort\""]
    );
}
