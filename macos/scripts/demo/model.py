"""A made-up winter day in the example flat, for the screenshots.

Outside: 0 degrees before dawn, 7 in the afternoon. The living room warms
with the sun around noon, and the air conditioner heats it from 17:00 to
23:00, which dries the air. Dinner at 19:00 warms the kitchen and makes it
damp. The bedroom window is open from 22:30 to 23:00 before sleep.
"""
import math, time

def bump(h, center, width):
    d = min(abs(h - center), 24 - abs(h - center))
    return math.exp(-(d / width) ** 2)

def window(h, start, end, ramp=0.5):
    up = 1 / (1 + math.exp(-(h - start) / (ramp / 4)))
    down = 1 / (1 + math.exp((h - end) / (ramp / 4)))
    return up * down

def value(sensor, ts):
    lt = time.localtime(ts)
    h = lt.tm_hour + lt.tm_min / 60
    outside = 3.5 - 3.5 * math.cos((h - 3) / 24 * 2 * math.pi)  # 0 at 03:00, 7 at 15:00
    if sensor == "E5F6":  # balcony
        return outside, 88 - (outside / 7) * 24
    if sensor == "A1B2":  # living room
        ac = window(h, 17, 23, 1.5)
        t = 20.2 + 1.0 * bump(h, 13, 2.5) + 3.0 * ac
        return t, 50 - 11 * ac + 6 * bump(h, 19.3, 0.8)
    if sensor == "9C0D":  # kitchen
        t = 20.5 + 0.6 * bump(h, 13, 2.5) + 3.2 * bump(h, 19.2, 0.9) + 1.5 * bump(h, 8, 0.6) + 1.2 * window(h, 17, 23, 1.5)
        return t, 46 + 22 * bump(h, 19.2, 0.8) + 10 * bump(h, 8, 0.5)
    if sensor == "C3D4":  # bedroom
        open_ = window(h, 22.5, 23.0, 0.3)
        cool = max(0.0, 1 - ((h - 23) % 24) / 3) if (h >= 23 or h < 2) else 0.0
        t = 20.6 + 0.6 * bump(h, 15, 3) - 3.4 * open_ - 2.0 * cool * (1 - open_)
        return t, 47 + 14 * open_ + 6 * cool
    raise KeyError(sensor)

SENSORS = ["A1B2", "C3D4", "9C0D", "E5F6"]
