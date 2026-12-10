"""Fills a SQLite history with seven made-up days of the example flat.

Usage: seed.py PATH
"""
import sqlite3, time, random, sys
from model import value, SENSORS
random.seed(3)
db = sqlite3.connect(sys.argv[1])
db.execute("CREATE TABLE IF NOT EXISTS samples (sensor TEXT NOT NULL, ts BIGINT NOT NULL, temperature DOUBLE PRECISION NOT NULL, humidity DOUBLE PRECISION NOT NULL, battery SMALLINT, rssi SMALLINT, PRIMARY KEY (sensor, ts))")
now = int(time.time()) // 60 * 60
rows = []
for k in SENSORS:
    for i in range(0, 7 * 86400, 60):
        t, h = value(k, now - i)
        rows.append((k, now - i, round(t + random.uniform(-0.05, 0.05), 1), round(h + random.uniform(-0.4, 0.4)), 100, -70))
db.executemany("INSERT OR REPLACE INTO samples VALUES (?,?,?,?,?,?)", rows); db.commit(); print(len(rows))
