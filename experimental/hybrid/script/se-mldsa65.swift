// Makes a fresh ML-DSA-65 key in the Secure Enclave, signs one 32-byte message with it as the system
// signs by default (pure ML-DSA, empty context), checks the signature with the system's own verifier,
// and prints the public key and the signature in hex. Ordinary use of the public API only: the key is
// not stored anywhere, no key blob is read back in or changed, and nothing is asked of the user.
import CryptoKit
import Foundation

func bytes(_ hex: String) -> Data {
    var out = Data()
    var index = hex.startIndex
    while index < hex.endIndex {
        let next = hex.index(index, offsetBy: 2)
        out.append(UInt8(hex[index..<next], radix: 16)!)
        index = next
    }
    return out
}

let argument = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : ""
let digestHex = argument.hasPrefix("0x") ? String(argument.dropFirst(2)) : argument
guard digestHex.count == 64 else {
    FileHandle.standardError.write("usage: se-mldsa65.swift <64 hex digits>\n".data(using: .utf8)!)
    exit(2)
}
guard SecureEnclave.isAvailable else {
    FileHandle.standardError.write("no Secure Enclave on this machine\n".data(using: .utf8)!)
    exit(3)
}
if #available(macOS 26.0, *) {
    do {
        let message = bytes(digestHex)
        let key = try SecureEnclave.MLDSA65.PrivateKey()
        let signature = try key.signature(for: message)
        let valid = key.publicKey.isValidSignature(signature, for: message)
        let publicKey = key.publicKey.rawRepresentation
        print("public key bytes: \(publicKey.count)")
        print("signature bytes: \(signature.count)")
        print("the system's own verifier: \(valid)")
        print("pk 0x" + publicKey.map { String(format: "%02x", $0) }.joined())
        print("sig 0x" + signature.map { String(format: "%02x", $0) }.joined())
    } catch {
        FileHandle.standardError.write("failed: \(error)\n".data(using: .utf8)!)
        exit(4)
    }
} else {
    FileHandle.standardError.write("this system has no ML-DSA in CryptoKit\n".data(using: .utf8)!)
    exit(5)
}
