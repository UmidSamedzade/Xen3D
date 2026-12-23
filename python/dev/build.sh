#!/usr/bin/env bash
# Builds _xen3d and puts it beside the packages. Extra arguments go to cargo, e.g. --release. A failed build leaves the old module in place.
set -eo pipefail
cd "$(dirname "$0")/../.."
root=$(pwd -W 2>/dev/null || pwd)
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}" CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-3}
cargo build -p xen-py --message-format short "$@" 2>&1 | { grep -v '^   Compiling' || true; }
kind=debug; [[ " $* " == *" --release "* ]] && kind=release
for f in _xen3d.dll lib_xen3d.so lib_xen3d.dylib; do
  [ -f "$CARGO_TARGET_DIR/$kind/$f" ] || continue
  case $f in *.dll) out=python/_xen3d.pyd;; *) out=python/_xen3d.so;; esac
  cp "$CARGO_TARGET_DIR/$kind/$f" "$out"
done
# Which file holds which operator, so that only those in use are imported. Xen3D Lite takes the list of the full version.
[[ " $* " == *" --no-default-features "* ]] || python python/dev/index_ops.py || python3 python/dev/index_ops.py
# Python reads compiled modules even where it may not write them; they halve the start-up time.
(cd python && PYTHONDONTWRITEBYTECODE= python -m compileall -q bpy bmesh mathutils bpy_extras openvdb xen3d _xen3d_lazy.py)
