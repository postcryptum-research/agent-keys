// The LAN session's two requests (docs/MOBILE_OWNER_DESIGN.md §3.3): fetch the request, post the
// answer. Plain HTTP to the laptop; integrity comes from the QR's commitment and its secret.

import Foundation

/// The laptop's reply to a POST: `confirmed` when it is the confirmation MAC under the session's secret.
struct Reply {
    let code: Int
    let text: String
    let confirmed: Bool

    var description: String {
        if confirmed { return "confirmed by the laptop" }
        if code == 200 { return "HTTP 200 without the laptop's confirmation — not the laptop's answer" }
        return "HTTP \(code): \(text.prefix(300))"
    }
}

enum Http {
    static let maxRequestBytes = 64 * 1024
    private static let session = URLSession(configuration: .ephemeral)

    /// A fetch of the request: how long one try may wait (the laptop on the local network answers in
    /// milliseconds), how long tries go on after the first, and the pause between them. Short tries made
    /// often, so that each takes the network the phone has by then (2026-11-29: one try of ten seconds
    /// over mobile data outlasted a phone's Wi-Fi coming back).
    static let tryTimeout: TimeInterval = 5
    static let retryWindow: TimeInterval = 30
    static let retryPause: UInt64 = 1_000_000_000

    /// The errors of a try that did not reach the laptop: the network of a phone just woken, or held
    /// by the first use of the local network, whose permission prompt it waits behind.
    static let unreached: Set<URLError.Code> = [.cannotConnectToHost, .networkConnectionLost, .notConnectedToInternet, .timedOut, .cannotFindHost, .dnsLookupFailed]

    /// The request is a few KiB; anything past 64 KiB is not ours. A try that does not reach the
    /// laptop is made again, for `retryWindow` from the first; an answer from the laptop, whatever
    /// it is, is final. The laptop serves the request to every fetch that carries the session's
    /// token, so a try made again changes nothing there (docs/PHONE_SESSION.md).
    static func get(_ url: String) async throws -> Data {
        guard let url = URL(string: url) else { throw Failure("the session URL is not a URL") }
        let started = Date()
        while true {
            do {
                let (stream, response) = try await session.bytes(for: URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: tryTimeout))
                let code = (response as? HTTPURLResponse)?.statusCode ?? 0
                guard code == 200 else { throw Failure("HTTP \(code)") }
                var body = Data()
                for try await byte in stream {
                    body.append(byte)
                    if body.count > maxRequestBytes { throw Failure("the request exceeds \(maxRequestBytes / 1024) KiB; refusing") }
                }
                return body
            } catch let e as URLError where unreached.contains(e.code) && Date().timeIntervalSince(started) < retryWindow {
                try await Task.sleep(nanoseconds: retryPause)
            }
        }
    }

    /// Every answer of a session carries the MAC of the QR's secret, so the laptop knows it comes
    /// from the phone that scanned the QR. `timeout`: a sign response is answered at once; an
    /// enrollment answer may be held while the owner confirms the fingerprint on the laptop.
    static func post(_ qr: FfiQr, _ body: Data, timeout: TimeInterval = 10) async throws -> Reply {
        guard let url = URL(string: qr.url) else { throw Failure("the session URL is not a URL") }
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: timeout)
        request.httpMethod = "POST"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.setValue(try answerMac(secret: qr.secret, body: body), forHTTPHeaderField: answerMacHeader())
        let (data, response) = try await session.upload(for: request, from: body)
        let code = (response as? HTTPURLResponse)?.statusCode ?? 0
        let text = String(decoding: data.prefix(4096), as: UTF8.self)
        // only the laptop can write this: a bare 200 could come from any host in the path that dropped our POST
        return Reply(code: code, text: text, confirmed: code == 200 && verifyConfirmation(secret: qr.secret, answerBody: body, reply: text))
    }
}
