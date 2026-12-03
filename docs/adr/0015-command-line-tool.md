# 0015. `compuse` command-line tool

- Status: Accepted
- Date: 2026-12-03
- Governs: `crates/compuse-cli`; `Box` implementations of `Planner` and `Backend` in `compuse-agent`

## Decision

A single binary, `compuse`, with four commands:

- `run --app <image> "task"`: attaches to the focused window after `--delay` seconds, then runs the engine with the chosen provider. Every application the agent may touch must be named with `--app`; there is no default allowlist. Risky actions ask `[y/N]` on the terminal, and the default is No.
- `snapshot`: prints the observation and the measured observation time for the focused window.
- `eval`: runs the simulated suite (ADR 0014) with any provider, or with `--provider oracle`.
- `tasks`: lists the suite's tasks.

Providers: `anthropic` (the default), `openai`, `deepseek`, `ollama`, and `vllm`, configured through flags and the documented credential environment variables. `--json FILE` writes the full report: outcome, evidence codes, per-step timings, request bytes, and tokens. Task text, screen text, and typed values are never written to the report.

Arguments are parsed by hand, keeping the binary free of an argument-parsing dependency. The command set is small.

## Consequences

- `run` and `snapshot` need the Windows backend today. Browser and macOS backends plug into the same `Backend` slot (ADRs 0016, 0017).
- No Ctrl+C handler yet: interrupting kills the process, possibly between an action and its verification. The engine's cancellation flag is ready for a later handler.
- Cross-compiling the binary for Windows needs a C toolchain for `ring`, the crypto library used for TLS, so the Windows build runs natively on CI.

## Innovation (§8)

- **Conventional:** a CLI that only runs tasks.
- **Adopted:** the same binary scores any model on the suite (`compuse eval`), so choosing a model is a measurement anyone can repeat.
