#!/usr/bin/env python3
"""The ERC-8004 registries in the CLI's local-chain tests are the code on a chain.

    scripts/erc8004-fixture.py <RPC URL>            # compare; exit 1 naming what differs
    scripts/erc8004-fixture.py <RPC URL> --write    # rewrite the fixture from the chain

`signer/crates/agent-signer/tests/fixtures/erc8004-code.json` holds the
identity and the reputation registry as they stand on a test network: each
proxy's code, the code of the implementation behind it, and the storage a
fresh copy needs to answer as the deployed one does (the implementation's
address, the names of the token and of the EIP-712 domain, the identity
registry the reputation registry points at). The tests of `agent-signer
identity` install them on a local chain with `anvil_setCode` and
`anvil_setStorageAt`. No agent is copied: a copy starts with none.

Both registries are upgradeable by their owner. A comparison that fails
says that the code on the chain is no longer the code the tests ran
against: read what changed, then `--write` and run the tests.
"""
import json
import pathlib
import re
import sys
import urllib.request

FIXTURE = pathlib.Path(__file__).resolve().parent.parent / "signer/crates/agent-signer/tests/fixtures/erc8004-code.json"

IDENTITY = "0x8004A818BFB912233c491871b3d84c89A494BD9e"
REPUTATION = "0x8004B663056A597Dffe9eCcC1965A193B7388713"

# ERC-1967: the implementation behind a proxy
IMPLEMENTATION = "0x360894a13ba1a3210667c828492db98dca3e2076cc3735a920a3ca505d382bbc"
# ERC-7201 locations of OpenZeppelin's upgradeable contracts (5.4.0), as their sources state them
INITIALIZABLE = 0xF0C57E16840DF040F15088DC2F81FE391C3923BEC73E23A9662EFC9C229C6A00
ERC721 = 0x80BB2B638CC20BC4D0A60D66940F3AB4A00C1D7B313497CA82FB0B4AB0079300
EIP712 = 0xA16A46D94261C7517CC8FF89F61C0CE93598E3C849801011DEE649A6A557D100


def slot(n):
    return "0x%064x" % n


# what each proxy's copy needs: the implementation, that it is initialized, and
# for the identity registry the token's name and symbol and the EIP-712 domain's
# two hashes, name and version; for the reputation registry its slot 0, the
# identity registry
SLOTS = {
    "identityRegistry": [IMPLEMENTATION, slot(INITIALIZABLE), slot(ERC721), slot(ERC721 + 1)] + [slot(EIP712 + i) for i in range(4)],
    "reputationRegistry": [IMPLEMENTATION, slot(INITIALIZABLE), slot(0)],
}
ADDRESSES = {"identityRegistry": IDENTITY, "reputationRegistry": REPUTATION}


def read(rpc):
    def call(method, params):
        body = json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).encode()
        request = urllib.request.Request(rpc, body, {"content-type": "application/json", "user-agent": "erc8004-fixture"})
        with urllib.request.urlopen(request, timeout=60) as answer:
            got = json.load(answer)
        if "result" not in got:
            sys.exit(f"{method}: {got.get('error')}")
        if not isinstance(got["result"], str) or not re.fullmatch(r"0x[0-9a-fA-F]*", got["result"]):
            sys.exit(f"{method}: not hex: {str(got['result'])[:80]}")
        return got["result"].lower()

    block = call("eth_blockNumber", [])
    out = {"_source": {"chainId": int(call("eth_chainId", []), 16), "block": int(block, 16)}}
    for name, address in ADDRESSES.items():
        storage = {s: "0x" + call("eth_getStorageAt", [address, s, block])[2:].rjust(64, "0") for s in SLOTS[name]}
        implementation = "0x" + storage[IMPLEMENTATION][-40:]
        entry = {
            "address": address,
            "code": call("eth_getCode", [address, block]),
            "implementation": implementation,
            "implementationCode": call("eth_getCode", [implementation, block]),
            "storage": storage,
        }
        if len(entry["code"]) <= 2 or len(entry["implementationCode"]) <= 2:
            sys.exit(f"{name}: no code at {address} or behind it at {implementation}")
        out[name] = entry
    return out


def main():
    args = [a for a in sys.argv[1:] if a != "--write"]
    if len(args) != 1:
        sys.exit(__doc__)
    now = read(args[0])
    if "--write" in sys.argv[1:]:
        FIXTURE.write_text(json.dumps(now, indent=1) + "\n")
        print(f"wrote {FIXTURE.name}: chain {now['_source']['chainId']}, block {now['_source']['block']}")
        return
    kept = json.loads(FIXTURE.read_text())
    differs = [
        f"{name}.{key}"
        for name in ADDRESSES
        for key in ("address", "code", "implementation", "implementationCode", "storage")
        if kept[name][key] != now[name][key]
    ]
    for d in differs:
        print(f"DIFFERS: {d}")
    if differs:
        sys.exit(1)
    print(f"the fixture is the code on chain {now['_source']['chainId']} at block {now['_source']['block']} (it was read at block {kept['_source']['block']})")


if __name__ == "__main__":
    main()
