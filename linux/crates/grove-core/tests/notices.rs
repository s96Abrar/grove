//! Every registry crate in linux/Cargo.lock must be listed in
//! Notices/LINUX-RUST-CRATES.md. Regenerate with `python3 linux/scripts/notices.py`.
use std::path::Path;

fn value(block: &str, key: &str) -> String {
    let prefix = format!("{key} = ");
    block
        .lines()
        .find_map(|line| line.strip_prefix(prefix.as_str()))
        .map(|value| value.trim_matches('"').to_string())
        .expect("key present")
}

#[test]
fn every_locked_registry_crate_is_in_the_notices() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let lock = std::fs::read_to_string(root.join("linux/Cargo.lock")).expect("Cargo.lock");
    let notices = std::fs::read_to_string(root.join("Notices/LINUX-RUST-CRATES.md")).expect("crate notices");
    let mut missing = Vec::new();
    for block in lock.split("[[package]]").skip(1).filter(|block| block.contains("source = \"registry+")) {
        let (name, version) = (value(block, "name"), value(block, "version"));
        if !notices.contains(&format!("| `{name}` | {version} |")) {
            missing.push(format!("{name} {version}"));
        }
    }
    assert!(missing.is_empty(), "stale notices, run python3 linux/scripts/notices.py: {missing:?}");
}
