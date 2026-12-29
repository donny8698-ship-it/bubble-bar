# Bubble Bar

A glass taskbar for Windows 11 with a Windows 7 style Start menu and small usage bubbles, written in Rust.

- **Floating glass pills**, grouped in the centre, with live blur behind them.
- **A Start menu that lists everything.** Pinned and recent apps first, then *All Programs* with every app and its folders, A to Z. Start typing to search.
- **Launch bubble.** Start, Search, Task View and File Explorer together in one pill.
- **Search.** Finds files, folders and apps by name as you type, in a window laid out like a file browser, with the rest of the screen dimmed behind it. Right-click a result for more.
- **Gauges.** A small dashboard for processor, memory and drive C:, and for how much of your Claude, ChatGPT or Gemini limit is used. Click for full dials. It shows a dash when a figure cannot really be read; it never guesses.
- **Notifications and widgets.** Notifications arrive as glass cards and wait behind the bell. The weather button opens weather, what is playing, a calendar and your usage.
- **Make it yours.** A settings page for colour, shape, buttons and movement, with the real bar as the preview.
- **Windows' own panels.** Quick settings and Task View are opened, not replaced.

Bubble Bar itself uses no internet connection (Codex does, once you connect ChatGPT), needs no administrator rights, and changes no Windows files.

> **Early version.** It has been tested on one Windows 11 PC, at 100% scaling only. It relies on parts of Windows that Microsoft does not document, so a Windows update may break it. Read *Getting your taskbar back* first.

## Getting your taskbar back

Bubble Bar makes the Windows taskbar invisible; it does not remove it. A small guard program brings it back if Bubble Bar crashes, freezes or is ended, restarts the bar once, and after a second failure within ten minutes leaves the Windows taskbar in place.

To bring it back by hand:

```powershell
.\bubble-guard.exe --restore
```

If that ever fails, restart *Windows Explorer* from Task Manager (Ctrl+Shift+Esc), or sign out and in.

## Download

1. Get `bubble-bar-0.2.0-windows-x64.zip` from [Releases](https://github.com/donny8698-ship-it/bubble-bar/releases/latest) and extract it to a folder of its own that you will keep.
2. Run `bubble-bar.exe`. Nothing is installed; to remove it, close Bubble Bar and delete the folder and `%USERPROFILE%\.bubble-bar`.

The programs are not signed, so Windows may say it protected your PC. *More info*, then *Run anyway*, starts it; if you would rather not, build it yourself as below. The release page lists the zip's SHA-256.

Before you delete or move the folder, press *Disconnect* if you connected Claude or Gemini, and switch off opening at sign-in if you switched it on.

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

Click the two circles, choose Claude, ChatGPT or Gemini, and press the blue button. You sign in to the company's own program, never to Bubble Bar.

| | Comes from | What the button does |
|---|---|---|
| ChatGPT | [Codex](https://learn.chatgpt.com/docs/app-server) | Runs Codex's own sign-in, which opens OpenAI's page in your browser. Bubble Bar then asks Codex for your limits every five minutes. |
| Claude | Claude Code's [status line](https://code.claude.com/docs/en/statusline) | Adds `bubble-tide` as the status line and opens Claude Code, where you sign in. The figures change only while Claude Code runs in a terminal, not in the desktop app. |
| Gemini | Google Antigravity's [status line](https://antigravity.google/docs/cli/statusline) | The same, for Antigravity. Tested with sample data only. |

Each needs that company's program on your PC. The button adds one line, `statusLine`, to `%USERPROFILE%\.claude\settings.json` or `%USERPROFILE%\.gemini\antigravity-cli\settings.json`. A status line you already have is left alone, and *Disconnect* takes ours out again.

Some ChatGPT plans have one limit for the month instead of the 5-hour and weekly ones; it is then shown in their place. Readings older than 30 minutes are dimmed. Once a limit has started again, its figure becomes a dash until the next reading. Bubble Bar never reads or keeps a password or a sign-in.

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
