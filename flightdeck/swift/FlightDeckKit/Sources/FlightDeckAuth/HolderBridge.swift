import Foundation
import flightdeck_ffiFFI

/// Metadata of a stored credential, read without verifying it.
public struct CredentialInfo: Sendable, Equatable {
    public let issuer: String
    public let vct: String
    public let validFrom: Date?
    public let expiresAt: Date?
    public let holderThumbprint: String
    /// `nil` when no device key was given.
    public let boundToDevice: Bool?
}

/// First half of a presentation: what to sign and what to send back.
public struct PreparedPresentation: Sendable, Equatable {
    public let nonce: String
    public let pending: String
    public let signingInput: String
}

/// An error reported by the Rust holder (`code` is the Rust variant name).
public enum HolderError: Error, LocalizedError, Equatable, Sendable {
    case holder(code: String, message: String)
    case invalidResponse(String)

    public var errorDescription: String? {
        switch self {
        case let .holder(code, message): return "\(code): \(message)"
        case let .invalidResponse(detail): return "Invalid holder response: \(detail)"
        }
    }
}

/// The three holder calls. Code in this target only uses this protocol, so the
/// hand-written C ABI below can be swapped for UniFFI without touching callers.
public protocol HolderBridge: Sendable {
    func inspect(credential: String, deviceJwkJson: String?) throws -> CredentialInfo
    func prepare(credential: String, expectedAudience: String, challengeJson: String, now: Date) throws
        -> PreparedPresentation
    func finish(pending: String, signature: Data) throws -> String
}

/// `HolderBridge` over the `flightdeck_aerocred_*` C functions.
public struct CHolderBridge: HolderBridge {
    public init() {}

    public func inspect(credential: String, deviceJwkJson: String?) throws -> CredentialInfo {
        let obj = try credential.withCString { cred in
            if let deviceJwkJson {
                return try deviceJwkJson.withCString { jwk in
                    try Self.decode(flightdeck_aerocred_inspect_credential(cred, jwk))
                }
            }
            return try Self.decode(flightdeck_aerocred_inspect_credential(cred, nil))
        }
        guard let issuer = obj["issuer"] as? String,
              let vct = obj["vct"] as? String,
              let thumbprint = obj["holderThumbprint"] as? String
        else { throw HolderError.invalidResponse("inspect: missing fields") }
        return CredentialInfo(
            issuer: issuer,
            vct: vct,
            validFrom: Self.date(obj["validFrom"]),
            expiresAt: Self.date(obj["expiresAt"]),
            holderThumbprint: thumbprint,
            boundToDevice: obj["boundToDevice"] as? Bool
        )
    }

    public func prepare(credential: String, expectedAudience: String, challengeJson: String, now: Date) throws
        -> PreparedPresentation
    {
        let obj = try credential.withCString { cred in
            try expectedAudience.withCString { aud in
                try challengeJson.withCString { challenge in
                    try Self.decode(
                        flightdeck_aerocred_prepare_presentation(
                            cred, aud, challenge, Int64(now.timeIntervalSince1970.rounded(.down))
                        )
                    )
                }
            }
        }
        guard let nonce = obj["nonce"] as? String,
              let pending = obj["pending"] as? String,
              let input = obj["signingInput"] as? String
        else { throw HolderError.invalidResponse("prepare: missing fields") }
        return PreparedPresentation(nonce: nonce, pending: pending, signingInput: input)
    }

    public func finish(pending: String, signature: Data) throws -> String {
        let obj = try pending.withCString { pend in
            try signature.withUnsafeBytes { raw in
                try Self.decode(
                    flightdeck_aerocred_finish_presentation(
                        pend, raw.bindMemory(to: UInt8.self).baseAddress, raw.count
                    )
                )
            }
        }
        guard let presentation = obj["presentation"] as? String else {
            throw HolderError.invalidResponse("finish: missing presentation")
        }
        return presentation
    }

    private static func decode(_ buf: FlightDeckByteBuffer) throws -> [String: Any] {
        defer { flightdeck_byte_buffer_free(buf) }
        guard let ptr = buf.ptr, buf.len > 0 else { throw HolderError.invalidResponse("empty buffer") }
        let data = Data(bytes: ptr, count: buf.len)
        guard let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw HolderError.invalidResponse("not a JSON object")
        }
        if let err = obj["error"] as? [String: Any] {
            throw HolderError.holder(
                code: err["code"] as? String ?? "Error",
                message: err["message"] as? String ?? ""
            )
        }
        return obj
    }

    private static func date(_ value: Any?) -> Date? {
        (value as? NSNumber).map { Date(timeIntervalSince1970: $0.doubleValue) }
    }
}
