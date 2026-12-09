// Secure Enclave P-256 keys through CryptoKit, exported to Rust as C functions.
//
// Why CryptoKit and not Security.framework: a Security.framework Secure
// Enclave key can only persist in the data-protection keychain, which needs
// keychain-access-group entitlements an ad-hoc signed command-line tool does
// not have. CryptoKit instead hands out `dataRepresentation`, an opaque blob
// that only this device's Secure Enclave can unwrap; the private key itself
// never leaves the enclave. The Rust side stores the blob in a file.
//
// Status codes (keep in sync with secure_enclave.rs):
//   0 ok, 1 no Secure Enclave, 2 the blob is not a usable key,
//   3 the operation failed, 4 output buffer too small.

import CryptoKit
import Foundation
import Security

private let ok: Int32 = 0
private let notAvailable: Int32 = 1
private let badKey: Int32 = 2
private let failed: Int32 = 3
private let smallBuffer: Int32 = 4

/// Write `text` as a NUL-terminated UTF-8 string into `msg`, truncated.
private func report(_ code: Int32, _ text: String, _ msg: UnsafeMutablePointer<UInt8>, _ msgCap: Int) -> Int32 {
    let bytes = Array(text.utf8.prefix(max(msgCap - 1, 0)))
    bytes.withUnsafeBufferPointer { src in
        if let base = src.baseAddress { msg.update(from: base, count: bytes.count) }
    }
    if msgCap > 0 { msg[bytes.count] = 0 }
    return code
}

private func load(_ blob: UnsafePointer<UInt8>, _ blobLen: Int) throws -> SecureEnclave.P256.Signing.PrivateKey {
    try SecureEnclave.P256.Signing.PrivateKey(dataRepresentation: Data(bytes: blob, count: blobLen))
}

private func writePublic(_ key: SecureEnclave.P256.Signing.PrivateKey, _ out: UnsafeMutablePointer<UInt8>) {
    // rawRepresentation of a P-256 public key is x ‖ y, 64 bytes.
    key.publicKey.rawRepresentation.copyBytes(to: out, count: 64)
}

/// Generate a key inside the Secure Enclave. Usable only on this device and
/// while it is unlocked; no biometric prompt.
@_cdecl("tpmse_create")
public func tpmse_create(
    _ blob: UnsafeMutablePointer<UInt8>, _ blobCap: Int, _ blobLen: UnsafeMutablePointer<Int>,
    _ pub: UnsafeMutablePointer<UInt8>,
    _ msg: UnsafeMutablePointer<UInt8>, _ msgCap: Int
) -> Int32 {
    guard SecureEnclave.isAvailable else { return report(notAvailable, "no Secure Enclave on this Mac", msg, msgCap) }
    var error: Unmanaged<CFError>?
    guard let access = SecAccessControlCreateWithFlags(
        nil, kSecAttrAccessibleWhenUnlockedThisDeviceOnly, .privateKeyUsage, &error
    ) else {
        return report(failed, "access control: \(String(describing: error?.takeRetainedValue()))", msg, msgCap)
    }
    do {
        let key = try SecureEnclave.P256.Signing.PrivateKey(accessControl: access)
        let data = key.dataRepresentation
        guard data.count <= blobCap else { return report(smallBuffer, "key blob is \(data.count) bytes", msg, msgCap) }
        data.copyBytes(to: blob, count: data.count)
        blobLen.pointee = data.count
        writePublic(key, pub)
        return ok
    } catch {
        return report(failed, "create: \(error)", msg, msgCap)
    }
}

/// The public key (x ‖ y) of the key in `blob`.
@_cdecl("tpmse_public")
public func tpmse_public(
    _ blob: UnsafePointer<UInt8>, _ blobLen: Int,
    _ pub: UnsafeMutablePointer<UInt8>,
    _ msg: UnsafeMutablePointer<UInt8>, _ msgCap: Int
) -> Int32 {
    guard SecureEnclave.isAvailable else { return report(notAvailable, "no Secure Enclave on this Mac", msg, msgCap) }
    do {
        writePublic(try load(blob, blobLen), pub)
        return ok
    } catch {
        return report(badKey, "open: \(error)", msg, msgCap)
    }
}

/// Sign a 32-byte digest as is (no further hashing); writes r ‖ s.
@_cdecl("tpmse_sign")
public func tpmse_sign(
    _ blob: UnsafePointer<UInt8>, _ blobLen: Int,
    _ digest: UnsafePointer<UInt8>,
    _ rs: UnsafeMutablePointer<UInt8>,
    _ msg: UnsafeMutablePointer<UInt8>, _ msgCap: Int
) -> Int32 {
    guard SecureEnclave.isAvailable else { return report(notAvailable, "no Secure Enclave on this Mac", msg, msgCap) }
    let key: SecureEnclave.P256.Signing.PrivateKey
    do { key = try load(blob, blobLen) } catch { return report(badKey, "open: \(error)", msg, msgCap) }

    // CryptoKit signs a `Digest`, and has no public constructor for one from
    // bytes we already hashed (the userOpHash). SHA256Digest is a plain
    // 32-byte value: start from a real one and overwrite its bytes.
    guard MemoryLayout<SHA256Digest>.size == 32 else {
        return report(failed, "unexpected SHA256Digest layout (\(MemoryLayout<SHA256Digest>.size) bytes)", msg, msgCap)
    }
    var d = SHA256.hash(data: Data())
    withUnsafeMutableBytes(of: &d) { dst in
        dst.copyMemory(from: UnsafeRawBufferPointer(start: digest, count: 32))
    }
    guard Array(d) == Array(UnsafeBufferPointer(start: digest, count: 32)) else {
        return report(failed, "digest bytes did not round-trip", msg, msgCap)
    }
    do {
        let signature = try key.signature(for: d)
        signature.rawRepresentation.copyBytes(to: rs, count: 64)
        return ok
    } catch {
        return report(failed, "sign: \(error)", msg, msgCap)
    }
}

// --- Sealing a secret to the enclave (the hybrid experiment, docs/POST_QUANTUM.md) ---
//
// A secret the enclave cannot hold as a key of its own (the seed of a scheme
// no chip signs) is encrypted to a key-agreement key the enclave does hold:
// HPKE (RFC 9180) in its base mode, with P-256, HKDF-SHA256 and AES-256-GCM.
// Opening it needs this device's enclave, which does the key agreement; the
// secret then is in this process's memory, where the caller wipes it. What
// the host keeps is the key's blob, HPKE's encapsulated key and the
// ciphertext. HPKE is in CryptoKit from macOS 14.

private let sealInfo = Data("agent-keys sealed secret v1".utf8)

/// Copy `data` to `out` if it fits, and say its length.
private func put(_ data: Data, _ out: UnsafeMutablePointer<UInt8>, _ cap: Int, _ len: UnsafeMutablePointer<Int>) -> Bool {
    guard data.count <= cap else { return false }
    data.copyBytes(to: out, count: data.count)
    len.pointee = data.count
    return true
}

/// Make a key-agreement key inside the Secure Enclave and encrypt `plain` to
/// it. Usable only on this device and while it is unlocked; no prompt.
@_cdecl("tpmse_seal")
public func tpmse_seal(
    _ plain: UnsafePointer<UInt8>, _ plainLen: Int,
    _ blob: UnsafeMutablePointer<UInt8>, _ blobCap: Int, _ blobLen: UnsafeMutablePointer<Int>,
    _ enc: UnsafeMutablePointer<UInt8>, _ encCap: Int, _ encLen: UnsafeMutablePointer<Int>,
    _ sealed: UnsafeMutablePointer<UInt8>, _ sealedCap: Int, _ sealedLen: UnsafeMutablePointer<Int>,
    _ msg: UnsafeMutablePointer<UInt8>, _ msgCap: Int
) -> Int32 {
    guard SecureEnclave.isAvailable else { return report(notAvailable, "no Secure Enclave on this Mac", msg, msgCap) }
    guard #available(macOS 14.0, *) else { return report(failed, "sealing needs macOS 14 or later", msg, msgCap) }
    var error: Unmanaged<CFError>?
    guard let access = SecAccessControlCreateWithFlags(
        nil, kSecAttrAccessibleWhenUnlockedThisDeviceOnly, .privateKeyUsage, &error
    ) else {
        return report(failed, "access control: \(String(describing: error?.takeRetainedValue()))", msg, msgCap)
    }
    do {
        let key = try SecureEnclave.P256.KeyAgreement.PrivateKey(accessControl: access)
        var sender = try HPKE.Sender(recipientKey: key.publicKey, ciphersuite: .P256_SHA256_AES_GCM_256, info: sealInfo)
        // this copy of the secret is zeroed after use; CryptoKit's own copies inside are not ours to reach
        var secret = Data(bytes: plain, count: plainLen)
        defer { secret.resetBytes(in: 0..<secret.count) }
        let ciphertext = try sender.seal(secret)
        guard put(key.dataRepresentation, blob, blobCap, blobLen),
              put(sender.encapsulatedKey, enc, encCap, encLen),
              put(ciphertext, sealed, sealedCap, sealedLen)
        else { return report(smallBuffer, "a part of the sealed secret does not fit its buffer", msg, msgCap) }
        return ok
    } catch {
        return report(failed, "seal: \(error)", msg, msgCap)
    }
}

/// Open what `tpmse_seal` made: the enclave does the key agreement with the
/// key in `blob`, and the secret is written to `plain`.
@_cdecl("tpmse_unseal")
public func tpmse_unseal(
    _ blob: UnsafePointer<UInt8>, _ blobLen: Int,
    _ enc: UnsafePointer<UInt8>, _ encLen: Int,
    _ sealed: UnsafePointer<UInt8>, _ sealedLen: Int,
    _ plain: UnsafeMutablePointer<UInt8>, _ plainCap: Int, _ plainLen: UnsafeMutablePointer<Int>,
    _ msg: UnsafeMutablePointer<UInt8>, _ msgCap: Int
) -> Int32 {
    guard SecureEnclave.isAvailable else { return report(notAvailable, "no Secure Enclave on this Mac", msg, msgCap) }
    guard #available(macOS 14.0, *) else { return report(failed, "sealing needs macOS 14 or later", msg, msgCap) }
    let key: SecureEnclave.P256.KeyAgreement.PrivateKey
    do {
        key = try SecureEnclave.P256.KeyAgreement.PrivateKey(dataRepresentation: Data(bytes: blob, count: blobLen))
    } catch {
        return report(badKey, "open: \(error)", msg, msgCap)
    }
    do {
        var recipient = try HPKE.Recipient(
            privateKey: key, ciphersuite: .P256_SHA256_AES_GCM_256, info: sealInfo,
            encapsulatedKey: Data(bytes: enc, count: encLen))
        // this copy of the secret is zeroed after it is handed over; CryptoKit's own copies are not ours to reach
        var secret = try recipient.open(Data(bytes: sealed, count: sealedLen))
        defer { secret.resetBytes(in: 0..<secret.count) }
        guard put(secret, plain, plainCap, plainLen) else {
            return report(smallBuffer, "the secret is \(secret.count) bytes", msg, msgCap)
        }
        return ok
    } catch {
        return report(failed, "unseal: \(error)", msg, msgCap)
    }
}

// --- ML-DSA-65 keys in the enclave (the hybrid experiment, docs/POST_QUANTUM.md) ---
//
// The owner's second key of the hybrid: a FIPS 204 ML-DSA-65 key the enclave
// makes and holds, as it holds a P-256 key. CryptoKit has it from macOS 26.
// It signs a 32-byte message as pure ML-DSA with an empty context, the form
// the experiment's on-chain check verifies. Same access rule as the P-256
// key: this device only, while unlocked, no prompt.

private let mldsaPublicBytes = 1952
private let mldsaSignatureBytes = 3309

@_cdecl("tpmse_mldsa_create")
public func tpmse_mldsa_create(
    _ blob: UnsafeMutablePointer<UInt8>, _ blobCap: Int, _ blobLen: UnsafeMutablePointer<Int>,
    _ pub: UnsafeMutablePointer<UInt8>,
    _ msg: UnsafeMutablePointer<UInt8>, _ msgCap: Int
) -> Int32 {
    guard SecureEnclave.isAvailable else { return report(notAvailable, "no Secure Enclave on this Mac", msg, msgCap) }
    guard #available(macOS 26.0, *) else { return report(notAvailable, "ML-DSA in the enclave needs macOS 26 or later", msg, msgCap) }
    var error: Unmanaged<CFError>?
    guard let access = SecAccessControlCreateWithFlags(
        nil, kSecAttrAccessibleWhenUnlockedThisDeviceOnly, .privateKeyUsage, &error
    ) else {
        return report(failed, "access control: \(String(describing: error?.takeRetainedValue()))", msg, msgCap)
    }
    do {
        let key = try SecureEnclave.MLDSA65.PrivateKey(accessControl: access)
        let raw = key.publicKey.rawRepresentation
        guard raw.count == mldsaPublicBytes else { return report(failed, "public key is \(raw.count) bytes", msg, msgCap) }
        guard put(key.dataRepresentation, blob, blobCap, blobLen) else {
            return report(smallBuffer, "key blob is \(key.dataRepresentation.count) bytes", msg, msgCap)
        }
        raw.copyBytes(to: pub, count: mldsaPublicBytes)
        return ok
    } catch {
        return report(failed, "create: \(error)", msg, msgCap)
    }
}

@_cdecl("tpmse_mldsa_public")
public func tpmse_mldsa_public(
    _ blob: UnsafePointer<UInt8>, _ blobLen: Int,
    _ pub: UnsafeMutablePointer<UInt8>,
    _ msg: UnsafeMutablePointer<UInt8>, _ msgCap: Int
) -> Int32 {
    guard SecureEnclave.isAvailable else { return report(notAvailable, "no Secure Enclave on this Mac", msg, msgCap) }
    guard #available(macOS 26.0, *) else { return report(notAvailable, "ML-DSA in the enclave needs macOS 26 or later", msg, msgCap) }
    do {
        let key = try SecureEnclave.MLDSA65.PrivateKey(dataRepresentation: Data(bytes: blob, count: blobLen))
        let raw = key.publicKey.rawRepresentation
        guard raw.count == mldsaPublicBytes else { return report(failed, "public key is \(raw.count) bytes", msg, msgCap) }
        raw.copyBytes(to: pub, count: mldsaPublicBytes)
        return ok
    } catch {
        return report(badKey, "open: \(error)", msg, msgCap)
    }
}

/// Signs a 32-byte message as pure ML-DSA-65 with an empty context; writes 3309 bytes.
@_cdecl("tpmse_mldsa_sign")
public func tpmse_mldsa_sign(
    _ blob: UnsafePointer<UInt8>, _ blobLen: Int,
    _ message: UnsafePointer<UInt8>,
    _ sig: UnsafeMutablePointer<UInt8>,
    _ msg: UnsafeMutablePointer<UInt8>, _ msgCap: Int
) -> Int32 {
    guard SecureEnclave.isAvailable else { return report(notAvailable, "no Secure Enclave on this Mac", msg, msgCap) }
    guard #available(macOS 26.0, *) else { return report(notAvailable, "ML-DSA in the enclave needs macOS 26 or later", msg, msgCap) }
    let key: SecureEnclave.MLDSA65.PrivateKey
    do {
        key = try SecureEnclave.MLDSA65.PrivateKey(dataRepresentation: Data(bytes: blob, count: blobLen))
    } catch {
        return report(badKey, "open: \(error)", msg, msgCap)
    }
    do {
        let signature = try key.signature(for: Data(bytes: message, count: 32))
        guard signature.count == mldsaSignatureBytes else {
            return report(failed, "signature is \(signature.count) bytes", msg, msgCap)
        }
        signature.copyBytes(to: sig, count: mldsaSignatureBytes)
        return ok
    } catch {
        return report(failed, "sign: \(error)", msg, msgCap)
    }
}

/// Whether `sig` (3309 bytes) is the signature of the 32-byte `message` under
/// the ML-DSA-65 public key `pub` (1952 bytes), pure and with an empty
/// context. The public key is built from these bytes alone and not from a
/// private key: it is how a key file's stored public key is held to the key
/// the enclave signs with (#389). `badKey` when the signature does not verify.
@_cdecl("tpmse_mldsa_verify")
public func tpmse_mldsa_verify(
    _ pub: UnsafePointer<UInt8>,
    _ message: UnsafePointer<UInt8>,
    _ sig: UnsafePointer<UInt8>,
    _ msg: UnsafeMutablePointer<UInt8>, _ msgCap: Int
) -> Int32 {
    guard #available(macOS 26.0, *) else { return report(notAvailable, "ML-DSA needs macOS 26 or later", msg, msgCap) }
    do {
        let key = try MLDSA65.PublicKey(rawRepresentation: Data(bytes: pub, count: mldsaPublicBytes))
        let valid = key.isValidSignature(Data(bytes: sig, count: mldsaSignatureBytes), for: Data(bytes: message, count: 32))
        return valid ? ok : report(badKey, "the signature does not verify under the public key", msg, msgCap)
    } catch {
        return report(failed, "public key: \(error)", msg, msgCap)
    }
}
