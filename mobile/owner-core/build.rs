//! Refuses to build when the deployments file `src/facts.rs` embeds does not
//! parse (docs/MOBILE_OWNER_DESIGN.md §6.7): an app built without its facts
//! would name nothing and refuse almost everything.
fn main() {
    check("../../contracts/deployments/84532.json", 84532);
    check("../../contracts/deployments/11155111.json", 11155111);
    check("../../contracts/deployments/5042002.json", 5042002);
    check("../../contracts/deployments/97.json", 97);
    check("../../contracts/deployments/421614.json", 421614);
}

pub fn check(path: &str, chain_id: u64) {
    println!("cargo:rerun-if-changed={path}");
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"));
    let map = v.as_object().unwrap_or_else(|| panic!("{path}: not an object"));
    assert_eq!(map.get("chainId").and_then(|c| c.as_u64()), Some(chain_id), "{path}: chainId");
    // every other key names a contract; these record the compiler settings (issue #123)
    let settings = ["solc", "evmVersion"];
    for key in settings {
        assert!(map.get(key).map_or(true, |v| v.is_string()), "{path}: {key} is not a string");
    }
    let via_ir = "viaIR";
    assert!(map.get(via_ir).is_none_or(|v| v.is_boolean()), "{path}: {via_ir} is neither true nor false");
    // and one is a number of seconds: the least delay the recovery validator with a delay holds,
    // ten minutes or one day (#588)
    let least_delay = "timelockedP256RecoveryValidatorMinDelay";
    assert!(map.get(least_delay).is_none_or(|v| matches!(v.as_u64(), Some(600 | 86_400))), "{path}: {least_delay} is neither 600 nor 86400");
    let address = |what: &str, a: &str| {
        let hex = a.strip_prefix("0x").unwrap_or_else(|| panic!("{path}: {what} is not 0x-prefixed"));
        assert!(hex.len() == 40 && hex.bytes().all(|b| b.is_ascii_hexdigit()), "{path}: {what} is not an address");
        hex.to_ascii_lowercase()
    };
    let mut recorded = Vec::new();
    for (key, value) in map.iter().filter(|(k, _)| !["chainId", "withdrawn", least_delay, via_ir].contains(&k.as_str()) && !settings.contains(&k.as_str())) {
        recorded.push(address(key, value.as_str().unwrap_or_else(|| panic!("{path}: {key} is not a string"))));
    }
    // The marks of withdrawn modules (#316), by the rules of `withdrawn_marks` in src/facts.rs,
    // which reads them at run time: an app built with marks that do not parse would refuse nothing
    // for them. A build script cannot call the crate it builds, so the rules are written twice;
    // tests/withdrawn.rs holds the two to the same answers.
    let Some(marks) = map.get("withdrawn") else { return };
    let marks = marks.as_object().unwrap_or_else(|| panic!("{path}: withdrawn is not an object of address: reason"));
    let mut marked = Vec::new();
    for (key, reason) in marks {
        let module = address(&format!("withdrawn: {key}"), key);
        assert!(recorded.contains(&module), "{path}: withdrawn: {key} is not an address this file records");
        assert!(!marked.contains(&module), "{path}: withdrawn: {key} is marked twice");
        marked.push(module);
        let reason = reason.as_str().unwrap_or_else(|| panic!("{path}: withdrawn: the reason for {key} is not a string"));
        assert!(
            !reason.is_empty() && reason.len() <= 200 && reason.bytes().all(|b| (b' '..=b'~').contains(&b)) && reason.trim() == reason,
            "{path}: withdrawn: the reason for {key} is one line of 1 to 200 printable ASCII characters, without a space at either end"
        );
    }
}
