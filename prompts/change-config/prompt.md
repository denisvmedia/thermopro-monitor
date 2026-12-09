I use thermopro-monitor (https://github.com/denisvmedia/thermopro-monitor) to
show my thermometers on a floor plan. Here is my config file. Please change
it:

1. I bought a new sensor, ID 5D6E, called "Bedroom window". It goes into
   the bedroom, in the corner by the outer walls (top right).
2. Rename the living room to "Lounge": the room and its sensor, not the
   air conditioner, whose name comes from the unit. Keep the room's `id`,
   because the sensors refer to it.
3. Split the bedroom: a 1.2 m wide wardrobe along its whole left side,
   called "Wardrobe". It has no sensor.
4. Add an air conditioner "Bedroom" on the bedroom's right wall.

Keep everything else as it is, except what these changes force: a sensor
whose spot ends up in another room moves into its own room.

```json
{
  "title": "Example flat",
  "plan": {
    "view_box": [0, 0, 420, 300],
    "outline": [[10, 10], [410, 10], [410, 290], [10, 290]],
    "rooms": [
      { "id": "living", "name": "Living room", "points": [[10, 10], [250, 10], [250, 200], [10, 200]], "label": [130, 34] },
      { "id": "bedroom", "name": "Bedroom", "points": [[250, 10], [410, 10], [410, 170], [250, 170]], "label": [330, 34] },
      { "id": "hall", "name": "Hallway", "points": [[10, 200], [250, 200], [250, 170], [410, 170], [410, 220], [10, 220]], "label": [330, 200], "small": true },
      { "id": "kitchen", "name": "Kitchen", "points": [[10, 220], [200, 220], [200, 290], [10, 290]], "label": [105, 240] },
      { "id": "balcony", "name": "Balcony", "points": [[200, 220], [410, 220], [410, 290], [200, 290]], "label": [305, 240], "outside": true }
    ]
  },
  "sensors": {
    "A1B2": { "name": "Living room", "room": "living", "x": 120, "y": 110 },
    "C3D4": { "name": "Bedroom", "room": "bedroom", "x": 330, "y": 95 },
    "9C0D": { "name": "Kitchen", "room": "kitchen", "x": 105, "y": 262 },
    "E5F6": { "name": "Balcony", "room": "balcony", "x": 305, "y": 265 }
  },
  "air_conditioners": {
    "Living room": { "room": "living", "x": 45, "y": 17, "angle": 0 }
  }
}
```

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

- Keep the coordinates of my file as they are. In my file one unit is
  2 cm. `x` grows to the right,
  `y` grows down, as on a screen.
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

Answer with the whole new JSON only.
