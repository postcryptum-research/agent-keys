//! The mark of a development build (AK8-14 of the eighth audit, #566).
//!
//! Both phone apps show their development-only action, the deletion of the
//! local test chain's enrollments at one tap, where the core's version
//! carries `+test-chains`, and nowhere else. So the mark has to be in the
//! version exactly when the build knows that chain, and a build that is
//! handed to anyone must not carry it.

#[test]
fn the_version_is_marked_exactly_when_the_build_knows_the_local_test_chain() {
    let marked = owner_core::version().contains("+test-chains");
    assert_eq!(marked, cfg!(feature = "test-chains"), "{}", owner_core::version());
    // the mark goes with the fact it names: the local chain among those the build knows
    assert_eq!(marked, owner_core::facts::chains().contains(&31337));
    // and the version without it is the crate's own, as a release shows it
    assert_eq!(owner_core::version().trim_end_matches("+test-chains"), env!("CARGO_PKG_VERSION"));
}
