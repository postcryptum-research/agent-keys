//! The owner app as the CLI knows it (src/attestation/owner_app.rs): which
//! package names and signing certificates a development build and a
//! `distribution` build accept. The attestation check refuses a record whose
//! package or certificate is not in the build's lists (src/attestation.rs);
//! here, what the lists hold. Written with the values spelled out, so that a
//! change to a constant shows.

#[path = "../src/attestation/owner_app.rs"]
mod owner_app;

use owner_app::{accepted_digests, android_packages, names_a_spike, PINNED_SIGNING_DIGESTS};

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

/// The release key's certificate (docs/RELEASES.md), as `apksigner verify
/// --print-certs` prints its SHA-256 and `--android-app-digest` takes it.
const RELEASE_CERTIFICATE: &str = "6a3d215ffd3873132ad8d50dae37fadd4476e2d93701a120d10083aa83b2b395";

/// A stand-in for a development build's certificate (a developer's debug key).
const DEVELOPMENT_CERTIFICATE: &str = "c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3";

fn digest(certificate: &str) -> [u8; 32] {
    hex::decode(certificate).unwrap().try_into().unwrap()
}

/// What a distribution build's own rules accept of an attested app: its
/// package in the build's list, its signing certificate among those the
/// build accepts (the two checks of src/attestation.rs), with `named` the
/// digests a user would type as `--android-app-digest`.
fn distribution_accepts(package: &str, certificate: &str, named: &[[u8; 32]]) -> bool {
    android_packages(true).contains(&package) && accepted_digests(true, named).contains(&digest(certificate))
}

/// The release app signed with the release key is accepted; an app signed
/// with another certificate is not, nor the development app, whatever signs it.
#[test]
fn a_distribution_build_accepts_the_release_app_signed_with_the_release_key() {
    assert_eq!(PINNED_SIGNING_DIGESTS.len(), 1);
    assert!(distribution_accepts("io.postcryptum.agentkeys.owner", RELEASE_CERTIFICATE, &[]));
    assert!(!distribution_accepts("io.postcryptum.agentkeys.owner", DEVELOPMENT_CERTIFICATE, &[]));
    assert!(!distribution_accepts("dev.tpmsign.owner.spike", DEVELOPMENT_CERTIFICATE, &[]));
    assert!(!distribution_accepts("dev.tpmsign.owner.spike", RELEASE_CERTIFICATE, &[]));
}

/// A distribution build takes no override: a digest its user names, as a
/// repackaged look-alike app would ask them to, accepts nothing. A
/// development build takes it beside the pin.
#[test]
fn a_distribution_build_takes_no_override() {
    let named = [digest(DEVELOPMENT_CERTIFICATE)];
    assert!(!distribution_accepts("io.postcryptum.agentkeys.owner", DEVELOPMENT_CERTIFICATE, &named));
    assert_eq!(accepted_digests(true, &named), [digest(RELEASE_CERTIFICATE)]);
    assert_eq!(accepted_digests(false, &named), [digest(RELEASE_CERTIFICATE), named[0]]);
    assert_eq!(accepted_digests(false, &[]), [digest(RELEASE_CERTIFICATE)]);
}

/// A development id is one that ends in `.spike`, and only that.
#[test]
fn a_development_id_ends_in_spike() {
    assert!(names_a_spike(&["dev.tpmsign.owner.spike"]));
    assert!(names_a_spike(&["org.example.owner", ".spike"]));
    assert!(!names_a_spike(&["spike", "org.example.spike.owner", "io.postcryptum.agentkeys.owner"]));
    assert!(!names_a_spike(&[]));
}
