#!/bin/bash
# Entry point of Clickity.app. The real binary owns the UI now: it shows the
# menu-bar item and the Clickity window, and remembers the chosen sound
# pack itself (~/Library/Application Support/Clickity/pack-path), so
# quitting and reopening never loses the selection.
DIR="$(cd "$(dirname "$0")" && pwd)"
BIN="$DIR/clickity-bin"

# Restart cleanly if an older copy is already running.
pgrep -x clickity-bin >/dev/null 2>&1 && pkill -x clickity-bin

exec "$BIN" "$@"
