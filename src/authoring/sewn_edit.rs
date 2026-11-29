//! Outline edits on boundaries that carry sewing and drafting data: what splitting a boundary,
//! removing a point between two boundaries or cutting a dart into one does to the seams,
//! notches, target lengths and grading that refer to those boundaries by name.
//!
//! Every helper works on the template being edited inside [`super::apply`], so an error
//! leaves the document as it was and undo restores it whole.
use super::{curves, unused_id};
use crate::garment::{
    GarmentTemplate,
    grading::pom::{MeasureKind, Segment},
    seam::{BoundaryRef, SeamSpec, Side, rewrite::Rewritten},
};
use glam::DVec2;

/// Sampled rest length of a seam reference in `template`, metres: the same sampling the mesher
/// and the seam compiler use.
pub(super) fn ref_length(template: &GarmentTemplate, r: &BoundaryRef) -> Result<f64, String> {
    let panel = template
        .panels
        .iter()
        .find(|p| p.id == r.panel)
        .ok_or_else(|| format!("Missing seam panel {}", r.panel))?;
    let full = match (&r.edge, &panel.polygon) {
        (Some(edge), Some(polygon)) => super::edge_length(polygon, edge)?,
        (None, None) => match r.side {
            Side::Top | Side::Bottom => panel.pattern.width,
            Side::Left | Side::Right => panel.pattern.height,
        },
        _ => return Err(format!("Seam reference on {} has no boundary", r.panel)),
    };
    Ok(full * (r.range[1] - r.range[0]))
}

/// An id for the second part of a cut seam, unused by any seam: `<seam>_part_<n>`, counted
/// from the original seam when a part is cut again.
pub(super) fn part_id(spec: &SeamSpec, seams: &[SeamSpec]) -> String {
    let base = spec.id.split("_part_").next().unwrap_or(&spec.id);
    let prefix: String = base.chars().take(60).collect();
    unused_id(
        &format!("{prefix}_part"),
        seams.iter().map(|s| s.id.clone()),
    )
}

/// Carry what the document keeps by seam id through a rewrite: a cut seam's parts share its
/// strength, fold and active state; parts dropped with cut-away material lose theirs. A seam
/// with a tear or a zipper cannot be cut, as those are placed by share of its length.
pub(super) fn carry_seam_data(t: &mut GarmentTemplate, done: &Rewritten) -> Result<(), String> {
    for (parent, child) in &done.cut {
        if t.seam_tears.contains_key(parent) || t.seam_zippers.contains_key(parent) {
            return Err(format!(
                "Seam {parent} has a tear or a zipper; remove it before cutting the seam"
            ));
        }
        if let Some(v) = t.seam_strengths.get(parent).copied() {
            t.seam_strengths.insert(child.clone(), v);
        }
        if let Some(v) = t.seam_folds.get(parent).cloned() {
            t.seam_folds.insert(child.clone(), v);
        }
        if t.inactive_seams.contains(parent) {
            t.inactive_seams.insert(child.clone());
        }
    }
    for id in &done.dropped {
        t.seam_strengths.remove(id);
        t.seam_folds.remove(id);
        t.inactive_seams.remove(id);
    }
    Ok(())
}

/// Flattened length of a cubic, as the mesher samples it.
pub(super) fn flat_length(cubic: [DVec2; 4]) -> Result<f64, String> {
    Ok(curves::flatten(cubic, curves::FLATNESS_M)?
        .windows(2)
        .map(|p| p[0].distance(p[1]))
        .sum())
}

/// Largest nudge of a control point, metres: a control point moved by `d` moves the curve by at
/// most 4/9 `d`, so the curve stays within the flattening tolerance of where it was.
const MAX_NUDGE_M: f64 = curves::FLATNESS_M * 9. / 4.;

/// The cubic with one control point (1 or 2) nudged so its flattened length is `target`.
/// Splitting or joining a cubic changes where the adaptive flattening samples it, by up to
/// some hundredths of a millimetre. The smallest nudge found (a few times that error, the curve
/// moving by at most the flattening tolerance) gives the sewn length back exactly. `None` when
/// no such nudge does it (the sampling jumps there).
pub(super) fn match_flat_length(
    cubic: [DVec2; 4],
    handle: usize,
    target: f64,
) -> Option<[DVec2; 4]> {
    let with = |offset: DVec2| {
        let mut c = cubic;
        c[handle] += offset;
        c
    };
    let error = |offset: DVec2| flat_length(with(offset)).ok().map(|l| l - target);
    let tolerance = 1e-12 * target.max(1e-3);
    let at_zero = error(DVec2::ZERO)?;
    if at_zero.abs() <= tolerance {
        return Some(cubic);
    }
    // Directions to try: the sampled length's gradient, then eight compass directions.
    let h = 1e-5;
    let gradient = DVec2::new(
        error(DVec2::new(h, 0.))? - error(DVec2::new(-h, 0.))?,
        error(DVec2::new(0., h))? - error(DVec2::new(0., -h))?,
    );
    let mut directions = vec![];
    if gradient.length() > 0. {
        directions.push(gradient.normalize() * -at_zero.signum());
    }
    directions.extend((0..8).map(|k| DVec2::from_angle(k as f64 * std::f64::consts::FRAC_PI_4)));
    let mut best: Option<(f64, [DVec2; 4])> = None;
    for direction in directions {
        // Bracket the first sign change going out along `direction`, then bisect.
        let mut previous = (0., at_zero);
        let mut bracket = None;
        let mut reach = 2e-6;
        while reach <= MAX_NUDGE_M {
            let Some(e) = error(direction * reach) else {
                break;
            };
            if e.signum() != at_zero.signum() {
                bracket = Some((previous, reach));
                break;
            }
            previous = (reach, e);
            reach *= 1.25;
        }
        let Some(((mut lo, mut lo_error), mut hi)) = bracket else {
            continue;
        };
        if best.is_some_and(|(s, _)| s <= lo) {
            continue;
        }
        for _ in 0..200 {
            let mid = 0.5 * (lo + hi);
            let Some(e) = error(direction * mid) else {
                break;
            };
            if e.abs() <= tolerance {
                if best.is_none_or(|(s, _)| mid < s) {
                    best = Some((mid, with(direction * mid)));
                }
                break;
            }
            if e.signum() == lo_error.signum() {
                lo = mid;
                lo_error = e;
            } else {
                hi = mid;
            }
            if hi - lo < 1e-18 {
                break;
            }
        }
    }
    best.map(|(_, c)| c)
}

/// The two halves of a split cubic with the outer handle of one of them (the first half's
/// start or the second half's end, so the joint keeps its tangent) nudged until their
/// flattened lengths add up to `total`; the smaller nudge wins.
pub(super) fn match_split_length(
    left: [DVec2; 4],
    right: [DVec2; 4],
    total: f64,
) -> Option<([DVec2; 4], [DVec2; 4])> {
    let second = flat_length(left)
        .ok()
        .and_then(|l| match_flat_length(right, 2, total - l))
        .map(|r| (r[2].distance(right[2]), (left, r)));
    let first = flat_length(right)
        .ok()
        .and_then(|r| match_flat_length(left, 1, total - r))
        .map(|l| (l[1].distance(left[1]), (l, right)));
    [second, first]
        .into_iter()
        .flatten()
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, halves)| halves)
}

/// The single cubic that two consecutive cubics are the de Casteljau halves of, with the
/// parameter of their joint, when they are within `tolerance` metres of that.
///
/// It is rebuilt from the first half and the second half's start handle, so a second half
/// whose end handle was nudged to keep a sewn length (see [`match_flat_length`]) still rejoins.
pub(super) fn rejoin(
    left: [DVec2; 4],
    right: [DVec2; 4],
    tolerance: f64,
) -> Option<([DVec2; 4], f64)> {
    let [p0, a, b, m] = left;
    let [_, c, _, p3] = right;
    let span = c - b;
    if span.length_squared() < 1e-24 {
        return None;
    }
    // The joint divides B–C at the parameter.
    let t = (m - b).dot(span) / span.length_squared();
    if !(1e-3..=1. - 1e-3).contains(&t) {
        return None;
    }
    let p12 = (b - a * (1. - t)) / t;
    let p23 = (c - p12 * (1. - t)) / t;
    let joined = [p0, p0 + (a - p0) / t, (p23 - p3 * t) / (1. - t), p3];
    if joined.iter().any(|p| !p.is_finite()) {
        return None;
    }
    let (l, r) = super::split_cubic(joined, t);
    let traced = (0..=16).all(|i| {
        let u = i as f64 / 16.;
        curves::cubic(r, u).distance(curves::cubic(right, u)) <= tolerance
    });
    let close = l
        .iter()
        .zip(&left)
        .all(|(x, y)| x.distance(*y) <= tolerance)
        && r[1].distance(c) <= tolerance
        && traced;
    close.then_some((joined, t))
}

/// A straight boundary as the cubic tracing it.
pub(super) fn line_cubic(a: DVec2, b: DVec2) -> [DVec2; 4] {
    [a, a.lerp(b, 1. / 3.), a.lerp(b, 2. / 3.), b]
}

/// Length points of measure that add up boundary `edge` of `panel` add up its new second half
/// `name` too.
pub(super) fn split_measurements(t: &mut GarmentTemplate, panel: &str, edge: &str, name: &str) {
    let Some(grading) = t.grading.as_mut() else {
        return;
    };
    for m in &mut grading.measurements {
        if let MeasureKind::Length { segments } = &mut m.kind {
            let mut out = Vec::with_capacity(segments.len() + 1);
            for s in segments.drain(..) {
                let hit = s.panel == panel && s.edge == edge;
                out.push(s);
                if hit {
                    out.push(Segment {
                        panel: panel.to_string(),
                        edge: name.to_string(),
                    });
                }
            }
            *segments = out;
        }
    }
}

/// Points of measure after `outgoing` joins `incoming`: a length adding up both adds the joined
/// boundary once. One that measures only one of the two, or from the removed point, cannot be
/// kept and is refused.
pub(super) fn join_measurements(
    t: &mut GarmentTemplate,
    panel: &str,
    incoming: &str,
    outgoing: &str,
) -> Result<(), String> {
    let Some(grading) = t.grading.as_mut() else {
        return Ok(());
    };
    for m in &mut grading.measurements {
        match &mut m.kind {
            MeasureKind::Distance { panel: p, from, to } => {
                if p == panel && (from == outgoing || to == outgoing) {
                    return Err(format!(
                        "Point of measure {} starts or ends at this point; change it first",
                        m.name
                    ));
                }
            }
            MeasureKind::Length { segments } => {
                let has = |e: &str| segments.iter().any(|s| s.panel == panel && s.edge == e);
                match (has(incoming), has(outgoing)) {
                    (true, true) => segments.retain(|s| !(s.panel == panel && s.edge == outgoing)),
                    (false, false) => {}
                    _ => {
                        return Err(format!(
                            "Point of measure {} adds up only one of this point's boundaries; change it first",
                            m.name
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CUBIC: [DVec2; 4] = [
        DVec2::ZERO,
        DVec2::new(0.1, 0.2),
        DVec2::new(0.3, 0.25),
        DVec2::new(0.4, 0.),
    ];

    /// The halves of every split of the curve, one outer handle nudged to keep the sampled
    /// length exactly.
    fn nudged_halves() -> Vec<(f64, [DVec2; 4], [DVec2; 4])> {
        let total = flat_length(CUBIC).unwrap();
        (1..40)
            .map(|k| {
                let t = k as f64 / 40.;
                let (l, r) = super::super::split_cubic(CUBIC, t);
                let (nl, nr) = match_split_length(l, r, total).unwrap();
                let sum = flat_length(nl).unwrap() + flat_length(nr).unwrap();
                assert!((sum - total).abs() < 1e-12, "{t}");
                // The nudge stays within its bound and the joint keeps its tangent.
                assert!(nl[1].distance(l[1]) <= MAX_NUDGE_M, "{t}");
                assert!(nr[2].distance(r[2]) <= MAX_NUDGE_M, "{t}");
                assert_eq!((nl[2], nl[3], nr[1]), (l[2], l[3], r[1]), "{t}");
                (t, nl, nr)
            })
            .collect()
    }

    #[test]
    fn a_handle_nudge_gives_an_exact_flattened_length() {
        assert_eq!(nudged_halves().len(), 39);
    }

    #[test]
    fn a_split_cubic_rejoins_into_the_original() {
        let (l, r) = super::super::split_cubic(CUBIC, 0.37);
        let (joined, t) = rejoin(l, r, 1e-12).unwrap();
        assert!((t - 0.37).abs() < 1e-12);
        for (a, b) in joined.iter().zip(&CUBIC) {
            assert!(a.distance(*b) < 1e-12);
        }
        let bent = [r[0], r[1] + DVec2::new(0., 0.01), r[2], r[3]];
        assert!(rejoin(l, bent, 1e-6).is_none());
    }

    #[test]
    fn nudged_halves_rejoin_near_the_original() {
        for (t, l, r) in nudged_halves() {
            let (joined, at) = rejoin(l, r, curves::FLATNESS_M).unwrap();
            assert!((at - t).abs() < 1e-9, "{t}");
            for (a, b) in joined.iter().zip(&CUBIC) {
                assert!(a.distance(*b) < 4. * MAX_NUDGE_M, "{t}");
            }
        }
    }
}
