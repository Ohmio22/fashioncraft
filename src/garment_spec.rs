//! A garment described in a few words and built as a sewing pattern: the model describes,
//! FashionCraft builds. [`GarmentSpec`] is what a model can read off a photo or a request in
//! one call (kind, silhouette, length, neckline, straps or sleeves, how the bodice is shaped,
//! the skirt, a slit, the closure, the fabric and its colour); [`compile`] turns it into
//! pieces drafted from the avatar's own measurements, sewn and placed around it, ready to
//! simulate.
//!
//! The compiler works as a pattern maker does, on blocks and their transformations, never on
//! raw coordinates from the model:
//!
//! - a bodice block (bust, waist, shoulder line and underarm from the avatar) shaped by side
//!   seams and waist darts whose intake is the difference between bust and waist;
//! - necklines drawn between the neck points (or the straps' roots), each half a cubic curve;
//! - a cowl: the front's neckline raised into an arc above its ends, so the edge between the
//!   straps is longer than the body under it and falls into folds; the front is cut on the
//!   bias (slash and spread, simplified to its result);
//! - spaghetti and halter straps cut on the bodice, narrow, sewn front to back at the
//!   shoulder;
//! - ruching: the front made longer between underarm and waist and gathered (eased) into the
//!   side seams; crossed: two overlapping fronts from each shoulder to the opposite waist;
//! - a skirt block (waist, hip, hem) joined to the bodice at the waist: straight, A-line,
//!   flared, gathered (the waist eased), high-low (the hem curved), tiers and a ruffled hem
//!   (wider pieces gathered onto the one above);
//! - a slit: part of a seam left unsewn up to its height, on the side seam or on a seam cut
//!   for it at the front, the back or over a leg.
//!
//! "Left" and "right" in piece and segment names are as one looks at the pattern from the
//! front, as in every drafted base: the wearer's left is "right". A slit's side in the spec
//! is the wearer's own.
//!
//! Provenance: the vocabulary (necklines, skirt types, slits by height, tiers) is inspired by the
//! design parameters of GarmentCode (ETH Zürich, MIT licence) and the idea of a model filling
//! a garment description that code then builds follows ChatGarment (Apache-2.0); the drafting
//! is textbook pattern making. No code or data was taken from either, nor from FreeSewing.
use crate::avatar::SurfaceMesh;
use crate::garment::{
    GarmentTemplate,
    appearance::FabricAppearance,
    presets::{self, GarmentKind},
    seam::{BoundaryRef, SeamSpec, Side},
    template::{Panel, PanelWrap, Placement, Tack, TackPoint},
};
use crate::model::Pattern;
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

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Slit {
    pub position: SlitAt,
    /// From the hem up, cm.
    pub height_cm: f64,
}

/// What a slit takes, for the errors a model reads.
const SLIT_FIELDS: &str = "a slit takes position (left or right: that side seam; front or \
    back: the centre; front_left or front_right: over that leg, in front) and height_cm from the \
    hem, e.g. {\"position\": \"front_left\", \"height_cm\": 70}";

impl<'de> Deserialize<'de> for Slit {
    /// Reads `side` as `position` (two real-model runs wrote it so), and says what a slit takes
    /// when a field is unknown or missing: serde's own "unknown field `seam`" did not say it was
    /// the slit's.
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let mut map = serde_json::Map::<String, Value>::deserialize(deserializer)?;
        if !map.contains_key("position")
            && let Some(side) = map.remove("side")
        {
            map.insert("position".into(), side);
        }
        if let Some(other) = map
            .keys()
            .find(|k| !matches!(k.as_str(), "position" | "height_cm"))
        {
            return Err(D::Error::custom(format!(
                "the slit has no field `{other}`: {SLIT_FIELDS}"
            )));
        }
        let field = |name: &str| {
            map.get(name)
                .cloned()
                .ok_or_else(|| D::Error::custom(format!("the slit lacks {name}: {SLIT_FIELDS}")))
        };
        Ok(Self {
            position: serde_json::from_value(field("position")?).map_err(|e| {
                D::Error::custom(format!("the slit's position: {e}; {SLIT_FIELDS}"))
            })?,
            height_cm: serde_json::from_value(field("height_cm")?)
                .map_err(|e| D::Error::custom(format!("the slit's height_cm: {e}")))?,
        })
    }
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
                "position": {"type": "string", "enum": ["left", "right", "front", "back", "front_left", "front_right"], "description": "The wearer's side: left is on the right of a photo from the front. left/right: in that side seam; front_left/front_right: over that leg, in front"},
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
    /// How far the torso reaches in front and behind (z) from below the hip to the
    /// shoulders, arms left out: a bodice (a top's down to the hip) starts just clear of it.
    pub torso_z: [f64; 2],
    /// The body's reach in front and behind by height, [band's bottom y, front z, back z],
    /// every 5 cm from the floor up (arms left out), for a skirt to start clear of the legs.
    pub profile: Vec<[f64; 3]>,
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
        let (top, arm_x) = (
            l.y.max(r.y) + 0.09,
            (l.x.abs().min(r.x.abs()) - 0.02).max(0.05),
        );
        let torso_z = surface
            .vertices
            .iter()
            .filter(|v| v.y > hip_y - 0.05 && v.y < top && v.x.abs() < arm_x)
            .fold([f64::NEG_INFINITY, f64::INFINITY], |[f, b], v| {
                [f.max(v.z), b.min(v.z)]
            });
        let mut torso = Vec::new();
        let mut y = hip_y;
        while y < l.y.max(r.y) - 0.04 {
            if let Some(g) = crate::avatar_shape::torso_girth(surface, joints, y)? {
                torso.push((y, g));
            }
            y += 0.02;
        }
        let mut profile = Vec::new();
        let mut y = floor_y;
        while y < top {
            let reach = if y > hip_y { arm_x } else { 0.35 };
            let [f, k] = surface
                .vertices
                .iter()
                .filter(|v| v.y >= y && v.y < y + 0.05 && v.x.abs() < reach)
                .fold([f64::NEG_INFINITY, f64::INFINITY], |[f, k], v| {
                    [f.max(v.z), k.min(v.z)]
                });
            if f.is_finite() {
                profile.push([y, f, k]);
            }
            y += 0.05;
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
            torso_z,
            profile,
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

    /// How far the body reaches in front and behind between heights `lo` and `hi`.
    fn z_extent(&self, lo: f64, hi: f64) -> Option<[f64; 2]> {
        self.profile
            .iter()
            .filter(|[y, ..]| *y + 0.05 > lo && *y < hi)
            .map(|[_, f, k]| [*f, *k])
            .reduce(|[f, k], [g, l]| [f.max(g), k.min(l)])
    }

    /// The torso's girth at height `y`, from the table (the bust where it has none).
    fn girth_at(&self, y: f64) -> f64 {
        let t = &self.torso;
        match t.iter().position(|(h, _)| *h >= y) {
            None => t.last().map_or(self.bust, |p| p.1),
            Some(0) => t[0].1,
            Some(i) => {
                let ((y0, g0), (y1, g1)) = (t[i - 1], t[i]);
                g0 + (g1 - g0) * (y - y0) / (y1 - y0)
            }
        }
    }

    fn scale(&self) -> f64 {
        (self.height / 1.75).clamp(0.5, 1.5)
    }

    /// Height of the hem above the floor's origin for `length`.
    fn hem_y(&self, length: Length) -> f64 {
        let [_, knee, ankle] = self.leg;
        match length {
            Length::Crop => self.waist_y + 0.07 * self.scale(),
            Length::Waist => self.waist_y,
            Length::Hip => self.hip_y - 0.03 * self.scale(),
            Length::Mini => knee.y + 0.45 * (self.hip_y - knee.y),
            Length::Knee => knee.y + 0.02,
            Length::Midi => (knee.y + ankle.y) / 2.,
            Length::Ankle => ankle.y + 0.03,
            Length::Floor => self.floor_y + 0.015,
        }
    }

    /// Half the width a hem at `y` needs to pass round the legs as they stand, metres.
    fn legs_quarter(&self, y: f64) -> f64 {
        let s = self.scale();
        let [hip, knee, ankle] = self.leg;
        let (a, b, ra, rb) = if y >= knee.y {
            (knee, hip, 0.06, 0.08)
        } else {
            (ankle, knee, 0.05, 0.06)
        };
        let t = ((y - a.y) / (b.y - a.y)).clamp(0., 1.);
        let x = a.x + (b.x - a.x) * t + (ra + (rb - ra) * t) * s;
        x + 0.08 * s
    }
}

/// What [`compile`] built: the pattern, ready to load, and what to tell about it.
pub struct Compiled {
    pub template: GarmentTemplate,
    /// One line on what was built, for the model.
    pub summary: String,
    /// Choices the compiler made that the spec did not say, or could not follow exactly.
    pub notes: Vec<String>,
}

/// Mesh fineness of a compiled garment (draft_garment's).
const SUBDIVISIONS: u32 = 2;
/// Where the front and back pieces start, metres along z: clear of the mannequin's toes and
/// heels, as draft_garment's dress.
const FRONT_Z: f64 = 0.38;
const BACK_Z: f64 = -0.15;
/// How far apart overlapping layers start.
const LAYER_GAP: f64 = 0.012;
/// How far in front of and behind the torso a bodice starts.
const BODICE_CLEARANCE: f64 = 0.03;
/// How far in front of the torso a cowl's front starts.
const COWL_CLEARANCE: f64 = 0.08;

/// Where the bodice's front and back start (z). Narrow straps start just clear of the torso,
/// so the pair sewn at the shoulder is long enough to reach over it as it closes: from
/// FRONT_Z and BACK_Z the straps of a 161 cm body met beside the arms and the dress slid
/// down. Anything else starts there, as draft_garment's dress: a close bodice wraps round
/// the body best from further out (a tight strapless top started close jammed open).
fn bodice_z(body: &Body, spec: &GarmentSpec) -> (f64, f64) {
    let [front, back] = body.torso_z;
    let narrow = matches!(spec.straps, Straps::Spaghetti | Straps::Halter);
    // A cowl's raised front starts further out, so its extra length falls forward rather than
    // standing up against the chest.
    let clearance = if spec.neckline == Neckline::Cowl {
        COWL_CLEARANCE
    } else {
        BODICE_CLEARANCE
    };
    if narrow && front.is_finite() && back.is_finite() {
        (
            (front + clearance).min(FRONT_Z),
            (back - BODICE_CLEARANCE).max(BACK_Z),
        )
    } else {
        (FRONT_Z, BACK_Z)
    }
}

/// One segment of an outline: from `at` to the next segment's `at`, straight or a cubic
/// curve with `bend`'s two control points.
#[derive(Clone, Debug)]
struct Seg {
    at: DVec2,
    name: String,
    bend: Option<[DVec2; 2]>,
}

fn seg(x: f64, y: f64, name: &str) -> Seg {
    Seg {
        at: DVec2::new(x, y),
        name: name.into(),
        bend: None,
    }
}

fn curved(at: DVec2, name: &str, c1: DVec2, c2: DVec2) -> Seg {
    Seg {
        at,
        name: name.into(),
        bend: Some([c1, c2]),
    }
}

fn flip(p: DVec2) -> DVec2 {
    DVec2::new(-p.x, p.y)
}

fn swap_sides(name: &str) -> String {
    name.replace("right", "\u{1}")
        .replace("left", "right")
        .replace('\u{1}', "left")
}

/// The mirror image of an open path that runs from `path[0].at` to `end`: the same
/// segments the other way round, x negated, right and left swapped in their names.
fn mirror_path(path: &[Seg], end: DVec2) -> Vec<Seg> {
    (0..path.len())
        .rev()
        .map(|i| {
            let to = path.get(i + 1).map_or(end, |s| s.at);
            Seg {
                at: flip(to),
                name: swap_sides(&path[i].name),
                bend: path[i].bend.map(|[a, b]| [flip(b), flip(a)]),
            }
        })
        .collect()
}

/// A closed outline symmetric about x = 0 from its right half, which runs from a point on
/// the centre line round the right side to `end`, also on it.
fn symmetric(right: Vec<Seg>, end: DVec2) -> Vec<Seg> {
    let left = mirror_path(&right, end);
    right.into_iter().chain(left).collect()
}

/// Lengthens an outline between `from` and `to` (y, downwards) by `r`, keeping `to` in
/// place: what lies above `from` moves up with it.
fn stretch(outline: &mut [Seg], from: f64, to: f64, r: f64) {
    let f = |p: &mut DVec2| {
        if p.y >= to {
        } else if p.y >= from {
            p.y = to - (to - p.y) * r;
        } else {
            p.y -= (to - from) * (r - 1.);
        }
    };
    for s in outline {
        f(&mut s.at);
        if let Some(b) = s.bend.as_mut() {
            f(&mut b[0]);
            f(&mut b[1]);
        }
    }
}

/// A piece in the making: its outline in a frame centred on its middle (x right, y down from
/// `origin`), where that frame's origin is in the world, its grain and layer.
#[derive(Clone, Debug)]
struct Piece {
    id: String,
    name: String,
    outline: Vec<Seg>,
    origin: DVec3,
    grain: f64,
    layer: u32,
}

impl Piece {
    fn new(id: &str, name: &str, outline: Vec<Seg>, origin: DVec3) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            outline,
            origin,
            grain: 90.,
            layer: 0,
        }
    }

    /// The segments whose names start with `prefix`, in the order their starts run along x
    /// (`ascending`), as (piece, segment).
    fn along(&self, prefix: &str, ascending: bool) -> Vec<(f64, (String, String))> {
        let mut out: Vec<_> = self
            .outline
            .iter()
            .filter(|s| s.name.starts_with(prefix))
            .map(|s| {
                let x = if ascending { s.at.x } else { -s.at.x };
                (x, (self.id.clone(), s.name.clone()))
            })
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }

    fn has(&self, name: &str) -> bool {
        self.outline.iter().any(|s| s.name == name)
    }
}

/// Segments of pieces in the order they run along x, as one sewing side.
fn chain(pieces: &[&Piece], prefix: &str, ascending: bool) -> Vec<(String, String)> {
    let mut all: Vec<_> = pieces
        .iter()
        .flat_map(|p| p.along(prefix, ascending))
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all.into_iter().map(|(_, r)| r).collect()
}

struct Sew {
    id: String,
    a: Vec<(String, String)>,
    b: Vec<(String, String)>,
    reverse_b: bool,
    ease: bool,
}

/// How much stiffer than a new seam the compiler's seams are: a whole garment hangs from them
/// at once, and at the default a few millimetres stay open where they meet. Shoulders and
/// straps carry its weight and are stiffer still.
const SEAM_STIFFER: f64 = 2.;
const SHOULDER_STIFFER: f64 = 4.;

#[derive(Default)]
struct Draft {
    pieces: Vec<Piece>,
    sews: Vec<Sew>,
    /// Pairs of material points, each in its piece's centred frame.
    tacks: Vec<((String, DVec2), (String, DVec2))>,
    notes: Vec<String>,
    built: Vec<String>,
    /// Sleeves start wrapped round the arms: their placement and wrap.
    sleeves: Vec<(String, Placement, PanelWrap)>,
}

impl Draft {
    fn piece(&self, id: &str) -> &Piece {
        self.pieces
            .iter()
            .find(|p| p.id == id)
            .expect("the compiler names its own pieces")
    }

    fn sew(
        &mut self,
        id: &str,
        a: Vec<(String, String)>,
        b: Vec<(String, String)>,
        reverse_b: bool,
        ease: bool,
    ) {
        if a.is_empty() || b.is_empty() {
            return;
        }
        self.sews.push(Sew {
            id: id.into(),
            a,
            b,
            reverse_b,
            ease,
        });
    }

    /// Sews segment `edge` of piece `a` to the same segment of `b`, both running the same
    /// way (a front's side to the back's), when both have it.
    fn sew_same(&mut self, id: &str, a: &str, b: &str, edge: &str, ease: bool) {
        if self.piece(a).has(edge) && self.piece(b).has(edge) {
            let r = |p: &str| vec![(p.to_owned(), edge.to_owned())];
            self.sew(id, r(a), r(b), false, ease);
        }
    }
}

/// The bodice's block, metres, in its centred frame: y down from the shoulder line.
#[derive(Clone, Copy, Debug)]
struct Block {
    neck: f64,
    shoulder: f64,
    drop: f64,
    chest: f64,
    underarm: f64,
    waist: f64,
    waist_y: f64,
    bust_y: f64,
    bust_x: f64,
    hip: f64,
    /// A strapless top: how high its edge runs and a quarter of the girth it closes to there.
    strapless_top: (f64, f64),
    /// Cut from a knit: a strapless hem closes a tenth under the body, not a centimetre.
    close_knit: bool,
    /// How much longer the front is than the back for the bust (taken out by a side dart).
    bust_length: f64,
    /// How much longer than the shoulder line's drop to the waist a bodice hung from the
    /// shoulders is cut, front and back.
    shoulder_length: f64,
    /// Under narrow straps (spaghetti, halter): where the side seam starts, just above the
    /// bust, and where the front's straps leave its edge, below the shoulder line.
    strap_side: f64,
    strap_root: f64,
}

/// Builds `spec` for `body`. `vertices`, the avatar's as posed, start sleeves clear of its
/// arms; without them sleeves start where they clear the 1.75 m mannequin.
pub fn compile(
    spec: &GarmentSpec,
    body: &Body,
    vertices: Option<&[DVec3]>,
) -> Result<Compiled, String> {
    let mut d = Draft::default();
    let s = body.scale();
    let bodice = spec
        .bodice
        .unwrap_or(if spec.silhouette == Silhouette::Shift {
            Bodice::Plain
        } else {
            Bodice::Darts
        });
    // A crossed front is a plain wrap unless gathers are asked for.
    let ruching = spec
        .ruching
        .unwrap_or(if bodice == Bodice::Crossed { 1. } else { 1.5 });
    if !(1.0..=2.5).contains(&ruching) {
        return Err("ruching is 1 (none) to 2.5 times the back's length".into());
    }
    let length = spec.length.unwrap_or(match spec.kind {
        Kind::Top => Length::Hip,
        _ => Length::Knee,
    });
    match (spec.kind, length) {
        (Kind::Top, Length::Crop | Length::Waist | Length::Hip) => {}
        (Kind::Top, _) if spec.length_cm.is_none() => {
            return Err("A top is crop, waist or hip length (or give length_cm)".into());
        }
        (Kind::Dress | Kind::Skirt, Length::Crop | Length::Waist | Length::Hip) => {
            return Err("Dresses and skirts are mini, knee, midi, ankle or floor length".into());
        }
        _ => {}
    }
    if spec.skirt != Skirt::Plain && spec.kind == Kind::Top {
        return Err("A top has no skirt: leave skirt out".into());
    }
    if spec.kind == Kind::Top && bodice == Bodice::Gathered {
        d.notes
            .push("A top has no waist seam to gather into: its front was left plain".into());
    }
    if spec.kind == Kind::Skirt
        && (spec.neckline != Neckline::Round
            || spec.straps != Straps::Sleeveless
            || spec.bodice.is_some())
    {
        d.notes
            .push("A skirt has no bodice: neckline, straps and bodice were left out".into());
    }
    if let Some(slit) = spec.slit {
        if spec.kind == Kind::Top {
            return Err("Slits open in skirts and dresses".into());
        }
        if matches!(spec.skirt, Skirt::HighLow | Skirt::Tiers | Skirt::RuffleHem) {
            return Err(
                "A slit opens in a plain or gathered skirt, not with tiers, a ruffled or a \
                 high-low hem"
                    .into(),
            );
        }
        if !(5.0..=110.).contains(&slit.height_cm) {
            return Err("A slit is 5 to 110 cm high".into());
        }
    }

    // The fabric, first: a knit closes tighter than a woven where nothing else holds it.
    let fabric_id = spec.fabric.as_deref().map(|f| f.to_lowercase());
    let preset_id = match fabric_id.as_deref() {
        None => {
            crate::agent_build::fabric_for(match spec.kind {
                Kind::Skirt => "skirt",
                _ => "dress",
            })
            .id
        }
        Some("satin" | "charmeuse" | "chiffon" | "crepe" | "georgette" | "organza") => "silk",
        Some("knit") => "jersey",
        Some(other) => other,
    };
    let preset = crate::fabrics::PRESETS
        .iter()
        .find(|p| p.id == preset_id)
        .ok_or_else(|| {
            format!(
                "Unknown fabric '{preset_id}': {}",
                crate::fabrics::PRESETS
                    .iter()
                    .map(|p| p.id)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })?;
    let knit = matches!(preset.id, "jersey" | "stretch");
    // What a strapless edge closes to: a little under the body's girth, a tenth for a knit.
    let close = move |girth: f64| if knit { girth * 0.9 } else { girth - 0.01 };

    // The waist the bodice is sewn at and the skirt hangs from, a quarter of its girth.
    let fitted = spec.silhouette != Silhouette::Shift;
    let strapless = spec.straps == Straps::Strapless;
    let bust_ease = if !fitted {
        0.10
    } else if strapless {
        0.03
    } else {
        0.08
    };
    let shoulder = (body.shoulders + 0.03) / 2.;
    let neck = (0.08 * shoulder / 0.22).min(shoulder - 0.04);
    let chest = (body.bust + bust_ease) / 4.;
    let sleeves = matches!(spec.straps, Straps::ShortSleeves | Straps::LongSleeves);
    let upper_arm = 0.28 * s;
    let sleeve_width = upper_arm + 0.06;
    let mut armhole = ((body.bust + bust_ease) * 0.22).max(0.16);
    if sleeves {
        let reach = (chest - shoulder).abs();
        armhole = armhole.max(
            ((sleeve_width / 2. + 0.03).powi(2) - reach * reach)
                .max(0.)
                .sqrt(),
        );
    }
    let hip = (body.hip + if fitted { 0.04 } else { 0.08 }) / 4.;
    // A shift hangs straight from the underarm: its waist is as wide as its bust, and the skirt
    // (or a top's hem) widens to the hip below it. Cut out to the hip from the underarm, as it
    // was, its side seams spread away from the narrowing body and stood out in fins under the arms.
    let waist = if fitted {
        (body.waist + 0.03) / 4.
    } else {
        chest
    };
    let block = Block {
        neck,
        shoulder,
        drop: 0.04,
        chest,
        underarm: 0.04 + armhole,
        waist,
        waist_y: body.shoulder_y - body.waist_y,
        bust_y: body.shoulder_y - body.bust_y,
        bust_x: (0.09 * s).min(chest - 0.05),
        hip,
        strapless_top: {
            // 7 cm over the bust, closer than the body there.
            let y = body.bust_y + 0.07 * s;
            (
                body.shoulder_y - y,
                (close(body.girth_at(y)) / 4.).min(chest - 0.01),
            )
        },
        close_knit: knit,
        // A quarter of the bust's prominence over the waist, 1.5 to 4.5 cm: on the 161 cm and
        // 175 cm avatars a front no longer than the back rode 6–8 cm up over the bust.
        bust_length: (0.25 * (body.bust - body.waist)).clamp(0.015, 0.045)
            // A shift's ease leaves room over the bust: a full dart, its cloth not pulled flat,
            // folded out at the side seam in a fin under the arm (seven tenths of one still did,
            // and with half the jersey tee was slow to settle); a third of one is kept.
            * if fitted { 1. } else { 0.3 },
        // On the 161 cm and 175 cm avatars a bodice hung from the shoulders sat 2 cm above the
        // shoulder line (the neck's slope) and lost about 2.5 cm more going round the body: its
        // waist rode 4.5–5.5 cm above the body's, a top's hem as much. With 6 cm it falls within
        // about 2 cm of it.
        shoulder_length: 0.06 * s,
        // A sleeveless armhole's depth put the side seam of a strappy bodice 4 cm under the bust
        // on the 161 cm avatar: the side seam ran only through the narrower ribcage at the
        // bust's width and stood out in fins under the arms, and the edge from the straps down to
        // it left the side of the bust bare. The side now starts 2 cm over the bust and the
        // straps leave the front 6 cm over it (the side dart lifts the front's edge by
        // `bust_length` more); a strap and its bodice are as long together as before, so the
        // waist stays where it falls.
        strap_side: (body.shoulder_y - body.bust_y - 0.02 * s).min(0.04 + armhole),
        strap_root: (body.shoulder_y - body.bust_y - 0.06 * s).min(armhole - 0.005),
    };
    if block.waist_y < block.underarm + 0.06 {
        return Err("This avatar's waist is too close to its underarm for a bodice".into());
    }

    if spec.kind != Kind::Skirt {
        let hem_y = match (spec.kind, spec.length_cm) {
            (Kind::Top, Some(cm)) => Some((cm / 100.).clamp(block.underarm + 0.05, 1.0)),
            (Kind::Top, None) => Some(body.shoulder_y - body.hem_y(length)),
            _ => None,
        };
        bodice_pieces(&mut d, spec, body, &block, bodice, ruching, hem_y)?;
        if sleeves {
            add_sleeves(&mut d, spec, body, &block, sleeve_width, vertices)?;
        }
    }
    if spec.kind != Kind::Top {
        let skirt_waist = if spec.kind == Kind::Skirt {
            (body.waist + 0.03) / 4.
        } else {
            block.waist
        };
        let hem = match spec.length_cm {
            Some(cm) => body.waist_y - cm / 100.,
            None => body.hem_y(length),
        };
        skirt_pieces(&mut d, spec, body, &block, skirt_waist, hem)?;
        if spec.kind == Kind::Dress {
            let gathered = bodice == Bodice::Gathered || spec.skirt == Skirt::Gathered;
            for side in ["front", "back"] {
                let of = |prefix: String| -> Vec<&Piece> {
                    d.pieces
                        .iter()
                        .filter(|p| p.id.starts_with(&prefix))
                        .collect()
                };
                let a = chain(&of(format!("bodice-{side}")), "waist", false);
                let b = chain(&of(format!("skirt-{side}")), "waist", true);
                d.sew(&format!("waist-{side}"), a, b, true, gathered);
            }
        }
    }

    match spec.closure {
        Closure::None => {}
        c => d.notes.push(format!(
            "The {} is drawn closed: the garment is sewn shut there",
            match c {
                Closure::BackZip => "back zip",
                Closure::SideZip => "side zip",
                _ => "button front",
            }
        )),
    }

    let mut template = into_template(&d)?;
    for fabric in &mut template.fabrics {
        fabric.name = format!("{} (approx.)", preset.name);
        fabric.properties = preset.properties();
    }
    if let Some(rgb) = spec.color_rgb {
        let id = template.fabrics[0].id.clone();
        template.fabric_appearance.insert(
            id,
            FabricAppearance {
                color_srgb: rgb,
                roughness: if preset.id == "silk" { 0.35 } else { 0.8 },
                ..Default::default()
            },
        );
    }
    let kind = match spec.kind {
        Kind::Dress => "dress",
        Kind::Top => "top",
        Kind::Skirt => "skirt",
    };
    template.name = format!(
        "{} {kind} for a {:.0} cm bust, {:.0} cm waist, {:.0} cm hip",
        match spec.silhouette {
            Silhouette::Fitted => "Fitted",
            Silhouette::ALine => "A-line",
            Silhouette::FitAndFlare => "Fit-and-flare",
            Silhouette::Shift => "Shift",
        },
        body.bust * 100.,
        body.waist * 100.,
        body.hip * 100.
    );
    let summary = format!(
        "Built a {kind}: {}. Fabric {} (approx.){}. Pieces: {}",
        d.built.join("; "),
        preset.name,
        spec.color_rgb.map_or(String::new(), |[r, g, b]| format!(
            ", coloured rgb({r}, {g}, {b})"
        )),
        d.pieces
            .iter()
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    Ok(Compiled {
        template,
        summary,
        notes: d.notes,
    })
}

/// The right half of the bodice's top, from the centre of the neckline to the underarm (the
/// last segment's end), for the front or the back.
fn top_right(spec: &GarmentSpec, b: &Block, front: bool) -> Result<(Vec<Seg>, DVec2), String> {
    let depth = spec.neckline_depth_cm.map(|cm| cm / 100.);
    if depth.is_some_and(|d| !(0.0..=0.45).contains(&d)) {
        return Err("neckline_depth_cm is 0 to 45".into());
    }
    let underarm = DVec2::new(b.chest, b.underarm);
    // The neckline's right half from the centre to `end`, and its depth by default for this
    // kind of top (shoulders, straps, strapless).
    let neckline = |end: DVec2, defaults: [f64; 3], style: usize, kind: Neckline| -> Vec<Seg> {
        let a = end.x;
        // The depth asked for is the front's; the back keeps its own. Either stays above the
        // waist, whatever the body.
        let asked = if front { depth } else { None };
        let d = asked
            .unwrap_or(defaults[style])
            .min((b.waist_y - 0.05 - end.y).max(0.));
        match kind {
            Neckline::Round | Neckline::Scoop => {
                let m = DVec2::new(0., end.y + d);
                vec![curved(
                    m,
                    "neck-right",
                    m + DVec2::new(0.55 * a, 0.),
                    end + DVec2::new(0., 0.55 * d),
                )]
            }
            Neckline::V => vec![seg(0., end.y + d, "neck-right")],
            Neckline::Square => vec![
                seg(0., end.y + d, "neck-bottom-right"),
                seg(a, end.y + d, "neck-right"),
            ],
            Neckline::Sweetheart => {
                // Up over the bust from a dip at the centre, down into the end.
                let m = DVec2::new(0., end.y + d);
                let bump = 0.035;
                vec![curved(
                    m,
                    "neck-right",
                    DVec2::new(0.2 * a, end.y - bump),
                    DVec2::new(0.75 * a, end.y - bump),
                )]
            }
            Neckline::Cowl => {
                // Raised into an arc, the extra length a slash-and-spread puts at the centre
                // front: the edge between its ends is longer than the body under it and falls
                // forward in a fold.
                // Between narrow straps it rises half again the depth its folds should fall: from
                // the straps' roots over the bust, an arc only as high as that stood up against
                // the upper chest like a collar (the roots wrap round it), and one this high
                // folds forward over them and hangs about that far.
                let d = if style == 1 { 1.5 * d } else { d };
                let m = DVec2::new(0., end.y - d);
                vec![curved(
                    m,
                    "neck-right",
                    m + DVec2::new(0.45 * a, 0.),
                    end + DVec2::new(-0.35 * a, -0.35 * d),
                )]
            }
            Neckline::Boat => {
                let m = DVec2::new(0., end.y + d);
                vec![curved(
                    m,
                    "neck-right",
                    m + DVec2::new(0.5 * a, 0.),
                    end + DVec2::new(-0.3 * a, 0.),
                )]
            }
            Neckline::Straight => vec![seg(0., end.y, "neck-right")],
        }
    };
    let kind = if front {
        spec.neckline
    } else {
        match spec.neckline {
            Neckline::Boat => Neckline::Boat,
            _ => Neckline::Round,
        }
    };
    let back_depth = |d: [f64; 3]| if front { d } else { [0.02, 0., 0.] };
    // Default depths: [shoulders, straps, strapless].
    let defaults = back_depth(match kind {
        Neckline::Round => [0.075, 0.025, 0.],
        Neckline::Scoop => [0.13, 0.06, 0.03],
        Neckline::V => [0.17, 0.10, 0.08],
        Neckline::Square => [0.10, 0.04, 0.],
        Neckline::Sweetheart => [0.10, 0.03, 0.04],
        Neckline::Cowl => [0.12, 0.10, 0.08],
        Neckline::Boat => [0.015, 0.01, 0.],
        Neckline::Straight => [0., 0., 0.],
    });
    let mut path = Vec::new();
    match spec.straps {
        Straps::Sleeveless | Straps::WideStraps | Straps::ShortSleeves | Straps::LongSleeves => {
            // The front's neckline sets the neck points of both pieces: the shoulder seams
            // join where they lie.
            let a = match spec.neckline {
                Neckline::Boat => ((b.neck + b.shoulder) / 2.).max(b.neck),
                Neckline::Sweetheart => b.neck + 0.025,
                Neckline::Cowl => b.neck + 0.03,
                _ => b.neck,
            };
            let outer = if spec.straps == Straps::WideStraps {
                (a + 0.065).min(b.shoulder)
            } else {
                b.shoulder
            };
            let slope = |x: f64| b.drop * ((x - b.neck) / (b.shoulder - b.neck)).clamp(0., 1.);
            let end = DVec2::new(a, slope(a));
            path.extend(neckline(end, defaults, 0, kind));
            path.push(Seg {
                at: end,
                name: "shoulder-right".into(),
                bend: None,
            });
            path.push(seg(outer, slope(outer), "armhole-right"));
        }
        Straps::Spaghetti | Straps::Halter => {
            let halter = spec.straps == Straps::Halter;
            let width = if halter { 0.03 } else { 0.02 };
            let top = if halter {
                b.neck + width / 2. + 0.005
            } else {
                (b.neck + b.shoulder) / 2.
            };
            let slope = b.drop * ((top - b.neck) / (b.shoulder - b.neck)).clamp(0., 1.);
            let (root, root_y) = if front {
                (
                    b.bust_x
                        + if halter || kind == Neckline::Cowl {
                            0.015
                        } else {
                            0.
                        },
                    b.strap_root.max(slope + 0.04),
                )
            } else {
                (if halter { top } else { top - 0.01 }, b.strap_side)
            };
            let inner = DVec2::new(root - width / 2., root_y);
            path.extend(neckline(inner, defaults, 1, kind));
            path.push(Seg {
                at: inner,
                name: "strap-right-inner".into(),
                bend: None,
            });
            path.push(seg(top - width / 2., slope, "shoulder-right"));
            path.push(seg(top + width / 2., slope, "strap-right-outer"));
            // Under the arm, from the strap to the side: not an armhole a sleeve could take.
            path.push(seg(root + width / 2., root_y, "underarm-right"));
            return Ok((path, DVec2::new(b.chest, b.strap_side)));
        }
        Straps::Strapless => {
            // Above the bust and closer than it, so it stays up; the side curves out over
            // the bust (see bodice_pieces).
            let (top, quarter) = b.strapless_top;
            let side = DVec2::new(quarter, top.min(b.underarm));
            path.extend(neckline(side, defaults, 2, kind));
            return Ok((path, side));
        }
    }
    Ok((path, underarm))
}

/// The front and back of the bodice (two crossing fronts when crossed), sewn at the
/// shoulders and sides; a top when `hem_y` (below the shoulder line) is given.
fn bodice_pieces(
    d: &mut Draft,
    spec: &GarmentSpec,
    body: &Body,
    b: &Block,
    bodice: Bodice,
    ruching: f64,
    hem_y: Option<f64>,
) -> Result<(), String> {
    let origin = |z: f64| DVec3::new(0., body.shoulder_y, z);
    let (front_z, back_z) = bodice_z(body, spec);
    let ruched = matches!(bodice, Bodice::Ruched | Bodice::Crossed) && ruching > 1.;
    for front in [true, false] {
        let (mut right, underarm) = top_right(spec, b, front)?;
        let side_top = underarm;
        // A strapless side curves out over the bust from its closer top.
        let side_bend = |end: DVec2| -> Option<[DVec2; 2]> {
            (spec.straps == Straps::Strapless).then(|| {
                let h = end.y - side_top.y;
                [
                    DVec2::new(b.chest + 0.01, side_top.y + 0.3 * h),
                    DVec2::new(b.chest - 0.005, side_top.y + 0.65 * h),
                ]
            })
        };
        // Down the side to the waist, then darts and the waist (or on to a top's hem).
        let darts = bodice == Bodice::Darts && hem_y.is_none() && b.chest - b.waist > 0.025;
        let gathered = front && bodice == Bodice::Gathered && hem_y.is_none();
        let intake = if darts {
            (b.chest - b.waist) - 0.025
        } else {
            0.
        };
        let waist_half = if gathered {
            b.waist * 1.4
        } else {
            b.waist + intake
        };
        let centre_end = match hem_y {
            None => {
                let w = DVec2::new(waist_half, b.waist_y);
                right.push(Seg {
                    at: side_top,
                    name: "side-right".into(),
                    bend: side_bend(w),
                });
                if darts {
                    let (x, apex) = if front {
                        (b.bust_x, (b.bust_y + 0.03).min(b.waist_y - 0.05))
                    } else {
                        (
                            0.085 * body.scale(),
                            (b.underarm + 0.06).min(b.waist_y - 0.05),
                        )
                    };
                    right.push(Seg {
                        at: w,
                        name: "waist-right".into(),
                        bend: None,
                    });
                    right.push(seg(x + intake / 2., b.waist_y, "dart-right-a"));
                    right.push(seg(x, apex, "dart-right-b"));
                    right.push(seg(x - intake / 2., b.waist_y, "waist-centre-right"));
                } else {
                    right.push(Seg {
                        at: w,
                        name: "waist-right".into(),
                        bend: None,
                    });
                }
                DVec2::new(0., b.waist_y)
            }
            Some(hem) => {
                let end = if hem > b.waist_y + 0.03 {
                    DVec2::new(b.waist, b.waist_y)
                } else {
                    DVec2::new(b.waist, hem)
                };
                right.push(Seg {
                    at: side_top,
                    name: "side-right".into(),
                    bend: side_bend(end),
                });
                let hem_half = b.hip.max(b.waist) + 0.01;
                if hem > b.waist_y + 0.03 {
                    right.push(seg(b.waist, b.waist_y, "hip-right"));
                    right.push(seg(hem_half.max(b.waist), hem, "hem-right"));
                } else if spec.straps == Straps::Strapless {
                    // Nothing below holds it up: it closes to the body at its hem.
                    let g = body.girth_at(body.shoulder_y - hem);
                    let g = if b.close_knit { g * 0.9 } else { g - 0.01 };
                    right.push(seg(g / 4., hem, "hem-right"));
                } else {
                    let t = ((hem - side_top.y) / (b.waist_y - side_top.y)).clamp(0., 1.);
                    let x = side_top.x + (b.waist - side_top.x) * t;
                    right.push(seg(x, hem, "hem-right"));
                }
                DVec2::new(0., hem)
            }
        };
        // Hung from the shoulders, a bodice sits higher than its shoulder line and goes round
        // the body: it needs that much more length to reach the waist, front and back alike.
        let shoulders = matches!(
            spec.straps,
            Straps::Sleeveless | Straps::WideStraps | Straps::ShortSleeves | Straps::LongSleeves
        );
        if shoulders {
            lengthen_top(&mut right, b.shoulder_length);
        }
        let side = if front { "front" } else { "back" };
        let bottom_y = centre_end.y;
        if front && bodice == Bodice::Crossed {
            crossed_fronts(
                d,
                spec,
                body,
                b,
                right,
                centre_end,
                ruching,
                hem_y.is_some(),
            )?;
            continue;
        }
        // The front goes over the bust: it needs more length than the back, which a dart in the
        // side seam takes out again there (a ruched or crossed front has length to spare).
        let bust_darts = front
            && matches!(bodice, Bodice::Plain | Bodice::Darts | Bodice::Gathered)
            && spec.straps != Straps::Strapless
            && bust_dart(&mut right, b.bust_x, b.bust_length);
        let mut outline = symmetric(right, centre_end);
        if front && ruched {
            stretch(&mut outline, side_top.y, bottom_y.min(b.waist_y), ruching);
        }
        let mut piece = Piece::new(
            &format!("bodice-{side}"),
            &format!("bodice {side}"),
            outline,
            origin(if front { front_z } else { back_z }),
        );
        if front && spec.neckline == Neckline::Cowl {
            piece.grain = 45.;
        }
        if bust_darts {
            d.sews.push(Sew {
                id: "bust-dart-right".into(),
                a: vec![(piece.id.clone(), "bust-dart-right-a".into())],
                b: vec![(piece.id.clone(), "bust-dart-right-b".into())],
                reverse_b: true,
                ease: false,
            });
            d.sews.push(Sew {
                id: "bust-dart-left".into(),
                a: vec![(piece.id.clone(), "bust-dart-left-b".into())],
                b: vec![(piece.id.clone(), "bust-dart-left-a".into())],
                reverse_b: true,
                ease: false,
            });
        }
        if darts {
            d.sews.push(Sew {
                id: format!("dart-{side}-right"),
                a: vec![(piece.id.clone(), "dart-right-a".into())],
                b: vec![(piece.id.clone(), "dart-right-b".into())],
                reverse_b: true,
                ease: false,
            });
            d.sews.push(Sew {
                id: format!("dart-{side}-left"),
                a: vec![(piece.id.clone(), "dart-left-b".into())],
                b: vec![(piece.id.clone(), "dart-left-a".into())],
                reverse_b: true,
                ease: false,
            });
        }
        d.pieces.push(piece);
    }
    // Shoulders (or strap tops) and sides, each front piece to the back.
    let fronts: Vec<String> = d
        .pieces
        .iter()
        .filter(|p| p.id.starts_with("bodice-front"))
        .map(|p| p.id.clone())
        .collect();
    for front in &fronts {
        for edge in ["shoulder-right", "shoulder-left"] {
            d.sew_same(edge, front, "bodice-back", edge, false);
        }
        for (edge, more) in [("side-right", "hip-right"), ("side-left", "hip-left")] {
            // Below a bust dart the side goes on as a second segment, both sewn to the back's.
            let second = format!("{edge}-2");
            if d.piece(front).has(&second) {
                let r = |e: &str| (front.clone(), e.to_owned());
                let a = if edge == "side-right" {
                    vec![r(edge), r(&second)]
                } else {
                    vec![r(&second), r(edge)]
                };
                d.sew(
                    edge,
                    a,
                    vec![("bodice-back".into(), edge.into())],
                    false,
                    false,
                );
            } else {
                d.sew_same(edge, front, "bodice-back", edge, ruched);
            }
            d.sew_same(more, front, "bodice-back", more, false);
        }
    }
    let mut built = vec![format!(
        "{} neckline",
        match spec.neckline {
            Neckline::Round => "round",
            Neckline::Scoop => "scoop",
            Neckline::V => "V",
            Neckline::Square => "square",
            Neckline::Sweetheart => "sweetheart",
            Neckline::Cowl => "cowl (front cut on the bias)",
            Neckline::Boat => "boat",
            Neckline::Straight => "straight",
        }
    )];
    built.push(
        match spec.straps {
            Straps::Sleeveless => "sleeveless",
            Straps::WideStraps => "wide straps",
            Straps::Spaghetti => "spaghetti straps sewn at the shoulders",
            Straps::Halter => "halter straps rising to the neck",
            Straps::Strapless => "strapless",
            Straps::ShortSleeves => "short sleeves",
            Straps::LongSleeves => "sleeves to the elbow",
        }
        .into(),
    );
    built.push(match bodice {
        Bodice::Plain => "bodice shaped at the side seams".into(),
        Bodice::Darts if hem_y.is_some() => "shaped at the side seams".into(),
        Bodice::Darts => "fitted bodice with waist darts".into(),
        Bodice::Ruched => {
            format!("ruched front, {ruching:.1} times the back, gathered into the side seams")
        }
        Bodice::Crossed if ruching > 1. => {
            format!("crossed fronts, {ruching:.1} times the back, gathered into the side seams")
        }
        Bodice::Crossed => "crossed fronts, the wearer's left over the right".into(),
        Bodice::Gathered if hem_y.is_some() => "shaped at the side seams".into(),
        Bodice::Gathered => "front gathered into the waist seam".into(),
    });
    d.built.extend(built);
    Ok(())
}

/// Moves everything of a right half above its side seam up by `extra`, the side seam taking
/// the length: the bodice is that much longer from shoulder to waist.
fn lengthen_top(right: &mut [Seg], extra: f64) {
    let Some(i) = right.iter().position(|s| s.name == "side-right") else {
        return;
    };
    for seg in right[..=i].iter_mut() {
        seg.at.y -= extra;
        if let Some(bend) = seg.bend.as_mut() {
            bend[0].y -= extra;
            bend[1].y -= extra;
        }
    }
}

/// Lengthens the front's right half for the bust: everything above a point just under the
/// underarm moves up by `extra`, and a dart cut into the side seam there, pointing at the bust,
/// takes that length out again, so the side seam still matches the back's. False (and nothing
/// changed) where the side is curved or too short for it.
fn bust_dart(right: &mut Vec<Seg>, bust_x: f64, extra: f64) -> bool {
    let Some(i) = right.iter().position(|s| s.name == "side-right") else {
        return false;
    };
    let Some(w) = right.get(i + 1).map(|s| s.at) else {
        return false;
    };
    let u = right[i].at;
    if right[i].bend.is_some() || w.y - u.y < 0.06 || extra <= 0. {
        return false;
    }
    let y = u.y + (0.3 * (w.y - u.y)).min(0.03);
    let x = u.x + (w.x - u.x) * (y - u.y) / (w.y - u.y);
    for seg in right[..=i].iter_mut() {
        seg.at.y -= extra;
        if let Some(bend) = seg.bend.as_mut() {
            bend[0].y -= extra;
            bend[1].y -= extra;
        }
    }
    let apex = DVec2::new((bust_x + 0.03).min(x - 0.05), y - extra / 2.);
    right.splice(
        i + 1..i + 1,
        [
            seg(x, y - extra, "bust-dart-right-a"),
            Seg {
                at: apex,
                name: "bust-dart-right-b".into(),
                bend: None,
            },
            seg(x, y, "side-right-2"),
        ],
    );
    true
}

/// Two fronts crossing: each from its own shoulder (or strap) down its own side, across the
/// whole waist and back up to its shoulder along the neckline, the wearer's left one over the
/// other. The one beneath is tacked to it along the waist; the one over is sewn to the skirt.
#[allow(clippy::too_many_arguments)]
fn crossed_fronts(
    d: &mut Draft,
    spec: &GarmentSpec,
    body: &Body,
    b: &Block,
    right: Vec<Seg>,
    centre_end: DVec2,
    ruching: f64,
    top: bool,
) -> Result<(), String> {
    // The right half from the neckline's end on: drop the neckline's segments.
    let start = right
        .iter()
        .position(|s| !s.name.starts_with("neck"))
        .unwrap_or(right.len());
    let mut half: Vec<Seg> = right[start..].to_vec();
    // The waist (or hem) right across, then the wrap back up to where the half begins.
    let bottom = if top { "hem" } else { "waist" };
    // Merge the bottom segments into one running to the far side.
    let cut = half
        .iter()
        .position(|s| {
            s.name.starts_with(bottom) || s.name.starts_with("dart") || s.name.starts_with("hip")
        })
        .unwrap_or(half.len());
    let corner = half.get(cut).map(|s| s.at).unwrap_or(centre_end);
    let keep_hip = top && half.iter().any(|s| s.name == "hip-right");
    let mut tail = Vec::new();
    if keep_hip {
        let hip = half
            .iter()
            .find(|s| s.name == "hip-right")
            .cloned()
            .expect("checked");
        let hem = half.iter().find(|s| s.name == "hem-right").cloned();
        tail.push(hip);
        if let Some(mut h) = hem {
            h.name = bottom.into();
            tail.push(h);
        }
    } else {
        tail.push(Seg {
            at: corner,
            name: bottom.into(),
            bend: None,
        });
    }
    half.truncate(cut);
    half.extend(tail);
    let far = DVec2::new(
        -half
            .iter()
            .filter(|s| s.name == bottom)
            .map(|s| s.at.x)
            .fold(0., f64::max),
        centre_end.y,
    );
    half.push(Seg {
        at: far,
        name: "wrap".into(),
        bend: None,
    });
    let lowest = centre_end.y;
    let mut over = half;
    if ruching > 1. {
        let from = over
            .iter()
            .find(|s| s.name == "side-right")
            .map_or(b.underarm, |s| s.at.y);
        stretch(&mut over, from, lowest.min(b.waist_y), ruching);
    }
    let first = over[0].at;
    let under = mirror_path(&over, first);
    let origin = |z: f64| DVec3::new(0., body.shoulder_y, z);
    let (front_z, _) = bodice_z(body, spec);
    // Over: the wearer's left front (pattern right), a layer out.
    let mut a = Piece::new(
        "bodice-front-right",
        "bodice front right (over)",
        over,
        origin(front_z + LAYER_GAP),
    );
    a.layer = 1;
    let bpiece = Piece::new(
        "bodice-front-left",
        "bodice front left (under)",
        under,
        origin(front_z),
    );
    if spec.neckline == Neckline::Cowl {
        d.notes.push(
            "Crossed fronts make their own V neckline: the cowl was left out (ask for a \
             ruched bodice to keep a cowl)"
                .into(),
        );
    }
    // The under front is held at the over one's bottom edge, out to both sides: each
    // front's far corner is caught at the side seam the other one is sewn to, as a wrap's
    // is, or the one over hangs from its own shoulder alone and twists.
    let x_far = far.x.abs();
    for k in 0..7 {
        let x = x_far * 0.95 * (f64::from(k) / 3. - 1.);
        let p = DVec2::new(x, lowest - 0.01);
        d.tacks.push(((a.id.clone(), p), (bpiece.id.clone(), p)));
    }
    // Only the over front is sewn to the skirt: the under one's bottom edge is not a waist.
    let mut bpiece = bpiece;
    for seg in &mut bpiece.outline {
        if seg.name == bottom {
            seg.name = format!("under-{bottom}");
        }
    }
    d.pieces.push(a);
    d.pieces.push(bpiece);
    Ok(())
}

/// Set-in sleeves, as draft_garment's shirt: a cap eased into each armhole, the underarm
/// closed, wrapped round the arm to start.
fn add_sleeves(
    d: &mut Draft,
    spec: &GarmentSpec,
    body: &Body,
    b: &Block,
    width: f64,
    vertices: Option<&[DVec3]>,
) -> Result<(), String> {
    let long = spec.straps == Straps::LongSleeves;
    let reach = (b.chest - b.shoulder).abs();
    let armhole = b.underarm - b.drop;
    let cap_edge = (reach * reach + armhole * armhole).sqrt() + 0.01;
    let cap = (cap_edge * cap_edge - width * width / 4.)
        .max(0.0001)
        .sqrt();
    // A sleeve is a tube wrapped round the upper arm: a long one would run into a bent
    // forearm, so long sleeves stop just above the elbow for now (and say so).
    let elbow = body.arms[0][0].distance(body.arms[0][1]);
    let length = if long {
        d.notes.push(
            "Long sleeves stop just above the elbow: a sleeve does not yet start clear of a \
             bent forearm. Lengthen it with move_points on its hem once draped"
                .into(),
        );
        (elbow - 0.04).max(cap + 0.05)
    } else {
        (0.2 * body.scale()).max(cap + 0.05)
    };
    let cuff = width * if long { 0.85 } else { 0.9 };
    let outline = vec![
        seg(width / 2., 0., "cap-right"),
        seg(width, cap, "underarm-right"),
        seg(width / 2. + cuff / 2., length, "hem"),
        seg(width / 2. - cuff / 2., length, "underarm-left"),
        seg(0., cap, "cap-left"),
    ];
    for (k, side) in ["right", "left"].into_iter().enumerate() {
        let (placement, wrap) =
            presets::sleeve_on_arm(body.arms[k], k == 0, width, length, vertices)?;
        let id = format!("sleeve-{side}");
        let world = |u: f64, v: f64| placement.transform(wrap.bend(DVec3::new(u, -v, 0.)));
        let right_in_front = world(width * 0.75, cap / 2.).z > world(width * 0.25, cap / 2.).z;
        let (front_half, back_half) = if right_in_front {
            ("cap-right", "cap-left")
        } else {
            ("cap-left", "cap-right")
        };
        let arm_edge = format!("armhole-{side}");
        let reverse = |half: &str| (side == "right") != (half == "cap-right");
        let r = |p: &str, e: &str| vec![(p.to_owned(), e.to_owned())];
        for (part, half) in [("front", front_half), ("back", back_half)] {
            let pieces: Vec<String> = d
                .pieces
                .iter()
                .filter(|p| p.id.starts_with(&format!("bodice-{part}")) && p.has(&arm_edge))
                .map(|p| p.id.clone())
                .collect();
            for p in pieces {
                d.sew(
                    &format!("{id}-{part}"),
                    r(&p, &arm_edge),
                    r(&id, half),
                    reverse(half),
                    true,
                );
            }
        }
        d.sew(
            &format!("{id}-underarm"),
            r(&id, "underarm-right"),
            r(&id, "underarm-left"),
            true,
            false,
        );
        d.pieces.push(Piece::new(
            &id,
            &format!("sleeve {side}"),
            outline.clone(),
            DVec3::ZERO,
        ));
        d.sleeves.push((id, placement, wrap));
    }
    Ok(())
}

/// The skirt: a front and a back from the waist (a quarter of its girth `waist`) down to
/// the hem at height `hem` above the floor's origin, with its tiers, ruffle and slit.
fn skirt_pieces(
    d: &mut Draft,
    spec: &GarmentSpec,
    body: &Body,
    b: &Block,
    waist: f64,
    hem: f64,
) -> Result<(), String> {
    let s = body.scale();
    let length = body.waist_y - hem;
    let hip_depth = (body.waist_y - body.hip_y).max(0.10 * s);
    if length < hip_depth + 0.05 {
        return Err(format!(
            "The skirt must reach below the hip: at least {:.0} cm from the waist",
            (hip_depth + 0.05) * 100.
        ));
    }
    if hem < body.floor_y + 0.005 {
        return Err("The skirt would reach below the floor".into());
    }
    let gathered = spec.skirt == Skirt::Gathered;
    // A band takes less fullness than a bodice's waist: it has nothing else to hold it.
    let fullness = if spec.kind == Kind::Skirt { 1.4 } else { 1.6 };
    // A gathered skirt on its own hangs from a waistband that fits the waist.
    let band = 0.04 * s;
    let banded = gathered && spec.kind == Kind::Skirt;
    let length = if banded { length - band } else { length };
    // Where its waist starts: under the bodice or the band, a centimetre clear of it, so the
    // two start apart and the waist seam pulls them together.
    let top_y = match (spec.kind, banded) {
        (_, true) => body.waist_y - band - 0.01,
        (Kind::Dress, _) => body.waist_y - 0.01,
        _ => body.waist_y,
    };
    let waist_top = if gathered { waist * fullness } else { waist };
    // Tiers or a ruffle share the length: the skirt itself is the first tier.
    let (tiers, ruffle) = match spec.skirt {
        Skirt::Tiers => {
            let n = spec.tiers.unwrap_or(3);
            if !(2..=4).contains(&n) {
                return Err("tiers is 2 to 4".into());
            }
            (n, 0.)
        }
        Skirt::RuffleHem => (1, (0.18 * s).min(length / 3.)),
        _ => (1, 0.),
    };
    let first = if tiers > 1 {
        (length / f64::from(tiers)).max(hip_depth + 0.05)
    } else {
        length - ruffle
    };
    let rest = if tiers > 1 {
        (length - first) / f64::from(tiers - 1)
    } else {
        0.
    };
    let first_hem_y = top_y - first;
    let flare = match spec.silhouette {
        Silhouette::Fitted | Silhouette::Shift => 0.,
        Silhouette::ALine => 0.18,
        Silhouette::FitAndFlare => 0.45,
    };
    let hip = b.hip.max(waist_top);
    let mut hem_half = hip + flare * (first - hip_depth);
    // Wide enough to pass round the legs as the avatar stands.
    let legs = body.legs_quarter(body.waist_y - length);
    if hem_half < legs && tiers == 1 {
        d.notes.push(format!(
            "The hem was widened to {:.0} cm round to clear the avatar's stance",
            legs * 400.
        ));
        hem_half = legs;
    }
    // The right half from the waist's centre to the hem's, a curved hem when high-low.
    let outline = |side_len: f64, centre_len: f64, curve: bool| -> Vec<Seg> {
        let mut right = vec![seg(0., 0., "waist-right")];
        if waist_top < hip - 0.005 {
            right.push(seg(waist_top, 0., "hip-right"));
            right.push(seg(hip, hip_depth, "side-right"));
        } else {
            right.push(seg(waist_top, 0., "side-right"));
        }
        let corner = DVec2::new(hem_half, side_len);
        right.push(if curve {
            curved(
                corner,
                "hem-right",
                DVec2::new(0.6 * hem_half, side_len + (centre_len - side_len) * 0.55),
                DVec2::new(0.3 * hem_half, centre_len),
            )
        } else {
            seg(corner.x, corner.y, "hem-right")
        });
        symmetric(right, DVec2::new(0., centre_len))
    };
    let (front, back) = if spec.skirt == Skirt::HighLow {
        let delta = spec
            .high_low_cm
            .map_or(0.35 * (first - hip_depth), |cm| cm / 100.);
        let most = first - hip_depth - 0.08;
        if !(0.05..=most).contains(&delta) {
            return Err(format!(
                "high_low_cm is 5 to {:.0} cm for this skirt",
                most * 100.
            ));
        }
        // The sides rise a little less than half of it; the back keeps the length asked.
        let side = first - 0.45 * delta;
        d.built.push(format!(
            "high-low hem, {:.0} cm shorter in front",
            delta * 100.
        ));
        (
            outline(side, first - delta, true),
            outline(side, first, true),
        )
    } else {
        (outline(first, first, false), outline(first, first, false))
    };
    // Where the skirt starts (z): with a bodice that starts close to the torso, close too but
    // clear of the legs (and the feet, for a long skirt), or it swung from the waist seam for
    // long after; otherwise where draft_garment's dress starts.
    let (bodice_front, bodice_back) = bodice_z(body, spec);
    let (front_z, back_z) = match body.z_extent(hem, body.waist_y) {
        Some([f, k]) if spec.kind == Kind::Dress && bodice_front < FRONT_Z => (
            (f + BODICE_CLEARANCE).max(bodice_front).min(FRONT_Z),
            (k - BODICE_CLEARANCE).min(bodice_back).max(BACK_Z),
        ),
        _ => (FRONT_Z, BACK_Z),
    };
    let origin = |z: f64| DVec3::new(0., top_y, z);
    let mut fronts = vec![Piece::new(
        "skirt-front",
        "skirt front",
        front,
        origin(front_z),
    )];
    let mut backs = vec![Piece::new("skirt-back", "skirt back", back, origin(back_z))];

    // A slit: a seam left open from the hem up.
    if let Some(slit) = spec.slit {
        let h = slit.height_cm / 100.;
        let side_slit = matches!(slit.position, SlitAt::Left | SlitAt::Right);
        let most = if side_slit {
            first - hip_depth - 0.02
        } else {
            first - 0.10
        };
        if h > most {
            return Err(format!("A slit here is at most {:.0} cm high", most * 100.));
        }
        match slit.position {
            // The wearer's left is the pattern's right.
            SlitAt::Left | SlitAt::Right => {
                let edge = if slit.position == SlitAt::Left {
                    "side-right"
                } else {
                    "side-left"
                };
                for p in fronts.iter_mut().chain(backs.iter_mut()) {
                    split_side(p, edge, first - h)?;
                }
            }
            SlitAt::Front | SlitAt::FrontLeft | SlitAt::FrontRight | SlitAt::Back => {
                let x = match slit.position {
                    SlitAt::FrontLeft => 0.10 * s,
                    SlitAt::FrontRight => -0.10 * s,
                    _ => 0.,
                };
                let list = if slit.position == SlitAt::Back {
                    &mut backs
                } else {
                    &mut fronts
                };
                let whole = list.remove(0);
                let (l, r) = cut_vertical(&whole, x, first - h)?;
                d.sews.push(Sew {
                    id: format!("{}-seam", whole.id),
                    a: vec![(l.id.clone(), "cut".into())],
                    b: vec![(r.id.clone(), "cut".into())],
                    reverse_b: true,
                    ease: false,
                });
                list.push(l);
                list.push(r);
            }
        }
        d.built.push(format!(
            "{:.0} cm slit {}",
            slit.height_cm,
            match slit.position {
                SlitAt::Left => "in the left side seam",
                SlitAt::Right => "in the right side seam",
                SlitAt::Front => "at the centre front",
                SlitAt::Back => "at the centre back",
                SlitAt::FrontLeft => "over the left leg",
                SlitAt::FrontRight => "over the right leg",
            }
        ));
    }
    // Side seams of the skirt itself.
    let front_ids: Vec<String> = fronts.iter().map(|p| p.id.clone()).collect();
    let back_ids: Vec<String> = backs.iter().map(|p| p.id.clone()).collect();
    d.pieces.extend(fronts);
    d.pieces.extend(backs);
    for edge in ["hip-right", "side-right", "hip-left", "side-left"] {
        let f = front_ids.iter().find(|id| d.piece(id).has(edge)).cloned();
        let k = back_ids.iter().find(|id| d.piece(id).has(edge)).cloned();
        if let (Some(f), Some(k)) = (f, k) {
            d.sew(
                &format!("skirt-{edge}"),
                vec![(f, edge.into())],
                vec![(k, edge.into())],
                false,
                false,
            );
        }
    }

    if banded {
        let rect = symmetric(
            vec![
                seg(0., 0., "top-right"),
                seg(waist, 0., "side-right"),
                seg(waist, band, "bottom-right"),
            ],
            DVec2::new(0., band),
        );
        for (side, z) in [("front", FRONT_Z), ("back", BACK_Z)] {
            let piece = Piece::new(
                &format!("waistband-{side}"),
                &format!("waistband {side}"),
                rect.clone(),
                DVec3::new(0., body.waist_y, z),
            );
            let skirts: Vec<&Piece> = d
                .pieces
                .iter()
                .filter(|p| p.id.starts_with(&format!("skirt-{side}")))
                .collect();
            let a = chain(&[&piece], "bottom", false);
            let b = chain(&skirts, "waist", true);
            d.sews.push(Sew {
                id: format!("waistband-{side}-gathers"),
                a,
                b,
                reverse_b: true,
                ease: true,
            });
            d.pieces.push(piece);
        }
        for edge in ["side-right", "side-left"] {
            d.sew_same(
                &format!("waistband-{edge}"),
                "waistband-front",
                "waistband-back",
                edge,
                false,
            );
        }
    }
    // Tiers and a ruffle hang from the hem above, wider and gathered onto it.
    let mut above_front = front_ids.clone();
    let mut above_back = back_ids.clone();
    let mut half = hem_half;
    let mut top_y = first_hem_y;
    let extra: Vec<(f64, f64, &str)> = if tiers > 1 {
        (2..=tiers).map(|_| (rest, 1.4, "tier")).collect()
    } else if ruffle > 0. {
        vec![(ruffle, 1.8, "ruffle")]
    } else {
        vec![]
    };
    for (k, (height, full, what)) in extra.into_iter().enumerate() {
        let n = k + 2;
        let w = half * full;
        let rect = symmetric(
            vec![
                seg(0., 0., "top-right"),
                seg(w, 0., "side-right"),
                seg(w, height, "hem-right"),
            ],
            DVec2::new(0., height),
        );
        let id = |side: &str| {
            if what == "tier" {
                format!("tier-{n}-{side}")
            } else {
                format!("ruffle-{side}")
            }
        };
        for (side, z, above) in [
            (
                "front",
                front_z + LAYER_GAP * (k + 1) as f64,
                &mut above_front,
            ),
            ("back", back_z - LAYER_GAP * (k + 1) as f64, &mut above_back),
        ] {
            let piece = Piece::new(
                &id(side),
                &id(side).replace('-', " "),
                rect.clone(),
                DVec3::new(0., top_y, z),
            );
            let hosts: Vec<&Piece> = d.pieces.iter().filter(|p| above.contains(&p.id)).collect();
            let a = chain(&[&piece], "top", true);
            let b = chain(&hosts, "hem", false);
            d.sews.push(Sew {
                id: format!("{}-gathers", piece.id),
                a,
                b,
                reverse_b: true,
                ease: true,
            });
            *above = vec![piece.id.clone()];
            d.pieces.push(piece);
        }
        let base = if what == "tier" {
            format!("tier-{n}")
        } else {
            "ruffle".to_owned()
        };
        for edge in ["side-right", "side-left"] {
            d.sew_same(
                &format!("{base}-{edge}"),
                &id("front"),
                &id("back"),
                edge,
                false,
            );
        }
        half = w;
        top_y -= height;
    }
    let shape = match spec.skirt {
        Skirt::Gathered => "gathered".to_owned(),
        Skirt::Tiers => format!("{tiers} tiers, each 1.4 times as wide as the one above"),
        Skirt::RuffleHem => format!(
            "a ruffle {:.0} cm deep gathered along the hem",
            ruffle * 100.
        ),
        _ => match spec.silhouette {
            Silhouette::Fitted => "straight".into(),
            Silhouette::ALine => "A-line".into(),
            Silhouette::FitAndFlare => "flared".into(),
            Silhouette::Shift => "straight".into(),
        },
    };
    d.built.insert(
        0,
        format!(
            "skirt {:.0} cm from the waist, hem {:.0} cm round: {shape}",
            length * 100.,
            hem_half * 400.
        ),
    );
    Ok(())
}

/// Splits segment `edge` of `p` (a side seam) at height `y`: the lower part becomes a slit,
/// named like it ("slit-right"), left unsewn.
fn split_side(p: &mut Piece, edge: &str, y: f64) -> Result<(), String> {
    let i = p
        .outline
        .iter()
        .position(|s| s.name == edge)
        .ok_or_else(|| format!("{} has no {edge}", p.id))?;
    let a = p.outline[i].at;
    let b = p.outline[(i + 1) % p.outline.len()].at;
    if !((a.y.min(b.y) + 0.01)..(a.y.max(b.y) - 0.01)).contains(&y) {
        return Err("The slit does not fit in the side seam".into());
    }
    let t = (y - a.y) / (b.y - a.y);
    let q = a.lerp(b, t);
    let slit = edge.replace("side", "slit");
    // Down the right side, the slit is below; up the left side, it comes first.
    if b.y > a.y {
        p.outline.insert(i + 1, seg(q.x, q.y, &slit));
    } else {
        p.outline[i].name = slit;
        p.outline.insert(i + 1, seg(q.x, q.y, edge));
    }
    Ok(())
}

/// Cuts `p` along x = `x`: the piece to the left and the piece to the right, each with the
/// cut as a segment "cut" above `slit_y` (to be sewn) and "slit" below it (left open).
fn cut_vertical(p: &Piece, x: f64, slit_y: f64) -> Result<(Piece, Piece), String> {
    // Every point, with the two crossings of x inserted.
    let n = p.outline.len();
    let mut pts: Vec<Seg> = Vec::new();
    for i in 0..n {
        let s = &p.outline[i];
        let next = p.outline[(i + 1) % n].at;
        if s.bend.is_some() && (s.at.x - x) * (next.x - x) < 0. {
            return Err("A slit cannot cross a curved hem".into());
        }
        pts.push(s.clone());
        if (s.at.x - x) * (next.x - x) < 0. {
            let t = (x - s.at.x) / (next.x - s.at.x);
            let q = s.at.lerp(next, t);
            pts.push(Seg {
                at: q,
                name: s.name.clone(),
                bend: None,
            });
        }
    }
    // The points on the cut: one at the top (smallest y), one at the bottom.
    let on: Vec<usize> = (0..pts.len())
        .filter(|&i| (pts[i].at.x - x).abs() < 1e-9)
        .collect();
    if on.len() != 2 {
        return Err("A slit's cut must cross the piece once at the top and once at the hem".into());
    }
    let (top, bottom) = if pts[on[0]].at.y < pts[on[1]].at.y {
        (on[0], on[1])
    } else {
        (on[1], on[0])
    };
    let (ty, by) = (pts[top].at.y, pts[bottom].at.y);
    if !(ty + 0.05..by - 0.02).contains(&slit_y) {
        return Err("The slit is higher than the piece".into());
    }
    let m = pts.len();
    // Walk from `from` to `to` along the outline, then close up or down the cut.
    let walk = |from: usize, to: usize| -> Vec<Seg> {
        let mut out = Vec::new();
        let mut i = from;
        while i != to {
            out.push(pts[i].clone());
            i = (i + 1) % m;
        }
        out
    };
    // The right piece runs top → round the right → bottom, then up the cut.
    let mut right = walk(top, bottom);
    right.push(seg(x, by, "slit"));
    right.push(seg(x, slit_y, "cut"));
    // The left piece runs bottom → round the left → top, then down the cut.
    let mut left = walk(bottom, top);
    left.push(seg(x, ty, "cut"));
    left.push(seg(x, slit_y, "slit"));
    // Named by the pattern's sides, like segments: the left piece is the wearer's right.
    let piece = |side: &str, outline: Vec<Seg>| {
        Piece::new(
            &format!("{}-{side}", p.id),
            &format!("{} {side}", p.name),
            outline,
            p.origin,
        )
    };
    let mut lp = piece("left", left);
    let mut rp = piece("right", right);
    // Half a centimetre each way, so the cut's two sides start apart.
    lp.origin.x -= 0.005;
    rp.origin.x += 0.005;
    lp.grain = p.grain;
    rp.grain = p.grain;
    Ok((lp, rp))
}

/// The pattern as a template: pieces with their outlines moved to their own corner, seams,
/// layers and tacks.
fn into_template(d: &Draft) -> Result<GarmentTemplate, String> {
    let mut t = presets::basic(GarmentKind::Dress, SUBDIVISIONS);
    let proto = t.panels[0].clone();
    let proto_polygon = proto.polygon.clone().ok_or("no outline to copy")?;
    let mut shifts: BTreeMap<String, DVec2> = BTreeMap::new();
    t.panels = d
        .pieces
        .iter()
        .map(|p| {
            let all = p
                .outline
                .iter()
                .flat_map(|s| std::iter::once(s.at).chain(s.bend.into_iter().flatten()));
            let (lo, hi) = all.fold(
                (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
                |(lo, hi), q| (lo.min(q), hi.max(q)),
            );
            let sleeve = d.sleeves.iter().find(|(id, _, _)| *id == p.id);
            // A sleeve's outline is where its wrap and placement expect it.
            let shift = if sleeve.is_some() {
                DVec2::ZERO
            } else {
                DVec2::new(0.01 - lo.x, -lo.y)
            };
            shifts.insert(p.id.clone(), shift);
            let polygon = crate::garment::polygon::PolygonPattern {
                points: p.outline.iter().map(|s| s.at + shift).collect(),
                edges: p.outline.iter().map(|s| s.name.clone()).collect(),
                curves: p
                    .outline
                    .iter()
                    .filter_map(|s| {
                        s.bend
                            .map(|[a, b]| (s.name.clone(), [a + shift, b + shift]))
                    })
                    .collect(),
                ..proto_polygon.clone()
            };
            let placement = match sleeve {
                Some((_, placement, _)) => placement.clone(),
                None => Placement {
                    translation: DVec3::new(p.origin.x - shift.x, p.origin.y + shift.y, p.origin.z),
                    ..Default::default()
                },
            };
            Panel {
                id: p.id.clone(),
                name: p.name.clone(),
                pattern: Pattern {
                    width: hi.x + shift.x + 0.01,
                    height: hi.y + shift.y,
                    nx: 1,
                    ny: 1,
                },
                polygon: Some(polygon),
                grain_degrees: p.grain,
                placement,
                ..proto.clone()
            }
        })
        .collect();
    for (id, _, wrap) in &d.sleeves {
        t.panel_wraps.insert(id.clone(), *wrap);
    }
    let reference = |(panel, edge): &(String, String)| BoundaryRef {
        reversed: false,
        panel: panel.clone(),
        side: Side::Top,
        edge: Some(edge.clone()),
        range: [0., 1.],
    };
    let mut ids = BTreeMap::new();
    t.seams = d
        .sews
        .iter()
        .map(|s| {
            let n = ids.entry(s.id.clone()).or_insert(0);
            *n += 1;
            let id = if *n == 1 {
                s.id.clone()
            } else {
                format!("{}-{n}", s.id)
            };
            SeamSpec {
                id,
                a: reference(&s.a[0]),
                b: reference(&s.b[0]),
                a_tail: s.a[1..].iter().map(reference).collect(),
                b_tail: s.b[1..].iter().map(reference).collect(),
                reverse_b: s.reverse_b,
                notches: vec![],
                stiffness: crate::garment::seam::DEFAULT_SEAM_STIFFNESS
                    * if s.id.starts_with("shoulder") {
                        SHOULDER_STIFFER
                    } else {
                        SEAM_STIFFER
                    },
                allow_ease: s.ease,
            }
        })
        .collect();
    for p in &d.pieces {
        if p.layer > 0 {
            t.panel_layers.insert(p.id.clone(), p.layer);
        }
        // A waistband is interfaced: it holds the gathers without stretching.
        if p.id.starts_with("waistband") {
            t.strengthened_panels.insert(p.id.clone());
        }
    }
    t.tacks = d
        .tacks
        .iter()
        .enumerate()
        .map(|(k, ((pa, a), (pb, b)))| Tack {
            id: format!("cross-{}", k + 1),
            a: TackPoint {
                panel: pa.clone(),
                uv: *a + shifts[pa],
            },
            b: TackPoint {
                panel: pb.clone(),
                uv: *b + shifts[pb],
            },
        })
        .collect();
    t.compile()?;
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mannequin() -> Body {
        Body::of_avatar(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("assets/makehuman/mannequin.obj"),
        )
        .unwrap()
    }

    fn bench() -> Vec<(String, GarmentSpec)> {
        let text = include_str!("../evals/garment-specs/bench.json");
        let v: Value = serde_json::from_str(text).unwrap();
        v["specs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                (
                    c["id"].as_str().unwrap().to_owned(),
                    serde_json::from_value(c["spec"].clone()).unwrap(),
                )
            })
            .collect()
    }

    fn spec(v: Value) -> GarmentSpec {
        serde_json::from_value(v).unwrap()
    }

    fn seam<'a>(t: &'a GarmentTemplate, id: &str) -> &'a SeamSpec {
        t.seams
            .iter()
            .find(|s| s.id == id)
            .unwrap_or_else(|| panic!("no seam {id}"))
    }

    fn sewn(t: &GarmentTemplate, panel: &str, edge: &str) -> bool {
        t.seams.iter().any(|s| {
            s.references()
                .any(|r| r.panel == panel && r.edge.as_deref() == Some(edge))
        })
    }

    /// Length of a sewing side, metres, in rest arclength.
    fn side_length(t: &GarmentTemplate, refs: &[&BoundaryRef]) -> f64 {
        refs.iter()
            .map(|r| {
                let poly = t
                    .panels
                    .iter()
                    .find(|p| p.id == r.panel)
                    .and_then(|p| p.polygon.as_ref())
                    .unwrap();
                let i = poly
                    .edges
                    .iter()
                    .position(|e| Some(e) == r.edge.as_ref())
                    .unwrap();
                poly.edge_points(i)
                    .unwrap()
                    .windows(2)
                    .map(|w| w[0].distance(w[1]))
                    .sum::<f64>()
            })
            .sum()
    }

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

    #[test]
    fn the_red_gown_has_its_cowl_straps_ruching_and_slit() {
        let built = compile(
            &spec(json!({
                "length": "floor", "neckline": "cowl", "straps": "spaghetti",
                "bodice": "ruched", "slit": {"position": "front_left", "height_cm": 70},
                "fabric": "satin", "color_rgb": [168, 18, 30]
            })),
            &mannequin(),
            None,
        )
        .unwrap();
        let t = &built.template;
        let front = t.panels.iter().find(|p| p.id == "bodice-front").unwrap();
        // The cowl: cut on the bias, its neckline raised above the straps' roots.
        assert_eq!(front.grain_degrees, 45.);
        // The front's half neckline, metres along its curve.
        let neckline = |t: &GarmentTemplate| {
            let p = t.panels.iter().find(|p| p.id == "bodice-front").unwrap();
            let poly = p.polygon.as_ref().unwrap();
            let n = poly.edges.iter().position(|x| x == "neck-left").unwrap();
            poly.edge_points(n)
                .unwrap()
                .windows(2)
                .map(|w| w[0].distance(w[1]))
                .sum::<f64>()
        };
        let plain = compile(
            &spec(json!({"length": "floor", "straps": "spaghetti", "bodice": "ruched"})),
            &mannequin(),
            None,
        )
        .unwrap();
        // Its neckline is longer than a straight one's by the raise at the centre.
        assert!(neckline(t) > neckline(&plain.template) + 0.04);
        // Straps sewn front to back at the shoulders; the front gathered into the sides.
        for side in ["right", "left"] {
            assert!(!seam(t, &format!("shoulder-{side}")).allow_ease);
            assert!(seam(t, &format!("side-{side}")).allow_ease);
        }
        // The slit over the wearer's left leg (the pattern's right): a seam cut there, sewn
        // above the slit only.
        let cut = seam(t, "skirt-front-seam");
        assert_eq!(cut.a.edge.as_deref(), Some("cut"));
        assert!(!sewn(t, "skirt-front-left", "slit") && !sewn(t, "skirt-front-right", "slit"));
        let right = t
            .panels
            .iter()
            .find(|p| p.id == "skirt-front-right")
            .unwrap();
        let p = right.polygon.as_ref().unwrap();
        let slit = p.edges.iter().position(|e| e == "slit").unwrap();
        let pts = p.edge_points(slit).unwrap();
        assert!((pts[0].distance(pts[pts.len() - 1]) - 0.70).abs() < 1e-6);
        assert!(p.points.iter().all(|q| q.x >= 0.));
        // Silk, red, the waist sewn to the skirt.
        assert_eq!(
            t.fabric_appearance.values().next().unwrap().color_srgb,
            [168, 18, 30]
        );
        assert!(t.fabrics[0].name.contains("silk") || t.fabrics[0].name.contains("Silk"));
        assert!(t.seams.iter().any(|s| s.id == "waist-front"));
    }

    #[test]
    fn darts_take_the_waist_in_to_the_skirt_it_is_sewn_to() {
        let t = compile(&GarmentSpec::default(), &mannequin(), None)
            .unwrap()
            .template;
        for side in ["front", "back"] {
            for dart in ["right", "left"] {
                let s = seam(&t, &format!("dart-{side}-{dart}"));
                assert!(s.reverse_b && s.a.panel == s.b.panel);
            }
            let s = seam(&t, &format!("waist-{side}"));
            let a: Vec<_> = s.side(false).collect();
            let b: Vec<_> = s.side(true).collect();
            assert!(a.len() >= 3, "the waist runs between the darts");
            assert!(!s.allow_ease);
            assert!((side_length(&t, &a) - side_length(&t, &b)).abs() < 0.001);
        }
    }

    #[test]
    fn a_shift_hangs_straight_from_the_underarm() {
        let body = mannequin();
        let corners = |v: Value| {
            let t = compile(&spec(v), &body, None).unwrap().template;
            let front = t.panels.iter().find(|p| p.id == "bodice-front").unwrap();
            let poly = front.polygon.as_ref().unwrap();
            // Each named edge starts at the point of the same index.
            let at = |e: &str| poly.points[poly.edges.iter().position(|x| x == e).unwrap()];
            let dart = at("bust-dart-right-a").y - at("side-right-2").y;
            (at("side-right"), at("waist-right"), dart.abs())
        };
        let (underarm, waist, dart) = corners(json!({"silhouette": "shift"}));
        // Its side seam does not spread out below the underarm (to the hip, the skirt's job).
        assert!(waist.x <= underarm.x + 1e-9, "{underarm} {waist}");
        // A third of a fitted bodice's bust dart.
        let (_, _, fitted) = corners(json!({}));
        assert!((dart - 0.3 * fitted).abs() < 1e-6, "{dart} {fitted}");
    }

    #[test]
    fn crossed_fronts_overlap_one_over_the_other() {
        let t = compile(
            &spec(json!({"bodice": "crossed", "neckline": "v"})),
            &mannequin(),
            None,
        )
        .unwrap()
        .template;
        assert_eq!(t.panel_layers.get("bodice-front-right"), Some(&1));
        assert!(!t.panel_layers.contains_key("bodice-front-left"));
        assert_eq!(t.tacks.len(), 7);
        // Only the one over is sewn to the skirt; each is sewn at its own side.
        let waist = seam(&t, "waist-front");
        assert!(waist.side(false).all(|r| r.panel == "bodice-front-right"));
        assert!(sewn(&t, "bodice-front-right", "side-right"));
        assert!(sewn(&t, "bodice-front-left", "side-left"));
    }

    #[test]
    fn tiers_hang_gathered_from_the_tier_above() {
        let t = compile(
            &spec(json!({"kind": "skirt", "skirt": "tiers", "tiers": 3, "length": "ankle"})),
            &mannequin(),
            None,
        )
        .unwrap()
        .template;
        for n in [2, 3] {
            for side in ["front", "back"] {
                let s = seam(&t, &format!("tier-{n}-{side}-gathers"));
                assert!(s.allow_ease && s.reverse_b);
                let a: Vec<_> = s.side(false).collect();
                let b: Vec<_> = s.side(true).collect();
                assert!((side_length(&t, &a) / side_length(&t, &b) - 1.4).abs() < 0.01);
            }
        }
    }

    #[test]
    fn what_cannot_be_built_says_why() {
        let body = mannequin();
        for (v, says) in [
            (
                json!({"skirt": "tiers", "slit": {"position": "left", "height_cm": 30}}),
                "slit",
            ),
            (json!({"kind": "top", "length": "floor"}), "crop"),
            (json!({"length": "hip"}), "mini"),
            (json!({"fabric": "velvet"}), "Unknown fabric"),
            (
                json!({"slit": {"position": "left", "height_cm": 200}}),
                "5 to 110",
            ),
        ] {
            let e = compile(&spec(v.clone()), &body, None)
                .err()
                .unwrap_or_default();
            assert!(e.contains(says), "{v}: {e}");
        }
    }

    #[test]
    fn a_slit_reads_side_as_position_and_says_what_it_takes() {
        let read = |v: Value| serde_json::from_value::<GarmentSpec>(v);
        let s = read(json!({"slit": {"side": "left", "height_cm": 70}})).unwrap();
        assert_eq!(
            s.slit,
            Some(Slit {
                position: SlitAt::Left,
                height_cm: 70.
            })
        );
        // What the second real-model run sent: the error names the slit and its positions.
        for v in [
            json!({"slit": {"height_cm": 70, "seam": "front", "side": "left"}}),
            json!({"slit": {"height_cm": 70}}),
            json!({"slit": {"position": "leftish", "height_cm": 70}}),
        ] {
            let e = read(v.clone()).unwrap_err().to_string();
            assert!(e.contains("slit") && e.contains("front_left"), "{v}: {e}");
        }
    }

    #[test]
    fn long_sleeves_start_clear_of_the_arms() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/makehuman/mannequin.obj");
        let vertices = SurfaceMesh::load_obj(&path).unwrap().vertices;
        let built = compile(
            &spec(json!({"straps": "long_sleeves"})),
            &mannequin(),
            Some(&vertices),
        );
        assert!(built.is_ok(), "{:?}", built.err());
    }

    #[test]
    fn every_bench_spec_compiles() {
        let body = mannequin();
        for (id, spec) in bench() {
            compile(&spec, &body, None).unwrap_or_else(|e| panic!("{id}: {e}"));
        }
    }
}
