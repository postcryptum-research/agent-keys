#!/usr/bin/env python3
"""The replay of the accounting model's histories on the policy, and each rule of the ledger broken under it.

    scripts/replay-breaks.py      # JOBS how many run at once, 4 by default

contracts/test/AccountingReplay.t.sol makes every step of
contracts/test/vectors/accounting-histories.txt on the policy and holds the
contract to what the model answers (docs/ACCOUNTING_MODEL.md, "The replay").
Required here:
- the replay passes on the policy as it is;
- with each rule of the ledger broken alone, in a copy of the policy
  (scripts/kontrol-break.py), the replay fails by the model's answers alone: a
  history of the corpus reaches that rule, and the contract's state differs
  there from the model's.
Each break's line also says whether the rules the test states itself, without
the model, fail too; the breaks they miss are named in BY_THE_MODEL_ONLY.
A break that the corpus does not reach is named in OUTSIDE with the reason, and
one of another contract than the policy begins with one of NOT_THE_POLICY, so that a
break added to scripts/kontrol-break.py is either caught by the replay or named
here. A copy that does not build is a failure, not a break caught.
"""
import os
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONTRACTS = ROOT / "contracts"
BREAK = ROOT / "scripts" / "kontrol-break.py"
REPLAY = "AccountingReplayTest"
# The breaks of rules that no history reaches: the corpus moves value, tokens
# and x402 authorizations through the account's own batch, to one listed payee,
# and pays into one venue from an approval it withdraws, by the call its
# registration names.
OUTSIDE = {
    "safe-inner-value": "no call through a Safe",
    "safe-tx-gas-not-held": "no call through a Safe",
    "safe-gas-price-not-held": "no call through a Safe",
    "multisend-legs-summed": "no MultiSend",
    "allowance-left-open": "every approval is the venue's, and is withdrawn in its operation",
    "venue-call-value-counted": "the venue's call carries no value",
    "venue-call-price-capped": "no priced order: the venue's call takes the approval, which is charged as the approval",
    "venue-call-is-the-registered-one": "every call at the venue is the one its registration named",
    "venue-call-registration-alone": "every registration at the venue is followed by its call",
    "payee-list-ignored": "every transfer goes to the listed payee",
    "payee-high-bits-ignored": "every transfer goes to the listed payee",
    "pre-verification-gas-not-counted": "the gas an operation pays for is its call gas limit alone, at 1 wei",
    "gas-not-priced": "every operation pays 1 wei per gas",
}
# The breaks of contracts that are not the policy: a P-256 module (P256Validator.sol and its kin) books
# nothing, the gas sponsor (WhitelistPaymaster.sol) keeps books of its own, and the validator of vouchers and
# the channels' decoder (VoucherValidator.sol, X402ChannelDecoder.sol) keep none.
NOT_THE_POLICY = ("p256-", "signer-", "timelock-", "recovery-", "paymaster-", "voucher-", "channel-")
# The breaks that only the model's answers notice: the rules the test states
# itself hold a carry to raising no count, and these lower one.
BY_THE_MODEL_ONLY = {
    "carried-token-count-ignored",
    "carried-native-count-ignored",
    "carried-token-total-ignored",
    "carried-native-total-ignored",
}


# Rules no proof over the code states, so that scripts/kontrol-break.py has no
# break for them: what is booked is announced (#702), and the payments into a
# venue and its refunds (4.12 of the specification), whose theorems are the
# model's. Each is a file of the policy, the text taken out and what is put in
# its place ("" takes a line out), and the replay fails on the copy.
NOT_PROVED = {
    "x402-not-announced": ("policy/PolicyRecords.sol",
                           "        emit X402Authorized(msg.sender, token, to, value, validAfter, validBefore, nonce);\n", ""),
    "funding-of-nothing-accepted": ("policy/PolicyRecords.sol",
                                    "        if (amount == 0) return false;\n", ""),
    "refund-count-gets-the-whole": ("policy/PolicyRecords.sol",
                                    "_giveBack(c, m, token, p.chargedIn, part, value);",
                                    "_giveBack(c, m, token, p.chargedIn, value, value);"),
    "refund-total-gets-the-part": ("policy/PolicyRecords.sol",
                                   "w.totalSpent = held > value ? uint128(held - value) : 0;",
                                   "w.totalSpent = held > part ? uint128(held - part) : 0;"),
    "refund-counted-in-any-period": ("policy/PolicyRecords.sol",
                                     "if (chargedIn == t.seen) t.spent -= uint128(part);",
                                     "t.spent -= uint128(part);"),
    "record-kept-over-installations": ("policy/PolicyRules.sol",
                                       "keccak256(abi.encode(m, what, token_))",
                                       "keccak256(abi.encode(what, token_))"),
}


def project(at):
    """The policy, the replay and its corpus alone: with the whole suite the build takes far longer."""
    (at / "test" / "vectors").mkdir(parents=True)
    shutil.copytree(CONTRACTS / "src", at / "src")
    shutil.copy(CONTRACTS / "foundry.toml", at)
    (at / "lib").symlink_to(CONTRACTS / "lib")
    for name in ["AccountingReplay.t.sol", "PolicyParts.sol", "Deployed.sol"]:
        shutil.copy(CONTRACTS / "test" / name, at / "test")
    shutil.copy(CONTRACTS / "test" / "vectors" / "accounting-histories.txt", at / "test" / "vectors")
    return at


def replay(at, hold="both"):
    """The replay in a project, held to the model's answers, to the test's own rules or to both:
    whether it built, how many tests passed and failed, and forge's output."""
    done = subprocess.run(
        ["forge", "test", "--evm-version", "osaka", "--match-contract", f"^{REPLAY}$"],
        cwd=at, env={**os.environ, "REPLAY_HOLD": hold}, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    out = done.stdout
    built = "Compiler run failed" not in out and "Suite result:" in out
    return built, out.count("\n[PASS]"), out.count("\n[FAIL"), out


def say(ok, what, output=""):
    print(f"{'ok  ' if ok else 'FAIL'} {what}" + ("" if ok else f"\n{output}"), flush=True)
    return ok


def main():
    if sys.argv[1:]:
        sys.exit(__doc__)
    listed = subprocess.run([sys.executable, str(BREAK), "--list"], check=True, capture_output=True, text=True).stdout.split()
    unknown = sorted(set(OUTSIDE) - set(listed))
    if unknown:
        sys.exit(f"named as outside the corpus, and not a break: {', '.join(unknown)}")
    breaks = [b for b in listed if b not in OUTSIDE and not b.startswith(NOT_THE_POLICY)] + list(NOT_PROVED)

    with tempfile.TemporaryDirectory() as tmp:
        # the policy as it is; its build is the start of every copy's
        base = project(Path(tmp, "unbroken"))
        built, passes, fails, output = replay(base)
        verdicts = [say(built and passes > 0 and fails == 0, f"the replay passes on the policy as it is: {passes} tests", output)]

        def bite(name):
            at = Path(tmp, name)
            shutil.copytree(base, at, symlinks=True)
            if name in NOT_PROVED:
                file, old, new = NOT_PROVED[name]
                source = (at / "src" / file).read_text()
                if source.count(old) != 1:
                    return say(False, f"{name}: not applied", f"the text is in {file} {source.count(old)} times")
                (at / "src" / file).write_text(source.replace(old, new))
            else:
                applied = subprocess.run([sys.executable, str(BREAK), name, str(at / "src" / "AgentPolicy.sol")], capture_output=True, text=True)
                if applied.returncode:
                    return say(False, f"{name}: not applied", applied.stderr)
            built, _, fails, output = replay(at, "model")
            first = next((line for line in output.splitlines() if line.startswith("[FAIL")), "")
            rules_built, _, rules_fail, rules_output = replay(at, "rules")
            if not rules_built or (rules_fail == 0) != (name in BY_THE_MODEL_ONLY):
                return say(False, f"{name} broken: the test's own rules {'fail' if rules_fail else 'pass'}, against BY_THE_MODEL_ONLY", rules_output)
            also = "the model's answer only" if name in BY_THE_MODEL_ONLY else "the model's answer, and the test's own rules"
            return say(built and fails > 0, f"{name} broken: the replay fails, by {also}: {first[7:first.find(': history')]}", output)

        if verdicts[0]:
            with ThreadPoolExecutor(int(os.environ.get("JOBS", "4"))) as pool:
                verdicts += list(pool.map(bite, breaks))
    for name in sorted(OUTSIDE):
        print(f"--   {name}: outside the corpus ({OUTSIDE[name]})")
    print(f"{sum(verdicts)} of {1 + len(breaks)} as they must be: the replay, {len(breaks)} breaks")
    sys.exit(0 if all(verdicts) and len(verdicts) == 1 + len(breaks) and breaks else 1)


if __name__ == "__main__":
    main()
