//! The permission path for a signer module other than `P256Signer`
//! (`permission_signature_of`, `with_signer`): the framing around the
//! signer's bytes and the place of its install data are Kernel's, and for
//! `r ‖ s` and one P-256 key they are the bytes the tools have always made.

use alloy_primitives::{address, Address, Bytes, FixedBytes, B256};
use alloy_sol_types::SolValue;
use hw_signer::{PublicKey, Signature};
use owner_core::kernel::{self, PolicyParams};

const POLICY: Address = address!("4000000000000000000000000000000000000004");
const SIGNER: Address = address!("5000000000000000000000000000000000000005");
const OTHER: Address = address!("6000000000000000000000000000000000000006");

fn params() -> PolicyParams {
    PolicyParams {
        targets: vec![address!("1000000000000000000000000000000000000001")],
        selectors: vec![FixedBytes::from([0xd0, 0x9d, 0xe0, 0x8a])],
        max_value_per_op: 0,
        budget: 10u128.pow(16),
        valid_until: 1_900_000_000,
        tokens: vec![],
        valid_after: 0,
        payees: vec![],
    }
}

#[test]
fn the_framing_of_any_signers_bytes_is_the_one_of_r_and_s() {
    let sig = Signature { r: [0x11; 32], s: [0x22; 32] };
    let both = [sig.r, sig.s].concat();
    assert_eq!(kernel::permission_signature_of(None, &both), kernel::permission_signature(&sig));
    assert_eq!(kernel::permission_signature_of(Some(20_000), &both), kernel::permission_signature_in_period(20_000, &sig));
    // other bytes: the same framing, the bytes as they are
    let longer = vec![0xabu8; 200];
    let framed = kernel::permission_signature_of(None, &longer);
    assert_eq!((framed[0], &framed[1..]), (0xff, &longer[..]));
    let framed = kernel::permission_signature_of(Some(7), &longer);
    assert_eq!(framed.len(), 1 + 8 + 6 + 1 + 200);
    assert_eq!(&framed[..9], &[0, 0, 0, 0, 0, 0, 0, 0, 6]);
    assert_eq!(&framed[9..15], &[0, 0, 0, 0, 0, 7]);
    assert_eq!((framed[15], &framed[16..]), (0xff, &longer[..]));
}

#[test]
fn another_signers_entry_takes_the_place_of_the_keys_and_nothing_else_moves() {
    let key = PublicKey { x: [0x33; 32], y: [0x44; 32] };
    let data = kernel::permission_data(POLICY, &params(), SIGNER, &key);
    // the same signer with the key's own bytes: the data as it was
    let same = kernel::with_signer(&data, SIGNER, &[key.x, key.y].concat()).unwrap();
    assert_eq!(same, data);

    // another signer with data of its own: the policy's entry is untouched
    let install = (B256::from(key.x), B256::from(key.y), Bytes::from(vec![7u8; 32]), Bytes::from(vec![9u8; 100])).abi_encode_params();
    let swapped = kernel::with_signer(&data, OTHER, &install).unwrap();
    let (before, after) = (Vec::<Bytes>::abi_decode(&data).unwrap(), Vec::<Bytes>::abi_decode(&swapped).unwrap());
    assert_eq!((before.len(), after.len()), (2, 2));
    assert_eq!(after[0], before[0], "the policy's entry");
    assert_eq!(&after[1][..2], &[0, 0]);
    assert_eq!(&after[1][2..22], OTHER.as_slice());
    assert_eq!(&after[1][22..], &install[..]);

    // bytes that are not a permission's entries
    assert!(kernel::with_signer(&[1, 2, 3], OTHER, &install).is_none());
    assert!(kernel::with_signer(&Vec::<Bytes>::new().abi_encode(), OTHER, &install).is_none());
}
