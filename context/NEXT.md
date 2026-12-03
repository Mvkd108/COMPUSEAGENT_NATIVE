# Next steps

0. Done 2026-12-02: Rust port (ADR 0007) and the platform-neutral engine
   `compuse-agent` (ADR 0009), with the benchmark harness and baseline. Next, in order:
   a. Done 2026-12-02: Windows backend `compuse-windows` (ADR 0010), compile-
      checked for x86_64-pc-windows-msvc and built and tested on CI's
      windows-latest. Next for it: run the `snapshot` example on a real
      desktop, record `observe_ms` per application, and run the ignored live test.
   b. Done 2026-12-03: `compuse-anthropic` (ADR 0011). Caching is not used,
      because the contract is below the 512-token minimum. Next for it: the
      owner runs `examples/plan_once.rs` with real credentials and records
      latency, tokens, and cache fields.
   c. Live evaluation suite (`success_rate`), which must exist before the
      observation format is changed to cut request size (`docs/performance.md`).
   d. macOS backend: find an authoritative AX source first, because the
      Apple docs pages failed to load (`docs/research/agent-engine.md`).
   e. CLI and MCP server.
1. (Historical, C#) Independently review the M003 working tree against the actual diff and
   rerun verification. Do not treat the implementer report as approval.
2. After `APPROVED`, commit M003 as a clean follow-up to
   `0d8e66d538d019237268549c80bcdec753b9b9dd`. Do not include `bin/`, `obj/`,
   or generated protocol C#.
3. Then prepare the next bounded module:
   `PREPARE MODULE: M004 — managed operation lifecycle and handler runtime`
4. Keep later slices toward reliable `drop_files` behind that architect
   process. Planned later modules, not yet prompted:
   - M004 managed operation lifecycle and handler runtime
   - M005 Windows target identity and capability discovery
   - M006 deterministic policy and mechanism router
   - M007 private native ABI v1
   - M008/M009 transfer backends with real verification
   - M010 integrated `drop_files` orchestration
   - M011 CLI and structured diagnostics

Do not resume Hyper-V, GUI, cloud, or networking work. Borrowing from CUA and
other projects follows `docs/adr/0005-learn-from-open-source.md`. Do not
implement file transfer in M004.
