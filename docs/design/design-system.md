# CompuseAgent Native — Design System & UX Architecture

## Core Design Philosophy

CompuseAgent Native is an **ambient OS subsystem**, not a chat web app wrapped in Electron. Every visual and interaction choice follows five market-tested principles:

1. **Zero Friction to First Action:** First launch must work in under 15 seconds with **any** AI brain the user already owns — pasted API key (auto-detected by prefix), existing `$0` subscription CLI (`claude-cli`, `codex-cli`, `gemini-cli`), or `100%` private local `< 1–2 GB` Ollama (`local-tiny`).
2. **Explicit Control Over Mouse & Focus (Mode Clarity):** Users have two opposite needs:
   - *Hands-off background work* (keep coding/gaming while the agent works in another window) → **Ghost Mode (`background`)**.
   - *Active takeover* (agent moves the cursor/types on the foreground window and yields instantly the moment the user moves their mouse) → **Takeover Mode (`foreground`)**.
   - *Point-only guidance* (highlight the UI element without clicking) → **Point Mode (`point`)**.
   - *Smart default* → **Auto Mode (`auto`)** selects Ghost for unfocused apps, Takeover for the focused app, Vision for `?` queries, and Point for `point:` queries.
3. **Calm, Ambient Presence:** Floating Voice Orb (`30 FPS` audio-reactive, draggable, DPAPI-persisted position) + non-intrusive dark Companion Panel (`Ctrl+Alt+Space` on Windows, `Ctrl+Option+Space` on macOS). Never steals focus unexpectedly.
4. **Visible Trust & Safety by Construction:** Password fields, payment cards, and destructive/external actions are visibly gated by native OS approval dialogs (`Approve / Deny`, `Login Handoff`), never silently bypassed.
5. **Instant Spatial Feedback:** Live step streaming in the panel feed, step-latency badges, immediate `[Stop]` cancellation, and barge-in voice interruption.

---

## Visual Tokens (Dark Obsidian + Cobalt Accent)

| Token | Hex (sRGB) | Win32 `COLORREF` (`0x00BBGGRR`) | Usage |
| --- | --- | --- | --- |
| `bg.canvas` | `#12151C` | `0x001C_1512` | Panel background + Win11 Mica backdrop (`DWMSBT_MAINWINDOW`) |
| `bg.surface` | `#1B1F29` | `0x0029_1F1B` | Transcript feed & command input surface |
| `bg.control` | `#252B38` | `0x0038_2B25` | Secondary rounded pill buttons & inactive mode pills |
| `bg.control.pressed` | `#31394A` | `0x004A_3931` | Active press feedback on secondary controls |
| `border.subtle` | `#3B4555` | `0x0055_453B` | 1 px button and control strokes |
| `border.window` | `#2F3D52` | `0x0052_3D2F` | DWM rounded window border (`DWMWCP_ROUND`) |
| `accent.primary` | `#2563EB` | `0x00EB_6325` | Primary CTA (`Send`), active Mode pill |
| `accent.pressed` | `#1D4ED8` | `0x00C8_4E1D` | Active press state on primary CTA |
| `text.primary` | `#F1F5F9` | `0x00F9_F5F1` | Transcript body, input text, button labels |
| `text.header` | `#93C5FD` | `0x00FD_C593` | Top status bar & mode indicator |

## Typography & Spatial Grid

- **Font Family:** Native OS UI sans (`Segoe UI` on Windows, `SF Pro` on macOS, system sans on Linux) at `15 px` (`FW_NORMAL` for body, `FW_SEMIBOLD` for headers, mode pills, and action buttons), `CLEARTYPE_QUALITY`.
- **Panel Geometry (Windows):** `468 × 612 px` (`14 px` outer margin, `6 px` pill gap, `8 px` vertical row spacing, `10 px` corner radius on all owner-drawn pills).
- **Layout Stack (Top → Bottom):**
  1. **Status Header (`24 px`):** `Compuse Companion • <Mode> • <Status>`
  2. **Live Conversation & Onboarding Feed (`344 px`):** Welcome guide, mode descriptions, live streaming step updates, and turn history.
  3. **Mode Selector Row (`30 px`):** 4 segmented pills (`Auto` | `Ghost` | `Takeover` | `Point`) + contextual `[Stop]` button when a run is active.
  4. **Quick Action Row (`30 px`):** `Voice` | `See Screen` | `Commitments` | `Setup / AI`
  5. **Command Bar (`32 px`):** Single-line input (`Enter` to run, `Esc` to hide) + Cobalt `Send` CTA.

---

## Onboarding Flow (All 14 Providers, Zero Terminal Required)

When a user launches `compuse tray` for the first time or clicks **`Setup / AI`**:

1. **Instant Welcome Card** in the panel explains the 3 brain paths and 4 execution modes in 6 scannable lines.
2. **One-Action Provider Selection:**
   - **Paste API Key (Masked DPAPI / Keychain dialog):** Auto-detects Fireworks (`fw_`), OpenAI (`sk-`), Anthropic (`sk-ant-`), Gemini (`AIza`), OpenRouter (`sk-or-`), Groq (`gsk_`), xAI (`xai-`), DeepSeek.
   - **Use Existing Subscription (`$0` API fee):** Type `provider: claude-cli`, `provider: codex-cli`, or `provider: gemini-cli` — verified and saved to encrypted config immediately.
   - **100% Private Local (`< 1–2 GB` RAM):** Type `provider: local-tiny` (or `provider: local-tiny qwen3:1.7b`) — uses local Ollama with Top-16 Accessibility shortlist and strict JSON-schema grammar.
3. **Zero Silent Failures:** Every switch prints immediate confirmation (`Active brain: ...`) and persists to `config.json`.
