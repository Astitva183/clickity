# Changelog

All notable changes to Clickity are written here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and Clickity uses
[semantic versioning](https://semver.org).

This file starts with the changes made after 1.0.14; notes for every
published version before it are on the
[Releases page](https://github.com/frypan05/clickity/releases).

## [Unreleased]

### Added

- macOS: the settings window now follows the Windows layout - a sidebar
  with `general` and `about`, large page headings, and sectioned rows with
  native switches, buttons and a volume slider.
- macOS: the menu-bar item shows a keyboard symbol instead of the
  "Clickity" text.
- `CONTRIBUTING.md`, `MAINTAINING.md` and an MIT `LICENSE`.

### Changed

- The site footer credits "made with ♥ by daksh sharma".

### Fixed

- macOS: the app no longer crashes on the first keypress. The key listener
  is Clickity's own event tap; rdev's character conversion calls TSM APIs
  that macOS 14+ only allows on the main thread.
- macOS: an Accessibility grant left behind by an older build is repaired
  (`Allow Accessibility…` → `Repair permission`), and a copy running from
  the DMG or Downloads is explained instead of prompting forever.
- macOS: the update check no longer blocks the window.

## Earlier versions

See the [Releases page](https://github.com/frypan05/clickity/releases).
