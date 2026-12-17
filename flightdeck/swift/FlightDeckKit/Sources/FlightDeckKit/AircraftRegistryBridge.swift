import Foundation
import flightdeck_ffiFFI

/// Civil aviation registration authority inferred offline from ICAO Annex 7 nationality marks.
public enum RegistryAuthority: String, Codable, Sendable, Equatable {
    case usFaa = "us_faa"
    case chinaCaac = "china_caac"
    case taiwanCaa = "taiwan_caa"
    case hongKongCad = "hong_kong_cad"
    case macauAacm = "macau_aacm"
    case germanyLba = "germany_lba"
    case germanyBundeswehr = "germany_bundeswehr"
    case franceDgac = "france_dgac"
    case switzerlandFoca = "switzerland_foca"
    case austriaAustroControl = "austria_austro_control"
    case netherlandsIlt = "netherlands_ilt"
    case italyEnac = "italy_enac"
    case spainAesa = "spain_aesa"
    case canadaTc = "canada_tc"
    case ukCaa = "uk_caa"
    case australiaCasa = "australia_casa"
    case newZealandCaa = "new_zealand_caa"
    case japanJcab = "japan_jcab"
    case southKoreaMolit = "south_korea_molit"
    case singaporeCaas = "singapore_caas"
    case brazilAnac = "brazil_anac"
    case unknown
}

/// Registration status parsed from a civil aviation registry lookup.
public enum RecordStatus: String, Codable, Sendable, Equatable {
    case valid
    case reserved
    case deregistered
    case unknown
}

/// Offline tail classification and authority routing result from `aircraft-registry`.
public struct RegistrationClassification: Codable, Sendable, Equatable {
    public var rawInput: String
    public var normalized: String
    public var authority: RegistryAuthority
    public var authorityLabel: String
    public var countryIso2: String?
    public var lookupUrl: String?
    public var supportsOnlineLookup: Bool
    public var modeSHexOffline: String?
    public var classHint: String?
    public var wakeHint: String?
}

/// Structured aircraft registration details parsed by `aircraft-registry`.
public struct AircraftRegistryRecord: Codable, Sendable, Equatable {
    public var registration: String
    public var authority: RegistryAuthority
    public var status: RecordStatus
    public var manufacturer: String?
    public var model: String?
    public var mfrYear: String?
    public var aircraftTypeDesc: String?
    public var engineTypeDesc: String?
    public var engineManufacturer: String?
    public var engineModel: String?
    public var classification: String?
    public var serialNumber: String?
    public var modeSHex: String?
    public var expirationDate: String?
    public var suggestedIcaoType: String?
    public var suggestedWake: String?
    public var suggestedTypDescription: String?
    public var suggestedDisplayName: String?
}

public enum AircraftRegistryError: Error, LocalizedError, Sendable, Equatable {
    case unavailable(String)
    case network(String)
    case rust(code: String, message: String)
    case decoding(String)

    public var errorDescription: String? {
        switch self {
        case let .unavailable(msg), let .network(msg), let .decoding(msg):
            return msg
        case let .rust(_, msg):
            return msg
        }
    }
}

/// Bridge into Rust `aircraft-registry` for offline tail classification and on-demand civil registry lookup.
public enum AircraftRegistryBridge {
    private static let decoder = JSONDecoder()

    public static func classify(_ rawTail: String) throws -> RegistrationClassification {
        let data = try readBuffer {
            rawTail.withCString { flightdeck_aircraft_classify_json($0) }
        }
        return try decodeJSON(RegistrationClassification.self, from: data)
    }

    public static func parseLookupResponse(
        authority: RegistryAuthority,
        normalizedTail: String,
        body: String
    ) throws -> AircraftRegistryRecord {
        let data = try readBuffer {
            authority.rawValue.withCString { authPtr in
                normalizedTail.withCString { tailPtr in
                    body.withCString { bodyPtr in
                        flightdeck_aircraft_parse_lookup_json(authPtr, tailPtr, bodyPtr)
                    }
                }
            }
        }
        return try decodeJSON(AircraftRegistryRecord.self, from: data)
    }

    public static func lookup(
        tail rawTail: String,
        session: URLSession = .shared
    ) async throws -> AircraftRegistryRecord {
        let info = try classify(rawTail)
        guard info.supportsOnlineLookup,
              let urlString = info.lookupUrl,
              let url = URL(string: urlString) else {
            throw AircraftRegistryError.unavailable(
                "Online pre-fill is not yet available for \(info.authorityLabel)."
            )
        }
        var request = URLRequest(url: url)
        request.timeoutInterval = 10
        request.setValue("Mozilla/5.0 (compatible; FlightDeck/1.0)", forHTTPHeaderField: "User-Agent")

        let (data, response): (Data, URLResponse)
        do {
            (data, response) = try await session.data(for: request)
        } catch {
            throw AircraftRegistryError.network(error.localizedDescription)
        }
        if let http = response as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
            throw AircraftRegistryError.network("Registry returned HTTP \(http.statusCode).")
        }
        guard let body = String(data: data, encoding: .utf8) ?? String(data: data, encoding: .isoLatin1) else {
            throw AircraftRegistryError.decoding("Registry response was not decodable text.")
        }
        return try parseLookupResponse(
            authority: info.authority,
            normalizedTail: info.normalized,
            body: body
        )
    }

    private struct RustErrorEnvelope: Decodable {
        struct ErrorBody: Decodable {
            var code: String
            var message: String
        }
        var error: ErrorBody
    }

    private static func decodeJSON<T: Decodable>(_ type: T.Type, from data: Data) throws -> T {
        do {
            return try decoder.decode(T.self, from: data)
        } catch {
            throw AircraftRegistryError.decoding("Failed to decode \(T.self): \(error.localizedDescription)")
        }
    }

    private static func readBuffer(_ call: () -> FlightDeckByteBuffer) throws -> Data {
        let buf = call()
        defer { flightdeck_byte_buffer_free(buf) }
        guard let ptr = buf.ptr, buf.len > 0 else {
            throw AircraftRegistryError.decoding("Empty FFI byte buffer.")
        }
        let data = Data(bytes: ptr, count: buf.len)
        if let errEnv = try? decoder.decode(RustErrorEnvelope.self, from: data) {
            throw AircraftRegistryError.rust(code: errEnv.error.code, message: errEnv.error.message)
        }
        return data
    }
}
