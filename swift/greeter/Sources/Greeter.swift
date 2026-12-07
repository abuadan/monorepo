import Logging

/// Builds greetings and logs each one it makes.
public struct Greeter {
    private let logger: Logger

    public init(label: String = "monorepo.greeter") {
        self.logger = Logger(label: label)
    }

    public func greet(_ name: String) -> String {
        let greeting = "Hello, \(name)!"
        logger.debug("greeted", metadata: ["name": "\(name)"])
        return greeting
    }
}
