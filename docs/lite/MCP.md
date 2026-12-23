# Xen3D over MCP
`XEN mcp` serves the Model Context Protocol on stdin/stdout and keeps one document open between calls, so there is no start-up at all.
```
claude mcp add xen3d -- "C:/path/to/Xen3D-Lite/xen.exe" mcp
```
Tools: `run_python scene_info check_mesh render_views contact_sheet open_file import_file export_file undo reset docs`. Ask `docs` for functions by words.
Work in `s = xen3d.Scene.current()`: that is the document the other tools see. An `xen3d.Scene()` of its own is shown as long as a variable of the script holds it and bpy's document was left alone; the reply says which one is shown.
