# ScreenSpot-Pro: icon-aware single-crop zoom

Would telling the model to identify the visual glyph before refining it improve icon grounding without searching tiles? [Set-of-Mark Prompting Unleashes Extraordinary Visual Grounding in GPT-4V](https://arxiv.org/html/2310.11441) (Yang et al., 2023) uses segmentation masks to propose regions that the model can select by a mark. A marked overlay was an alternative, but without independently measured small-icon proposal recall, it adds a new failure mode. Icon-aware prompting uses the existing two requests and no detector. It tests whether focusing the model on glyph shape, not the nearest label, is sufficient.

The evaluator used the dataset's icon/text label to choose prompts, not its target box. Text rows used the normal `zoom_raw` prompts. Icon rows used these prompts, with the target instruction interpolated:

> Target icon: {instruction}
>
> Identify its shape and likely toolbar or panel. Find the actual glyph, not a nearby text label or a similar command. Return JSON {"x": X, "y": Y} for its center.

> Target icon: {instruction}
>
> Compare nearby glyphs in this crop. Return JSON {"x": X, "y": Y} only for the matching glyph center, or {"found": false} if the glyph is not visible.

The second request used the same crop and remapping as `zoom_raw`. A reply without coordinates fell back to the coarse point. All runs used Fireworks `accounts/fireworks/models/qwen4-max`, temperature 0, requested seed 42, reasoning effort `none`, 2560 px cap, crop fraction 0.26, six workers, and Windows ScreenSpot-Pro rows.

| 100-row split | Seeded control hits (overall / icons) | Trial overall | Trial icons | Trial text | Trial median |
|---|---|---:|---:|---:|---:|
| Dev (offset 0) | 85 / 30, 84 / 28, 82 / 27 | 82/100 | 27/43 | 55/57 | 3,806.6 ms |
| Holdout (offset 100) | 82 / 29, 83 / 29, 83 / 30 | 84/100 | 30/39 | 54/61 | 4,046.5 ms |

The trial tied the weakest dev control and the best holdout icon result; its one overall hit above the best holdout control does not exceed the observed one-hit holdout span, let alone the three-hit dev span. The holdout controls' medians were 3,308.9, 3,713.6, and 3,612.1 ms. Do not retain or port this trial. Artifacts: `.artifacts/12h/pro-icon-{0,100}-zoom_icon-1.json`, `.artifacts/12h/pro-icon-100-zoom_raw-{1,2,3}.json`, and `.artifacts/12h/pro-noise-{1,2,3}.json`.
