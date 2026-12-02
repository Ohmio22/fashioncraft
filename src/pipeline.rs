//! A headless pattern-to-garment pipeline for scripts and MCP clients, entirely on the CPU.
//!
//! `fashioncraft-pipeline mcp` serves these tools without a window: read a DXF-AAMA/ASTM
//! pattern, turn its pieces into a garment, lay them around an avatar, sew them, drape them
//! with the CPU VBD + OGC solver and write OBJ, FBX, glTF, DXF-AAMA and the FashionCraft
//! project. Every tool reads and writes a fitting-project JSON on disk, so a call can be
//! repeated, inspected or opened in the studio (`fashioncraft`) at any point.
//!
//! The GUI-bound tools in [`crate::agent`] remain the way to drive the open studio; this module
//! is for batch work, pattern checks before another garment tool, and machines with no GPU.
use crate::{
    authoring::{self, Command},
    avatar::SurfaceMesh,
    fitting::FittingProject,
    garment::{
        GarmentTemplate, arrangement, auto_sew, dxf_aama, export, grading,
        seam::{BoundaryRef, Side},
        shapes::MirrorAxis,
        template::{Fabric, Panel},
    },
    vbd::{VbdSettings, VbdSolver},
};
use glam::{DVec2, DVec3};
use serde_json::{Value, json};
use std::{
    io::{BufRead, Write},
    path::{Path, PathBuf},
    time::Instant,
};

/// One tool: name, description and JSON schema of its arguments.
pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    pub input_schema: Value,
}

/// Seam length difference (mm) above which a seam without declared ease is flagged.
pub const DEFAULT_SEAM_TOLERANCE_MM: f64 = 6.0;

const GUIDE: &str = "\
FashionCraft pipeline: 2D pattern -> 3D garment, headless and on the CPU.

Order of a job (each step reads and writes the same project JSON):
1. inspect_pattern file=<.dxf>          what the pattern holds: dialect, units, pieces, folds, L/R pairs.
2. import_pattern file project avatar   pieces become panels; folds unfolded, L/R pairs mirrored.
   avatar_units says the OBJ's units (MD exports mm, Unreal/MetaHuman cm); it is converted to metres,
   Y up, beside the project. Lists every piece's edges with their lengths.
3. arrange project [placements]          lays pieces around the body on anchor points. Without
   placements each piece's anchor is guessed from its name (front/back/sleeve, _L/_R, Spanish too);
   list_anchors shows the ids.
4. sew project mode=auto | seams=[...]   auto pairs facing edges of equal length; explicit seams name
   piece + edge on each side. audit_sewing flags pairs whose lengths differ by more than 6 mm
   (tolerance_mm) unless ease is declared.
5. drape project steps                   CPU VBD + OGC contact; reports seam gaps and step costs.
6. export project out_dir formats        obj (cm, Y up, welded), fbx (cm), glb, dxf_aama (+ .rul when
   graded), svg pattern sheet, and the project JSON for the FashionCraft studio.

The drape is a preview and a check of the pattern, not a final simulation: final garments are
simulated in the studio's main garment tool. Pieces keep their DXF names, so CN_<Garment>_<Piece>_L/R
naming survives the round trip.";

fn schema(properties: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": properties, "required": required})
}

pub fn tools() -> Vec<Tool> {
    let project =
        json!({"type": "string", "description": "Absolute path of the fitting-project JSON"});
    vec![
        Tool {
            name: "pipeline_guide",
            description: "How the pattern-to-garment tools fit together, in order. Read first.",
            input_schema: schema(json!({}), &[]),
        },
        Tool {
            name: "inspect_pattern",
            description: "Read a DXF-AAMA or DXF-ASTM pattern without changing anything: dialect, units, every piece (size, quantity right/left, fold line, grain, notches, internal lines) and what would not be imported. A .rul rule table beside it is read too.",
            input_schema: schema(
                json!({"file": {"type": "string", "description": "Absolute path of the .dxf"}}),
                &["file"],
            ),
        },
        Tool {
            name: "import_pattern",
            description: "Create a fitting project from a DXF-AAMA/ASTM pattern and an avatar OBJ. Pieces cut on the fold are unfolded and pieces cut as a left/right pair get their mirrored partner (named _L/_R). Returns every piece with its edges and their lengths in mm.",
            input_schema: schema(
                json!({
                    "file": {"type": "string", "description": "Absolute path of the .dxf"},
                    "project": project,
                    "avatar": {"type": "string", "description": "Avatar OBJ (standing, Y up). Default: the bundled MakeHuman mannequin"},
                    "avatar_units": {"type": "string", "enum": ["m", "cm", "mm"], "description": "Units of the avatar OBJ (Marvelous Designer exports mm, MetaHuman/Unreal cm). Default m"},
                    "avatar_z_up": {"type": "boolean", "description": "The avatar OBJ is Z up (Blender default export off): convert to Y up"},
                    "pieces": {"type": "array", "items": {"type": "string"}, "description": "Only these pieces, by name"},
                    "fabric": {"type": "string", "description": "Fabric preset: cotton, jersey, wool, denim, leather, silk, linen, nylon, stretch. Default linen"},
                    "mesh_mm": {"type": "number", "description": "Cloth triangle size, mm (default 20; 10 for detail)"},
                    "unfold": {"type": "boolean", "description": "Unfold pieces cut on the fold (default true)"},
                    "mirror_pairs": {"type": "boolean", "description": "Add the mirrored partner of pieces cut as left/right pairs (default true)"},
                    "overwrite": {"type": "boolean", "description": "Replace an existing project file (default false)"}
                }),
                &["file", "project"],
            ),
        },
        Tool {
            name: "describe_project",
            description: "Pieces (edges with lengths, placement), seams, fabric and whether the garment has been draped.",
            input_schema: schema(json!({"project": project}), &["project"]),
        },
        Tool {
            name: "list_anchors",
            description: "Arrangement points on the project's avatar (id and label), for arrange.",
            input_schema: schema(json!({"project": project}), &["project"]),
        },
        Tool {
            name: "arrange",
            description: "Lay pieces around the avatar on arrangement points, wrapped round the body with clearance. Pieces not listed in placements get an anchor guessed from their name (front/back/sleeve/skirt, left/right, _L/_R; Spanish names too). Returns the anchor used for every piece and whether it was guessed.",
            input_schema: schema(
                json!({
                    "project": project,
                    "placements": {"type": "array", "items": {"type": "object", "properties": {
                        "piece": {"type": "string"}, "anchor": {"type": "string"},
                        "clearance_mm": {"type": "number"}, "flip": {"type": "boolean", "description": "Turn the piece over (mirror its facing)"}},
                        "required": ["piece", "anchor"]}},
                    "clearance_mm": {"type": "number", "description": "Default clearance from the skin, mm (default 30)"}
                }),
                &["project"],
            ),
        },
        Tool {
            name: "sew",
            description: "Sew the pieces. mode=auto pairs unsewn edges of equal length that face each other around the body (openings the body passes through stay open); seams=[{a:{piece,edge}, b:{piece,edge}, reverse, ease}] sews named edges. Returns every seam added with both lengths and the difference in mm.",
            input_schema: schema(
                json!({
                    "project": project,
                    "mode": {"type": "string", "enum": ["auto", "explicit"]},
                    "seams": {"type": "array", "items": {"type": "object", "properties": {
                        "a": {"type": "object", "properties": {"piece": {"type": "string"}, "edge": {"type": "string"}}, "required": ["piece", "edge"]},
                        "b": {"type": "object", "properties": {"piece": {"type": "string"}, "edge": {"type": "string"}}, "required": ["piece", "edge"]},
                        "reverse": {"type": "boolean", "description": "Run b backwards (default: chosen from the layout)"},
                        "ease": {"type": "boolean", "description": "The length difference is intended ease"}},
                        "required": ["a", "b"]}},
                    "clear_existing": {"type": "boolean", "description": "Remove existing seams first"}
                }),
                &["project"],
            ),
        },
        Tool {
            name: "audit_sewing",
            description: "Check every seam without simulating: invalid references, length difference per seam (flagged above tolerance_mm unless ease is declared), and the edges left unsewn per piece.",
            input_schema: schema(
                json!({"project": project, "tolerance_mm": {"type": "number", "description": "Default 6"}}),
                &["project"],
            ),
        },
        Tool {
            name: "drape",
            description: "Simulate the sewn garment on the avatar on the CPU (VBD + OGC contact, friction) and keep the result in the project. Reports the largest seam gap per seam, contacts and time. Continues from the last drape unless reset is true.",
            input_schema: schema(
                json!({
                    "project": project,
                    "steps": {"type": "integer", "description": "Physical steps (default 120 = 2 s at 1/60 s)"},
                    "dt": {"type": "number", "description": "Step, seconds (default 1/60)"},
                    "friction": {"type": "number", "description": "Coulomb friction (default 0.3)"},
                    "threads": {"type": "integer", "description": "CPU threads (default 4)"},
                    "reset": {"type": "boolean", "description": "Start again from the arranged pieces"}
                }),
                &["project"],
            ),
        },
        Tool {
            name: "export",
            description: "Write the garment (draped when it has been draped). formats: obj (welded, Y up), fbx (cm), glb, dxf_aama (pattern for pattern CAD and Marvelous Designer; + .rul when graded), svg (pattern sheet), project (copy of the JSON). OBJ units default cm.",
            input_schema: schema(
                json!({
                    "project": project,
                    "out_dir": {"type": "string"},
                    "name": {"type": "string", "description": "File stem (default the garment name)"},
                    "formats": {"type": "array", "items": {"type": "string", "enum": ["obj", "fbx", "glb", "dxf_aama", "dxf_astm", "svg", "project"]}},
                    "units": {"type": "string", "enum": ["mm", "cm", "m"], "description": "OBJ units (default cm)"},
                    "weld": {"type": "boolean", "description": "Join seams vertex to vertex in the OBJ (default true)"},
                    "quads": {"type": "boolean", "description": "Merge flat triangle pairs into quads in the OBJ (default false)"},
                    "with_avatar": {"type": "boolean", "description": "Include the avatar in FBX/GLB (default false)"}
                }),
                &["project", "out_dir"],
            ),
        },
        Tool {
            name: "preview",
            description: "Draw a turnaround sheet (PNG) of the garment on the avatar from 4 or 8 sides, flat shaded, one colour per piece, to check placement, sewing and drape without a 3D tool. hide_avatar shows the garment alone.",
            input_schema: schema(
                json!({
                    "project": project,
                    "file": {"type": "string", "description": "Absolute path of the PNG to write"},
                    "views": {"type": "integer", "enum": [4, 8]},
                    "size": {"type": "integer", "description": "Pixels per view (default 512)"},
                    "hide_avatar": {"type": "boolean"}
                }),
                &["project", "file"],
            ),
        },
    ]
}

/// Run one tool. Errors are messages for the caller, never panics.
pub fn call(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "pipeline_guide" => Ok(json!({"guide": GUIDE})),
        "inspect_pattern" => inspect_pattern(&path_arg(args, "file")?),
        "import_pattern" => import_pattern(args),
        "describe_project" => {
            let project = load(&path_arg(args, "project")?)?;
            Ok(describe(&project))
        }
        "list_anchors" => list_anchors(&path_arg(args, "project")?),
        "arrange" => arrange(args),
        "sew" => sew(args),
        "audit_sewing" => audit_sewing(
            &path_arg(args, "project")?,
            args.get("tolerance_mm")
                .and_then(Value::as_f64)
                .unwrap_or(DEFAULT_SEAM_TOLERANCE_MM),
        ),
        "drape" => drape(args),
        "export" => export_garment(args),
        "preview" => preview(args),
        other => Err(format!("Unknown tool {other}")),
    }
}

fn path_arg(args: &Value, key: &str) -> Result<PathBuf, String> {
    let text = args
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("Missing '{key}'"))?;
    let path = PathBuf::from(text);
    if !path.is_absolute() {
        return Err(format!("'{key}' must be an absolute path, got {text}"));
    }
    Ok(path)
}

fn load(path: &Path) -> Result<FittingProject, String> {
    let mut project = FittingProject::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if project.avatar_path.is_relative()
        && let Some(dir) = path.parent()
    {
        project.avatar_path = dir.join(&project.avatar_path);
    }
    Ok(project)
}

fn save(project: &FittingProject, path: &Path) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    project.save(path)
}

fn mm(m: f64) -> f64 {
    (m * 10_000.).round() / 10.
}

// ---------------------------------------------------------------------------------------------
// Pattern files

fn inspect_pattern(file: &Path) -> Result<Value, String> {
    let text = dxf_aama::load(file)?;
    let pattern = dxf_aama::read(&text, Default::default())?;
    let pieces: Vec<Value> = pattern
        .pieces
        .iter()
        .map(|p| {
            let converted = dxf_aama::template::convert(p);
            json!({
                "name": p.name,
                "size": p.size,
                "quantity": {"right": p.quantity.right, "left": p.quantity.left},
                "material": p.material,
                "sew_line": p.sew.is_some(),
                "notches": p.notches.len(),
                "internal_lines": p.internal.len(),
                "grain_degrees": converted.as_ref().ok().map(|c| c.grain_degrees),
                "fold_edge": converted.as_ref().ok().and_then(|c| c.fold_edge.clone()),
                "points": converted.as_ref().ok().map(|c| c.polygon.points.len()),
                "size_mm": converted.as_ref().ok().map(|c| [mm(c.size.x), mm(c.size.y)]),
                "notes": converted.as_ref().map(|c| c.notes.clone()).unwrap_or_else(|e| vec![e.clone()]),
            })
        })
        .collect();
    let issues: Vec<Value> = pattern
        .issues
        .iter()
        .map(|i| json!({"piece": i.piece, "layer": i.layer, "entity": i.entity, "reason": i.reason, "count": i.count}))
        .collect();
    let rule_table = grading::rul::beside(file).map(|path| {
        match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| grading::rul::read(&t))
        {
            Ok(t) => json!({"file": path.display().to_string(), "sizes": t.sizes, "sample": t.sample, "rules": t.rules.len()}),
            Err(e) => json!({"file": path.display().to_string(), "error": e}),
        }
    });
    Ok(json!({
        "dialect": pattern.dialect.label(),
        "units": pattern.units.map(|u| u.label()),
        "units_source": pattern.units_source,
        "style": pattern.style,
        "sample_size": pattern.sample_size,
        "pieces": pieces,
        "not_imported": issues,
        "rule_table": rule_table,
    }))
}

/// Copy an avatar OBJ to metres, Y up, writing only its vertices and faces.
fn convert_avatar(source: &Path, target: &Path, scale: f64, z_up: bool) -> Result<(), String> {
    let text = std::fs::read_to_string(source).map_err(|e| format!("{}: {e}", source.display()))?;
    let mut out = String::with_capacity(text.len());
    out.push_str("# avatar converted to metres, Y up, by fashioncraft-pipeline\n");
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("v") => {
                let v: Vec<f64> = parts.take(3).filter_map(|s| s.parse().ok()).collect();
                if v.len() != 3 {
                    return Err(format!(
                        "Malformed vertex line in {}: {line}",
                        source.display()
                    ));
                }
                let (x, y, z) = if z_up {
                    (v[0], v[2], -v[1])
                } else {
                    (v[0], v[1], v[2])
                };
                out.push_str(&format!("v {} {} {}\n", x * scale, y * scale, z * scale));
            }
            Some("f") => {
                out.push_str(line);
                out.push('\n');
            }
            _ => {}
        }
    }
    std::fs::write(target, out).map_err(|e| e.to_string())
}

fn bundled_avatar() -> PathBuf {
    let candidates = [
        std::env::var_os("FASHIONCRAFT_AVATAR").map(PathBuf::from),
        std::env::current_exe().ok().and_then(|exe| {
            exe.parent()
                .map(|d| d.join("assets/makehuman/mannequin.obj"))
        }),
        Some(PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/makehuman/mannequin.obj"
        ))),
    ];
    candidates
        .into_iter()
        .flatten()
        .find(|p| p.exists())
        .unwrap_or_else(|| PathBuf::from("assets/makehuman/mannequin.obj"))
}

fn fabric_from_preset(id: &str) -> Result<Fabric, String> {
    let preset = crate::fabrics::PRESETS
        .iter()
        .find(|p| p.id.eq_ignore_ascii_case(id))
        .ok_or_else(|| {
            format!(
                "Unknown fabric {id}; presets: {}",
                crate::fabrics::PRESETS
                    .iter()
                    .map(|p| p.id)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })?;
    Ok(Fabric {
        id: preset.id.into(),
        name: preset.name.into(),
        properties: preset.properties(),
    })
}

fn import_pattern(args: &Value) -> Result<Value, String> {
    let file = path_arg(args, "file")?;
    let project_path = path_arg(args, "project")?;
    if project_path.exists()
        && !args
            .get("overwrite")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    {
        return Err(format!(
            "{} exists; pass overwrite=true to replace it",
            project_path.display()
        ));
    }
    let dir = project_path
        .parent()
        .ok_or("The project needs a folder")?
        .to_path_buf();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    // The avatar, in metres and Y up.
    let source_avatar = match args.get("avatar").and_then(Value::as_str) {
        Some(_) => path_arg(args, "avatar")?,
        None => bundled_avatar(),
    };
    let scale = match args
        .get("avatar_units")
        .and_then(Value::as_str)
        .unwrap_or("m")
    {
        "m" => 1.,
        "cm" => 0.01,
        "mm" => 0.001,
        other => return Err(format!("avatar_units must be m, cm or mm, got {other}")),
    };
    let z_up = args
        .get("avatar_z_up")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let avatar = if scale != 1. || z_up {
        let stem = source_avatar
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "avatar".into());
        let target = dir.join(format!("{stem}.metres.obj"));
        convert_avatar(&source_avatar, &target, scale, z_up)?;
        target
    } else {
        source_avatar.clone()
    };
    let body = SurfaceMesh::load_obj(&avatar)?;
    let (lo, hi) = body.vertices.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), v| (lo.min(*v), hi.max(*v)),
    );
    let height = hi.y - lo.y;
    if !(0.5..=2.6).contains(&height) {
        return Err(format!(
            "The avatar is {height:.3} units tall in Y; expected a standing body of 0.5-2.6 m. Check avatar_units and avatar_z_up"
        ));
    }

    // The pattern.
    let text = dxf_aama::load(&file)?;
    let pattern = dxf_aama::read(&text, Default::default())?;
    let wanted: Option<Vec<String>> = args.get("pieces").and_then(Value::as_array).map(|a| {
        a.iter()
            .filter_map(Value::as_str)
            .map(str::to_lowercase)
            .collect()
    });
    let selected: Vec<usize> = pattern
        .pieces
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            wanted
                .as_ref()
                .is_none_or(|w| w.contains(&p.name.to_lowercase()))
        })
        .map(|(i, _)| i)
        .collect();
    if selected.is_empty() {
        return Err("No piece selected from the pattern".into());
    }

    let fabric = fabric_from_preset(
        args.get("fabric")
            .and_then(Value::as_str)
            .unwrap_or("linen"),
    )?;
    let mesh_mm = args.get("mesh_mm").and_then(Value::as_f64).unwrap_or(20.);
    if !(2.0..=100.0).contains(&mesh_mm) {
        return Err("mesh_mm must be between 2 and 100".into());
    }
    let mut project = FittingProject::empty(avatar.clone());
    project.template.name = if pattern.style.trim().is_empty() {
        file.file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Garment".into())
    } else {
        pattern.style.clone()
    };
    project.template.fabrics = vec![fabric.clone()];
    let meshing = crate::garment::meshing::MeshingSettings {
        target_edge_m: mesh_mm / 1000.,
        ..Default::default()
    };
    let edit = dxf_aama::template::prepare(
        &project.template,
        &pattern,
        &selected,
        &fabric.id,
        meshing,
        DVec3::new(0., hi.y + 0.5, 0.),
    )?;
    let mut template = edit.template;
    let mut notes = vec![];

    // Folds and left/right pairs.
    if args.get("unfold").and_then(Value::as_bool).unwrap_or(true) {
        let folded: Vec<(String, String)> = template
            .panels
            .iter()
            .filter_map(|p| p.cutting.fold_edge.clone().map(|e| (p.id.clone(), e)))
            .collect();
        for (panel, edge) in folded {
            match authoring::apply(
                &template,
                Command::Unfold {
                    panel: panel.clone(),
                    edge: edge.clone(),
                },
            ) {
                Ok(edit) => {
                    template = edit.template;
                    if let Some(p) = template.panels.iter_mut().find(|p| p.id == panel) {
                        p.cutting.fold_edge = None;
                    }
                    notes.push(format!("{panel}: unfolded along {edge}"));
                }
                Err(e) => notes.push(format!("{panel}: not unfolded along {edge}: {e}")),
            }
        }
    }
    if args
        .get("mirror_pairs")
        .and_then(Value::as_bool)
        .unwrap_or(true)
    {
        let pairs: Vec<String> = template
            .panels
            .iter()
            .filter(|p| p.cutting.right >= 1 && p.cutting.left >= 1)
            .map(|p| p.id.clone())
            .collect();
        for panel in pairs {
            let before: Vec<String> = template.panels.iter().map(|p| p.id.clone()).collect();
            match authoring::apply(
                &template,
                Command::Mirror {
                    panel: panel.clone(),
                    axis: MirrorAxis::X,
                    copy_side: Some(1),
                },
            ) {
                Ok(edit) => {
                    template = edit.template;
                    let base = template
                        .panels
                        .iter()
                        .find(|p| p.id == panel)
                        .map(|p| strip_side(&p.name))
                        .unwrap_or_default();
                    if let Some(p) = template.panels.iter_mut().find(|p| p.id == panel) {
                        p.name = format!("{base}_R");
                        p.cutting.left = 0;
                    }
                    if let Some(p) = template.panels.iter_mut().find(|p| !before.contains(&p.id)) {
                        p.name = format!("{base}_L");
                        p.cutting.right = p.cutting.left.max(1);
                        p.cutting.left = 0;
                    }
                    notes.push(format!("{base}: mirrored pair _R/_L"));
                }
                Err(e) => notes.push(format!("{panel}: no mirrored partner: {e}")),
            }
        }
    }
    template.compile()?;
    project.template = template;
    project.state = None;
    project.mesh_signature = None;
    save(&project, &project_path)?;
    let mut report = describe(&project);
    report["notes"] = json!(notes);
    report["avatar_height_m"] = json!((height * 1000.).round() / 1000.);
    report["project"] = json!(project_path.display().to_string());
    Ok(report)
}

/// The name without a trailing left/right marker.
fn strip_side(name: &str) -> String {
    let trimmed = name.trim();
    for suffix in ["_L", "_R", "_l", "_r", " L", " R", "-L", "-R"] {
        if let Some(base) = trimmed.strip_suffix(suffix) {
            return base.to_string();
        }
    }
    trimmed.to_string()
}

// ---------------------------------------------------------------------------------------------
// Describing a project

fn cubic_length(a: DVec2, c1: DVec2, c2: DVec2, b: DVec2) -> f64 {
    let at = |t: f64| {
        let s = 1. - t;
        a * s * s * s + c1 * 3. * s * s * t + c2 * 3. * s * t * t + b * t * t * t
    };
    (0..64)
        .map(|i| at(i as f64 / 64.).distance(at((i + 1) as f64 / 64.)))
        .sum()
}

/// Every named outline edge of a panel with its rest length, metres.
pub fn edge_lengths(panel: &Panel) -> Vec<(String, f64)> {
    let Some(poly) = &panel.polygon else {
        return vec![];
    };
    let n = poly.points.len();
    poly.edges
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let (a, b) = (poly.points[i], poly.points[(i + 1) % n]);
            let length = match poly.curves.get(name) {
                Some([c1, c2]) => cubic_length(a, *c1, *c2, b),
                None => a.distance(b),
            };
            (name.clone(), length)
        })
        .collect()
}

fn sewn_edges(template: &GarmentTemplate) -> std::collections::BTreeSet<(String, String)> {
    template
        .seams
        .iter()
        .flat_map(|s| s.references())
        .filter_map(|r| r.edge.clone().map(|e| (r.panel.clone(), e)))
        .collect()
}

fn describe(project: &FittingProject) -> Value {
    let t = &project.template;
    let sewn = sewn_edges(t);
    let pieces: Vec<Value> = t
        .panels
        .iter()
        .map(|p| {
            json!({
                "id": p.id,
                "name": p.name,
                "size_mm": [mm(p.pattern.width), mm(p.pattern.height)],
                "fabric": p.fabric,
                "cut": {"right": p.cutting.right, "left": p.cutting.left, "fold_edge": p.cutting.fold_edge},
                "edges": edge_lengths(p).into_iter().map(|(e, l)| json!({
                    "edge": e, "length_mm": mm(l), "sewn": sewn.contains(&(p.id.clone(), e.clone()))
                })).collect::<Vec<_>>(),
                "position_m": p.placement.translation.to_array().map(|v| (v * 1000.).round() / 1000.),
            })
        })
        .collect();
    let seams: Vec<Value> = t
        .seams
        .iter()
        .map(|s| {
            json!({"id": s.id, "a": {"piece": s.a.panel, "edge": s.a.edge},
                   "b": {"piece": s.b.panel, "edge": s.b.edge}, "reverse": s.reverse_b, "ease": s.allow_ease})
        })
        .collect();
    json!({
        "garment": t.name,
        "avatar": project.avatar_path.display().to_string(),
        "fabrics": t.fabrics.iter().map(|f| json!({"id": f.id, "name": f.name})).collect::<Vec<_>>(),
        "pieces": pieces,
        "seams": seams,
        "draped": project.state.as_ref().is_some_and(|s| s.time > 0.),
        "simulated_time_s": project.state.as_ref().map(|s| s.time),
    })
}

fn find_panel<'a>(template: &'a GarmentTemplate, key: &str) -> Result<&'a Panel, String> {
    let key_l = key.to_lowercase();
    template
        .panels
        .iter()
        .find(|p| p.id == key)
        .or_else(|| {
            template
                .panels
                .iter()
                .find(|p| p.name.to_lowercase() == key_l)
        })
        .ok_or_else(|| {
            format!(
                "No piece {key}; pieces: {}",
                template
                    .panels
                    .iter()
                    .map(|p| p.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
}

// ---------------------------------------------------------------------------------------------
// Arrangement

fn sidecar(project: &FittingProject) -> Result<arrangement::Sidecar, String> {
    arrangement::load_sidecar(&project.avatar_path)?.ok_or_else(|| {
        "The avatar has no arrangement points and does not look like a standing body".into()
    })
}

fn list_anchors(path: &Path) -> Result<Value, String> {
    let project = load(path)?;
    let car = sidecar(&project)?;
    Ok(json!({
        "estimated": car.estimated,
        "anchors": car.set.anchors.iter().map(|a| json!({"id": a.id, "label": a.label})).collect::<Vec<_>>(),
    }))
}

/// An arrangement point for a piece, from its name. `None` when nothing in the name says.
pub fn guess_anchor(name: &str) -> Option<&'static str> {
    let n = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    let tokens: Vec<&str> = n
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();
    let left = has(&["left", "izq"]) || tokens.last() == Some(&"l");
    let right = has(&["right", "der"]) || tokens.last() == Some(&"r");
    let front = has(&["front", "delan", "frente", "pecho"]) || tokens.contains(&"cf");
    let back = has(&["back", "espald", "tras", "rear"]) || tokens.contains(&"cb");
    if has(&["sleeve", "manga", "arm"]) {
        return Some(if right {
            "upper-arm-right-outer"
        } else {
            "upper-arm-left-outer"
        });
    }
    if has(&["cuff", "puño", "puno"]) {
        return Some(if right {
            "forearm-right-outer"
        } else {
            "forearm-left-outer"
        });
    }
    if has(&["hose", "calza", "leg", "pernera", "trouser", "pant"]) {
        return Some(match (right, back) {
            (true, true) => "thigh-right-back",
            (true, false) => "thigh-right-front",
            (false, true) => "thigh-left-back",
            (false, false) => "thigh-left-front",
        });
    }
    if has(&["collar", "cuello", "hood", "capucha"]) {
        return Some(if front { "neck-front" } else { "neck-back" });
    }
    let level = if has(&["skirt", "falda", "gore", "nesga", "lower", "hem", "peplum"]) {
        "lower"
    } else if has(&[
        "yoke", "canes", "bodice", "corp", "upper", "shoulder", "hombro",
    ]) {
        "upper"
    } else {
        "middle"
    };
    let side_only = has(&["side", "costado", "lateral", "gusset", "gusete"]) && !front && !back;
    let anchor = match (front, back, left, right, side_only) {
        (_, _, true, false, true) => format!("torso-{level}-left"),
        (_, _, false, true, true) => format!("torso-{level}-right"),
        (true, _, true, false, _) => format!("torso-{level}-front-left"),
        (true, _, false, true, _) => format!("torso-{level}-front-right"),
        (true, _, _, _, _) => format!("torso-{level}-front"),
        (false, true, true, false, _) => format!("torso-{level}-back-left"),
        (false, true, false, true, _) => format!("torso-{level}-back-right"),
        (false, true, _, _, _) => format!("torso-{level}-back"),
        _ => return None,
    };
    ANCHOR_IDS.iter().copied().find(|id| *id == anchor)
}

const ANCHOR_IDS: &[&str] = &[
    "torso-upper-front",
    "torso-upper-front-left",
    "torso-upper-left",
    "torso-upper-back-left",
    "torso-upper-back",
    "torso-upper-back-right",
    "torso-upper-right",
    "torso-upper-front-right",
    "torso-middle-front",
    "torso-middle-front-left",
    "torso-middle-left",
    "torso-middle-back-left",
    "torso-middle-back",
    "torso-middle-back-right",
    "torso-middle-right",
    "torso-middle-front-right",
    "torso-lower-front",
    "torso-lower-front-left",
    "torso-lower-left",
    "torso-lower-back-left",
    "torso-lower-back",
    "torso-lower-back-right",
    "torso-lower-right",
    "torso-lower-front-right",
    "upper-arm-left-outer",
    "upper-arm-right-outer",
    "forearm-left-outer",
    "forearm-right-outer",
    "thigh-left-front",
    "thigh-left-back",
    "thigh-right-front",
    "thigh-right-back",
    "neck-front",
    "neck-back",
];

fn arrange(args: &Value) -> Result<Value, String> {
    let path = path_arg(args, "project")?;
    let mut project = load(&path)?;
    let car = sidecar(&project)?;
    let body = SurfaceMesh::load_obj(&project.avatar_path)?;
    let default_clearance = args
        .get("clearance_mm")
        .and_then(Value::as_f64)
        .unwrap_or(30.)
        / 1000.;
    let explicit: Vec<&Value> = args
        .get("placements")
        .and_then(Value::as_array)
        .map(|a| a.iter().collect())
        .unwrap_or_default();
    let mut plan: Vec<(String, String, f64, bool, bool)> = vec![];
    for p in &explicit {
        let piece = p
            .get("piece")
            .and_then(Value::as_str)
            .ok_or("placement without piece")?;
        let anchor = p
            .get("anchor")
            .and_then(Value::as_str)
            .ok_or("placement without anchor")?;
        let panel = find_panel(&project.template, piece)?.id.clone();
        let clearance = p
            .get("clearance_mm")
            .and_then(Value::as_f64)
            .map_or(default_clearance, |v| v / 1000.);
        let flip = p.get("flip").and_then(Value::as_bool).unwrap_or(false);
        plan.push((panel, anchor.to_string(), clearance, false, flip));
    }
    let mut unplaced = vec![];
    for panel in &project.template.panels {
        if plan.iter().any(|(id, ..)| id == &panel.id) {
            continue;
        }
        match guess_anchor(&panel.name) {
            Some(anchor) => plan.push((
                panel.id.clone(),
                anchor.into(),
                default_clearance,
                true,
                false,
            )),
            None => unplaced.push(panel.name.clone()),
        }
    }
    let mut template = project.template.clone();
    let mut placed = vec![];
    for (panel_id, anchor_id, clearance, guessed, flip) in plan {
        let anchor = car
            .set
            .anchors
            .iter()
            .find(|a| a.id == anchor_id)
            .ok_or_else(|| format!("No anchor {anchor_id} on this avatar; see list_anchors"))?;
        let frame = car.frame(&anchor_id)?;
        let panel = template
            .panels
            .iter()
            .find(|p| p.id == panel_id)
            .ok_or("panel vanished")?;
        let outline = arrangement::rest_outline(panel);
        let wrap = anchor.wrap.then_some(anchor.max_wrap_degrees);
        let mut arranged = arrangement::arrange(&outline, &frame, clearance, wrap, Some(&body))?;
        if flip {
            arranged.placement.rotation_degrees.y += 180.;
        }
        let name = panel.name.clone();
        let edit = authoring::apply(
            &template,
            Command::Arrange {
                panel: panel_id.clone(),
                placement: arranged.placement.clone(),
                wrap: arranged.wrap,
            },
        )?;
        template = edit.template;
        placed.push(
            json!({"piece": name, "anchor": anchor_id, "guessed": guessed,
            "skin_clearance_mm": arranged.skin_m.map(mm)}),
        );
    }
    project.template = template;
    project.state = None;
    project.mesh_signature = None;
    save(&project, &path)?;
    Ok(json!({"placed": placed, "not_placed": unplaced,
        "hint": if unplaced.is_empty() { Value::Null } else { json!("Give these pieces an anchor in placements (list_anchors)") }}))
}

// ---------------------------------------------------------------------------------------------
// Sewing

fn boundary(panel: &str, edge: &str) -> BoundaryRef {
    BoundaryRef {
        reversed: false,
        panel: panel.into(),
        side: Side::Top,
        edge: Some(edge.into()),
        range: [0., 1.],
    }
}

fn sew(args: &Value) -> Result<Value, String> {
    let path = path_arg(args, "project")?;
    let mut project = load(&path)?;
    if args
        .get("clear_existing")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        project.template.seams.clear();
    }
    let explicit = args.get("seams").and_then(Value::as_array);
    let mode = args
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or(if explicit.is_some() {
            "explicit"
        } else {
            "auto"
        });
    let mut seams: Vec<(BoundaryRef, BoundaryRef, bool, bool)> = vec![];
    match mode {
        "auto" => {
            let scene = project.compile()?;
            let found = auto_sew::auto_sew(
                &project.template,
                &scene.garment,
                &scene.state.x,
                &scene.collider.surface,
            );
            if found.is_empty() {
                return Err("Nothing to sew automatically: no unsewn edges of equal length face each other around the body. Arrange the pieces first, or name the seams".into());
            }
            for s in found {
                let ease = (s.lengths_m[0] - s.lengths_m[1]).abs() > 1e-6;
                seams.push((s.a, s.b, s.reverse, ease));
            }
        }
        "explicit" => {
            let list = explicit.ok_or("mode=explicit needs seams")?;
            for s in list {
                let side = |key: &str| -> Result<(String, String), String> {
                    let v = s.get(key).ok_or_else(|| format!("seam without {key}"))?;
                    let piece = v
                        .get("piece")
                        .and_then(Value::as_str)
                        .ok_or("seam side without piece")?;
                    let edge = v
                        .get("edge")
                        .and_then(Value::as_str)
                        .ok_or("seam side without edge")?;
                    let panel = find_panel(&project.template, piece)?;
                    if !edge_lengths(panel).iter().any(|(e, _)| e == edge) {
                        return Err(format!(
                            "{} has no edge {edge}; edges: {}",
                            panel.name,
                            edge_lengths(panel)
                                .iter()
                                .map(|(e, _)| e.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ));
                    }
                    Ok((panel.id.clone(), edge.to_string()))
                };
                let (pa, ea) = side("a")?;
                let (pb, eb) = side("b")?;
                let reverse = match s.get("reverse").and_then(Value::as_bool) {
                    Some(r) => r,
                    None => facing_reversed(&project.template, (&pa, &ea), (&pb, &eb)),
                };
                let ease = s.get("ease").and_then(Value::as_bool).unwrap_or(false);
                seams.push((boundary(&pa, &ea), boundary(&pb, &eb), reverse, ease));
            }
        }
        other => return Err(format!("mode must be auto or explicit, got {other}")),
    }
    let edit = authoring::apply(
        &project.template,
        Command::SewMany {
            seams: seams.clone(),
        },
    )?;
    project.template = edit.template;
    project.state = None;
    project.mesh_signature = None;
    save(&project, &path)?;
    let lengths = |r: &BoundaryRef| {
        project
            .template
            .panels
            .iter()
            .find(|p| p.id == r.panel)
            .and_then(|p| {
                edge_lengths(p)
                    .into_iter()
                    .find(|(e, _)| Some(e) == r.edge.as_ref())
                    .map(|(_, l)| (p.name.clone(), l))
            })
    };
    let added: Vec<Value> = seams
        .iter()
        .map(|(a, b, reverse, ease)| {
            let (na, la) = lengths(a).unwrap_or_default();
            let (nb, lb) = lengths(b).unwrap_or_default();
            json!({"a": {"piece": na, "edge": a.edge, "length_mm": mm(la)},
                   "b": {"piece": nb, "edge": b.edge, "length_mm": mm(lb)},
                   "difference_mm": mm((la - lb).abs()), "reverse": reverse, "ease": ease})
        })
        .collect();
    let candidates = pair_candidates(&project, DEFAULT_SEAM_TOLERANCE_MM)?;
    Ok(
        json!({"mode": mode, "added": added, "seams_total": project.template.seams.len(),
        "unsewn_candidates": candidates,
        "hint": if candidates.is_empty() { Value::Null } else {
            json!("Unsewn edges of matching length remain (automatic sewing leaves pairs whose gap the body fills, as shoulders over the body can look like a hem). Sew the ones that belong together with mode=explicit")
        }}),
    )
}

/// Unsewn edges on two different pieces whose lengths match within `tolerance_mm`, nearest
/// (as laid out) first: the seams a pattern maker would look at next.
fn pair_candidates(project: &FittingProject, tolerance_mm: f64) -> Result<Vec<Value>, String> {
    let template = &project.template;
    let sewn = sewn_edges(template);
    let midpoint = |panel: &str, edge: &str| -> Option<DVec3> {
        let (p, q) = edge_ends(template, panel, edge)?;
        arranged(template, panel, (p + q) * 0.5)
    };
    let open: Vec<(String, String, String, f64)> = template
        .panels
        .iter()
        .flat_map(|p| {
            edge_lengths(p)
                .into_iter()
                .filter(|(e, l)| *l > 0.01 && !sewn.contains(&(p.id.clone(), e.clone())))
                .map(|(e, l)| (p.id.clone(), p.name.clone(), e, l))
                .collect::<Vec<_>>()
        })
        .collect();
    let mut pairs = vec![];
    for (i, a) in open.iter().enumerate() {
        for b in &open[i + 1..] {
            if a.0 == b.0 || (a.3 - b.3).abs() * 1000. > tolerance_mm {
                continue;
            }
            let gap = match (midpoint(&a.0, &a.2), midpoint(&b.0, &b.2)) {
                (Some(x), Some(y)) => x.distance(y),
                _ => f64::INFINITY,
            };
            pairs.push((gap, a, b));
        }
    }
    // Same-named edges first (mirrored or graded pieces keep their names), then nearest.
    pairs.sort_by(|x, y| {
        (x.1.2 != x.2.2)
            .cmp(&(y.1.2 != y.2.2))
            .then(x.0.total_cmp(&y.0))
    });
    Ok(pairs
        .into_iter()
        .take(24)
        .map(|(gap, a, b)| {
            json!({"a": {"piece": a.1, "edge": a.2, "length_mm": mm(a.3)},
                   "b": {"piece": b.1, "edge": b.2, "length_mm": mm(b.3)},
                   "laid_out_gap_mm": if gap.is_finite() { json!(mm(gap)) } else { Value::Null }})
        })
        .collect())
}

/// Where a material point of a piece starts in 3D: its placement, after its wrap.
fn arranged(template: &GarmentTemplate, panel: &str, q: DVec2) -> Option<DVec3> {
    let p = template.panels.iter().find(|p| p.id == panel)?;
    let mut local = DVec3::new(q.x, -q.y, 0.);
    if let Some(wrap) = template.panel_wraps.get(panel) {
        local = wrap.bend(local);
    }
    Some(p.placement.transform(local))
}

/// The two ends of a named outline edge, in material coordinates.
fn edge_ends(template: &GarmentTemplate, panel: &str, edge: &str) -> Option<(DVec2, DVec2)> {
    let poly = template
        .panels
        .iter()
        .find(|p| p.id == panel)?
        .polygon
        .as_ref()?;
    let i = poly.edges.iter().position(|e| e == edge)?;
    Some((poly.points[i], poly.points[(i + 1) % poly.points.len()]))
}

/// Whether two edges as laid out run in opposite directions (then b is reversed).
fn facing_reversed(template: &GarmentTemplate, a: (&str, &str), b: (&str, &str)) -> bool {
    let ends = |(panel, edge): (&str, &str)| -> Option<(DVec3, DVec3)> {
        let (p, q) = edge_ends(template, panel, edge)?;
        Some((arranged(template, panel, p)?, arranged(template, panel, q)?))
    };
    match (ends(a), ends(b)) {
        (Some((a0, a1)), Some((b0, b1))) => {
            a0.distance(b1) + a1.distance(b0) < a0.distance(b0) + a1.distance(b1)
        }
        _ => true,
    }
}

fn audit_sewing(path: &Path, tolerance_mm: f64) -> Result<Value, String> {
    let project = load(path)?;
    let report = crate::garment::seam::audit::report(&project.template)?;
    let name = |id: &str| {
        project
            .template
            .panels
            .iter()
            .find(|p| p.id == id)
            .map_or(id.to_string(), |p| p.name.clone())
    };
    let mut flagged = 0;
    let seams: Vec<Value> = report
        .seams
        .iter()
        .map(|s| {
            let diff = s.difference_m.map(|d| mm(d.abs()));
            let over = diff.is_some_and(|d| d > tolerance_mm) && !s.allow_ease;
            let errors: Vec<String> = s
                .a
                .iter()
                .chain(&s.b)
                .flat_map(|g| g.errors.iter().map(|e| format!("{}: {}", e.code, e.message)))
                .chain(s.errors.iter().map(|e| format!("{}: {}", e.code, e.message)))
                .collect();
            let status = if !errors.is_empty() {
                "FAIL"
            } else if over {
                "WARNING"
            } else {
                "PASS"
            };
            if status != "PASS" {
                flagged += 1;
            }
            json!({
                "seam": s.seam_id, "status": status,
                "a": s.a.iter().map(|g| format!("{}:{}", name(&g.panel_id), g.edge.clone().unwrap_or_default())).collect::<Vec<_>>(),
                "b": s.b.iter().map(|g| format!("{}:{}", name(&g.panel_id), g.edge.clone().unwrap_or_default())).collect::<Vec<_>>(),
                "lengths_mm": s.lengths_m.map(|[a, b]| [mm(a), mm(b)]),
                "difference_mm": diff, "ease": s.allow_ease, "errors": errors,
            })
        })
        .collect();
    let sewn = sewn_edges(&project.template);
    let unsewn: Vec<Value> = project
        .template
        .panels
        .iter()
        .map(|p| {
            json!({"piece": p.name, "edges": edge_lengths(p).into_iter()
                .filter(|(e, _)| !sewn.contains(&(p.id.clone(), e.clone())))
                .map(|(e, l)| json!({"edge": e, "length_mm": mm(l)})).collect::<Vec<_>>()})
        })
        .collect();
    Ok(json!({
        "valid": report.valid && flagged == 0,
        "tolerance_mm": tolerance_mm,
        "seams": seams,
        "flagged": flagged,
        "unsewn_edges": unsewn,
    }))
}

// ---------------------------------------------------------------------------------------------
// Draping

fn drape(args: &Value) -> Result<Value, String> {
    let path = path_arg(args, "project")?;
    let mut project = load(&path)?;
    if project.template.panels.is_empty() {
        return Err("The project has no pieces".into());
    }
    if project.template.seams.is_empty() {
        return Err("Nothing is sewn: sew the pieces before draping".into());
    }
    if args.get("reset").and_then(Value::as_bool).unwrap_or(false) {
        project.state = None;
        project.mesh_signature = None;
    }
    let steps = args.get("steps").and_then(Value::as_u64).unwrap_or(120) as usize;
    if !(1..=5000).contains(&steps) {
        return Err("steps must be 1..5000".into());
    }
    let threads = args
        .get("threads")
        .and_then(Value::as_u64)
        .unwrap_or(4)
        .clamp(1, 32) as usize;
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .map_err(|e| e.to_string())?;
    let mut scene = project.compile()?;
    let mut settings = project.simulation.clone().unwrap_or(VbdSettings {
        dt: 1. / 60.,
        ..Default::default()
    });
    if let Some(dt) = args.get("dt").and_then(Value::as_f64) {
        settings.dt = dt;
    }
    if let Some(friction) = args.get("friction").and_then(Value::as_f64) {
        settings.friction = friction;
    }
    settings.validate()?;
    let start = Instant::now();
    let rows = pool.install(|| -> Result<Vec<crate::vbd::VbdMetrics>, String> {
        let mut solver = VbdSolver::new(
            scene.garment.clone(),
            Some(&scene.collider.surface),
            &scene.state,
        )?;
        let mut rows = Vec::with_capacity(steps);
        for _ in 0..steps {
            rows.push(solver.step(&mut scene.state, &settings, None)?);
        }
        Ok(rows)
    })?;
    let wall_s = start.elapsed().as_secs_f64();
    let seams: Vec<Value> = scene
        .garment
        .seams
        .iter()
        .map(|s| json!({"seam": s.id, "max_gap_mm": mm(s.max_gap(&scene.state.x))}))
        .collect();
    let worst = scene
        .garment
        .seams
        .iter()
        .map(|s| s.max_gap(&scene.state.x))
        .fold(0., f64::max);
    let last = rows.last();
    let motion_mm_s = last
        .and_then(|m| m.motion.as_ref())
        .and_then(|m| serde_json::to_value(m).ok());
    project.simulation = Some(settings.clone());
    project.state = Some(scene.state.clone());
    save(&project, &path)?;
    Ok(json!({
        "backend": "cpu-f64-vbd-ogc",
        "steps": steps,
        "simulated_time_s": scene.state.time,
        "wall_s": (wall_s * 100.).round() / 100.,
        "vertices": scene.state.x.len(),
        "triangles": scene.garment.mesh.triangles.len(),
        "contacts_last_step": last.map(|m| m.contacts),
        "max_seam_gap_mm": mm(worst),
        "seams": seams,
        "motion_last_step": motion_mm_s,
        "verdict": if worst < 0.003 { "seams closed" } else if worst < 0.01 { "seams nearly closed (under 1 cm): drape more steps for a settled result" } else { "seams still open: drape more steps, or check the sewing and the arrangement" },
    }))
}

// ---------------------------------------------------------------------------------------------
// Export

fn export_garment(args: &Value) -> Result<Value, String> {
    let path = path_arg(args, "project")?;
    let out = path_arg(args, "out_dir")?;
    let project = load(&path)?;
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let stem = args
        .get("name")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| dxf_aama::template::file_stem(&project.template.name));
    let formats: Vec<String> = args
        .get("formats")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_lowercase)
                .collect()
        })
        .unwrap_or_else(|| {
            vec![
                "obj".into(),
                "fbx".into(),
                "dxf_aama".into(),
                "project".into(),
            ]
        });
    let scene = project.compile()?;
    let with_avatar = args
        .get("with_avatar")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let avatar: Option<&SurfaceMesh> = with_avatar.then_some(&*scene.collider.surface);
    let mut written = vec![];
    for format in &formats {
        match format.as_str() {
            "obj" => {
                let units = match args.get("units").and_then(Value::as_str).unwrap_or("cm") {
                    "mm" => crate::obj_export::Units::Millimetres,
                    "m" => crate::obj_export::Units::Metres,
                    _ => crate::obj_export::Units::Centimetres,
                };
                let file = out.join(format!("{stem}.obj"));
                let summary = crate::obj_export::write(
                    &crate::obj_export::ObjScene {
                        template: &project.template,
                        garment: &scene.garment,
                        state: &scene.state,
                        images: &[],
                        avatar: None,
                        atlas: None,
                    },
                    &crate::obj_export::ObjOptions {
                        units,
                        weld: args.get("weld").and_then(Value::as_bool).unwrap_or(true),
                        quads: args.get("quads").and_then(Value::as_bool).unwrap_or(false),
                        ..Default::default()
                    },
                    &file,
                )?;
                written.push(json!({"format": "obj", "file": file.display().to_string(),
                    "units": units.label(), "vertices": summary.vertices, "faces": summary.faces}));
            }
            "fbx" => {
                let file = out.join(format!("{stem}.fbx"));
                crate::fbx_export::write(
                    &crate::fbx_export::FbxScene {
                        template: &project.template,
                        garment: &scene.garment,
                        state: &scene.state,
                        images: &[],
                        avatar,
                        take: None,
                    },
                    &file,
                )?;
                written.push(
                    json!({"format": "fbx", "file": file.display().to_string(), "units": "cm"}),
                );
            }
            "glb" => {
                let file = out.join(format!("{stem}.glb"));
                crate::gltf_export::write(
                    &crate::gltf_export::GltfScene {
                        template: &project.template,
                        garment: &scene.garment,
                        state: &scene.state,
                        images: &[],
                        avatar,
                        take: None,
                    },
                    &file,
                )?;
                written.push(
                    json!({"format": "glb", "file": file.display().to_string(), "units": "m"}),
                );
            }
            "dxf_aama" | "dxf_astm" => {
                let dialect = if format == "dxf_astm" {
                    dxf_aama::Dialect::Astm
                } else {
                    dxf_aama::Dialect::Aama
                };
                let file = out.join(format!("{stem}.dxf"));
                written.push(write_dxf(&project.template, &file, dialect)?);
            }
            "svg" => {
                let file = out.join(format!("{stem}.svg"));
                std::fs::write(&file, export::pattern_svg(&project.template))
                    .map_err(|e| e.to_string())?;
                written.push(json!({"format": "svg", "file": file.display().to_string()}));
            }
            "project" => {
                let file = out.join(format!("{stem}.fashioncraft.json"));
                save(&project, &file)?;
                written.push(json!({"format": "project", "file": file.display().to_string()}));
            }
            other => return Err(format!("Unknown format {other}")),
        }
    }
    Ok(json!({"draped": project.state.as_ref().is_some_and(|s| s.time > 0.), "written": written}))
}

fn write_dxf(
    template: &GarmentTemplate,
    file: &Path,
    dialect: dxf_aama::Dialect,
) -> Result<Value, String> {
    let units = dxf_aama::Units::Millimetres;
    let grading::dxf::Export { pieces, mut table } = grading::dxf::export(
        template,
        &dxf_aama::template::PieceOptions::default(),
        units,
        dialect,
    )?;
    if let Some(table) = &mut table {
        table.name = grading::rul::size_word(
            &file
                .file_stem()
                .map(|s| s.to_string_lossy().to_uppercase())
                .unwrap_or_default(),
        );
    }
    let bytes = dxf_aama::write(
        &pieces,
        &dxf_aama::WriteOptions {
            dialect,
            units,
            style: template.name.clone(),
            sample_size: table.as_ref().map_or(String::new(), |t| t.sample.clone()),
            author: dxf_aama::template::author(),
            created: Some(dxf_aama::template::now_utc()),
            grade_rule_table: table.as_ref().map(|t| t.name.clone()).unwrap_or_default(),
        },
    )?;
    std::fs::write(file, bytes).map_err(|e| e.to_string())?;
    let mut result = json!({"format": dialect.label(), "file": file.display().to_string(), "pieces": pieces.len(), "units": "mm"});
    if let Some(table) = &table {
        let rul = file.with_extension("rul");
        std::fs::write(&rul, grading::rul::write(table)?).map_err(|e| e.to_string())?;
        result["rule_table"] = json!(rul.display().to_string());
    }
    Ok(result)
}

// ---------------------------------------------------------------------------------------------
// Preview sheet

/// Turn views of the garment on the avatar, drawn on the CPU (orthographic, z-buffered, flat
/// shaded): a turnaround sheet to check a drape without opening a 3D tool.
fn preview(args: &Value) -> Result<Value, String> {
    let path = path_arg(args, "project")?;
    let file = path_arg(args, "file")?;
    let project = load(&path)?;
    let scene = project.compile()?;
    let size = args
        .get("size")
        .and_then(Value::as_u64)
        .unwrap_or(512)
        .clamp(128, 2048) as u32;
    let views = args.get("views").and_then(Value::as_u64).unwrap_or(4);
    let angles: Vec<f64> = match views {
        8 => (0..8).map(|i| i as f64 * 45.).collect(),
        _ => vec![0., 90., 180., 270.],
    };
    let hide_avatar = args
        .get("hide_avatar")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let body = &scene.collider.surface;
    let cloth: Vec<[usize; 3]> = scene
        .garment
        .mesh
        .triangles
        .iter()
        .map(|t| t.vertices)
        .collect();
    let mut piece_of = vec![0usize; cloth.len()];
    for (k, range) in scene.garment.panels.iter().enumerate() {
        for t in range.triangles.clone() {
            if let Some(slot) = piece_of.get_mut(t) {
                *slot = k;
            }
        }
    }
    // Frame: the garment and, when shown, the body.
    let mut pts: Vec<DVec3> = scene.state.x.clone();
    if !hide_avatar {
        pts.extend(body.vertices.iter().copied());
    }
    let (lo, hi) = pts.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), v| (lo.min(*v), hi.max(*v)),
    );
    let centre = (lo + hi) * 0.5;
    let half = ((hi - lo).max_element() * 0.55).max(1e-3);
    const PALETTE: [[f64; 3]; 8] = [
        [0.80, 0.33, 0.27],
        [0.27, 0.52, 0.80],
        [0.36, 0.70, 0.38],
        [0.85, 0.66, 0.25],
        [0.60, 0.40, 0.75],
        [0.25, 0.70, 0.70],
        [0.85, 0.45, 0.60],
        [0.55, 0.55, 0.30],
    ];
    let mut sheet = image::RgbImage::new(size * angles.len() as u32, size);
    for (k, angle) in angles.iter().enumerate() {
        let (sn, cs) = angle.to_radians().sin_cos();
        // Camera looks along -Z of the rotated frame: front view sees the avatar's +Z side.
        let project_pt = |p: DVec3| {
            let q = p - centre;
            let x = q.x * cs - q.z * sn;
            let z = q.x * sn + q.z * cs;
            DVec3::new(
                (x / half * 0.5 + 0.5) * size as f64,
                (0.5 - q.y / half * 0.5) * size as f64,
                z,
            )
        };
        let mut depth = vec![f64::NEG_INFINITY; (size * size) as usize];
        let mut colour = vec![[0.93f64, 0.93, 0.91]; (size * size) as usize];
        let mut draw = |a: DVec3, b: DVec3, c: DVec3, base: [f64; 3], world: [DVec3; 3]| {
            let n = (world[1] - world[0]).cross(world[2] - world[0]);
            let len = n.length();
            if len < 1e-14 {
                return;
            }
            let n = n / len;
            let view = DVec3::new(sn, 0., cs);
            let light = (n.dot(view)).abs() * 0.75 + 0.25;
            let minx = a.x.min(b.x).min(c.x).floor().max(0.) as i64;
            let maxx = a.x.max(b.x).max(c.x).ceil().min(size as f64 - 1.) as i64;
            let miny = a.y.min(b.y).min(c.y).floor().max(0.) as i64;
            let maxy = a.y.max(b.y).max(c.y).ceil().min(size as f64 - 1.) as i64;
            let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
            if area.abs() < 1e-12 {
                return;
            }
            for y in miny..=maxy {
                for x in minx..=maxx {
                    let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                    let w0 = ((b.x - px) * (c.y - py) - (b.y - py) * (c.x - px)) / area;
                    let w1 = ((c.x - px) * (a.y - py) - (c.y - py) * (a.x - px)) / area;
                    let w2 = 1. - w0 - w1;
                    if w0 < 0. || w1 < 0. || w2 < 0. {
                        continue;
                    }
                    let z = w0 * a.z + w1 * b.z + w2 * c.z;
                    let i = (y as u32 * size + x as u32) as usize;
                    if z > depth[i] {
                        depth[i] = z;
                        colour[i] = base.map(|v| v * light);
                    }
                }
            }
        };
        if !hide_avatar {
            for t in &body.triangles {
                let w = t.map(|i| body.vertices[i]);
                draw(
                    project_pt(w[0]),
                    project_pt(w[1]),
                    project_pt(w[2]),
                    [0.55, 0.55, 0.57],
                    w,
                );
            }
        }
        for (t, tri) in cloth.iter().enumerate() {
            let w = tri.map(|i| scene.state.x[i]);
            // Cloth drawn a hair in front so it wins ties with skin it rests on.
            let lift = |p: DVec3| project_pt(p) + DVec3::new(0., 0., 1e-4);
            draw(
                lift(w[0]),
                lift(w[1]),
                lift(w[2]),
                PALETTE[piece_of[t] % PALETTE.len()],
                w,
            );
        }
        for y in 0..size {
            for x in 0..size {
                let c = colour[(y * size + x) as usize];
                sheet.put_pixel(
                    k as u32 * size + x,
                    y,
                    image::Rgb(c.map(|v| (v.clamp(0., 1.) * 255.) as u8)),
                );
            }
        }
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    sheet.save(&file).map_err(|e| e.to_string())?;
    let legend: Vec<Value> = scene
        .garment
        .panels
        .iter()
        .enumerate()
        .map(|(k, r)| {
            let name = project
                .template
                .panels
                .iter()
                .find(|p| p.id == r.id)
                .map_or(r.id.clone(), |p| p.name.clone());
            let c = PALETTE[k % PALETTE.len()].map(|v| (v * 255.) as u8);
            json!({"piece": name, "colour": format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])})
        })
        .collect();
    Ok(
        json!({"file": file.display().to_string(), "views_degrees": angles, "draped": scene.state.time > 0.,
        "legend": legend, "note": "Views turn about the vertical axis: 0 = front, 90 = the avatar's left side, 180 = back"}),
    )
}

// ---------------------------------------------------------------------------------------------
// MCP over stdio

const SERVER_INSTRUCTIONS: &str = "FashionCraft pipeline: turn 2D sewing patterns (DXF-AAMA/ASTM) into 3D garments without a window: import, arrange on an avatar, sew, drape on the CPU, export OBJ/FBX/GLB/DXF. Call pipeline_guide first. All paths are absolute; every tool reads and writes a project JSON.";

/// Answer one JSON-RPC message; `None` for notifications.
pub fn handle_mcp(message: &Value) -> Option<Value> {
    let id = message.get("id").cloned();
    let method = message.get("method").and_then(Value::as_str).unwrap_or("");
    let id = id?; // notifications get no answer
    let result = match method {
        "initialize" => {
            let version = message
                .pointer("/params/protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("2025-06-18");
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "fashioncraft-pipeline", "version": env!("CARGO_PKG_VERSION")},
                "instructions": SERVER_INSTRUCTIONS,
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools().iter().map(|t| json!({
            "name": t.name, "description": t.description, "inputSchema": t.input_schema})).collect::<Vec<_>>()}),
        "tools/call" => {
            let name = message
                .pointer("/params/name")
                .and_then(Value::as_str)
                .unwrap_or("");
            let empty = json!({});
            let args = message.pointer("/params/arguments").unwrap_or(&empty);
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| call(name, args))) {
                Ok(Ok(value)) => {
                    json!({"content": [{"type": "text", "text": serde_json::to_string_pretty(&value).unwrap_or_default()}],
                    "structuredContent": value, "isError": false})
                }
                Ok(Err(e)) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
                Err(_) => {
                    json!({"content": [{"type": "text", "text": format!("{name} failed unexpectedly (internal panic); the project file was not changed by the failing step")}], "isError": true})
                }
            }
        }
        _ => {
            return Some(json!({"jsonrpc": "2.0", "id": id,
                "error": {"code": -32601, "message": format!("method not found: {method}")}}));
        }
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

/// Serve MCP over newline-delimited JSON-RPC until the input closes.
pub fn serve_mcp(input: impl BufRead, mut output: impl Write) {
    for line in input.lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let answer = match serde_json::from_str::<Value>(&line) {
            Ok(message) => handle_mcp(&message),
            Err(e) => Some(json!({"jsonrpc": "2.0", "id": null,
                "error": {"code": -32700, "message": format!("parse error: {e}")}})),
        };
        if let Some(answer) = answer {
            let _ = writeln!(output, "{answer}");
            let _ = output.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchors_guessed_from_names() {
        assert_eq!(guess_anchor("CN_Kirtle_Front"), Some("torso-middle-front"));
        assert_eq!(
            guess_anchor("CN_Kirtle_Back_L"),
            Some("torso-middle-back-left")
        );
        assert_eq!(guess_anchor("Manga derecha"), Some("upper-arm-right-outer"));
        assert_eq!(
            guess_anchor("CN_Chemise_Sleeve_L"),
            Some("upper-arm-left-outer")
        );
        assert_eq!(guess_anchor("Skirt gore front"), Some("torso-lower-front"));
        assert_eq!(guess_anchor("Espalda"), Some("torso-middle-back"));
        assert_eq!(guess_anchor("Gusset_L"), Some("torso-middle-left"));
        assert_eq!(guess_anchor("Piece 7"), None);
        for id in ANCHOR_IDS {
            assert!(
                arrangement::ArrangementSet::from_json(include_str!(
                    "../assets/makehuman/arrangement.json"
                ))
                .unwrap()
                .anchors
                .iter()
                .any(|a| a.id == *id),
                "{id} is not a bundled anchor"
            );
        }
    }

    #[test]
    fn mcp_lists_tools_and_answers_errors() {
        let init = handle_mcp(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": "2025-06-18"}}))
        .unwrap();
        assert_eq!(
            init["result"]["serverInfo"]["name"],
            "fashioncraft-pipeline"
        );
        assert!(
            handle_mcp(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none()
        );
        let list = handle_mcp(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})).unwrap();
        let names: Vec<&str> = list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert!(names.contains(&"import_pattern") && names.contains(&"drape"));
        let bad = handle_mcp(&json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": {"name": "describe_project", "arguments": {"project": "relative.json"}}}))
        .unwrap();
        assert_eq!(bad["result"]["isError"], true);
    }
}
