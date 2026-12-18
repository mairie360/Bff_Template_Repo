//! MAIR-1462: unset, `FEATURE_FLAGS` disables every feature; the local and test stacks enable them all.

/// The lines of one service of a compose file, `None` when the file has no such service.
fn service(compose: &str, name: &str) -> Option<String> {
    // The header may carry a trailing comment (`bff-template: #change bff name`).
    let header = format!("\n  {name}:");
    let rest = compose.match_indices(&header).find_map(|(at, _)| {
        let tail = &compose[at + header.len()..];
        let line = tail.lines().next().unwrap_or_default().trim();
        (line.is_empty() || line.starts_with('#'))
            .then(|| tail.split_once('\n').map_or("", |(_, r)| r))
    })?;
    Some(
        rest.lines()
            .take_while(|line| {
                line.is_empty() || line.starts_with("    ") || line.starts_with("  #")
            })
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

#[test]
fn mair_1462_every_stack_enables_every_feature_of_the_bff() {
    let mut files: Vec<_> = std::fs::read_dir(".")
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.starts_with("docker-compose") && name.ends_with(".yml"))
        .collect();
    files.sort();
    assert!(files.len() >= 6, "compose files: {files:?}");
    for file in files {
        let compose = std::fs::read_to_string(&file).unwrap();
        let bff = service(&compose, "bff-template")
            .unwrap_or_else(|| panic!("{file} has no bff-template service"));
        assert!(
            bff.lines()
                .any(|line| line.trim() == "FEATURE_FLAGS: \"*\""),
            "{file}: the bff-template service must set FEATURE_FLAGS: \"*\""
        );
    }
}
