# Fractal Atlas v2 · Tacit Visual Cartography

[Project plan](PLAN.md)

The protocol identifier is `fractal-atlas:v2`. A world seed and an ordered route through four map levels, plus an optional extra passphrase, derive a 256-bit value and its checksummed 24-word English BIP-39 encoding. The core and CLI run natively. The browser runs the same Rust core in WebAssembly and draws the maps with Canvas2D and procedural SVG.

## 1. Visual memory and decoy worlds

The atlas asks people to recognize places visually. Every landmark belongs to a family, and other landmarks on the same map share that family name. Permanent labels start off. Hovering over a landmark or enabling Family Labels displays its family name. The browser uses generic map breadcrumbs and route stop numbers, and keeps canonical indices out of the interface.

Each seed controls the fractal terrain, land positions, biome layout, visual traits, and lower-level map geometry. Every visit starts from a fresh camera orientation and location. A route demonstrated in one world yields a valid mnemonic for that world. An observer can still describe or record a route they see in the same world, and anyone who knows a seed can recreate its atlas. The security of a derived key depends on the unpredictability of its inputs. A stop has at most 16 bits of spatial choice. Three ordered stops have at most 48 bits. Predictable selections reduce those bounds. The 256-bit output length is an encoding property.

## 2. World generation

Trim the world seed, use `planet-mandelbrot` when it is empty, then normalize to Unicode NFC. All world domains use this normalized UTF-8 seed.

The SHA-256 counter-mode PRNG seeds each domain with `SHA-256(domain || 0x00 || seed_material)`. Counter blocks hash the initial seed followed by a little-endian 64-bit counter starting at zero. Rejection sampling and Fisher–Yates shuffles use integer arithmetic.

### L1 globe

`fractal-atlas:v2:lands` places 16 sites on the unit sphere. Each round tries uniformly distributed surface points and chooses a point by its distance to its nearest existing neighbor, with a minimum chord length of 0.51 (about 29.5°). The generation order assigns route indices. The same spherical Mandelbrot field used for rendering supplies continental, gradient, and frost scores. Those scores assign ocean, coast, polar, and volcanic biomes without a fixed equator. A seeded shuffle splits the remaining sites between desert and forest. The seed picks two biomes to receive four sites each. The other four biomes get two sites each. Each biome draws one orbital family per pair from its four-family catalog, for eight families with two lands each.

`fractal-atlas:v2:viewport` supplies the coefficients and orbit start for embedding three-dimensional surface coordinates in the complex Mandelbrot domain. An orthographic view evaluates visible surface points, shading elevation and adding an atmospheric rim and a graticule that turns with the sphere. Upright SVG silhouettes reach 44–56 CSS pixels across the globe's central area on desktop. They shrink with projected separation and fade near the horizon.

### L2 regions, L3 districts, and L4 scenes

Each map is a periodic torus. Points use `[0,1) × [0,1)` coordinates, with shortest wrapped distances in both axes. Best-candidate Poisson-disc sampling picks 16 sites with a minimum wrapped separation of 0.13 and a preference for seeded feature neighborhoods. Each map contains two cousins from each of the eight families for its scale and parent land biome. `fractal-atlas:v2:screen` shuffles the 16 slots using `salt || "|" || hex(parent_path)` as its seed material.

- **L2** embeds the two coordinate circles in the complex domain. Terrain, hillshading, contours, and biome details repeat in both directions. Roads and shipping lanes join nearby districts along their shortest wrapped displacement.
- **L3** takes one partial Lloyd step, preserving the minimum separation. Each cell starts in the lift bounded by its site's own copies. It is then clipped against the surrounding 3×3 images of all 15 other sites. The periodic cells carry clipped aerial art, procedural footprints, street borders, and upright emblems. Selecting a zone selects the region of its closest site on the torus.
- **L4** gives each scene a seeded periodic terrain and biome detail layer. Selecting an upright object toggles it in the current ordered route.

### Physical scales

| Level | Approximate view | Landmark subjects |
| --- | --- | --- |
| L1 · Orbit | 1,000 km | Top-down planetary landforms such as atoll chains, ice shelves, dunes, and calderas |
| L2 · Regional | 10 km | Regional terrain and major settlements such as glaciers, harbors, and villages |
| L3 · Parachute | 300 m | Individual structures, vehicles, groves, and courtyards |
| L4 · Ground | 2 m | Hiding spots among small wildlife, wood, shells, tools, and relics |

Each biome has four catalog families at Orbit and eight at each closer scale. Family IDs and SVG subject templates are exclusive to one level. Orbital relief and bathymetry give the macro-landforms a top-down geographic appearance.

### Visual DNA

Each landmark hashes `SHA-256("fractal-atlas:v2:dna" || UTF8(salt) || path)`. The path is four single-byte indices from the globe to the landmark, padded on the right with `0xff`. The all-`0xff` path derives the world palette. Within each family on a screen, three independent digest slices rank the two cousins to assign silhouette, palette slot, and detail. Every family has two separately drawn silhouettes. Palette slots differ by 180° before bounded per-landmark hue variation of up to 16°, and differ in lightness. The remaining fields control contour, tilt, reflection, proportions, and surrounding ground or water detail.

The frontend synthesizes SVGs with a 48×48 view box from these fields and places them on the canvas after image decoding. The Rust family definitions in `crates/atlas-core/src/visual.rs` are the v2 catalog.

### Parachute navigation

On entry to any map, or when the user chooses **Re-drop**, the browser samples a fresh presentation camera. On L1 it samples a uniform unit quaternion, giving a uniform orientation over SO(3), including roll. A trackball gesture composes three-dimensional rotations with that orientation. On L2–L4 it samples a uniform torus position and an independent uniform screen rotation. Dragging pans in screen coordinates and wraps both torus axes. The map turns under the SVGs, which remain upright on the screen. A pointer gesture is a drag once it moves more than six CSS pixels. A shorter gesture can select the landmark drawn beneath it.

Only the normalized world seed, selected indices in route order, and optional passphrase enter key derivation. A new camera preserves the mnemonic for an existing canonical route. This rebalance changes the landmarks and placements learned in earlier previews. Saved canonical routes containing an orbital index above 15 fall outside the new bounds.

## 3. Canonical encoding and key derivation

Canonical routes serialize each stop in selection order, with two zero-padded decimal digits per level. All four levels use the range 00–15. Encode the normalized seed bytes as lowercase hex. A route must include at least one stop.

```text
fractal-atlas:v2|u=<hex(UTF8(salt))>|r=<rr.dd.bb.oo>[><rr.dd.bb.oo>...]
```

1. The Argon2id v0x13 password is `UTF8(canonical) || 0x00 || UTF8(NFC(extra_passphrase))`. The salt is `SHA-256("fractal-atlas:v2:salt|" || UTF8(salt))`. Parameters are `m=65536 KiB, t=3, p=1`, with 32 bytes of output.
2. HKDF-SHA256 uses the Argon2id output as input keying material and the default zero salt. The info string `fractal-atlas:v2:raw-entropy-256` expands to 32 bytes. Standard BIP-39 encoding adds an 8-bit checksum and maps the resulting 264 bits to 24 English words. The mnemonic and the raw hex encode the same entropy.
3. HKDF info `fractal-atlas:v2:memory-test` expands to a separate 32-byte key for the browser's in-memory route recall exercise. The exercise keeps a SHA-256 key check and a masked note in the current page. Reloading the page clears the exercise.

`test-vectors/v2.json` records the canonical string, Argon2id output, entropy, mnemonic, and memory-test key for four cases. These include two visually related anchors in the same scene, the same route indices in a different world, and an ordered three-stop route with Unicode inputs. The CLI generates and verifies the vectors, and native tests check both the file bytes and the mnemonic checksum.

## 4. Workspace

- `crates/atlas-core` owns the deterministic world, geometry, and derivation.
- `crates/atlas-cli` derives keys offline and verifies the v2 vectors.
- `crates/atlas-web` owns the Rust browser UI, Canvas2D renderer, and procedural SVG renderer. Trunk emits the loader and the WASM bundle to `dist/`.
