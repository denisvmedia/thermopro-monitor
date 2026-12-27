# Weather outside and what to wear

With a weather service HeatPlan shows how it is outside and what to wear for
the next ten hours. A click or a tap on the **Outside** tile opens the card. It
works without a thermometer too: the tile then has the temperature from the
forecast.

HeatPlan has no weather service of its own and asks none until you add one.

## Add a service

**In the apps:** Settings, **Weather**. Enter the address of the service and the
coordinates of your home, such as `59.91, 10.75`. A map app can copy them.
HeatPlan asks the service once and keeps the address only if it understands the
answer. **Turn off** removes both.

An app that reads a server can have an address too. It then asks the service
itself, and the address works only on that device. Without one the app shows the
weather of the server.

**On a server:** add this to the config file and restart the server. The page
and all apps that read this server then show the weather.

```json
"weather": {
  "url": "https://weather.example/forecast",
  "latitude": 59.91,
  "longitude": 10.75
}
```

The server does not give out the address or the coordinates. Its page and its
API have only the forecast. **Copy config** on the page leaves this section out
too, so keep it when you paste a new plan into the file.

> By adding the address of a service you confirm that you have the right to use
> it and that you agree to its terms. HeatPlan does not provide the service.

The service gets the coordinates, rounded to two decimals (about 1 km), and the
IP address of the device or the server that asks. HeatPlan asks only while
somebody looks at the plan, and not again before the service says that it has a
new forecast: at the earliest after 10 minutes.

## Services it understands

HeatPlan recognizes the format by the answer. What it adds to a request follows
from the end of the address:

| Format | The address ends with | Added to it |
| --- | --- | --- |
| [Locationforecast 2.0](https://api.met.no/weatherapi/locationforecast/2.0/documentation) of MET Norway | anything else, such as `/complete` | the place |
| [Open-Meteo](https://open-meteo.com/en/docs) | `/forecast` | the place, the values and the units |
| [Bright Sky](https://brightsky.dev/docs/), data of the DWD | `/weather` | the place and the dates |

The documentation of each service has its address and its terms. Other
parameters in the address stay, such as a key. A proxy or a server of your own
works too if it answers in one of these formats. If the place belongs somewhere
else in its address, write `{lat}` and `{lon}` there:
`https://weather.example/{lat}/{lon}/complete`.

`complete` of MET Norway has gusts, the UV index and the chance of rain;
`compact` leaves them out. Bright Sky has no UV index.

## The card

| Value | Fine | A little off | Bad |
| --- | --- | --- | --- |
| Feels like | 5 to 27 °C | from -10 °C, up to 34 °C | below -10 °C, above 34 °C |
| Gusts | below 10 m/s | from 10 m/s | from 17 m/s |
| Rain or snow | below 0.2 mm/h | from 0.2 mm/h | from 4 mm/h |
| UV index | below 3 | from 3 | from 7.5 |

**Feels like** is the apparent temperature in the shade: it counts the humidity
and the wind.

The temperature and the humidity are from your sensors in rooms marked
**Outside** if they are within 3 °C of the forecast. A closed balcony or one in
the sun is often warmer than the street, so a sensor that is further off does
not count, and the card says so.

## The clothes

The first advice follows the lowest "feels like" of the next three hours. Then:

- **Take a warmer layer** if it gets at least 5 °C colder within ten hours, and
  **Dress in layers** if it gets at least 8 °C warmer.
- **An umbrella** for rain that is at least 35% likely, or **A raincoat** with
  gusts from 11 m/s. **Waterproof shoes** for snow.
- **Shoes with a good grip** when it rains and the temperature is at most
  0.5 °C then or later.
- **Sunscreen and sunglasses** from a UV index of 3.
- **Thunderstorms** and **Strong wind** (gusts from 17 m/s) are warnings.

Above the advice a picture shows a girl and a boy dressed like this: in one of
seven outfits, with an umbrella or in raincoats, and with sunglasses. From
2 °C down the winter coats stay in rain and wind, because a raincoat alone is
too thin. The pictures are in `core/figures`, and `figure` in
`core/src/clothes.rs` chooses one.

The rules are in `core/src/clothes.rs` and `core/src/view/outdoor.rs`. They are
general advice. Follow the warnings of your weather authority.
