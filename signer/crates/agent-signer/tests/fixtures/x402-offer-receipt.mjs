// Offers and receipts of x402's `offer-receipt` extension, signed by x402's
// own package: what `x402-offer-receipt.json` holds, and what the unit tests
// of `src/offer_receipt.rs` read, so that this client's digests and
// signers are held to another implementation's and not to its own.
//
//   cd examples/x402 && npm ci
//   node ../../signer/crates/agent-signer/tests/fixtures/x402-offer-receipt.mjs . \
//     > ../../signer/crates/agent-signer/tests/fixtures/x402-offer-receipt.json
//
// The package (`@x402/extensions`) and `viem` are taken from the folder
// named, at the versions its lock file pins. The two keys are 1 and 2: test
// keys anyone can write down, which sign nothing but these vectors. The
// signatures are deterministic (RFC 6979), so a second run gives the same file.
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { resolve } from "node:path";

const folder = resolve(process.argv[2] ?? ".");
const require = createRequire(folder + "/");
// the package exports no package.json of its own, so its version is read from the file
const version = JSON.parse(readFileSync(resolve(folder, "node_modules/@x402/extensions/package.json"), "utf8")).version;
const x = require("@x402/extensions/offer-receipt");
const { privateKeyToAccount } = require("viem/accounts");

const key = n => privateKeyToAccount(`0x${n.toString(16).padStart(64, "0")}`);
const [payee, another] = [key(1), key(2)];
const by = account => params => account.signTypedData(params);

const USDC = "0x036CbD53842c5426634e7929541eC2318f3dCF7e";
const offers = [
  ["the extension's own example of an offer, signed by the payee", payee,
    { version: 1, resourceUrl: "https://api.example.com/premium-data", scheme: "exact", network: "eip155:8453",
      asset: "0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913", payTo: payee.address, amount: "10000", validUntil: 1703123516 }],
  ["an offer with no end", payee,
    { version: 1, resourceUrl: "http://127.0.0.1:4021/quote", scheme: "exact", network: "eip155:84532",
      asset: USDC, payTo: payee.address, amount: "1000", validUntil: 0 }],
  ["a URL with a query, a fragment and letters outside ASCII; the largest amount", payee,
    { version: 1, resourceUrl: "https://пример.example/цена?q=a,b&x=\"y\"#z", scheme: "exact", network: "eip155:5042002",
      asset: USDC.toLowerCase(), payTo: payee.address.toLowerCase(),
      amount: "115792089237316195423570985008687907853269984665640564039457584007913129639935", validUntil: 4102444800 }],
  ["an offer signed by another key than the payee's", another,
    { version: 1, resourceUrl: "https://api.example.com/premium-data", scheme: "exact", network: "eip155:8453",
      asset: "0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913", payTo: payee.address, amount: "10000", validUntil: 1703123516 }],
];
const receipts = [
  ["the extension's own example of a receipt, naming no transaction", payee,
    { version: 1, network: "eip155:8453", resourceUrl: "https://api.example.com/premium-data",
      payer: "0x857b06519E91e3A54538791bDbb0E22373e36b66", issuedAt: 1703123456, transaction: "" }],
  ["a receipt that names its transaction", payee,
    { version: 1, network: "eip155:84532", resourceUrl: "http://127.0.0.1:4021/quote",
      payer: "0x857b06519E91e3A54538791bDbb0E22373e36b66", issuedAt: 1766793600,
      transaction: "0x1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef" }],
  ["a receipt signed by another key than the payee's", another,
    { version: 1, network: "eip155:8453", resourceUrl: "https://api.example.com/premium-data",
      payer: "0x857b06519E91e3A54538791bDbb0E22373e36b66", issuedAt: 1703123456, transaction: "" }],
];

const out = { package: `@x402/extensions ${version}`, payee: payee.address, another: another.address, offers: [], receipts: [], jws: {} };
for (const [what, signer, payload] of offers) {
  const signed = { format: "eip712", acceptIndex: 0, payload, signature: await x.signOfferEIP712(payload, by(signer)) };
  const verified = await x.verifyOfferSignatureEIP712(signed);
  if (verified.signer.toLowerCase() !== signer.address.toLowerCase()) throw new Error(`${what}: the package recovers ${verified.signer}`);
  out.offers.push({ what, signer: signer.address, digest: x.hashOfferTypedData(payload), signed });
}
for (const [what, signer, payload] of receipts) {
  const signed = { format: "eip712", payload, signature: await x.signReceiptEIP712(payload, by(signer)) };
  const verified = await x.verifyReceiptSignatureEIP712(signed);
  if (verified.signer.toLowerCase() !== signer.address.toLowerCase()) throw new Error(`${what}: the package recovers ${verified.signer}`);
  out.receipts.push({ what, signer: signer.address, digest: x.hashReceiptTypedData(payload), signed });
}
// the jws format, as the package writes it: read here for its terms, its signature not checked, so the
// third part, where a signature goes, is the text "sig" sixteen times and no key's signature
// (`.gitleaks.toml` lets these two strings pass by that part)
const jws = { kid: "did:web:api.example.com#key-1", format: "jws", algorithm: "ES256K", sign: async () => "c2ln".repeat(16) };
out.jws.offer = { format: "jws", acceptIndex: 0, signature: await x.createJWS(offers[0][2], jws) };
out.jws.receipt = { format: "jws", signature: await x.createJWS(receipts[1][2], jws) };
out.jws.offerPayload = x.extractOfferPayload(out.jws.offer);
out.jws.receiptPayload = x.extractReceiptPayload(out.jws.receipt);
console.log(JSON.stringify(out, null, 2));
