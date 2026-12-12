// Which commit a build is of: the two readings that need no tool, shared by
// `build.rs` and by `tests/version.rs` (both `include!` this file).

/// A full commit id: 40 lowercase hex characters, and nothing else.
fn full_commit(s: &str) -> Option<&str> {
    let s = s.trim();
    (s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))).then_some(s)
}

/// The commit a published crate records about itself: `commit = "…"` in the
/// manifest's `[package.metadata.source]`, which `scripts/publish-crates.sh`
/// writes. The tree's own manifest has no such table.
fn commit_from_manifest(manifest: &str) -> Option<String> {
    let mut lines = manifest.lines().map(str::trim);
    lines.find(|l| *l == "[package.metadata.source]")?;
    lines
        .take_while(|l| !l.starts_with('['))
        .find_map(|l| l.strip_prefix("commit")?.trim_start().strip_prefix('=')?.trim().strip_prefix('"')?.strip_suffix('"'))
        .and_then(full_commit)
        .map(str::to_string)
}
