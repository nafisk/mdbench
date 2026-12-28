# Use signed-in CLIs to draft and answer skill tests

Use your existing [Codex](https://developers.openai.com/codex/cli/reference/)
and [Antigravity](https://antigravity.google/docs/cli/headless/) clients.
mdBench saves a model preference in the current private history. The clients
own sign-in, credential storage, account selection and logout.

| Choice | Sign in outside mdBench | Check in the picker with C |
| --- | --- | --- |
| Astra | Run `codex login` and choose ChatGPT | `codex login status` reports a ChatGPT sign-in |
| Neon XHigh | Open `agy` and sign in | `agy models` lists `gemini-4-neon-xhigh` |
| Astra + Neon XHigh | Sign in to both | Both checks must succeed before sharing |

If `agy` is outside your shell path, try `~/.gemini/bin/agy`. mdBench looks
there, in `~/.local/bin` and in the standard system and Homebrew directories
on your path. It requires executable files owned by you or root without group
or public write access. Use the default client profiles in your home directory.

**Installed** means mdBench located the executable. **Signed in** does not
prove access to Astra. **Model listed** does not prove a current Google
sign-in. The checks may contact the client services. They never include a
skill or start generation. If a check fails, sign in or update the client
outside mdBench and press **C** again. A saved choice does not fall back
to another model.

## What gets shared

Opening Settings, saving a preference and previewing a draft or run stay
local. For each approval, read the providers, material to share and request
limit. Approve only for accounts with included usage and extra billing
disabled. mdBench blocks detected API-key and metered modes. It cannot
verify all billing settings, measure client-internal retries or guarantee
a provider's final charges. If those limits are uncertain, use Recorded
tests or Apple on device.

The initial reviews use the captured Markdown and, for a follow-up, earlier
titles. Gap reviews can see topics already covered. The writer receives the
skill and selected idea. The independent reviewer receives only the cited rule
and one test, including the proposed answer. In combined mode Astra
(`gpt-6.3-astra`) and Neon (`gemini-4-neon-xhigh`) alternate skill reviews.
Astra writes each draft. Neon reviews it. Local history records the requested
models, proposals and independent findings.

[Review and score a copy](cli.md#score-skill-tests-locally) under a separate
approval. Each selected model sees the original skill, setup and task. Its
answer request excludes checks, reference answers, deliberate mistakes,
reviewer notes and other answers. mdBench scores the returned text locally.
In combined mode both clients must pass their account checks before either
receives the assignment. If a client fails during a run, further requests
stop and unfinished answers stay unscored. A failed request may still use
provider quota.

Each request starts a fresh CLI process in an empty private directory.
Prompts travel over stdin. The child gets a minimal environment without
inherited API keys. mdBench requests read-only or sandboxed operation,
disables tools where supported and rejects reported tool activity. Trusted
client settings, hooks, account retention and limits remain relevant.
These text exercises do not qualify a client for the isolated live pack
runner. Model IDs identify what mdBench requested. They cannot attest to
a provider's internal routing. A client may retain its own history. Only
share skills suitable for the selected providers.

## Verification

Run `python3 -B tests/model_selection.py target/debug/mdbench` after a
`tui,on-device` build. The script creates synthetic clients under a temporary
home and drives the binary through both the CLI and a terminal. It does
not use real accounts. Live generation needs separate verification.

An optional macOS rehearsal passes the real Codex arguments through the
[pinned client sandbox](verification.md) to a loopback Responses fixture.
It supplies a synthetic sign-in response, a disposable profile and a dummy
credential. The fixture accepts at most six requests, including one answer.
It requires the Astra model ID and an empty tool list. Run from the
repository root after building.

```sh
python3 -IB tests/codex_authoring.py --client "$CODEX_NATIVE_BINARY"
```
