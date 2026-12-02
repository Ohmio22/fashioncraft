# Headless pattern-to-garment pipeline (MCP)

`fashioncraft-pipeline` turns a 2D sewing pattern into a 3D garment without opening a window
and without a GPU. It reads DXF-AAMA or DXF-ASTM, lays the pieces around an avatar, sews them,
drapes them with the CPU solver (VBD with OGC contact and friction) and writes OBJ, FBX, glTF,
DXF-AAMA, an SVG pattern sheet, a turnaround PNG and the FashionCraft project.

It complements the studio's own MCP server (`fashioncraft-cli mcp`, see [agents](agents.md)),
which drives the open window. The pipeline is for batch work, render or build machines, checking
a pattern before it goes to another garment tool, and agents that work without a screen.

Code: `src/pipeline.rs`; binary: `src/bin/fashioncraft-pipeline.rs`; tests: `tests/pipeline.rs`.

## Build and connect

```sh
cargo build --release --locked --no-default-features --bin fashioncraft-pipeline
```

`--no-default-features` leaves out the studio (eframe, wgpu): the binary needs no graphics
driver. An MCP client entry, for example in Claude Desktop (`claude_desktop_config.json`) or
Claude Code (`.mcp.json`):

```json
{"mcpServers": {"fashioncraft-pipeline": {
  "command": "C:/Tools/FashionCraft/fashioncraft-pipeline.exe", "args": ["mcp"]}}}
```

Without `avatar`, `import_pattern` uses the bundled MakeHuman mannequin: it is looked for in
`FASHIONCRAFT_AVATAR`, then in `assets/makehuman/mannequin.obj` beside the executable, then in
the source tree the binary was built from.

Every tool can also run once from a shell, which is how batch scripts use it:

```sh
fashioncraft-pipeline call inspect_pattern '{"file": "/work/kirtle.dxf"}'
fashioncraft-pipeline call drape - < drape-args.json
```

## The tools, in order

| Tool | What it does |
|---|---|
| `pipeline_guide` | The order below, for the agent. |
| `inspect_pattern` | Dialect, units, pieces (size, quantity right/left, fold line, grain, notches, internal lines), what would not be imported, the `.rul` beside it. Changes nothing. |
| `import_pattern` | A fitting project from the pattern and an avatar OBJ. Pieces cut on the fold are unfolded; pieces cut as a left/right pair get their mirrored partner, named `_R` and `_L`. `avatar_units` (`m`, `cm`, `mm`) and `avatar_z_up` convert the avatar to metres and Y up beside the project; a body that is not 0.5-2.6 m tall is refused with a hint. Lists every piece's edges with their lengths. |
| `describe_project` | Pieces, edges (length, sewn or not), seams, fabric, whether it is draped. |
| `list_anchors` | The avatar's arrangement points. |
| `arrange` | Lays pieces round the body on arrangement points, wrapped with clearance. Pieces not listed get an anchor guessed from their name. |
| `sew` | `mode=auto` pairs unsewn edges of equal length that face each other round the body; `seams=[{a:{piece,edge}, b:{piece,edge}, reverse?, ease?}]` sews named edges (the direction is taken from the layout when `reverse` is absent). Always returns the unsewn edges whose lengths still match (`unsewn_candidates`), same-named first. |
| `audit_sewing` | Per seam: PASS, WARNING (lengths differ by more than `tolerance_mm`, default 6, without declared ease) or FAIL (invalid reference); and every unsewn edge. |
| `drape` | CPU simulation on the avatar; keeps the result in the project. Reports the largest gap per seam, contacts and time. `reset` starts again from the arrangement. |
| `preview` | A turnaround sheet (4 or 8 views) of the garment on the avatar, one colour per piece, `hide_avatar` for the garment alone. |
| `export` | `obj` (cm by default, Y up, seams welded), `fbx` (cm), `glb` (m), `dxf_aama` / `dxf_astm` (+ `.rul` when graded), `svg`, `project`. |

Every tool reads and writes the project JSON named in `project` (absolute paths only), so a
step can be repeated, inspected or opened in the studio at any point.

### Anchors from names

`arrange` guesses an arrangement point from each piece's name, in English and Spanish:

| Name contains | Anchor |
|---|---|
| sleeve, manga, arm | upper arm, left unless the name says right (`right`, `der`, `_R`) |
| cuff, puño | forearm |
| hose, calza, leg, pernera, trouser, pant | thigh, front or back |
| collar, cuello, hood, capucha | neck, front or back |
| front, delantero, frente, pecho, CF | torso front (`_L`/`_R`: front left/right) |
| back, espalda, trasero, CB | torso back (`_L`/`_R`: back left/right) |
| side, costado, lateral, gusset | torso side |
| skirt, falda, gore, nesga, hem, peplum | lower torso |
| yoke, canesú, bodice, corpiño, shoulder | upper torso |

Pieces whose name says none of these are reported in `not_placed`; give them an anchor in
`placements`. `flip` turns a piece over when it faces the wrong way.

### What automatic sewing leaves

Automatic sewing keeps an edge pair open when the body fills the gap between the two edges, so a
hem is not sewn shut. Shoulders laid over the body look the same to it, so after `mode=auto` the
shoulders (and other seams over the body) usually remain in `unsewn_candidates`: sew them by
name. A pattern from a pattern-CAD tool numbers each piece's outline `edge_1`, `edge_2`… in
outline order; `describe_project` gives their lengths, and pieces that are mirrors or grades of
one another keep the same numbers.

## Measured

`tests/pipeline.rs` runs the whole path: the drafted T-shirt written as DXF-AAMA (2 pieces,
14 edges each, no seams and no placement in the file), read back, arranged (front and back
guessed from the names), sewn (2 sides automatically, 6 more by name), audited (0 flagged),
draped and exported to every format. With a 40 mm mesh (1,013 vertices, 1,815 triangles) the
pieces start 650 mm apart; after 1 s of simulated time (60 steps, 2 threads) the largest seam gap
is 7.8 mm, 10 s of wall time on a 4-core cloud VM; after 4 s, 6.6 mm. The OBJ spans the tunic in
centimetres.

## Limits

- The drape is a preview and a check of the pattern: no pins, tacks, layers, fold angles,
  shrinkage, pressing or animation. Final cloth goes through the studio or another garment tool.
- Seams come only from automatic pairing or from names; DXF-AAMA files carry no seams.
- Internal lines, notches and grain come in with the pieces but are not sewn or folded.
- The preview is flat shaded with no textures; it shows placement, sewing and silhouette.
- Pieces lie on the avatar's arrangement points, which are estimated from its shape when it
  ships no `arrangement.json`; an unusual body (A-pose versus T-pose, a seated pose) may need
  explicit placements.
