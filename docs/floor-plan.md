# Draw your floor plan

The page can show your home as a map, colored by temperature or humidity.
You describe the map in the config file (`--config`). This guide walks
through it from an empty file. The finished example is
[examples/config.json](../examples/config.json).

You draw the rooms by hand, as numbers in the file. You do not need to
measure where the sensors and air conditioners are: you drag them on the
page and copy the result.

## 1. Name the sensors

Each ThermoPro shows a four-character ID, such as `A1B2`. It is the end of
the Bluetooth address, and the page lists every sensor it hears by this ID.
Start with names only:

```json
{
  "title": "Home",
  "sensors": {
    "A1B2": { "name": "Living room" },
    "C3D4": { "name": "Balcony" }
  }
}
```

Restart the service and open the page. You see one tile per sensor. This
already works; the plan is optional.

## 2. Pick a coordinate system

Rooms are polygons: lists of `[x, y]` corners. Any unit works, as long as
you use the same one everywhere. Two easy choices:

- **Centimeters** from a floor plan with dimensions. A 4.2 m wall is 420.
- **Pixels** of a floor plan picture. Open the picture in any editor that
  shows the cursor position (GIMP, Figma, Inkscape, even Paint) and read
  the corners off it.

`x` grows to the right and `y` grows **down**, as on a screen. The top-left
corner of the flat is a good `[0, 0]`.

`view_box` is the part of that space the page shows: `[x, y, width, height]`.
Leave a small margin around the flat so the outer walls are not cut off.

## 3. Draw the rooms

Go around each room and write down its corners in order, clockwise or
counter-clockwise, without repeating the first one at the end. A
rectangle needs four corners; an L-shaped hallway needs six.

```json
{
  "title": "Home",
  "plan": {
    "view_box": [0, 0, 420, 300],
    "outline": [[10, 10], [410, 10], [410, 290], [10, 290]],
    "rooms": [
      { "id": "living", "name": "Living room",
        "points": [[10, 10], [250, 10], [250, 200], [10, 200]] },
      { "id": "hall", "name": "Hallway", "small": true,
        "points": [[10, 200], [250, 200], [250, 170], [410, 170], [410, 220], [10, 220]] },
      { "id": "balcony", "name": "Balcony", "outside": true,
        "points": [[200, 220], [410, 220], [410, 290], [200, 290]] }
    ]
  },
  "sensors": {
    "A1B2": { "name": "Living room", "room": "living" },
    "C3D4": { "name": "Balcony", "room": "balcony" }
  }
}
```

Each room has:

| Field | Meaning |
|---|---|
| `id` | A short name of your choice. Sensors and air conditioners refer to it. |
| `name` | The text drawn in the room. |
| `points` | The corners. At least three. |
| `label` | Optional. Where the name goes, as `[x, y]`. Default: the middle of the corners. |
| `label_angle` | Optional. Turns the name, in degrees. Useful for a long narrow corridor. |
| `small` | Optional. A smaller name, for a hallway or a closet. |
| `outside` | Optional. A balcony or loggia. It is colored by its own sensor only, and its reading is shown as "Outside". |

`outline` is optional. It is drawn as a thicker line, for the outer walls.

Neighboring rooms share corners: the wall between the living room and the
hallway above is `[10, 200]` to `[250, 200]` in both. If two rooms overlap
or leave a gap, the map shows it, so it is easy to spot and fix.

A room without a sensor is still colored: the page blends the readings of
the sensors around it. Indoor rooms never take color from an `outside`
room, so a cold balcony does not paint the living room blue.

## 4. Put the sensors in their rooms

Give each sensor the `room` it is in, as in the example above. Restart the
service. The page now draws your plan, with each sensor just below the
room's name.

The service checks the file at start. A room `id` used twice, a sensor in
a room that does not exist, or a room with fewer than three corners stops
it with a message that says which one.

## 5. Add the air conditioners

Air conditioners are listed by the name the air conditioner service
reports. Give each one a rough position, anywhere in its room; you will
drag it to the wall in the next step. One without `x` and `y` is not drawn.

```json
"air_conditioners": {
  "Living room": { "room": "living", "x": 100, "y": 20 }
}
```

## 6. Place everything on the page

Open the page and press **Edit layout**. Drag each sensor to where it
really stands. Drag each air conditioner near its wall: it sticks to the
nearest wall and turns to blow into the room.

Your moves are saved in this browser only, so nothing changes for other
people yet. When it looks right, press **Copy config**. You get the whole
config file with every position filled in. Replace your file with it and
restart the service. **Reset** drops the moves saved in the browser and
goes back to the file.

## Tips

- Start with a few rough rectangles to check the idea, then refine the
  shapes. The colors already make sense with rough rooms.
- A name is in the wrong place or overlaps a sensor: set `label`.
- After you edit the file by hand, press **Reset** in the browser, or the
  positions saved there keep winning over the file.
