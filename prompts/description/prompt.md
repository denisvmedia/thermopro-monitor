I use thermopro-monitor (https://github.com/denisvmedia/thermopro-monitor) to
show my thermometers on a floor plan of my flat. Please write its config file
from this description. I have no picture.

My flat, seen from above with the entrance at the bottom:

- A hallway runs along the bottom, 1.2 m deep, across the whole flat
  (8 m wide). The front door is on its right end.
- Above the hallway, from left to right: the kitchen (3 m wide), the living
  room (5 m wide). Both are 4 m deep.
- The bathroom (2 by 2 m) is cut out of the living room's bottom-right
  corner, next to the front door. The living room is L-shaped because of it.
- A balcony, 3 m by 1.2 m, sticks out above the living room, centered on it.

Sensors: 2F11 in the kitchen, 4B20 in the living room by the window on the
top wall, 7C3D on the balcony. The air conditioner "Living" is on the
living room's left wall, the one it shares with the kitchen.

Title: "Home".

The file format (JSON). Use only these fields; the program rejects any other.

```json
{
  "title": "Home",
  "plan": {
    "view_box": [-30, -170, 1020, 920],
    "outline": [[0, 0], [960, 0], [960, 720], [0, 720]],
    "rooms": [
      { "id": "living", "name": "Living room", "points": [[0, 0], [520, 0], [520, 420], [0, 420]], "label": [260, 150] },
      { "id": "hall", "name": "Hallway", "small": true, "points": [[0, 420], [960, 420], [960, 500], [0, 500]] },
      { "id": "balcony", "name": "Balcony", "outside": true, "points": [[80, -140], [440, -140], [440, 0], [80, 0]] }
    ]
  },
  "sensors": {
    "A1B2": { "name": "Living room", "room": "living", "x": 260, "y": 280 }
  },
  "air_conditioners": {
    "Living room": { "room": "living", "x": 260, "y": 0, "angle": 0 }
  }
}
```

Rules:

- Units are centimeters. `x` grows to the right, `y` grows down, as on a
  screen. Put the top-left corner of the flat at `[0, 0]`.
- A room is a polygon: its corners in order around the room, without
  repeating the first one. A rectangle has 4 corners, an L-shape 6.
- Walls have no thickness: use the middle line of each wall. Neighboring
  rooms use exactly the same numbers for the wall they share, so there are
  no gaps and no overlaps. Together the rooms cover the whole flat.
- `id`: short, lowercase latin letters, digits and `-`, unique. `name`: the
  room's name as I would say it.
- `"small": true` for a hallway, bathroom, closet or other small room.
  `"outside": true` for a balcony or loggia (it counts as outside). Leave
  these fields out otherwise.
- `label` (optional): where the room's name is drawn, `[x, y]`. Without it
  the name goes to the middle of the room's corners. Set it for an L-shaped
  room, where that middle can fall outside the room, and wherever a sensor
  would cover the name. `label_angle` (optional) turns the name, in degrees.
- `outline`: the outer walls of the flat, without the balcony.
- `view_box`: `[x, y, width, height]`: the box around all rooms, including
  the balcony, grown on every side by 3% of its larger side.
- `sensors`: the key is the sensor's four-character ID from its display
  (0-9, A-F). `name` is the room's name unless I give another. `room` is a
  room `id`; `x`, `y` is a point inside that room, away from the walls.
  Unless I say where it stands, put it halfway between the middle and the
  bottom wall, so it does not cover the room's name.
- `air_conditioners`: the key is the unit's name as I give it. `x`, `y` is
  on a wall of its room, in the middle of that wall unless I say otherwise.
  `angle` is the direction it blows, into the room: a unit on the top wall
  has 0, on the right wall 90, on the bottom wall 180, on the left wall 270.

Answer with the JSON only, so I can save it as config.json.
