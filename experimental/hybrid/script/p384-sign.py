#!/usr/bin/env python3
"""Signs one 32-byte digest with one of the tests' P-384 keys, as a standard signer signs a prehashed
digest: ECDSA on P-384 over the 32 bytes taken as an integer, `s` in the lower half of the order (the
check refuses the upper). The tests call it only when they are run to make their vectors
(script/p384-vectors.sh); a plain `forge test` reads the files it left.

    p384-sign.py <key name> [<digest, 64 hex digits, with or without 0x>]

Writes, under test/vectors/p384, <key name>.pub (x ‖ y, 96 bytes, hex) and, given a digest,
<key name>/<digest>.sig (r ‖ s, 96 bytes, hex), and prints what it wrote. The keys are test keys: each
is made from the SHA-384 of a label that is in this file, so anybody can make them again. The nonce
is RFC 6979's (HMAC-SHA-384), so that the files come out the same; each signature is checked by the
`cryptography` package (OpenSSL) before it is written.
"""
import hashlib
import hmac
import os
import re
import sys

from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.asymmetric import ec, utils

N = int("ffffffffffffffffffffffffffffffffffffffffffffffffc7634d81f4372ddf581a0db248b0a77aecec196accc52973", 16)


def private_scalar(name: str) -> int:
    seed = hashlib.sha384(f"agent-keys hybrid test, P-384 key: {name}".encode()).digest()
    return int.from_bytes(seed, "big") % (N - 1) + 1


def rfc6979_nonce(d: int, digest: bytes) -> int:
    # RFC 6979 section 3.2 with HMAC-SHA-384; the 32-byte digest is shorter than the order, so it is its own integer
    x = d.to_bytes(48, "big")
    h = (int.from_bytes(digest, "big") % N).to_bytes(48, "big")
    v, k = b"\x01" * 48, b"\x00" * 48
    k = hmac.new(k, v + b"\x00" + x + h, hashlib.sha384).digest()
    v = hmac.new(k, v, hashlib.sha384).digest()
    k = hmac.new(k, v + b"\x01" + x + h, hashlib.sha384).digest()
    v = hmac.new(k, v, hashlib.sha384).digest()
    while True:
        v = hmac.new(k, v, hashlib.sha384).digest()
        candidate = int.from_bytes(v, "big")
        if 1 <= candidate < N:
            return candidate
        k = hmac.new(k, v + b"\x00", hashlib.sha384).digest()
        v = hmac.new(k, v, hashlib.sha384).digest()


def write(path: str, text: str) -> None:
    # written beside its place and moved there, so a test never reads half of a file
    tmp = f"{os.path.dirname(path)}/.{os.path.basename(path)}.{os.getpid()}"
    with open(tmp, "w") as f:
        f.write(text + "\n")
    os.replace(tmp, path)


def main() -> None:
    name = sys.argv[1]
    digest_hex = (sys.argv[2] if len(sys.argv) > 2 else "").removeprefix("0x")
    if not re.fullmatch(r"[a-z0-9-]+", name):
        sys.exit("a key name is lower-case letters, digits and hyphens")
    if digest_hex and not re.fullmatch(r"[0-9a-fA-F]{64}", digest_hex):
        sys.exit("a digest is 64 hex digits")
    root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "test", "vectors", "p384")
    os.makedirs(os.path.join(root, name), exist_ok=True)
    d = private_scalar(name)
    key = ec.derive_private_key(d, ec.SECP384R1())
    pub = key.public_key().public_numbers()
    pub_hex = pub.x.to_bytes(48, "big").hex() + pub.y.to_bytes(48, "big").hex()
    write(os.path.join(root, f"{name}.pub"), "0x" + pub_hex)
    if not digest_hex:
        print("0x" + pub_hex, end="")
        return
    digest = bytes.fromhex(digest_hex)
    e = int.from_bytes(digest, "big")
    while True:
        k = rfc6979_nonce(d, digest)
        point = ec.derive_private_key(k, ec.SECP384R1()).public_key().public_numbers()
        r = point.x % N
        s = pow(k, -1, N) * (e + r * d) % N
        if r and s:
            break
    s = min(s, N - s)
    key.public_key().verify(
        utils.encode_dss_signature(r, s), digest, ec.ECDSA(utils.Prehashed(hashes.SHA256()))
    )
    sig_hex = r.to_bytes(48, "big").hex() + s.to_bytes(48, "big").hex()
    write(os.path.join(root, name, f"{digest_hex.lower()}.sig"), "0x" + sig_hex)
    print("0x" + sig_hex, end="")


if __name__ == "__main__":
    main()
