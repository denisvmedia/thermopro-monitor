# Comfort and tips

Each room on the plan has a badge that says how it feels, and what to do about
it. A click or a tap on the badge opens a card with the values, the tips, and
the sensor the room is missing. **Tips** collects the tips of all rooms.

How it is outside and what to wear is in [weather.md](weather.md).

## The badge

The face follows the worst value in the room: smiling when everything is fine,
straight when something is a little off, sad when something is bad. The ring
around it has a part for each value: temperature on the left, humidity on the
right, CO₂ at the bottom. A gray part has no sensor. The sign next to the face
is the first tip.

A gray plus means that the room has no sensor, or that nothing was heard from
it for a while. Rooms outside have no badge, and small rooms have one only with
a sensor. Without a floor plan there are no badges: nothing tells which sensor
is outside.

## The limits

| Value | Fine | A little off | Bad |
| --- | --- | --- | --- |
| Temperature | 20 to 25 °C | from 18 °C, up to 27 °C | below 18 °C, above 27 °C |
| Humidity | 40 to 60% | from 30%, up to 70% | below 30%, above 70% |
| CO₂ | below 1000 ppm | up to 2000 ppm | above 2000 ppm |

A room with several sensors uses their average. A sensor that was silent for 10
minutes does not count, for an air monitor 35 minutes, because it is asked only
every few minutes.

## The tips

The tips use the average of the sensors in rooms marked **Outside**.

- **Stuffy**: open a window. The tip says for how long: 5 minutes in frost or
  heat, 10 to 15 minutes otherwise.
- **Too warm**: below 15 °C outside, turn the heating down. If it is at least
  2 °C cooler outside, open a window. Otherwise turn on the air conditioner, or
  keep the windows and the blinds closed.
- **Too cold**: turn the heating up, or open a window if it is at least 2 °C
  warmer outside.
- **Dry**: use a humidifier. Outside air keeps its water when it warms up, so
  its humidity in the room is lower than outside. A window is a tip only when
  the outside air would bring the room to 40% or more.
- **Damp**: open a window if the outside air has at least 1 g/m³ less water.
  Otherwise use the air conditioner's dry mode or a dehumidifier.

An air conditioner that already cools, heats or dries the room gives no such
tip, and one that works against the room gets **Turn off the air conditioner**.
The app knows only the air conditioners it controls, not the heating.

At an earlier moment on the timeline the badges show how the rooms felt then,
without tips.

When the server does not answer, the plan keeps the last readings but has no
badges and no tips.

The rules are in `core/src/view/comfort.rs` and in the comfort part of
`web/index.html`. They are general advice for a home, not medical advice.
