//! Rewriting seam references when an outline boundary is split, joined to its neighbour or has
//! a stretch cut out (a dart's mouth).
//!
//! A [`BoundaryRef`] names a stretch of a boundary by normalized rest arclength. When the
//! boundary changes identity, every stretch is carried to the boundaries that now hold the same
//! material, in the same order along each sewing side, so a side becomes a longer M:N chain
//! (a split) or a shorter one (a join). Lengths are carried by arclength, so a seam keeps its
//! sewn length exactly when the edit keeps the boundary's sampled length; the seam's direction,
//! ease policy and interior correspondences (`notches`) are left untouched. A stretch cut out of
//! the material cuts the seams across it in two, at the matching point of the other side; the
//! other side's stretch facing the cut material is left unsewn.
use super::{BoundaryRef, SeamSpec, interpolate};

/// Shortest stretch kept, as a share of a boundary or a sewing side.
const EPS: f64 = 1e-9;

/// Where a stretch of an old boundary goes. `from` is the stretch on the old boundary and
/// `to` the boundary that now holds it with the stretch there, both in normalized arclength;
/// `None` means the material was cut away.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub from: [f64; 2],
    pub to: Option<(String, [f64; 2])>,
}

impl Piece {
    pub fn to(from: [f64; 2], edge: &str, to: [f64; 2]) -> Self {
        Self {
            from,
            to: Some((edge.to_string(), to)),
        }
    }
    pub fn removed(from: [f64; 2]) -> Self {
        Self { from, to: None }
    }
}

/// What a rewrite did to the seam list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rewritten {
    /// Each seam cut in two, with the id given to its second part.
    pub cut: Vec<(String, String)>,
    /// Ids of parts dropped because they lay on removed material; the original id always
    /// stays with a surviving part.
    pub dropped: Vec<String>,
}

impl BoundaryRef {
    /// The part of this reference between `s0` and `s1`, shares of its own length measured in
    /// its sewing direction.
    pub fn sub_range(&self, s0: f64, s1: f64) -> BoundaryRef {
        let [lo, hi] = self.range;
        let at = |s: f64| {
            if self.reversed {
                hi - s * (hi - lo)
            } else {
                lo + s * (hi - lo)
            }
        };
        let (x, y) = (at(s0), at(s1));
        BoundaryRef {
            range: [x.min(y), x.max(y)],
            ..self.clone()
        }
    }
    fn on(&self, panel: &str, edge: &str) -> bool {
        self.panel == panel && self.edge.as_deref() == Some(edge)
    }
}

/// The stretch of a sewing side (in stored order) between shares `p0` and `p1` of its length.
fn sub_chain(refs: &[BoundaryRef], lengths: &[f64], p0: f64, p1: f64) -> Vec<BoundaryRef> {
    let total: f64 = lengths.iter().sum();
    let (from, to) = (p0 * total, p1 * total);
    let mut out = vec![];
    let mut start = 0.;
    for (r, len) in refs.iter().zip(lengths) {
        let end = start + len;
        let (lo, hi) = (from.max(start), to.min(end));
        if hi - lo > EPS * total && *len > 0. {
            out.push(r.sub_range((lo - start) / len, (hi - start) / len));
        }
        start = end;
    }
    out
}

fn side_refs(spec: &SeamSpec, b: bool) -> Vec<BoundaryRef> {
    spec.side(b).cloned().collect()
}

fn set_side(spec: &mut SeamSpec, b: bool, mut refs: Vec<BoundaryRef>) -> Result<(), String> {
    if refs.is_empty() || refs.len() > 128 {
        return Err(format!(
            "Seam {} would need 1..128 segments per side",
            spec.id
        ));
    }
    let first = refs.remove(0);
    if b {
        spec.b = first;
        spec.b_tail = refs;
    } else {
        spec.a = first;
        spec.a_tail = refs;
    }
    Ok(())
}

/// Cut `spec` at share `s` of side A into two seams, the second named `id`. Side B is cut at
/// the point the correspondence maps there; interior correspondences go to their part.
pub fn cut_seam(
    spec: &SeamSpec,
    s: f64,
    lengths: [&[f64]; 2],
    id: String,
) -> Result<(SeamSpec, SeamSpec), String> {
    let mut knots = vec![[0., 0.]];
    knots.extend(spec.notches.iter().copied());
    knots.push([1., 1.]);
    let t = interpolate(&knots, s, 0);
    if !(EPS..=1. - EPS).contains(&s) || !(EPS..=1. - EPS).contains(&t) {
        return Err(format!("Seam {} cannot be cut at its end", spec.id));
    }
    let (a, b) = (side_refs(spec, false), side_refs(spec, true));
    // Side B is stored against the seam's direction when reversed.
    let (b_first, b_second) = if spec.reverse_b {
        (
            sub_chain(&b, lengths[1], 1. - t, 1.),
            sub_chain(&b, lengths[1], 0., 1. - t),
        )
    } else {
        (
            sub_chain(&b, lengths[1], 0., t),
            sub_chain(&b, lengths[1], t, 1.),
        )
    };
    let mut first = spec.clone();
    let mut second = spec.clone();
    second.id = id;
    set_side(&mut first, false, sub_chain(&a, lengths[0], 0., s))?;
    set_side(&mut second, false, sub_chain(&a, lengths[0], s, 1.))?;
    set_side(&mut first, true, b_first)?;
    set_side(&mut second, true, b_second)?;
    first.notches = spec
        .notches
        .iter()
        .filter(|k| k[0] < s - EPS && k[1] < t - EPS)
        .map(|k| [k[0] / s, k[1] / t])
        .collect();
    second.notches = spec
        .notches
        .iter()
        .filter(|k| k[0] > s + EPS && k[1] > t + EPS)
        .map(|k| [(k[0] - s) / (1. - s), (k[1] - t) / (1. - t)])
        .collect();
    Ok((first, second))
}

/// Lengths of the references of both sides of a seam, metres.
fn side_lengths(
    spec: &SeamSpec,
    length: &dyn Fn(&BoundaryRef) -> Result<f64, String>,
) -> Result<[Vec<f64>; 2], String> {
    let side = |b: bool| spec.side(b).map(length).collect::<Result<Vec<_>, _>>();
    Ok([side(false)?, side(true)?])
}

/// Cut every seam whose reference runs across share `t` of boundary `edge` of `panel`, there.
/// New parts take ids from `fresh`, given the ids in use.
pub fn cut_seams_at(
    seams: &mut Vec<SeamSpec>,
    panel: &str,
    edge: &str,
    t: f64,
    length: &dyn Fn(&BoundaryRef) -> Result<f64, String>,
    fresh: &dyn Fn(&SeamSpec, &[SeamSpec]) -> String,
) -> Result<Vec<(String, String)>, String> {
    let mut cut = vec![];
    for _ in 0..256 {
        let mut found = None;
        'find: for (k, spec) in seams.iter().enumerate() {
            for b in [false, true] {
                for (i, r) in spec.side(b).enumerate() {
                    let [lo, hi] = r.range;
                    if r.on(panel, edge) && t > lo + EPS && t < hi - EPS {
                        found = Some((k, b, i));
                        break 'find;
                    }
                }
            }
        }
        let Some((k, b, i)) = found else {
            return Ok(cut);
        };
        let spec = seams[k].clone();
        let lengths = side_lengths(&spec, length)?;
        let side = &lengths[usize::from(b)];
        let r = spec.side(b).nth(i).expect("found above");
        let [lo, hi] = r.range;
        let local = if r.reversed {
            (hi - t) / (hi - lo)
        } else {
            (t - lo) / (hi - lo)
        };
        let total: f64 = side.iter().sum();
        let along = (side[..i].iter().sum::<f64>() + local * side[i]) / total;
        let s = if b {
            let mut knots = vec![[0., 0.]];
            knots.extend(spec.notches.iter().copied());
            knots.push([1., 1.]);
            let t_b = if spec.reverse_b { 1. - along } else { along };
            interpolate(&knots, t_b, 1)
        } else {
            along
        };
        let id = fresh(&spec, seams);
        let (first, second) = cut_seam(&spec, s, [&lengths[0], &lengths[1]], id.clone())?;
        seams[k] = first;
        seams.push(second);
        cut.push((spec.id.clone(), id));
    }
    Err("The edit cuts too many seams".into())
}

/// Join consecutive references that continue each other on one boundary.
fn fuse(refs: Vec<BoundaryRef>) -> Vec<BoundaryRef> {
    let mut out: Vec<BoundaryRef> = vec![];
    for r in refs {
        if let Some(last) = out.last_mut()
            && last.panel == r.panel
            && last.edge.is_some()
            && last.edge == r.edge
            && last.reversed == r.reversed
        {
            if !r.reversed && (last.range[1] - r.range[0]).abs() < EPS {
                last.range[1] = r.range[1];
                continue;
            }
            if r.reversed && (last.range[0] - r.range[1]).abs() < EPS {
                last.range[0] = r.range[0];
                continue;
            }
        }
        out.push(r);
    }
    out
}

/// One reference carried through `pieces`: the parts it becomes, in its sewing direction.
fn carry(r: &BoundaryRef, pieces: &[Piece]) -> Result<Vec<BoundaryRef>, String> {
    let [lo, hi] = r.range;
    let mut parts = vec![];
    for piece in pieces {
        let [f0, f1] = piece.from;
        let (x0, x1) = (lo.max(f0), hi.min(f1));
        if x1 - x0 <= EPS {
            continue;
        }
        let Some((edge, [t0, t1])) = &piece.to else {
            return Err("A seam runs over material that the edit cuts away".into());
        };
        let map = |x: f64| (t0 + (x - f0) / (f1 - f0) * (t1 - t0)).clamp(0., 1.);
        parts.push(BoundaryRef {
            edge: Some(edge.clone()),
            range: [map(x0), map(x1)],
            ..r.clone()
        });
    }
    if parts.is_empty() {
        return Err("A seam reference falls outside its boundary".into());
    }
    if r.reversed {
        parts.reverse();
    }
    Ok(parts)
}

/// Carry every reference to boundary `edge` of `panel` through `pieces`, which cover the old
/// boundary from 0 to 1 in order. Seams across a removed piece are cut at its ends first (with
/// lengths measured on the old geometry); a seam left wholly on removed material is refused.
pub fn remap_boundary(
    seams: &mut Vec<SeamSpec>,
    panel: &str,
    edge: &str,
    pieces: &[Piece],
    length: &dyn Fn(&BoundaryRef) -> Result<f64, String>,
    fresh: &dyn Fn(&SeamSpec, &[SeamSpec]) -> String,
) -> Result<Rewritten, String> {
    let covered = pieces.first().is_some_and(|p| p.from[0] == 0.)
        && pieces.last().is_some_and(|p| p.from[1] == 1.)
        && pieces.windows(2).all(|w| w[0].from[1] == w[1].from[0])
        && pieces.iter().all(|p| p.from[1] > p.from[0]);
    if !covered {
        return Err("Boundary pieces must cover it in order".into());
    }
    let mut out = Rewritten::default();
    for piece in pieces.iter().filter(|p| p.to.is_none()) {
        for t in piece.from {
            out.cut
                .extend(cut_seams_at(seams, panel, edge, t, length, fresh)?);
        }
    }
    // A part whose whole side lies on removed material goes with it; a seam that was not cut
    // there would vanish whole, which is refused.
    let removed = |r: &BoundaryRef| {
        r.on(panel, edge)
            && pieces.iter().any(|p| {
                p.to.is_none() && r.range[0] >= p.from[0] - EPS && r.range[1] <= p.from[1] + EPS
            })
    };
    let root = |id: &str| {
        let mut id = id.to_string();
        while let Some((parent, _)) = out.cut.iter().find(|(_, child)| *child == id) {
            id = parent.clone();
        }
        id
    };
    let mut k = 0;
    while k < seams.len() {
        let spec = &seams[k];
        if ![false, true].iter().any(|b| spec.side(*b).all(removed)) {
            k += 1;
            continue;
        }
        let family = root(&spec.id);
        let survivor = seams
            .iter()
            .position(|s| s.id != spec.id && root(&s.id) == family);
        let Some(survivor) = survivor else {
            return Err(format!(
                "Seam {} lies wholly on the material the edit cuts away; delete it first",
                spec.id
            ));
        };
        let gone = seams.remove(k);
        if gone.id == family {
            let survivor = if survivor > k { survivor - 1 } else { survivor };
            out.dropped.push(seams[survivor].id.clone());
            seams[survivor].id = family;
        } else {
            out.dropped.push(gone.id);
        }
    }
    for spec in seams.iter_mut() {
        if !spec.references().any(|r| r.on(panel, edge)) {
            continue;
        }
        for b in [false, true] {
            let mut refs = vec![];
            for r in spec.side(b) {
                if r.on(panel, edge) {
                    refs.extend(carry(r, pieces).map_err(|e| format!("Seam {}: {e}", spec.id))?);
                } else {
                    refs.push(r.clone());
                }
            }
            set_side(spec, b, fuse(refs))?;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::garment::seam::Side;

    fn r(edge: &str, range: [f64; 2], reversed: bool) -> BoundaryRef {
        BoundaryRef {
            reversed,
            panel: "p".into(),
            side: Side::Top,
            edge: Some(edge.into()),
            range,
        }
    }
    fn seam(a: Vec<BoundaryRef>, b: Vec<BoundaryRef>, reverse_b: bool) -> SeamSpec {
        let mut s = SeamSpec {
            id: "s".into(),
            a: a[0].clone(),
            b: b[0].clone(),
            a_tail: a[1..].to_vec(),
            b_tail: b[1..].to_vec(),
            reverse_b,
            notches: vec![],
            stiffness: 1.,
            allow_ease: false,
        };
        s.notches.clear();
        s
    }
    /// Every boundary is 1 m long.
    fn unit(r: &BoundaryRef) -> Result<f64, String> {
        Ok(r.range[1] - r.range[0])
    }
    fn fresh(_: &SeamSpec, seams: &[SeamSpec]) -> String {
        format!("s{}", seams.len() + 1)
    }

    #[test]
    fn a_split_turns_one_reference_into_a_chain_in_sewing_order() {
        let mut seams = vec![seam(
            vec![r("e", [0.2, 1.], true)],
            vec![r("f", [0., 0.8], false)],
            true,
        )];
        let pieces = [
            Piece::to([0., 0.5], "e", [0., 1.]),
            Piece::to([0.5, 1.], "e_2", [0., 1.]),
        ];
        let out = remap_boundary(&mut seams, "p", "e", &pieces, &unit, &fresh).unwrap();
        assert!(out.cut.is_empty());
        let s = &seams[0];
        // Reversed: the second half comes first along the seam.
        assert_eq!(s.a.edge.as_deref(), Some("e_2"));
        assert_eq!(s.a.range, [0., 1.]);
        assert!(s.a.reversed);
        assert_eq!(s.a_tail[0].edge.as_deref(), Some("e"));
        assert!((s.a_tail[0].range[0] - 0.4).abs() < 1e-15);
        assert_eq!(s.a_tail[0].range[1], 1.);
        assert_eq!(s.b.range, [0., 0.8]);
    }

    #[test]
    fn a_join_fuses_the_two_references_back_into_one() {
        let mut seams = vec![seam(
            vec![r("e", [0., 1.], false), r("e_2", [0., 1.], false)],
            vec![r("f", [0., 1.], false)],
            false,
        )];
        for (old, range) in [("e", [0., 0.25]), ("e_2", [0.25, 1.])] {
            let pieces = [Piece::to([0., 1.], "e", range)];
            remap_boundary(&mut seams, "p", old, &pieces, &unit, &fresh).unwrap();
        }
        assert!(seams[0].a_tail.is_empty());
        assert_eq!(seams[0].a.range, [0., 1.]);
        let mut reversed = vec![seam(
            vec![r("e_2", [0., 1.], true), r("e", [0., 1.], true)],
            vec![r("f", [0., 1.], false)],
            false,
        )];
        for (old, range) in [("e", [0., 0.25]), ("e_2", [0.25, 1.])] {
            let pieces = [Piece::to([0., 1.], "e", range)];
            remap_boundary(&mut reversed, "p", old, &pieces, &unit, &fresh).unwrap();
        }
        assert!(reversed[0].a_tail.is_empty());
        assert_eq!(reversed[0].a.range, [0., 1.]);
        assert!(reversed[0].a.reversed);
    }

    #[test]
    fn a_removed_stretch_cuts_the_seam_and_keeps_both_sides_matched() {
        let mut s = seam(
            vec![r("e", [0., 1.], false)],
            vec![r("f", [0., 1.], false)],
            true,
        );
        s.notches = vec![[0.2, 0.2], [0.8, 0.8]];
        let mut seams = vec![s];
        let pieces = [
            Piece::to([0., 0.4], "e", [0., 1.]),
            Piece::removed([0.4, 0.5]),
            Piece::to([0.5, 1.], "e_after", [0., 1.]),
        ];
        let out = remap_boundary(&mut seams, "p", "e", &pieces, &unit, &fresh).unwrap();
        // The middle part lay wholly on the removed stretch and went with it.
        assert_eq!(out.dropped.len(), 1);
        assert_eq!(seams.len(), 2);
        assert_eq!(seams[0].id, "s");
        assert_eq!(seams[0].a.range, [0., 1.]);
        assert_eq!(seams[1].a.edge.as_deref(), Some("e_after"));
        // B is reversed: the first part sews the end of its stored range.
        assert!((seams[0].b.range[0] - 0.6).abs() < 1e-15);
        assert!((seams[1].b.range[1] - 0.5).abs() < 1e-15);
        // A seam wholly inside the removed stretch is refused.
        let mut inside = vec![seam(
            vec![r("e", [0.42, 0.48], false)],
            vec![r("f", [0., 0.06], false)],
            false,
        )];
        assert!(remap_boundary(&mut inside, "p", "e", &pieces, &unit, &fresh).is_err());
        let mut s = seam(
            vec![r("e", [0., 0.4], false), r("g", [0., 0.6], false)],
            vec![r("f", [0., 1.], false)],
            true,
        );
        s.notches = vec![[0.2, 0.2], [0.8, 0.8]];
        let (first, second) = cut_seam(&s, 0.3, [&[0.4, 0.6], &[1.]], "s2".into()).unwrap();
        assert_eq!(first.a.range, [0., 0.3]);
        assert!(first.a_tail.is_empty());
        // B reversed: its first part is the end of its stored range.
        assert!((first.b.range[0] - 0.7).abs() < 1e-15);
        assert_eq!(first.notches.len(), 1);
        assert!((first.notches[0][0] - 0.2 / 0.3).abs() < 1e-15);
        assert_eq!(second.a.edge.as_deref(), Some("e"));
        assert_eq!(second.a_tail[0].edge.as_deref(), Some("g"));
        assert!((second.b.range[1] - 0.7).abs() < 1e-15);
        assert_eq!(second.notches.len(), 1);
    }
}
