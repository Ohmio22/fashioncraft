//! The headless pattern-to-garment pipeline end to end: a drafted garment goes out as DXF-AAMA,
//! comes back in as pieces with no placement and no seams, is laid around the avatar, sewn,
//! draped on the CPU and exported.
use fashioncraft::{fitting::FittingProject, garment::presets::GarmentKind, pipeline::call};
use serde_json::{Value, json};
use std::path::PathBuf;

fn avatar() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/makehuman/mannequin.obj")
}

fn run(tool: &str, args: Value) -> Value {
    match call(tool, &args) {
        Ok(v) => v,
        Err(e) => panic!("{tool} failed: {e}"),
    }
}

#[test]
fn dxf_pattern_becomes_a_draped_garment() {
    let dir = tempfile::tempdir().unwrap();
    let d = |name: &str| dir.path().join(name).display().to_string();

    // A drafted garment written out as a pattern file: the input a pattern CAD would give.
    let source = FittingProject::basic(GarmentKind::Tshirt, 1, avatar());
    source.save(&dir.path().join("source.json")).unwrap();
    let written = run(
        "export",
        json!({"project": d("source.json"), "out_dir": d("pattern"),
        "name": "tunic", "formats": ["dxf_aama"]}),
    );
    assert_eq!(written["written"][0]["pieces"], 2);

    let inspected = run("inspect_pattern", json!({"file": d("pattern/tunic.dxf")}));
    assert_eq!(inspected["dialect"], "DXF-AAMA");
    assert_eq!(inspected["pieces"].as_array().unwrap().len(), 2);

    let imported = run(
        "import_pattern",
        json!({"file": d("pattern/tunic.dxf"),
        "project": d("job/tunic.json"), "fabric": "linen", "mesh_mm": 40}),
    );
    let pieces = imported["pieces"].as_array().unwrap();
    assert_eq!(pieces.len(), 2);
    assert!(
        pieces
            .iter()
            .all(|p| !p["edges"].as_array().unwrap().is_empty())
    );
    assert!(
        imported["seams"].as_array().unwrap().is_empty(),
        "a DXF carries no seams"
    );

    let arranged = run("arrange", json!({"project": d("job/tunic.json")}));
    let placed = arranged["placed"].as_array().unwrap();
    assert_eq!(placed.len(), 2, "{arranged}");
    let anchors: Vec<&str> = placed
        .iter()
        .map(|p| p["anchor"].as_str().unwrap())
        .collect();
    assert!(
        anchors.contains(&"torso-middle-front") && anchors.contains(&"torso-middle-back"),
        "{anchors:?}"
    );

    let sewn = run(
        "sew",
        json!({"project": d("job/tunic.json"), "mode": "auto"}),
    );
    eprintln!("{}", serde_json::to_string_pretty(&sewn).unwrap());
    assert!(!sewn["added"].as_array().unwrap().is_empty(), "{sewn}");
    // What automatic sewing leaves (shoulders over the body look like openings to it): the
    // pattern maker names the rest. The drafted T-shirt sews shoulders, sleeve tops and
    // underarms front to back; DXF numbering names its outline edge_1..edge_14.
    let candidates = sewn["unsewn_candidates"].as_array().unwrap();
    for edge in ["edge_4", "edge_14"] {
        assert!(
            candidates
                .iter()
                .any(|c| c["a"]["edge"] == edge && c["b"]["edge"] == edge),
            "{edge} offered as a candidate"
        );
    }
    let seams: Vec<Value> = ["edge_4", "edge_5", "edge_7", "edge_11", "edge_13", "edge_14"]
        .iter()
        .map(|e| json!({"a": {"piece": "tshirt front", "edge": e}, "b": {"piece": "tshirt back", "edge": e}}))
        .collect();
    eprintln!("explicit: {}", serde_json::to_string(&seams).unwrap());
    let explicit = run(
        "sew",
        json!({"project": d("job/tunic.json"), "seams": seams}),
    );
    eprintln!("{}", serde_json::to_string_pretty(&explicit).unwrap());
    assert_eq!(
        explicit["seams_total"].as_u64().unwrap(),
        8,
        "two sides, two shoulders, two sleeve tops, two underarms"
    );

    let audit = run("audit_sewing", json!({"project": d("job/tunic.json")}));
    assert_eq!(audit["flagged"], 0, "{audit}");

    let draped = run(
        "drape",
        json!({"project": d("job/tunic.json"), "steps": 60, "threads": 2}),
    );
    eprintln!("{}", serde_json::to_string_pretty(&draped).unwrap());
    assert!(draped["simulated_time_s"].as_f64().unwrap() > 0.9);
    assert!(
        draped["max_seam_gap_mm"].as_f64().unwrap() < 30.,
        "{draped}"
    );

    let sheet = run(
        "preview",
        json!({"project": d("job/tunic.json"), "file": d("out/preview.png"), "size": 256}),
    );
    assert!(
        std::fs::metadata(dir.path().join("out/preview.png"))
            .unwrap()
            .len()
            > 1000,
        "{sheet}"
    );
    if let Ok(keep) = std::env::var("PIPELINE_KEEP") {
        run(
            "export",
            json!({"project": d("job/tunic.json"), "out_dir": keep, "name": "draped", "formats": ["project"]}),
        );
    }
    let out = run(
        "export",
        json!({"project": d("job/tunic.json"), "out_dir": d("out"),
        "name": "CN_Tunic", "formats": ["obj", "fbx", "glb", "dxf_aama", "svg", "project"]}),
    );
    assert_eq!(out["draped"], true);
    for f in out["written"].as_array().unwrap() {
        let file = PathBuf::from(f["file"].as_str().unwrap());
        assert!(
            std::fs::metadata(&file).unwrap().len() > 100,
            "{}",
            file.display()
        );
    }
    // The OBJ is in centimetres: a tunic on a 1.75 m body spans tens of centimetres.
    let obj = std::fs::read_to_string(dir.path().join("out/CN_Tunic.obj")).unwrap();
    let ys: Vec<f64> = obj
        .lines()
        .filter_map(|l| l.strip_prefix("v "))
        .filter_map(|l| l.split_whitespace().nth(1)?.parse().ok())
        .collect();
    let (lo, hi) = ys
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), &y| (a.min(y), b.max(y)));
    assert!(hi > 100. && hi - lo > 30., "OBJ Y range {lo}..{hi}");
}

#[test]
fn avatar_in_millimetres_is_converted() {
    let dir = tempfile::tempdir().unwrap();
    let mm_avatar = dir.path().join("body_mm.obj");
    let text = std::fs::read_to_string(avatar()).unwrap();
    let scaled: String = text
        .lines()
        .map(|l| match l.strip_prefix("v ") {
            Some(rest) => format!(
                "v {}\n",
                rest.split_whitespace()
                    .map(|v| (v.parse::<f64>().unwrap() * 1000.).to_string())
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            None => format!("{l}\n"),
        })
        .collect();
    std::fs::write(&mm_avatar, scaled).unwrap();
    let source = FittingProject::basic(GarmentKind::Tshirt, 0, avatar());
    source.save(&dir.path().join("source.json")).unwrap();
    let p = |n: &str| dir.path().join(n).display().to_string();
    run(
        "export",
        json!({"project": p("source.json"), "out_dir": p("pattern"), "name": "t", "formats": ["dxf_aama"]}),
    );
    let wrong = call(
        "import_pattern",
        &json!({"file": p("pattern/t.dxf"), "project": p("a.json"), "avatar": mm_avatar.display().to_string()}),
    );
    assert!(wrong.unwrap_err().contains("avatar_units"));
    let ok = run(
        "import_pattern",
        json!({"file": p("pattern/t.dxf"), "project": p("b.json"),
        "avatar": mm_avatar.display().to_string(), "avatar_units": "mm"}),
    );
    let h = ok["avatar_height_m"].as_f64().unwrap();
    assert!((1.5..2.0).contains(&h), "{h}");
}
