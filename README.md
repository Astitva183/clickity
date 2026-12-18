# Clickity

Keyboard sounds from Mechvibes sound pack `.zip` files.

## Idle Memory: <10 MB | Installer Size: <2MB | CPU Usage: <1% (on heavy typing)>

## Download
Get the latest installer from the [Releases page](https://github.com/frypan05/clickity/releases/latest):

| System | File | Direct link |
| --- | --- | --- |
| Windows 10/11 | `Clickity-windows-x64.exe` | [download](https://github.com/frypan05/clickity/releases/latest/download/Clickity-windows-x64.exe) |
| macOS 11+ (Intel and Apple Silicon) | `Clickity-macos-universal.dmg` | [download](https://github.com/frypan05/clickity/releases/latest/download/Clickity-macos-universal.dmg) |
| Linux (Debian, Ubuntu, Mint) | `Clickity-linux-amd64.deb` | [download](https://github.com/frypan05/clickity/releases/latest/download/Clickity-linux-amd64.deb) |

You also need a Mechvibes sound pack `.zip` (do not unzip it).
## Download and load a sound pack

1. Visit [Mechvibes](https://mechvibes.com/) and download a keyboard sound pack compatible with Mechvibes 2 or 3.
2. Keep the pack as a `.zip` file. **Do not extract it.**
3. Load that ZIP in Clickity:
   - **Windows:** Open Clickity from the Start menu and choose **Choose ZIP**. Clickity remembers the pack location, so leave the ZIP where it is.
   - **Linux:** Run `clickity "/path/to/your-pack.zip"`.
   - **macOS:** Run `clickity "/path/to/your-pack.zip"` in Terminal.

Replace the example path with the location where you saved the downloaded pack. For example:

```sh
clickity "$HOME/Downloads/my-sound-pack.zip"
```

Clickity supports keyboard packs in Mechvibes 2 (`single` and `multi`) and Mechvibes 3 formats. Packs may include press/release sounds and randomized variants.

## Windows
1. Run `Clickity-windows-x64.exe` and follow the installer (no admin rights needed).
2. Open Clickity from the Start menu and choose your sound pack `.zip`.
3. The tray icon (near the clock) has: open another pack, mute, volume, start with Windows, quit.

The selected pack name and its location are shown in the app. Nothing is saved between runs: pass the pack path each time (or choose it in the app), and volume and update settings reset on restart.

- SmartScreen may warn because the exe is unsigned ("More info" then "Run anyway").
- Windows does not pass keys typed into "Run as administrator" windows to normal apps, so those are silent.

## macOS
1. Open the `.dmg` and drag **Clickity** onto **Applications**.
2. The first time, right-click Clickity in Applications and choose **Open** (the app is not notarized, so a plain double-click is blocked once).
3. Choose your sound pack `.zip` when asked.
4. Allow Clickity under **System Settings > Privacy & Security > Accessibility** so it can hear key presses, then open it again.

It runs in the background with no Dock icon. To stop it: `pkill clickity-bin` in Terminal, or quit it from Activity Monitor. The app does not record or send typed text.

## Linux
1. Install the package: `sudo apt install ./Clickity-linux-amd64.deb`
2. Allow reading the keyboard once: `sudo usermod -aG input $USER`, then log out and in. Note that this lets any program of yours read all keystrokes.
3. Open **Clickity** from your app menu and choose your sound pack `.zip`.

Or from a terminal:

    clickity pack.zip [--volume 70]      # play while you type
    clickity pack.zip --check            # only check that the pack loads

## Why it is light
- Waits on the operating system for keys; nothing polls.
- The audio stream pauses about 1.5 s after the last sound and closes after 30 s.
- Only the audio that keys actually play is kept in memory (16-bit, mono when possible).
- Only listens to the keyboard and mouse buttons (Raw Input / evdev / event tap). Nothing is logged, saved or sent.

## Pack formats
Mechvibes 2 (`single` and `multi`, including `-up` release sounds and `{0-4}` random files)
and Mechvibes 3. Keyboard packs, plus mouse packs (load a mouse pack such as G-PRO Mouse or
Soft Click and clicks play its sounds instead; keys a keyboard pack does not define use the "A" sound).
