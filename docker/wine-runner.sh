#!/bin/sh
set -eu

# Headless Wine runner for non-graphical x86_64-pc-windows-gnu unit test binaries.
# Runs entirely inside the ephemeral container filesystem as non-root (65534:65534).
export WINEDEBUG="${WINEDEBUG:--all}"
export WINEARCH=win64
export WINEPREFIX="${WINEPREFIX:-/opt/wine-prefix}"
export XDG_RUNTIME_DIR="/tmp/xdg"
unset DISPLAY WAYLAND_DISPLAY

mkdir -p "$XDG_RUNTIME_DIR"

# Expose MinGW runtime DLLs (if dynamically linked) without modifying host state.
mingw_paths=""
for dir in /usr/x86_64-w64-mingw32/lib /usr/lib/gcc/x86_64-w64-mingw32/*-posix /usr/lib/gcc/x86_64-w64-mingw32/*-win32; do
  if [ -d "$dir" ]; then
    mingw_paths="${mingw_paths:+${mingw_paths};}${dir}"
  fi
done
if [ -n "$mingw_paths" ]; then
  export WINEPATH="${mingw_paths}${WINEPATH:+;${WINEPATH}}"
fi

export PATH="/usr/lib/wine:${PATH}"
exec wine64 "$@"
