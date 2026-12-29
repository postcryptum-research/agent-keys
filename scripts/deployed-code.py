#!/usr/bin/env python3
"""The tests and the proofs run the code that is deployed.

    scripts/deployed-code.py --check        # the tests take it, and the deploy scripts carry it
    scripts/deployed-code.py <project>      # a prover's copy of contracts/: that code, written into it

`contracts/foundry.toml` compiles the contracts through solc's IR and the
tests without it (stack too deep). In a test `new X()` is therefore code no
chain has, and `contracts/test/Deployed.sol` takes the deployed one from the
build. `--check` fails if a test makes a contract of contracts/src another
way, if the build's own code is not the IR's, or if a deploy script carries
other code than that build.

Halmos and Kontrol know neither the build nor its two modes. For them this
builds a copy's `src`, a break in it included, writes the code of the
contracts its harnesses name into the copy's `test/Deployed.sol`, and leaves
the copy's foundry.toml with the harnesses' mode alone.
"""
import json
import pathlib
import re
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
CONTRACTS = ROOT / "contracts"
# DeployScript.t.sol compares what the deploy script, compiled with the test, would send with
# what the same compilation gives: `type(X).creationCode` on both sides. Which code the script
# carries when it is run is the check's second half.
COMPARES_THE_SCRIPT = {"DeployScript.t.sol"}
# Where a deploy script takes a contract's code to send it. Any whitespace between the
# tokens, as in made_otherwise: `forge fmt` writes none, but the check does not rest on that.
CARRIES = r"type\(\s*(\w+)\s*\)\s*\.\s*creationCode"


def code_only(source):
    """A Solidity source without its comments."""
    return re.sub(r"//[^\n]*|/\*.*?\*/", "", source, flags=re.S)


def ours():
    """The contracts of contracts/src, by name."""
    return {name for file in (CONTRACTS / "src").rglob("*.sol") for name in re.findall(r"^contract (\w+)", file.read_text(), re.M)}


def names_of(source, contracts):
    """What the contracts are called in a source: their own names, and those its imports give them."""
    imports = " ".join(re.findall(r"\bimport\s*\{([^}]*)\}", code_only(source)))
    return {name: name for name in contracts} | {new: old for old, new in re.findall(r"(\w+)\s+as\s+(\w+)", imports) if old in contracts}


def made_otherwise(name, source, names):
    """Where a test file makes one of the contracts, or takes its code, other than through
    Deployed.sol: the contract and the text, for each. A cheat code's argument is read where it is
    a literal."""
    called = r"(?:\w+\s*\.\s*)?(\w+)"  # `X`, or `M.X` where the whole file is imported as M
    forms = rf"\bnew\s+{called}\s*[({{]"  # what follows the name is the arguments or the options
    # "X.sol", "X.sol:X", "X.sol:X:profile", "X.sol:0.8.38", "out/X.sol/X.json" or "X"; the name after the colon counts
    forms += r"""|\b(?:getCode|getDeployedCode|deployCode|deployCodeTo)\s*\(\s*["'](?:[^"':]*:([A-Za-z_]\w*)|(?:[^"':]*/)?(\w+)(?:\.sol|\.json)?["':])"""
    if name not in COMPARES_THE_SCRIPT:
        forms += rf"|\btype\(\s*{called}\s*\)\s*\.\s*(?:creationCode|runtimeCode)"
    found = ((next(filter(None, m.groups())), m.group(0)) for m in re.finditer(forms, code_only(source)))
    return [(names[called], text) for called, text in found if called in names]


def built(project, name, file=None):
    """A contract's creation code in a project's build, which must be the IR's."""
    path = project / "out" / f"{file or name + '.sol'}" / f"{name}.json"
    artifact = json.loads(path.read_text())
    if artifact["metadata"]["settings"].get("viaIR") is not True:
        sys.exit(f"{path.relative_to(project)} was not compiled through the IR, as the deployed code is: run `forge clean` there and this again")
    return artifact["bytecode"]["object"].removeprefix("0x")


def build(project, *paths):
    done = subprocess.run(["forge", "build", *paths], cwd=project, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    if done.returncode:
        sys.exit(f"forge build {' '.join(paths)} failed in {project}\n{done.stdout}")


def check():
    contracts = ours()
    tests = {file.name: file.read_text() for file in sorted((CONTRACTS / "test").glob("*.sol"))}
    names = names_of("\n".join(tests.values()), contracts)  # of all files: a name an import gives can be imported from there
    wrong = [f"contracts/test/{file}: `{text}` takes {contract} otherwise than test/Deployed.sol, which gives the code that is deployed"
             for file, source in tests.items() for contract, text in made_otherwise(file, source, names)]
    build(CONTRACTS, "src", "script")
    carried = set()
    for script in ("Deploy", "DeployCallRules"):
        code = built(CONTRACTS, script, f"{script}.s.sol")
        for name in sorted(set(re.findall(CARRIES, (CONTRACTS / "script" / f"{script}.s.sol").read_text())) & contracts):
            carried.add(name)
            if built(CONTRACTS, name) not in code:
                wrong.append(f"contracts/script/{script}.s.sol carries other code for {name} than the build has")
    if not contracts or not carried:
        wrong.append("nothing was compared")
    for line in wrong:
        print(line)
    if not wrong:
        print(f"The tests make no contract of contracts/src otherwise, and the deploy scripts carry the build's code of {len(carried)}.")
    return not wrong


def write(project):
    """The code of every contract the project's harnesses name, as constants in its test/Deployed.sol."""
    used = {name for file in (project / "test").glob("*.sol") for name in re.findall(r'\bdeployed\(\s*"(\w+)"', code_only(file.read_text()))}
    if not used:
        sys.exit(f"no harness in {project / 'test'} makes a contract through Deployed.sol")
    build(project, "src")
    codes = {name: built(project, name) for name in sorted(used)}
    helper = project / "test" / "Deployed.sol"
    source = helper.read_text()
    body = re.compile(r"(function creationOf\(string memory name\) )view( returns \(bytes memory\) \{\n).*?\n\}\n", re.S)
    lines = [f'    if (keccak256(bytes(name)) == keccak256("{name}")) return hex"{code}";' for name, code in codes.items()]
    source, n = body.subn(lambda m: m.group(1) + "pure" + m.group(2) + "\n".join(lines) + '\n    revert("not a contract these harnesses name");\n}\n', source)
    if n != 1:
        sys.exit("test/Deployed.sol is not as this script knows it")
    helper.write_text(source)
    # the harnesses' mode alone: with two, each contract would be in the build twice
    toml = project / "foundry.toml"
    text, n = re.subn(r"^via_ir = true\n^additional_compiler_profiles = .*\n^compilation_restrictions = \[\n(?:^ .*\n)*^\]\n", "", toml.read_text(), flags=re.M)
    if n != 1:
        sys.exit("foundry.toml is not as this script knows it")
    toml.write_text(text)
    for made in ("out", "cache"):
        shutil.rmtree(project / made, ignore_errors=True)
    print(f"{helper}: the code of {', '.join(codes)}")


def main():
    if len(sys.argv) != 2 or sys.argv[1] in ("-h", "--help"):
        sys.exit(__doc__)
    if sys.argv[1] == "--check":
        sys.exit(0 if check() else 1)
    project = pathlib.Path(sys.argv[1]).resolve()
    if project == CONTRACTS:
        sys.exit("a prover's copy of contracts/, not contracts/ itself: this rewrites two of its files")
    write(project)


if __name__ == "__main__":
    main()
