# Draw your floor plan

The page can show your home as a map, colored by temperature or humidity.
You draw the map on the page itself, then copy the result into the config
file (`--config`). Nothing on the server changes until you do.

## Watch a tracing demo

### Desktop web

https://github.com/user-attachments/assets/ec93a82a-e361-4187-8fc4-a344219fb611

[Download the desktop MP4](demos/trace-desktop.mp4)

### Mobile web

https://github.com/user-attachments/assets/900cfafd-f97e-4075-8248-2bd56f52286e

[Download the mobile web MP4](demos/trace-mobile-web.mp4)

### iPhone app

https://github.com/user-attachments/assets/bcb348a2-39e0-41d8-a287-27151165be64

[Download the iPhone MP4](demos/trace-iphone.mp4)

## Draw it on the page

1. Open the page and press **Edit layout** (the button with the arrows).
   Without a plan in the config, the editor opens on **Draw rooms**.
2. Optional. Press **Trace a picture** and pick a cropped screenshot or a
   straight-on photo of your floor plan. The picture sits under the drawing
   grid and stays in this browser. Open **Tracing tips** for help getting
   started.
3. Press **Add room** and drag across the plan to draw a rectangle. Type the
   room's name in the field that appears. Start with the largest room and
   trace the center of each shared wall so adjacent rooms meet at the same
   corners.
4. Change the shape:
   - drag a corner to move it. Turn off **Grid snap** or hold Alt to place a
     corner between grid lines. Nearby corners still snap together;
   - drag the **+** in the middle of a wall to add a corner there, for an
     L-shaped room or a hallway;
   - tap a corner and press **Delete corner** to remove it.

   Corners that sit at the same spot belong to every room that meets there
   and move together, so neighbors stay joined. Draw the rooms edge to
   edge: a gap or an overlap shows on the map.
5. Select a room to rename it, mark it **Outside** (a balcony or loggia), or
   give it a **Small name** (a hallway or a closet). Drag a room's name to
   move it. Drag a selected room to move it whole.
6. Switch to **Place devices**. Sensors and air conditioners that have no
   place yet wait in a row at the top of the plan. Drag each one where it
   really is. An air conditioner sticks to the nearest wall and turns to
   blow into the room.

   Under the buttons, a list shows every device: each sensor the service
   hears or the config names, with its ID, reading and room, and each air
   conditioner. Point at a row (or tab to it) and its device blinks on the
   plan. Type a sensor's name there. **Take off the plan** removes a
   device's place; it goes back to the top row.

   New sensors are found by themselves: the service listens all the time,
   and a sensor switched on near the receiver shows up in the list within a
   minute, marked **new**. **Find sensors** opens a live view of every
   ThermoPro in range, with its reading and signal, including sensors a
   service started with `--known-only` does not record. To tell sensors
   apart, hold one in your hand: its temperature climbs and its row lights
   up. Give it a name there to add it. **Add sensor** adds one by the ID on
   its display, for a sensor that is out of range for now.

   ![Editing devices: find a sensor from its row, rename it, drag devices, take one off the plan and put it back](screenshots/edit-devices.gif)
7. Press **Copy config**. You get the whole config file, with the rooms and
   every position. Replace your file with it and restart the service. With a
   [weather service](weather.md), keep the `weather` section of your file: the
   copy does not have it, because it says where your home is.
   The Mac app over Bluetooth has a plan editor of its own, with the same
   rooms, outer walls, thermometers and picture to trace; see
   [The floor plan in the app](../README.md#the-floor-plan-in-the-app).

Use **+** and **−** to zoom. Turn on **Pan** to drag the view, then turn it
off to draw again. On a touch screen, pinch to zoom and move with two
fingers. With a mouse, hold Ctrl or ⌘ and scroll to zoom around the pointer.
**Fit** brings the whole plan back into view.

**Undo** (or Ctrl+Z, Cmd+Z on a Mac) steps back through your changes in
this session. Delete or Backspace removes the selected corner or room.
**Reset** throws away everything you changed in this browser and goes back
to the config file; it asks you to tap a second time first.

Your drawing is saved in the browser as you go, so a reload keeps it. It is
not shared with other browsers, and clearing the site's data loses it,
until you copy it into the config file. While the drawing differs from the
config, the page shows **Not in the config file yet** next to the title, and
the browser asks before you close the tab in Edit layout. Once the service
runs with the copied config, the page notices that it matches and drops its
own copy.

## Units

The plan has no fixed unit. A new empty plan is 1000 by 750, which works
well as centimeters: a 10 by 7.5 m flat. With a traced picture, one unit is
one pixel of the picture (scaled down to at most 2000 pixels). The grid
step adapts to the size of the plan.

## What the file looks like

You can also write the plan by hand, or fix details in the copied file.
The finished example is [examples/config.json](../examples/config.json).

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
    "A1B2": { "name": "Living room", "room": "living", "x": 120, "y": 110 },
    "C3D4": { "name": "Balcony", "room": "balcony", "x": 305, "y": 265 }
  },
  "air_conditioners": {
    "Living room": { "room": "living", "x": 45, "y": 17, "angle": 0 }
  }
}
```

`x` grows to the right and `y` grows **down**, as on a screen.

| Field | Meaning |
|---|---|
| `view_box` | The part of the plan to show: `[x, y, width, height]`. The editor sets it to the rooms plus a small margin. |
| `outline` | Optional. Drawn as a thicker line, for the outer walls. The editor moves its corners together with the rooms' corners, but does not draw a new one. |
| `rooms[].id` | A short name. Sensors and air conditioners refer to it. The editor names new rooms `room-1`, `room-2` and so on; the ID stays when you rename the room. |
| `rooms[].name` | The text drawn in the room. |
| `rooms[].points` | The corners, in order around the room, at least three. |
| `rooms[].label` | Optional. Where the name goes. Default: the middle of the corners. |
| `rooms[].label_angle` | Optional. Turns the name, in degrees. Useful for a long narrow corridor. |
| `rooms[].small` | Optional. A smaller name. |
| `rooms[].outside` | Optional. A balcony or loggia: colored by its own sensor only, and shown as "Outside" at the top of the page. |
| `sensors` | Keyed by the four-character ID on the sensor's display. `name`, `room`, `x`, `y` are all optional. |
| `air_conditioners` | Keyed by the name the air conditioner service reports. `angle` is the way the unit blows, in degrees; 0 is down the plan. |

A room without a sensor is still colored: the page blends the readings of
the sensors around it. Indoor rooms never take color from an outside room,
so a cold balcony does not paint the living room blue.

The service checks the file at start. A room ID used twice, a sensor in a
room that does not exist, or a room with fewer than three corners stops it
with a message that says which one.

## Tips

- After you edit the file by hand, press **Reset** in the browser where you
  drew, or the drawing saved there keeps winning over the file.
- A traced picture over an existing plan is stretched to the plan's width.
  It lines up best when you start an empty plan from the picture.
