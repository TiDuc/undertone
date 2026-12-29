<p align="center">
  <img src="assets/icon.svg" width="160" alt="Undertone logo: a curled-up green chameleon">
</p>

<h1 align="center">Undertone</h1>

<p align="center">Makes the Windows 11 taskbar take the color of the app or web page above it.</p>

## What it does

- Follows the color as you switch apps or the page changes.
- Switches taskbar text and icons between dark and light so they stay readable.
- Slides along with an auto-hidden taskbar.
- Gets out of the way on the desktop and in full-screen apps.
- One small exe, almost no CPU while the taskbar is hidden.

## How it works

Undertone draws a colored strip right behind a transparent taskbar. It reads a few rows of pixels
just above the taskbar, picks the dominant color and fades to it. Nothing is injected into Explorer,
and nothing leaves your computer.

## Install

1. Install [TranslucentTB](https://github.com/TranslucentTB/TranslucentTB), which makes the taskbar
   transparent, and set **Desktop** and **Visible window** to **Clear**.
2. Download **undertone.exe** from the [latest release](../../releases/latest), put it in a folder
   you will keep, and run it.
3. Click the chameleon in the tray for **Pause**, **Start with Windows** and **Quit**.

Windows 11, 64-bit. The exe is not code-signed, so Windows may warn you the first time:
choose **More info**, then **Run anyway**.

| Option | |
|---|---|
| `--autostart` | Start with Windows from this location, and run now |
| `--quit` | Stop the running copy |
| `--log` | Print color and theme changes to stderr |

## Good to know

- To recolor taskbar icons, Undertone switches the Windows *system* light/dark setting, so the Start
  menu changes too. Your own choice comes back on the desktop, on Pause and on Quit.
- Over photos and video it uses the average color, so the match is approximate.
- Primary monitor only. Developed with an auto-hidden taskbar; an always-visible one is not tested yet.

## Development

With [Rust](https://rustup.rs) installed:

```
cargo build --release        # target/release/undertone.exe
cargo test
python assets/make_icon.py   # redraw the icon, needs pillow and resvg_py
```
