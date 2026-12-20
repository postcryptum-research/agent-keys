//! The owner app as the CLI knows it on Android: its package names and the
//! signing certificates pinned for it (docs/APP_ATTEST_ORG.md §8, questions
//! 3 and 7, decided by the owner on 2026-12-20). Self-contained, so that
//! `tests/owner_app.rs` reads the very lists a build uses.

/// A release build of the owner app: the Android release build type and the
/// iOS Release configuration.
pub const RELEASE_PACKAGE: &str = "io.postcryptum.agentkeys.owner";

/// A development build: Android debug, iOS Debug. It keeps the id of the
/// first builds because a phone binds each key it holds to the id of the app
/// that made it, and the development app holds the owner keys of the test
/// accounts.
pub const DEVELOPMENT_PACKAGE: &str = "dev.tpmsign.owner.spike";

/// The package names a build of this CLI accepts: a `distribution` build the
/// release app alone; a development build the development app as well.
pub const fn android_packages(distribution: bool) -> &'static [&'static str] {
    if distribution {
        &[RELEASE_PACKAGE]
    } else {
        &[DEVELOPMENT_PACKAGE, RELEASE_PACKAGE]
    }
}

/// SHA-256 digests of the signing certificates of distributed builds, per
/// channel (docs/MOBILE_OWNER_DESIGN.md §5.2, docs/MOBILE_DEV_MODE.md §2.2).
/// Empty until the owner makes the release key: a developer's own build is
/// accepted with `--android-app-digest`, naming their own certificate.
pub const PINNED_SIGNING_DIGESTS: &[[u8; 32]] = &[];

/// Whether one of `packages` is a development id, one that ends in `.spike`.
pub const fn names_a_spike(packages: &[&str]) -> bool {
    let mut i = 0;
    while i < packages.len() {
        let (name, suffix) = (packages[i].as_bytes(), b".spike");
        if name.len() >= suffix.len() {
            let mut j = 0;
            while j < suffix.len() && name[name.len().saturating_sub(suffix.len()).saturating_add(j)] == suffix[j] {
                j = j.saturating_add(1);
            }
            if j == suffix.len() {
                return true;
            }
        }
        i = i.saturating_add(1);
    }
    false
}
