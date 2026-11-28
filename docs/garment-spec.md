# Garment spec: the model describes, FashionCraft builds

`garment_spec` (`src/garment_spec.rs`) turns a short description of a garment into a sewn,
placed and simulated pattern in one tool call. A model reads the description off a photo or a
request; the compiler drafts every piece from the avatar's own measurements with pattern-making
transformations, so the model never places a point by coordinates. Afterwards the model makes two
or three corrections at most, from the check and a screenshot.

It replaces the old way of making a garment from a photo: draft the nearest base, then sculpt it
point by point. On a red gown from a reference photo that took 129 steps, 4.58 M input tokens and
18 minutes of model time, and still lacked the cowl, the ruching and the fit.

## The spec

Every field is optional; a spec says only what it knows.

| Field | Values | Default |
|---|---|---|
| `kind` | `dress`, `top`, `skirt` | `dress` |
| `silhouette` | `fitted` (close, straight skirt), `a_line`, `fit_and_flare` (full skirt), `shift` (loose) | `a_line` |
| `length` | tops: `crop`, `waist`, `hip`; dresses and skirts: `mini`, `knee`, `midi`, `ankle`, `floor` | `hip` for tops, `knee` otherwise |
| `length_cm` | instead of `length`: the skirt from the waist down, or a top from the shoulder | |
| `neckline` | `round`, `scoop`, `v`, `square`, `sweetheart`, `cowl`, `boat`, `straight` | `round` |
| `neckline_depth_cm` | how far it drops below its ends; a cowl: how far its folds fall | by neckline and straps |
| `straps` | `sleeveless`, `wide_straps`, `spaghetti`, `halter`, `strapless`, `short_sleeves`, `long_sleeves` | `sleeveless` |
| `bodice` | `plain`, `darts`, `ruched`, `crossed`, `gathered` | `darts` (`plain` for a shift) |
| `ruching` | a ruched or crossed front's length over the back's, gathered into the side seams, 1 to 2.5 | 1.5 ruched; crossed fronts are not gathered unless it is given |
| `skirt` | `plain`, `gathered`, `high_low`, `tiers`, `ruffle_hem` | `plain` |
| `tiers` | 2 to 4 | 3 |
| `high_low_cm` | how much shorter the front is at the centre | 35 % of the skirt below the hip |
| `slit` | `{position, height_cm}`: `left`, `right` (side seams), `front`, `back`, `front_left`, `front_right` (over a leg); the wearer's side | |
| `closure` | `none`, `back_zip`, `side_zip`, `front_buttons` (drawn closed) | `none` |
| `fabric` | a preset (`cotton`, `jersey`, `wool`, `denim`, `leather`, `silk`, `linen`, `nylon`, `stretch`); satin, charmeuse, chiffon, crepe, georgette and organza are cut from silk, a knit from jersey | light woven cotton |
| `color_rgb` | `[r, g, b]` | off-white |

The tool also takes `mode` (`add` or `replace`), as `draft_garment` does.

## What the compiler does

A dress is a bodice and a skirt joined at the waist; a top is the bodice carried down to its
length; a skirt is the skirt alone, its waist a little under the body's so it stays up.

- **Bodice block.** Bust and waist girths, the shoulder line (the shoulder joints and 9 cm), the
  underarm, the bust and waist heights and the torso's girth every 2 cm all come from the avatar
  (`Body::measure`). Ease: 8 cm at the bust (3 cm strapless, 10 cm for a shift), 3 cm at the
  waist. The difference between bust and waist is taken in at the side seams, up to 2.5 cm a
  quarter, and the rest by a waist dart in each quarter, front at the bust point, back halfway to
  the side. The darts are cut into the
  waist line and sewn shut, so the bodice's waist is exactly as long as the skirt's.
- **Necklines.** Each half is one cubic curve from the centre to the neck point (or a strap's
  root); `square` has a corner. A `cowl` is the front's neckline raised into an arc above its
  ends, so the edge between the straps is longer than the body under it and falls forward; the
  front is cut on the bias (45°). This is the extra length at the centre front that slashing and
  spreading gives, drawn directly. It falls as one deep fold, not yet the two or three nested
  folds of a real cowl (spreading the straps' roots apart instead left the neckline flat).
- **Straps.** `spaghetti` (2 cm) and `halter` (3 cm, at the neck) straps are cut on the bodice
  and sewn front to back at the shoulder line. `sleeveless` keeps the block's shoulders, and
  `wide_straps` narrows them to 6.5 cm. Sleeves are set in as `draft_garment`'s shirt sets them:
  a cap eased into the armhole and wrapped round the arm to start. Long sleeves stop just above
  the elbow for now (the answer says so): a straight tube runs into a bent forearm, and a sleeve
  in two parts seamed at the elbow did not close on the mannequin.
- **Strapless.** The edge runs 7 cm above the bust and closes a centimetre under the body's girth
  there (a tenth under it for a knit); the side seam curves out over the bust. A strapless top
  cut short closes the same way at its hem.
- **Ruched and crossed.** A ruched front is made `ruching` times longer between the underarm and
  the waist and gathered into the side seams (eased seams), so the extra length falls in
  horizontal folds. Crossed fronts run from each shoulder across to the opposite waist, the
  wearer's left one over the other on an outer layer; the one beneath is tacked to it all along
  the waist, out to both side seams, and only the one over is sewn to the skirt. They are
  gathered at the sides only when `ruching` is given (gathered crossed fronts tangled on the
  mannequin). A `gathered` bodice is wider at the waist and gathered into the waist seam.
- **Skirt block.** Waist, hip (from the hip girth with ease) and hem. The hem widens with the
  silhouette (none for fitted and shift, 18 % of the length below the hip for A-line, 45 % for
  fit-and-flare), and never less than what passes round the legs as the avatar stands (the
  answer says when it was widened). `gathered` makes the skirt 1.6 times the waist, gathered into
  it; a gathered skirt on its own is 1.4 times and hangs from an interfaced waistband 4 cm deep.
  `high_low` curves the hem: the back keeps the length asked, the sides rise 45 % of
  `high_low_cm`, the front centre all of it. `tiers` splits the length into tiers, each 1.4 times
  as wide as the one above and gathered onto it; `ruffle_hem` hangs an 18 cm ruffle 1.8 times
  as full.
- **Slits.** A seam left unsewn from the hem up. On the side seams the seam is split at the
  slit's height; at the front, the back or over a leg the skirt piece is cut there and sewn above
  the slit only.
- **Placement.** Fronts start flat 38 cm in front of the body's axis, backs 15 cm behind it (clear
  of the mannequin's toes and heels); a bodice with spaghetti or halter straps starts 3 cm clear of
  the torso instead, measured from the avatar, so the strap pair reaches over the shoulder as it
  closes (from further out, a 161 cm avatar's straps met beside her arms); outer layers 1.2 cm
  further out, a skirt a centimetre below
  its bodice and the two sides of a cut half a centimetre apart, so nothing starts touching; the
  seams pull them together when the simulation runs. The seams are twice as stiff as a new seam
  (the shoulders four times): the whole garment hangs from them at once, and at the default a few
  millimetres stayed open where seams meet.

Right and left in piece and segment names are the pattern's as seen from the front, as in every
drafted base: the wearer's left side seam is `side-right`. The spec's slit side is the wearer's.

## Bench

`cargo run --release --bin spec-bench -- --gpu` builds every spec in
`evals/garment-specs/bench.json` on the mannequin, simulates it without a window until the cloth
is at rest (the check's thresholds) or 10 simulated seconds (`--seconds`), and checks it as
`check_garment` does. It writes `report.md`, `report.json`, each pattern as an SVG and each
drape as an OBJ to `output/spec-bench`.

On 2026-11-28 (1.75 m mannequin, GPU, at most 25 simulated seconds) all 23 were simulated, 22
came to rest, 18 passed the check, and 277 of 278 seams closed. Wall time was 6–71 s a garment,
13.5 s median.

| Spec | Seams closed | Widest gap, mm | At rest, s | Strain spots | Wall, s | Check |
|---|---|---|---|---|---|---|
| dress-default | 14/14 | 2.9 | 5.0 | 2 | 12.6 | ok |
| sheath-square-midi | 14/14 | 2.3 | 3.75 | 1 | 10.3 | ok |
| slip-v-midi | 10/10 | 2.4 | 4.75 | 0 | 13.6 | ok |
| cowl-slip-knee | 10/10 | 2.5 | no | 0 | 64.4 | still moving at 25 s (4 cm/s): its raised cowl starts close to the neck |
| strapless-sweetheart-flare | 12/12 | 3.5 | 4.0 | 2 | 10.8 | ok |
| halter-v-ankle | 14/14 | 2.3 | 4.5 | 0 | 13.2 | ok |
| boat-shift | 7/8 | 6.6 | 7.0 | 0 | 18.9 | one side seam 7 mm open |
| short-sleeve-a-line | 20/20 | 3.8 | 6.25 | 4 | 17.9 | 13 % strain under the arm |
| long-sleeve-flare-ankle | 20/20 | 2.5 | 4.75 | 3 | 13.5 | 11 % strain under the arm (sleeves to the elbow) |
| tiered-sundress | 22/22 | 3.3 | 8.0 | 0 | 19.8 | ok |
| ruffle-hem-scoop | 18/18 | 3.3 | 5.5 | 1 | 13.9 | ok |
| high-low-v | 14/14 | 2.5 | 6.75 | 0 | 20.2 | ok |
| dirndl-sweetheart | 12/12 | 2.8 | 5.5 | 1 | 17.3 | ok |
| wrap-dress | 16/16 | 5.3 | 7.0 | 5 | 21.4 | ok |
| side-slit-gown | 14/14 | 2.3 | 5.0 | 0 | 13.1 | ok |
| red-gown | 11/11 | 3.5 | 23.5 | 0 | 70.8 | ok |
| top-cami | 6/6 | 2.2 | 2.5 | 0 | 5.9 | ok |
| top-crop-ruched-bandeau | 2/2 | 0.5 | 4.75 | 2 | 10.8 | slides 9 cm down, 18 % strain at the hem |
| top-tee | 12/12 | 2.5 | 4.25 | 3 | 12.1 | ok |
| skirt-pencil-back-slit | 5/5 | 0.8 | 4.0 | 0 | 8.6 | ok |
| skirt-a-line-midi | 4/4 | 1.3 | 3.5 | 0 | 7.9 | ok |
| skirt-tiered-ankle | 12/12 | 3.9 | 6.25 | 1 | 17.0 | ok |
| skirt-gathered-mini | 8/8 | 4.0 | 3.25 | 0 | 6.8 | ok |

Strain spots count small spots too; the check fails only on spots over 1 % of a piece or past
twice the limit. The first run of the same bench, before the fixes in this change, simulated 18
of 23 and passed 4.

## End to end: the red gown

The red gown's photo (an AI-made reference: cowl neck, spaghetti straps, a ruched waist, a high
slit over the left leg, floor length, red satin) was attached to "Haz este vestido" in a
development window whose Assistant talked to a scripted stand-in for the Messages API. The script
is what a model does with this tool: one `garment_spec` call with the spec read off the photo
(floor length, cowl, spaghetti straps, ruched bodice, a 70 cm slit over the left leg, back zip,
satin, its red), one `simulate` because the check said the cloth was still moving, one
`screenshot`, and a closing message.

| | Before (real model, draft and sculpt) | garment_spec (scripted stand-in) |
|---|---|---|
| Requests | 129 | 4 |
| Input tokens | 4.58 M (10 % cached) | about 42 k, estimated (characters / 4, images w·h / 750) |
| Output tokens | about 72 k | a few hundred |
| Model time | 18 min | none (scripted); the window's own time was about 65 s |
| Cowl, ruching, slit, fit | missing | built: a cowl falling in one fold, gathers at the sides, the slit, a fitted bodice |

The stand-in's tokens are estimates from the requests FashionCraft sent, not a provider's bill.
The development build simulates several times slower than a release build, so after its two 30 s
waits the cloth was still settling (13 cm/s on average); headless in release the same gown comes
to rest after 15.8 simulated seconds. The window's check, which also measures pressure on the
body, still listed tight spots at the bust and the waist (4–8 kPa) and the skirt's waist stretched
12–15 % by the floor-length skirt: the corrections a model would make next.

### With a real model

The same photo and request ("Make this dress for her.", then "Keep going — do what you think is
best.") on Claude Code, in the photo-to-dress demo with the library's first avatar (161 cm):
43 tool calls against 129, 8.4 min of model time against 18, 1.05 M input tokens against 4.58 M
(33 % cached against 10 %), about $6.4 against $34.6. The model's first call was garment_spec
with a spec close to the photo (floor length, cowl, spaghetti straps, ruched bodice, a 70 cm
slit on the left, satin, red). That run found three faults, fixed since: the slit's field was
misnamed once (`side`); a cowl's depth also lowered the back past this body's waist; and the
spaghetti straps, sewn from too far out, closed beside the arms so the dress slid down (the model
switched to wide straps). Still wrong at its end: the cowl stands up the neck instead of falling
in folds, the waist seam sits under the bust, and in the window the cloth never quite settled.
A request in words alone (a midi A-line dress, V neck, short sleeves) was one garment_spec call
and 27 calls in all, $3.0; the model then raised the armholes 4 cm and eased the waist darts on
that shorter body.

## Sources and provenance

Clean room: no commercial garment software, nor its files, formats or manuals, was used. The open projects
below were read for ideas; no code or data was copied from any of them.

| Project | Licence | What was taken |
|---|---|---|
| [GarmentCode](https://github.com/maria-korosteleva/GarmentCode) (ETH Zürich) | MIT | Ideas only: describing a garment as a few design parameters over parametric components (neckline types, skirt types, slits by height, tiers). Its own parameter names and values were not copied. Its dataset (GarmentCodeData) states no licence: not used. |
| [ChatGarment](https://github.com/biansy000/ChatGarment) | Apache-2.0 (code); weights and data state none | Ideas only: a vision-language model fills a structured garment description that a program then builds and simulates. |
| [FreeSewing](https://github.com/freesewing/freesewing) | MIT (code); designs and docs state none | Nothing. Its blocks (Bella for darts, Diana for a draped neck) were read about but their drafting code was not read. |

The drafting itself (blocks with ease, darts from the bust–waist difference, slash and spread for
a cowl, ease-gathered seams for ruching) is textbook pattern making.
