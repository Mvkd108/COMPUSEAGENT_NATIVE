# A cheap planner with frontier escalation

Date: 2026-12-05.

## Question

How can most steps run on a cheap model, with a frontier model used only where it is needed, without lowering `success_rate`?

## Sources

1. **Chen, L., Zaharia, M., Zou, J. "FrugalGPT: How to Use Large Language Models While Reducing Cost and Improving Performance."** arXiv:2305.05176 v1, 9 May 2023, https://arxiv.org/abs/2305.05176. Only the abstract was read, through a fetch agent.
   - It names three strategies: prompt adaptation, LLM approximation and "LLM cascade".
   - It describes FrugalGPT as an instantiation of an LLM cascade "which learns which combinations of LLMs to use for different queries".
   - It reports that FrugalGPT "can match the performance of the best individual LLM (e.g. GPT-4) with up to 98% cost reduction".
   - **Unverified:** how its scorer decides when to stop. The body was not read.
2. **ADR 0031, candidate 1, and `docs/research/cheap-model-frontier.md`.** They make the case for a cheap executor (Holo3-class, 77.8–82.6% alone on OSWorld [OSW, H3]) that escalates when a local check fails.

## What we adopt

FrugalGPT learns *when* to escalate with a scorer. compuse already has local checks that need no learning, so these are the escalation signals:

| Signal | Check |
|---|---|
| Rejected | The reply fails `parse_plan` |
| Gave up | The cheap model gives up |
| Claimed done early | The model says done, but the declared goal is not observed |
| No effect | No action in the batch had an observed effect |
| Error | The cheap model errors or refuses (handled inside the same step) |

How escalation behaves:
- **One step at a time.** An escalation sends only the next call to the frontier model, then returns to the cheap one.
- **Sticky after 2.** After two escalations in a run, every later call goes to the frontier model.
- **Bounded.** A frontier reply is never escalated again, so the engine's limits stay as they were.

## Measurements

`compuse eval --provider faulty-oracle --fault-every N [--escalate-to oracle]`. The faulty planner answers 1 call in N with a wrong ref, a give-up or an early done, cycling through the three; every other call it answers like the oracle. Only the mechanism is measured here.

| Mode | Faults | Alone | Escalating | Frontier share |
|---|---|---|---|---|
| goals | 1 in 1 | 7.1% | 92.9% | 43.5% |
| goals | 1 in 2 | 92.9% | 100% | 22.2% |
| goals | 1 in 3 | 100% | 100% | 12.5% |
| no goals | 1 in 2 | 92.9% | 100% | 33.3% |
| no goals | 1 in 3 | 100% | 100% | 9.1% |

The one remaining failure (`notes_create`, faults on every call) has no declared goal. A premature "done" can only be caught when a goal exists.

## Open

- **No real cheap/frontier pairing has been measured.** That needs a paid run and owner approval.
- **No confidence signal.** "Unsure" from logprobs or self-reported confidence is not used. FrugalGPT's learned scorer is the model for that.
- **Effects that are legitimately invisible cause spurious escalations.** For example, a keystroke with no tree change counts as "no effect".
