# Pinta una aurora detrás de la tarjeta, solo con lo que trae Windows. Sirve de plantilla: para hacer otro fondo
# cambia `draw`, y deja en `noche.json` los colores que le vayan bien.
import ctypes
import math
import queue
import time
from ctypes import c_int, wintypes as w

from steerbar import Steerbar

user, gdi, msimg = ctypes.WinDLL('user32'), ctypes.WinDLL('gdi32'), ctypes.WinDLL('msimg32')
# Sin decir qué lleva cada una, Python recorta los números de las ventanas
for call, gives, *takes in [
    (user.SetProcessDpiAwarenessContext, w.BOOL, w.HANDLE),
    (user.CreateWindowExW, w.HWND, w.DWORD, w.LPCWSTR, w.LPCWSTR, w.DWORD, c_int, c_int, c_int, c_int, w.HWND, w.HMENU, w.HINSTANCE, w.LPVOID),
    (user.SetWindowDisplayAffinity, w.BOOL, w.HWND, w.DWORD),
    (user.SetLayeredWindowAttributes, w.BOOL, w.HWND, w.COLORREF, w.BYTE, w.DWORD),
    (user.SetWindowPos, w.BOOL, w.HWND, w.HWND, c_int, c_int, c_int, c_int, w.UINT),
    (user.SetWindowRgn, c_int, w.HWND, w.HRGN, w.BOOL),
    (user.ClientToScreen, w.BOOL, w.HWND, w.LPPOINT),
    (user.DestroyWindow, w.BOOL, w.HWND),
    (user.GetDC, w.HDC, w.HWND),
    (user.ReleaseDC, c_int, w.HWND, w.HDC),
    (gdi.CreateRoundRectRgn, w.HRGN, c_int, c_int, c_int, c_int, c_int, c_int),
    (gdi.CombineRgn, c_int, w.HRGN, w.HRGN, w.HRGN, c_int),
    (gdi.DeleteObject, w.BOOL, w.HGDIOBJ),
    (msimg.GradientFill, w.BOOL, w.HDC, w.LPVOID, w.ULONG, w.LPVOID, w.ULONG, w.ULONG),
]:
    call.restype, call.argtypes = gives, takes

# Siempre delante, sin entrar en la barra de tareas, sin coger el foco y sin quedarse con los clics
STYLE = 0x8 | 0x80 | 0x08000000 | 0x80000 | 0x20
POPUP, HIDDEN_FROM_CAPTURES = 0x80000000, 0x11
# Rojo, verde y azul: cuánto hay de noche, de luz verde y de luz violeta. Oscuros, para que se lea lo de encima
COLORS = [(8, 14, 74), (12, 112, 34), (28, 92, 138)]
COLUMNS, ROWS = 9, 5


class Point(ctypes.Structure):
    _fields_ = [('x', w.LONG), ('y', w.LONG), ('red', w.USHORT), ('green', w.USHORT), ('blue', w.USHORT), ('alpha', w.USHORT)]


squares = [row * COLUMNS + column for row in range(ROWS - 1) for column in range(COLUMNS - 1)]
corners = [corner for i in squares for corner in (i, i + 1, i + COLUMNS, i + 1, i + COLUMNS, i + COLUMNS + 1)]
TRIANGLES = (w.ULONG * len(corners))(*corners)


def draw(canvas, width, height, now):
    """Una malla de puntos de color que cambian despacio. Windows rellena lo que queda entre ellos."""
    points = (Point * (COLUMNS * ROWS))()
    for i, point in enumerate(points):
        u, v = i % COLUMNS / (COLUMNS - 1), i // COLUMNS / (ROWS - 1)
        green = math.sin(u * 4 + now * 0.3 + math.sin(v * 2 + now * 0.2) * 1.5) ** 4 * (1 - v * 0.7)
        violet = math.sin(u * 3 - now * 0.2 + v * 2.5) ** 2 * (0.3 + v * 0.7)
        point.x, point.y = round(u * width), round(v * height)
        point.red, point.green, point.blue = (int(256 * min(255, night + green * a + violet * b)) for night, a, b in COLORS)
    msimg.GradientFill(canvas, points, len(points), TRIANGLES, len(corners) // 3, 2)


class Backdrop:
    """Una sola ventana, justo detrás de la tarjeta, con la forma de todas sus piezas"""
    window = shape = place = None
    captured = False

    def capture(self, captured):
        """En las capturas sale cuando sale la tarjeta"""
        self.captured = captured
        if self.window:
            user.SetWindowDisplayAffinity(self.window, 0 if captured else HIDDEN_FROM_CAPTURES)

    def show(self, frame):
        pieces = [(p['x'], p['y'], p['x'] + p['width'], p['y'] + p['height'], p['radius']) for p in frame['pieces'] if p['opacity'] > 0.5]
        if not pieces:
            return self.hide()
        fresh = not self.window
        if fresh:
            self.window = user.CreateWindowExW(STYLE, 'Static', None, POPUP, 0, 0, 0, 0, None, None, None, None)
            self.capture(self.captured)
            user.SetLayeredWindowAttributes(self.window, 0, 0, 2)
        left, top = min(p[0] for p in pieces), min(p[1] for p in pieces)
        width, height = max(p[2] for p in pieces) - left, max(p[3] for p in pieces) - top
        # Las piezas van contadas desde la esquina de la ventana de Steerbar, que se puede haber movido
        corner = w.POINT(left, top)
        user.ClientToScreen(frame['hwnd'], corner)
        place = (corner.x, corner.y, width, height)
        if place != self.place or pieces != self.shape:
            user.SetWindowPos(self.window, frame['hwnd'], *place, 0x10 | 0x40 | 0x8)
        if pieces != self.shape:
            shape = gdi.CreateRoundRectRgn(0, 0, 0, 0, 0, 0)
            for x, y, right, bottom, radius in pieces:
                piece = gdi.CreateRoundRectRgn(x - left, y - top, right - left + 1, bottom - top + 1, radius * 2, radius * 2)
                gdi.CombineRgn(shape, shape, piece, 2)
                gdi.DeleteObject(piece)
            user.SetWindowRgn(self.window, shape, False)
        self.shape, self.place = pieces, place
        canvas = user.GetDC(self.window)
        draw(canvas, width, height, time.monotonic())
        user.ReleaseDC(self.window, canvas)
        if fresh:
            user.SetLayeredWindowAttributes(self.window, 0, 255, 2)

    def hide(self):
        if self.window:
            user.DestroyWindow(self.window)
        self.window = self.shape = self.place = None


user.SetProcessDpiAwarenessContext(-4)       # las medidas vienen en píxeles de verdad
app, back, frames = Steerbar(), Backdrop(), queue.Queue()


@app.on('backdrop')
def backdrop(frame):
    # Ahora mismo, y no cuando toque pintar: si hay que quitarse, puede que un agente vaya a mirar la pantalla
    back.capture(frame.get('captured', False))
    frames.put(frame)
    return bool(back.window)


frame, message = {'pieces': []}, w.MSG()
while True:
    try:
        # Sin nada que enseñar no gasta: espera a que la tarjeta vuelva
        frame = frames.get(timeout=1 / 30 if frame['pieces'] else None)
    except queue.Empty:
        pass
    back.show(frame)
    while user.PeekMessageW(ctypes.byref(message), None, 0, 0, 1):
        user.DispatchMessageW(ctypes.byref(message))
