"""A made-up scanner and air conditioner service on 127.0.0.1:19502, for
--scanner and --aircon-url: live readings of the example flat and one unit
that takes a change after three seconds.
"""
import json, time, http.server
from model import value, SENSORS
RSSI = {"A1B2": -62, "C3D4": -79, "9C0D": -70, "E5F6": -77, "B7E1": -58}
START = time.time()
UNITS = [{"name": "Living room", "status": "ON", "mode": "HEAT", "temperature": 23, "indoor_temperature": 22, "outdoor_temperature": 4,
          "fan_mode": "MEDIUM", "energy_wh": 412300,
          "supported": {"mode": ["AUTO", "COOL", "HEAT", "DRY", "FAN"], "fan_mode": ["AUTO", "QUIET", "LOW", "MEDIUM_LOW", "MEDIUM", "MEDIUM_HIGH", "HIGH"]}}]
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def send(self, obj):
        b = json.dumps(obj).encode(); self.send_response(200); self.send_header("Content-Type", "application/json"); self.end_headers(); self.wfile.write(b)
    def do_GET(self):
        now = time.time()
        if self.path == "/api/live":
            rs = []
            for k in SENSORS:
                t, h = value(k, now)
                rs.append({"sensor": k, "name": k, "temperature": round(t, 1), "humidity": round(h), "battery": 1 if k == "C3D4" else 100, "rssi": RSSI[k], "seen": now - 3})
            warm = 20.4 + min(2.5, max(0.0, now - START - 8) / 10)
            rs.append({"sensor": "B7E1", "name": "B7E1", "temperature": round(warm, 1), "humidity": 44, "battery": 100, "rssi": RSSI["B7E1"], "seen": now - 2})
            self.send({"scanning": True, "readings": rs})
        else:
            self.send({"connected": True, "units": UNITS})
    # A change lands after 3 seconds, as a unit confirms through its cloud.
    def do_POST(self):
        name = __import__("urllib.parse").parse.unquote(self.path.rsplit("/", 1)[-1])
        body = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"{}")
        unit = next((u for u in UNITS if u["name"] == name), None)
        if unit is None:
            self.send_response(404); self.end_headers(); return
        import threading
        threading.Timer(3, lambda: unit.update(body)).start()
        self.send({"ok": True})
http.server.ThreadingHTTPServer(("127.0.0.1", 19502), H).serve_forever()
