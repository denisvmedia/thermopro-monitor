# Parity between the web page and the macOS app

The page (`web/index.html`) and the macOS app draw the same things, but
in different code: JavaScript in the page, the Rust core
(`core/src/view.rs`) under the app's native drawing. These tests keep the
two the same.

Both sides turn the same input into a **scene**: a plain JSON description
of what is shown. That covers the rooms and their comfort, the tips, the weather outside, the heat map at a grid of points,
the pins with their texts and colors, the air conditioners, the tiles
above the plan, the legend, the timeline under the plan, and the selected
room's panel and chart. The page builds it with `thermopro.scene()`, and
the core builds it with `view::scene`.

## Fixtures

Each folder in `fixtures/` is one case:

- `api/*.json`: what the API answers: `config`, `sensors`, `timeline`,
  `ac`, `history` (the selected room's sensor), and `weather` with the
  forecast and the card that the core made of it.
- `view.json`: what the person chose: `layer` (`t` or `h`), `idx` (the
  slider position; leave it out for "now"), `sel` (the room), and
  `layout` (a layout drawn in the browser and not yet in the config).
- `scene.json`: the scene the page built. This is the reference.

The readings are made up, recorded from the demo of the README pictures.

## Running

```sh
node parity/web.mjs                         # the page against scene.json (needs Chrome and Node 22+)
cargo test -p thermopro-core --test parity  # the Rust core against scene.json
```

CI runs both.

## Changing what the page shows

1. Change the page. If the change shows up in the scene, run
   `node parity/web.mjs --update` and look at the diff of `scene.json`.
2. Make the same change in `core/src/view.rs` until the Rust test passes.
3. If the scene format changes, change both builders and this file.

The weather is not computed twice: the page gets the finished card from
`/api/weather`. After a change of its rules, run
`PARITY_WEATHER=1 cargo test -p thermopro-core --test parity` to write the card
into the fixtures' `api/weather.json`, then step 1.

For a new case, add a folder with `api/` and `view.json`, then run
`--update` to write its `scene.json`.

Texts and numbers follow JavaScript exactly: `toFixed` rounding,
`Math.round`, and how numbers turn into text. `view.rs` has helpers for
that (`to_fixed`, `js_round`, `js_num`). Use them. Rust's own rounding
differs in some cases.
