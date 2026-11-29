//! Pattern display overlays for the 2D board: piece names, outline segment lengths, the grid and
//! the avatar's front silhouette. Everything here is presentation only: it reads the template and
//! the collider surface and never writes a material coordinate, a placement or the history.
use eframe::egui::Color32;
use fashioncraft::{
    authoring,
    avatar::SurfaceMesh,
    garment::{curves, markings, polygon::PolygonPattern, template::Placement},
};
use glam::DVec2;
use serde::{Deserialize, Serialize};

/// What the pattern board draws besides the pieces. Stored in the preferences file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct PatternDisplay {
    /// Piece name above each piece.
    pub(super) names: bool,
    /// Rest length of every outline segment, beside the segment.
    pub(super) lengths: bool,
    /// The board grid and its scale readout.
    pub(super) grid: bool,
    /// The avatar seen from the front, behind the pieces.
    pub(super) silhouette: bool,
    /// Rulers along the top and left edges of the board.
    pub(super) rulers: bool,
    /// Guidelines (drawn and snapped to).
    pub(super) guides: bool,
    /// Unit the rulers and guide readouts use.
    pub(super) ruler_unit: super::board_guides::RulerUnit,
    /// Distances to the piece outline from the cursor (internal-line tool) and from the
    /// selected internal line.
    pub(super) measurements: bool,
    /// The board surface: the dark Graphite board (default) or Paper, a light cutting-table
    /// sheet. Only the 2D canvas changes; menus and panels keep the application theme. Saved
    /// under its historical name so older preference files keep their choice.
    #[serde(rename = "white_sheet")]
    pub(super) paper: bool,
    /// Each piece's grain line, with an arrow at each end.
    pub(super) grain: bool,
}

/// The board's colours for one surface: background, the three grid levels, piece fills and
/// the avatar silhouette.
pub(super) struct BoardColors {
    pub(super) background: Color32,
    /// Grid lines from the finest visible level (10 mm) to the major one (100 mm).
    pub(super) grid: [Color32; 3],
    pub(super) piece: Color32,
    pub(super) selected: Color32,
    pub(super) locked: Color32,
    /// Opaque: the silhouette's front and back triangles overlap.
    pub(super) silhouette: Color32,
    /// Secondary text and marks drawn straight on the board: scale bar, size readout.
    pub(super) muted: Color32,
}

/// Graphite board: the sunken board tone of the dark interface.
const GRAPHITE: Color32 = Color32::from_rgb(0x1f, 0x20, 0x23);
/// Paper board: a warm cutting-table sheet.
const PAPER: Color32 = Color32::from_rgb(0xf4, 0xf1, 0xea);

/// `rgb` at `alpha` (0–1), unmultiplied.
const fn tint(r: u8, g: u8, b: u8, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied_const(r, g, b, (alpha * 255. + 0.5) as u8)
}

impl PatternDisplay {
    pub(super) fn colors(&self) -> BoardColors {
        if self.paper {
            // Blue-grey ruling, as printed pattern paper.
            BoardColors {
                background: PAPER,
                grid: [
                    tint(34, 74, 120, 0.085),
                    tint(34, 74, 120, 0.19),
                    tint(34, 74, 120, 0.34),
                ],
                piece: tint(255, 254, 250, 0.78),
                selected: tint(0xdd, 0x2c, 0xce, 0.09),
                locked: tint(255, 254, 250, 0.4),
                silhouette: Color32::from_rgb(0xe6, 0xe1, 0xd6),
                muted: Color32::from_rgb(0x4b, 0x4e, 0x57),
            }
        } else {
            BoardColors {
                background: GRAPHITE,
                grid: [
                    tint(255, 255, 255, 0.03),
                    tint(255, 255, 255, 0.06),
                    tint(255, 255, 255, 0.095),
                ],
                piece: tint(226, 219, 206, 0.075),
                selected: tint(0xdd, 0x2c, 0xce, 0.075),
                locked: tint(226, 219, 206, 0.035),
                silhouette: Color32::from_rgb(0x29, 0x2a, 0x2e),
                muted: Color32::from_rgb(0xa4, 0xa6, 0xad),
            }
        }
    }
}

/// Grid spacing never closer than this on screen, pixels: finer levels fade out instead.
pub(super) const GRID_MIN_PX: f64 = 6.;

/// The metric grid's levels at a zoom, finest first, in metres: 10, 50 and 100 mm while each
/// is at least [`GRID_MIN_PX`] apart, giving way to 500 mm and 1 m when zoomed far out. At most
/// three levels; each one divides the next.
pub(super) fn grid_levels(pixels_per_metre: f32) -> Vec<f64> {
    [0.01, 0.05, 0.1, 0.5, 1.]
        .into_iter()
        .filter(|step| step * f64::from(pixels_per_metre) >= GRID_MIN_PX)
        .take(3)
        .collect()
}

/// Which colour a grid line `k` steps of `levels[0]` from the origin takes, as an index into
/// [`BoardColors::grid`]: 2 for the coarsest visible level, then 1 and 0, so the major line
/// always reads strongest whatever the zoom.
pub(super) fn grid_tier(k: i64, levels: &[f64]) -> usize {
    let Some(&fine) = levels.first() else {
        return 2;
    };
    let level = levels
        .iter()
        .rposition(|step| k.rem_euclid((step / fine).round().max(1.) as i64) == 0)
        .unwrap_or(0);
    2 - (levels.len() - 1 - level).min(2)
}

impl Default for PatternDisplay {
    fn default() -> Self {
        Self {
            names: true,
            lengths: false,
            grid: true,
            silhouette: true,
            rulers: false,
            guides: true,
            ruler_unit: Default::default(),
            measurements: true,
            paper: false,
            grain: true,
        }
    }
}

/// Label for one outline segment, in the piece's local material frame (metres).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct SegmentLabel {
    pub(super) edge: String,
    /// Arclength midpoint of the segment.
    pub(super) at: DVec2,
    /// Unit direction pointing away from the piece at the midpoint.
    pub(super) outward: DVec2,
    /// Sampled rest length in metres, the value `authoring::edge_length` reports.
    pub(super) length_m: f64,
}

/// One label per outline segment. Lengths use the same sampling as the mesher, the seam
/// compiler and the inspector, so the board never disagrees with the length card. Holes and
/// internal lines are not labelled. A malformed outline yields no labels.
pub(super) fn segment_labels(polygon: &PolygonPattern) -> Vec<SegmentLabel> {
    // Orientation from the signed area, so a clockwise hand-edited outline still gets its
    // labels outside rather than inside.
    let area: f64 = (0..polygon.points.len())
        .map(|i| {
            let a = polygon.points[i];
            let b = polygon.points[(i + 1) % polygon.points.len()];
            a.perp_dot(b)
        })
        .sum();
    let side = if area >= 0. { 1. } else { -1. };
    let mut labels = Vec::with_capacity(polygon.edges.len());
    for (k, edge) in polygon.edges.iter().enumerate() {
        let Ok(points) = polygon.edge_points(k) else {
            return Vec::new();
        };
        let Ok(length_m) = authoring::edge_length(polygon, edge) else {
            return Vec::new();
        };
        let at = curves::arclength_point(&points, 0.5);
        let ahead = curves::arclength_point(&points, 0.55) - curves::arclength_point(&points, 0.45);
        let tangent = if ahead.length_squared() > 1e-18 {
            ahead
        } else {
            points[points.len() - 1] - points[0]
        };
        let outward = (DVec2::new(tangent.y, -tangent.x) * side).normalize_or_zero();
        labels.push(SegmentLabel {
            edge: edge.clone(),
            at,
            outward,
            length_m,
        });
    }
    labels
}

/// Whether a segment is long enough on screen to carry its label: the label must fit along
/// the segment with a little room to spare, otherwise labels of short neighbours pile up.
pub(super) fn label_fits(length_m: f64, pixels_per_metre: f32, label_width_px: f32) -> bool {
    let on_screen = length_m * f64::from(pixels_per_metre);
    on_screen.is_finite() && on_screen >= f64::from(label_width_px) + 8.
}

/// A piece's grain line on the board, in board metres: the line the DXF export writes
/// (`markings::grain_line`, through the middle of the outline along `grain_degrees`), carried
/// with the piece by its board origin and its 2D rotation. Presentation only.
pub(super) fn board_grain_line(
    outline: &[DVec2],
    grain_degrees: f64,
    origin: DVec2,
    rotation_degrees: f64,
) -> Option<[DVec2; 2]> {
    if outline.len() < 3 || !grain_degrees.is_finite() {
        return None;
    }
    let line = markings::grain_line(outline, grain_degrees)
        .map(|p| origin + authoring::rotate_2d(p, rotation_degrees));
    (line[0].is_finite() && line[1].is_finite() && line[0].distance(line[1]) > 1e-9).then_some(line)
}

/// The two open arrowheads of a grain line drawn from `a` to `b` on screen, each as a
/// three-point polyline (barb, tip, barb) with barbs `size` pixels long at 25° to the line:
/// the head at `b` first, then the one at `a`.
pub(super) fn grain_arrowheads(a: DVec2, b: DVec2, size: f64) -> [[DVec2; 3]; 2] {
    let d = (b - a).normalize_or_zero();
    let head = |tip: DVec2, back: DVec2| {
        [
            tip + authoring::rotate_2d(back, 25.) * size,
            tip,
            tip + authoring::rotate_2d(back, -25.) * size,
        ]
    };
    [head(b, -d), head(a, d)]
}

/// Millimetre readout used on the board, one decimal like the rest of the board.
pub(super) fn length_text(length_m: f64) -> String {
    format!("{:.1} mm", authoring::m_to_mm(length_m))
}

/// Whether a placement leaves the piece facing the front camera unrotated: then its material
/// frame and the front view of the avatar differ only by a translation and a flip of v.
pub(super) fn is_front_aligned(placement: &Placement) -> bool {
    placement
        .rotation_degrees
        .to_array()
        .iter()
        .all(|d| d.is_finite() && (d.rem_euclid(360.) < 0.5 || d.rem_euclid(360.) > 359.5))
}

/// Front silhouette of the avatar in a piece's local material frame (metres, v down).
///
/// With a front-aligned reference placement `t`, the material point (u, v) sits at 3D
/// (u + t.x, t.y − v), so the avatar point (x, y) lands at (x − t.x, t.y − y): the silhouette
/// lines up with where that piece hangs on the body. Without a reference the head top sits on
/// v = 0 and the body is centred on u = 0. Depth is dropped; triangles keep the surface indices.
pub(super) fn silhouette_uv(surface: &SurfaceMesh, reference: Option<&Placement>) -> Vec<DVec2> {
    let (dx, top) = match reference {
        Some(placement) => (placement.translation.x, placement.translation.y),
        None => (
            0.,
            surface
                .vertices
                .iter()
                .map(|v| v.y)
                .fold(f64::NEG_INFINITY, f64::max),
        ),
    };
    surface
        .vertices
        .iter()
        .map(|v| DVec2::new(v.x - dx, top - v.y))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;
    use std::collections::BTreeMap;

    fn polygon(points: &[(f64, f64)], curves: &[(&str, [DVec2; 2])]) -> PolygonPattern {
        PolygonPattern {
            points: points.iter().map(|&(x, y)| DVec2::new(x, y)).collect(),
            edges: (0..points.len()).map(|i| format!("e{i}")).collect(),
            subdivisions: 1,
            meshing: None,
            curves: curves.iter().map(|(n, c)| (n.to_string(), *c)).collect(),
            holes: vec![],
            lines: vec![],
            target_lengths: BTreeMap::new(),
            seam_allowances: BTreeMap::new(),
            notches: BTreeMap::new(),
        }
    }

    #[test]
    fn straight_segments_report_exact_lengths_outside_the_piece() {
        let rect = polygon(&[(0., 0.), (0.4, 0.), (0.4, 0.6), (0., 0.6)], &[]);
        let labels = segment_labels(&rect);
        let lengths: Vec<f64> = labels.iter().map(|l| l.length_m).collect();
        assert_eq!(lengths, vec![0.4, 0.6, 0.4, 0.6]);
        let centre = DVec2::new(0.2, 0.3);
        for label in &labels {
            assert!((label.outward.length() - 1.).abs() < 1e-12);
            assert!((label.at - centre).dot(label.outward) > 0., "{label:?}");
        }
        assert_eq!(labels[0].at, DVec2::new(0.2, 0.));
        assert_eq!(length_text(labels[1].length_m), "600.0 mm");
    }

    #[test]
    fn clockwise_outlines_still_label_outward() {
        let rect = polygon(&[(0., 0.), (0., 0.6), (0.4, 0.6), (0.4, 0.)], &[]);
        for label in segment_labels(&rect) {
            assert!(
                (label.at - DVec2::new(0.2, 0.3)).dot(label.outward) > 0.,
                "{label:?}"
            );
        }
    }

    #[test]
    fn curved_lengths_match_the_inspector_and_converge_to_the_true_arclength() {
        // A cubic hem bowing 0.075 m below the bottom edge.
        let c = [DVec2::new(0.3, 0.7), DVec2::new(0.1, 0.7)];
        let shape = polygon(&[(0., 0.), (0.4, 0.), (0.4, 0.6), (0., 0.6)], &[("e2", c)]);
        let labels = segment_labels(&shape);
        assert_eq!(
            labels[2].length_m,
            authoring::edge_length(&shape, "e2").unwrap()
        );
        // Reference arclength by dense uniform sampling of the same cubic.
        let p = [DVec2::new(0.4, 0.6), c[0], c[1], DVec2::new(0., 0.6)];
        let n = 200_000;
        let dense: f64 = (0..n)
            .map(|i| {
                let a = curves::cubic(p, i as f64 / n as f64);
                let b = curves::cubic(p, (i + 1) as f64 / n as f64);
                a.distance(b)
            })
            .sum();
        // Flattening at 0.25 mm chord error loses well under 0.1 mm of length here.
        assert!(
            (dense - labels[2].length_m).abs() < 1e-4,
            "{dense} vs {}",
            labels[2].length_m
        );
        assert!(labels[2].length_m > 0.4);
        // The midpoint label sits below the hem, away from the piece.
        assert!(labels[2].outward.y > 0.9);
    }

    #[test]
    fn labels_wait_for_room_along_their_segment() {
        // A 145.6 mm neckline at 184 px/m is 26.8 px long: a 48 px label does not fit.
        assert!(!label_fits(0.1456, 184., 48.));
        // Zoomed in to 600 px/m the same segment is 87 px long and gets its label.
        assert!(label_fits(0.1456, 600., 48.));
        assert!(!label_fits(f64::NAN, 600., 48.));
    }

    #[test]
    fn the_grid_keeps_10_50_100_mm_while_they_fit_and_coarsens_when_zoomed_out() {
        // 1000 px/m: 10 mm lines are 10 px apart, so all three metric levels show.
        assert_eq!(grid_levels(1000.), vec![0.01, 0.05, 0.1]);
        // 200 px/m: 10 mm would be 2 px apart and gives way.
        assert_eq!(grid_levels(200.), vec![0.05, 0.1, 0.5]);
        // The board's widest zoom still has a grid.
        assert_eq!(grid_levels(40.), vec![0.5, 1.]);
        for scale in [40., 120., 400., 2400.] {
            let levels = grid_levels(scale);
            assert!(!levels.is_empty() && levels.len() <= 3);
            for step in &levels {
                assert!(step * f64::from(scale) >= GRID_MIN_PX, "{scale}: {step}");
            }
            for pair in levels.windows(2) {
                let ratio = pair[1] / pair[0];
                assert!((ratio - ratio.round()).abs() < 1e-9, "{levels:?}");
            }
        }
    }

    #[test]
    fn grid_lines_take_the_tier_of_the_coarsest_level_through_them() {
        let levels = [0.01, 0.05, 0.1];
        // Every 100 mm is major, every 50 mm mid, the rest fine, on both sides of zero.
        for (k, tier) in [(0, 2), (10, 2), (-20, 2), (5, 1), (-15, 1), (3, 0), (-7, 0)] {
            assert_eq!(grid_tier(k, &levels), tier, "line {k}");
        }
        // Zoomed out to two levels, the coarser one still reads as major.
        assert_eq!(grid_tier(2, &[0.5, 1.]), 2);
        assert_eq!(grid_tier(1, &[0.5, 1.]), 1);
    }

    #[test]
    fn graphite_is_the_default_board_and_paper_loads_from_older_preferences() {
        let display = PatternDisplay::default();
        assert!(!display.paper);
        assert_eq!(display.colors().background, GRAPHITE);
        // Files saved with the light sheet on open on Paper.
        let old: PatternDisplay = serde_json::from_str(r#"{"white_sheet": true}"#).unwrap();
        assert!(old.paper);
        assert_eq!(old.colors().background, PAPER);
        let saved = serde_json::to_string(&old).unwrap();
        assert!(saved.contains(r#""white_sheet":true"#), "{saved}");
        // Pieces are translucent on both surfaces, never a flat opaque fill.
        for paper in [false, true] {
            let colors = PatternDisplay { paper, ..display }.colors();
            assert!(colors.piece.a() < 255 && colors.selected.a() < 255);
            assert_eq!(colors.silhouette.a(), 255);
        }
    }

    #[test]
    fn malformed_outlines_yield_no_labels() {
        let mut bad = polygon(&[(0., 0.), (0.4, 0.), (0.4, 0.6)], &[]);
        bad.edges.pop();
        assert!(segment_labels(&bad).is_empty());
    }

    #[test]
    fn front_alignment_accepts_full_turns_only() {
        let at = |r: [f64; 3]| Placement {
            translation: DVec3::ZERO,
            rotation_degrees: DVec3::from_array(r),
        };
        assert!(is_front_aligned(&at([0., 0., 0.])));
        assert!(is_front_aligned(&at([360., -360., 0.2])));
        assert!(!is_front_aligned(&at([0., 180., 0.])));
        assert!(!is_front_aligned(&at([0., 0., 90.])));
        assert!(!is_front_aligned(&at([f64::NAN, 0., 0.])));
    }

    #[test]
    fn silhouette_follows_the_reference_piece() {
        let surface = SurfaceMesh {
            vertices: vec![
                DVec3::new(-0.2, 1.7, 0.1),
                DVec3::new(0.2, 1.0, -0.1),
                DVec3::new(0., 0., 0.),
            ],
            triangles: vec![[0, 1, 2]],
        };
        let placement = Placement {
            translation: DVec3::new(-0.2, 1.4, 0.15),
            rotation_degrees: DVec3::ZERO,
        };
        let uv = silhouette_uv(&surface, Some(&placement));
        // A material point maps to 3D exactly where the avatar point it overlays lies.
        for (vertex, uv) in surface.vertices.iter().zip(&uv) {
            let local = DVec3::new(uv.x, -uv.y, 0.);
            let world = placement.transform(local);
            assert!((world.x - vertex.x).abs() < 1e-12 && (world.y - vertex.y).abs() < 1e-12);
        }
        let free = silhouette_uv(&surface, None);
        assert_eq!(free[0], DVec2::new(-0.2, 0.));
        assert!((free[2].y - 1.7).abs() < 1e-12);
    }

    fn degrees_of(d: DVec2) -> f64 {
        d.y.atan2(d.x).to_degrees().rem_euclid(360.)
    }

    fn angle_gap(a: f64, b: f64) -> f64 {
        let gap = (a - b).rem_euclid(360.);
        gap.min(360. - gap)
    }

    /// The board's grain line runs along the piece's grain turned by its 2D rotation, to a
    /// hundredth of a degree, through the middle of the piece wherever it sits on the board.
    #[test]
    fn the_board_grain_line_follows_the_grain_and_the_piece_rotation() {
        let outline = [
            DVec2::new(0., 0.),
            DVec2::new(0.3, 0.),
            DVec2::new(0.35, 0.5),
            DVec2::new(-0.05, 0.5),
        ];
        let centre = DVec2::new(0.15, 0.25);
        let origin = DVec2::new(1.2, -0.4);
        for grain in [0., 45., 90., -30., 137.5] {
            for rotation in [0., 15., 90., -72.25, 180.] {
                let [a, b] = board_grain_line(&outline, grain, origin, rotation).unwrap();
                let gap = angle_gap(degrees_of(b - a), grain + rotation);
                assert!(
                    gap < 0.01,
                    "grain {grain}, rotation {rotation}: off by {gap}°"
                );
                let middle = (a + b) * 0.5;
                let expected = origin + authoring::rotate_2d(centre, rotation);
                assert!(middle.distance(expected) < 1e-12, "{middle} vs {expected}");
            }
        }
        // 60 % of the outline's extent along the grain: vertical grain on a 0.5 m tall piece.
        let [a, b] = board_grain_line(&outline, 90., DVec2::ZERO, 0.).unwrap();
        assert!((a.distance(b) - 0.3).abs() < 1e-12);
        // It is the line the DXF export writes, in the board frame.
        assert_eq!(
            board_grain_line(&outline, 30., DVec2::ZERO, 0.).unwrap(),
            markings::grain_line(&outline, 30.)
        );
        assert!(board_grain_line(&outline[..2], 0., DVec2::ZERO, 0.).is_none());
        assert!(board_grain_line(&outline, f64::NAN, DVec2::ZERO, 0.).is_none());
    }

    #[test]
    fn grain_arrowheads_point_out_from_both_ends() {
        let (a, b) = (DVec2::new(10., 10.), DVec2::new(110., 10.));
        let [head, tail] = grain_arrowheads(a, b, 7.);
        assert_eq!(head[1], b);
        assert_eq!(tail[1], a);
        for (tip, barbs, back) in [(b, [head[0], head[2]], -1.), (a, [tail[0], tail[2]], 1.)] {
            for barb in barbs {
                let d = barb - tip;
                assert!((d.length() - 7.).abs() < 1e-9);
                // Swept back along the line, 25° off it, one barb on each side.
                assert!(d.x * back > 0.);
                let off = angle_gap(degrees_of(d), degrees_of(DVec2::new(back, 0.)));
                assert!((off - 25.).abs() < 1e-9, "{off}");
            }
            assert!((barbs[0].y - tip.y) * (barbs[1].y - tip.y) < 0.);
        }
    }
}
