//! The owner app as the CLI knows it (src/attestation/owner_app.rs): which
//! package names a development build and a `distribution` build accept. The
//! attestation check refuses a record whose package is not in the build's
//! list (src/attestation.rs); here, what the lists hold. Written with the
//! names spelled out, so that a change to a constant shows.

#[path = "../src/attestation/owner_app.rs"]
mod owner_app;

use owner_app::{android_packages, names_a_spike, PINNED_SIGNING_DIGESTS};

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

/// No release certificate is pinned until the owner makes the release key,
/// so a distribution build does not compile yet (src/attestation.rs).
#[test]
fn no_release_certificate_is_pinned_yet() {
    assert!(PINNED_SIGNING_DIGESTS.is_empty());
}

/// A development id is one that ends in `.spike`, and only that.
#[test]
fn a_development_id_ends_in_spike() {
    assert!(names_a_spike(&["dev.tpmsign.owner.spike"]));
    assert!(names_a_spike(&["org.example.owner", ".spike"]));
    assert!(!names_a_spike(&["spike", "org.example.spike.owner", "io.postcryptum.agentkeys.owner"]));
    assert!(!names_a_spike(&[]));
}
