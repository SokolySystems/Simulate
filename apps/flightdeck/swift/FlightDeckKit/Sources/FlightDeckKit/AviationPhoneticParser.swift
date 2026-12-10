import Foundation

/// Normalizes spoken NATO phonetic aviation identifiers and direct FAA/ICAO codes into uppercase tokens.
///
/// Examples:
/// - `"November five one"` -> `"N51"`
/// - `"Kilo Delta Oscar Victor"` -> `"KDOV"`
/// - `"four seven november"` -> `"47N"`
/// - `"N51"` -> `"N51"`
public enum AviationPhoneticParser {
    private static let tokenMap: [String: String] = [
        // NATO phonetic alphabet
        "alpha": "A", "alfa": "A",
        "bravo": "B",
        "charlie": "C",
        "delta": "D",
        "echo": "E",
        "foxtrot": "F",
        "golf": "G",
        "hotel": "H",
        "india": "I",
        "juliet": "J", "juliett": "J",
        "kilo": "K",
        "lima": "L",
        "mike": "M",
        "november": "N",
        "oscar": "O",
        "papa": "P",
        "quebec": "Q",
        "romeo": "R",
        "sierra": "S",
        "tango": "T",
        "uniform": "U",
        "victor": "V",
        "whiskey": "W", "whisky": "W",
        "xray": "X", "x-ray": "X",
        "yankee": "Y",
        "zulu": "Z",
        // Spoken aviation digits
        "zero": "0", "oh": "0",
        "one": "1", "wun": "1",
        "two": "2", "too": "2",
        "three": "3", "tree": "3",
        "four": "4", "fower": "4",
        "five": "5", "fife": "5",
        "six": "6",
        "seven": "7",
        "eight": "8", "ait": "8",
        "nine": "9", "niner": "9",
    ]

    /// Converts spoken or spaced identifier phrases into a compact uppercase identifier (`"N51"`, `"KDOV"`).
    public static func normalizeIdentifier(_ raw: String) -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return "" }

        let cleaned = trimmed
            .lowercased()
            .replacingOccurrences(of: "-", with: " ")
            .replacingOccurrences(of: ",", with: " ")
            .replacingOccurrences(of: ".", with: " ")

        let words = cleaned
            .split(whereSeparator: { $0.isWhitespace })
            .map(String.init)

        // Single compact token like "n51" or "kdov"
        if words.count == 1, let single = words.first {
            if let mapped = tokenMap[single] {
                return mapped
            }
            return filterAlphanumericUppercase(single)
        }

        // Multi-word phrase: map phonetic words or keep short alphanumeric fragments ("N 5 1", "November 51")
        var assembled = ""
        for word in words {
            if let mapped = tokenMap[word] {
                assembled.append(mapped)
            } else {
                let alnum = filterAlphanumericUppercase(word)
                if !alnum.isEmpty {
                    assembled.append(alnum)
                }
            }
        }
        return assembled
    }

    private static func filterAlphanumericUppercase(_ input: String) -> String {
        let scalars = input
            .uppercased()
            .unicodeScalars
            .filter { ($0.value >= 65 && $0.value <= 90) || ($0.value >= 48 && $0.value <= 57) }
        return String(String.UnicodeScalarView(scalars))
    }
}
