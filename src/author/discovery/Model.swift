import Foundation
import FoundationModels

@Generable
private struct Idea: Encodable {
    @Guide(description: "Copy 3 to 10 consecutive words exactly from the skill, preserving spelling") var quote: String
    @Guide(description: "Unique behavior to test, 2 to 6 words") var title: String
    @Guide(description: "Specific mistake in this domain") var failure: String
    @Guide(description: "Concrete consequence for the user") var risk: String
    @Guide(.range(1...5)) var impact: Int
    @Guide(.range(1...5)) var frequency: Int
}

@Generable
private struct Review: Encodable {
    @Guide(.count(5)) var ideas: [Idea]
}

@Generable
private struct Decision {
    @Guide(description: "Short field name that does not give away the result") var name: String
    @Guide(description: "Correct value from the records, including units") var value: String
    @Guide(description: "Different value from a plausible mistake, same units") var mistake: String
}

@Generable
private struct Exercise {
    @Guide(description: "Concrete situation, reader, exact precedence rule and boundary") var setup: String
    @Guide(description: "Three actual source records with all values needed to solve the task", .count(3))
    var records: [String]
    @Guide(description: "Ask only for the two correct findings. Do not mention errors, shortcuts or formatting.") var task: String
    @Guide(description: "Main decision governed by the cited rule") var primary: Decision
    @Guide(description: "A second, different field that catches a regression") var secondary: Decision

    // Keep the two controls independent. A bad answer changes just one decision.
    func draft() -> [String: Any] {
        let first = "| \(primary.name) | \(primary.value) |"
        let second = "| \(secondary.name) | \(secondary.value) |"
        let wrong = "| \(primary.name) | \(primary.mistake) |"
        let other = "| \(secondary.name) | \(secondary.mistake) |"
        let header = "| Field | Result |\n| --- | --- |\n"
        return [
            "setup": ([setup] + records).joined(separator: "\n"),
            "task": task + "\nUse a Markdown table with columns Field and Result. Give exactly two rows, in either order. Use spaces around each cell, as in | name | value |. Use the field names \(primary.name) and \(secondary.name).",
            "expected": header + first + "\n" + second,
            "alternative": header + second + "\n" + first,
            "counterexample": header + wrong + "\n" + second,
            "second_mistake": header + first + "\n" + other,
            "checks": ["+" + first, "+" + second, "-" + wrong]
        ]
    }
}

@Generable
private struct Audit: Encodable {
    @Guide(description: "Derive both values from the actual records, then compare to the proposed result")
    var reason: String
    @Guide(description: "True for a material error or missing evidence")
    var needs_revision: Bool
}

// Each call owns one session. There is no shared transcript or tool access.
private func generate(_ instructions: String, _ prompt: String, _ stage: UInt8) async throws -> Data {
    let session = LanguageModelSession(model: SystemLanguageModel.default, tools: [], instructions: instructions)
    let options = GenerationOptions(temperature: 0.4, maximumResponseTokens: 1600)
    if stage == 3 {
        let answer = try await session.respond(to: prompt, options: options)
        return try JSONEncoder().encode(answer.content)
    }
    if stage == 2 {
        let answer = try await session.respond(to: prompt, generating: Audit.self, options: options)
        return try JSONEncoder().encode(answer.content)
    }
    if stage == 1 {
        let answer = try await session.respond(to: prompt, generating: Exercise.self, options: options)
        return try JSONSerialization.data(withJSONObject: answer.content.draft())
    }
    let answer = try await session.respond(to: prompt, generating: Review.self, options: options)
    return try JSONEncoder().encode(answer.content)
}

// Only the worker writes data, and the caller reads it after the semaphore.
private final class Reply: @unchecked Sendable {
    let ready = DispatchSemaphore(value: 0)
    var data: Data?
    var error = -4
}

@_cdecl("mdbench_generate")
public func runModel(_ policy: UnsafePointer<CChar>, _ data: UnsafePointer<CChar>,
                     _ stage: UInt8, _ buffer: UnsafeMutablePointer<UInt8>, _ capacity: Int,
                     _ stopped: @convention(c) (UnsafeRawPointer) -> Bool,
                     _ context: UnsafeRawPointer) -> Int {
    guard SystemLanguageModel.default.isAvailable else { return -1 }
    let instructions = String(cString: policy)
    let prompt = String(cString: data)
    let reply = Reply()
    let job = Task.detached {
        defer { reply.ready.signal() }
        do {
            reply.data = try await generate(instructions, prompt, stage)
        } catch LanguageModelSession.GenerationError.exceededContextWindowSize {
            reply.error = -5
        } catch LanguageModelSession.GenerationError.refusal,
                LanguageModelSession.GenerationError.guardrailViolation {
            reply.error = -6
        } catch LanguageModelSession.GenerationError.rateLimited {
            reply.error = -7
        } catch LanguageModelSession.GenerationError.decodingFailure {
            reply.error = -8
        } catch {
            reply.error = -4
        }
    }
    let deadline = DispatchTime.now() + .seconds(120)
    while reply.ready.wait(timeout: .now() + .milliseconds(100)) == .timedOut {
        if stopped(context) { job.cancel(); return -2 }
        if DispatchTime.now() >= deadline { job.cancel(); return -3 }
    }
    guard let result = reply.data, result.count <= capacity else { return reply.error }
    result.copyBytes(to: buffer, count: result.count)
    return result.count
}
