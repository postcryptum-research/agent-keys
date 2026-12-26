"""Not a Python package. hw-signer, P-256 signing with a key held in hardware (TPM, Secure Enclave, YubiKey), is a Rust crate of agent-keys, published on crates.io.

This package holds the name so that nothing else can use it. It installs nothing:
importing anything from it raises ImportError, and its command (if any) prints where
the real tool comes from.
"""

MESSAGE = (
    "hw-signer is not distributed through PyPI.\n"
    "agent-keys gives an AI agent a signing key held in hardware, limited on chain by its owner.\n"
    "Build it from https://github.com/postcryptum-research/agent-keys or install the command line with:\n"
    "  cargo install agent-signer --version <a release's number> --locked --features <your backend>\n"
    "The number is needed while every published version is a pre-release, which cargo does not pick\n"
    "by itself; the repository's release tags name them. --locked builds with the dependency versions\n"
    "the release was tested with.\n"
    "Official sources are that repository, its release tags and the crates it names."
)


def main() -> int:
    import sys

    print(MESSAGE, file=sys.stderr)
    return 1


def __getattr__(name):
    raise ImportError(MESSAGE)
