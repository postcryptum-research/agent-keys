//! Shared by the tests: hex, as the vectors and the files write it.

pub fn unhex(text: &str) -> Vec<u8> {
    let text = text
        .trim()
        .strip_prefix("0x")
        .expect("a value starts with 0x");
    assert!(text.len() % 2 == 0, "an even number of hex digits");
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("hex"))
        .collect()
}

#[allow(dead_code)]
pub fn hex(bytes: &[u8]) -> String {
    let mut out = String::from("0x");
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}
