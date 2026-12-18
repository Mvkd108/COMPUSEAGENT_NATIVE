# 0032. Add opt-in tiled grounding to ScreenSpot evaluation

- Status: Accepted
- Governs: `scripts/screenspot_eval.py`

## Decision

Keep single-crop zoom as the control. Provide an opt-in evaluator mode that searches overlapping full-height tiles, increases the tile count with aspect ratio, refines the tile candidate closest to the coarse prediction, then asks the model to choose among labeled close-ups when the candidates disagree. Refine a selected alternative at half the original crop fraction only if it is within a third of the screen width. Use none of the ground-truth fields until scoring.

## Alternatives and consequences

Narrower crops and self-consistency voting are simpler than a second search, but they cannot recover a target outside the crop. Ultrawide-only tiling left the majority of the measured misses untouched. Unrestricted visual choice improved icons but lost text hits. The [measured trials](../research/screenspot-pro-tiling.md) favor the nearby-alternative mode for accuracy, at a material cost in model calls, tokens and wall time. The mode remains an explicit benchmark choice and does not change the product's current grounding or safety path.
