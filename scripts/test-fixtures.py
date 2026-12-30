#!/usr/bin/env python3
"""The contract code in the CLI's local-chain test fixtures is the current build.

    scripts/test-fixtures.py            # compare; exit 1 naming each entry that is behind the build
    scripts/test-fixtures.py --write    # rewrite the entries from the build

`signer/crates/agent-signer/tests/fixtures/chain-code.json` and
`trading-code.json` hold this project's contracts as bytecode, so that the
Rust tests need no Solidity toolchain. `hybrid-code.json` holds the two
modules of the hybrid experiment (`experimental/hybrid`, a Foundry project of
its own) that the CLI's test of a second key deploys. A change to a contract must reach them,
or the tests (the review-to-install differential among them) go on running an
earlier contract and pass. CI runs the comparison on every pull request.

Third-party code in the fixtures (the EntryPoint, Kernel, Safe, Solady's
verifier), read from a chain, is not touched.
"""
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "contracts" / "out"
FIXTURES = ROOT / "signer" / "crates" / "agent-signer" / "tests" / "fixtures"

# chain-code.json, `contracts.<key>.code`: runtime code, installed with anvil_setCode
RUNTIME = {
    "p256Validator": "P256Validator.sol/P256Validator",
    "p256RecoveryValidator": "P256RecoveryValidator.sol/P256RecoveryValidator",
    "timelockedP256RecoveryValidator": "TimelockedP256RecoveryValidator.sol/TimelockedP256RecoveryValidator",
    "p256Signer": "P256Signer.sol/P256Signer",
    "agentPolicy": "AgentPolicy.sol/AgentPolicy",
    "safeNonceAssert": "SafeNonceAssert.sol/SafeNonceAssert",
    "safeShapes": "SafeShapes.sol/SafeShapes",
    # AgentPolicy's three fixed parts (#251), each deployed on its own; the policy names them
    "policyInstall": "PolicyInstall.sol/PolicyInstall",
    "policyViews": "PolicyViews.sol/PolicyViews",
    "policyRecords": "PolicyRecords.sol/PolicyRecords",
    "demoCounter": "DemoCounter.sol/DemoCounter",
}
# runtime code has no constructor run: an immutable is written in by hand, the
# address of another contract of the fixture (its key) or a number.
# AgentPolicy's immutables are the SafeNonceAssert it is deployed with and its three parts.
# The recovery validator with a delay holds its least delay (#588): the local chain's
# instance is one for rehearsals, ten minutes, as each test network's is.
IMMUTABLES = {
    "agentPolicy": {
        "NONCE_ASSERT": "safeNonceAssert",
        "INSTALL": "policyInstall",
        "VIEWS": "policyViews",
        "RECORDS": "policyRecords",
    },
    "timelockedP256RecoveryValidator": {"MIN_DELAY": 600},
}
# chain-code.json, top level: the runtime code of a contract with other immutables, which a
# test puts in the place of the fixture's own. The validator as a chain that may hold value
# has it: no delay under one day.
VARIANTS = {
    "timelockedP256RecoveryValidatorOfOneDayCode": ("timelockedP256RecoveryValidator", {"MIN_DELAY": 86400}),
}
# creation code, by file and key
CREATION = {
    "chain-code.json": {
        "whitelistPaymasterInitCode": "WhitelistPaymaster.sol/WhitelistPaymaster",
        "mockUsdcInitCode": "AgentPermission.t.sol/MockUSDC",
        "usdcEventsStandInInitCode": "UsdcEventsStandIn.t.sol/UsdcEventsStandIn",
        "tokenPaymasterStandInInitCode": "TokenPaymasterStandIn.t.sol/TokenPaymasterStandIn",
        "usdcPaymasterStandInInitCode": "TokenPaymasterStandIn.t.sol/UsdcPaymasterStandIn",
    },
    "trading-code.json": {
        "agentPolicyInitCode": "AgentPolicy.sol/AgentPolicy",
        "cowSwapDecoderInitCode": "CowSwapDecoder.sol/CowSwapDecoder",
        "settlementInitCode": "Trading.t.sol/Settlement",
        "mockTokenInitCode": "AgentPermission.t.sol/MockToken",
        "oneInchLimitOrderDecoderInitCode": "OneInchLimitOrderDecoder.sol/OneInchLimitOrderDecoder",
        "routerStandInInitCode": "OneInchLimitOrderDecoder.t.sol/RouterStandIn",
        "relayerInitCode": "Trading.t.sol/Relayer",
        "swapRouter02DecoderInitCode": "SwapRouter02Decoder.sol/SwapRouter02Decoder",
        "swapRouterStandInInitCode": "SwapRouter02.t.sol/SwapRouterStandIn",
        "callRulesDecoderInitCode": "CallRulesDecoder.sol/CallRulesDecoder",
        "poolStandInInitCode": "CallRules.t.sol/PoolStandIn",
        "seaportBidDecoderInitCode": "SeaportBidDecoder.sol/SeaportBidDecoder",
        "seaportReadsStandInInitCode": "SeaportBidDecoder.t.sol/SeaportReadsStandIn",
        "conduitControllerStandInInitCode": "SeaportBidDecoder.t.sol/ConduitControllerStandIn",
        "mockNftInitCode": "SeaportTrading.t.sol/MockNft",
        "gatewayIntentDecoderInitCode": "GatewayIntentDecoder.sol/GatewayIntentDecoder",
        "gatewayWalletStandInInitCode": "GatewayIntentDecoder.t.sol/GatewayWalletStandIn",
        "gatewayMinterStandInInitCode": "GatewayMinterStandIn.t.sol/GatewayMinterStandIn",
        "jobEscrowDecoderInitCode": "JobEscrowDecoder.sol/JobEscrowDecoder",
        "jobEscrowStandInInitCode": "JobEscrow.t.sol/JobEscrowStandIn",
        "x402ChannelDecoderInitCode": "X402ChannelDecoder.sol/X402ChannelDecoder",
        "voucherValidatorInitCode": "VoucherValidator.sol/VoucherValidator",
        "channelEscrowStandInInitCode": "X402Channel.t.sol/ChannelEscrowStandIn",
        "collectorStandInInitCode": "X402Channel.t.sol/CollectorStandIn",
        "receivingTokenInitCode": "X402Channel.t.sol/ReceivingToken",
    },
}


# the hybrid experiment's modules, by file and key: built in experimental/hybrid
HYBRID_OUT = ROOT / "experimental" / "hybrid" / "out"
HYBRID = {
    "hybrid-code.json": {
        "leanSphincsCheckInitCode": "LeanSphincsCheck.sol/LeanSphincsCheck",
        "hybridSignerInitCode": "HybridSigner.sol/HybridSigner",
        "hybridValidatorInitCode": "HybridValidator.sol/HybridValidator",
        "hybridRecoveryValidatorInitCode": "HybridRecoveryValidator.sol/HybridRecoveryValidator",
        "mlDsa65CheckInitCode": "MlDsa65Check.sol/MlDsa65Check",
    },
}


def artifact(name, out=OUT):
    path = out / f"{name}.json"
    if not path.is_file():
        sys.exit(f"{path.relative_to(ROOT)} is missing: the build did not produce it")
    found = json.loads(path.read_text())
    settings = found["metadata"]["settings"]
    # A build of test files alone leaves a contract's code of the tests' mode under this name, and
    # a later build keeps it (contracts/foundry.toml has two modes; the chain gets the IR's).
    if out == OUT and next(iter(settings["compilationTarget"])).startswith("src/") and settings.get("viaIR") is not True:
        sys.exit(f"{path.relative_to(ROOT)} is not the code that is deployed: run `forge clean` in contracts/ and this again")
    return found


def runtime(key, contracts, values=None):
    built = artifact(RUNTIME[key])["deployedBytecode"]
    code = built["object"].removeprefix("0x")
    refs = built.get("immutableReferences") or {}
    values = values or IMMUTABLES.get(key)
    if refs and values is None:
        sys.exit(f"{key} has an immutable and this script does not know its value")
    if values is not None:
        # each immutable by its name: `immutableReferences` is keyed by ids
        names = immutable_names(RUNTIME[key], refs)
        if sorted(names.get(ref_id, "?") for ref_id in refs) != sorted(values):
            sys.exit(f"{key}: immutables {sorted(values)} expected, the build has {sorted(names.get(r, r) for r in refs)}")
        for ref_id, places in refs.items():
            value = values[names[ref_id]]
            word = f"{value:064x}" if isinstance(value, int) else contracts[value]["address"].removeprefix("0x").lower().rjust(64, "0")
            for ref in places:
                start, length = ref["start"] * 2, ref["length"] * 2
                if length != 64:
                    sys.exit(f"{key}: an immutable of {ref['length']} bytes")
                code = code[:start] + word + code[start + length :]
    return "0x" + code


def immutable_names(name, refs):
    """The names of a contract's immutables, by the ids its code refers to them by.

    The ids are the compiler run's own, and the syntax tree beside the code may be of another
    run (contracts/foundry.toml has two modes). Each run numbers a file's declarations in their
    order, so the order says which id is which.
    """
    found = {}

    def walk(node):
        if isinstance(node, dict):
            if node.get("nodeType") == "VariableDeclaration" and node.get("mutability") == "immutable":
                found[node["id"]] = node["name"]
            for value in node.values():
                walk(value)
        elif isinstance(node, list):
            for value in node:
                walk(value)

    tree = artifact(name).get("ast")
    if tree is None:
        sys.exit(f"{name}: the artifact has no syntax tree; foundry.toml sets `ast = true`, rebuild with --force")
    walk(tree)
    if len(found) != len(refs):
        return {}
    return dict(zip(sorted(refs, key=int), (found[i] for i in sorted(found))))


def main():
    write = sys.argv[1:] == ["--write"]
    if sys.argv[1:] and not write:
        sys.exit(__doc__)
    # the build carries the syntax tree (`ast = true` in foundry.toml), which names the immutables
    subprocess.run(["forge", "build", "--evm-version", "osaka"], cwd=ROOT / "contracts", check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    behind = []
    for file in ("chain-code.json", "trading-code.json"):
        path = FIXTURES / file
        fixture = json.loads(path.read_text())
        if file == "chain-code.json":
            for key in RUNTIME:
                now = runtime(key, fixture["contracts"])
                if fixture["contracts"][key]["code"].lower() != now.lower():
                    behind.append(f"{file}: contracts.{key}.code")
                    fixture["contracts"][key]["code"] = now
            for key, (of, values) in VARIANTS.items():
                now = runtime(of, fixture["contracts"], values)
                if fixture.get(key, "").lower() != now.lower():
                    behind.append(f"{file}: {key}")
                    fixture[key] = now
        for key, name in CREATION[file].items():
            now = artifact(name)["bytecode"]["object"]
            # a key the fixture does not have yet is behind like any other
            if fixture.get(key, "").lower() != now.lower():
                behind.append(f"{file}: {key}")
                fixture[key] = now
        if write:
            path.write_text(json.dumps(fixture, indent=2) + "\n")
    # the experiment's project: its own build, its own file
    subprocess.run(["forge", "build"], cwd=ROOT / "experimental" / "hybrid", check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for file, entries in HYBRID.items():
        path = FIXTURES / file
        fixture = json.loads(path.read_text())
        for key, name in entries.items():
            now = artifact(name, HYBRID_OUT)["bytecode"]["object"]
            if fixture.get(key, "").lower() != now.lower():
                behind.append(f"{file}: {key}")
                fixture[key] = now
        if write:
            path.write_text(json.dumps(fixture, indent=2) + "\n")
    for entry in behind:
        print(("rewritten  " if write else "BEHIND     ") + entry)
    if not behind:
        print("Every entry of the test fixtures is the current build.")
    elif not write:
        print("The fixtures are behind the build: run scripts/test-fixtures.py --write and rerun the CLI's tests.")
        sys.exit(1)


main()
