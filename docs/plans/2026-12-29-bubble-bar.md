# Bubble Bar Implementation Plan

> **For agentic workers:** executed inline in one session (superpowers:executing-plans), then one whole-project review.

**Goal:** A glass taskbar, Windows 7 style Start menu and usage bubbles for Windows 11, in Rust.

**Architecture:** Explorer keeps running with its taskbar hidden. One UI process draws glass windows with Windows.UI.Composition (live blur, rounded clips) and Direct2D content in a swap chain that only renders while something changes. Panels Windows already has (calendar, notifications, quick settings, Widgets, Task View) are opened, not rebuilt. A tiny guard process restores the Windows taskbar if the UI process dies or hangs.

**Tech stack:** Rust 1.101 (MSVC), `windows` crate, `serde_json`. No other runtime dependencies.

**Spec:** `docs/design.md`

## Global constraints

- No network access from any Bubble Bar process. No credential files read.
- No administrator rights, no injection, no Windows files changed.
- Reserve 48 px; pills 40 px, gap below 6 px, gap between 10 px, side icons 28 px at 42 px pitch.
- At most 60 MB private memory with two screens and the menu loaded; no redraws while idle except once per changed reading.
- CPU and RAM readings every 2 s, drive every 60 s. Amber at 90%.
- Usage figures are shown only when really read. Dim after 30 minutes. A dash once their reset time has passed.
- The Windows taskbar must come back after quit, crash, hang (3 s) and forced kill.
- The AI usage button is called **Tide**.
- Nothing published may contain the wallpaper, app list, PC details or email address of the person it was built for.

## Files

| Path | Responsibility |
|---|---|
| `src/core/layout.rs` | Pill positions, centring, collapse order |
| `src/core/tide.rs` | Claude, ChatGPT (Codex) and Gemini (Antigravity) usage parsing, staleness |
| `src/core/search.rs` | Ranking of apps and settings |
| `src/core/tree.rs` | All Programs folders, A to Z |
| `src/core/anim.rs` | Springs and curves |
| `src/core/trayproto.rs` | Decoding tray icon requests |
| `src/win/*.rs` | One file per Windows feature: taskbar, appbar, composition, icons, apps, windows, tray, meters, keys, panels, thumbs |
| `src/ui/*.rs` | bar, bubble, menu, flyout (menus, hidden icons), preview |
| `src/bin/bubble-guard.rs` | Restores the taskbar; `--restore` does it by hand |
| `src/bin/bubble-tide.rs` | Status line command: saves usage figures to a local file |

## Review focus

1. Explorer restarts while the bar runs: the Windows taskbar is hidden again and tray icons return.
2. A screen is unplugged or its resolution changes: bars move, none is left floating.
3. A usage file is missing, half-written or from a newer version: a dash, never a crash or a made-up number.
4. A window hangs: hovering or clicking its icon doesn't freeze the bar.
5. More open apps than fit: search shrinks, date, weather, then a "more" button; nothing overlaps.

## Tasks

### Task 1: Trials (gate)
Throwaway programs in a private `trials/` folder, not part of this repository. Each prints PASS or FAIL.
- [ ] Hide and restore: `trial hide` hides both taskbars, `trial restore` brings back visibility, auto-hide state and the 1032 px work area. Repeat after a forced kill and an Explorer restart.
- [ ] Tray: a `Shell_TrayWnd` window receives icon requests and forwards them; every icon in the real tray appears after `TaskbarCreated`.
- [ ] Panels: calendar, quick settings, Widgets, Task View open while hidden; note which screen.
- [ ] Glass: rounded live blur with smooth edges at 100% scaling.
- [ ] Claude status line: does the desktop app run it?
- [ ] **Gate:** hide/restore or tray failing stops the switch-over; the rest still ships beside the Windows taskbar.

### Task 2: Core logic (test first, no Windows calls)
- [ ] `layout(screen_w: f32, apps: usize, parts: Parts) -> Layout`; tests: group centred within 0.5 px; no overlaps for 0 to 60 apps at 1280, 1920, 2560; collapse order search, date, weather, more.
- [ ] `tide::parse_claude(&str)`, `parse_codex_line(&str)`, `parse_antigravity(&str)` `-> Option<Reading>`, `Reading::shown(now) -> Shown { Fresh, Stale, Unknown }`; tests: real field shapes, missing fields, truncated JSON, reset passed, percentages outside 0 to 100, remaining fraction turned into used percent.
- [ ] `search::rank(name, query) -> Option<u32>`; tests from the mockup: short queries need a word start, exact start first, uninstallers last.
- [ ] `tree::build(Vec<App>) -> Vec<Node>`; tests: folders in place, case-insensitive, numbers sorted naturally.
- [ ] `trayproto::decode(&[u8]) -> Option<TrayRequest>`; tests: add, change, delete, wrong signature, short buffers.
- [ ] `anim::Spring`; tests: settles, never NaN on huge time steps.

### Task 3: Glass window and drawing base
- [ ] `win::comp::GlassWindow`: window, blur sprites with rounded clips, Direct2D swap chain, text and icon helpers, 1.6 px soft rim. Check: enlarged screenshot shows smooth curves.

### Task 4: Hide, guard, reserve space
- [ ] `win::taskbar::{hide, restore}`, `win::appbar`, `bubble-guard`. Check: kill, hang and Explorer restart each bring back the right state.

### Task 5: Bar with apps, on every screen
### Task 6: Tray, clock, language, volume, network, weather
### Task 7: Bubbles: PC and Tide
### Task 8: Start menu, All Programs, search, power
### Task 9: Previews, right-click menus, reorder, badges, keyboard
### Task 10: Tune, soak test, review, remove personal details, publish

Each of tasks 5 to 9 ends with: `cargo test`, `cargo clippy -- -D warnings`, a screenshot looked at closely, and a commit.
