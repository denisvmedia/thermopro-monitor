# HeatPlan on an iPhone and iPad

HeatPlan for iOS and iPadOS 17 or later has the same plan, timeline, charts
and plan editor, made for fingers. It is in `ios/` and shares the Rust core
and most of the SwiftUI code (`apple/Shared/`) with the Mac app.

| The plan | What to wear | One room | On an iPad |
| --- | --- | --- | --- |
| <img src="screenshots/ios-phone.png" alt="The iPhone app: the plan as a heat map with a face on every room, the last day under it, then the averages and the list of thermometers" width="200"> | <img src="screenshots/ios-outside.png" alt="The card about the outside on the iPhone: what it feels like, gusts, rain and UV, and a girl and a boy in winter coats under an umbrella" width="200"> | <img src="screenshots/ios-room.png" alt="The kitchen on the iPhone: stuffy, with the advice to open a window, its temperature and humidity, dew point, water in air, battery and signal" width="200"> | <img src="screenshots/ios-pad.png" alt="The iPad app: the plan large, with the timeline and the list of rooms under it" width="260"> |

- A tap on a room's face opens how it feels and
  [what to do](comfort.md). The bulb collects the tips of all rooms. With a
  weather service, a tap on **Outside** opens [what to wear](weather.md).
- It listens to the thermometers over the device's own Bluetooth, with no
  server and no account. iOS lets it hear them **only while the app is open**.
  When you open it, it reads the time in between from the thermometers that
  remember it, see [Missed time](missed-time.md).
- A plan drawn on the Mac opens on the phone: send the config file with
  AirDrop or Files, then Settings, **Open a plan**. It works the other way
  too.
- Settings, **Advanced** can point it to a server instead, as in the Mac app.
  The history then has no gaps, and air conditioners appear if the server has
  them.
- The temperatures are in °C or °F, as the region of the device has it, or as
  chosen in Settings. Settings also saves the whole history as a **CSV file**.
  The Mac app has both too.
- The app is free for up to four thermometers. One purchase opens the rest:
  more thermometers, widgets, the CSV file and a server. The same purchase
  opens the full version of the Mac app.
- **Widgets** show one room, the plan, or inside and outside on the lock
  screen. They always say when the reading was heard: over Bluetooth new ones
  come only while the app is open. With a server the widgets ask it
  themselves, about every half hour.
- **Look at an example** on the first screen shows a made-up home, for a look
  without thermometers.

[ios-release.md](ios-release.md) tells how to run it on your own
iPhone and how it is released. [privacy.md](privacy.md) is the
privacy policy of both apps.
