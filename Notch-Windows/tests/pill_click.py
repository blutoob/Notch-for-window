"""Windows desktop smoke test. Run with the collapsed pill present and workspace closed."""
import ctypes
import time
from ctypes import wintypes

user = ctypes.windll.user32
user.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
user.FindWindowW.restype = wintypes.HWND
user.SetProcessDPIAware()
title = "Notch · Tiện ích"
panel = user.FindWindowW(None, title)
assert panel and user.IsWindowVisible(panel), "The HTML pill must be visible at startup"
assert not user.FindWindowW("Notch.Windows.Preview.1", None), "Duplicate native pill is running"
outer = wintypes.RECT()
user.GetWindowRect(panel, ctypes.byref(outer))
saved = wintypes.POINT()
user.GetCursorPos(ctypes.byref(saved))
user.SetCursorPos((outer.left + outer.right) // 2, outer.top + 9)
user.mouse_event(0x0002, 0, 0, 0, 0)
user.mouse_event(0x0004, 0, 0, 0, 0)
thread = user.GetWindowThreadProcessId(panel, None)
deadline = time.monotonic() + 15
while time.monotonic() < deadline:
    menu = user.FindWindowW("#32768", None)
    if menu and user.GetWindowThreadProcessId(menu, None) == thread:
        raise AssertionError("Left click opened the legacy Win32 popup menu")
    workspace = user.FindWindowW(None, title)
    if workspace and user.IsWindowVisible(workspace):
        outer = wintypes.RECT()
        content = wintypes.POINT()
        user.GetWindowRect(workspace, ctypes.byref(outer))
        user.ClientToScreen(workspace, ctypes.byref(content))
        assert content.y == outer.top, "A title bar separates the notch from the top edge"
        region = ctypes.windll.gdi32.CreateRectRgn(0, 0, 0, 0)
        bounds = wintypes.RECT()
        try:
            if user.GetWindowRgn(workspace, region):
                ctypes.windll.gdi32.GetRgnBox(region, ctypes.byref(bounds))
                if bounds.right - bounds.left >= 400 and bounds.bottom - bounds.top >= 180:
                    print("Left click opened the rendered borderless notch directly.")
                    break
        finally:
            ctypes.windll.gdi32.DeleteObject(region)
    time.sleep(0.05)
else:
    raise AssertionError("Left click did not reveal the rendered notch")

user.SetCursorPos(saved.x, saved.y)
