# 0004. Measure and hill-climb performance

- Status: Accepted
- Date: 2026-12-02
- Governs: the observe → plan → act → verify path, IPC, and the model client

## Context

The agent's speed is what users feel first. In computer-use agents, most of the wall-clock time goes to model round trips and to capturing what is on screen, not to local computation. Speed has to be won through architecture, and that work is guided by measurement.

## Decision

The metrics and budgets in `docs/performance.md` are tracked from the first runnable path onward. Every change on the hot path reports before-and-after measurements from the repository benchmark harness. A regression requires an ADR that justifies it. Core infrastructure may be redesigned when the measurements show an overall win.

## Consequences

- The first runtime module ships with its benchmark harness and a committed baseline of measured numbers.
- Budgets in `docs/performance.md` are targets until a measured baseline exists. They are never reported as measurements.

## Alternatives considered

- Optimize later. Rejected: observation size and the number of round trips are architectural, and they become hard to change once callers depend on them.
