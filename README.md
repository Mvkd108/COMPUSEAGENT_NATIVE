# CompuseAgent Native

CompuseAgent Native is an open-source computer-use agent for Windows and macOS. This repository currently contains the typed contract foundation, its canonical Protobuf v1 result representation, and the v1 `drop_files` request contract.

## Repository rules

Read [`AGENTS.md`](AGENTS.md) before changing anything. It has four rules: research before doing anything, no source comments (enforced by a ratchet), measure and hill-climb performance, and take what is good from open source only under the license rules. Decisions are recorded in [`docs/adr/`](docs/adr/README.md). The implementation language is under review in [ADR 0007](docs/adr/0007-core-language.md) (proposed: Rust). Until that ADR is accepted, the C# projects below remain the reference implementation.

## Module boundary

M001 establishes the executable contract vocabulary and repository bootstrap. M002 adds the versioned `compuse.v1` Protobuf binary representation of operation results and a lossless, validating mapper onto the M001 types. M003 adds the managed `drop_files` request types, a separate `compuse.v1` request schema, and a lossless, validating mapper. Invalid requests cannot be constructed or mapped into the domain model.

These modules do **not** implement runtime services, platform integration, file transfer execution, CLI, GUI, native projects, transports, or placeholders for later work.

Windows and macOS are the product platforms ([ADR 0006](docs/adr/0006-target-windows-and-macos.md)). The existing `drop_files` contract covers Windows paths only. `Compuse.Contracts`, `Compuse.Requests`, and `Compuse.Protocol` target `net10.0` with no platform API dependency so later runtime and native projects can own Windows-specific behavior.

## Settled architecture

- Outcome vocabulary is exactly `committed`, `refused`, `failed`, and `indeterminate`.
- An OS or API success return is diagnostic evidence only. It is never proof that an external side effect occurred.
- A `committed` result requires at least one `ExternalSideEffectObservation`.
- Protobuf binary package `compuse.v1` is the canonical external contract for operation results and `drop_files` requests. M001 JSON mapping exists only to stabilize the four outcome tokens for local typed-contract tests. ProtoJSON is not an external contract.
- Mapping a parsed Protobuf message into domain types does not preserve unknown fields. Rematerializing Protobuf from the domain model therefore drops unknown fields. Unknown fields are tolerated on parse when all known fields are valid.
- Invalid, unspecified, unknown, or internally inconsistent Protobuf messages are rejected. They are never converted to another outcome or a guessed request.
- v1 `drop_files` sources are physical files only. Supported transfer effects are copy and move. Directories, virtual files, and link creation are out of this module.
- Request paths are absolute Windows paths, lexically normalized without filesystem access or reparse-point resolution. HWND and PID values on an application-surface target are hints, never identity.
- The future native boundary is a private, versioned C ABI. These modules do not define C ABI details.
- Ideas from any open-source computer-use project may be adopted. Code may be copied only under permissive licenses, with attribution in `THIRD-PARTY-NOTICES.md` ([ADR 0005](docs/adr/0005-learn-from-open-source.md)).

## Prerequisites

- Git 2.53 or later, with support for `git init --initial-branch`.
- Exact .NET SDK `10.0.302`. `global.json` sets `"rollForward": "disable"` and `"allowPrerelease": false`.
- NuGet access for the first restore. Later restores use checked-in lock files in locked mode.
- MSTest `4.3.3` via the `MSTest` meta-package, pinned in `Directory.Packages.props`.
- Google.Protobuf `3.35.1` and Grpc.Tools `2.83.0` for schema compilation. Generated C# stays in ignored `obj/` directories and is not committed.

Do not use SDK 8, another .NET 10 feature band, or a preview SDK.

## Repository layout

```text
.comment-baseline.json
.editorconfig
.gitattributes
.github/workflows/guardrails.yml
.gitignore
.claude/skills/delete-comment/SKILL.md
AGENTS.md
CLAUDE.md
THIRD-PARTY-NOTICES.md
docs/adr/
docs/performance.md
docs/research/open-source-computer-use.md
scripts/comment_lint.py
scripts/tests/
global.json
Directory.Build.props
Directory.Packages.props
CompuseAgent.Native.slnx
README.md
proto/compuse/v1/operation_result.proto
proto/compuse/v1/drop_files.proto
src/Compuse.Contracts/
src/Compuse.Requests/
src/Compuse.Protocol/
tests/Compuse.Contracts.Tests/
tests/Compuse.Requests.Tests/
tests/Compuse.Protocol.Tests/
```

`CompuseAgent.Native.slnx` contains exactly:

- `src/Compuse.Contracts/Compuse.Contracts.csproj`
- `src/Compuse.Requests/Compuse.Requests.csproj`
- `src/Compuse.Protocol/Compuse.Protocol.csproj`
- `tests/Compuse.Contracts.Tests/Compuse.Contracts.Tests.csproj`
- `tests/Compuse.Requests.Tests/Compuse.Requests.Tests.csproj`
- `tests/Compuse.Protocol.Tests/Compuse.Protocol.Tests.csproj`

Build outputs under `bin/`, `obj/`, `.artifacts/`, and `TestResults/` are ignored. All `packages.lock.json` files are tracked. Generated protocol C# is not tracked.

## Outcome semantics

| Outcome | Meaning | Typed detail | Commitment evidence |
| --- | --- | --- | --- |
| `committed` | The requested external side effect was observed. | none | Non-empty evidence including at least one `ExternalSideEffectObservation` |
| `refused` | An intentional decision not to attempt or continue. | `RefusalInfo` | Optional |
| `failed` | A technical failure while attempting the operation. | `FailureInfo` | Optional |
| `indeterminate` | The outcome could not be established. | none | Optional |

`VerificationEvidenceKind`:

- `OsApiReturn` records an API or OS call result. It cannot by itself prove an external side effect.
- `ExternalSideEffectObservation` records observation of the requested state outside the invoking API return value.
- `DiagnosticArtifact` references a diagnostic artifact and does not prove commitment.

## Protocol mapping

`OperationResultProtoMapper` maps operation results. `DropFilesRequestProtoMapper` maps `drop_files` requests. Each exposes `ToProto` and `FromProto`. Correlation identifiers must be the exact 36-character lowercase GUID `D` form. Protobuf zero/unspecified enums are invalid at the managed boundary. Timestamp nanoseconds must be divisible by 100; sub-tick values are rejected rather than truncated.

## `drop_files` request

A v1 request names one correlation identity, 1 to 1024 unique physical-file sources, a copy or move effect, and exactly one target:

- `FilesystemContainer` — an absolute Windows directory path
- `ApplicationSurface` — a process image file name plus optional window class, title, HWND hint, and PID hint

Paths are normalized lexically (`/` to `\`, `.` / `..` collapse) without touching the filesystem. Relative paths, device prefixes (`\\?\`, `\\.`, `\??\`), duplicate sources, reserved DOS device names, and zero HWND/PID hints are rejected. An optional UTC deadline is request metadata only; it is not a cancellation token and does not execute anything.

## Verification

Guardrails, runnable on any OS with Python 3.10 or later:

```bash
python3 -m unittest discover -s scripts/tests
python3 scripts/comment_lint.py
```

.NET verification: run every command from the repository root. Restore lock files once after changing package versions, then use locked mode.

```powershell
dotnet --version
git status --short --branch
git rev-parse HEAD
dotnet restore .\CompuseAgent.Native.slnx --locked-mode --verbosity minimal
dotnet sln .\CompuseAgent.Native.slnx list
dotnet build .\CompuseAgent.Native.slnx --configuration Release --no-restore
dotnet format .\CompuseAgent.Native.slnx --verify-no-changes --no-restore --verbosity diagnostic
dotnet test .\tests\Compuse.Protocol.Tests\Compuse.Protocol.Tests.csproj --configuration Release --no-build --no-restore --logger "console;verbosity=normal"
dotnet test .\CompuseAgent.Native.slnx --configuration Release --no-build --no-restore --logger "console;verbosity=normal"
git check-ignore -q --no-index .\src\Compuse.Contracts\bin\probe.dll
git check-ignore -q --no-index .\src\Compuse.Protocol\packages.lock.json
```

Expected results:

1. `dotnet --version` prints `10.0.302`.
2. Git reports a committed `main` branch.
3. `git rev-parse HEAD` prints the current baseline revision.
4. Locked restore succeeds for all six projects.
5. Solution list contains exactly the six projects above.
6. Release build succeeds with 0 warnings and 0 errors.
7. Format check reports no required changes.
8. Protocol tests pass at least 63 cases with 0 failed and 0 skipped.
9. Full solution tests pass at least 156 cases with 0 failed and 0 skipped.
10. `bin\probe.dll` is ignored (exit `0`). Protocol `packages.lock.json` is not ignored (exit `1`).

If SDK `10.0.302` is unavailable, verification is blocked. Do not roll forward to another SDK.
