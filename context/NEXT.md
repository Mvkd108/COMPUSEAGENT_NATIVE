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
      proposed). Next, in that ADR's order: benchmark path (WAA, OSWorld via AT-SPI),
      then the element selector, then cheap executor with escalation; Electron
      enablement, OS notifications and MCP connectors after.
   e. 100× roadmap (ADR 0032, `docs/product/roadmap-100x.md`), Phase A:
      idea 6 goals as end states done (ADR 0033; oracle planner calls
      2.00 → 1.45). Idea 7 receipts and track record done (ADR 0034); earned
      autonomy needs an owner decision on §6. Idea 1 recipe slots done (ADR
      0035; pass-1 calls 1.45 → 1.27). Idea 2 change observations done, opt-in
      (ADR 0036; step-2 new bytes 15 037 → 262; needs a live run before default).
      Idea 9 interruption value done (ADR 0037). Phase A complete.
      Hardest-task fixes 1–9 done (ADR 0038; client-week day passes).
      Element selector done, opt-in (ADR 0039; 300-element request 14 994 → 4 949 B).
      Frontier escalation done, opt-in (ADR 0040; `--escalate-to`). Next: Phase B.
      AT-SPI Linux backend done (ADR 0041; `--backend atspi --app NAME`; GTK 3
      observe p50 145 → 17.2 ms by concurrent walk). Workplace eval tasks done (ADR 0042;
      forms, spreadsheet, two windows; 19 tasks). Idea 8 contracts done (ADR 0043).
      Idea 10 outbox done (ADR 0044; `companion watch --outbox-tool`).
      Next: MCP connectors that close items, notifications, Electron, small follow-ups.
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
