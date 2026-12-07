import Greeter
import XCTest

final class GreeterTests: XCTestCase {
    func testGreetsByName() {
        XCTAssertEqual(Greeter().greet("Chronicle"), "Hello, Chronicle!")
    }
}
