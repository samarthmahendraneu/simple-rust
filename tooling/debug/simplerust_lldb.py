"""LLDB source-map helper for SimpleRust binaries built with `simplerust build --debug-map`."""

import json
import os
import lldb

_SOURCEMAP_CACHE = None


def _find_sourcemap():
    global _SOURCEMAP_CACHE
    if _SOURCEMAP_CACHE is not None:
        return _SOURCEMAP_CACHE
    for root, _dirs, files in os.walk(os.getcwd()):
        for name in files:
            if name.endswith(".sourcemap.json") or name == ".simplerust-sourcemap.json":
                with open(os.path.join(root, name), "r", encoding="utf-8") as fh:
                    _SOURCEMAP_CACHE = json.load(fh)
                    return _SOURCEMAP_CACHE
    return None


def sr_bp(debugger, command, result, _internal_dict):
    """Set a breakpoint by SimpleRust location: `sr-bp file.sr:line`."""
    target = debugger.GetSelectedTarget()
    sm = _find_sourcemap()
    if not sm or ":" not in command:
        result.SetError("usage: sr-bp <file.sr>:<line> (with *.sourcemap.json in cwd)")
        return
    sr_file, line_str = command.strip().rsplit(":", 1)
    sr_line = int(line_str)
    default_rs = sm.get("rs_file", "")
    default_sr = sm.get("sr_file", "")
    for entry in sm.get("mappings", []):
        entry_sr = entry.get("sr_file", default_sr)
        if entry_sr.endswith(sr_file) and entry.get("sr_line", 0) >= sr_line:
            rs_file = entry.get("rs_file", default_rs)
            rs_line = entry["rs_line"]
            bp = target.BreakpointCreateByLocation(rs_file, rs_line)
            result.PutCString(f"Breakpoint -> {rs_file}:{rs_line} (id={bp.GetID()})")
            return
    result.SetError(f"No mapping for {sr_file}:{sr_line}")


def __lldb_init_module(debugger, _internal_dict):
    debugger.HandleCommand("command script add -f simplerust_lldb.sr_bp sr-bp")
