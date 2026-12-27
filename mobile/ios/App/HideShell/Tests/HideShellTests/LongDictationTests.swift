import XCTest
@testable import HideShell

/// Which of the system's languages a dictation is written in (`LongDictation.match`): the asked region, else the same
/// language's in one steady order, and never another script. The recognition itself needs a phone: the simulator has no
/// model it can run.
@available(iOS 26.0, *)
final class LongDictationTests: XCTestCase {
    private let supported = ["en-GB", "ko-KR", "zh-TW", "en-US", "zh-CN"].map(Locale.init(identifier:))
    private func match(_ language: String) -> String? { LongDictation.match(language, in: supported)?.identifier(.bcp47) }

    func testTheAskedRegionThenTheSameLanguageAndNeverAnotherScript() {
        XCTAssertEqual(match("ko-KR"), "ko-KR")
        XCTAssertEqual(match("ko-US"), "ko-KR")
        XCTAssertEqual(match("en"), "en-US")
        XCTAssertEqual(match("en-GH"), "en-GB")
        XCTAssertEqual(match("zh-Hans"), "zh-CN")
        XCTAssertEqual(match("zh-HK"), "zh-TW")
        XCTAssertNil(match("fi-FI"))
    }
}
