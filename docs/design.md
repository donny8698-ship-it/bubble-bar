# Design

## Aim

Replace the look of the Windows 11 taskbar and Start menu without losing what they do. Judged first on nothing going missing, then on looks, then on speed and memory.

## Rules

1. **Rebuild the buttons, open Windows' own panels.** Explorer keeps running and still owns the desktop, notifications, calendar and quick settings.
2. **The Windows taskbar can always come back.** After quitting, a crash, a freeze or a forced end.
3. **Never show a made-up number.** A usage figure that cannot be read is a dash.
4. **No network unless someone chooses a place or traditions for the local calendars, no sign-in details, no administrator rights, no code injected into other programs.**
5. **Draw only when something visible changes.**

## How it fits together

| Program | Job |
|---|---|
| `bubble-bar` | Draws everything and handles clicks |
| `bubble-guard` | Restores the Windows taskbar when the bar stops or freezes |
| `bubble-tide` | Status line command that saves usage figures to a local file |

**Hiding.** Explorer's taskbars are made fully transparent and nothing else, so Windows goes on reserving their 48 px and no window or desktop icon moves. The bar checks once a second, and when Explorer restarts.

**Tray.** Programs send icon requests to the first window called `Shell_TrayWnd`. The bar puts its own in front, notes each request and passes it on to Explorer.

**Drawing.** Windows.UI.Composition gives the live blur, clipped to rounded shapes. Direct2D draws the contents into a swap chain on top. One thread draws; slow work happens on others.

**Panels.** Opened with Windows' shortcuts on the main screen, and by pressing Explorer's own hidden buttons through UI Automation on other screens.

## Measures

Pills are 40 px high with 6 px beneath and 10 px between. When space runs out, search shrinks first, then the date goes, then the weather, then extra apps move into a "more" button.
