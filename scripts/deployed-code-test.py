#!/usr/bin/env python3
"""The cases of deployed-code.py's two readings of a source: where a test makes one of our
contracts other than through Deployed.sol, and which contracts a deploy script carries.

    scripts/deployed-code-test.py
"""
import importlib.util
import pathlib
import re
import sys

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("deployed_code", HERE / "deployed-code.py")
dc = importlib.util.module_from_spec(spec)
spec.loader.exec_module(dc)

OURS = {"AgentPolicy", "PolicyInstall"}
failed = []


def case(name, want, source, file="Some.t.sol"):
    got = sorted({contract for contract, _ in dc.made_otherwise(file, source, dc.names_of(source, OURS))})
    if got == sorted(want):
        print(f"  PASS {name}")
    else:
        failed.append(name)
        print(f"  FAIL {name}: found {got}, wanted {sorted(want)}")


# made otherwise: the forms a test could write
case("new, one space", ["AgentPolicy"], "AgentPolicy p = new AgentPolicy(a, b);")
case("new, two spaces", ["AgentPolicy"], "AgentPolicy p = new  AgentPolicy(a, b);")
case("new, a tab", ["AgentPolicy"], "AgentPolicy p = new\tAgentPolicy(a, b);")
case("new, wrapped onto the next line", ["AgentPolicy"], "AgentPolicy p = new\n            AgentPolicy(a, b);")
case("new with a salt", ["PolicyInstall"], "x = new PolicyInstall{salt: s}();")
case("new with a salt, spaced", ["PolicyInstall"], "x = new  PolicyInstall {salt: s} ();")
case("type creationCode", ["AgentPolicy"], "bytes memory c = type(AgentPolicy).creationCode;")
case("type runtimeCode, spaced", ["AgentPolicy"], "bytes memory c = type( AgentPolicy ) . runtimeCode;")
case("type, wrapped", ["AgentPolicy"], "bytes memory c = type(\n    AgentPolicy\n).creationCode;")
case("new with braces in the salt", ["PolicyInstall"], "x = new PolicyInstall{salt: f(S({a: 1}))}(b);")
case("an import under another name", ["AgentPolicy"], 'import {Stranger, AgentPolicy as P} from "../src/AgentPolicy.sol";\nx = new P(a);')
case("that name's creationCode", ["PolicyInstall"], 'import {\n    PolicyInstall as Q\n} from "../src/PolicyInstall.sol";\nc = type(Q).creationCode;')
case("a whole file under a name", ["AgentPolicy"], 'import * as M from "../src/AgentPolicy.sol";\nx = new M.AgentPolicy(a);')
case("that file's creationCode", ["AgentPolicy"], "c = type(M . AgentPolicy).creationCode;")
case("deployCode, the file", ["AgentPolicy"], 'x = deployCode("AgentPolicy.sol");')
case("getCode, the file and the contract", ["AgentPolicy"], 'c = vm.getCode("AgentPolicy.sol:AgentPolicy");')
case("getCode, the file and a compiler", ["AgentPolicy"], "c = vm.getCode('AgentPolicy.sol:0.8.38');")
case("getDeployedCode, the contract alone", ["PolicyInstall"], 'c = vm.getDeployedCode("PolicyInstall");')
case("deployCodeTo, the artifact's path, wrapped", ["PolicyInstall"], 'deployCodeTo(\n    "out/PolicyInstall.sol/PolicyInstall.json", at);')
# what is allowed
case("through Deployed.sol", [], 'AgentPolicy p = AgentPolicy(deployed("AgentPolicy", abi.encode(a)));')
case("a stranger's contract", [], "Stranger s = new  Stranger();")
case("a stand-in out of a test of ours", [], 'deployCodeTo("AgentPolicy.t.sol:StandIn", at);')
case("a stranger's artifact", [], 'x = deployCode("Stranger.sol");')
case("a stranger under another name", [], 'import {Stranger as P} from "./Stranger.sol";\nx = new P(a);')
case("an array of them", [], "AgentPolicy[] memory all = new AgentPolicy[](2);")
case("a node's method", [], 'vm.rpc(url, "eth_getCode", "[AgentPolicy]");')
case("in a comment", [], "// new  AgentPolicy(a, b) would be code no chain has\n/* type(AgentPolicy).creationCode */")
case("a word that ends in new", [], "renew AgentPolicy(a);")
case("the script's comparison test may take creationCode", [], "type(AgentPolicy).creationCode", file="DeployScript.t.sol")
case("but not new", ["AgentPolicy"], "new AgentPolicy(a)", file="DeployScript.t.sol")

# carried: which contracts a deploy script sends the code of
for name, source, want in [
    ("carried, plain", "bytes memory code = type(AgentPolicy).creationCode;", ["AgentPolicy"]),
    ("carried, spaced", "bytes memory code = type( AgentPolicy ) . creationCode;", ["AgentPolicy"]),
    ("carried, wrapped", "bytes memory code = type(\n    PolicyInstall\n).creationCode;", ["PolicyInstall"]),
    ("runtimeCode is not a carry", "type(AgentPolicy).runtimeCode", []),
]:
    got = sorted(set(re.findall(dc.CARRIES, source)) & OURS)
    if got == sorted(want):
        print(f"  PASS {name}")
    else:
        failed.append(name)
        print(f"  FAIL {name}: found {got}, wanted {sorted(want)}")

if failed:
    sys.exit(f"{len(failed)} failed: {', '.join(failed)}")
print("deployed-code.py reads every form")
