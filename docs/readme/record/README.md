# How the pictures in the README are made

A made-up home with nine sensors, two air conditioners and its own weather. Two
days of history are computed, so nothing here comes from a real home.

You need Rust, Python 3, Node 22, Chrome, and `img2webp` and `cwebp` from
libwebp (`brew install webp`).

```sh
cargo build --locked
docs/readme/record/serve.sh                       # keep it running
node docs/readme/record/record.mjs docs/readme    # in a second terminal
```

`record.mjs` opens the page in headless Chrome, moves the pointer, clicks, and
saves:

| | |
|---|---|
| `hero.webp` | The whole page: a day on the slider, the outside, the tips, the humidity |
| `wear.webp` | The card about the outside in eight weathers |
| `outfits.png`, `plan.png`, `phone.png` | Stills. `cwebp -q 90 plan.png -o plan.webp` makes them small |

Name one or more of them to record only these: `record.mjs docs/readme wear`.

- Dinner in this home is at 19:00. Set the same time zone for both commands so
  that it is about 19:00 there now: `TZ=Etc/GMT-6 docs/readme/record/serve.sh`,
  and `HOME_TZ=Etc/GMT-6` for `record.mjs`. The sign is the other way around in
  these names: `Etc/GMT-6` is six hours ahead of UTC.
- Encoding the long animation needs a few minutes. `FRAMES=folder` keeps the
  single pictures and the arguments for `img2webp` instead.
- The other apps can read the same home: their server is
  `http://127.0.0.1:18110`.
