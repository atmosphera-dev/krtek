"""Stands in for systemd-logind, which can't suspend a container: says that the system goes to sleep, and after
some seconds that it is awake. NetworkManager acts on that.

fake-logind.py <seconds of sleep>
"""

import os
import sys

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

MANAGER = "org.freedesktop.login1.Manager"

dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SystemBus()
name = dbus.service.BusName("org.freedesktop.login1", bus)
pipes = []


class Login(dbus.service.Object):
    @dbus.service.method(MANAGER, in_signature="ssss", out_signature="h")
    def Inhibit(self, what, who, why, mode):
        # Whoever closes the other end is ready for sleep.
        end, other_end = os.pipe()
        pipes.append(end)
        return dbus.types.UnixFd(other_end)

    @dbus.service.signal(MANAGER, signature="b")
    def PrepareForSleep(self, start):
        print("sleeps" if start else "is awake", flush=True)


login = Login(bus, "/org/freedesktop/login1")
loop = GLib.MainLoop()
# NetworkManager has to notice first that there is a new one.
asleep = 2000
awake = asleep + int(sys.argv[1]) * 1000
GLib.timeout_add(asleep, lambda: login.PrepareForSleep(True))
GLib.timeout_add(awake, lambda: login.PrepareForSleep(False))
GLib.timeout_add(awake + 5000, loop.quit)
loop.run()
