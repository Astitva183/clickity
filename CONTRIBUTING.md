# Contributing to Clickity

Thanks for helping. Bug reports, fixes, features and new sound-pack support are all welcome.

Clickity is a small background app that plays a sound for every key you press. It should stay small: light on memory and CPU, quiet when idle, and easy to reason about. Every change should keep it that way.

## What Clickity is, and is not

- It is a keyboard-sound player: it reads key and mouse-button events and plays samples from a Mechvibes pack `.zip`.
- It is not a key remapper, a macro tool or a keylogger. It never records, stores or sends what you type.
- It runs on Windows 10/11, macOS 11+ and Linux (GTK 4). Keep the three front ends (`src/win.rs`, `src/macos.rs`, `src/linux.rs`) and their windows feeling like the same app.

Features that add a background service, a network call that is not an update check, or noticeable idle CPU are usually out of scope. Open an issue before writing one.

## AI agents

AI-assisted contributions are welcome; much of Clickity was written that way. You are still the author of what you submit: be able to explain every line, defend the design and fix it when it breaks.

- Understand the change, not just the diff.
- Test it on a real desktop, on every platform it touches.
- Unverified, untested agent output with no thought behind it is closed.

## Before you start

- **Bugs:** search the issues first. If it is new, open a report with your OS and version, the Clickity version (shown in the window), the sound pack you used, and the steps to reproduce it.
- **Features:** open a feature request first. Clickity aims to stay slim; agree on the idea before writing code.
- **Sound-pack problems:** say which pack, which app made it (Mechvibes 2 `single`/`multi` or Mechvibes 3), and whether `clickity pack.zip --check` loads it.

## Building

You need a stable Rust toolchain. The platform needs:

- **Windows:** the MSVC toolchain (Visual Studio Build Tools).
- **macOS:** Xcode command line tools.
- **Linux:** `libasound2-dev`, `libgtk-4-dev` and `pkg-config` (Debian/Ubuntu: `sudo apt install libasound2-dev libgtk-4-dev pkg-config`).

```sh
cargo build --release
cargo run -- path/to/pack.zip
```

Command line, useful while testing:

```sh
clickity pack.zip                 # play while you type
clickity pack.zip --check         # only check that the pack loads
clickity pack.zip --demo          # play a demo, then listen
clickity pack.zip --volume 70     # set the volume (0-200)
clickity pack.zip --mouse mouse.zip
```

On Linux, reading the keyboard needs membership of the `input` group (`sudo usermod -aG input $USER`, then log out and in). On macOS the event tap needs Accessibility permission; see the macOS section of the [README](README.md).

## Branches

- Fork the repository and branch from `main`. Nobody pushes to `main`.
- Name the branch after the change: `fix/…`, `feat/…`, `docs/…` or `perf/…`.
- Keep it short-lived and rebased on `main`. Rebase; do not merge `main` into it.

## Commits

- **Summary line:** imperative, plain language, 50 to 72 characters. "Keep the last pack loaded when the window closes", not "fix bug" or "update macos_ui.rs".
- **Body:** why the change is needed and anything surprising. The diff already shows what changed.
- **One logical change per commit.** Squash fixups before opening the pull request.
- **Honest authorship.** The person who commits owns the change. Credit an AI that helped with a `Co-Authored-By:` line.

## Testing your change

There is no per-pull-request CI yet; the release workflow builds everything only when a tag is pushed. Run the checks locally:

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Then run the app and actually use it:

1. Load a pack and type for a minute. Keys, held keys (no machine-gun repeats), modifiers, Enter, Backspace, arrows and the numpad should each sound right.
2. Test the platforms your change touches. The shared modules (`pack.rs`, `audio.rs`, `keys.rs`, `persist.rs`) affect all three; a change to `win.rs`, `macos.rs` or `linux.rs` affects one. Say in the pull request what you could not test.
3. For pack changes, try a Mechvibes 2 pack and a Mechvibes 3 pack, and a mouse pack.
4. For macOS permission changes, test both a fresh grant and the "toggle is on but the app is silent after an update" case.
5. For UI changes, look at the window at least on a small and a large screen, and in dark and light macOS appearance.

## Performance

Speed and weight are the product. Before and after, compare idle memory and CPU while typing (Task Manager, Activity Monitor, or `top`).

- Do not poll. Wait on the OS for input, as the existing front ends do.
- Do not keep the audio stream or a decoder busy when nothing is playing.
- A regression needs a reason worth its cost. Look for another way first.

## Pull requests

- **One change** per pull request.
- **A title that reads as a release-note line**, in plain language. GitHub generates the release notes from merged pull request titles.
- **What changed, why, and how you verified it**, naming the OS, Clickity version and sound pack. Include before/after numbers for anything that could affect speed or memory.
- **What you did not test**, so the reviewer knows where to look.
- **The issue it fixes**, as `Fixes #123`.

A pull request merges once the checks pass and a build with the change has been used on a real desktop. See [MAINTAINING.md](MAINTAINING.md) for how it is reviewed and released.

## Writing style

Plain, active language in code comments, docs, commit messages and UI text. Short sentences. Name what the user sees and does: "The window stays open when the permission prompt appears", not "Permission dialog suppression logic".

The settings windows use lowercase headings (`general.`, `about.`, `sound`, `playback`) and quiet, descriptive labels. Match that.

## License

By contributing, you agree that your contributions are licensed under the [MIT License](LICENSE).
