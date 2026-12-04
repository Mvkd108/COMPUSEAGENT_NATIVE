# 0032. Twelve ideas for a 100× product, in dependency order

- Status: Accepted (roadmap). Every idea is unmeasured until its own ADR reports numbers.
- Date: 2026-12-04.
- Governs: the order of work in `context/NEXT.md`. Plan: `docs/product/roadmap-100x.md`.

## Context

ADR 0031 set the cheap-model goal. The owner asked for ideas beyond the conventional and accepted twelve. Each one removes a cost: clicks, observation, risk, waiting, verification, approvals or messages.

## Decision

- **Phase A (testable here):** 6 → 7 → 1 → 2 → 9.
  - Idea 6 comes first because 7, 1, 2, 12 and 3 all need an observable definition of "done".
- **Phase B:** 12, 8, 10.
- **Phase C** needs live machines, infrastructure or spending approval: 3, 4, 5, 11.
- Each idea gets its own ADR, built as in §8:
  - the conventional option, the candidates and the measurement;
  - kept only if it moves its metric without lowering `success_rate` or weakening a §6 invariant.

## Fixed constraints

- **Model output stays untrusted.** A goal or plan from a model can make a commit *harder*, never easier.
- **Earned autonomy (idea 7) never covers** destructive, financial, credential or irreversible actions. Those always ask.
- **Shared maps (idea 11) carry structure only:** never text, values or screenshots. They need a privacy review before any upload.
- **Personal training (idea 5) stays on the device,** with consent per app.
