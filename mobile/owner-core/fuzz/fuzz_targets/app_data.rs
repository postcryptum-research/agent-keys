// The document behind a CoW Swap venue's `appData`, as a laptop sends it
// beside a request (#670): any text.
#![no_main]
use libfuzzer_sys::fuzz_target;
use owner_core::app_data::{as_written, read, FeeBase, MAX_FEE_BPS, REASON, SHOWN};

fn plain(text: &str) -> bool {
    text.bytes().all(|b| (0x20..=0x7e).contains(&b))
}

fuzz_target!(|data: &[u8]| {
    let Ok(document) = std::str::from_utf8(data) else { return };
    // what reaches the screen of a document that is not read is plain text, and no more than its
    // beginning with a note of the rest
    let shown = as_written(document);
    assert!(plain(&shown), "an unread document puts a character that is not plain text on the screen: {shown:?}");
    assert!(shown.len() <= SHOWN + 80, "{} characters of an unread document are shown", shown.len());
    let read = match read(document) {
        Ok(read) => read,
        Err(why) => {
            assert!(plain(&why), "a reason carries a character that is not plain text: {why:?}");
            assert!(why.len() <= REASON + 16, "a reason of {} characters", why.len());
            return;
        }
    };
    // A document that is read is plain text without an escape, so no quote is escaped and every
    // second piece between quotes lies outside a text: there it has no spacing,
    assert!(plain(document) && !document.contains('\\'), "read, with a character that is not plain text or an escape: {document:?}");
    assert!(document.split('"').step_by(2).all(|outside| !outside.contains(' ')), "read, with spacing outside its texts: {document:?}");
    // and each name is written once where it may stand (`version` at the top and under the hooks)
    for (name, most) in [("\"version\":", 2), ("\"appCode\":", 1), ("\"environment\":", 1), ("\"metadata\":", 1), ("\"partnerFee\":", 1), ("\"hooks\":", 1), ("\"pre\":", 1), ("\"post\":", 1)] {
        assert!(document.matches(name).count() <= most, "read, with {name} more than {most} times: {document:?}");
    }
    // every fee and every call the document holds is read: a fee has one recipient and a call one target
    assert_eq!(read.partner_fees.len(), document.matches("\"recipient\":").count(), "read, with a fee passed over: {document:?}");
    assert_eq!(read.pre_hooks.len() + read.post_hooks.len(), document.matches("\"target\":").count(), "read, with a call passed over: {document:?}");
    for fee in &read.partner_fees {
        let shares = match fee.base {
            FeeBase::Volume => vec![fee.bps],
            FeeBase::Surplus { max_volume_bps } | FeeBase::PriceImprovement { max_volume_bps } => vec![fee.bps, max_volume_bps],
        };
        assert!(shares.iter().all(|bps| (1..=MAX_FEE_BPS).contains(bps)), "read, with a share outside 1 to {MAX_FEE_BPS}: {shares:?}");
        // the recipient shown is the one written, whatever the case of its letters
        let written = format!("\"recipient\":\"{}\"", fee.recipient.to_string().to_lowercase());
        assert!(document.to_lowercase().contains(&written.to_lowercase()), "read, with a recipient the document does not hold: {}", fee.text());
        assert!(plain(&fee.text()));
    }
    for hook in read.pre_hooks.iter().chain(&read.post_hooks) {
        let data = hook.call_data.strip_prefix("0x").expect("read, with a call's data that does not begin with 0x");
        assert!(data.len() % 2 == 0 && data.bytes().all(|b| b.is_ascii_hexdigit()), "read, with a call's data that is not bytes: {}", hook.call_data);
        assert!(!hook.gas_limit.is_empty() && hook.gas_limit.bytes().all(|b| b.is_ascii_digit()), "read, with a call's gas that is not a number: {}", hook.gas_limit);
        assert!(document.contains(&format!("\"callData\":\"{}\"", hook.call_data)) && document.contains(&format!("\"gasLimit\":\"{}\"", hook.gas_limit)));
        assert!(plain(&hook.text()));
    }
    // and the texts shown are the ones written
    for text in [&read.version, &read.app_code, &read.environment].into_iter().flatten() {
        assert!(document.contains(&format!("\"{text}\"")), "read, with a text the document does not hold: {text:?}");
    }
});
