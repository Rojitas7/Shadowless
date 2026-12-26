#!/usr/bin/env python3
# Mock StatusNotifier host for tests: owns org.kde.StatusNotifierWatcher on the PRIVATE bus, logs the registered item,
# and executes commands read from the 'cmd' fifo (dump | activate | event ID | quit).
import dbus, dbus.service, dbus.mainloop.glib, os, sys, threading, time
from gi.repository import GLib
dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
log = open(sys.argv[1], 'a', buffering=1)
items = []
class Watcher(dbus.service.Object):
    @dbus.service.method('org.kde.StatusNotifierWatcher', in_signature='s')
    def RegisterStatusNotifierItem(self, service):
        items.append(str(service)); print('REGISTER', service, file=log)
    @dbus.service.method('org.freedesktop.DBus.Properties', in_signature='ss', out_signature='v')
    def Get(self, i, p):
        return {'RegisteredStatusNotifierItems': dbus.Array(items, signature='s'), 'IsStatusNotifierHostRegistered': True, 'ProtocolVersion': 0}[p]
name = dbus.service.BusName('org.kde.StatusNotifierWatcher', bus) if len(sys.argv) < 3 or sys.argv[2] != 'late' else None
def claim():
    global name, w
    name = dbus.service.BusName('org.kde.StatusNotifierWatcher', bus); print('WATCHER UP', file=log); return False
w = Watcher(bus, '/StatusNotifierWatcher')
if len(sys.argv) >= 3 and sys.argv[2] == 'late':
    GLib.timeout_add(int(sys.argv[3]) * 1000, claim)
def item():
    svc = items[-1]; return bus.get_object(svc, '/StatusNotifierItem'), bus.get_object(svc, '/MenuBar')
def handle(cmd):
    try:
        cmd = cmd.split()
        if cmd[0] == 'dump':
            o, m = item()
            props = dbus.Interface(o, 'org.freedesktop.DBus.Properties').GetAll('org.kde.StatusNotifierItem')
            print('PROPS', {k: (v if k != 'IconPixmap' else '%d sizes' % len(v)) for k, v in props.items()}, file=log)
            lay = dbus.Interface(m, 'com.canonical.dbusmenu').GetLayout(0, -1, [])
            print('MENU', [(int(c[0]), str(c[1].get('label', c[1].get('type', '')))) for c in lay[1][2]], file=log)
        elif cmd[0] == 'activate':
            o, m = item(); dbus.Interface(o, 'org.kde.StatusNotifierItem').Activate(0, 0); print('ACTIVATED', file=log)
        elif cmd[0] == 'event':
            o, m = item(); dbus.Interface(m, 'com.canonical.dbusmenu').Event(int(cmd[1]), 'clicked', dbus.String('', variant_level=1), 0); print('EVENT', cmd[1], file=log)
        elif cmd[0] == 'quit':
            loop.quit()
    except Exception as e:
        print('ERR', cmd, e, file=log)
    return False
def reader():
    while True:
        with open(os.path.join(os.path.dirname(os.path.abspath(sys.argv[1])), 'cmd')) as f:
            for line in f: GLib.idle_add(handle, line.strip())
threading.Thread(target=reader, daemon=True).start()
print('READY', file=log)
loop = GLib.MainLoop(); loop.run()
