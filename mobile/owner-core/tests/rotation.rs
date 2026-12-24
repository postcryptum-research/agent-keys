//! The phone's review of a rotation against the mandate it replaces (#514,
//! item 2). The app keeps a record of each mandate this phone signed, the
//! permission data as it was installed; an operation that ends a permission
//! and installs one is a rotation, whatever the laptop says, and the ended
//! permission's record is compared with the new mandate field by field.
//! What loosens is marked and asks the second confirmation, what tightens is
//! listed, what is unchanged is counted. No record, another installation
//! than the one carried, a rotation that carries no counts and another agent
//! key are marked too: one tap only where the record is the one named and
//! nothing loosens or changes. Nothing of the old mandate comes from the
//! laptop.

use std::collections::BTreeMap;

use alloy_primitives::{address, Address, Bytes, FixedBytes, B256, U256};
use hw_signer::PublicKey;
use owner_core::kernel::{self, Carry, PolicyParams, Trading};
use owner_core::request::{commitment, SignRequest};
use owner_core::review::{open_request_recorded, EnrolledAccount, Facts, MandateRecord, Review, Row, Section, Verdict};
use owner_core::user_op::PackedUserOp;

const ENTRY: Address = address!("0000000071727De22E5E9d8BAf0edAc6f37da032");
const ACCOUNT: Address = address!("D62Dd4afD4e77cDFA6f8eaD1D2655745cF5af628");
const COUNTER: Address = address!("1000000000000000000000000000000000000001");
const VALIDATOR: Address = address!("2000000000000000000000000000000000000002");
const POLICY: Address = address!("4000000000000000000000000000000000000004");
const SIGNER: Address = address!("5000000000000000000000000000000000000005");
const USD: Address = address!("7000000000000000000000000000000000000007");
const SHOP: Address = address!("8000000000000000000000000000000000000008");
const NOW: u64 = 1_800_000_000;
const OLD: [u8; 4] = [0x6f, 0x6c, 0x64, 0x31];
const NEW: [u8; 4] = [0x6e, 0x65, 0x77, 0x31];
const KNOWN_CODE: B256 = B256::repeat_byte(0xc0);
const COUNT: [u8; 4] = [0xd0, 0x9d, 0xe0, 0x8a];
const TRANSFER: [u8; 4] = [0xa9, 0x05, 0x9c, 0xbb];
/// The epoch the laptop expects the new install to get
const EPOCH_HINT: u32 = 4;
const SECTION: &str = "Against the mandate it replaces";

fn key(n: u8) -> PublicKey {
    let sk = p256::ecdsa::SigningKey::from_bytes(&[n; 32].into()).unwrap();
    let p = sk.verifying_key().to_sec1_point(false);
    PublicKey { x: p.x().unwrap().as_slice().try_into().unwrap(), y: p.y().unwrap().as_slice().try_into().unwrap() }
}

fn facts() -> Facts {
    let mut names = BTreeMap::new();
    names.insert(COUNTER, "demo counter".to_string());
    names.insert(VALIDATOR, "P256Validator".to_string());
    names.insert(POLICY, "AgentPolicy".to_string());
    names.insert(SIGNER, "P256Signer".to_string());
    Facts {
        names,
        demo_counter: Some(COUNTER),
        policy_modules: vec![POLICY],
        payee_policy_modules: vec![POLICY],
        signer_modules: vec![SIGNER],
        trading_policy_modules: vec![POLICY],
        id_policy_modules: vec![POLICY],
        shape_policy_modules: vec![POLICY],
        guardian_policy_modules: vec![POLICY],
        face_policy_modules: vec![POLICY],
        carry_policy_modules: BTreeMap::from([(POLICY, Some(KNOWN_CODE))]),
        ..Facts::default()
    }
}

fn params() -> PolicyParams {
    PolicyParams {
        targets: vec![COUNTER],
        selectors: vec![FixedBytes::from(COUNT)],
        max_value_per_op: 10u128.pow(15),
        budget: 10u128.pow(17),
        valid_until: NOW + 30 * 86_400,
        tokens: vec![],
        valid_after: 0,
        payees: vec![],
    }
}

/// A limited token the agent may transfer, to `payees`, at the caps given.
fn with_token(p: &mut PolicyParams, max: u128, budget: u128, payees: Vec<Address>) {
    p.targets.push(USD);
    p.selectors.push(FixedBytes::from(TRANSFER));
    p.tokens = vec![(USD, max, budget, B256::ZERO)];
    p.payees = vec![(USD, payees)];
}

/// The mandate this phone signed earlier, as permission `OLD`, installation
/// 3: its permission data, which the record holds.
fn old_data(p: &PolicyParams) -> Bytes {
    kernel::permission_data(POLICY, p, SIGNER, &key(2))
}

/// The mandate that continues it, carrying its counts.
fn new_data(p: &PolicyParams) -> Bytes {
    kernel::permission_data_carrying(POLICY, p, &Trading::default(), &[], None, &carry(), SIGNER, &key(2))
}

fn carry() -> Carry {
    Carry { policy: POLICY, code_hash: KNOWN_CODE, id: B256::right_padding_from(&OLD), epoch: 3 }
}

/// What the phone kept when it signed `pdata` as `OLD`, installation 3.
fn record(pdata: &Bytes) -> MandateRecord {
    MandateRecord { chain_id: 31337, account: ACCOUNT, policy: POLICY, permission_id: B256::right_padding_from(&OLD), epoch: Some(3), permission_data: pdata.clone() }
}

fn op(call_data: Bytes) -> PackedUserOp {
    PackedUserOp {
        sender: ACCOUNT,
        nonce: U256::from(7),
        init_code: Bytes::new(),
        call_data,
        account_gas_limits: kernel::pack_gas(300_000, 150_000),
        pre_verification_gas: U256::from(60_000),
        gas_fees: kernel::pack_gas(1, 1),
        paymaster_and_data: Bytes::new(),
    }
}

/// The CLI's rotation: the ended permission uninstalled, the new one
/// installed and granted `execute`, in one batch.
fn rotation_op(pdata: Bytes) -> PackedUserOp {
    let perm = FixedBytes::from(NEW);
    op(kernel::execute_batch_calldata(vec![
        (ACCOUNT, U256::ZERO, kernel::uninstall_permission_calldata(FixedBytes::from(OLD))),
        (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
        (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
    ]))
}

/// A first install: nothing ends.
fn install_op(pdata: Bytes) -> PackedUserOp {
    let perm = FixedBytes::from(NEW);
    op(kernel::execute_batch_calldata(vec![
        (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(perm, pdata, 1)),
        (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(perm)),
    ]))
}

/// The owner's operation as the phone opens it, with the records the app kept.
fn open_op(o: &PackedUserOp, epoch_hint: Option<u32>, records: &[MandateRecord]) -> Review {
    let mut req = SignRequest::new(o, ENTRY, 31337, NOW + 120, None, BTreeMap::new(), None);
    if let Some(e) = epoch_hint {
        req = req.with_epoch(e);
    }
    let bytes = req.to_bytes();
    let mut enrolled = EnrolledAccount::new(31337, ENTRY, ACCOUNT);
    enrolled.validator = Some(VALIDATOR);
    open_request_recorded(&bytes, &commitment(&bytes), NOW, &[enrolled], &facts(), records)
}

fn rotate(pdata: Bytes, records: &[MandateRecord]) -> Review {
    open_op(&rotation_op(pdata), Some(EPOCH_HINT), records)
}

fn signed(r: &Review) {
    assert!(!matches!(r.verdict, Verdict::Refuse(_)), "{:?}\n{}", r.verdict, r.text());
}

fn section(r: &Review) -> &Section {
    r.sections.iter().find(|s| s.title == SECTION).unwrap_or_else(|| panic!("no comparison section:\n{}", r.text()))
}

fn row<'a>(r: &'a Review, label: &str) -> &'a Row {
    section(r).rows.iter().find(|x| x.label == label).unwrap_or_else(|| panic!("no row {label}:\n{}", r.text()))
}

fn no_row(r: &Review, label: &str) {
    assert!(!section(r).rows.iter().any(|x| x.label == label), "row {label} present:\n{}", r.text());
}

fn bold_rows(r: &Review) -> Vec<&str> {
    section(r).rows.iter().filter(|x| x.emphasis).map(|x| x.label.as_str()).collect()
}

/// The same terms again under the same key: nothing is marked, every term
/// is counted as unchanged, the owner taps once, and the comparison stands
/// after the calls it is read from.
#[test]
fn the_same_terms_loosen_nothing() {
    let p = params();
    let r = rotate(new_data(&p), &[record(&old_data(&p))]);
    signed(&r);
    assert_eq!(row(&r, "Replaces").value, "permission 0x6f6c6431, installation 3 on 0x4000000000000000000000000000000000000004 — AgentPolicy (verified in this build)");
    let nothing = row(&r, "Nothing loosens");
    assert!(nothing.value.contains("17 term(s) unchanged"), "{}", nothing.value);
    assert_eq!(bold_rows(&r), Vec::<&str>::new(), "{}", r.text());
    no_row(&r, "Unchanged");
    assert!(!r.needs_second_confirmation(), "{}", r.text());
    let titles: Vec<&str> = r.sections.iter().map(|s| s.title.as_str()).collect();
    let at = titles.iter().position(|t| *t == SECTION).unwrap();
    assert_eq!(titles[at - 1], "Call 3 of 3", "{titles:?}");
    assert_eq!(titles[at + 1], "Cost", "{titles:?}");
}

/// Each way a mandate may let the agent do more than its predecessor is a
/// row in bold, and the bold rows ask the second confirmation.
#[test]
fn each_loosening_is_marked_and_asks_the_second_confirmation() {
    let mut old_p = params();
    old_p.valid_after = NOW + 3_600;
    with_token(&mut old_p, 1_000_000, 10_000_000, vec![COUNTER]);
    let daily = Trading { period: 86_400, ..Trading::default() };
    let old = kernel::permission_data_with_trading(POLICY, &old_p, &daily, SIGNER, &key(2));

    let mut new_p = params();
    new_p.max_value_per_op *= 2;
    new_p.budget *= 2;
    new_p.valid_until += 60 * 86_400;
    new_p.valid_after = 0;
    new_p.targets.push(SHOP);
    new_p.selectors.push(FixedBytes::from(COUNT));
    with_token(&mut new_p, 2_000_000, 20_000_000, vec![COUNTER, SHOP]);
    let hourly = Trading { period: 3_600, ..Trading::default() };
    let new = kernel::permission_data_carrying(POLICY, &new_p, &hourly, &[], None, &carry(), SIGNER, &key(2));
    let r = rotate(new, &[record(&old)]);
    signed(&r);
    let expected = [
        "Allow added",
        "Max value per operation raised",
        "Budget raised",
        "Valid until extended",
        "Valid from moved earlier",
        "Token per-operation cap raised",
        "Token budget raised",
        "Payee added",
        "Budget period shortened",
    ];
    assert_eq!(bold_rows(&r), expected, "{}", r.text());
    assert!(row(&r, "Allow added").value.contains("0x8000000000000000000000000000000000000008"), "{}", r.text());
    assert!(row(&r, "Payee added").value.contains("0x8000000000000000000000000000000000000008"), "{}", r.text());
    assert!(row(&r, "Valid from moved earlier").value.ends_with("to now"), "{}", row(&r, "Valid from moved earlier").value);
    assert_eq!(
        row(&r, "Budget period shortened").value,
        "from every day, from 00:00 UTC to every hour: the budgets renew more often, and start full: what the ended installation spent is not carried across a change of period"
    );
    assert!(row(&r, "Unchanged").value.contains("the rows in bold above let the agent do more than before"));
    no_row(&r, "Nothing loosens");
    assert!(r.needs_second_confirmation(), "{}", r.text());
    // nothing before the comparison is in bold: the second confirmation is this section's
    assert!(r.sections.iter().take_while(|s| s.title != SECTION).all(|s| s.rows.iter().all(|x| !x.emphasis)), "{}", r.text());
}

/// What tightens is listed, not marked, and the last row says nothing loosens.
#[test]
fn tightening_is_listed_without_emphasis() {
    let mut old_p = params();
    with_token(&mut old_p, 1_000_000, 10_000_000, vec![COUNTER, SHOP]);
    let old = old_data(&old_p);

    let mut new_p = params();
    new_p.max_value_per_op /= 2;
    new_p.budget /= 2;
    new_p.valid_until -= 10 * 86_400;
    new_p.valid_after = NOW + 3_600;
    let r = rotate(new_data(&new_p), &[record(&old)]);
    signed(&r);
    for label in ["Max value per operation lowered", "Budget lowered", "Valid until shortened", "Valid from moved later", "Allow removed", "Token removed"] {
        assert!(!row(&r, label).emphasis, "{label} in bold:\n{}", r.text());
    }
    assert!(row(&r, "Allow removed").value.contains("0x7000000000000000000000000000000000000007"), "{}", r.text());
    assert!(row(&r, "Nothing loosens").value.contains("term(s) unchanged"));
    assert_eq!(bold_rows(&r), Vec::<&str>::new(), "{}", r.text());
    assert!(!r.needs_second_confirmation(), "{}", r.text());
}

/// Identical terms under another agent key: the mandate goes to someone
/// else, which no limit shows. Marked, and the second confirmation asked.
/// So is another signer module. (House rule 2: a comparison of the policy
/// entry alone would say "nothing loosens" here.)
#[test]
fn another_agent_key_with_the_same_terms_is_marked() {
    let p = params();
    let old = old_data(&p);
    let other_key = kernel::permission_data_carrying(POLICY, &p, &Trading::default(), &[], None, &carry(), SIGNER, &key(3));
    let r = rotate(other_key, &[record(&old)]);
    signed(&r);
    assert_eq!(bold_rows(&r), ["Agent key changed"], "{}", r.text());
    assert!(row(&r, "Agent key changed").value.contains("the mandate goes to another key"));
    assert!(row(&r, "Nothing loosens").value.contains("16 term(s) unchanged"), "{}", r.text());
    assert!(r.needs_second_confirmation(), "{}", r.text());
    // the signer module is compared too; an unknown one is refused before the comparison, so
    // the record is the one with the other module, read in expert mode
    let other_signer = address!("9000000000000000000000000000000000000009");
    let mut f = facts();
    f.signer_modules.push(other_signer);
    let old = kernel::permission_data(POLICY, &p, other_signer, &key(2));
    let bytes = SignRequest::new(&rotation_op(new_data(&p)), ENTRY, 31337, NOW + 120, None, BTreeMap::new(), None).to_bytes();
    let mut enrolled = EnrolledAccount::new(31337, ENTRY, ACCOUNT);
    enrolled.validator = Some(VALIDATOR);
    let r = open_request_recorded(&bytes, &commitment(&bytes), NOW, &[enrolled], &f, &[record(&old)]);
    signed(&r);
    assert_eq!(bold_rows(&r), ["Signer module changed"], "{}", r.text());
}

/// A rotation that carries no counts (`--no-carry`) is a rotation all the
/// same: the batch ends a permission and installs one. The record is found
/// by the ended permission's id, the terms are compared, and the dropped
/// carry is marked: the budgets refill. (House rule 2: a comparison that
/// waits for the carry words lets the laptop skip it.)
#[test]
fn a_rotation_without_a_carry_is_compared_and_the_dropped_carry_marked() {
    let p = params();
    let old = old_data(&p);
    let plain = kernel::permission_data(POLICY, &p, SIGNER, &key(2));
    let r = rotate(plain, &[record(&old)]);
    signed(&r);
    assert_eq!(row(&r, "Replaces").value, "permission 0x6f6c6431, ended in this operation");
    assert_eq!(bold_rows(&r), ["Counts not carried"], "{}", r.text());
    row(&r, "Nothing loosens");
    assert!(r.needs_second_confirmation(), "{}", r.text());
    // without a carry the record is the newest this phone signed under that id; an earlier one
    // with other terms is said, since the chain holds one of them at most (AK8-03), and the
    // summary names the record nothing loosens against
    let mut richer = params();
    richer.budget *= 2;
    let older = MandateRecord { epoch: Some(1), permission_data: old_data(&richer), ..record(&old) };
    let r = rotate(kernel::permission_data(POLICY, &p, SIGNER, &key(2)), &[older, record(&old)]);
    signed(&r);
    assert_eq!(bold_rows(&r), ["Signed more than once", "Counts not carried"], "{}", r.text());
    no_row(&r, "Nothing loosens");
    assert!(row(&r, "Nothing loosens against the last signed").value.contains("(\"Signed more than once\", above)"), "{}", r.text());
    no_row(&r, "Budget raised");
    no_row(&r, "Installation differs");
}

/// The epoch the laptop gave at the install is unproven: where this phone's
/// records of the permission have none with the installation the rotation
/// names, the newest is compared and the difference is marked. (House rule
/// 2: a wrong epoch, then or now, must not turn a rotation into a new mandate.)
#[test]
fn another_installation_than_the_one_carried_is_marked() {
    let p = params();
    let mut richer = params();
    richer.budget *= 2;
    let first = MandateRecord { epoch: Some(1), permission_data: old_data(&richer), ..record(&old_data(&p)) };
    let second = MandateRecord { epoch: Some(2), ..record(&old_data(&p)) };
    // the rotation names installation 3; the newest record is of 2, and has the same terms
    let r = rotate(new_data(&p), &[first.clone(), second.clone()]);
    signed(&r);
    assert_eq!(bold_rows(&r), ["Installation differs"], "{}", r.text());
    assert_eq!(row(&r, "Installation differs").value, "this phone's last record of that permission is of installation 2, and the rotation names installation 3; compared with that record");
    // the record compared may not be the one installed, so the last row does not say nothing
    // loosens; it names the row that says why (#586)
    no_row(&r, "Nothing loosens");
    assert!(row(&r, "Nothing loosens against the last signed").value.contains("(\"Installation differs\", above)"), "{}", r.text());
    assert!(r.needs_second_confirmation());
    // the order the app kept them in does not matter
    let r = rotate(new_data(&p), &[second.clone(), first.clone()]);
    assert_eq!(bold_rows(&r), ["Installation differs"], "{}", r.text());
    no_row(&r, "Nothing loosens");
    row(&r, "Nothing loosens against the last signed");
    // a record without an epoch is named as such when it is the last
    let unnumbered = MandateRecord { epoch: None, ..record(&old_data(&p)) };
    let r = rotate(new_data(&p), &[unnumbered]);
    assert!(row(&r, "Installation differs").value.starts_with("this phone's last record of that permission is of an installation the laptop gave no number for"), "{}", r.text());
    no_row(&r, "Nothing loosens");
    // with the named installation on record, nothing differs
    let r = rotate(new_data(&p), &[first, second, record(&old_data(&p))]);
    assert_eq!(bold_rows(&r), Vec::<&str>::new(), "{}", r.text());
    assert!(!r.needs_second_confirmation());
}

/// Without a record of the permission that ends, nothing is compared and
/// the row says so, in bold: a record of another chain, account, permission
/// or policy is not a record of this one.
#[test]
fn without_a_record_the_mandate_is_marked_as_not_this_phones() {
    let p = params();
    let old = old_data(&p);
    let other_permission = MandateRecord { permission_id: B256::right_padding_from(&NEW), ..record(&old) };
    let other_chain = MandateRecord { chain_id: 84532, ..record(&old) };
    let other_account = MandateRecord { account: COUNTER, ..record(&old) };
    let other_policy = MandateRecord { policy: SIGNER, ..record(&old) };
    for records in [vec![], vec![other_permission], vec![other_chain], vec![other_account], vec![other_policy]] {
        let r = rotate(new_data(&p), &records);
        signed(&r);
        assert_eq!(bold_rows(&r), ["Not one this phone signed"], "{}", r.text());
        assert_eq!(section(&r).rows.len(), 2, "{}", r.text());
        assert!(r.needs_second_confirmation(), "{}", r.text());
    }
}

/// Nothing in the request decides whether the comparison appears: it has no
/// field for the old mandate, and a request without the laptop's hints is
/// compared like any other.
#[test]
fn nothing_in_the_request_decides_the_comparison() {
    let p = params();
    let r = open_op(&rotation_op(new_data(&p)), None, &[record(&old_data(&p))]);
    signed(&r);
    row(&r, "Nothing loosens");
    assert_eq!(r.mandate_record.as_ref().and_then(|m| m.epoch), None, "without the hint the record has no epoch");
}

/// A first install, and an operation that installs nothing, have no
/// comparison section.
#[test]
fn a_first_install_has_no_comparison() {
    let r = open_op(&install_op(old_data(&params())), Some(EPOCH_HINT), &[]);
    signed(&r);
    assert!(r.sections.iter().all(|s| s.title != SECTION), "{}", r.text());
    let r = open_op(&op(kernel::execute_calldata(COUNTER, U256::ZERO, &COUNT)), None, &[]);
    signed(&r);
    assert!(r.sections.iter().all(|s| s.title != SECTION), "{}", r.text());
}

/// What the app keeps once the signature is sent: the chain, the account,
/// the policy, the permission's id, the laptop's epoch and the permission
/// data as installed. Nothing for an operation that installs no mandate, and
/// nothing for one that is refused.
#[test]
fn the_record_of_the_mandate_installed() {
    let p = params();
    let pdata = new_data(&p);
    let r = rotate(pdata.clone(), &[record(&old_data(&p))]);
    signed(&r);
    assert_eq!(
        r.mandate_record,
        Some(MandateRecord {
            chain_id: 31337,
            account: ACCOUNT,
            policy: POLICY,
            permission_id: B256::right_padding_from(&NEW),
            epoch: Some(EPOCH_HINT),
            permission_data: pdata,
        })
    );
    // a first install records too, and what it records compares later
    let first = old_data(&p);
    let r = open_op(&install_op(first.clone()), Some(3), &[]);
    signed(&r);
    let kept = r.mandate_record.unwrap();
    assert_eq!(kept.permission_data, first);
    assert_eq!(kept.epoch, Some(3));
    let later = MandateRecord { permission_id: B256::right_padding_from(&OLD), ..kept };
    let r = rotate(new_data(&p), &[later]);
    signed(&r);
    row(&r, "Nothing loosens");
    assert!(!r.needs_second_confirmation());
    // an operation that installs nothing, and one that is refused
    let r = open_op(&op(kernel::execute_calldata(COUNTER, U256::ZERO, &COUNT)), None, &[]);
    signed(&r);
    assert_eq!(r.mandate_record, None);
    let r = open_op(&install_op(Bytes::from(vec![0u8; 10])), Some(EPOCH_HINT), &[]);
    assert!(matches!(r.verdict, Verdict::Refuse(_)), "{:?}", r.verdict);
    assert_eq!(r.mandate_record, None);
}

// ---- the review of the first draft (#559): what loosened and was not named ----

const POOL: Address = address!("9000000000000000000000000000000000000009");
const EARLIER: Address = address!("6000000000000000000000000000000000000006");
const EARLIER_CODE: B256 = B256::repeat_byte(0xc1);
const ID_TRANSFER: [u8; 4] = [0x09, 0x5b, 0xcd, 0xb6];
const APPROVE: [u8; 4] = [0x09, 0x5e, 0xa7, 0xb3];

/// A build that knows `POLICY` as a policy taking every form, totals and id payee lists
/// included, and `EARLIER` as a superseded policy that answers for an ended installation.
fn full_facts() -> Facts {
    let mut f = facts();
    f.names.insert(EARLIER, "AgentPolicy v1 (superseded)".to_string());
    f.total_policy_modules = vec![POLICY];
    f.id_payee_policy_modules = vec![POLICY];
    f.carry_policy_modules.insert(EARLIER, Some(EARLIER_CODE));
    f
}

fn open_with(o: &PackedUserOp, f: &Facts, records: &[MandateRecord]) -> Review {
    let bytes = SignRequest::new(o, ENTRY, 31337, NOW + 120, None, BTreeMap::new(), None).with_epoch(EPOCH_HINT).to_bytes();
    let mut enrolled = EnrolledAccount::new(31337, ENTRY, ACCOUNT);
    enrolled.validator = Some(VALIDATOR);
    open_request_recorded(&bytes, &commitment(&bytes), NOW, &[enrolled], f, records)
}

/// Value to the counter and an id's `transfer` to a list, 8 of the id a day.
fn id_params(payees: Vec<Address>) -> PolicyParams {
    let mut p = params();
    p.targets.push(POOL);
    p.selectors.push(FixedBytes::from(ID_TRANSFER));
    p.payees = vec![(kernel::id_asset(POOL, U256::from(7)), payees)];
    p
}

fn id_daily() -> Trading {
    Trading { period: 86_400, venues: vec![], ids: vec![(POOL, U256::from(7), 5, 8)] }
}

fn id_totals(total: u128) -> kernel::Totals {
    kernel::Totals { ids: vec![(POOL, U256::from(7), total)], ..kernel::Totals::default() }
}

/// Point 1: a second permission install in one operation is refused, since no command of this
/// project makes one and the comparison is of one mandate. (House rule 2: the last install kept
/// alone let a looser first one through as "nothing loosens".)
#[test]
fn two_permission_installs_in_one_operation_are_refused() {
    let p = params();
    let mut richer = params();
    richer.budget *= 100;
    let second = FixedBytes::from([0x6e, 0x65, 0x77, 0x32]);
    let o = op(kernel::execute_batch_calldata(vec![
        (ACCOUNT, U256::ZERO, kernel::uninstall_permission_calldata(FixedBytes::from(OLD))),
        (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(FixedBytes::from(NEW), new_data(&richer), 1)),
        (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(FixedBytes::from(NEW))),
        (ACCOUNT, U256::ZERO, kernel::install_permission_calldata(second, kernel::permission_data(POLICY, &p, SIGNER, &key(2)), 1)),
        (ACCOUNT, U256::ZERO, kernel::grant_execute_calldata(second)),
    ]));
    let r = open_op(&o, Some(EPOCH_HINT), &[record(&old_data(&p))]);
    assert!(matches!(&r.verdict, Verdict::Refuse(m) if m.contains("an operation that installs two permissions; refused")), "{:?}", r.verdict);
    assert_eq!(r.mandate_record, None);
}

/// Points 2 and 3: an id's payee list and an id's total are compared like a token's.
#[test]
fn an_ids_payees_and_totals_are_compared() {
    let f = full_facts();
    let old = kernel::permission_data_totaled(POLICY, &id_params(vec![COUNTER]), &id_daily(), &[], None, None, &id_totals(100), SIGNER, &key(2));
    // a payee added to the id's list, and its total raised
    let new = kernel::permission_data_totaled(POLICY, &id_params(vec![COUNTER, SHOP]), &id_daily(), &[], None, Some(&carry()), &id_totals(900), SIGNER, &key(2));
    let r = open_with(&rotation_op(new), &f, &[record(&old)]);
    signed(&r);
    assert_eq!(bold_rows(&r), ["Payee added", "0x9000000000000000000000000000000000000009 id 7 total raised"], "{}", r.text());
    assert!(row(&r, "Payee added").value.starts_with("0x9000000000000000000000000000000000000009 id 7: "), "{}", r.text());
    // the total dropped
    let new = kernel::permission_data_carrying(POLICY, &id_params(vec![COUNTER]), &id_daily(), &[], None, &carry(), SIGNER, &key(2));
    let r = open_with(&rotation_op(new), &f, &[record(&old)]);
    signed(&r);
    assert_eq!(bold_rows(&r), ["0x9000000000000000000000000000000000000009 id 7 total dropped"], "{}", r.text());
    // the id's list dropped: its transfer without a list is refused, so what reaches the review is
    // an id limited with no call on its contract, paid to nobody, said plainly
    let unlisted = params();
    let new = kernel::permission_data_totaled(POLICY, &unlisted, &id_daily(), &[], None, Some(&carry()), &id_totals(100), SIGNER, &key(2));
    let r = open_with(&rotation_op(new), &f, &[record(&old)]);
    signed(&r);
    assert!(!row(&r, "Payee list dropped").emphasis, "{}", r.text());
    assert!(row(&r, "Payee list dropped").value.contains("id 7: it is paid to nobody now"), "{}", r.text());
    // and with a call on its contract remaining, bold
    let mut with_call = params();
    with_call.targets.push(POOL);
    with_call.selectors.push(FixedBytes::from(APPROVE));
    let new = kernel::permission_data_totaled(POLICY, &with_call, &id_daily(), &[], None, Some(&carry()), &id_totals(100), SIGNER, &key(2));
    let r = open_with(&rotation_op(new), &f, &[record(&old)]);
    if !matches!(r.verdict, Verdict::Refuse(_)) {
        assert!(row(&r, "Payee list dropped").emphasis, "{}", r.text());
        assert!(row(&r, "Payee list dropped").value.contains("a call on its contract remains"), "{}", r.text());
    }
    // the same lists and totals again: nothing loosens, the id counted among the unchanged
    let new = kernel::permission_data_totaled(POLICY, &id_params(vec![COUNTER]), &id_daily(), &[], None, Some(&carry()), &id_totals(100), SIGNER, &key(2));
    let r = open_with(&rotation_op(new), &f, &[record(&old)]);
    signed(&r);
    assert!(row(&r, "Nothing loosens").value.contains("19 term(s) unchanged"), "{}", r.text());
}

/// Point 4: with the face, the token's charges count against the native limits too, one budget
/// for both; without it each limit holds its own. So the face removed loosens. And the policy
/// carries the native count only under the same face, so a face set starts the native budget
/// full too: bold, with the reason, though the face itself tightens (AK8-04).
#[test]
fn the_native_face_removed_loosens() {
    use owner_core::review::Native;
    let mut f = facts();
    f.native = Some(Native { symbol: "USDC".into(), token: Some(USD) });
    f.names.insert(USD, "USDC".to_string());
    let mut p = params();
    with_token(&mut p, 1_000_000, 10_000_000, vec![COUNTER]);
    let faced = kernel::permission_data_faced(POLICY, &p, &Trading::default(), &[], Some((USD, 6)), SIGNER, &key(2));
    let bare = kernel::permission_data(POLICY, &p, SIGNER, &key(2));
    // removed: bold
    let r = open_with(&rotation_op(kernel::permission_data_carrying(POLICY, &p, &Trading::default(), &[], None, &carry(), SIGNER, &key(2))), &f, &[record(&faced)]);
    signed(&r);
    assert_eq!(bold_rows(&r), ["Native face removed"], "{}", r.text());
    assert!(row(&r, "Native face removed").value.contains("each limit holds its own"));
    assert!(row(&r, "Native face removed").value.contains("starts full"));
    no_row(&r, "Nothing loosens");
    // set: bold too, the native count starting afresh (AK8-04)
    let r = open_with(&rotation_op(kernel::permission_data_carrying(POLICY, &p, &Trading::default(), &[], Some((USD, 6)), &carry(), SIGNER, &key(2))), &f, &[record(&bare)]);
    signed(&r);
    assert_eq!(bold_rows(&r), ["Native face set"], "{}", r.text());
    assert!(row(&r, "Native face set").value.contains("one budget for both"), "{}", r.text());
    assert!(row(&r, "Native face set").value.contains("starts full"), "{}", r.text());
    no_row(&r, "Nothing loosens");
}

/// Points 5 and 6: the records come in the order of signing, and the last signed counts. Two
/// signings for the same installation: the last is the one compared. A named installation that
/// is not the last signed, with other terms, is said in bold, so that a hint wrong then or now
/// cannot pick a looser record in silence.
#[test]
fn the_last_signed_record_counts() {
    let p = params();
    let mut looser = params();
    looser.budget *= 10;
    // signed twice for installation 3: the first not included, a tighter one installed
    let twice = [MandateRecord { permission_data: old_data(&looser), ..record(&old_data(&p)) }, record(&old_data(&p))];
    let r = rotate(new_data(&looser), &twice);
    signed(&r);
    assert_eq!(bold_rows(&r), ["Signed more than once", "Budget raised"], "{}", r.text());
    // the rotation names installation 3, and this phone signed installation 4 after it with other terms
    let later = [MandateRecord { permission_data: old_data(&looser), ..record(&old_data(&p)) }, MandateRecord { epoch: Some(4), ..record(&old_data(&p)) }];
    let r = rotate(new_data(&looser), &later);
    signed(&r);
    assert_eq!(bold_rows(&r), ["Not the last signed"], "{}", r.text());
    assert!(row(&r, "Not the last signed").value.contains("after installation 3, which the rotation names"), "{}", r.text());
    // the same terms in both: the named one is compared without a word
    let same = [record(&old_data(&p)), MandateRecord { epoch: Some(4), ..record(&old_data(&p)) }];
    let r = rotate(new_data(&p), &same);
    signed(&r);
    assert_eq!(bold_rows(&r), Vec::<&str>::new(), "{}", r.text());
    // "the newest" is the last in the list, whatever numbers the laptop gave
    let misnumbered = [MandateRecord { epoch: Some(9), permission_data: old_data(&looser), ..record(&old_data(&p)) }, MandateRecord { epoch: Some(1), ..record(&old_data(&p)) }];
    let r = rotate(new_data(&p), &misnumbered);
    signed(&r);
    assert_eq!(bold_rows(&r), ["Installation differs"], "{}", r.text());
    assert!(row(&r, "Installation differs").value.contains("is of installation 1, and the rotation names installation 3"), "{}", r.text());
    // compared with a record that may not be the one installed, so not "nothing loosens" (#586)
    no_row(&r, "Nothing loosens");
    row(&r, "Nothing loosens against the last signed");
}

/// Point 7: a rotation off a superseded policy, the one after a redeploy, is compared: the record
/// is read under the rules of its time, not this build's lists, which drop a superseded instance.
#[test]
fn a_rotation_off_a_superseded_policy_is_compared() {
    let f = full_facts();
    let mut p = params();
    with_token(&mut p, 1_000_000, 10_000_000, vec![COUNTER]);
    let daily = Trading { period: 86_400, ..Trading::default() };
    let on_earlier = kernel::permission_data_with_trading(EARLIER, &p, &daily, SIGNER, &key(2));
    let from_earlier = Carry { policy: EARLIER, code_hash: EARLIER_CODE, ..carry() };
    let onto_current = kernel::permission_data_carrying(POLICY, &p, &daily, &[], None, &from_earlier, SIGNER, &key(2));
    let rec = MandateRecord { policy: EARLIER, ..record(&on_earlier) };
    let r = open_with(&rotation_op(onto_current), &f, &[rec]);
    signed(&r);
    assert_eq!(bold_rows(&r), ["Policy module changed"], "{}", r.text());
    assert!(row(&r, "Policy module changed").value.contains("AgentPolicy v1 (superseded)"), "{}", r.text());
    row(&r, "Nothing loosens");
    for label in ["Not compared", "Not one this phone signed"] {
        no_row(&r, label);
    }
}

/// Point 8: a token's payee list dropped frees the spender of an allowance, where `approve` is
/// on the allow-list; without one the token is paid to nobody, a tightening said plainly.
#[test]
fn a_dropped_payee_list_is_bold_only_where_it_frees_a_path() {
    let mut listed = params();
    listed.tokens = vec![(USD, 1_000_000, 10_000_000, B256::ZERO)];
    listed.payees = vec![(USD, vec![COUNTER])];
    let mut approving = params();
    approving.targets.push(USD);
    approving.selectors.push(FixedBytes::from(APPROVE));
    approving.tokens = vec![(USD, 1_000_000, 10_000_000, B256::ZERO)];
    let r = rotate(new_data(&approving), &[record(&old_data(&listed))]);
    signed(&r);
    assert_eq!(bold_rows(&r), ["Allow added", "Payee list dropped"], "{}", r.text());
    assert!(row(&r, "Payee list dropped").value.contains("the spender of its allowance is no longer held to the list"), "{}", r.text());
    let mut nobody = params();
    nobody.tokens = vec![(USD, 1_000_000, 10_000_000, B256::ZERO)];
    let r = rotate(new_data(&nobody), &[record(&old_data(&listed))]);
    signed(&r);
    assert_eq!(bold_rows(&r), Vec::<&str>::new(), "{}", r.text());
    assert!(row(&r, "Payee list dropped").value.contains("it is paid to nobody now"), "{}", r.text());
    row(&r, "Nothing loosens");
}

/// The High of #567: `increaseAllowance` names a spender as `approve` does, and the policy holds
/// both to the payee list; a mandate that drops the list and keeps `increaseAllowance` on the
/// token frees the spender just the same, and the row is bold.
#[test]
fn a_dropped_payee_list_is_bold_with_increase_allowance_kept() {
    const INCREASE_ALLOWANCE: [u8; 4] = [0x39, 0x50, 0x93, 0x51];
    let mut listed = params();
    listed.tokens = vec![(USD, 1_000_000, 10_000_000, B256::ZERO)];
    listed.payees = vec![(USD, vec![COUNTER])];
    listed.targets.push(USD);
    listed.selectors.push(FixedBytes::from(INCREASE_ALLOWANCE));
    let mut increasing = params();
    increasing.tokens = vec![(USD, 1_000_000, 10_000_000, B256::ZERO)];
    increasing.targets.push(USD);
    increasing.selectors.push(FixedBytes::from(INCREASE_ALLOWANCE));
    let r = rotate(new_data(&increasing), &[record(&old_data(&listed))]);
    signed(&r);
    assert_eq!(bold_rows(&r), ["Payee list dropped"], "{}", r.text());
    assert!(row(&r, "Payee list dropped").value.contains("the spender of its allowance is no longer held to the list"), "{}", r.text());
    assert!(r.needs_second_confirmation(), "{}", r.text());
    no_row(&r, "Nothing loosens");
}

/// Point 9: another x402 domain, one non-zero to another, hands the payments to another
/// verifying contract; marked.
#[test]
fn another_x402_domain_is_marked() {
    let x402 = |domain: u8| {
        let mut p = params();
        p.tokens = vec![(USD, 1_000_000, 10_000_000, B256::repeat_byte(domain))];
        p.payees = vec![(USD, vec![COUNTER])];
        p
    };
    let (a, b) = (x402(1), x402(2));
    let r = rotate(new_data(&b), &[record(&old_data(&a))]);
    signed(&r);
    assert_eq!(bold_rows(&r), ["x402 domain changed"], "{}", r.text());
    assert!(row(&r, "x402 domain changed").value.contains(&B256::repeat_byte(2).to_string()), "{}", r.text());
}

/// Point 10: a budget period set where the budgets were for the mandate's whole life is the
/// renewal, in its own words; removed, each budget is for the whole life again.
#[test]
fn a_budget_period_set_is_said_as_renewal() {
    let p = params();
    let daily = Trading { period: 86_400, ..Trading::default() };
    let r = rotate(kernel::permission_data_carrying(POLICY, &p, &daily, &[], None, &carry(), SIGNER, &key(2)), &[record(&old_data(&p))]);
    signed(&r);
    assert_eq!(bold_rows(&r), ["Budget period set"], "{}", r.text());
    assert!(row(&r, "Budget period set").value.contains("where they were for the mandate's whole life"), "{}", r.text());
    for label in ["Venues added", "Trading added"] {
        no_row(&r, label);
    }
    let r = rotate(new_data(&p), &[record(&kernel::permission_data_with_trading(POLICY, &p, &daily, SIGNER, &key(2)))]);
    signed(&r);
    assert_eq!(bold_rows(&r), ["Budget period removed"], "{}", r.text());
    assert!(row(&r, "Budget period removed").value.contains("starts full"), "{}", r.text());
    no_row(&r, "Venues removed");
    no_row(&r, "Nothing loosens");
}

/// AK8-04: the policy carries a count only under the same period, so a mandate that
/// changes its budget period starts its budgets full, whatever the ended installation
/// spent; lengthened or shortened, the change is a loosening, said and tapped twice.
#[test]
fn a_change_of_period_says_the_budgets_start_full() {
    let p = params();
    let (hourly, daily) = (Trading { period: 3_600, ..Trading::default() }, Trading { period: 86_400, ..Trading::default() });
    let under = |t: &Trading| kernel::permission_data_carrying(POLICY, &p, t, &[], None, &carry(), SIGNER, &key(2));
    let was = |t: &Trading| record(&kernel::permission_data_with_trading(POLICY, &p, t, SIGNER, &key(2)));
    let r = rotate(under(&daily), &[was(&hourly)]);
    signed(&r);
    assert_eq!(bold_rows(&r), ["Budget period lengthened"], "{}", r.text());
    assert!(row(&r, "Budget period lengthened").value.contains("start full"), "{}", r.text());
    assert!(r.needs_second_confirmation(), "{}", r.text());
    no_row(&r, "Nothing loosens");
    let r = rotate(under(&hourly), &[was(&daily)]);
    signed(&r);
    assert_eq!(bold_rows(&r), ["Budget period shortened"], "{}", r.text());
    assert!(row(&r, "Budget period shortened").value.contains("renew more often") && row(&r, "Budget period shortened").value.contains("start full"), "{}", r.text());
    // the same period: nothing of it is said
    let r = rotate(under(&daily), &[was(&daily)]);
    signed(&r);
    assert_eq!(bold_rows(&r), Vec::<&str>::new(), "{}", r.text());
    row(&r, "Nothing loosens");
}

/// AK8-03: a record is of a signature, not of an inclusion. Signed twice for the
/// installation named, with other terms, the chain holds one of them at most: the phone
/// says so in bold and asks the second tap, so that a broad mandate signed and never
/// installed does not make a raise over the installed one read as a cut.
#[test]
fn a_mandate_signed_and_not_installed_does_not_hide_a_raise() {
    let p = params();
    let mut broad = params();
    broad.budget *= 10;
    let mut between = params();
    between.budget *= 5;
    // installed: p; signed after it for the same installation and never installed: broad
    let r = rotate(new_data(&between), &[record(&old_data(&p)), record(&old_data(&broad))]);
    signed(&r);
    assert_eq!(bold_rows(&r), ["Signed more than once"], "{}", r.text());
    assert!(row(&r, "Signed more than once").value.contains("1 mandate(s) with other terms for installation 3"), "{}", r.text());
    assert!(!row(&r, "Budget lowered").emphasis, "{}", r.text());
    assert!(r.needs_second_confirmation(), "{}", r.text());
    no_row(&r, "Nothing loosens");
    assert!(row(&r, "Nothing loosens against the last signed").value.contains("may not be the one installed"), "{}", r.text());
    // the same terms signed twice are one mandate: nothing is said
    let r = rotate(new_data(&p), &[record(&old_data(&p)), record(&old_data(&p))]);
    signed(&r);
    assert_eq!(bold_rows(&r), Vec::<&str>::new(), "{}", r.text());
    row(&r, "Nothing loosens");
    // no installation named: the last signed is compared, and other terms under the id are
    // said the same way; the counts not carried are bold on their own
    let r = rotate(old_data(&between), &[record(&old_data(&p)), record(&old_data(&broad))]);
    signed(&r);
    assert_eq!(bold_rows(&r), ["Signed more than once", "Counts not carried"], "{}", r.text());
    assert!(row(&r, "Signed more than once").value.contains("1 mandate(s) with other terms under that permission id"), "{}", r.text());
    no_row(&r, "Nothing loosens");
    assert!(row(&r, "Nothing loosens against the last signed").value.contains("under that id"), "{}", r.text());
    let r = rotate(old_data(&p), &[record(&old_data(&p)), record(&old_data(&p))]);
    signed(&r);
    assert_eq!(bold_rows(&r), ["Counts not carried"], "{}", r.text());
    row(&r, "Nothing loosens");
}
