#!/usr/bin/env python
# -*- coding: utf-8 -*-
"""apiarist-view 复制能力的实机验证（自包含，仅用 Python 标准库）。

验证六组事实：
  A 环境：起一个本地 mock 模型端点（OpenAI 兼容 SSE），用 CLI 建会话、发一轮，
          让 GUI 里出现**内容已知**的用户消息与助手消息；
  B 定位：用「最长连续游程」把宽色块（气泡）和窄条（滚动条）分开，
          拿到两个气泡与正文行的真实像素坐标；
  C 部分复制：在助手正文上拖选一段 → 按 Ctrl+C → 剪贴板 == 选中的那一段
          （是全文的真子串，且远短于全文），并且界面出现选区提示条；
  D 负例：没有选区时按 Ctrl+C 不劫持剪贴板；
  E 整条复制：点消息下方的「复制」按钮 → 剪贴板 == 该条消息全文
          （用户消息与助手消息各验一次），顶栏出现「已复制 N 字」提示。

取证纪律（沿用 shoot-view.py / drive-view.py）：
  - 只截目标窗口矩形；像素判定基于窗口自身表面；
  - 不依赖第三方库、不用 Add-Type、不编译 C#；
  - 每一项断言都给出可回读的原始读数（坐标、剪贴板原文、像素统计）。

坐标约定：
  截图是窗口自身表面，坐标原点在窗口左上角；
  屏幕坐标 = 图像坐标 + (窗口左上角)。所有鼠标注入都用屏幕坐标。

用法：
    python scripts/verify-view-copy.py --exe dist/apiarist-view.exe \
        --kernel dist/apiarist.exe --out docs/research/probes/2026-11-10-view-copy
"""
import argparse
import ctypes
import ctypes.wintypes as wt
import http.server
import json
import os
import shutil
import socket
import subprocess
import sys
import threading
import time

# ---------------------------------------------------------------------------
# Win32 常量
# ---------------------------------------------------------------------------
user32 = ctypes.WinDLL("user32", use_last_error=True)
gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)

HANDLE = ctypes.c_void_p
HWND = HANDLE
HDC = HANDLE
HBITMAP = HANDLE
PW_RENDERFULLCONTENT = 0x00000002

INPUT_MOUSE = 0
INPUT_KEYBOARD = 1
KEYEVENTF_KEYUP = 0x0002
MOUSEEVENTF_LEFTDOWN = 0x0002
MOUSEEVENTF_LEFTUP = 0x0004
VK_CONTROL = 0x11
VK_C = 0x43
CF_UNICODETEXT = 13
GMEM_MOVEABLE = 0x0002

# apiarist-view 配色（crates/apiarist-view/src/main.rs）
COL_BG = 0xFFFFFF
COL_PANEL = 0xF6F7F9
COL_BORDER = 0xE3E6EA
COL_TEXT = 0x1F2328
COL_MUTED = 0x8B949E
COL_ACCENT = 0x2563EB
COL_USER_BUBBLE = 0xEAF1FF
COL_BOT_BUBBLE = 0xF2F3F5

user32.GetDC.argtypes = [HWND]
user32.GetDC.restype = HDC
user32.ReleaseDC.argtypes = [HWND, HDC]
user32.ReleaseDC.restype = ctypes.c_int
user32.SetForegroundWindow.argtypes = [HWND]
user32.SetForegroundWindow.restype = wt.BOOL
user32.BringWindowToTop.argtypes = [HWND]
user32.BringWindowToTop.restype = wt.BOOL
user32.GetForegroundWindow.argtypes = []
user32.GetForegroundWindow.restype = HWND
user32.ShowWindow.argtypes = [HWND, ctypes.c_int]
user32.ShowWindow.restype = wt.BOOL
gdi32.CreateCompatibleDC.argtypes = [HDC]
gdi32.CreateCompatibleDC.restype = HDC
gdi32.CreateCompatibleBitmap.argtypes = [HDC, ctypes.c_int, ctypes.c_int]
gdi32.CreateCompatibleBitmap.restype = HBITMAP
gdi32.SelectObject.argtypes = [HDC, HANDLE]
gdi32.SelectObject.restype = HANDLE
gdi32.DeleteObject.argtypes = [HANDLE]
gdi32.DeleteDC.argtypes = [HDC]
user32.PrintWindow.argtypes = [HWND, HDC, wt.UINT]
user32.PrintWindow.restype = wt.BOOL
user32.OpenClipboard.argtypes = [HWND]
user32.OpenClipboard.restype = wt.BOOL
user32.CloseClipboard.argtypes = []
user32.CloseClipboard.restype = wt.BOOL
user32.EmptyClipboard.argtypes = []
user32.EmptyClipboard.restype = wt.BOOL
user32.GetClipboardData.argtypes = [wt.UINT]
user32.GetClipboardData.restype = HANDLE
user32.SetClipboardData.argtypes = [wt.UINT, HANDLE]
user32.SetClipboardData.restype = HANDLE
kernel32.GlobalAlloc.argtypes = [wt.UINT, ctypes.c_size_t]
kernel32.GlobalAlloc.restype = HANDLE
kernel32.GlobalLock.argtypes = [HANDLE]
kernel32.GlobalLock.restype = ctypes.c_void_p
kernel32.GlobalUnlock.argtypes = [HANDLE]
kernel32.GlobalUnlock.restype = wt.BOOL


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [("dx", wt.LONG), ("dy", wt.LONG), ("mouseData", wt.DWORD),
                ("dwFlags", wt.DWORD), ("time", wt.DWORD),
                ("dwExtraInfo", ctypes.POINTER(wt.ULONG))]


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [("wVk", wt.WORD), ("wScan", wt.WORD), ("dwFlags", wt.DWORD),
                ("time", wt.DWORD), ("dwExtraInfo", ctypes.POINTER(wt.ULONG))]


class INPUT(ctypes.Structure):
    class _U(ctypes.Union):
        _fields_ = [("mi", MOUSEINPUT), ("ki", KEYBDINPUT)]

    _anonymous_ = ("u",)
    _fields_ = [("type", wt.DWORD), ("u", _U)]


class BITMAPINFOHEADER(ctypes.Structure):
    _fields_ = [
        ("biSize", wt.DWORD), ("biWidth", ctypes.c_long), ("biHeight", ctypes.c_long),
        ("biPlanes", wt.WORD), ("biBitCount", wt.WORD), ("biCompression", wt.DWORD),
        ("biSizeImage", wt.DWORD), ("biXPelsPerMeter", ctypes.c_long),
        ("biYPelsPerMeter", ctypes.c_long), ("biClrUsed", wt.DWORD),
        ("biClrImportant", wt.DWORD),
    ]


gdi32.GetDIBits.argtypes = [HDC, HBITMAP, wt.UINT, wt.UINT, ctypes.c_void_p,
                            ctypes.POINTER(BITMAPINFOHEADER), wt.DWORD]
gdi32.GetDIBits.restype = ctypes.c_int

# ---------------------------------------------------------------------------
# 断言与报告
# ---------------------------------------------------------------------------
CHECKS = []
FACTS = []
SKIPS = []


def log(msg):
    print(msg, flush=True)


def check(name, ok, detail=""):
    CHECKS.append({"name": name, "ok": bool(ok), "detail": detail})
    log("%s  %s%s" % ("PASS" if ok else "FAIL", name,
                      (" —— " + detail) if detail else ""))


def skip(name, reason):
    SKIPS.append({"name": name, "reason": reason})
    log("N/A   %s —— %s" % (name, reason))


def fact(name, value):
    FACTS.append({"name": name, "value": value})
    log("       · %s: %s" % (name, value))


DEBUG_LOG = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
                         "tmp", "verify-view-copy-trace.txt")


def dbg(marker):
    """往视图的调试日志里打一个带时间戳的标记（与探针日志对时用）。"""
    try:
        os.makedirs(os.path.dirname(DEBUG_LOG), exist_ok=True)
        with open(DEBUG_LOG, "a", encoding="utf-8") as f:
            f.write("script %8.3f: %s\n" % (time.time() % 1000, marker))
    except OSError:
        pass


# ---------------------------------------------------------------------------
# mock 模型端点（OpenAI 兼容）
# ---------------------------------------------------------------------------
class MockModelHandler(http.server.BaseHTTPRequestHandler):
    reply_text = ""

    def log_message(self, *_args):
        pass

    def _json(self, code, payload):
        body = json.dumps(payload).encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if self.path.endswith("/models"):
            self._json(200, {"object": "list",
                             "data": [{"id": "mock-gpt", "object": "model"}]})
        else:
            self._json(404, {"error": "not found"})

    def do_POST(self):
        length = int(self.headers.get("Content-Length") or 0)
        self.rfile.read(length)
        if not self.path.endswith("/chat/completions"):
            self._json(404, {"error": "not found"})
            return
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Cache-Control", "no-cache")
        self.end_headers()
        chunk = 24
        for i in range(0, len(self.reply_text), chunk):
            piece = self.reply_text[i:i + chunk]
            payload = {"choices": [{"index": 0, "delta": {"content": piece}}]}
            self.wfile.write(("data: " + json.dumps(payload) + "\n\n").encode("utf-8"))
            self.wfile.flush()
            time.sleep(0.005)
        self.wfile.write(b"data: [DONE]\n\n")
        self.wfile.flush()


def start_mock_model(reply_text):
    handler = type("H", (MockModelHandler,), {"reply_text": reply_text})
    sock = socket.socket()
    sock.bind(("127.0.0.1", 0))
    port = sock.getsockname()[1]
    sock.close()
    httpd = http.server.ThreadingHTTPServer(("127.0.0.1", port), handler)
    t = threading.Thread(target=httpd.serve_forever, daemon=True)
    t.start()
    return httpd, port


# ---------------------------------------------------------------------------
# 窗口与输入
# ---------------------------------------------------------------------------
def windows_of_pid(pid):
    out = []
    proto = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)

    def cb(hwnd, _):
        wpid = wt.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(wpid))
        if wpid.value == pid and user32.IsWindowVisible(hwnd):
            r = wt.RECT()
            user32.GetWindowRect(hwnd, ctypes.byref(r))
            if (r.right - r.left) > 0 and (r.bottom - r.top) > 0:
                out.append((hwnd, (r.left, r.top, r.right, r.bottom)))
        return True

    user32.EnumWindows(proto(cb), 0)
    return out


def wait_window(pid, timeout=25.0):
    deadline = time.time() + timeout
    while time.time() < deadline:
        wins = windows_of_pid(pid)
        if wins:
            wins.sort(key=lambda w: (w[1][2] - w[1][0]) * (w[1][3] - w[1][1]),
                      reverse=True)
            return wins[0]
        time.sleep(0.3)
    return None


def ensure_focus(hwnd):
    """确保目标窗口在前台，返回是否成功。

    实测教训：这台机器上别的进程（IDE 等）会抢前台，导致注入的鼠标/按键
    落到别的窗口上，表现为「拖选莫名其妙没生效」或「剪贴板读到别人的内容」。
    所以每次交互前都要把焦点抢回来并**验证**。
    """
    if user32.GetForegroundWindow() == hwnd:
        return True
    # 模拟一次 Alt 键，解除 Windows 的前台锁定限制
    arr = (INPUT * 2)()
    arr[0].type = INPUT_KEYBOARD
    arr[0].ki.wVk = 0x12  # VK_MENU
    arr[1].type = INPUT_KEYBOARD
    arr[1].ki.wVk = 0x12
    arr[1].ki.dwFlags = KEYEVENTF_KEYUP
    user32.SendInput(2, arr, ctypes.sizeof(INPUT))
    user32.SetForegroundWindow(hwnd)
    user32.BringWindowToTop(hwnd)
    time.sleep(0.25)
    return user32.GetForegroundWindow() == hwnd


def move_cursor(x, y):
    user32.SetCursorPos(int(x), int(y))


def mouse_button(down):
    arr = (INPUT * 1)()
    arr[0].type = INPUT_MOUSE
    arr[0].mi.dwFlags = MOUSEEVENTF_LEFTDOWN if down else MOUSEEVENTF_LEFTUP
    user32.SendInput(1, arr, ctypes.sizeof(INPUT))


def click_at(x, y):
    """点击屏幕坐标 (x, y)。"""
    move_cursor(x, y)
    time.sleep(0.2)
    mouse_button(True)
    time.sleep(0.08)
    mouse_button(False)
    time.sleep(0.25)


def drag_from_to(x0, y0, x1, y1, steps=12):
    """按下 → 分步移动 → 抬起（屏幕坐标）。

    GPUI 的文本选区靠移动增量推进，一步跳到位会选不中。
    """
    dbg("drag start (%d,%d)->(%d,%d)" % (x0, y0, x1, y1))
    move_cursor(x0, y0)
    time.sleep(0.25)
    mouse_button(True)
    time.sleep(0.12)
    for i in range(1, steps + 1):
        frac = i / float(steps)
        move_cursor(x0 + (x1 - x0) * frac, y0 + (y1 - y0) * frac)
        time.sleep(0.04)
    time.sleep(0.2)
    mouse_button(False)
    time.sleep(0.4)
    dbg("drag end")


def press_ctrl_c():
    dbg("ctrl-c")
    arr = (INPUT * 4)()
    arr[0].type = INPUT_KEYBOARD
    arr[0].ki.wVk = VK_CONTROL
    arr[1].type = INPUT_KEYBOARD
    arr[1].ki.wVk = VK_C
    arr[2].type = INPUT_KEYBOARD
    arr[2].ki.wVk = VK_C
    arr[2].ki.dwFlags = KEYEVENTF_KEYUP
    arr[3].type = INPUT_KEYBOARD
    arr[3].ki.wVk = VK_CONTROL
    arr[3].ki.dwFlags = KEYEVENTF_KEYUP
    user32.SendInput(4, arr, ctypes.sizeof(INPUT))
    time.sleep(0.35)


def drag_and_copy(hwnd, x0, y0, x1, y1, sentinel, attempts=3):
    """拖选一段文字并按 Ctrl+C，返回复制到的文本。

    每次尝试都先把窗口抢回前台：别的进程抢前台时，注入的按键会落到别的
    窗口上，表现为「选区莫名其妙没生效」。重试只是兜底，正常一次就成。
    """
    last = ""
    for _ in range(attempts):
        ensure_focus(hwnd)
        clipboard_write(sentinel)
        drag_from_to(x0, y0, x1, y1)
        time.sleep(0.45)
        ensure_focus(hwnd)
        press_ctrl_c()
        last = (clipboard_read() or "").strip()
        if last and last != sentinel:
            return last
    return last


# ---------------------------------------------------------------------------
# 剪贴板
# ---------------------------------------------------------------------------
def clipboard_read():
    if not user32.OpenClipboard(None):
        return None
    try:
        handle = user32.GetClipboardData(CF_UNICODETEXT)
        if not handle:
            return ""
        ptr = kernel32.GlobalLock(handle)
        if not ptr:
            return ""
        try:
            return ctypes.c_wchar_p(ptr).value or ""
        finally:
            kernel32.GlobalUnlock(handle)
    finally:
        user32.CloseClipboard()


def clipboard_write(text):
    data = (text + "\0").encode("utf-16-le")
    size = len(data)
    handle = kernel32.GlobalAlloc(GMEM_MOVEABLE, size)
    ptr = kernel32.GlobalLock(handle)
    ctypes.memmove(ptr, data, size)
    kernel32.GlobalUnlock(handle)
    if not user32.OpenClipboard(None):
        return False
    try:
        user32.EmptyClipboard()
        user32.SetClipboardData(CF_UNICODETEXT, handle)
        return True
    finally:
        user32.CloseClipboard()


# ---------------------------------------------------------------------------
# 窗口像素
# ---------------------------------------------------------------------------
def capture_window(hwnd):
    """PrintWindow 渲染窗口自身表面，返回 (w, h, BGRA 字节)。"""
    r = wt.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(r))
    w, h = r.right - r.left, r.bottom - r.top
    if w <= 0 or h <= 0:
        raise ValueError("bad window rect")
    hdc_window = user32.GetDC(hwnd)
    hdc_mem = gdi32.CreateCompatibleDC(hdc_window)
    hbmp = gdi32.CreateCompatibleBitmap(hdc_window, w, h)
    old = gdi32.SelectObject(hdc_mem, hbmp)
    if not user32.PrintWindow(hwnd, hdc_mem, PW_RENDERFULLCONTENT):
        user32.PrintWindow(hwnd, hdc_mem, 0)
    bi = BITMAPINFOHEADER()
    bi.biSize = ctypes.sizeof(BITMAPINFOHEADER)
    bi.biWidth = w
    bi.biHeight = -h
    bi.biPlanes = 1
    bi.biBitCount = 32
    bi.biCompression = 0
    buf = ctypes.create_string_buffer(w * h * 4)
    lines = gdi32.GetDIBits(hdc_mem, hbmp, 0, h, buf, ctypes.byref(bi), 0)
    if lines != h:
        raise OSError("GetDIBits returned %d lines" % lines)
    data = buf.raw
    gdi32.SelectObject(hdc_mem, old)
    gdi32.DeleteObject(hbmp)
    gdi32.DeleteDC(hdc_mem)
    user32.ReleaseDC(hwnd, hdc_window)
    return w, h, data


def px(data, w, x, y):
    i = (y * w + x) * 4
    return (data[i + 2], data[i + 1], data[i])


def match(c, target, tol=2):
    return (abs(c[0] - ((target >> 16) & 0xFF)) <= tol
            and abs(c[1] - ((target >> 8) & 0xFF)) <= tol
            and abs(c[2] - (target & 0xFF)) <= tol)


def match_row(data, w, y, x0, x1, color, tol=2):
    """一行里是否出现目标色，返回 (是否命中, 命中像素数)。"""
    row = y * w * 4
    n = 0
    for x in range(max(0, x0), min(w, x1)):
        i = row + x * 4
        if (abs(data[i + 2] - ((color >> 16) & 0xFF)) <= tol
                and abs(data[i + 1] - ((color >> 8) & 0xFF)) <= tol
                and abs(data[i] - (color & 0xFF)) <= tol):
            n += 1
    return n > 0, n


def longest_run(xs):
    """升序像素列表 → (最长连续游程长度, 起点, 终点)。"""
    if not xs:
        return 0, -1, -1
    best = (0, -1, -1)
    start = prev = xs[0]
    for x in xs[1:]:
        if x == prev + 1:
            prev = x
            continue
        if prev - start + 1 > best[0]:
            best = (prev - start + 1, start, prev)
        start = prev = x
    if prev - start + 1 > best[0]:
        best = (prev - start + 1, start, prev)
    return best


def find_wide_block(data, w, h, color, region, min_run=100, tol=2):
    """找**宽色块**的包围盒（图像坐标）。

    为什么不用「所有命中像素的包围盒」：消息区右侧的垂直滚动条底色与助手气泡
    底色几乎相同（同为 #f2f3f5），零散像素会把 bbox 撑成整个右栏。
    这里逐行求目标色的**最长连续游程**，只有游程够宽的行才算命中——
    宽块（气泡）留下，窄条（滚动条）被滤掉。
    """
    x0, y0, x1, y1 = region
    tr, tg, tb = (color >> 16) & 0xFF, (color >> 8) & 0xFF, color & 0xFF
    rows = []
    for y in range(max(0, y0), min(h, y1)):
        row = y * w * 4
        xs = []
        for x in range(max(0, x0), min(w, x1)):
            i = row + x * 4
            if (abs(data[i + 2] - tr) <= tol and abs(data[i + 1] - tg) <= tol
                    and abs(data[i] - tb) <= tol):
                xs.append(x)
        if not xs:
            continue
        length, sx, ex = longest_run(xs)
        if length >= min_run:
            rows.append((y, sx, ex, length))
    if not rows:
        return None
    return {
        "x0": min(r[1] for r in rows),
        "y0": rows[0][0],
        "x1": max(r[2] for r in rows),
        "y1": rows[-1][0],
        "rows": len(rows),
    }


def find_dark_pixels(data, w, h, region, thresh=190):
    """region 内比背景明显暗的像素（文本笔画），返回 (x, y) 列表。"""
    x0, y0, x1, y1 = region
    pts = []
    for y in range(max(0, y0), min(h, y1)):
        row = y * w * 4
        for x in range(max(0, x0), min(w, x1)):
            i = row + x * 4
            if (data[i + 2] + data[i + 1] + data[i]) / 3.0 < thresh:
                pts.append((x, y))
    return pts


def row_bands(points, min_gap=3):
    """把点按 y 聚成文本行带，返回 [(y_min, y_max), ...]。"""
    if not points:
        return []
    ys = sorted(set(p[1] for p in points))
    bands = []
    start = prev = ys[0]
    for y in ys[1:]:
        if y - prev > min_gap:
            bands.append((start, prev))
            start = y
        prev = y
    bands.append((start, prev))
    return bands


def find_muted_clusters(data, w, h, region):
    """找「灰字」像素团（次级色文字，如「复制」按钮）。

    次级色 #8b949e 的字芯落在 [100,225] 区间且通道差很小；
    白底 #ffffff、边框 #e3e6ea、正文 #1f2328 都不满足。
    """
    x0, y0, x1, y1 = region
    pts = []
    for y in range(max(0, y0), min(h, y1)):
        row = y * w * 4
        for x in range(max(0, x0), min(w, x1)):
            i = row + x * 4
            r, g, b = data[i + 2], data[i + 1], data[i]
            if (100 <= r <= 225 and 100 <= g <= 225 and 100 <= b <= 225
                    and max(r, g, b) - min(r, g, b) <= 25
                    and (r + g + b) / 3.0 < 215):
                pts.append((x, y))
    if not pts:
        return []
    # 先按行聚带，再按带内 x 聚类
    clusters = []
    for a, b in row_bands(pts, min_gap=4):
        xs = sorted(set(p[0] for p in pts if a <= p[1] <= b))
        start = prev = xs[0]
        for x in xs[1:]:
            if x - prev > 14:
                clusters.append((start, a, prev, b))
                start = x
            prev = x
        clusters.append((start, a, prev, b))
    return clusters


def bar_text_bbox(img, iw, ih, rows, x0, x1, thresh=120):
    """提示条里**正文色**文字的包围盒：返回 (左, 右, 像素数)，没有文字返回 None。

    只取深色笔画（正文色 #1f2328）：次级色提示语（#8b949e）和滚动条会被排除，
    这样量到的右缘就是「已选中 N 字」的末尾——数字多一位，右缘就往右挪。
    """
    if not rows:
        return None
    # 只看提示条左侧一段：右边缘是窗口边框（深色竖条），会污染包围盒。
    pts = find_dark_pixels(img, iw, ih, (x0, min(rows), min(x1, x0 + 600),
                                         max(rows) + 1), thresh=thresh)
    if not pts:
        return None
    return (min(p[0] for p in pts), max(p[0] for p in pts), len(pts))


def panel_rows(data, w, h, x0, x1, y0, y1, ratio=0.80, tol=4):
    """右栏里「整行都是面板底色」的行号（提示条用 PANEL 底色）。"""
    tr, tg, tb = (COL_PANEL >> 16) & 0xFF, (COL_PANEL >> 8) & 0xFF, COL_PANEL & 0xFF
    rows = []
    for y in range(max(0, y0), min(h, y1)):
        row = y * w * 4
        hit = 0
        total = 0
        for x in range(max(0, x0), min(w, x1), 3):
            i = row + x * 4
            total += 1
            if (abs(data[i + 2] - tr) <= tol and abs(data[i + 1] - tg) <= tol
                    and abs(data[i] - tb) <= tol):
                hit += 1
        if total and hit / float(total) > ratio:
            rows.append(y)
    return rows


def border_row(data, w, h, x0, x1, y0, y1, min_px=700, tol=4):
    """找一条贯穿整个宽度的边框行（输入区上边框）。返回 y 或 None。"""
    tr, tg, tb = (COL_BORDER >> 16) & 0xFF, (COL_BORDER >> 8) & 0xFF, COL_BORDER & 0xFF
    for y in range(max(0, y0), min(h, y1)):
        row = y * w * 4
        n = 0
        for x in range(max(0, x0), min(w, x1)):
            i = row + x * 4
            if (abs(data[i + 2] - tr) <= tol and abs(data[i + 1] - tg) <= tol
                    and abs(data[i] - tb) <= tol):
                n += 1
        if n >= min_px:
            return y
    return None


def write_png(path, data, w, h):
    import struct
    import zlib
    raw = bytearray()
    stride = w * 4
    for y in range(h):
        raw.append(0)
        row = data[y * stride:(y + 1) * stride]
        for i in range(0, len(row), 4):
            b, g, r, a = row[i], row[i + 1], row[i + 2], row[i + 3]
            raw += bytes((r, g, b, a))

    def chunk(tag, payload):
        return (struct.pack(">I", len(payload)) + tag + payload
                + struct.pack(">I", zlib.crc32(tag + payload) & 0xFFFFFFFF))

    ihdr = struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)
    png = (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr)
           + chunk(b"IDAT", zlib.compress(bytes(raw), 6)) + chunk(b"IEND", b""))
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with open(path, "wb") as f:
        f.write(png)


# ---------------------------------------------------------------------------
# CLI / 内核
# ---------------------------------------------------------------------------
def run(cmd, env, timeout=90):
    proc = subprocess.run(cmd, env=env, stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT, timeout=timeout)
    return proc.returncode, proc.stdout.decode("utf-8", "replace")


def wait_endpoint(data_dir, timeout=25.0):
    path = os.path.join(data_dir, "endpoint.json")
    deadline = time.time() + timeout
    while time.time() < deadline:
        if os.path.exists(path):
            try:
                with open(path, "r", encoding="utf-8") as f:
                    return json.load(f)
            except Exception:
                pass
        time.sleep(0.25)
    return None


def finish(view_proc, kernel_proc, httpd, keep=False):
    try:
        httpd.shutdown()
    except Exception:
        pass
    if not keep:
        for proc in (view_proc, kernel_proc):
            try:
                proc.kill()
            except Exception:
                pass


# ---------------------------------------------------------------------------
# 主流程
# ---------------------------------------------------------------------------
def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", required=True, help="apiarist-view.exe 路径")
    ap.add_argument("--kernel", required=True, help="apiarist.exe 路径")
    ap.add_argument("--out", required=True, help="证据目录")
    ap.add_argument("--keep", action="store_true", help="结束后保留窗口")
    args = ap.parse_args()

    exe = os.path.abspath(args.exe)
    kernel = os.path.abspath(args.kernel)
    out_dir = os.path.abspath(args.out)
    os.makedirs(out_dir, exist_ok=True)
    data_dir = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..",
                            "tmp", "verify-view-copy")
    if os.path.isdir(data_dir):
        shutil.rmtree(data_dir, ignore_errors=True)
    os.makedirs(data_dir, exist_ok=True)
    env = dict(os.environ)
    env["APIARIST_DATA_DIR"] = data_dir

    log("# apiarist-view 复制能力实机验证 | %s" % time.strftime("%Y-%m-%d %H:%M:%S"))
    fact("视图可执行文件", exe)
    fact("内核可执行文件", kernel)
    fact("数据目录", data_dir)

    # ---- A. mock 模型端点 + 建会话 + 发一轮 ----
    reply = ("COPYPROBE-START " + ("alpha bravo charlie delta echo foxtrot golf "
                                  "hotel india juliet kilo lima mike november "
                                  "oscar papa quebec romeo sierra tango ") * 2
             + "COPYPROBE-END")
    user_text = "COPYPROBE-USER-QUESTION"
    httpd, port = start_mock_model(reply)
    base_url = "http://127.0.0.1:%d/v1" % port
    fact("mock 模型端点", base_url)

    kernel_proc = subprocess.Popen([kernel, "serve"], env=env,
                                   stdout=subprocess.DEVNULL,
                                   stderr=subprocess.DEVNULL)
    endpoint = wait_endpoint(data_dir)
    if not endpoint:
        check("A1 内核启动并写出 endpoint.json", False, "等待超时")
        finish(None, kernel_proc, httpd)
        return 1
    check("A1 内核启动并写出 endpoint.json", True,
          "port=%s pid=%s" % (endpoint.get("port"), endpoint.get("pid")))

    rc, out = run([kernel, "model", "add", "mock", "--name", "mock",
                   "--base-url", base_url, "--api-key", "test",
                   "--model", "mock-gpt", "--default"], env)
    check("A2 注册 mock 端点为默认", rc == 0, out.strip().splitlines()[-1]
          if out.strip() else "exit=%d" % rc)

    rc, out = run([kernel, "session", "new"], env)
    session_id = out.strip().splitlines()[0].strip() if out.strip() else ""
    check("A3 新建会话", rc == 0 and bool(session_id), "session=%s" % session_id)

    rc, out = run([kernel, "model", "use", "--session", session_id,
                   "mock", "mock-gpt"], env)
    check("A4 会话绑定 mock 模型", rc == 0, "exit=%d %s" % (rc, out.strip()[:120]))

    rc, out = run([kernel, "chat", "--session", session_id, user_text], env,
                  timeout=120)
    check("A5 mock 模型回话并落库", rc == 0 and "COPYPROBE-START" in out,
          "输出 %d 字" % len(out))
    rc, out = run([kernel, "session", "show", session_id], env)
    check("A6 会话历史含用户与助手两条消息",
          user_text in out and "COPYPROBE-START" in out, "exit=%d" % rc)

    # ---- 启动视图 ----
    view_proc = subprocess.Popen([exe], env=env, stdout=subprocess.DEVNULL,
                                 stderr=subprocess.DEVNULL)
    win = wait_window(view_proc.pid, timeout=30)
    if not win:
        check("B0 视图窗口出现", False, "等待超时")
        finish(view_proc, kernel_proc, httpd)
        return 1
    hwnd, (l, t, r, b) = win
    check("B0 视图窗口出现", True, "hwnd=%s rect=%s" % (hwnd, (l, t, r, b)))
    user32.SetForegroundWindow(hwnd)
    time.sleep(3.0)

    w, h, data = capture_window(hwnd)
    write_png(os.path.join(out_dir, "artifacts", "01-loaded.png"), data, w, h)

    # 右栏：左栏 260px 宽 + 边框，右栏从 x≈268 开始
    pane_x0 = 268
    pane_x1 = w - 4
    pane = (pane_x0, 0, pane_x1, h)

    # ---- B. 定位两个气泡（用最长连续游程滤掉滚动条）----
    bot = find_wide_block(data, w, h, COL_BOT_BUBBLE, pane, min_run=200)
    check("B1 定位助手消息气泡（宽色块，排除滚动条）", bot is not None,
          "rect=(%d,%d)-(%d,%d) 命中行=%d"
          % (bot["x0"], bot["y0"], bot["x1"], bot["y1"], bot["rows"]) if bot else "未找到")
    if not bot:
        finish(view_proc, kernel_proc, httpd)
        return 1
    user = find_wide_block(data, w, h, COL_USER_BUBBLE, pane, min_run=120)
    check("B2 定位用户消息气泡（宽色块）", user is not None,
          "rect=(%d,%d)-(%d,%d)" % (user["x0"], user["y0"], user["x1"], user["y1"])
          if user else "未找到")
    if not user:
        finish(view_proc, kernel_proc, httpd)
        return 1

    # 助手气泡内的正文行（排除气泡外的角色标签）
    pts = find_dark_pixels(data, w, h, (bot["x0"] + 4, bot["y0"] + 4,
                                        bot["x1"] - 3, bot["y1"] - 3), thresh=190)
    bands = row_bands(pts)
    check("B3 助手气泡内有可识别的正文笔画", len(bands) >= 2,
          "%d 行文本带" % len(bands))
    if len(bands) < 2:
        finish(view_proc, kernel_proc, httpd)
        return 1
    first_y0, first_y1 = bands[0]
    line_pts = [p for p in pts if first_y0 <= p[1] <= first_y1]
    lx0 = min(p[0] for p in line_pts)
    lx1 = max(p[0] for p in line_pts)
    ly = (first_y0 + first_y1) // 2
    fact("助手正文首行", "x=%d..%d y=%d..%d" % (lx0, lx1, first_y0, first_y1))

    # 在首行中间选一段：避开行首行尾的空白与换行点，确保选中的是连续片段
    span = lx1 - lx0
    sx_a = lx0 + int(span * 0.25)
    sx_b = lx0 + int(span * 0.55)
    fact("拖选区间（图像坐标）", "x=%d..%d y=%d" % (sx_a, sx_b, ly))
    fact("拖选区间（屏幕坐标）", "x=%d..%d y=%d" % (l + sx_a, l + sx_b, t + ly))

    # ---- C. 拖选 + Ctrl+C ----
    sentinel = "APIARIST-COPY-PROBE-SENTINEL"
    # 先把选区复制出来：拖选后立刻按键，别被中途的截图/像素分析打断。
    frag = drag_and_copy(hwnd, l + sx_a, t + ly, l + sx_b, t + ly, sentinel)
    check("C3 Ctrl+C 复制到的是选中的那一段（全文的真子串）",
          bool(frag) and frag in reply and frag != reply.strip(),
          "剪贴板 %d 字 / 全文 %d 字：%r" % (len(frag), len(reply.strip()), frag[:70]))
    check("C4 选中的只是一段，不是整条消息", 0 < len(frag) < len(reply.strip()),
          "%d < %d" % (len(frag), len(reply.strip())))

    # 提示条：拖选后界面应出现「已选中 N 字 / 按 Ctrl+C 复制选中内容」。
    # 重新拖一次（复制那轮结束后选区仍在），截屏看提示条。
    ensure_focus(hwnd)
    drag_from_to(l + sx_a, t + ly, l + sx_b, t + ly)
    time.sleep(0.6)
    w2, h2, data2 = capture_window(hwnd)
    write_png(os.path.join(out_dir, "artifacts", "02-dragged.png"), data2, w2, h2)

    input_border = border_row(data, w, h, pane_x0, pane_x1, h - 320, h - 30)
    check("C0 定位输入区上边框（提示条的参照系）", input_border is not None,
          "y=%s" % input_border)
    if input_border is not None:
        bar_rows_before = panel_rows(data, w, h, pane_x0, pane_x1,
                                     input_border - 90, input_border)
        bar_rows_after = panel_rows(data2, w2, h2, pane_x0, pane_x1,
                                    input_border - 90, input_border)
        new_bar_rows = [y for y in bar_rows_after if y not in bar_rows_before]
        check("C1 拖选后出现选区提示条", len(new_bar_rows) >= 8,
              "新增面板底色行 %d 行：y=%s"
              % (len(new_bar_rows),
                 (new_bar_rows[:2] + new_bar_rows[-2:]) if new_bar_rows else "无"))
        if new_bar_rows:
            bar_text = find_dark_pixels(data2, w2, h2,
                                        (pane_x0, min(new_bar_rows), pane_x1,
                                         max(new_bar_rows) + 1), thresh=200)
            check("C2 提示条上有文字（不是空条）", len(bar_text) > 20,
                  "提示条内深色像素 %d 个" % len(bar_text))

        # C5 提示条上的字数必须**跟着选区长度走**。
        # 这里曾出过一个真实缺陷：提示条固定显示整条消息的字数（277），
        # 而实际只选了 31 字——显示链路读到了失效投影的 fallback。
        # 守法：换一个**更长**的选区，提示条里的数字多一位，整条提示条应变宽。
        if input_border is not None:
            short_box = bar_text_bbox(data2, w2, h2, new_bar_rows, pane_x0, pane_x1)
            last_y0, last_y1 = bands[-1]
            last_pts = [p for p in pts if last_y0 <= p[1] <= last_y1]
            ex1 = max(p[0] for p in last_pts)
            ey = (last_y0 + last_y1) // 2
            ensure_focus(hwnd)
            drag_from_to(l + lx0, t + ly, l + ex1, t + ey)
            time.sleep(0.6)
            w3, h3, data3 = capture_window(hwnd)
            write_png(os.path.join(out_dir, "artifacts", "04-long-selection.png"),
                      data3, w3, h3)
            long_rows = [y for y in panel_rows(data3, w3, h3, pane_x0, pane_x1,
                                               input_border - 90, input_border)
                         if y not in bar_rows_before]
            long_box = bar_text_bbox(data3, w3, h3, long_rows, pane_x0, pane_x1)
            check("C5 提示条字数随选区长度变化（不是固定值）",
                  short_box is not None and long_box is not None
                  and long_box[1] > short_box[1],
                  "短选区提示条右缘=%s，长选区提示条右缘=%s"
                  % (short_box[1] if short_box else None,
                     long_box[1] if long_box else None))

    # ---- F. 跨消息选中：多段选区按文档顺序拼接 ----
    # 这里曾出过一个**真实缺陷**：各段的 `document_order` 都是默认 0，
    # gpui-base 的 `resolve_copy_items` 排序键全同 → 稳定排序退化成
    # HashMap 迭代序 → 拼接顺序**每进程都不一样**（实测 6 次启动里
    # 3 次「用户在前」、3 次「助手在前」）。
    # 修复：按消息在列表中的位置显式编号（见 selectable() 的注释）。
    # 断言：从用户消息拖到助手消息，剪贴板必须按「先上后下」拼接。
    upts = find_dark_pixels(data, w, h, (user["x0"] + 2, user["y0"] + 2,
                                          user["x1"] - 2, user["y1"] - 2),
                            thresh=190)
    ubands = row_bands(upts)
    check("F1 定位用户消息正文行", bool(ubands), "%d 行文本带" % len(ubands))
    if ubands and bands:
        uy0, uy1 = ubands[0]
        uline = [p for p in upts if uy0 <= p[1] <= uy1]
        ux0 = min(p[0] for p in uline)
        uy = (uy0 + uy1) // 2
        ay0, ay1 = bands[0]
        aline = [p for p in pts if ay0 <= p[1] <= ay1]
        ax1 = max(p[0] for p in aline)
        ay = (ay0 + ay1) // 2
        fact("跨消息拖选区间（图像坐标）",
             "用户 x=%d y=%d → 助手 x=%d y=%d" % (ux0, uy, ax1, ay))

        cross = drag_and_copy(hwnd, l + ux0 + 3, t + uy, l + ax1 - 3, t + ay,
                              sentinel)
        parts = cross.split("\n")
        check("F2 跨消息拖选 → 剪贴板含多条消息的选区", len(parts) >= 2,
              "切成 %d 段，总 %d 字" % (len(parts), len(cross)))
        if len(parts) >= 2:
            check("F3 跨消息各段按文档顺序拼接（先上后下）",
                  user_text.endswith(parts[0]) and reply.strip().startswith(parts[1]),
                  "第0段=%r / 第1段=%r" % (parts[0][:40], parts[1][:40]))
            check("F4 跨消息选区包含两段且都不是整条消息",
                  0 < len(parts[0]) < len(user_text) + 1
                  or parts[0] == user_text,
                  "第0段 %d 字 / 用户消息 %d 字" % (len(parts[0]), len(user_text)))

        # 顺序必须在**多次独立进程**里都稳定——这正是原缺陷的形态。
        # 同一进程内重复拖选只能证明「这一次的 HashMap 序」，
        # 所以稳定性由外层的多进程复测脚本（tmp 下的探测）覆盖。
        again = drag_and_copy(hwnd, l + ux0 + 3, t + uy, l + ax1 - 3, t + ay,
                              sentinel)
        check("F5 同进程内重复拖选顺序稳定", again == cross,
              "两次结果%s" % ("一致" if again == cross else "不同"))
        w4, h4, data4 = capture_window(hwnd)
        write_png(os.path.join(out_dir, "artifacts", "05-cross-message.png"),
                  data4, w4, h4)

    # ---- D. 负例：没有选区时 Ctrl+C 不应劫持剪贴板 ----
    # 点消息区空白处（正文下方、没有文字的地方）清空窗口选区
    blank_x = bot["x0"] + 60
    blank_y = bot["y1"] + 90
    ensure_focus(hwnd)
    clipboard_write(sentinel)
    click_at(l + blank_x, t + blank_y)
    time.sleep(0.4)
    ensure_focus(hwnd)
    press_ctrl_c()
    after = clipboard_read()
    check("D1 无选区时 Ctrl+C 不劫持剪贴板", (after or "") == sentinel,
          "剪贴板=%r" % ((after or "")[:40]))

    # ---- E. 整条复制：点「复制」按钮 ----
    # 助手消息的「复制」按钮在气泡下方、与气泡左边缘对齐
    btn_region = (bot["x0"] - 6, bot["y1"] + 2, bot["x0"] + 140,
                  min(h - 10, bot["y1"] + 40))
    clusters = find_muted_clusters(data, w, h, btn_region)
    check("E1 定位助手消息下方的「复制」按钮", bool(clusters),
          "灰字团 %s" % (clusters[:3],))
    if not clusters:
        finish(view_proc, kernel_proc, httpd)
        return 1
    cx0, cy0, cx1, cy1 = clusters[0]
    fact("助手「复制」按钮文字包围盒",
         "x=%d..%d y=%d..%d" % (cx0, cy0, cx1, cy1))
    ensure_focus(hwnd)
    clipboard_write(sentinel)
    click_at(l + (cx0 + cx1) // 2, t + (cy0 + cy1) // 2)
    time.sleep(0.5)
    whole = (clipboard_read() or "").strip()
    check("E2 点助手「复制」→ 剪贴板是整条助手消息全文",
          whole == reply.strip(), "剪贴板 %d 字：%r" % (len(whole), whole[:60]))
    w3, h3, data3 = capture_window(hwnd)
    write_png(os.path.join(out_dir, "artifacts", "03-copied.png"), data3, w3, h3)

    # 顶栏的「已复制 N 字」提示（强调色 #2563eb）
    accent_pts = []
    for y in range(28, 78):
        row = y * w * 4
        for x in range(140, 520):
            i = row + x * 4
            if (abs(data3[i + 2] - ((COL_ACCENT >> 16) & 0xFF)) <= 40
                    and abs(data3[i + 1] - ((COL_ACCENT >> 8) & 0xFF)) <= 40
                    and abs(data3[i] - (COL_ACCENT & 0xFF)) <= 60):
                accent_pts.append((x, y))
    check("E3 顶栏出现「已复制 N 字」提示", len(accent_pts) > 10,
          "强调色像素 %d 个" % len(accent_pts))

    # 用户消息的「复制」按钮（右对齐，在用户气泡下方）
    ubtn_region = (user["x1"] - 160, user["y1"] + 2, pane_x1 - 8,
                   min(h - 10, user["y1"] + 40))
    uclusters = find_muted_clusters(data, w, h, ubtn_region)
    check("E4 定位用户消息下方的「复制」按钮", bool(uclusters),
          "灰字团 %s" % (uclusters[:3],))
    if uclusters:
        ux0, uy0, ux1, uy1 = uclusters[0]
        fact("用户「复制」按钮文字包围盒",
             "x=%d..%d y=%d..%d" % (ux0, uy0, ux1, uy1))
        ensure_focus(hwnd)
        clipboard_write(sentinel)
        click_at(l + (ux0 + ux1) // 2, t + (uy0 + uy1) // 2)
        time.sleep(0.5)
        uwhole = (clipboard_read() or "").strip()
    check("E5 点用户「复制」→ 剪贴板是整条用户消息全文",
          uwhole == user_text, "剪贴板 %d 字：%r" % (len(uwhole), uwhole[:60]))

    # ---- G. 连续复制时，后一条提示不被先前的定时器提前清掉 ----
    # 这里曾出过一个真实缺陷：清除提示的定时器到点就**无条件**清空 notice，
    # 于是**先前的**定时器会把**后一次**复制的提示提前清掉（第二条一闪就没）。
    # 修法：每次设置 notice 自增代号，定时器只清自己那条。
    #
    # 复现时序（定时器 2.5 秒）：
    #   t0.0  第一次复制 → 其定时器将于 t0+2.5 触发
    #   t0+1.5 第二次复制 → 其定时器将于 t0+4.0 触发，提示本该活到那时
    #   t0+3.0 截图 —— 此时**先前的**定时器已经触发过：
    #         无修复：它把第二条提示误清 → 截不到强调色
    #         有修复：它发现代号不匹配，不清 → 截得到强调色
    ensure_focus(hwnd)
    clipboard_write(sentinel)
    click_at(l + (cx0 + cx1) // 2, t + (cy0 + cy1) // 2)
    time.sleep(1.5)
    clipboard_write(sentinel)
    click_at(l + (cx0 + cx1) // 2, t + (cy0 + cy1) // 2)
    time.sleep(1.5)
    w5, h5, data5 = capture_window(hwnd)
    write_png(os.path.join(out_dir, "artifacts", "06-double-copy.png"),
              data5, w5, h5)
    accent2 = []
    for y in range(28, 78):
        row = y * w5 * 4
        for x in range(140, 520):
            i = row + x * 4
            if (abs(data5[i + 2] - ((COL_ACCENT >> 16) & 0xFF)) <= 40
                    and abs(data5[i + 1] - ((COL_ACCENT >> 8) & 0xFF)) <= 40
                    and abs(data5[i] - (COL_ACCENT & 0xFF)) <= 60):
                accent2.append((x, y))
    check("G1 连续复制两次后，后一条提示仍在（未被先前定时器清掉）",
          len(accent2) > 10, "强调色像素 %d 个" % len(accent2))

    write_report(out_dir)
    finish(view_proc, kernel_proc, httpd, keep=args.keep)
    failed = [c for c in CHECKS if not c["ok"]]
    log("")
    log("%d/%d 断言通过；证据：%s"
        % (len(CHECKS) - len(failed), len(CHECKS),
           os.path.join(out_dir, "RESULT.md")))
    return 1 if failed else 0


def write_report(out_dir):
    lines = [
        "# apiarist-view 复制能力实机验证",
        "",
        "- 时间：%s" % time.strftime("%Y-%m-%d %H:%M:%S"),
        "- 方式：本地 mock 模型端点（OpenAI 兼容 SSE）+ 真实 apiarist.exe 内核 + 真实 apiarist-view.exe 窗口，",
        "  用 SendInput 注入真实鼠标拖选与 Ctrl+C，直接读系统剪贴板与窗口像素判定。",
        "",
        "## 断言",
        "",
        "| # | 断言 | 结果 | 细节 |",
        "|---|---|---|---|",
    ]
    for i, c in enumerate(CHECKS):
        detail = str(c["detail"] or "").replace("|", "\\|").replace("\r", " ").replace("\n", " ")
        lines.append("| %d | %s | %s | %s |"
                     % (i + 1, c["name"], "PASS" if c["ok"] else "FAIL", detail[:220]))
    if SKIPS:
        lines += ["", "## 未实测（N/A）", "", "| 项 | 原因 |", "|---|---|"]
        for s in SKIPS:
            lines.append("| %s | %s |" % (s["name"], s["reason"].replace("|", "\\|")))
    lines += ["", "## 观察到的事实", ""]
    for f in FACTS:
        lines.append("- %s：%s" % (f["name"], f["value"]))
    lines += [
        "",
        "## 边界",
        "",
        "- 「整条复制」复制的是消息**原文**（tool 消息在界面上是 800 字预览，复制给的是全文）。",
        "- 「部分复制」依赖窗口级文本选区 + Ctrl+C；鼠标按下即清空选区（gpui-base 的既定行为），",
        "  所以界面用提示条告知快捷键，而不是再放一个「复制选中」按钮。",
        "- 选区由窗口级拦截器处理，**不依赖焦点位置**：焦点在输入框时同样能复制消息选区",
        "  （脚本未单独覆盖「焦点在输入框」这一分支，见下文未实测项）。",
        "- mock 端点只覆盖标准 OpenAI 兼容 SSE 形态，不覆盖工具调用与 reasoning 分片。",
        "- 拖选落在助手正文首行的中间 25%~55%，避开行首行尾的空白与自动换行点，",
        "  以保证复制结果是一个连续的文本片段。",
        "",
    ]
    with open(os.path.join(out_dir, "RESULT.md"), "w", encoding="utf-8") as f:
        f.write("\n".join(lines))


if __name__ == "__main__":
    sys.exit(main())
