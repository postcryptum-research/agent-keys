//! The owner app as the CLI knows it (src/attestation/owner_app.rs): which
//! package names and signing certificates a development build and a
//! `distribution` build accept. The attestation check refuses a record whose
//! package or certificate is not in the build's lists (src/attestation.rs);
//! here, what the lists hold. Written with the values spelled out, so that a
//! change to a constant shows; the pinned digest is worked out from the
//! certificate in the tree.

#[path = "../src/attestation/owner_app.rs"]
mod owner_app;

use base64::Engine;
use owner_app::{accepted_digests, android_packages, names_a_spike, PINNED_SIGNING_DIGESTS};
use sha2::{Digest, Sha256};

/// A development build accepts the development app, whose id the keys of the
/// test accounts are bound to, and the release app beside it.
#[test]
fn a_development_build_accepts_the_development_app() {
    let development = android_packages(false);
    assert!(development.contains(&"dev.tpmsign.owner.spike"), "{development:?}");
    assert!(development.contains(&"io.postcryptum.agentkeys.owner"), "{development:?}");
    assert!(names_a_spike(development));
}

/// A distribution build accepts the release app alone: no `.spike` id.
#[test]
fn a_distribution_build_accepts_the_release_app_alone() {
    let distribution = android_packages(true);
    assert_eq!(distribution, ["io.postcryptum.agentkeys.owner"]);
    assert!(!distribution.contains(&"dev.tpmsign.owner.spike"));
    assert!(!names_a_spike(distribution));
}

/// The SHA-256 of the release key's certificate, taken from the certificate
/// itself (docs/RELEASES.md has the same in one line of `openssl`): the pin
/// is checked against the file, not against a second copy of the number.
fn release_certificate() -> [u8; 32] {
    let pem = include_str!("../src/attestation/owner-release.pem");
    let body: String = pem.lines().filter(|line| !line.starts_with("-----")).collect();
    let der = base64::engine::general_purpose::STANDARD.decode(body).unwrap();
    Sha256::digest(der).into()
}

/// A stand-in for a development build's certificate (a developer's debug key).
const DEVELOPMENT_CERTIFICATE: [u8; 32] = [0xc3; 32];

/// What a distribution build's own rules accept of an attested app: its
/// package in the build's list, its signing certificate among those the
/// build accepts (the two checks of src/attestation.rs), with `named` the
/// digests a user would type as `--android-app-digest`.
fn distribution_accepts(package: &str, certificate: [u8; 32], named: &[[u8; 32]]) -> bool {
    android_packages(true).contains(&package) && accepted_digests(true, named).contains(&certificate)
}

/// The release app signed with the release key is accepted; an app signed
/// with another certificate is not, nor the development app, whatever signs it.
#[test]
fn a_distribution_build_accepts_the_release_app_signed_with_the_release_key() {
    assert_eq!(PINNED_SIGNING_DIGESTS, [release_certificate()]);
    assert!(distribution_accepts("io.postcryptum.agentkeys.owner", release_certificate(), &[]));
    assert!(!distribution_accepts("io.postcryptum.agentkeys.owner", DEVELOPMENT_CERTIFICATE, &[]));
    assert!(!distribution_accepts("dev.tpmsign.owner.spike", DEVELOPMENT_CERTIFICATE, &[]));
    assert!(!distribution_accepts("dev.tpmsign.owner.spike", release_certificate(), &[]));
}

/// A distribution build takes no override: a digest its user names, as a
/// repackaged look-alike app would ask them to, accepts nothing. A
/// development build takes it beside the pin.
#[test]
fn a_distribution_build_takes_no_override() {
    let named = [DEVELOPMENT_CERTIFICATE];
    assert!(!distribution_accepts("io.postcryptum.agentkeys.owner", DEVELOPMENT_CERTIFICATE, &named));
    assert_eq!(accepted_digests(true, &named), [release_certificate()]);
    assert_eq!(accepted_digests(false, &named), [release_certificate(), named[0]]);
    assert_eq!(accepted_digests(false, &[]), [release_certificate()]);
}

/// A development id is one that ends in `.spike`, and only that.
#[test]
fn a_development_id_ends_in_spike() {
    assert!(names_a_spike(&["dev.tpmsign.owner.spike"]));
    assert!(names_a_spike(&["org.example.owner", ".spike"]));
    assert!(!names_a_spike(&["spike", "org.example.spike.owner", "io.postcryptum.agentkeys.owner"]));
    assert!(!names_a_spike(&[]));
}
