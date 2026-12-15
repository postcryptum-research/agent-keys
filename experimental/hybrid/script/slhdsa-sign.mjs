#!/usr/bin/env node
// Signs one 32-byte digest with one of the tests' SLH-DSA-SHA2-128s keys, as a standard signer does
// (FIPS 205, pure mode, empty context, deterministic: no added randomness). The tests call it only when
// they are run to make their vectors (script/slhdsa-vectors.sh); a plain `forge test` reads the files.
//
//     node script/slhdsa-sign.mjs <key name> [<digest, 64 hex digits, with or without 0x>]
//
// Writes, under test/vectors/slhdsa, <key name>.pub (32 bytes, hex) and, given a digest,
// <key name>/<digest>.sig (7,856 bytes, hex), and prints what it wrote. The keys are test keys, each
// made from the SHA-512 of a label that is in this file, so anybody can make them again; every
// signature is verified by the same library before it is written. The library is `@noble/post-quantum`,
// which script/slhdsa-vectors.sh installs under script/.noble (outside the repository's files).
import { existsSync, mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const lib = process.env.NOBLE_NODE_MODULES ?? join(here, '.noble', 'node_modules');
const { slh_dsa_sha2_128s: slh } = await import(join(lib, '@noble/post-quantum/slh-dsa.js'));
const { sha512 } = await import(join(lib, '@noble/hashes/sha2.js'));

const [name, digestArg] = process.argv.slice(2);
if (!name || !/^[a-z0-9-]+$/.test(name)) throw new Error('usage: slhdsa-sign.mjs <key name> [<digest>]');
const dir = join(here, '..', 'test', 'vectors', 'slhdsa');
const hex = (b) => Buffer.from(b).toString('hex');

const seed = sha512(new TextEncoder().encode(`agent-keys hybrid test, SLH-DSA key: ${name}`)).slice(0, 48);
const { publicKey, secretKey } = slh.keygen(seed);
mkdirSync(dir, { recursive: true });
const pubPath = join(dir, `${name}.pub`);
writeFileSync(pubPath, `0x${hex(publicKey)}\n`);
console.log(`wrote ${pubPath}`);

if (digestArg !== undefined) {
  const digestHex = digestArg.replace(/^0x/, '').toLowerCase();
  if (!/^[0-9a-f]{64}$/.test(digestHex)) throw new Error('the digest is 64 hex digits');
  const digest = Buffer.from(digestHex, 'hex');
  const sig = slh.sign(digest, secretKey, { extraEntropy: false });
  if (!slh.verify(sig, digest, publicKey)) throw new Error('the library refused its own signature');
  mkdirSync(join(dir, name), { recursive: true });
  const sigPath = join(dir, name, `${digestHex}.sig`);
  if (!existsSync(sigPath)) writeFileSync(sigPath, `0x${hex(sig)}\n`);
  console.log(`wrote ${sigPath}`);
}
