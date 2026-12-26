"""Private CI session bus only. Verify per-game lifetime, including overlapping games."""
import dbus, dbus.service, dbus.mainloop.glib
from gi.repository import GLib
import os, subprocess, threading

dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus=dbus.SessionBus()
loop=GLib.MainLoop()
events=[]
class Screen(dbus.service.Object):
    @dbus.service.method("org.freedesktop.ScreenSaver",in_signature="ss",out_signature="u")
    def Inhibit(self, app, reason):
        events.append("screen")
        return len(events)
    @dbus.service.method("org.freedesktop.ScreenSaver",in_signature="u",out_signature="")
    def UnInhibit(self, cookie):
        events.append(int(cookie))
class Power(dbus.service.Object):
    @dbus.service.method("org.freedesktop.PowerManagement.Inhibit",in_signature="ss",out_signature="u")
    def Inhibit(self, app, reason):
        events.append("power")
        return len(events)
    @dbus.service.method("org.freedesktop.PowerManagement.Inhibit",in_signature="u",out_signature="")
    def UnInhibit(self, cookie):
        events.append(int(cookie))
screen=Screen(dbus.service.BusName("org.freedesktop.ScreenSaver",bus),"/org/freedesktop/ScreenSaver")
power=Power(dbus.service.BusName("org.freedesktop.PowerManagement.Inhibit",bus),"/org/freedesktop/PowerManagement/Inhibit")
worker=threading.Thread(target=loop.run)
worker.start()
try:
    subprocess.run(["cargo","test","--release","--locked","inhibitor_lifetime","--","--ignored"],check=True,env={**os.environ,"AETHER_TEST_BUS":"1"})
finally:
    loop.quit()
    worker.join()
assert events==["screen","power","screen","power",1,2,3,4], events
print("Both inhibition cookies released per game")
