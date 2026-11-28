//! Garment specs built and draped without a window: each spec in a bench file (by default
//! `evals/garment-specs/bench.json`) is compiled for an avatar (the mannequin), simulated
//! until the cloth is at rest or a time limit, and checked as check_garment checks it. Writes
//! `report.md` and `report.json` to the output folder, each pattern as an SVG and each drape
//! as an OBJ.
//!
//! cargo run --release --bin spec-bench -- [--only red-gown] [--seconds 12] [--gpu]
use clap::Parser;
use fashioncraft::{
    agent_check, agent_ops,
    fitting::FittingProject,
    garment::{GarmentTemplate, export, presets::GarmentKind},
    garment_spec::{self, Body, GarmentSpec},
    vbd::{VbdSettings, VbdSolver},
};
use serde_json::{Value, json};
use std::{fs, path::PathBuf, time::Instant};

#[derive(Parser)]
#[command(about = "Build garment specs and drape them headless")]
struct Args {
    #[arg(long, default_value = "evals/garment-specs/bench.json")]
    specs: PathBuf,
    #[arg(long, default_value = "assets/makehuman/mannequin.obj")]
    avatar: PathBuf,
    #[arg(long, default_value = "output/spec-bench")]
    output: PathBuf,
    /// Only the specs whose ids contain one of these comma-separated words.
    #[arg(long)]
    only: Option<String>,
    /// Most simulated seconds per spec.
    #[arg(long, default_value_t = 10.)]
    seconds: f64,
    /// Patterns only: no simulation.
    #[arg(long)]
    no_sim: bool,
    /// Hardware GPU VBD, as the window uses when it can (desktop builds).
    #[arg(long)]
    gpu: bool,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    fs::create_dir_all(&args.output)?;
    let bench: Value = serde_json::from_str(&fs::read_to_string(&args.specs)?)?;
    let body = Body::of_avatar(&args.avatar)?;
    // Sleeves start clear of the arms, as in the window.
    let vertices = fashioncraft::avatar::SurfaceMesh::load_obj(&args.avatar)?.vertices;
    let words: Vec<String> = args
        .only
        .as_deref()
        .map(|o| o.split(',').map(str::to_owned).collect())
        .unwrap_or_default();
    #[cfg(feature = "desktop")]
    let gpu = if args.gpu { Some(gpu()?) } else { None };
    #[cfg(not(feature = "desktop"))]
    if args.gpu {
        return Err("Rebuild with desktop for --gpu".into());
    }
    let mut rows = Vec::new();
    for case in bench["specs"].as_array().ok_or("no specs")? {
        let id = case["id"].as_str().ok_or("a spec without id")?;
        if !words.is_empty() && !words.iter().any(|w| id.contains(w.as_str())) {
            continue;
        }
        let spec: GarmentSpec = serde_json::from_value(case["spec"].clone())?;
        let started = Instant::now();
        let built = match garment_spec::compile(&spec, &body, Some(&vertices)) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("{id}: {e}");
                rows.push(json!({"id": id, "error": e}));
                continue;
            }
        };
        let compile_ms = started.elapsed().as_secs_f64() * 1000.;
        fs::write(args.output.join(format!("{id}.svg")), svg(&built.template))?;
        let mut row = json!({
            "id": id,
            "summary": built.summary,
            "notes": built.notes,
            "pieces": built.template.panels.len(),
            "seams": built.template.seams.len(),
            "compile_ms": (compile_ms * 10.).round() / 10.,
        });
        if !args.no_sim {
            #[cfg(feature = "desktop")]
            let sim = drape(&args, &body, &built.template, id, gpu.as_ref());
            #[cfg(not(feature = "desktop"))]
            let sim = drape(&args, &body, &built.template, id);
            match sim {
                Ok(v) => {
                    for (k, x) in v.as_object().into_iter().flatten() {
                        row[k] = x.clone();
                    }
                }
                Err(e) => row["error"] = json!(e.to_string()),
            }
        }
        eprintln!("{id}: {}", row);
        rows.push(row);
    }
    fs::write(
        args.output.join("report.json"),
        serde_json::to_string_pretty(&json!({"avatar": args.avatar, "rows": rows}))?,
    )?;
    fs::write(args.output.join("report.md"), report(&rows))?;
    Ok(())
}

#[cfg(feature = "desktop")]
fn gpu() -> Result<fashioncraft::gpu_vbd::GpuVbd, Box<dyn std::error::Error>> {
    use eframe::wgpu;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))?;
    if adapter.get_info().device_type == wgpu::DeviceType::Cpu {
        return Err("No hardware GPU".into());
    }
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("spec bench VBD"),
        required_features: adapter.features()
            & (wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::SUBGROUP),
        ..Default::default()
    }))?;
    Ok(fashioncraft::gpu_vbd::GpuVbd::new(device, queue))
}

/// Simulates `template` on the avatar until the cloth rests (the check's thresholds, after a
/// second) or `args.seconds`, then checks it.
fn drape(
    args: &Args,
    body: &Body,
    template: &GarmentTemplate,
    id: &str,
    #[cfg(feature = "desktop")] gpu: Option<&fashioncraft::gpu_vbd::GpuVbd>,
) -> Result<Value, Box<dyn std::error::Error>> {
    let mut project = FittingProject::basic(GarmentKind::Tshirt, 2, args.avatar.clone());
    project.template = template.clone();
    let mut scene = project.compile()?;
    let mut solver = VbdSolver::new(
        scene.garment.clone(),
        Some(&scene.collider.surface),
        &scene.state,
    )?;
    // The window's defaults.
    let settings = VbdSettings {
        dt: 1. / 120.,
        iterations: 24,
        friction: 0.3,
        ..Default::default()
    };
    let started = Instant::now();
    let mut at_rest = None;
    let mut steps = 0;
    while scene.state.time < args.seconds {
        #[cfg(feature = "desktop")]
        match gpu {
            Some(g) => g.step(&mut solver, &mut scene.state, &settings, None)?,
            None => solver.step(&mut scene.state, &settings, None)?,
        };
        #[cfg(not(feature = "desktop"))]
        solver.step(&mut scene.state, &settings, None)?;
        steps += 1;
        if steps % 30 == 0 && scene.state.time >= 1. && rest(&scene.state.v) {
            at_rest = Some(scene.state.time);
            break;
        }
    }
    let wall = started.elapsed().as_secs_f64();
    fs::write(
        args.output.join(format!("{id}.obj")),
        export::obj(&scene.garment, &scene.state),
    )?;
    let report = agent_check::check(&agent_check::Input {
        template,
        live: agent_ops::Live {
            garment: &scene.garment,
            x: &scene.state.x,
            simulated: true,
        },
        v: &scene.state.v,
        body: Some(&scene.collider),
        pressure: None,
        body_cm: Some([
            body.height * 100.,
            body.bust * 100.,
            body.waist * 100.,
            body.hip * 100.,
            body.arm * 100.,
            0.,
        ]),
    });
    let max_gap = scene
        .garment
        .seams
        .iter()
        .map(|s| s.max_gap(&scene.state.x))
        .fold(0., f64::max);
    let count = |k: &str| report[k].as_array().map_or(0, Vec::len);
    Ok(json!({
        "vertices": scene.state.x.len(),
        // Where the drape sits on the body: its top (straps on the shoulders?) and the
        // bodice's waist seam against the avatar's measured waist.
        "top_cm": (scene.state.x.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max) * 1000.).round() / 10.,
        "waist_seam_cm": waist_seam(&scene.garment, &scene.state.x).map(|y| (y * 1000.).round() / 10.),
        "body_waist_cm": (body.waist_y * 1000.).round() / 10.,
        "fastest": fastest(&scene.garment, &scene.state.v),
        // How far over the bust points the cloth reaches, and side seams standing off the body.
        "bust_cover_cm": report["bust_cover"]["cm_over_bust_point"],
        "side_fins": report["side_fins"],
        "simulated_s": (scene.state.time * 100.).round() / 100.,
        "at_rest_s": at_rest.map(|t| (t * 100.).round() / 100.),
        "wall_s": (wall * 10.).round() / 10.,
        "seams_total": report["seams"]["total"],
        "seams_open": report["seams"]["open"].as_array().map_or(0, Vec::len),
        "max_gap_mm": (max_gap * 10000.).round() / 10.,
        "strain_spots": count("strain_over_limit"),
        "small_spots": count("small_spots"),
        "inside_body": count("inside_body"),
        "ok": report["ok"],
        "problems": report["problems"],
    }))
}

/// Mean height of the bodice fronts' waist segments, metres, if the garment has them.
fn waist_seam(garment: &fashioncraft::garment::CompiledGarment, x: &[glam::DVec3]) -> Option<f64> {
    let ys: Vec<f64> = garment
        .panels
        .iter()
        .filter(|p| p.id.starts_with("bodice-front"))
        .flat_map(|p| p.boundaries.iter())
        .filter(|(name, _)| name.starts_with("waist") || name.starts_with("hem"))
        .flat_map(|(_, vertices)| vertices.iter().map(|&v| x[v].y))
        .collect();
    (!ys.is_empty()).then(|| ys.iter().sum::<f64>() / ys.len() as f64)
}

/// The fastest-moving point at the end, as (piece, cm across, cm down, cm/s): what keeps a
/// drape from resting.
fn fastest(garment: &fashioncraft::garment::CompiledGarment, v: &[glam::DVec3]) -> Value {
    let Some((i, speed)) = v
        .iter()
        .map(|x| x.length())
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1))
    else {
        return Value::Null;
    };
    let piece = garment
        .panels
        .iter()
        .find(|p| p.vertices.contains(&i))
        .map_or("", |p| p.id.as_str());
    let uv = garment.mesh.uv[i];
    json!([
        piece,
        (uv.x * 1000.).round() / 10.,
        (uv.y * 1000.).round() / 10.,
        (speed * 1000.).round() / 10.
    ])
}

fn rest(v: &[glam::DVec3]) -> bool {
    let n = v.len().max(1) as f64;
    let rms = (v.iter().map(|x| x.length_squared()).sum::<f64>() / n).sqrt();
    let max = v.iter().map(|x| x.length()).fold(0., f64::max);
    rms <= agent_check::SETTLED_RMS_SPEED && max <= agent_check::SETTLED_MAX_SPEED
}

/// The pieces' outlines side by side, centimetres, with segment names.
fn svg(t: &GarmentTemplate) -> String {
    let mut out = String::new();
    let mut x0 = 0.;
    let mut height: f64 = 0.;
    let mut body = String::new();
    for panel in &t.panels {
        let Some(poly) = &panel.polygon else { continue };
        let mut path = String::new();
        for i in 0..poly.points.len() {
            let Ok(points) = poly.edge_points(i) else {
                continue;
            };
            for (k, p) in points.iter().enumerate() {
                let c = if i == 0 && k == 0 { 'M' } else { 'L' };
                path.push_str(&format!("{c}{:.1},{:.1} ", (x0 + p.x) * 100., p.y * 100.));
            }
            let mid = points[points.len() / 2];
            body.push_str(&format!(
                "<text x='{:.1}' y='{:.1}' font-size='1.6'>{}</text>",
                (x0 + mid.x) * 100.,
                mid.y * 100.,
                poly.edges[i]
            ));
        }
        body.push_str(&format!(
            "<path d='{path}Z' fill='none' stroke='black' stroke-width='0.2'/><text x='{:.1}' y='-2' font-size='3'>{}</text>",
            x0 * 100.,
            panel.id
        ));
        x0 += panel.pattern.width + 0.05;
        height = height.max(panel.pattern.height);
    }
    out.push_str(&format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='-2 -6 {:.0} {:.0}' width='{:.0}mm' height='{:.0}mm'><rect x='-2' y='-6' width='100%' height='100%' fill='white'/>{body}</svg>",
        x0 * 100. + 4.,
        height * 100. + 8.,
        (x0 * 100. + 4.) * 2.,
        (height * 100. + 8.) * 2.
    ));
    out
}

fn report(rows: &[Value]) -> String {
    let mut md = String::from(
        "| spec | pieces | vertices | seams closed | max gap mm | at rest s | strain spots | inside body | wall s | ok |\n|---|---|---|---|---|---|---|---|---|---|\n",
    );
    for r in rows {
        if let Some(e) = r.get("error") {
            md.push_str(&format!(
                "| {} | error: {} |||||||||\n",
                r["id"].as_str().unwrap_or(""),
                e
            ));
            continue;
        }
        let total = r["seams_total"].as_u64().unwrap_or(0);
        let open = r["seams_open"].as_u64().unwrap_or(0);
        md.push_str(&format!(
            "| {} | {} | {} | {}/{} | {} | {} | {} | {} | {} | {} |\n",
            r["id"].as_str().unwrap_or(""),
            r["pieces"],
            r["vertices"],
            total - open.min(total),
            total,
            r["max_gap_mm"],
            r["at_rest_s"]
                .as_f64()
                .map_or("no".into(), |t| format!("{t}")),
            r["strain_spots"],
            r["inside_body"],
            r["wall_s"],
            r["ok"]
        ));
    }
    md
}
