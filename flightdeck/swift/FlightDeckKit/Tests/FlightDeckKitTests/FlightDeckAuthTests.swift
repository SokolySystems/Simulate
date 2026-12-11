import CryptoKit
import Foundation
import Testing
@testable import FlightDeckAuth

struct FlightDeckAuthTests {
    @Test("Audience origin: https only, lowercase host, default port dropped, path ignored")
    func originNormalization() throws {
        let cases: [(String, String?)] = [
            ("https://api-test.sokoly.systems", "https://api-test.sokoly.systems"),
            ("https://api-test.sokoly.systems/", "https://api-test.sokoly.systems"),
            ("https://API-Test.Sokoly.Systems/v1/x?y=1", "https://api-test.sokoly.systems"),
            ("https://api-test.sokoly.systems:443", "https://api-test.sokoly.systems"),
            ("https://relay.example:8443/a", "https://relay.example:8443"),
            ("https://user@relay.example", nil),
        ]
        for (raw, want) in cases {
            let url = try #require(URL(string: raw))
            #expect(AerocredRelayAuthorizer.origin(of: url)?.absoluteString == want, "\(raw)")
        }
        #expect(throws: RelayAuthorizationError.self) {
            try AerocredRelayAuthorizer(serverURL: URL(string: "http://api-test.sokoly.systems")!, signer: SoftwareSigner())
        }
    }

    @Test("Device JWK is P-256 with 32-byte coordinates; signatures are 64-byte r||s")
    func jwkAndSignatureShape() throws {
        let signer = SoftwareSigner()
        let jwk = try #require(
            JSONSerialization.jsonObject(with: Data(signer.publicJwkJson.utf8)) as? [String: String]
        )
        #expect(jwk["kty"] == "EC" && jwk["crv"] == "P-256")
        for coord in ["x", "y"] {
            let b64 = try #require(jwk[coord])
            #expect(!b64.contains("=") && !b64.contains("+") && !b64.contains("/"))
            #expect(b64.count == 43, "32 bytes base64url without padding")
        }
        let sig = try signer.sign(Data("header.payload".utf8))
        #expect(sig.count == 64)
    }

    @Test("Static bearer authorizer sets the header only when a token is present")
    func staticBearer() async throws {
        var req = URLRequest(url: URL(string: "https://example.test")!)
        try await StaticBearerAuthorizer(token: "  t0k  ").authorize(&req)
        #expect(req.value(forHTTPHeaderField: "Authorization") == "Bearer t0k")
        var empty = URLRequest(url: URL(string: "https://example.test")!)
        try await StaticBearerAuthorizer(token: "").authorize(&empty)
        #expect(empty.value(forHTTPHeaderField: "Authorization") == nil)
    }
}
