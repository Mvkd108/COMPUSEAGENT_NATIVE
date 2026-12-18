# ScreenSpot-Pro 100-row grounding experiments

Can the tiled evaluator improve Windows icon grounding without trading away correct text hits or tuning on the validation set?

[ScreenSpot-Pro: GUI Grounding for Professional High-Resolution Computer Use](https://arxiv.org/html/2504.07981v1) (Kaixin Li et al., 2025, v1), section 4 and Algorithm 1, describes proposing candidate regions at global scale, scoring the grounder's predictions, and progressively narrowing the search. These trials isolate region coverage and candidate context instead of copying the paper's recursive agent. The [previous evaluator study](screenspot-pro-tiling.md) records the single-crop and horizontal-tile controls.

In the previous 100-row tiled run, nine of twelve icon misses were already coarse misses; three had correct coarse points but were lost during later stages. That supports testing search coverage as well as how the reranker distinguishes visually similar controls. It does not identify whether any particular tile found the correct point, because the saved output includes only coarse hit status and final coordinates.

- **Grid coverage:** add upper and lower overlapping regions to each horizontal tile. This increases coverage at native scale but pays for more model calls.
- **Candidate context:** increase the reranker crop radius from 66 to 100 pixels without increasing the board dimensions. This can distinguish neighboring toolbars or labels but shows each icon at lower magnification.

Development uses the 100 Windows rows at offset 0. Validation uses 100 rows at offset 100. The evaluator's current annotation cache returned 100 validation rows, with zero image URLs shared with the original 48 or with any of the 100 development rows. Keep validation metrics separate; do not use them to choose parameters. Use the same Windows VM, provider, model, worker count, and crop settings for each control and trial.

The grid and larger candidate board both gained one text hit, but lost two and three icon hits respectively against the same-session tiled control. Grid also increased median latency by 3,445.4 ms. The larger board reduced it by 423.3 ms, not enough to justify the accuracy loss. Neither variant advanced to validation. On the independent offset-100 control, existing tiling tied single-crop overall, lost one icon hit, and added 6,039.1 ms to median latency. None of these results support a Rust port. Commands and per-run metrics are in the [experiment log](../experiments/windows-12h-log.md#track-1--grid-coverage-and-candidate-context).
