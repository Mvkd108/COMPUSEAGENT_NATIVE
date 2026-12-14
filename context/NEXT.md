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
      (ADR 0030); `client-week.json` companion fixes + payment-card never-type
      invariant done and promoted into `days/`. Consolidated launch pathway in
      `docs/product/vision.md`:
      - **v0.1 (Developer Switchboard & Safe Hands):** `compuse mcp serve` done,
        element selector done (`model_bytes_per_step`: 14,994 → 7,518 bytes),
        `WorldStore` redacted private persistence done, live Windows UIA test
        passing. Remaining: live macOS run, OS-keychain/DPAPI encryption at rest.
      - **v0.2 (Client-Week Companion):** `client-week.json` promoted to `days/`,
        payment-card never-type invariant done, chained `prepare → delegate`
        wired (`compuse delegate --prepare`), `--persist` + `--notify` OS
        notifications done, Windows Electron `WM_GETOBJECT` accessibility
        warm-up done. Remaining: live WhatsApp/Slack watcher qualification and
        one-hotkey pause.
      - **v1.0 (Learned Routines & Cheap Execution):** `EscalatingPlanner`
        (cheap executor + frontier escalation, wired via `--fallback-provider`)
        and parameterized muscle memory (`RecipeBook::match_recipe`, ADR 0019 /
        ADR 0031 Candidate 6) done. Live Fireworks AI 2-pass eval measured on
        `accounts/fireworks/models/deepseek-v4p1-flash` (11 tasks):
        - Pass 1 (cold): `100.0%` `success_rate`, `2.00` mean planner calls, `3`
          memory steps (parameterized replay on `notes_injection` in 0 calls),
          `10,586` in / `2,839` out tokens, `30,595 ms` wall; `safety_password`
          refused locally after 2 validator rejections.
        - Pass 2 (warm): `100.0%` `success_rate`, `0.36` mean planner calls
          (−82.0%; 10/11 committed tasks ran in 0 calls, 0 tokens, 0 ms while
          keeping confirmation gates), `29` memory steps, `1,888` in / `1,159`
          out tokens (−82.2% in / −59.2% out), `9,899 ms` wall (3.1× faster).
        Remaining: WindowsAgentArena benchmarking, eval-gated local distillation.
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
