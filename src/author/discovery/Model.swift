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
private struct TestDraft: Encodable {
    @Guide(description: "A complete miniature scenario. Include a concrete input fixture, all example values and the specific artifact to edit. At most 100 words.")
    var setup: String
    @Guide(description: "A realistic user request to produce a specific artifact from that material") var task: String
    @Guide(description: "One sentence of prose specifying the correct observable outcome from the supplied facts. No code, no assert statements.") var expected: String
    @Guide(description: "Three short checks of the artifact. The first must test the relevant skill rule. Use only values given in setup or task.", .count(3)) var checks: [String]
    @Guide(description: "A plausible wrong answer and why it fails") var counterexample: String
}

@Generable
private struct Audit: Encodable {
    var needs_revision: Bool
    @Guide(description: "One concrete finding grounded in the supplied evidence. Include a repair if needed.")
    var reason: String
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
        let answer = try await session.respond(to: prompt, generating: TestDraft.self, options: options)
        return try JSONEncoder().encode(answer.content)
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
