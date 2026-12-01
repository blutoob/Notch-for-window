"""Run with the Windows pill present and its panel closed. Exercises real mouse hit testing."""
import ctypes
import time
from ctypes import wintypes

user = ctypes.windll.user32
user.SetProcessDPIAware()
user.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
user.FindWindowW.restype = wintypes.HWND
pill = user.FindWindowW(None, "Notch · Tiện ích")
assert pill, "Start Notch-Preview.exe before testing"
saved = wintypes.POINT()
user.GetCursorPos(ctypes.byref(saved))
rect = wintypes.RECT()
user.GetWindowRect(pill, ctypes.byref(rect))
center = (rect.left + rect.right) // 2
foreground = user.GetForegroundWindow()


def expanded():
    panel = user.FindWindowW(None, "Notch · Tiện ích")
    if not panel or not user.IsWindowVisible(panel):
        return False
    region = ctypes.windll.gdi32.CreateRectRgn(0, 0, 0, 0)
    try:
        bounds = wintypes.RECT()
        user.GetWindowRgn(panel, region)
        ctypes.windll.gdi32.GetRgnBox(region, ctypes.byref(bounds))
        return bounds.bottom - bounds.top > 180
    finally:
        ctypes.windll.gdi32.DeleteObject(region)


def wait_until(condition, timeout):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if condition():
            return True
        time.sleep(0.04)
    return False


try:
    user.SetCursorPos(center, rect.top + 480)
    assert not expanded(), "Close the panel before testing"
    user.SetCursorPos(center, rect.top + 9)
    time.sleep(0.09)
    user.SetCursorPos(center, rect.top + 480)
    time.sleep(0.35)
    assert not expanded(), "A passing pointer must not open the panel"
    for attempt in range(2):
        user.SetCursorPos(center, rect.top + 9)
        assert wait_until(expanded, 12), f"Hover failed to open (pass {attempt + 1})"
        assert user.GetForegroundWindow() == foreground, "Hover stole keyboard focus"
        user.SetCursorPos(center, rect.top + 480)
        assert wait_until(lambda: not expanded(), 4), "Leaving failed to collapse"
        time.sleep(0.55)
    print("Brief pass, cold hover, warm hover, leave and foreground focus passed.")
finally:
    user.SetCursorPos(saved.x, saved.y)
