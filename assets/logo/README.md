# slip logo

**The slip logo is the fired-to-clay S**, a revision of concept A (the
bracket S). It is a sibling of Kiln's B3 mark (`kiln/assets/logo/`): Kiln
bakes the code; slip reshapes it before it goes back in to be fired. Its
canonical files live here at the top level:

| File | Use |
| --- | --- |
| `slip-logo.svg` / `slip-logo-dark.svg` | mark + wordmark lockup |
| `slip-banner.svg` / `slip-banner-dark.svg` | lockup + tagline "SEMANTIC C++ REFACTORING IN RUST" (README header) |
| `slip-mark.svg` / `slip-mark-dark.svg` | square mark with the C++ plate (avatars, 64 px and up) |
| `slip-favicon.svg` / `slip-favicon-dark.svg` | square mark without the plate (favicon, 16-48 px) |
| `slip-social.svg` | 1280x640 repository social card (dark) |

The mark uses Kiln's 16-tooth steel gear ring, charcoal hub and bolted
`C++` plate unchanged, so the two read as a set. Inside is an S that
changes material halfway down. Its top is a hard, fired `<` in steel:
Kiln's template bracket, the code as it stands. Below the midline the
stroke softens into a bowl of wet clay (rust to terracotta) with a round
end and a drip. Slip is the liquid clay potters use to reshape and join
pieces before firing, so the S is a bracket being reworked: code made
malleable and shaped back into form, which is what refactoring is.

All files are self-contained SVG: no fonts, no `<text>`, no rasters, no
external references, no scripts. The wordmark uses Kiln's geometric
letterforms and lockup geometry. Its `s` turns from ink to clay at the
same midline as the mark, and the `i` carries a drop of slip where
Kiln's carries a flame. Each `-dark` file is tuned for dark backgrounds
(GitHub dark is `#0d1117`).

The exploration that led here is kept below (concept A's first version is
`concept-a/`): three first-round concepts
(`concept-a/`, `concept-b/`, `concept-c/`) and a rejected wet-clay
variant of A (`concept-a/variants/wet/`). Each has `slip-mark` and
`slip-logo`, each with a `-dark` version.

## Concept A: the bracket S (`concept-a/`, revised into the top-level set)

The S drawn as `<` over `>` sharing one spine, all in soft clay. The
revision keeps the bracket but makes the top half fired steel and only
the bottom half clay, so the mark shows the change instead of the material.

### Variant: wet clay (`concept-a/variants/wet/`, rejected)

Darker, more saturated wet terracotta, shaded like a rolled coil (lit
band, shadow along the underside, cool reflection on the lower edge, a
broken highlight) with a drip of slip under the top arm. It read as a 3D
render rather than a flat mark, so the flat round-1 treatment was kept.

## Concept B: the thrown S (`concept-b/`)

A smooth, heavy geometric S in clay on a wheel head (faint throwing
rings), with a drip of slip hanging from its upper terminal. The most
legible at small sizes, but it does not echo Kiln's bracket.

## Concept C: the brace vessel (`concept-c/`)

No letter: a pot on the wheel whose walls are `{` and `}`, a code block
being thrown into shape. The most literal pottery reading; the braces
are lost below about 48 px.

## Palette

| Role | Hex |
| --- | --- |
| Slip cream | `#fbf1e2`, `#f1d6ae` |
| Buff clay | `#ecc9a0`, `#e9be8f` |
| Terracotta | `#cf8456`, `#cf7b4b` |
| Fired-red shadow | `#a94f2b`, `#a5482a` |
| Damp hub light | `#7fb4d0` at 34 % |
| Tagline `C++` (light / dark) | `#b8602f` / `#e3a06c` |
| Tagline `RUST` (light / dark) | `#c2410c` / `#e8743b` (as Kiln) |
| Tile / charcoal | `#2b2f37` to `#121418` |
| Steel | `#eef1f5`, `#9aa3af`, `#4b525d` |
| Wordmark ink (light / dark) | `#1c1e24` / `#f4efe6` |

## Usage

- **README header:** `slip-banner.svg`, with `slip-banner-dark.svg` swapped
  in via `<picture>` + `prefers-color-scheme` (see the repository
  `README.md`). Display at about 480 px wide. Use `slip-logo*.svg` where the
  tagline would repeat nearby text.
- **Favicon / small icon (under 64 px):** `slip-favicon.svg`; the C++ plate
  is unreadable that small.
- **Avatar / app icon (64 px and up):** `slip-mark.svg`.
- **Social preview:** render `slip-social.svg` to PNG and upload it under
  *Settings → Social preview* (GitHub does not accept SVG there).
- Keep clear space of at least one gear tooth around the mark; do not
  recolour the clay gradients or set the wordmark in a font.

## Rendering PNGs

With `rsvg-convert` (Debian: `apt-get install librsvg2-bin`):

```sh
rsvg-convert -w 1024 -b white     slip-banner.svg      -o slip-banner.png
rsvg-convert -w 1024 -b '#0d1117' slip-banner-dark.svg -o slip-banner-dark.png
rsvg-convert -w 32 slip-favicon.svg -o favicon-32.png
rsvg-convert slip-social.svg -o slip-social.png   # 1280x640
```

Omit `-b` for a transparent background.
