//! MAIR-1333: the binary runs on mimalloc, not on musl's default allocator (the image is Alpine/musl).

const MAIN: &str = include_str!("../src/main.rs");
const MANIFEST: &str = include_str!("../Cargo.toml");

/// The source without its comments, so that a commented-out declaration does not count.
fn without_comments(source: &str) -> String {
    let mut code = String::new();
    let mut rest = source;
    while let Some((before, after)) = rest.split_once("/*") {
        code.push_str(before);
        rest = after.split_once("*/").map_or("", |(_, tail)| tail);
    }
    code.push_str(rest);
    code.lines()
        .map(|line| line.split("//").next().unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn mair_1333_the_binary_declares_mimalloc_as_its_global_allocator() {
    let main = without_comments(MAIN);
    let declaration = main
        .split("#[global_allocator]")
        .nth(1)
        .expect("src/main.rs declares a #[global_allocator]");
    assert!(
        declaration
            .trim_start()
            .starts_with("static GLOBAL: MiMalloc = MiMalloc;"),
        "{declaration}"
    );
    assert_eq!(main.matches("#[global_allocator]").count(), 1);
}

#[test]
fn mair_1333_a_commented_out_declaration_is_ignored() {
    let source = "/*\n#[global_allocator]\n*/\n// #[global_allocator]\nfn main() {}";
    assert!(!without_comments(source).contains("global_allocator"));
}

#[test]
fn mair_1333_mimalloc_is_a_runtime_dependency() {
    let dependencies = MANIFEST
        .split("[dependencies]")
        .nth(1)
        .and_then(|rest| rest.split("\n[").next())
        .expect("[dependencies] section");
    assert!(
        dependencies
            .lines()
            .any(|line| line.starts_with("mimalloc = ")),
        "{dependencies}"
    );
}

#[test]
fn mair_1333_the_image_stays_on_alpine_musl() {
    let dockerfile = include_str!("../Dockerfile");
    assert!(
        dockerfile
            .lines()
            .any(|line| line.starts_with("FROM rust:") && line.contains("-alpine")),
        "{dockerfile}"
    );
    assert!(dockerfile.contains("\nFROM alpine:"), "{dockerfile}");
}
