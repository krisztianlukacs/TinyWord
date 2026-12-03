#!/bin/sh
# Builds TinyWord and installs it into /Applications (or ~/Applications).
set -e
cd "$(dirname "$0")"

./bundle.sh

DEST=/Applications
if [ ! -w "$DEST" ]; then
  DEST="$HOME/Applications"
  mkdir -p "$DEST"
fi

# Quit a running instance so it can be replaced.
if pgrep -x TinyWord >/dev/null; then
  osascript -e 'quit app "TinyWord"' >/dev/null 2>&1 || true
  sleep 1
  pkill -x TinyWord 2>/dev/null || true
fi

rm -rf "$DEST/TinyWord.app"
cp -R TinyWord.app "$DEST/"

# Let Finder know about the new version (for "Open With" on .docx files).
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$DEST/TinyWord.app" >/dev/null 2>&1 || true

echo "Installed: $DEST/TinyWord.app"
