#!/system/bin/sh
# Caventus Render Mode front-end.
#
# The engine lives in caventus-bin (rust/src/render.rs) so that Render Mode and
# the thermal guard share a single implementation and a single snapshot format.
# This wrapper keeps the module usable from the WebUI/shell regardless of where
# it is called from, and gives a clear message if the native binary is missing.
MODDIR=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
BIN="$MODDIR/bin/caventus-bin"

if [ -x "$BIN" ]; then
  exec "$BIN" render "$@"
fi

echo "RENDER_MODE_NEEDS_NATIVE_ENGINE (caventus-bin not found)" >&2
echo "Render Mode intentionally has no shell reimplementation: one code path," >&2
echo "one snapshot format, no shell/Rust drift. Reinstall the module zip." >&2
exit 1