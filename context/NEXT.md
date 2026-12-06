# Next steps

0. Layer 1 (hands) is complete as of 2026-12-03: engine, Windows, macOS,
   browser, Claude and OpenAI-compatible planners, eval harness, `compuse` CLI.
   Owner actions still needed: run `compuse` on a real Windows desktop and a
   Mac, and run `compuse eval` with real models (costs money). Next build
   work, in order:
   a. Live measurements: `observe_ms` per app and live `success_rate` per model.
   b. Grow the eval suite with real-app and browser tasks.
   c. Done: navigation (ADR 0018), muscle memory (ADR 0019), Ctrl+C (ADR 0020).
   d. Layer 2 (`docs/product/vision.md`): switchboard core done (ADR 0021).
      Companion base layer done (ADR 0022, `compuse-companion`). MCP client
      done (ADR 0023, `compuse-mcp`). Delegation executors done (ADR 0024,
      `compuse-delegate`). Next, per `docs/product/scenarios.md` build order:
      scripted days done (ADR 0025); CLI `companion day`, `delegate`, `mcp` done; next
      MCP tools in the agent done (ADR 0026); observer pipeline done (ADR 0027,
      `compuse-observer`); Windows UIA watcher done (ADR 0028, untested live); macOS AX
      watcher done (ADR 0029, untested live); `compuse companion watch` done
      (ADR 0030). Goal set: 80–90% on OSWorld-Verified with a cheap model (ADR 0031,
      proposed). Done 2026-12-06: companion closure, linked jobs and follow-ups
      (ADR 0032); card fields sealed (ADR 0033); prepare step `--fetch-with`
      (ADR 0034); OSWorld path `--backend desktop-env` and `scripts/osworld_run.py`
      (ADR 0035, not yet run against a real VM); element selector `--select`
      (ADR 0036, off by default until real-model runs show no success loss).
      Owner actions: run `scripts/osworld_run.py` on an OSWorld VM with and without
      `--select` (costs money), live Windows and Mac runs, a live `--fetch-with`
      download from a signed-in browser. Next build: cheap executor with
      escalation (ADR 0031 step 3), trained selector once trajectories exist,
      Electron enablement (hardest-task fix 10), OS notifications, MCP connectors.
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
