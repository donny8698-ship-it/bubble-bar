# Bubble Bar

Bubble Bar replaces the Windows 11 taskbar with a short row of glass pills, and brings back the Windows 7 Start menu: click Start, and every app on your PC is listed.

![Bubble Bar along the bottom of the screen: Start, Search, Task View and File Explorer, three open apps, two usage circles, the weather, the tray with the date and time, and a bell](docs/bar.png)

**[Download bubblebar.exe](https://github.com/donny8698-ship-it/bubble-bar/releases/latest/download/bubblebar.exe)** for 64-bit Windows 11. You do not need Rust or anything else.

> **This is an early version.** It has been tested on one PC, at 100% scaling. It uses parts of Windows that Microsoft does not document, so a Windows update may break it. If that happens, see [Getting your taskbar back](#getting-your-taskbar-back).

Bubble Bar goes online only if you choose a place or traditions for the [local calendars](#local-calendars). It needs no administrator rights and changes no Windows files. If you connect ChatGPT or Claude, that company's own program goes online to fetch your limits.

## Along the bar, left to right

| | When you click it |
|---|---|
| Start | Your pinned and recent apps, with All Programs below them: every app and its folders, A to Z. Type to search. |
| Search | Finds files, folders and apps by name as you type. Right-click a result for more. |
| Task View, File Explorer | The ones you already have. |
| Your apps | Opens or switches to an app. |
| Two circles | How busy your PC is, and how much of your Claude, ChatGPT or Gemini limit is used. Click for the tide chart. |
| Weather | Weather, a calendar, your usage and, if you choose them, [local calendars](#local-calendars), holidays and the tide. |
| Tray | Your tray icons and language. Sound and network open Windows' own quick settings. |
| Clock and bell | Your notifications. New ones arrive as glass cards. |

## Install

1. Open [bubblebar.exe](https://github.com/donny8698-ship-it/bubble-bar/releases/latest/download/bubblebar.exe). It is not signed, so your browser may ask whether to keep it, and Windows may say it protected your PC. To go on, choose **More info**, then **Run anyway**.
2. Press **Install**. Bubble Bar goes into `%LOCALAPPDATA%\Programs\BubbleBar`, for you only, and into your Start menu. Tick the box first if you want it to open when you sign in to Windows.

The [release page](https://github.com/donny8698-ship-it/bubble-bar/releases/latest) lists the SHA-256 of each download. If you would rather not run an unsigned program, [build it yourself](#build-it-yourself).

**Close it:** right-click an empty part of the bar and choose **Close Bubble Bar**. The Windows taskbar comes back.

**Update it:** open a newer `bubblebar.exe`. Your settings stay.

**Remove it:** in Windows Settings, open **Apps**, then **Installed apps**, and uninstall Bubble Bar. Your settings are kept unless you tick the box to delete them.

Leave **Automatically hide the taskbar** off in Windows. Bubble Bar sits in the space Windows keeps free for its own taskbar.

## Getting your taskbar back

Bubble Bar makes the Windows taskbar invisible; it does not remove it. A small second program, `bubble-guard`, watches the bar. If the bar crashes, freezes or is ended, the guard brings the Windows taskbar back and starts Bubble Bar once more. After a second failure within ten minutes, it leaves the Windows taskbar in place.

To bring it back by hand, run this in PowerShell:

```powershell
& "$env:LOCALAPPDATA\Programs\BubbleBar\bubble-guard.exe" --restore
```

If that fails too, press Ctrl+Shift+Esc and restart Windows Explorer from Task Manager, or sign out and in again.

## The tide chart

Click the two circles. The chart shows how your 5-hour or weekly limit has filled up, and a dashed line estimates where it will be when the limit starts again. **This PC** shows memory and processor over the last day. Point at a line to read a figure. Below it you can close the apps that use the most memory; each one can still ask you to save.

The chart starts empty, and its figures stay on your PC.

## Show your Claude, ChatGPT or Gemini limits

Click the two circles, choose a company and press the blue button. You sign in to that company's own program, which has to be on your PC. Bubble Bar never reads or keeps your password or sign-in.

| | Where the figures come from | Good to know |
|---|---|---|
| ChatGPT | [Codex](https://learn.chatgpt.com/docs/app-server), asked every five minutes | The sign-in is Codex's own and opens OpenAI's page in your browser. |
| Claude | Claude Code, asked for its `/usage` every five minutes, and its [status line](https://code.claude.com/docs/en/statusline) | Also counts what you use in the desktop app and on the web. Asking uses none of your limit. Needs Claude Code 2.1.273 or later. |
| Gemini | Google Antigravity's [status line](https://antigravity.google/docs/cli/statusline) | Tested with sample data only. |

For Claude and Gemini, the button adds one entry, `statusLine`, to that program's settings file. If you already have a status line, yours is left alone. **Disconnect**, or uninstalling Bubble Bar, takes ours out again.

A figure that cannot be read is shown as a dash, never as a guess. Readings older than 30 minutes are dimmed. If your ChatGPT plan has one monthly limit, that is shown instead of the 5-hour and weekly ones.

## Change how it looks and works

Right-click an empty part of the bar and choose **Bubble Bar settings**, or open Bubble Bar again from the Start menu. Changes show on the bar at once.

<img src="docs/settings.png" width="518" alt="The Glass page of the settings: light or dark, eight tints, strength and ring colours">

| | |
|---|---|
| Glass | Dark, light or automatic; eight tints, one of them your Windows accent colour; how see-through it is; ring colours |
| Shape | Left, centre or right; square to round corners; space between pills; icon size; how much an icon grows when you point at it |
| Buttons | Show or hide Search, Task View, File Explorer, PC usage, AI limits (called Tide), weather, date and bell |
| Behaviour | How bubbles move; whose limits are shown; growing icons; the Windows key; notifications; opening when you sign in to Windows |
| Local | Your place and traditions, for the local calendars |

## Keys

| | |
|---|---|
| Windows key | Start menu |
| Win+S | Search |
| Win+1 to Win+9 | Open or switch to that app |
| Win+T, Win+B | Move along the apps, or the tray |

Other Windows shortcuts work as before. While a program running as administrator is in front, the Windows key may open the Windows Start menu instead.

## Local calendars

Click the weather, then **Choose yours**. Pick a town or country and up to four traditions: Chinese, Islamic, Hebrew, Japanese, Hindu, Buddhist or Christian. Each shows today in its own calendar and what the day is good for or what to avoid where the tradition has such a custom. It also lists the next festivals. Choose Tomorrow or click any day in the month to see that day instead. Festivals and public holidays are in gold.

With a town near the sea you also get high and low tide. They are estimates, **not for boating or safety**. Dates that depend on the moon can differ by a day from those announced where you live.

Nothing is loaded until you choose, and a copy stays on your PC so it works without a connection. These see your internet address and what is asked for:

| | What is asked for |
|---|---|
| Google Calendar | The public holiday and festival calendars for your choices |
| [Open-Meteo](https://open-meteo.com/) | The town you look for, and the tide near it |
| jsDelivr | The Chinese almanac, from [lunar-javascript](https://github.com/6tail/lunar-javascript). Bubble Bar reads its lists and never runs it. |

## What it keeps on your PC

**File names, for Search.** Bubble Bar keeps a list of the names, folders and dates of the files on your drives, and updates it as they change. It never reads what is inside them for this, and the list stays on your PC. The first list takes a little while to build. Some of Windows' own folders and temporary files are left out. USB drives are listed only when Bubble Bar starts, so you can still remove them safely.

**Notifications.** Windows asks once whether Bubble Bar may read them. If you allow it, Bubble Bar shows its own cards in place of Windows' pop-ups. A notification it cannot read appears as the usual Windows pop-up, and one you can type a reply into opens its app. To keep Windows' pop-ups, switch off **Bubble Bar shows notifications** in the settings.

The file list, your settings, the chart's figures and the copies for the local calendars are in `%USERPROFILE%\.bubble-bar`.

## Not there yet

- Progress bars and number badges on app icons
- Recent files in an app's right-click menu
- Media buttons in window previews, and a full-size look when you point at one
- Dropping a file on an app icon
- A Do Not Disturb sign on the bell
- Signs for the microphone or location in use, and for Chinese or English typing
- Names for screen readers
- Searching for words inside files

## Build it yourself

You need [Rust](https://rustup.rs) and Microsoft's C++ build tools.

```powershell
cargo build --release
.\target\release\bubble-bar.exe --beside
```

`--beside` shows Bubble Bar above your normal taskbar and hides nothing, so you can try it first. Leave it out to replace the taskbar, and use `--quit` to close it. Keep the three `.exe` files in one folder: without `bubble-guard.exe`, Bubble Bar will not hide the Windows taskbar.

`python release.py <empty folder>` makes the installer and a zip. The zip, also on the release page, runs without installing. Before you delete its folder, close Bubble Bar, press **Disconnect** for Claude or Gemini, and switch off opening at sign-in.

## Thanks

The look of the bar is inspired by [Smooth](https://github.com/fursonek/smooth). None of its code is used.

Bubble Bar is free to use and change under the [MIT licence](LICENSE).
