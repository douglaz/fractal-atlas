# Fractal Atlas v2 · Tacit Visual Cartography

[Open Fractal Atlas on GitHub Pages](https://douglaz.github.io/fractal-atlas/)

Fractal Atlas derives keys from a route you remember by sight. The world seed reshapes every level, starting with the globe's fractal terrain, land positions, and biome layout. Each map has 16 landmarks across eight families. The two cousins in a family share a label and have separately drawn silhouettes and contrasting palettes.

Every dive moves through four physical scales. **Orbit** shows 16 large, widely spaced planetary landforms such as atolls and canyon rifts. **Regional** maps show features such as harbors and settlements. **Parachute** maps show individual buildings, vehicles, and groves. **Ground** reveals hiding spots among shells, tools, wildlife, and other close-up objects. Each scale has its own landmark families.

The browser starts with labels off. Hover or enable **Family Labels** to see names shared by several landmarks. Follow a route to Level 4 and select one or more objects in order. **Lock & Test** lets you practice recalling the route in the current browser session. A decoy world produces valid recovery words for its own route. Each stop has up to 16 bits of spatial choice, or 48 bits for three stops. Argon2id uses 64 MiB, three iterations, and one lane. The unpredictability of your route, world seed, and optional extra passphrase determines how hard the resulting key is to guess.

Drag the globe to spin it in any direction. The three closer maps wrap seamlessly in both directions, so you can keep dragging through terrain, roads, and districts. Landmarks stay upright as you move. Every map visit starts at a random position and rotation. Use **Re-drop** to practice recognizing landmarks from another view. Camera movement leaves your selected route and its mnemonic intact.

[Technical specification](SPEC.md)

## Build and verify

- `atlas-core` generates the atlas and derives a 24-word BIP-39 mnemonic from 256-bit output using Argon2id and HKDF-SHA256.
- `atlas-cli` derives keys offline and checks [the v2 conformance vectors](test-vectors/v2.json).
- `atlas-web` renders the maps with Rust, WebAssembly, Canvas2D, and procedural SVG.

```bash
cargo test --release
cargo run --release -p atlas-cli -- verify-vectors
cargo run --release -p atlas-cli -- derive --universe home --route 3.2.5.7
```

Install the `wasm32-unknown-unknown` target, Trunk, and a `wasm-bindgen-cli` matching the version pinned in `crates/atlas-web/Cargo.toml`. From `crates/atlas-web`, run `trunk serve` for local development or `trunk build --release` to build into the workspace's `dist/`.
