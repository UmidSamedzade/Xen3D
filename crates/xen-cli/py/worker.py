"""The Python half of `xen mcp`: one long-lived namespace over one document, driven by JSON lines.

Request: {"op": "run", "code": str, "load": path|null, "save": path} or {"op": "docs", "query": str}.
The protocol uses private copies of stdin and stdout, so nothing a script prints can corrupt it.
"""
import ast
import inspect
import json
import os
import sys
import tempfile
import traceback

requests = os.fdopen(os.dup(0), "r", encoding="utf-8", newline="\n")
replies = os.fdopen(os.dup(1), "w", encoding="utf-8", newline="\n")
devnull = os.open(os.devnull, os.O_RDONLY)
os.dup2(devnull, 0)
os.dup2(2, 1)
sys.stdin = open(os.devnull, encoding="utf-8")

namespace = {}
# The documents as the last call left them: bpy's, and the xen3d scenes that the script's variables hold.
known = {"bpy": None, "scenes": {}, "show": None}


def setup():
    import bpy
    import numpy
    import xen3d
    import xen3d.session
    namespace.update(__name__="__main__", bpy=bpy, np=numpy, numpy=numpy, xen3d=xen3d)
    try:
        import mathutils
        namespace["mathutils"] = mathutils
    except ImportError:
        pass


def split_last_expression(code):
    """The statements, and the source of a closing expression whose value is shown (or None)."""
    tree = ast.parse(code, "<run_python>")
    if not tree.body or not isinstance(tree.body[-1], ast.Expr) or tree.body[-1].col_offset != 0:
        return code, None
    lines = code.splitlines(True)
    start = tree.body[-1].lineno - 1
    return "".join(lines[:start]), "\n" * start + "".join(lines[start:])


def run(request):
    import xen3d.session as session
    if request.get("load"):
        with open(request["load"], "rb") as f:
            session.from_bytes(f.read())
        known.update(bpy=session.to_bytes(), show=None)
    reply = {"ok": True, "output": "", "value": None, "error": None}
    with tempfile.TemporaryFile("w+b") as capture:
        saved = os.dup(1), os.dup(2), sys.stdout, sys.stderr
        stream = os.fdopen(os.dup(capture.fileno()), "w", encoding="utf-8", errors="replace", buffering=1)
        os.dup2(capture.fileno(), 1)
        os.dup2(capture.fileno(), 2)
        sys.stdout = sys.stderr = stream
        try:
            body, last = split_last_expression(request["code"])
            session.run(body, namespace, filename="<run_python>")
            if last is not None:
                value = eval(compile(last, "<run_python>", "eval"), namespace)
                if value is not None:
                    reply["value"] = repr(value)
        except SystemExit as e:
            if e.code not in (None, 0):
                reply.update(ok=False, error=f"SystemExit: {e.code}")
        except BaseException as e:
            frames = traceback.extract_tb(e.__traceback__)
            mine = next((i for i, f in enumerate(frames) if f.filename == "<run_python>"), None)
            where = traceback.format_list(frames[mine:]) if mine is not None else []
            reply.update(ok=False, error="".join(where + traceback.format_exception_only(type(e), e)).rstrip())
        finally:
            stream.flush()
            sys.stdout, sys.stderr = saved[2], saved[3]
            os.dup2(saved[0], 1)
            os.dup2(saved[1], 2)
            os.close(saved[0])
            os.close(saved[1])
            stream.close()
        capture.seek(0)
        reply["output"] = capture.read().decode("utf-8", "replace")
    data, note = shown(session)
    if note:
        reply["output"] += ("" if not reply["output"] or reply["output"].endswith("\n") else "\n") + note + "\n"
    with open(request["save"], "wb") as f:
        f.write(data)
    return reply


def shown(session):
    """What the other tools are to see: bpy's document, or the xen3d.Scene() that the script worked on while it left bpy's alone."""
    import _xen3d
    from bpy import _state
    from xen3d.scene import Scene
    data = session.to_bytes()
    held = {id(s.doc): s for s in namespace.values() if isinstance(s, Scene) and s.doc is not _state.doc and s.doc.count("Object")}
    now = {k: bytes(_xen3d.doc_to_bytes(s.doc)) for k, s in held.items()}
    changed = [k for k, b in now.items() if known["scenes"].get(k) != b]
    touched = known["bpy"] is not None and known["bpy"] != data
    empty = not _state.doc.count("Object")
    known.update(bpy=data, scenes=now)
    if not changed and not touched and known["show"] in now:
        return now[known["show"]], None
    known["show"] = None
    if not changed:
        lost = Scene._last is not None and Scene._last() is None and empty
        Scene._last = None if lost else Scene._last
        return data, "note: an xen3d.Scene() was made and is gone, since no variable of the script holds it; the other tools see xen3d.Scene.current()" if lost else None
    if touched and not empty:
        return data, "note: this script changed both bpy's document and an xen3d.Scene(); the other tools see bpy's. Work in xen3d.Scene.current(), which is bpy's document"
    known["show"] = changed[-1]
    return now[changed[-1]], "note: the other tools now see this xen3d.Scene(), not bpy's document; xen3d.Scene.current() is both"


def describe(name, thing):
    try:
        signature = str(inspect.signature(thing))
    except (TypeError, ValueError):
        signature = ""
    doc = inspect.getdoc(thing) or ""
    return f"{name}{signature}\n    " + doc.strip().replace("\n", "\n    ")


def members(prefix, module, depth, out, seen):
    for name, thing in sorted(vars(module).items()):
        if name.startswith("_") or id(thing) in seen:
            continue
        full = f"{prefix}.{name}"
        if inspect.ismodule(thing):
            if depth and getattr(thing, "__name__", "").startswith(("xen3d", "bpy", "bmesh", "mathutils")):
                seen.add(id(thing))
                members(full, thing, depth - 1, out, seen)
        elif callable(thing) and getattr(thing, "__module__", "xen3d").split(".")[0] in ("xen3d", "bmesh", "_xen3d", "mathutils", "bpy"):
            out.append((full, thing))
            if inspect.isclass(thing):
                for n, m in sorted(vars(thing).items()):
                    if not n.startswith("_") and callable(m):
                        out.append((f"{full}.{n}", m))


def docs(request):
    import importlib
    import pkgutil
    found, seen = [], set()
    for top in ("xen3d", "bmesh", "mathutils"):
        try:
            package = importlib.import_module(top)
            # Submodules are attributes only once imported.
            for sub in pkgutil.iter_modules(getattr(package, "__path__", [])):
                if sub.name != "runner" and not sub.name.startswith("_"):
                    importlib.import_module(f"{top}.{sub.name}")
            members(top, package, 2, found, seen)
        except ImportError as error:
            print(f"docs: {error}", file=sys.stderr)
    words = request.get("query", "").lower().split()
    if not words:
        return {"ok": True, "output": "Modules and functions:\n" + "\n".join(n for n, _ in found)}
    hits = [(n, t) for n, t in found if all(w in (n + " " + (inspect.getdoc(t) or "")).lower() for w in words)]
    hits.sort(key=lambda h: (not all(w in h[0].lower() for w in words), len(h[0])))
    if not hits:
        return {"ok": True, "output": f"nothing matches {request['query']!r}; call docs with an empty query to list everything. bpy follows Blender 5.2's API."}
    text = "\n\n".join(describe(n, t) for n, t in hits[:12])
    if len(hits) > 12:
        text += "\n\nAlso: " + ", ".join(n for n, _ in hits[12:60])
    return {"ok": True, "output": text}


def main():
    started = False
    for line in requests:
        request = json.loads(line)
        try:
            if not started:
                setup()
                started = True
            reply = run(request) if request["op"] == "run" else docs(request)
        except BaseException as e:
            reply = {"ok": False, "output": "", "value": None, "error": "".join(traceback.format_exception_only(type(e), e)).rstrip(), "broken": True}
        replies.write(json.dumps(reply) + "\n")
        replies.flush()


main()
