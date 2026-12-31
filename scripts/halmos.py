#!/usr/bin/env python3
"""The proofs of the contracts under Halmos (docs/FUZZING.md, "The same proofs under Halmos"), in minutes.

    scripts/halmos.py [--loop N]      # HALMOS names the program, `halmos` by default; JOBS how many run at once, 4 by default

The harnesses are those Kontrol proves in .github/workflows/kontrol.yml. Required here:
- every `check_` function of BudgetProof, VenueCallProof, PayeeProof, NativeFaceProof, SafeFaithfulProof,
  P256ValidatorProof, P256SignerProof, TimelockProof, P256RecoveryProof, PaymasterProof, VoucherProof and
  ChannelDecoderProof passes;
- each rule broken alone, in a copy of the contracts (scripts/kontrol-break.py), fails its proof with a counterexample;
- both witnesses of PayeeWitness do too: transfers are accepted in the search, so check_payee_listed is about them;
- both of NativeFaceWitness: a registration is accepted and a reclaim succeeds in the search (#568);
- and the three of SafeFaithfulWitness: a Safe transaction the policy accepted executes in the search (#663).
A run that ends in anything else (a timeout, an instruction Halmos does not know, every path reverting) is a failure.
So is a pass with a loop cut at the bound: Halmos only warns of it, and has not looked at every path.
"""
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONTRACTS = ROOT / "contracts"
BREAK = ROOT / "scripts" / "kontrol-break.py"
DEPLOYED = ROOT / "scripts" / "deployed-code.py"
PROOFS = ["BudgetProof", "VenueCallProof", "PayeeProof", "NativeFaceProof", "SafeFaithfulProof",
          "P256ValidatorProof", "P256SignerProof", "TimelockProof", "P256RecoveryProof",
          "PaymasterProof", "VoucherProof", "ChannelDecoderProof"]
WITNESSES = ["PayeeWitness", "NativeFaceWitness", "SafeFaithfulWitness"]
PASSED, COUNTEREXAMPLE = 0, 1  # halmos: Exitcode
# where a counterexample is wanted, Halmos stops at the first it calls valid: the queries left may never be answered
TO_REFUTE = "--early-exit"


def checks(contract):
    """The names of the `check_` functions a harness has: a proof's, those of the proof it extends among them; a witness's own."""
    text = (CONTRACTS / "test" / f"{contract}.t.sol").read_text()
    parent = contract in PROOFS and re.search(rf"^contract {contract} is (\w+Proof)\b", text, re.M)
    return set(re.findall(r"^\s*function (check_\w+)", text, re.M)) | (checks(parent[1]) if parent else set())


def project(at):
    """The contracts and the harnesses alone: with the whole suite the build takes far longer."""
    (at / "test").mkdir(parents=True)
    shutil.copytree(CONTRACTS / "src", at / "src")
    shutil.copy(CONTRACTS / "foundry.toml", at)
    (at / "lib").symlink_to(CONTRACTS / "lib")
    for name in [f"{c}.t.sol" for c in [*PROOFS, *WITNESSES]] + ["ShapedMandate.sol", "PolicyParts.sol", "P256ProofBase.sol", "Deployed.sol"]:
        shutil.copy(CONTRACTS / "test" / name, at / "test")
    return at


def deployed_code(at):
    """The proofs are of the bytecode that is deployed: a harness makes the policy from it, a break in it included."""
    done = subprocess.run([sys.executable, str(DEPLOYED), str(at)], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    if done.returncode:
        sys.exit(done.stdout)
    return at


def run(at, contract, loop, only="check_", *more):
    """Halmos on one harness: what it says of each function, by name, and its output."""
    out = at / f"{contract}.json"
    done = subprocess.run(
        [os.environ.get("HALMOS", "halmos"), "--contract", contract, "--match-test", f"^{only}", "--loop", str(loop),
         "--solver", "z3", "--solver-threads", "1", "--no-status", "--json-output", str(out),
         # a timeout fails the run: Halmos's own 60 s for a query is too near what the slowest needs on a CI machine
         "--solver-timeout-assertion", "5m", *more],
        # forge would turn `new X()` in a test into `vm.deployCode`, which Halmos does not know
        cwd=at, env={**os.environ, "FOUNDRY_DYNAMIC_TEST_LINKING": "false"},
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    found = json.loads(out.read_text())["test_results"] if out.exists() else {}
    return {t["name"].split("(")[0]: t for tests in found.values() for t in tests}, done.stdout


def passed(t):
    return t["exitcode"] == PASSED and t["num_bounded_loops"] == 0


def refuted(t):
    return t["exitcode"] == COUNTEREXAMPLE and any(m["is_valid"] for m in t["models"])


def judge(what, results, expected, holds, output):
    """Print one line, and Halmos's own output when it is not as it must be."""
    wrong = sorted(n for n in expected if n not in results or not holds(results[n]))
    ok = bool(expected) and not wrong
    print(f"{'ok  ' if ok else 'FAIL'} {what}" + ("" if ok else f": {', '.join(wrong) or 'nothing to prove'}\n{output}"), flush=True)
    return ok


def main():
    args = sys.argv[1:]
    if args and not (len(args) == 2 and args[0] == "--loop" and args[1].isdigit()):
        sys.exit(__doc__)
    loop = int(args[1]) if args else 4
    breaks = subprocess.run([sys.executable, str(BREAK), "--list"], check=True, capture_output=True, text=True).stdout.split()

    with tempfile.TemporaryDirectory() as tmp:
        def prove(contract):
            results, output = run(deployed_code(project(Path(tmp, contract))), contract, loop)
            return judge(f"{contract}: {len(checks(contract))} proofs pass", results, checks(contract), passed, output)

        def witness(contract):
            results, output = run(deployed_code(project(Path(tmp, contract))), contract, loop, "check_witness_", TO_REFUTE)
            return judge(f"{contract}: what its proofs are about is reached", results, checks(contract), refuted, output)

        def bite(name):
            at = project(Path(tmp, name))
            applied = subprocess.run([sys.executable, str(BREAK), name, str(at / "src" / "AgentPolicy.sol")], capture_output=True, text=True)
            if applied.returncode:
                print(f"FAIL {name}: not applied: {applied.stderr}", flush=True)
                return False
            contract, proof = applied.stdout.strip().split(".")
            results, output = run(deployed_code(at), contract, loop, f"{proof}\\(", TO_REFUTE)
            return judge(f"{name} broken: {proof} fails", results, {proof}, refuted, output)

        with ThreadPoolExecutor(int(os.environ.get("JOBS", "4"))) as pool:
            jobs = [pool.submit(prove, c) for c in PROOFS] + [pool.submit(witness, w) for w in WITNESSES] + [pool.submit(bite, b) for b in breaks]
            verdicts = [j.result() for j in jobs]
    print(f"{sum(verdicts)} of {len(verdicts)} as they must be: {len(PROOFS)} harnesses, the witnesses, {len(breaks)} breaks")
    sys.exit(0 if all(verdicts) and breaks else 1)


if __name__ == "__main__":
    main()
