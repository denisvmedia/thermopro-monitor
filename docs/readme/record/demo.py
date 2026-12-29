"""A made-up home for the pictures in the README.

  demo.py serve      a scanner, two air conditioners and a weather service on 127.0.0.1:19502
  demo.py seed DB    fills the history of a running server's SQLite database with two days

A winter day: the sun warms the living room at noon, dinner at 19:00 makes the
kitchen warm and stuffy, somebody showers, the air in the kids' room is dry,
and the bedroom window is open before sleep.
"""
import http.server, json, math, random, sqlite3, sys, threading, time, urllib.parse

def bump(h, center, width):
    d = min(abs(h - center), 24 - abs(h - center))
    return math.exp(-(d / width) ** 2)

def during(h, start, end, ramp=0.5):
    return 1 / (1 + math.exp(-(h - start) / (ramp / 4))) / (1 + math.exp((h - end) / (ramp / 4)))

def value(sensor, ts):
    """Temperature, humidity and CO2 at a time."""
    lt = time.localtime(ts)
    h = lt.tm_hour + lt.tm_min / 60
    ac, dinner, noon = during(h, 17, 23, 1.5), bump(h, 19.3, 1.1), bump(h, 13, 2.5)
    night = 1 - during(h, 7, 23, 1.5)
    return {
        "A1B2": lambda: (20.4 + 1.6 * noon + 2.1 * ac - 1.0 * night, 48 - 6 * ac + 4 * dinner, None),
        "9012": lambda: (21.0 + 1.6 * noon + 2.1 * ac - 1.0 * night, 47 - 6 * ac + 4 * dinner, 560 + 380 * ac + 120 * noon),
        "9C0D": lambda: (20.6 + 0.6 * noon + 4.2 * dinner + 1.6 * bump(h, 8, 0.6), 45 + 19 * dinner + 9 * bump(h, 8, 0.5), None),
        "9034": lambda: (20.9 + 0.6 * noon + 4.2 * dinner + 1.6 * bump(h, 8, 0.6), 44 + 19 * dinner + 9 * bump(h, 8, 0.5), 590 + 1180 * dinner + 420 * bump(h, 8, 0.7)),
        "C3D4": lambda: (19.6 + 0.6 * bump(h, 15, 3) - 3.6 * during(h, 22.5, 23.2, 0.3) - 1.2 * night, 48 + 12 * during(h, 22.5, 23.2, 0.3), None),
        "7788": lambda: (21.2 + 0.8 * noon - 1.2 * night, 33 + 4 * night, None),
        "B7E1": lambda: (22.0 + 1.6 * bump(h, 7.4, 0.6) + 1.4 * bump(h, 19.2, 0.9), 47 + 30 * bump(h, 7.4, 0.6) + 27 * bump(h, 19.2, 0.9), None),
        "5566": lambda: (14.0 + 0.3 * noon, 61, None),
        "E5F6": lambda: (3 - 3 * math.cos((h - 3) / 24 * 2 * math.pi), 84 - 10 * noon, None),
    }[sensor]()

SENSORS = ["A1B2", "9012", "9C0D", "9034", "C3D4", "7788", "B7E1", "5566", "E5F6"]
RSSI = {"C3D4": -74, "7788": -79, "5566": -86, "E5F6": -77}

# The weather by latitude: serve.sh starts one server for each. Temperature,
# humidity, wind, gusts, UV, the hours with rain, and a code of the WMO.
WEATHER = {
    59.91: (4, 80, 3, 8, 0, range(3, 6), 61),
    1: (31, 45, 2, 5, 8, (), 0),
    2: (24, 50, 2, 5, 2, (), 1),
    3: (19, 65, 3, 7, 1, range(3, 6), 61),
    4: (14, 60, 3, 6, 4, (), 1),
    5: (10, 80, 5, 14, 0, range(0, 6), 63),
    6: (7, 65, 2, 6, 0, (), 3),
    7: (1, 75, 2, 6, 0, range(3, 6), 61),
    8: (-9, 70, 3, 7, 0, (), 71),
}

def forecast(lat):
    t, rh, wind, gust, uv, rain, code = WEATHER[lat]
    start = int(time.time()) // 3600 * 3600
    hours = range(-2, 40)
    wet = [i - 1 in rain for i in hours]
    return {"hourly": {
        "time": [start + 3600 * i for i in hours], "temperature_2m": [t] * 42, "relative_humidity_2m": [rh] * 42,
        "wind_speed_10m": [wind] * 42, "wind_gusts_10m": [gust] * 42, "uv_index": [max(0, uv - 0.3 * max(0, i)) for i in hours],
        "precipitation": [1.2 if w else 0 for w in wet], "precipitation_probability": [85 if w else 0 for w in wet],
        "weather_code": [code if w else 1 for w in wet]}}

UNITS = [{"name": n, "status": s, "mode": "HEAT", "temperature": 22, "indoor_temperature": 22, "outdoor_temperature": 4, "fan_mode": "MEDIUM", "energy_wh": 412300,
          "supported": {"mode": ["AUTO", "COOL", "HEAT", "DRY", "FAN"], "fan_mode": ["AUTO", "QUIET", "LOW", "MEDIUM", "HIGH"]}}
         for n, s in (("Living room", "ON"), ("Bedroom", "OFF"))]

class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def send(self, obj):
        b = json.dumps(obj).encode()
        self.send_response(200); self.send_header("content-type", "application/json"); self.send_header("content-length", str(len(b))); self.end_headers(); self.wfile.write(b)
    def do_GET(self):
        url = urllib.parse.urlsplit(self.path); now = time.time()
        if url.path == "/forecast":
            return self.send(forecast(float(urllib.parse.parse_qs(url.query)["latitude"][0])))
        if url.path != "/api/live":
            return self.send({"connected": True, "units": UNITS})
        readings = []
        for k in SENSORS:
            t, h, co2 = value(k, now)
            readings.append({"sensor": k, "name": k, "temperature": round(t, 1), "humidity": round(h), "battery": 100, "rssi": RSSI.get(k, -61), "seen": now - 3} | ({"co2": round(co2)} if co2 else {}))
        self.send({"scanning": True, "readings": readings})
    def do_POST(self):
        name = urllib.parse.unquote(self.path.rsplit("/", 1)[-1])
        body = json.loads(self.rfile.read(int(self.headers.get("content-length") or 0)) or b"{}")
        threading.Timer(1, lambda: [u.update(body) for u in UNITS if u["name"] == name]).start()
        self.send({"ok": True})

def seed(path):
    random.seed(3)
    now = int(time.time()) // 60 * 60
    rows = []
    for k in SENSORS:
        for i in range(0, 2 * 86400, 60):
            t, h, co2 = value(k, now - i)
            rows.append((k, now - i, round(t + random.uniform(-0.05, 0.05), 1), round(h + random.uniform(-0.4, 0.4)), 100, -70, co2 and round(co2 + random.uniform(-9, 9))))
    db = sqlite3.connect(path, timeout=20)
    db.executemany("INSERT OR REPLACE INTO samples (sensor, ts, temperature, humidity, battery, rssi, co2) VALUES (?,?,?,?,?,?,?)", rows)
    db.commit()
    print(len(rows), "samples")

if sys.argv[1] == "seed":
    seed(sys.argv[2])
else:
    http.server.ThreadingHTTPServer(("127.0.0.1", 19502), Handler).serve_forever()
