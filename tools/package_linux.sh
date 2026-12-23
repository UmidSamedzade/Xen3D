#!/bin/bash
# Puts a Python with numpy into the Linux package and its start-up modules into one file. Runs on Linux (or in WSL):
#   package_linux.sh FOLDER_FROM_package.py PYTHON_install_only.tar.gz NUMPY.whl OUT.tar.gz
# Python is from github.com/astral-sh/python-build-standalone, numpy from PyPI; check their sums first.
set -e; here=$(cd "$(dirname "$0")" && pwd); w=$(mktemp -d); trap 'rm -rf "$w"' EXIT; top=$w/Xen3D-Lite
cp -r "$1" "$top"; find "$top" -type f -exec chmod 644 {} +; find "$top" -type d -exec chmod 755 {} +; chmod 755 "$top/xen" "$top/python/_xen3d.so"
tar -xzf "$2" -C "$w"; mv "$w/python" "$top/runtime"; r=$top/runtime; lib=$(echo "$r"/lib/python3.*)
python3 -I -c "import sys, zipfile; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])" "$3" "$lib/site-packages"
# What of it nobody here needs: tests, windows, build tools.
rm -rf "$r"/{include,share} "$r"/lib/{pkgconfig,itcl*,tcl*,tk*,thread*,libtcl*,libtk*} "$lib"/{test,idlelib,tkinter,turtledemo,ensurepip,lib2to3,venv,pydoc_data,config-*} "$lib"/site-packages/{pip,pip-*,setuptools*,bin} "$lib"/lib-dynload/{_tkinter,_test,_ctypes_test,xx}*
rm -rf "$lib"/site-packages/numpy/{f2py,distutils,_pyinstaller,_core/include}; find "$lib" -type d \( -name tests -o -name __pycache__ \) -prune -exec rm -rf {} +; find "$lib" \( -name '*.pyi' -o -name '*.a' -o -name '*.pxd' \) -delete
find "$r/bin" -mindepth 1 ! -name 'python3' ! -name 'python3.[0-9]*' -delete; rm -f "$r"/bin/*-config
python3 -I -c "import re, sys; s = open(sys.argv[1], encoding='utf-8').read(); print(re.search(r\"BUNDLE = r'''(.*?)'''\", s, re.S)[1])" "$here/package.py" > "$w/bundle.py"
"$r/bin/python3" -I -B -X utf8 "$top/python/xen_start.py" -c "$(cat "$w/bundle.py")" "$top/python/start.bin" "$top"
find "$top" -name __pycache__ -prune -exec rm -rf {} +
tar -C "$w" --owner=0 --group=0 -czf "$4" Xen3D-Lite; du -sh "$top" "$4"
