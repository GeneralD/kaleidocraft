//! Turns the outlines of faces into maps of where each touch-up and make-up goes.

use super::plane::Plane;
use crate::vision::{Face, Point};

/// Where things go, top row first, all `w` x `h`.
pub struct FaceMaps {
    /// R skin, G lips, B cheeks, A brows.
    pub face: Vec<u8>,
    /// R eyeshadow, G eyeliner, B inside the eye, A under the eye.
    pub eyes: Vec<u8>,
    /// One byte per pixel.
    pub lashes: Vec<u8>,
}

fn centre(points: &[Point]) -> Point {
    let n = points.len().max(1) as f32;
    let sum = points.iter().fold([0.0, 0.0], |a, p| [a[0] + p[0], a[1] + p[1]]);
    [sum[0] / n, sum[1] / n]
}

fn add(a: Point, b: Point, k: f32) -> Point {
    [a[0] + b[0] * k, a[1] + b[1] * k]
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

fn length(a: Point) -> f32 {
    dot(a, a).sqrt()
}

fn unit(a: Point) -> Point {
    let l = length(a).max(1e-6);
    [a[0] / l, a[1] / l]
}

fn grown(points: &[Point], factor: f32) -> Vec<Point> {
    let c = centre(points);
    points.iter().map(|p| add(c, sub(*p, c), factor)).collect()
}

/// A curve through all the points (Catmull-Rom), `steps` pieces between neighbours.
fn smooth_curve(points: &[Point], steps: usize) -> Vec<Point> {
    let n = points.len();
    if n < 3 {
        return points.to_vec();
    }
    let get = |i: isize| points[i.clamp(0, n as isize - 1) as usize];
    let between = |i: isize, t: f32| -> Point {
        let (a, b, c, d) = (get(i - 1), get(i), get(i + 1), get(i + 2));
        std::array::from_fn(|k| {
            0.5 * (2.0 * b[k] + (c[k] - a[k]) * t + (2.0 * a[k] - 5.0 * b[k] + 4.0 * c[k] - d[k]) * t * t + (3.0 * b[k] - 3.0 * c[k] + d[k] - a[k]) * t * t * t)
        })
    };
    (0..n - 1).flat_map(|i| (0..steps).map(move |s| (i, s))).map(|(i, s)| between(i as isize, s as f32 / steps as f32)).chain([points[n - 1]]).collect()
}

/// The two lids of one eye, each running from the inner corner to the outer one.
pub struct Lids {
    pub upper: Vec<Point>,
    pub lower: Vec<Point>,
    pub width: f32,
}

/// Split an eye outline into its lids. `up` points from the chin to the eyes, `between` lies
/// between the two eyes. The order of the outline's points does not matter.
pub fn lids(eye: &[Point], up: Point, between: Point) -> Option<Lids> {
    if eye.len() < 4 {
        return None;
    }
    let c = centre(eye);
    // Along the eye, pointing away from the nose.
    let away = [-up[1], up[0]];
    let away = if dot(away, sub(c, between)) < 0.0 { [-away[0], -away[1]] } else { away };
    let along = |p: &Point| dot(sub(*p, c), away);
    let inner = eye.iter().copied().min_by(|a, b| along(a).total_cmp(&along(b)))?;
    let outer = eye.iter().copied().max_by(|a, b| along(a).total_cmp(&along(b)))?;
    let width = length(sub(outer, inner));
    if width < 1.0 {
        return None;
    }
    // How far a point is above the straight line from corner to corner.
    let above = |p: &Point| {
        let t = (along(p) - along(&inner)) / (along(&outer) - along(&inner)).max(1e-6);
        dot(sub(*p, add(inner, sub(outer, inner), t)), up)
    };
    let side = |upper: bool| {
        let mut points: Vec<Point> = eye.iter().copied().filter(|p| *p != inner && *p != outer && (above(p) > 0.0) == upper).collect();
        points.sort_by(|a, b| along(a).total_cmp(&along(b)));
        smooth_curve(&[vec![inner], points, vec![outer]].concat(), 6)
    };
    Some(Lids { upper: side(true), lower: side(false), width })
}

struct Planes {
    skin: Plane,
    lips: Plane,
    cheeks: Plane,
    brows: Plane,
    shadow: Plane,
    liner: Plane,
    inside: Plane,
    under: Plane,
    lashes: Plane,
}

/// Position along a lid, 0 at the inner corner and 1 at the outer one.
fn share(i: usize, points: &[Point]) -> f32 {
    i as f32 / (points.len().max(2) - 1) as f32
}

/// Eyeshadow between the upper lid and the brow, a little beyond the outer corner.
fn draw_shadow(plane: &mut Plane, lids: &Lids, up: Point, brow: &[Point]) {
    let ew = lids.width;
    let lid_height = dot(centre(&lids.upper), up);
    // Leave some skin below the brow.
    let room = if brow.is_empty() { ew * 0.5 } else { (dot(centre(brow), up) - lid_height - ew * 0.08).max(ew * 0.12) };
    let top = |t: f32| (ew * (0.24 + 0.2 * t) * (std::f32::consts::PI * (0.12 + 0.82 * t)).sin().powf(0.4)).min(room);
    let outward = unit(sub(lids.upper[lids.upper.len() - 1], lids.upper[0]));
    let wing = add(add(lids.upper[lids.upper.len() - 1], outward, ew * 0.2), up, ew * 0.18);
    let raised = lids.upper.iter().enumerate().rev().map(|(i, p)| add(*p, up, top(share(i, &lids.upper))));
    let outline: Vec<Point> = lids.upper.iter().copied().chain([wing]).chain(raised).collect();
    plane.fill(&outline, 1.0);
}

/// A line on the upper lid, thicker towards the outer corner, ending in a small flick.
fn draw_liner(plane: &mut Plane, lids: &Lids, up: Point) {
    let ew = lids.width;
    let thick = |t: f32| ew * (0.012 + 0.04 * t);
    // The outline runs along the edge of the lid; the line sits just above it, off the eyeball.
    let line: Vec<Point> = lids.upper.iter().map(|p| add(*p, up, ew * 0.045)).collect();
    for (i, pair) in line.windows(2).enumerate() {
        plane.stroke(pair[0], pair[1], thick(share(i, &line)), thick(share(i + 1, &line)));
    }
    let end = line[line.len() - 1];
    let flick = unit(add(unit(sub(end, line[0])), up, 0.55));
    plane.stroke(end, add(end, flick, ew * 0.2), thick(1.0), 0.0);
}

/// Short curved hairs fanning out from the upper lid.
fn draw_lashes(plane: &mut Plane, lids: &Lids, up: Point) {
    let ew = lids.width;
    let outward = unit(sub(lids.upper[lids.upper.len() - 1], lids.upper[0]));
    let last = lids.upper.len() - 1;
    const HAIRS: usize = 13;
    for n in 0..HAIRS {
        let t = 0.12 + 0.88 * n as f32 / (HAIRS - 1) as f32;
        let root = add(lids.upper[((t * last as f32).round() as usize).min(last)], up, ew * 0.05);
        let lean = unit(add(up, outward, (t - 0.45) * 1.3));
        let reach = ew * (0.09 + 0.11 * t);
        let middle = add(root, lean, reach * 0.6);
        let tip = add(add(middle, lean, reach * 0.4), up, reach * 0.22);
        plane.stroke(root, middle, ew * 0.022, ew * 0.012);
        plane.stroke(middle, tip, ew * 0.012, 0.0);
    }
}

/// The half-moon below the lower lid where dark circles show.
fn draw_under(plane: &mut Plane, lids: &Lids, up: Point) {
    let ew = lids.width;
    let dip = |i: usize, deep: f32| {
        let t = share(i, &lids.lower);
        ew * (0.07 + deep * (std::f32::consts::PI * t).sin())
    };
    let near = lids.lower.iter().enumerate().map(|(i, p)| add(*p, up, -dip(i, 0.03)));
    let far = lids.lower.iter().enumerate().rev().map(|(i, p)| add(*p, up, -dip(i, 0.36)));
    plane.fill(&near.chain(far).collect::<Vec<_>>(), 1.0);
}

fn draw_face(planes: &mut Planes, face: &Face, w: usize, h: usize) {
    let px = |points: &[Point]| -> Vec<Point> { points.iter().map(|p| [p[0] * w as f32, p[1] * h as f32]).collect() };
    let jaw = px(&face.contour);
    let eyes = [px(&face.left_eye), px(&face.right_eye)];
    let brows = [px(&face.left_brow), px(&face.right_brow)];
    let (Some(first), Some(last)) = (jaw.first().copied(), jaw.last().copied()) else { return };
    if eyes.iter().any(Vec::is_empty) {
        return;
    }
    let (le, re) = (centre(&eyes[0]), centre(&eyes[1]));
    let between = [(le[0] + re[0]) / 2.0, (le[1] + re[1]) / 2.0];
    // The chin is the jaw point farthest from the eyes; "up" points away from it.
    let gap = |p: &Point| length(sub(*p, between));
    let chin = jaw.iter().copied().max_by(|a, b| gap(a).total_cmp(&gap(b))).unwrap_or(between);
    let size = gap(&chin);
    if size < 1.0 {
        return;
    }
    let up = unit(sub(between, chin));

    // Vision only traces the jaw, so close the outline over a forehead of our own.
    let top = add(between, up, size * 0.72);
    let towards = |p: Point| add(top, sub(p, between), 0.5);
    let outline: Vec<Point> = jaw.iter().copied().chain([add(last, up, size * 0.5), towards(last), top, towards(first), add(first, up, size * 0.5)]).collect();
    planes.skin.fill(&outline, 1.0);
    for eye in &eyes {
        planes.skin.fill(&grown(eye, 1.35), 0.0);
    }
    for brow in &brows {
        planes.skin.fill(&grown(brow, 1.1), 0.0);
        planes.brows.fill(&grown(brow, 1.08), 1.0);
    }
    let outer = px(&face.outer_lips);
    planes.skin.fill(&outer, 0.0);
    planes.lips.fill(&grown(&outer, 0.97), 1.0);
    planes.lips.fill(&px(&face.inner_lips), 0.0);
    for eye in [le, re] {
        let outwards = sub(eye, between);
        planes.cheeks.spot(add(add(eye, up, -size * 0.36), outwards, 0.3), size * 0.3, 1.0);
    }

    for (eye, brow) in eyes.iter().zip(&brows) {
        let Some(lids) = lids(eye, up, between) else { continue };
        let opening: Vec<Point> = lids.upper.iter().copied().chain(lids.lower.iter().rev().copied()).collect();
        draw_shadow(&mut planes.shadow, &lids, up, brow);
        planes.inside.fill(&opening, 1.0);
        draw_liner(&mut planes.liner, &lids, up);
        draw_lashes(&mut planes.lashes, &lids, up);
        draw_under(&mut planes.under, &lids, up);
    }
}

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0) as u8
}

fn packed(planes: [&Plane; 4]) -> Vec<u8> {
    let [r, g, b, a] = planes.map(Plane::values);
    r.iter().zip(g).zip(b).zip(a).flat_map(|(((r, g), b), a)| [byte(*r), byte(*g), byte(*b), byte(*a)]).collect()
}

pub fn face_maps(faces: &[Face], w: usize, h: usize) -> FaceMaps {
    let new = || Plane::new(w, h);
    let mut p = Planes { skin: new(), lips: new(), cheeks: new(), brows: new(), shadow: new(), liner: new(), inside: new(), under: new(), lashes: new() };
    for face in faces {
        draw_face(&mut p, face, w, h);
    }
    let soft = (w / 160).max(1);
    p.skin.feather(soft);
    p.skin.feather(soft);
    p.lips.feather(1);
    p.cheeks.feather(soft);
    p.brows.feather((soft / 2).max(1));
    p.shadow.feather(soft);
    p.shadow.feather(soft / 2 + 1);
    // Nothing on the eyeball itself.
    let shadow_off: Vec<f32> = p.inside.values().to_vec();
    p.inside.feather(1);
    p.under.feather(soft);
    p.under.feather(soft);
    let eyes = packed([&p.shadow, &p.liner, &p.inside, &p.under]);
    let eyes = eyes.chunks_exact(4).zip(shadow_off).flat_map(|(px, open)| [if open > 0.5 { 0 } else { px[0] }, px[1], px[2], px[3]]).collect();
    FaceMaps { face: packed([&p.skin, &p.lips, &p.cheeks, &p.brows]), eyes, lashes: p.lashes.values().iter().map(|v| byte(*v)).collect() }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A round face looking straight ahead, in 0..1 coordinates of a square picture.
    pub fn face() -> Face {
        let ring = |x: f32, y: f32, rx: f32, ry: f32| -> Vec<Point> {
            (0..8).map(|i| (i as f32) * std::f32::consts::TAU / 8.0).map(|a| [x + rx * a.cos(), y + ry * a.sin()]).collect()
        };
        let brow = |x: f32| vec![[x - 0.04, 0.34], [x, 0.33], [x + 0.04, 0.34], [x + 0.04, 0.355], [x, 0.345], [x - 0.04, 0.355]];
        Face {
            contour: (0..=12).map(|i| i as f32 * std::f32::consts::PI / 12.0).map(|a| [0.5 - 0.2 * a.cos(), 0.45 + 0.35 * a.sin()]).collect(),
            left_eye: ring(0.42, 0.42, 0.035, 0.015),
            right_eye: ring(0.58, 0.42, 0.035, 0.015),
            left_brow: brow(0.42),
            right_brow: brow(0.58),
            outer_lips: ring(0.5, 0.65, 0.08, 0.035),
            inner_lips: ring(0.5, 0.65, 0.05, 0.008),
        }
    }

    const SIZE: usize = 400;

    fn at(map: &[u8], channels: usize, x: f32, y: f32) -> &[u8] {
        &map[((y * SIZE as f32) as usize * SIZE + (x * SIZE as f32) as usize) * channels..][..channels]
    }

    #[test]
    fn skin_lips_cheeks_and_brows_are_told_apart() {
        let m = face_maps(&[face()], SIZE, SIZE);
        assert!(at(&m.face, 4, 0.5, 0.55)[0] > 230, "nose is skin");
        assert!(at(&m.face, 4, 0.5, 0.25)[0] > 200, "forehead is skin");
        assert!(at(&m.face, 4, 0.42, 0.42)[0] < 60, "eyes are left alone");
        assert!(at(&m.face, 4, 0.5, 0.625)[1] > 150, "upper lip");
        assert!(at(&m.face, 4, 0.4, 0.55)[2] > 150, "cheek");
        assert!(at(&m.face, 4, 0.42, 0.34)[3] > 150, "brow");
        assert_eq!(at(&m.face, 4, 0.05, 0.05), [0, 0, 0, 0]);
    }

    #[test]
    fn eye_make_up_sits_around_the_eye() {
        let m = face_maps(&[face()], SIZE, SIZE);
        let eyelid = at(&m.eyes, 4, 0.42, 0.39);
        assert!(eyelid[0] > 120, "shadow above the eye: {eyelid:?}");
        let eyeball = at(&m.eyes, 4, 0.42, 0.42);
        assert_eq!(eyeball[0], 0, "no shadow on the eyeball");
        assert!(eyeball[2] > 200, "inside the eye: {eyeball:?}");
        assert!(at(&m.eyes, 4, 0.42, 0.4025)[1] > 100, "liner on the upper lid");
        assert_eq!(at(&m.eyes, 4, 0.42, 0.415)[1], 0, "liner stays off the eyeball");
        assert!(at(&m.eyes, 4, 0.42, 0.447)[3] > 100, "under the eye");
        assert_eq!(at(&m.eyes, 4, 0.42, 0.447)[1], 0, "no liner below");
        let hairs = m.lashes.iter().enumerate().filter(|(_, v)| **v > 100).map(|(i, _)| i / SIZE).collect::<Vec<_>>();
        assert!(!hairs.is_empty() && hairs.iter().all(|y| *y < (0.425 * SIZE as f32) as usize), "lashes only go up");
    }

    #[test]
    fn lids_do_not_depend_on_the_order_of_points() -> Result<(), String> {
        // In pixels, as the maps use them.
        let px = |points: &[Point]| -> Vec<Point> { points.iter().map(|p| [p[0] * SIZE as f32, p[1] * SIZE as f32]).collect() };
        let ring = px(&face().left_eye);
        let mut turned = ring.clone();
        turned.rotate_left(3);
        turned.reverse();
        let split = |eye: &[Point]| lids(eye, [0.0, -1.0], [200.0, 168.0]).ok_or("no lids");
        let (a, b) = (split(&ring)?, split(&turned)?);
        assert_eq!(a.upper, b.upper);
        assert_eq!(a.lower, b.lower);
        // The left eye's outer corner is on the left.
        assert!(a.upper[0][0] > a.upper[a.upper.len() - 1][0]);
        Ok(())
    }
}
