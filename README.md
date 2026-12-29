# Bubble Bar

A glass taskbar for Windows 11 with a Windows 7 style Start menu and small usage bubbles, written in Rust.

- **Floating glass pills**, grouped in the centre, with live blur behind them.
- **A Start menu that lists everything.** Pinned and recent apps first, then *All Programs* with every app and its folders, A to Z. Start typing to search.
- **Launch bubble.** Start, Search, Task View and File Explorer together in one pill.
- **Search.** Finds files, folders and apps by name as you type, in a window laid out like a file browser, with mist over the rest of the screen.
- **Gauges.** A small dashboard for processor, memory and drive C:, and for how much of your Claude, ChatGPT or Gemini limit is used. Click for full dials. It shows a dash when a figure cannot really be read; it never guesses.
- **Notifications and widgets.** Notifications arrive as glass cards and wait behind the bell. The weather button opens weather, what is playing, a calendar and your usage.
- **Make it yours.** A settings page for colour, shape, buttons and movement, with the real bar as the preview.
- **Windows' own panels.** Quick settings and Task View are opened, not replaced.

It uses no internet connection, needs no administrator rights, and changes no Windows files.

> **Early version.** It has been tested on one Windows 11 PC, at 100% scaling only. It relies on parts of Windows that Microsoft does not document, so a Windows update may break it. Read *Getting your taskbar back* first.

## Getting your taskbar back

Bubble Bar makes the Windows taskbar invisible; it does not remove it. A small guard program brings it back if Bubble Bar crashes, freezes or is ended, restarts the bar once, and after a second failure within ten minutes leaves the Windows taskbar in place.

To bring it back by hand:

```powershell
.\bubble-guard.exe --restore
```

If that ever fails, restart *Windows Explorer* from Task Manager (Ctrl+Shift+Esc), or sign out and in.

## Build and run

You need [Rust](https://rustup.rs) and Microsoft's C++ build tools.

```powershell
cargo build --release
```

Try it above your normal taskbar first, which hides nothing:

```powershell
.\target\release\bubble-bar.exe --beside
```

Then for real:

```powershell
.\target\release\bubble-bar.exe
```

To close it, right-click an empty part of the bar and choose *Close Bubble Bar*, or:

```powershell
.\target\release\bubble-bar.exe --quit
```

Keep the three `.exe` files in the same folder. If `bubble-guard.exe` is missing, Bubble Bar runs above the Windows taskbar and does not hide it. Settings are in `%USERPROFILE%\.bubble-bar`. Bubble Bar does not start by itself when you sign in unless you switch that on.

Leave Windows' *Automatically hide the taskbar* off: Windows keeps the space free that Bubble Bar uses.

## Search

Click Search. Type part of a name; several words all have to match. The arrow keys, Enter and Esc work.

To be this quick, Bubble Bar keeps a list of the names, folders and dates of the files on your drives in `%USERPROFILE%\.bubble-bar\files.bin`, and listens for changes. It never reads what is inside the files for this, and the list stays on your PC. The first listing takes a little while; you can search what has been found so far. Some folders of Windows' own and temporary files are left out. USB drives are listed when Bubble Bar starts and are not listened to, so that they can be removed safely.

## Notifications

Windows asks once whether Bubble Bar may read notifications. While it may, Windows' own pop-up is made invisible and ours is shown instead. If one cannot be read, Windows' own is shown. It comes back when Bubble Bar closes, crashes or is ended. To keep Windows' pop-ups, switch off *Bubble Bar shows notifications* in the settings.

A notification you can type a reply into opens its app instead.

## Settings

Right-click an empty part of the bar and choose *Bubble Bar settings*, or type "bubble" in the Start menu. Every change shows on the bar at once.

| | |
|---|---|
| Glass | Automatic, dark or light; eight tints, one of them your Windows accent colour; see-through to solid; four sets of ring colours |
| Shape | Left, centre or right; square to round corners; space between pills; app icon size |
| Buttons | Show or hide Search, Task View, File Explorer, PC usage, Tide, Weather, Date and Bell |
| Behaviour | Calm, water or jelly bubbles; whose usage Tide shows; growing icons; the Windows key; notifications; opening at sign-in |

*Back to defaults* can be undone until you change something else. The page also works with Tab, the arrow keys, Space and Esc.

## Tide: where the figures come from

| | Source | What you need to do |
|---|---|---|
| Claude | Claude Code's [status line](https://code.claude.com/docs/en/statusline) | Set `bubble-tide` as the status line. Works when Claude Code runs in a terminal; the desktop app did not run it when tested. |
| ChatGPT | The session files Codex keeps in `%USERPROFILE%\.codex` | Nothing. Updates when you use Codex. |
| Gemini | Google Antigravity's status line | Set `bubble-tide` as its status line. Tested with sample data only. |

For Claude Code, add this to `%USERPROFILE%\.claude\settings.json`, with your own path:

```json
"statusLine": { "type": "command", "command": "C:/path/to/bubble-tide.exe" }
```

Readings older than 30 minutes are dimmed. Once a limit has started again, its figure becomes a dash until the next reading. Sign-in details are never read.

## Keyboard

| Keys | |
|---|---|
| Windows key | Start menu |
| Win+S | Search |
| Win+1 to 9 | Open or switch to that app |
| Win+T, Win+B | Move along the apps, or the tray |

Other Windows shortcuts are left alone.

## Not there yet

- Progress bars and number badges on app icons
- Recent files in an app's right-click menu
- Media buttons in previews, and showing a window full size when you point at its preview
- Dropping a file on an app icon
- A Do Not Disturb sign on the bell
- Signs for microphone or location in use, and for Chinese or English typing mode
- Names for screen readers
- Searching for words inside files

While a program running as administrator is in front, the Windows key may open the original Start menu.

## Thanks

The look of the bar is inspired by [Smooth](https://github.com/fursonek/smooth). No code from it is used.

## Licence

[MIT](LICENSE)
