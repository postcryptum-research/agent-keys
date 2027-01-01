#!/usr/bin/env python3
"""Breaks one rule of a contract, in a copy, for the proof that must catch it.

    scripts/kontrol-break.py <break> <path to AgentPolicy.sol>   # prints the proof, as Contract.name
    scripts/kontrol-break.py --list                               # the breaks, one per line

Each rule that contracts/test/BudgetProof.t.sol proves of the budget, that
contracts/test/VenueCallProof.t.sol proves of a call a venue's decoder
judged (issue #225), and that contracts/test/NativeFaceProof.t.sol proves of
an x402 authorization in the native token's ERC-20 face (issue #568), and
that contracts/test/SafeFaithfulProof.t.sol proves of a Safe transaction's
execution (issue #663), and every rule of P256Validator, of P256Signer and
of TimelockedP256RecoveryValidator, which
contracts/test/P256ValidatorProof.t.sol, contracts/test/P256SignerProof.t.sol
and contracts/test/TimelockProof.t.sol prove (the same issue), and the
rules P256RecoveryValidator adds (contracts/test/P256RecoveryProof.t.sol), and
those of WhitelistPaymaster (contracts/test/PaymasterProof.t.sol), is broken here alone, and .github/workflows/kontrol.yml requires its proof to
fail (issue #130, item 3): a proof that still passed with its rule broken
would prove nothing about that rule.

A break is a text replacement inside one function, found by its signature,
so that comments added around the code do not move it. The replacement must
match exactly once in that function; anything else is an error, not a pass.
A break of a fixed part or of the code the policy shares with one names its
file, beside AgentPolicy.sol (`policy/PolicyInstall.sol`,
`policy/PolicyLedger.sol`, `policy/PolicyRecords.sol`), and so does a break
of a judge (`judges/SafeShapes.sol`) or of a P-256 module (`P256Validator.sol`,
`P256Signer.sol`, `TimelockedP256RecoveryValidator.sol`, `P256RecoveryValidator.sol`,
`P256Point.sol`) or of the gas sponsor (`WhitelistPaymaster.sol`); the
others are in AgentPolicy.sol.
"""
import os
import re
import sys

# name, the proof that must fail, the function, the code, the broken code,
# and the file when it is not AgentPolicy.sol
BREAKS = [
    ("token-cap", "BudgetProof.check_tokenTransfer_oneOp", "_chargeToken",
     "_movedThisOperation(token, amount) > t.maxPerOp", "_movedThisOperation(token, amount) > t.maxPerOp + 1"),
    ("token-budget", "BudgetProof.check_tokenTransfer_twoOps", "_chargeToken",
     "if (spent > t.budget)", "if (spent > t.budget + 1)"),
    ("native-cap", "BudgetProof.check_nativeTransfer_oneOp", "checkUserOpPolicy",
     "value > c.maxValuePerOp)", "value > c.maxValuePerOp + 1)"),
    ("native-budget", "BudgetProof.check_nativeTransfer_twoOps", "checkUserOpPolicy",
     "if (spent > c.budget)", "if (spent > c.budget + 1)"),
    ("token-sum-per-operation", "BudgetProof.check_tokenBatch_twoLegs", "_movedThisOperation",
     "moved = before + amount;", "moved = amount;", "policy/PolicyLedger.sol"),
    ("batch-legs-summed", "BudgetProof.check_nativeBatch_twoLegs", "_judgeAccountBatch",
     "moved += legMoved;", "moved = legMoved;"),
    ("safe-inner-value", "BudgetProof.check_safe_innerValue", "_judgeSafe",
     "(true, value + moved)", "(true, value)"),
    ("safe-tx-gas-not-held", "SafeFaithfulProof.check_safe_faithful_value", "readSafeTransaction",
     "if ((_word(d, 132) | _word(d, 164) | _word(d, 196)) != 0) {", "if ((_word(d, 164) | _word(d, 196)) != 0) {",
     "judges/SafeShapes.sol"),
    ("safe-gas-price-not-held", "SafeFaithfulProof.check_safe_faithful_value", "readSafeTransaction",
     "if ((_word(d, 132) | _word(d, 164) | _word(d, 196)) != 0) {", "if ((_word(d, 132) | _word(d, 164)) != 0) {",
     "judges/SafeShapes.sol"),
    ("multisend-legs-summed", "BudgetProof.check_safe_multiSend_twoLegs", "_judgeBatch",
     "moved += legMoved;", "moved = legMoved;"),
    ("call-value-counted", "BudgetProof.check_faithful_batch", "_judge",
     "return (true, value);", "return (true, 0);"),
    ("token-amount-booked-short", "BudgetProof.check_faithful_single", "_chargeToken",
     "uint256 spent = _tokenSpent(m, token, t, amount);", "uint256 spent = _tokenSpent(m, token, t, amount / 2);"),
    ("allowance-left-open", "BudgetProof.check_allowance_mustBeWithdrawn", "checkUserOpPolicy",
     "if (_tload(_thisOperation(OPEN_ALLOWANCES)) != 0)", "if (false)"),
    # a call a venue's decoder judged (#225)
    ("venue-call-value-counted", "VenueCallProof.check_venueCall_valueCounted", "_judgeAccountBatch",
     "(ok, legMoved) = (_judgeVenueCall(m, target, value, data), value);",
     "(ok, legMoved) = (_judgeVenueCall(m, target, value, data), 0);"),
    ("venue-call-price-capped", "VenueCallProof.check_venueCall_priced", "registerOrder",
     "if (_movedThisOperation(j.token, j.mostSold) > t.maxPerOp)", "if (_movedThisOperation(j.token, j.mostSold) > t.maxPerOp + 1)",
     "policy/PolicyRecords.sol"),
    ("venue-call-is-the-registered-one", "VenueCallProof.check_venueCall_onlyThatCall", "_judgeVenueCall",
     "if (uint256(VenueCalls.bound(target, VenueCalls.digest(value, data))) != _tload(slot))", "if (false)"),
    ("venue-call-registration-alone", "VenueCallProof.check_venueCall_aRegistrationAlone", "checkUserOpPolicy",
     "if (_tload(_thisOperation(EXPECTED_CALL)) != 0)", "if (false)"),
    # where a token goes: a token's payee list. payee-list-ignored removes the
    # lookup and the guard together; it is the only break check_payee_listed
    # catches, since that proof reaches no accepted transfer (PayeeWitness.t.sol)
    ("payee-list-ignored", "PayeeProof.check_payee_listed", "_chargeToken",
     "if (t.payeesOnly) {", "if (false) {"),
    ("payee-high-bits-ignored", "PayeeProof.check_payee_highBits", "_chargeToken",
     "if (payee >> 160 != 0 || !_store()", "if (!_store()"),
    # the counts a new installation carries over from an ended one (#287)
    ("carried-token-count-ignored", "BudgetProof.check_carried_token", "_carryToken",
     "t.spent = spent < t.budget ? spent : t.budget;", "t.spent = 0;", "policy/PolicyInstall.sol"),
    ("carried-native-count-ignored", "BudgetProof.check_carried_native", "_carryOver",
     "c.spent = before.spent < c.budget ? before.spent : c.budget;", "c.spent = 0;", "policy/PolicyInstall.sol"),
    # a total over the mandate's life beside its budget per period (#470)
    ("token-total-passed", "BudgetProof.check_total_token_twoPeriods", "_tokenSpent",
     "if (all > w.total) return type(uint256).max;", "if (all > uint256(w.total) + 1) return type(uint256).max;",
     "policy/PolicyLedger.sol"),
    ("token-total-booked-short", "BudgetProof.check_total_token_twoPeriods", "_tokenSpent",
     "w.totalSpent = uint128(all);", "w.totalSpent = uint128(all - amount / 2);", "policy/PolicyLedger.sol"),
    ("native-total-passed", "BudgetProof.check_total_native_twoPeriods", "checkUserOpPolicy",
     "if (all > c.total) return SIG_VALIDATION_FAILED_UINT;", "if (all > c.total + 1) return SIG_VALIDATION_FAILED_UINT;"),
    ("native-total-booked-short", "BudgetProof.check_total_native_twoPeriods", "checkUserOpPolicy",
     "c.totalSpent = uint128(all);", "c.totalSpent = uint128(all - charged / 2);"),
    ("carried-token-total-ignored", "BudgetProof.check_total_carried_token", "_installTotal",
     "w.totalSpent = carried < total ? uint128(carried) : total;", "w.totalSpent = 0;", "policy/PolicyInstall.sol"),
    ("carried-native-total-ignored", "BudgetProof.check_total_carried_native", "_installTotals",
     "c.totalSpent = before.totalSpent < native ? uint128(before.totalSpent) : native;", "c.totalSpent = 0;", "policy/PolicyInstall.sol"),
    # the gas the account pays out of its own deposit, charged to the native budget (#663)
    ("gas-not-charged", "BudgetProof.check_nativeTransfer_gasCharged", "checkUserOpPolicy",
     "if (userOp.paymasterAndData.length == 0) charged += _maxGasCost(userOp);",
     "if (false) charged += _maxGasCost(userOp);"),
    ("pre-verification-gas-not-counted", "BudgetProof.check_nativeTransfer_gasCharged", "_maxGasCost",
     "uint256 gas = (limits >> 128) + uint128(limits) + userOp.preVerificationGas;",
     "uint256 gas = (limits >> 128) + uint128(limits);"),
    ("gas-not-priced", "BudgetProof.check_nativeTransfer_gasCharged", "_maxGasCost",
     "return gas * uint128(uint256(userOp.gasFees));", "return gas;"),
    ("call-gas-limit-read-as-verification", "BudgetProof.check_nativeTransfer_gasCharged", "_maxGasCost",
     "uint256 gas = (limits >> 128) + uint128(limits) + userOp.preVerificationGas;",
     "uint256 gas = (limits >> 128) + (limits >> 128) + userOp.preVerificationGas;"),
    # a budget per period: a count is of the period the operation names, and no earlier one is admitted (#663)
    ("period-not-marked", "BudgetProof.check_period_native_sameDay", "_enterPeriod",
     "c.periodSeen = uint48(seen);", ""),
    ("period-not-turned", "BudgetProof.check_period_native_nextDay", "_enterPeriod",
     "c.spent = 0;", ""),
    ("earlier-period-admitted", "BudgetProof.check_period_native_noEarlierDay", "_enterPeriod",
     "if (seen < c.periodSeen) return (false, 0, 0);", "if (false) return (false, 0, 0);"),
    ("token-period-not-marked", "BudgetProof.check_period_token_sameDay", "_tokenSpent",
     "t.seen = uint48(seen);", "", "policy/PolicyLedger.sol"),
    ("token-count-not-turned", "BudgetProof.check_period_token_nextDay", "_tokenSpent",
     "t.spent = 0;", "", "policy/PolicyLedger.sol"),
    # an x402 authorization in the native token's ERC-20 face: what its
    # registration charges, and what its reclaim gives back, when, and once (#568)
    ("face-charge-not-native", "NativeFaceProof.check_register_oneOp", "checkUserOpPolicy",
     "if (face) value += _faceMoved(m);", "if (false) value += _faceMoved(m);"),
    ("face-refund-not-native", "NativeFaceProof.check_reclaim_exactlyOnce", "_giveBack",
     "if (face.token == token) {", "if (false) {", "policy/PolicyRecords.sol"),
    ("face-refund-short", "NativeFaceProof.check_scale_noDecimals", "_giveBack",
     "uint256 native = part * 10 ** face.shift;", "uint256 native = part * 10 ** face.shift / 2;",
     "policy/PolicyRecords.sol"),
    ("face-total-refund-short", "NativeFaceProof.check_scale_noDecimals", "_giveBack",
     "uint256 native = value * 10 ** face.shift;", "uint256 native = value * 10 ** face.shift / 2;",
     "policy/PolicyRecords.sol"),
    ("reclaimed-twice", "NativeFaceProof.check_reclaim_exactlyOnce", "_refund",
     "delete _store().x402[key][msg.sender];", "", "policy/PolicyRecords.sol"),
    ("reclaimed-while-live", "NativeFaceProof.check_reclaim_live", "x402Reclaim",
     "if (block.timestamp < validBefore) revert X402StillLive();", "if (false) revert X402StillLive();",
     "policy/PolicyRecords.sol"),
    ("reclaimed-though-settled", "NativeFaceProof.check_reclaim_settled", "x402Reclaim",
     "if (IERC3009State(token).authorizationState(msg.sender, nonce)) revert X402Settled();", "if (false) revert X402Settled();",
     "policy/PolicyRecords.sol"),
    ("earlier-period-refunded", "NativeFaceProof.check_reclaim_earlierPeriod", "_giveBack",
     "if (chargedIn == c.periodSeen) {", "if (true) {", "policy/PolicyRecords.sol"),
    ("native-total-not-refunded", "NativeFaceProof.check_reclaim_carriedTotals", "_giveBack",
     "if (c.hasTotal) {", "if (false) {", "policy/PolicyRecords.sol"),
    # the validator of the owner's or the agent's key (#663, item C)
    ("p256-key-written-over", "P256ValidatorProof.check_install_once", "onInstall",
     "if (_isInitialized(msg.sender)) revert AlreadyInitialized(msg.sender);", "", "P256Validator.sol"),
    ("p256-install-longer-data", "P256ValidatorProof.check_install_length", "onInstall",
     "data.length != 64", "data.length < 64", "P256Validator.sol"),
    ("p256-key-off-the-curve", "P256ValidatorProof.check_install", "onInstall",
     "x == 0 || !P256Point.isOnCurve(x, y)", "x == 0", "P256Validator.sol"),
    ("p256-key-with-x-zero", "P256ValidatorProof.check_install_knownPoints", "onInstall",
     "x == 0 || !P256Point.isOnCurve(x, y)", "!P256Point.isOnCurve(x, y)", "P256Validator.sol"),
    ("p256-x-past-the-prime", "P256ValidatorProof.check_install_knownPoints", "isOnCurve",
     "x >= P || y >= P", "y >= P", "P256Point.sol"),
    ("p256-y-past-the-prime", "P256ValidatorProof.check_install_knownPoints", "isOnCurve",
     "x >= P || y >= P", "x >= P", "P256Point.sol"),
    ("p256-y-left-behind", "P256ValidatorProof.check_uninstall", "onUninstall",
     "delete publicKeys[msg.sender];", "delete publicKeys[msg.sender].x;", "P256Validator.sol"),
    ("p256-removed-without-key", "P256ValidatorProof.check_uninstall_withoutKey", "onUninstall",
     "if (!_isInitialized(msg.sender)) revert NotInitialized(msg.sender);", "", "P256Validator.sol"),
    ("p256-longer-signature", "P256ValidatorProof.check_signature_length", "_verify",
     "signature.length != 64", "signature.length < 64", "P256Validator.sol"),
    ("p256-no-key-asked-about", "P256ValidatorProof.check_noKey", "_verify",
     "if (key.x == 0) return false;", "", "P256Validator.sol"),
    ("p256-high-s-accepted", "P256ValidatorProof.check_validate", "_verify",
     "P256.verifySignature(", "P256.verifySignatureAllowMalleability(", "P256Validator.sol"),
    ("p256-r-and-s-swapped", "P256ValidatorProof.check_erc1271", "_verify",
     "(hash, r, s, key.x, key.y)", "(hash, s, r, key.x, key.y)", "P256Validator.sol"),
    ("p256-key-of-the-account-named", "P256ValidatorProof.check_isolation", "validateUserOp",
     "_verify(msg.sender, userOpHash, userOp.signature)", "_verify(userOp.sender, userOpHash, userOp.signature)",
     "P256Validator.sol"),
    # the signer of an agent's permission (#663, item C)
    ("signer-key-written-over", "P256SignerProof.check_install_once", "onInstall",
     "if (publicKeys[id][msg.sender].x != 0) revert AlreadyInitialized(msg.sender);", "", "P256Signer.sol"),
    ("signer-install-longer-data", "P256SignerProof.check_install_length", "onInstall",
     "data.length != 96", "data.length < 96", "P256Signer.sol"),
    ("signer-key-off-the-curve", "P256SignerProof.check_install", "onInstall",
     "x == 0 || !P256Point.isOnCurve(x, y)", "x == 0", "P256Signer.sol"),
    ("signer-key-with-x-zero", "P256SignerProof.check_install_knownPoints", "onInstall",
     "x == 0 || !P256Point.isOnCurve(x, y)", "!P256Point.isOnCurve(x, y)", "P256Signer.sol"),
    ("signer-not-counted", "P256SignerProof.check_twoPermissions", "onInstall",
     "usedIds[msg.sender]++;", "usedIds[msg.sender] = 1;", "P256Signer.sol"),
    ("signer-y-left-behind", "P256SignerProof.check_uninstall", "onUninstall",
     "delete publicKeys[id][msg.sender];", "delete publicKeys[id][msg.sender].x;", "P256Signer.sol"),
    ("signer-not-uncounted", "P256SignerProof.check_uninstall", "onUninstall",
     "usedIds[msg.sender]--;", "", "P256Signer.sol"),
    ("signer-removed-without-key", "P256SignerProof.check_uninstall_withoutKey", "onUninstall",
     "if (publicKeys[id][msg.sender].x == 0) revert NotInitialized(msg.sender);", "", "P256Signer.sol"),
    ("signer-longer-signature", "P256SignerProof.check_signature_length", "_verify",
     "signature.length != 64", "signature.length < 64", "P256Signer.sol"),
    ("signer-no-key-asked-about", "P256SignerProof.check_noKey", "_verify",
     "if (key.x == 0) return false;", "", "P256Signer.sol"),
    ("signer-high-s-accepted", "P256SignerProof.check_operation", "_verify",
     "P256.verifySignature(", "P256.verifySignatureAllowMalleability(", "P256Signer.sol"),
    ("signer-r-and-s-swapped", "P256SignerProof.check_erc1271", "_verify",
     "(hash, r, s, key.x, key.y)", "(hash, s, r, key.x, key.y)", "P256Signer.sol"),
    ("signer-key-of-the-account-named", "P256SignerProof.check_isolation", "checkUserOpSignature",
     "_verify(id, msg.sender, userOpHash, userOp.signature)", "_verify(id, userOp.sender, userOpHash, userOp.signature)", "P256Signer.sol"),
    # the recovery key behind a delay (#663, item C)
    ("timelock-key-written-over", "TimelockProof.check_install_once", "onInstall",
     "if (_isInitialized(msg.sender)) revert AlreadyInitialized(msg.sender);", "", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-install-longer-data", "TimelockProof.check_install_length", "onInstall",
     "data.length != 96", "data.length < 96", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-key-off-the-curve", "TimelockProof.check_install", "onInstall",
     "x == 0 || !P256Point.isOnCurve(x, y)", "x == 0", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-key-with-x-zero", "TimelockProof.check_install_knownPoints", "onInstall",
     "x == 0 || !P256Point.isOnCurve(x, y)", "!P256Point.isOnCurve(x, y)", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-delay-too-short", "TimelockProof.check_takeover_afterDelay", "onInstall",
     "delay < MIN_DELAY || delay > MAX_DELAY", "delay > MAX_DELAY", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-delay-too-long", "TimelockProof.check_takeover_afterDelay", "onInstall",
     "delay < MIN_DELAY || delay > MAX_DELAY", "delay < MIN_DELAY", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-start-left-behind", "TimelockProof.check_uninstall", "onUninstall",
     "delete _recoveries[msg.sender];", "delete _recoveries[msg.sender].x;", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-removed-without-key", "TimelockProof.check_uninstall_withoutKey", "onUninstall",
     "if (!_isInitialized(msg.sender)) revert NotInitialized(msg.sender);", "", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-started-over", "TimelockProof.check_start", "start",
     "if (readyAt != 0 && block.timestamp <= readyAt + WINDOW) revert AlreadyStarted(readyAt);", "", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-start-unsigned", "TimelockProof.check_isolation", "start",
     "if (!_verify(account, startHash(account), signature)) revert InvalidStart();", "", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-start-by-the-account-alone", "TimelockProof.check_start_byAnyone", "start",
     "starts[account]++;", "if (msg.sender != account) revert InvalidStart(); starts[account]++;", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-start-not-counted", "TimelockProof.check_start_onceForASignature", "start",
     "starts[account]++;", "", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-start-without-delay", "TimelockProof.check_takeover_afterDelay", "start",
     "uint48(block.timestamp) + recovery_.delay", "uint48(block.timestamp)", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-start-for-any-account", "TimelockProof.check_startHash", "startHash",
     "address(this), account, starts[account]", "address(this), starts[account]", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-takeover-any-call", "TimelockProof.check_takeover_otherCall", "validateUserOp",
     "if (keccak256(userOp.callData) != keccak256(takeover)) return SIG_VALIDATION_FAILED_UINT;", "", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-takeover-without-start", "TimelockProof.check_takeover", "validateUserOp",
     "if (readyAt == 0) return SIG_VALIDATION_FAILED_UINT;", "", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-takeover-at-once", "TimelockProof.check_takeover", "validateUserOp",
     "ValidAfter.wrap(readyAt)", "ValidAfter.wrap(0)", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-takeover-for-ever", "TimelockProof.check_takeover", "validateUserOp",
     "ValidUntil.wrap(readyAt + WINDOW)", "ValidUntil.wrap(0)", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-root-keeps-start", "TimelockProof.check_root", "validateUserOp",
     "if (readyAt != 0) recovery_.readyAt = 0;", "", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-longer-signature", "TimelockProof.check_signature_length", "_verify",
     "signature.length != 64", "signature.length < 64", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-no-key-asked-about", "TimelockProof.check_noKey", "_verify",
     "if (x == 0) return false;", "", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-high-s-accepted", "TimelockProof.check_root", "_verify",
     "P256.verifySignature(", "P256.verifySignatureAllowMalleability(", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-key-of-the-account-named", "TimelockProof.check_isolation", "validateUserOp",
     "_verify(msg.sender, userOpHash, userOp.signature)", "_verify(userOp.sender, userOpHash, userOp.signature)", "TimelockedP256RecoveryValidator.sol"),
    ("timelock-answers-erc1271", "TimelockProof.check_erc1271", "isValidSignatureWithSender",
     "return ERC1271_INVALID;", "return 0x1626ba7e;", "TimelockedP256RecoveryValidator.sol"),
    # the recovery key without a delay: P256Validator, but for this (#663, item C)
    ("recovery-answers-erc1271", "P256RecoveryProof.check_erc1271", "isValidSignatureWithSender",
     "return ERC1271_INVALID;", "return 0x1626ba7e;", "P256RecoveryValidator.sol"),
    # and what it signs before it is the account's root: the takeover to itself, byte for byte (#816)
    ("recovery-takeover-any-call", "P256RecoveryProof.check_takeover_otherCall", "validateUserOp",
     "return keccak256(userOp.callData) == keccak256(takeover) ? SIG_VALIDATION_SUCCESS_UINT : SIG_VALIDATION_FAILED_UINT;",
     "return takeover.length != 0 ? SIG_VALIDATION_SUCCESS_UINT : SIG_VALIDATION_FAILED_UINT;", "P256RecoveryValidator.sol"),
    ("recovery-takeover-unsigned", "P256RecoveryProof.check_takeover", "validateUserOp",
     "if (!_verify(msg.sender, userOpHash, userOp.signature)) return SIG_VALIDATION_FAILED_UINT;", "", "P256RecoveryValidator.sol"),
    ("recovery-root-signs-the-takeover-alone", "P256RecoveryProof.check_validate", "validateUserOp",
     "if (IKernelRoot(msg.sender).rootValidator() == id) return SIG_VALIDATION_SUCCESS_UINT;", "", "P256RecoveryValidator.sol"),
    ("recovery-key-of-the-account-named", "P256RecoveryProof.check_isolation", "validateUserOp",
     "_verify(msg.sender, userOpHash, userOp.signature)", "_verify(userOp.sender, userOpHash, userOp.signature)", "P256RecoveryValidator.sol"),
    # the gas sponsor (#663, item C); the last two are rules of the library it extends, taken away by an override
    ("paymaster-cap", "PaymasterProof.check_charge", "_validatePaymasterUserOp",
     "maxCost > s.maxPerOp || maxCost > s.remaining", "maxCost > s.remaining", "WhitelistPaymaster.sol"),
    ("paymaster-budget-reverts", "PaymasterProof.check_charge", "_validatePaymasterUserOp",
     "maxCost > s.maxPerOp || maxCost > s.remaining", "maxCost > s.maxPerOp", "WhitelistPaymaster.sol"),
    ("paymaster-not-charged", "PaymasterProof.check_charge_twoOps", "_validatePaymasterUserOp",
     "s.remaining -= uint128(maxCost);", "", "WhitelistPaymaster.sol"),
    ("paymaster-budget-for-all", "PaymasterProof.check_isolation", "_validatePaymasterUserOp",
     "sponsorships[userOp.sender]", "sponsorships[address(0)]", "WhitelistPaymaster.sol"),
    ("paymaster-asks-for-postop", "PaymasterProof.check_charge", "_validatePaymasterUserOp",
     'return ("", SIG_VALIDATION_SUCCESS);', 'return ("x", SIG_VALIDATION_SUCCESS);', "WhitelistPaymaster.sol"),
    ("paymaster-listed-by-anyone", "PaymasterProof.check_setSponsored", "setSponsored",
     "external onlyOwner", "external", "WhitelistPaymaster.sol"),
    ("paymaster-budget-added", "PaymasterProof.check_setSponsored", "setSponsored",
     "Sponsorship(budget, maxPerOp)", "Sponsorship(sponsorships[account].remaining + budget, maxPerOp)", "WhitelistPaymaster.sol"),
    ("paymaster-judges-for-anyone", "PaymasterProof.check_onlyEntryPoint", "sponsored",
     "return sponsorships[account].remaining > 0;", "return sponsorships[account].remaining > 0; } function _requireFromEntryPoint() internal pure override {", "WhitelistPaymaster.sol"),
    ("paymaster-owner-not-asked", "PaymasterProof.check_onlyOwner", "sponsored",
     "return sponsorships[account].remaining > 0;", "return sponsorships[account].remaining > 0; } function _checkOwner() internal pure override {", "WhitelistPaymaster.sol"),
    # the validator of vouchers (#663, item C): each condition of a yes, and what it is beside that
    ("voucher-not-installed", "VoucherProof.check_voucher", "_live",
     "address(c.hook) != address(0) && ", "", "VoucherValidator.sol"),
    ("voucher-invalidated-permission", "VoucherProof.check_voucher", "_live",
     " && c.nonce >= ValidationManager(account).validNonceFrom()", "", "VoucherValidator.sol"),
    ("voucher-any-signer", "VoucherProof.check_voucher", "_ours",
     "if (address(c.signer) != address(SIGNER)) return false;", "", "VoucherValidator.sol"),
    ("voucher-any-policy", "VoucherProof.check_voucher", "_ours",
     "if (address(policy) == address(POLICY)) return true;", "if (address(policy) != address(0)) return true;", "VoucherValidator.sol"),
    ("voucher-after-the-end", "VoucherProof.check_voucher", "_open",
     "block.timestamp > validUntil || ", "", "VoucherValidator.sol"),
    ("voucher-before-the-start", "VoucherProof.check_voucher", "_open",
     " || block.timestamp < validAfter", "", "VoucherValidator.sol"),
    ("voucher-other-code", "VoucherProof.check_voucher", "_open",
     " && decoder.codehash == code", "", "VoucherValidator.sol"),
    ("voucher-paused", "VoucherProof.check_voucher", "_open",
     " && !POLICY.paused(account, id, decoder)", "", "VoucherValidator.sol"),
    ("voucher-hash-not-held", "VoucherProof.check_voucher", "_covered",
     "_wrapped(account, digest) == hash && ", "", "VoucherValidator.sol"),
    ("voucher-above-the-charge", "VoucherProof.check_voucher", "_charged",
     " && amount <= sum", "", "VoucherValidator.sol"),
    ("voucher-other-token", "VoucherProof.check_voucher", "_charged",
     "if (p.token != token) return false;", "", "VoucherValidator.sol"),
    ("voucher-not-signed", "VoucherProof.check_voucher", "_signed",
     "return P256.verifySignature(hash, bytes32(rs[0:32]), bytes32(rs[32:64]), x, y);", "return true;", "VoucherValidator.sol"),
    ("voucher-no-key", "VoucherProof.check_voucher", "_signed",
     "if (x == 0) return false;", "", "VoucherValidator.sol"),
    ("voucher-deposit-twice", "VoucherProof.check_deposits", "_charged",
     "if (paid[i] <= last) return false;", "if (paid[i] < last) return false;", "VoucherValidator.sol"),
    ("voucher-last-deposit-alone", "VoucherProof.check_deposits", "_charged",
     "sum += p.value;", "sum = p.value;", "VoucherValidator.sol"),
    ("voucher-of-nothing", "VoucherProof.check_noDeposit", "_charged",
     "return paid.length != 0 && amount <= sum;", "return amount <= sum;", "VoucherValidator.sol"),
    ("voucher-first-policy-alone", "VoucherProof.check_twoPolicies", "_ours",
     "i < c.policyData.length", "i < 1", "VoucherValidator.sol"),
    ("voucher-no-venue", "VoucherProof.check_noVenue", "_open",
     "code != bytes32(0) && ", "", "VoucherValidator.sol"),
    ("voucher-short", "VoucherProof.check_short", "isValidSignatureWithSender",
     "if (data.length < HEAD_LENGTH) return ERC1271_INVALID;", "", "VoucherValidator.sol"),
    ("voucher-passes-an-operation", "VoucherProof.check_operation", "validateUserOp",
     "return SIG_VALIDATION_FAILED_UINT;", "return 0;", "VoucherValidator.sol"),
    ("voucher-any-module-type", "VoucherProof.check_module", "isModuleType",
     "typeId == MODULE_TYPE_VALIDATOR", "typeId != 0", "VoucherValidator.sol"),
    ("voucher-installed-always", "VoucherProof.check_module", "isInitialized",
     "return _live(account, ValidatorLib.validatorToIdentifier(this));", "return true;", "VoucherValidator.sol"),
    # the decoder of payment channels (#663, item C): what a deposit, a withdrawal and a voucher are
    ("channel-another-payer", "ChannelDecoderProof.check_deposit", "judge",
     "if (d.channel.payer != account) revert PayerIsNotTheAccount(d.channel.payer);", "", "venues/X402ChannelDecoder.sol"),
    ("channel-another-key", "ChannelDecoderProof.check_deposit", "judge",
     "if (d.channel.payerAuthorizer != address(0)) revert PayerAuthorizerNamed(d.channel.payerAuthorizer);", "", "venues/X402ChannelDecoder.sol"),
    ("channel-another-token", "ChannelDecoderProof.check_deposit", "judge",
     "if (d.channel.token != token) revert AnotherToken(d.channel.token);", "", "venues/X402ChannelDecoder.sol"),
    ("channel-another-receiver", "ChannelDecoderProof.check_deposit", "judge",
     "if (!_listed(c.receivers, d.channel.receiver)) revert ReceiverNotListed(d.channel.receiver);", "", "venues/X402ChannelDecoder.sol"),
    ("channel-receiver-zero", "ChannelDecoderProof.check_deposit", "_listed",
     "if (who == address(0)) return false;", "", "venues/X402ChannelDecoder.sol"),
    ("channel-long-delay", "ChannelDecoderProof.check_deposit", "judge",
     "if (d.channel.withdrawDelay > c.maxWithdrawDelay) revert WithdrawDelayTooLong(d.channel.withdrawDelay);", "", "venues/X402ChannelDecoder.sol"),
    ("channel-over-at-once", "ChannelDecoderProof.check_deposit", "judge",
     "if (d.validBefore < 2) revert AlreadyOver();", "", "venues/X402ChannelDecoder.sol"),
    ("channel-long-life", "ChannelDecoderProof.check_deposit", "judge",
     "d.validBefore > c.maxLife ? d.validBefore - c.maxLife : 0", "0", "venues/X402ChannelDecoder.sol"),
    ("channel-one-second-more", "ChannelDecoderProof.check_deposit", "judge",
     "d.validBefore - 1)", "d.validBefore)", "venues/X402ChannelDecoder.sol"),
    ("channel-charges-nothing", "ChannelDecoderProof.check_deposit", "judge",
     "(token, d.amount, ", "(token, 0, ", "venues/X402ChannelDecoder.sol"),
    ("channel-deposit-of-any-channel", "ChannelDecoderProof.check_deposit", "judge",
     "_nonce(_channelId(ESCROW_DOMAIN, d.channel), d.salt)", "_nonce(bytes32(0), d.salt)", "venues/X402ChannelDecoder.sol"),
    ("channel-deposit-to-the-escrow", "ChannelDecoderProof.check_deposit", "_paid",
     "spender,", "venue,", "venues/X402ChannelDecoder.sol"),
    ("channel-long-list", "ChannelDecoderProof.check_deposit_longList", "_listed",
     "if (list.length > MAX_LISTED) revert InvalidConfig();", "", "venues/X402ChannelDecoder.sol"),
    ("channel-withdrawal-of-another", "ChannelDecoderProof.check_withdrawal", "_withdrawal",
     "if (payer != account) revert PayerIsNotTheAccount(payer);", "", "venues/X402ChannelDecoder.sol"),
    ("channel-any-call", "ChannelDecoderProof.check_otherCalls", "_withdrawal",
     "} else {\n            revert NotAnOrder();", "} else {\n            payer = account;", "venues/X402ChannelDecoder.sol"),
    ("channel-call-with-more", "ChannelDecoderProof.check_otherCalls", "_withdrawal",
     " && order.length == FINALIZE_LENGTH", " && order.length >= FINALIZE_LENGTH", "venues/X402ChannelDecoder.sol"),
    ("channel-voucher-of-any-amount", "ChannelDecoderProof.check_voucher", "voucher",
     "_voucher(ESCROW_DOMAIN, channel, uint128(amount))", "_voucher(ESCROW_DOMAIN, channel, type(uint128).max)", "venues/X402ChannelDecoder.sol"),
    ("channel-first-entry-alone", "ChannelDecoderProof.check_voucher", "voucher",
     "deposits[i * ENTRY_LENGTH:(i + 1) * ENTRY_LENGTH]", "deposits[0:ENTRY_LENGTH]", "venues/X402ChannelDecoder.sol"),
    ("channel-voucher-amount-cut", "ChannelDecoderProof.check_voucher_form", "voucher",
     "if (amount > type(uint128).max) revert NotAnOrder();", "", "venues/X402ChannelDecoder.sol"),
    ("channel-uneven-entries", "ChannelDecoderProof.check_voucher_form", "voucher",
     " || deposits.length % ENTRY_LENGTH != 0", "", "venues/X402ChannelDecoder.sol"),
    ("channel-many-entries", "ChannelDecoderProof.check_voucher_form", "voucher",
     "deposits.length > MAX_DEPOSITS * ENTRY_LENGTH || ", "", "venues/X402ChannelDecoder.sol"),
    ("channel-used-deposit", "ChannelDecoderProof.check_untouched", "untouched",
     "return !IERC3009Token(token)", "return IERC3009Token(token)", "venues/X402ChannelDecoder.sol"),
    ("channel-call-untouched", "ChannelDecoderProof.check_untouched", "untouched",
     "return false;", "return true;", "venues/X402ChannelDecoder.sol"),
    ("channel-config-no-life", "ChannelDecoderProof.check_config", "checkConfig",
     "c.maxLife == 0 || ", "", "venues/X402ChannelDecoder.sol"),
    ("channel-config-short-delay", "ChannelDecoderProof.check_config", "checkConfig",
     "c.maxWithdrawDelay < SHORTEST_DELAY || ", "", "venues/X402ChannelDecoder.sol"),
    ("channel-config-long-delay", "ChannelDecoderProof.check_config", "checkConfig",
     " || c.maxWithdrawDelay > LONGEST_DELAY", "", "venues/X402ChannelDecoder.sol"),
    ("channel-config-receiver-zero", "ChannelDecoderProof.check_config", "checkConfig",
     "if (c.receivers[i] == address(0)) revert InvalidConfig();", "", "venues/X402ChannelDecoder.sol"),
    ("channel-config-receiver-twice", "ChannelDecoderProof.check_config", "checkConfig",
     "if (c.receivers[j] == c.receivers[i]) revert InvalidConfig();", "", "venues/X402ChannelDecoder.sol"),
    ("channel-config-no-receiver", "ChannelDecoderProof.check_config_length", "checkConfig",
     "c.receivers.length == 0 || ", "", "venues/X402ChannelDecoder.sol"),
    ("channel-config-many-receivers", "ChannelDecoderProof.check_config_length", "checkConfig",
     " || c.receivers.length > MAX_LISTED", "", "venues/X402ChannelDecoder.sol"),
]


def function_body(source, name):
    """The span of `function <name>(` up to the next function or the end."""
    starts = [m.start() for m in re.finditer(r"\n    function " + re.escape(name) + r"\(", source)]
    if len(starts) != 1:
        sys.exit(f"function {name}: found {len(starts)} times, expected once")
    nxt = source.find("\n    function ", starts[0] + 1)
    return starts[0], (len(source) if nxt == -1 else nxt)


def main():
    if sys.argv[1:] == ["--list"]:
        print("\n".join(b[0] for b in BREAKS))
        return
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    name, path = sys.argv[1:]
    match = [b for b in BREAKS if b[0] == name]
    if not match:
        sys.exit(f"no break named {name}")
    _, proof, function, code, broken = match[0][:5]
    if len(match[0]) > 5:
        path = os.path.join(os.path.dirname(path), match[0][5])
    source = open(path).read()
    start, end = function_body(source, function)
    body = source[start:end]
    if body.count(code) != 1:
        sys.exit(f"{name}: `{code}` found {body.count(code)} times in {function}, expected once")
    open(path, "w").write(source[:start] + body.replace(code, broken, 1) + source[end:])
    print(proof)


if __name__ == "__main__":
    main()
