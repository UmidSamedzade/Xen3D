"""Puts a finished build in place: the program into bin/, the Python module into python/. Usage: python tools/install.py [release|dist]"""
import os, shutil, sys
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__))); profile = sys.argv[1] if len(sys.argv) > 1 else "dist"
built = os.path.join(os.environ.get("CARGO_TARGET_DIR", os.path.join(root, "target")), profile)
win, mac = os.name == "nt", sys.platform == "darwin"
exe = "xen.exe" if win else "xen"
module, name = ("_xen3d.dll", "_xen3d.pyd") if win else ("lib_xen3d.dylib" if mac else "lib_xen3d.so", "_xen3d.so")
os.makedirs(os.path.join(root, "bin"), exist_ok=True)
for a, b in ((exe, os.path.join("bin", exe)), (module, os.path.join("python", name))):
    if not os.path.exists(os.path.join(built, a)): sys.exit(f"{os.path.join(built, a)} is missing: cargo build --profile {profile} -p xen-cli -p xen-py")
    shutil.copy2(os.path.join(built, a), os.path.join(root, b)); print("installed", b)
