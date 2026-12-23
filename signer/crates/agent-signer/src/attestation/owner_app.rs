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
/// In a development build a developer's own build is accepted with
/// `--android-app-digest`, naming their own certificate.
pub const PINNED_SIGNING_DIGESTS: &[[u8; 32]] = &[
    // The self-signed APK on the Releases page (docs/RELEASES.md): the
    // release key's certificate, owner-release.pem beside this file,
    // subject "CN=Agent Keys owner app", valid from 2026-12-20 to
    // 2056-12-12 (UTC). SHA-256 of its DER, held equal to the file by
    // tests/owner_app.rs, as `apksigner verify --print-certs` prints it and
    // `--android-app-digest` takes it:
    // 6a3d215ffd3873132ad8d50dae37fadd4476e2d93701a120d10083aa83b2b395
    [
        0x6a, 0x3d, 0x21, 0x5f, 0xfd, 0x38, 0x73, 0x13, 0x2a, 0xd8, 0xd5, 0x0d, 0xae, 0x37, 0xfa, 0xdd,
        0x44, 0x76, 0xe2, 0xd9, 0x37, 0x01, 0xa1, 0x20, 0xd1, 0x00, 0x83, 0xaa, 0x83, 0xb2, 0xb3, 0x95,
    ],
];

/// The signing certificates a build accepts: the pinned ones, and in a
/// development build those its user names (`--android-app-digest`). A
/// `distribution` build takes no override: the pin is what the attestation
/// proves, and a typed digest would accept a repackaged look-alike app.
pub fn accepted_digests(distribution: bool, named: &[[u8; 32]]) -> Vec<[u8; 32]> {
    let mut digests = PINNED_SIGNING_DIGESTS.to_vec();
    if !distribution {
        digests.extend_from_slice(named);
    }
    digests
}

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
