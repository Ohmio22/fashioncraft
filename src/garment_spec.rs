//! A garment described in a few words: what a model can read off a photo or a request in one
//! call (kind, silhouette, length, neckline, straps or sleeves, how the bodice is shaped, the
//! skirt, a slit, the closure, the fabric and its colour), and the avatar's measurements a
//! pattern is drafted from.
//!
//! "Left" and "right" in piece and segment names are as one looks at the pattern from the
//! front, as in every drafted base: the wearer's left is "right". A slit's side in the spec
//! is the wearer's own.
use crate::avatar::SurfaceMesh;
use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// What garment it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Dress,
    Top,
    Skirt,
}

/// How close it fits and how the skirt falls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Silhouette {
    /// Close at bust and waist, the skirt straight over the hip (sheath, pencil).
    Fitted,
    /// Fitted bodice, the skirt widening gently.
    #[default]
    ALine,
    /// Fitted bodice, a full flared skirt.
    FitAndFlare,
    /// Loose, no waist shaping.
    Shift,
}

/// Where the hem falls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Length {
    /// Tops: above the waist.
    Crop,
    /// Tops: at the waist.
    Waist,
    /// Tops: at the hip.
    Hip,
    Mini,
    Knee,
    Midi,
    Ankle,
    Floor,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Neckline {
    #[default]
    Round,
    Scoop,
    V,
    Square,
    Sweetheart,
    /// Draped in folds below the throat: the front cut on the bias with extra length at the
    /// centre.
    Cowl,
    /// Wide and shallow, shoulder to shoulder.
    Boat,
    /// Straight across.
    Straight,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Straps {
    /// Shoulders cut on, no sleeves (a tank or shift).
    #[default]
    Sleeveless,
    /// Straps about 6 cm wide.
    WideStraps,
    /// Narrow straps, 2 cm.
    Spaghetti,
    /// Straps rising to the neck.
    Halter,
    Strapless,
    ShortSleeves,
    LongSleeves,
}

/// How the bodice takes the body's shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bodice {
    /// Side seams only.
    Plain,
    /// Waist darts front and back.
    Darts,
    /// The front gathered into the side seams in horizontal folds.
    Ruched,
    /// Two fronts crossing from each shoulder to the opposite waist, gathered at the sides.
    Crossed,
    /// The front gathered into the waist seam.
    Gathered,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Skirt {
    /// Shaped by the silhouette.
    #[default]
    Plain,
    /// A full skirt gathered into the waist.
    Gathered,
    /// Shorter in front, longer behind.
    HighLow,
    /// Wider tiers, each gathered onto the one above.
    Tiers,
    /// A gathered ruffle along the hem.
    RuffleHem,
}

/// Where a slit opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlitAt {
    /// The wearer's left side seam.
    Left,
    /// The wearer's right side seam.
    Right,
    Front,
    Back,
    /// Over the wearer's left leg, in front.
    FrontLeft,
    /// Over the wearer's right leg, in front.
    FrontRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slit {
    pub position: SlitAt,
    /// From the hem up, cm.
    pub height_cm: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Closure {
    #[default]
    None,
    BackZip,
    SideZip,
    FrontButtons,
}

/// A garment as a model reads it off a photo or a request. Every field has a default, so a
/// spec says only what it knows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GarmentSpec {
    pub kind: Kind,
    pub silhouette: Silhouette,
    /// Knee for dresses and skirts, hip for tops.
    pub length: Option<Length>,
    /// Instead of `length`: the skirt from the waist down (dresses, skirts) or the top from
    /// the shoulder down, cm.
    pub length_cm: Option<f64>,
    pub neckline: Neckline,
    /// How deep the neckline drops below its ends (a cowl: how far its folds fall), cm.
    pub neckline_depth_cm: Option<f64>,
    pub straps: Straps,
    /// Darts unless the silhouette is a shift (plain).
    pub bodice: Option<Bodice>,
    /// How much longer a ruched or crossed front is than the back, gathered into the sides:
    /// 1.5 when ruched; a crossed front is not gathered unless it is given.
    pub ruching: Option<f64>,
    pub skirt: Skirt,
    /// Tiers' count, 2 to 4 (3).
    pub tiers: Option<u32>,
    /// A high-low hem: how much shorter the front is than the back at the centre, cm.
    pub high_low_cm: Option<f64>,
    pub slit: Option<Slit>,
    pub closure: Closure,
    /// A fabric preset (`crate::fabrics::PRESETS`); satin, charmeuse, chiffon and crepe are
    /// cut from silk.
    pub fabric: Option<String>,
    pub color_rgb: Option<[u8; 3]>,
}

/// The fields of a spec and their values, as a JSON schema's properties (the garment_spec
/// tool's).
pub fn schema_properties() -> Value {
    json!({
        "kind": {"type": "string", "enum": ["dress", "top", "skirt"]},
        "silhouette": {"type": "string", "enum": ["fitted", "a_line", "fit_and_flare", "shift"], "description": "fitted: close, straight skirt; a_line (default); fit_and_flare: full skirt; shift: loose"},
        "length": {"type": "string", "enum": ["crop", "waist", "hip", "mini", "knee", "midi", "ankle", "floor"], "description": "crop/waist/hip for tops; knee by default"},
        "length_cm": {"type": "number", "description": "Instead of length: the skirt from the waist down, or a top from the shoulder"},
        "neckline": {"type": "string", "enum": ["round", "scoop", "v", "square", "sweetheart", "cowl", "boat", "straight"]},
        "neckline_depth_cm": {"type": "number", "description": "How far it drops below its ends; a cowl: how far its folds fall"},
        "straps": {"type": "string", "enum": ["sleeveless", "wide_straps", "spaghetti", "halter", "strapless", "short_sleeves", "long_sleeves"]},
        "bodice": {"type": "string", "enum": ["plain", "darts", "ruched", "crossed", "gathered"], "description": "darts by default; ruched: gathered into the side seams; crossed: two fronts crossing, gathered"},
        "ruching": {"type": "number", "description": "Front length over back: ruched 1.5 by default; crossed is a plain wrap unless given (1.2-2)"},
        "skirt": {"type": "string", "enum": ["plain", "gathered", "high_low", "tiers", "ruffle_hem"]},
        "tiers": {"type": "integer", "minimum": 2, "maximum": 4},
        "high_low_cm": {"type": "number", "description": "How much shorter the front is at the centre"},
        "slit": {
            "type": "object",
            "properties": {
                "position": {"type": "string", "enum": ["left", "right", "front", "back", "front_left", "front_right"], "description": "The wearer's side: left is on the right of a photo from the front"},
                "height_cm": {"type": "number", "description": "From the hem up"}
            },
            "required": ["position", "height_cm"]
        },
        "closure": {"type": "string", "enum": ["none", "back_zip", "side_zip", "front_buttons"]},
        "fabric": {"type": "string", "description": "cotton, jersey, wool, denim, leather, silk, linen, nylon, stretch; satin, charmeuse, chiffon or crepe are cut from silk"},
        "color_rgb": {"type": "array", "items": {"type": "integer", "minimum": 0, "maximum": 255}, "minItems": 3, "maxItems": 3}
    })
}

/// The avatar as a pattern is drafted for it: girths, the heights they are taken at, and
/// where shoulders, legs and arms are. Metres, the floor at `floor_y`.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub height: f64,
    pub floor_y: f64,
    pub bust: f64,
    pub waist: f64,
    pub hip: f64,
    /// Shoulder to wrist along the joints.
    pub arm: f64,
    /// The top of the shoulders beside the neck, where draft_garment puts a dress's shoulder
    /// line (the shoulder joints and 9 cm).
    pub shoulder_y: f64,
    /// Between the shoulder joints.
    pub shoulders: f64,
    pub bust_y: f64,
    pub waist_y: f64,
    pub hip_y: f64,
    /// The +x leg's hip, knee and ankle joints, (x, y).
    pub leg: [DVec2; 3],
    /// Shoulder and elbow joints of each arm, the +x arm (the avatar's left) first.
    pub arms: [[DVec3; 2]; 2],
    /// The torso's girth by height, (y, girth), every 2 cm from the hip to below the
    /// shoulders.
    pub torso: Vec<(f64, f64)>,
}

impl Body {
    /// Measures `surface` with its joints, as the avatar editor does.
    pub fn measure(
        surface: &SurfaceMesh,
        joints: &BTreeMap<String, DVec3>,
    ) -> Result<Self, String> {
        let m = crate::avatar_shape::measure(surface, joints)?;
        let [bust_y, waist_y, hip_y] = crate::avatar_shape::girth_heights(surface, joints)?;
        let joint = |id: &str| {
            joints
                .get(id)
                .copied()
                .ok_or_else(|| format!("The avatar lacks the joint {id}"))
        };
        let (l, r) = (joint("joint-l-shoulder")?, joint("joint-r-shoulder")?);
        let floor_y = surface
            .vertices
            .iter()
            .map(|v| v.y)
            .fold(f64::INFINITY, f64::min);
        let xy = |p: DVec3| DVec2::new(p.x.abs(), p.y);
        let mut torso = Vec::new();
        let mut y = hip_y;
        while y < l.y.max(r.y) - 0.04 {
            if let Some(g) = crate::avatar_shape::torso_girth(surface, joints, y)? {
                torso.push((y, g));
            }
            y += 0.02;
        }
        Ok(Self {
            height: m.height_m,
            floor_y,
            bust: m.bust_m,
            waist: m.waist_m,
            hip: m.hip_m,
            arm: m.arm_m,
            shoulder_y: l.y.max(r.y) + 0.09,
            shoulders: l.distance(r),
            bust_y,
            waist_y,
            hip_y,
            leg: [
                xy(joint("joint-l-upper-leg")?),
                xy(joint("joint-l-knee")?),
                xy(joint("joint-l-ankle")?),
            ],
            arms: [[l, joint("joint-l-elbow")?], [r, joint("joint-r-elbow")?]],
            torso,
        })
    }

    /// Loads an avatar OBJ with its joints (its sidecar) and measures it.
    pub fn of_avatar(path: &std::path::Path) -> Result<Self, String> {
        let surface = SurfaceMesh::load_obj(path)?;
        let sidecar = crate::garment::arrangement::load_sidecar(path)?
            .ok_or("This avatar's joints are unknown")?;
        let joints = sidecar
            .landmarks
            .into_iter()
            .map(|l| (l.id, l.position_m))
            .collect();
        Self::measure(&surface, &joints)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_value_in_the_schema_is_a_spec() {
        let props = schema_properties();
        for (field, p) in props.as_object().unwrap() {
            for v in p["enum"].as_array().into_iter().flatten() {
                let parsed: Result<GarmentSpec, _> =
                    serde_json::from_value(json!({ field.as_str(): v }));
                assert!(parsed.is_ok(), "{field}: {v}");
            }
        }
        for v in props["slit"]["properties"]["position"]["enum"]
            .as_array()
            .unwrap()
        {
            let parsed: Result<GarmentSpec, _> =
                serde_json::from_value(json!({"slit": {"position": v, "height_cm": 20}}));
            assert!(parsed.is_ok(), "{v}");
        }
        // And nothing else.
        assert!(serde_json::from_value::<GarmentSpec>(json!({"colour": "red"})).is_err());
    }
}
