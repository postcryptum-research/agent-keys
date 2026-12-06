#!/usr/bin/env python3
"""Traces two operations of an account on the split under a bundler's validation tracer.

script/erc7562-trace.sh runs it. It starts a local chain, puts on it the state the split test
wrote (trace/state.json), and runs the bundler's call for each operation twice: plainly, which
must succeed, and under the validation tracer of scripts/erc7562. Each trace goes to
trace/<name>.json in the form scripts/erc7562/check-traces.mjs reads.

    erc7562_trace.py <trace dir> <tracer file>
"""
import json
import subprocess
import sys
import time
import urllib.request

OUT, TRACER = sys.argv[1], sys.argv[2]
PORT = 8599
URL = f"http://127.0.0.1:{PORT}"
# Two contracts that pass their calldata on, the first to the second and the second to the
# EntryPoint: the tracer looks for the EntryPoint three calls deep, as in the CLI's own tests
VIA = ["0x00000000000000000000000000000000000a7562", "0x00000000000000000000000000000000000b7562"]
SENDER = "0xf39Fd6e51aad88F6F4ce6aB8827279cffFb92266"
GAS = hex(16_000_000)


def rpc(method, params):
    body = json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).encode()
    request = urllib.request.Request(URL, body, {"Content-Type": "application/json"})
    answer = json.loads(urllib.request.urlopen(request, timeout=600).read())
    if "error" in answer:
        raise SystemExit(f"{method}: {answer['error']}")
    return answer["result"]


def forwarder(to):
    return "0x363d3d373d3d363d3d73" + to[2:] + "5af100"


anvil = subprocess.Popen(
    ["anvil", "--hardfork", "osaka", "--port", str(PORT), "--gas-limit", "30000000", "--silent"],
    stdout=subprocess.DEVNULL,
    stderr=subprocess.DEVNULL,
)
try:
    for _ in range(100):
        try:
            rpc("eth_chainId", [])
            break
        except Exception:
            time.sleep(0.1)
    else:
        raise SystemExit("anvil did not start")

    state = json.load(open(f"{OUT}/state.json"))
    for address, account in state.items():
        if account.get("code", "0x") not in ("0x", ""):
            rpc("anvil_setCode", [address, account["code"]])
        rpc("anvil_setBalance", [address, account.get("balance", "0x0")])
        rpc("anvil_setNonce", [address, account.get("nonce", "0x0")])
        for slot, value in account.get("storage", {}).items():
            rpc("anvil_setStorageAt", [address, slot, value])
    entry_point = open(f"{OUT}/entry-point").read().strip().lower()
    rpc("anvil_setCode", [VIA[1], forwarder(entry_point)])
    rpc("anvil_setCode", [VIA[0], forwarder(VIA[1])])
    rpc("anvil_mine", [])
    tracer = open(TRACER).read()

    for name in ("owner-mldsa65", "agent-hash-based"):
        data = open(f"{OUT}/{name}.handleOps").read().strip()
        # the forwarders do not pass a revert on, so the call is asked directly first
        rpc("eth_call", [{"from": SENDER, "to": entry_point, "data": data, "gas": GAS}, "latest"])
        used = int(rpc("eth_estimateGas", [{"from": SENDER, "to": entry_point, "data": data}, "latest"]), 16)
        trace = rpc("debug_traceCall", [{"from": SENDER, "to": VIA[0], "data": data, "gas": GAS}, "latest", {"tracer": tracer}])
        record = {"test": f"hybrid-{name}", "block": 1, "from": SENDER, "entryPoint": entry_point, "input": data, "trace": trace}
        json.dump(record, open(f"{OUT}/{name}.json", "w"))
        print(f"{name}: the bundler's call succeeds on the local chain, {used} gas by the node's estimate; traced")
finally:
    anvil.kill()
    anvil.wait()
