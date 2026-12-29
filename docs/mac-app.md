# HeatPlan on a Mac

A menu bar app for macOS 14 or later, written in SwiftUI over the same Rust
core. It shows what the page shows: the parity tests hold its heat map,
tiles and texts to the page's numbers.

| Menu bar | Window |
|---|---|
| <img src="screenshots/mac-popover.png" alt="The Mac app's panel under its menu bar icon, which reads 21.2° 48%: the summary tiles and the plan" width="300"> | <img src="screenshots/mac-window.png" alt="The Mac app's window: thermometers and the air conditioner in the sidebar, the plan and the last day in the middle, the living room's readings and charts on the right" width="560"> |

The Mac app is called **HeatPlan**.

## On its own

The app is the whole setup. It listens to the thermometers over this Mac's
Bluetooth and keeps their history in SQLite on this Mac, in
`~/Library/Containers/uk.vojt.denis.thermopro-monitor/Data/Library/Application Support/ThermoPro Monitor/`.
No server is needed. The app uses the network only to ask the App Store about
the purchase, and to ask a [weather service](weather.md) if you add one.

The first start opens a welcome window. It asks for Bluetooth access, shows
the thermometers as the app hears them, and leads to the floor plan
editor. If Bluetooth
was refused, the panel has a button to the right page of System Settings.
After that the app stays in the menu bar; opening it again from Finder or
Spotlight shows its window.

- The app records while it runs. You can turn on **Open at login** in the
  welcome window or later under **Settings → General**. Open Settings from
  the HeatPlan menu bar panel or press Command-Comma while its window is open.
  Keep the Mac awake and in range of the thermometers. See
  [recovery for supported thermometers](missed-time.md).
- Without a config file, every thermometer gets a square of its own. Draw
  the plan with **Edit plan** (below), or load a `config.json` in Settings,
  **Thermometers**.
- **Reset everything…** in Settings, Advanced deletes the plan, the names and
  all settings, and the recorded history if you ask for it. The app then
  starts again as new.
- The app is free for up to four thermometers. One purchase opens the rest,
  here and in [HeatPlan on an iPhone and iPad](ios-app.md) with
  the same Apple Account: more thermometers, the history as a CSV file, and a
  server. The history of the thermometers that are not shown is recorded too.
- There are no air conditioners: they need the air conditioner service,
  which only a server is pointed at.

## With a server

The app can read a thermopro-monitor that runs elsewhere instead, as a part
of the full version. The
history, the plan and the names then come from the server, and nothing is
kept on this Mac. The server records also while the Mac sleeps.

Open Settings (Command-comma), **Advanced**. Choose **Server**, type its
address, such as `http://climate:8080`, and press **Connect**. The app keeps
the address only if a thermopro-monitor answers there with everything the app
needs. If not, it says what is wrong and goes on as before.

No server yet? See [Set up a server](../README.md#set-up-a-server).

## Menu bar

The icon shows the inside average or one thermometer, with its temperature,
its humidity or both (Settings, **Menu Bar**). With an air monitor there is a
CO₂ switch too; for a thermometer it shows the CO₂ of an air monitor in the
same room. With all of them turned off, only the icon stays. A click opens a
panel with the summary tiles, the most important tip and the plan. A click on a
room, or **Open window**, opens the window on that room. The readings refresh
every 30 seconds.

With a [weather service](weather.md) the panel can show **What to wear**
in place of the plan. **Opens with** in Settings, **Menu Bar** says what it
shows first: the floor plan, what to wear, or what you used last.

<img src="readme/mac-settings.webp" width="480" alt="Settings of the Mac app, the Menu Bar tab: switches for temperature, humidity and CO₂, the thermometer to show, and what the panel opens with">

## The window

- **Sidebar**: every thermometer with its reading, and a server's air
  conditioners.
- **Toolbar**: the layer the plan colors (temperature or humidity), **Tips** for
  the whole home, **Edit plan**, and the button that shows or hides the device panel.
- **Middle**: the tiles, the heat map and the timeline. A room without a
  thermometer is hatched, and its color is estimated from the rooms around
  it. A running air conditioner shows its airflow and warms or cools the air
  in front of it on the map. A click on a room's face opens what is off in the
  room and [what to do](comfort.md). With a weather service, a click on the
  **Outside** tile opens [what to wear](weather.md). The timeline replays a period from 6 hours to
  all the history; Space plays it, and the slider picks a moment.
- **Device panel**: the chosen thermometer's temperature and its change in
  the last hour, humidity, dew point, water in the air, battery and signal,
  and its history chart for a range you choose. The button next to the
  range shows the chart large over the window, and Esc closes it.
- **Charts**: the pointer shows the same moment on all charts. As on the
  page, drag over a chart to zoom into a span, scroll to see more or less
  time around the pointer, and scroll sideways, hold Shift or drag with the
  middle button to move in time. A double-click steps back, and a click on a
  series under the charts hides it. The window also has fields for any span.

While one of its windows is open, the app has a Dock icon and is in
Command-Tab, so a window behind another app can be found again; with the
last one closed, it is back in the menu bar only.

## Air conditioners in the app

With a server that has `--aircon-url` set, an air conditioner's panel shows its state, the room and outside temperatures, and the energy it
used. It has the controls too: power, the target temperature, the mode and
the fan speed. A change is sent after a short pause, so a few presses become
one command, and the panel shows it as pending until the unit confirms it.

Who may change them follows the server's `--control`:

- `open`: anyone, the app included.
- `header`: the panel is view only until you press **Sign in…**. The
  server's sign-in page (oauth2-proxy and what stands behind it) opens in a
  sheet of the app. The app keeps the session and brings it back at the next
  start; **Sign out** forgets it. The sheet is a browser inside the app, so
  Safari's saved passwords and passkeys may not be offered there.
- `off`: view only.

## The floor plan in the app

**Edit plan** opens the app's own plan editor, in a window of its own. With
a server it opens the server's page in your browser instead, since the plan
lives in the server's config file there.

<img src="screenshots/mac-editor.png" width="880" alt="The Mac app's plan editor: the example flat with the living room picked and its corners shown, the outer walls around all rooms, thermometers with their readings; on the right the room's name, outside and name settings, and the list of thermometers to place">

- **Rooms.** **Draw room** and drag a rectangle, or **Add room** in the
  inspector. Drag a room to move it with its name and thermometers, drag
  its corners to shape it, and double-click a wall to add a corner. Delete
  removes the picked corner or room. With **Snap** on, corners stay on a
  grid and stick to the corners of other rooms. The inspector names the
  room, marks it as outside (a balcony or loggia) and turns its name.
- **Outer walls.** **Add outer walls** draws them along the outside edge of
  all rooms; for rooms with straight walls this is the exact outline of the
  flat. Click a wall to pick them, then drag corners or the whole outline,
  double-click a wall to add a corner. The heat map takes the outside
  temperature through these walls.
- **Thermometers.** The inspector lists every thermometer the app hears,
  with its reading, so warming one in your hand shows which it is. Name it,
  **Place** it, and drag it into its room.
- **Trace picture…** puts a picture of your floor plan under the rooms, to
  draw over it. Drag an empty spot to move it; the inspector sets its size
  and opacity. The picture stays on this Mac and is not part of the config.
- Without a plan, the editor starts with a simple flat and a guide of four
  steps above it. **Guide** in the toolbar shows or hides it.
- **Use this plan** (Command-S) keeps the plan and the names as the app's
  config file, after the same checks the server makes. Undo and Redo
  (Command-Z, Shift-Command-Z) step through the changes.
- The **Config** menu starts from a `config.json` you already have, such as
  a server's (**Open config…**, **Paste config**), or copies the whole
  config for a server's config file (**Copy config**): a plan kept in the
  app stays on this Mac.
- The app finds the thermometers by itself: they send their readings to
  everyone in range, with no pairing. Each goes by the four characters on
  its display. Not sure which one it is? Hold it in your hand: in a minute or
  so its row lights up in the list.
- A thermometer that was heard once stays in the list and on the plan, marked
  as offline while it is silent. Its **…** menu ignores it, if it is a
  neighbor's, or deletes it with its history. Ignored ones are neither shown
  nor recorded; the list at the bottom brings them back.
- Air conditioners in a server's config stay in the file and move with their
  rooms, but the editor does not show them: place them on the server's page.

Settings also has the appearance: System, Light or Dark. Building the app,
signing it and its files are described in [macos/README.md](../macos/README.md).
