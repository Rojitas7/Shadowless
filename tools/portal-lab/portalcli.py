#!/usr/bin/env python3
"""Minimal ScreenCast portal client (real xdg-desktop-portal over the PRIVATE bus from env).
usage: portalcli.py [--token T|--token-file F] [--persist N] [--hold SEC] [--appid ID]
Prints one JSON line: {response, streams, restore_token, persist_mode, selectsources_response}.
Exit 3 if DBUS_SESSION_BUS_ADDRESS is not a lab bus."""
import sys, os, json, argparse, itertools
import gi
gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib

ap = argparse.ArgumentParser()
ap.add_argument("--token"); ap.add_argument("--token-file")
ap.add_argument("--persist", type=int, default=2)
ap.add_argument("--hold", type=float, default=0.0)
ap.add_argument("--types", type=int, default=1)   # 1 monitor
ap.add_argument("--timeout", type=float, default=20)
a = ap.parse_args()
addr = os.environ.get("DBUS_SESSION_BUS_ADDRESS", "")
if not addr.startswith("unix:path=/tmp/"):
    print("refusing: not a lab bus", file=sys.stderr); sys.exit(3)
token = a.token or (open(a.token_file).read().strip() if a.token_file and os.path.exists(a.token_file) else None)

bus = Gio.DBusConnection.new_for_address_sync(addr, Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION, None, None)
me = bus.get_unique_name().lstrip(":").replace(".", "_")
loop = GLib.MainLoop(); cnt = itertools.count(1)
DEST, PATH, IFACE = "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.ScreenCast"
out = {}

def call_request(method, params, opts_index=None):
    tok = f"t{next(cnt)}"
    res = {}
    path = f"/org/freedesktop/portal/desktop/request/{me}/{tok}"
    def on_resp(c, s, p, i, sig, par):
        res["code"], res["results"] = par.unpack(); loop.quit()
    sid = bus.signal_subscribe(DEST, "org.freedesktop.portal.Request", "Response", path, None, Gio.DBusSignalFlags.NONE, on_resp)
    # options dict is last tuple element
    p = list(params); p[-1] = dict(p[-1], handle_token=GLib.Variant("s", tok))
    return sid, p, res, tok

def invoke(method, build):
    sid, p, res, tok = call_request(method, build)
    GLib.timeout_add(int(a.timeout * 1000), lambda: (res.setdefault("code", "timeout"), loop.quit(), False)[2])
    bus.call_sync(DEST, PATH, IFACE, method, GLib.Variant(SIGS[method], tuple(p)), None, Gio.DBusCallFlags.NONE, -1, None)
    if "code" not in res: loop.run()
    bus.signal_unsubscribe(sid); return res

SIGS = {"CreateSession": "(a{sv})", "SelectSources": "(oa{sv})", "Start": "(osa{sv})"}
V = GLib.Variant
r = invoke("CreateSession", [{"session_handle_token": V("s", f"s{os.getpid()}")}])
if r["code"] != 0: print(json.dumps({"error": "CreateSession", **{k: str(v) for k, v in r.items()}})); sys.exit(1)
sh = r["results"]["session_handle"]
opts = {"types": V("u", a.types), "multiple": V("b", False), "persist_mode": V("u", a.persist)}
if token: opts["restore_token"] = V("s", token)
r = invoke("SelectSources", [sh, opts]); out["selectsources_response"] = r["code"]
try: r = invoke("Start", [sh, "", {}]); out["response"] = r["code"]
except GLib.Error as e: print(json.dumps({"response": "dbus-error", "error": e.message, "sent_token": bool(token)})); sys.exit(4)
res = r.get("results", {}) if isinstance(r.get("results"), dict) else {}
out["streams"] = [(n, dict((k, str(v)) for k, v in pr.items())) for n, pr in res.get("streams", [])]
out["restore_token"] = res.get("restore_token"); out["persist_mode"] = res.get("persist_mode")
out["sent_token"] = bool(token)
if a.hold > 0:
    GLib.timeout_add(int(a.hold * 1000), loop.quit); loop.run()
try: bus.call_sync(DEST.replace("Desktop", "Desktop"), sh, "org.freedesktop.portal.Session", "Close", None, None, Gio.DBusCallFlags.NONE, 2000, None)
except Exception: pass
print(json.dumps(out))
