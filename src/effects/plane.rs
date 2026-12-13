//! A one-channel drawing surface in pixel coordinates, used to mark where make-up goes. Work is
//! limited to the area drawn on, so a large map stays cheap.

use crate::vision::Point;

#[derive(Clone, Copy)]
struct Area {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

pub struct Plane {
    w: usize,
    h: usize,
    v: Vec<f32>,
    used: Option<Area>,
}

/// Distance from `p` to the segment `a`–`b`, and how far along it the nearest spot is (0..1).
fn to_segment(p: Point, a: Point, b: Point) -> (f32, f32) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length).clamp(0.0, 1.0) } else { 0.0 };
    (((p[0] - a[0] - dx * t).powi(2) + (p[1] - a[1] - dy * t).powi(2)).sqrt(), t)
}

impl Plane {
    pub fn new(w: usize, h: usize) -> Plane {
        Plane { w, h, v: vec![0.0; w * h], used: None }
    }

    pub fn values(&self) -> &[f32] {
        &self.v
    }

    /// The pixels touched by a box, clipped to the surface.
    fn area(&self, min: Point, max: Point) -> Area {
        let clip = |v: f32, len: usize| (v.max(0.0) as usize).min(len);
        Area { x0: clip(min[0], self.w), y0: clip(min[1], self.h), x1: clip(max[0].ceil() + 1.0, self.w), y1: clip(max[1].ceil() + 1.0, self.h) }
    }

    fn mark(&mut self, a: Area) {
        self.used = Some(self.used.map_or(a, |u| Area { x0: u.x0.min(a.x0), y0: u.y0.min(a.y0), x1: u.x1.max(a.x1), y1: u.y1.max(a.y1) }));
    }

    /// Fill a closed outline (even-odd rule, one line of pixels at a time).
    pub fn fill(&mut self, outline: &[Point], value: f32) {
        if outline.len() < 3 {
            return;
        }
        let low = outline.iter().fold([f32::MAX; 2], |a, p| [a[0].min(p[0]), a[1].min(p[1])]);
        let high = outline.iter().fold([f32::MIN; 2], |a, p| [a[0].max(p[0]), a[1].max(p[1])]);
        let area = self.area(low, high);
        self.mark(area);
        for y in area.y0..area.y1 {
            let middle = y as f32 + 0.5;
            let mut crossings: Vec<f32> = outline
                .iter()
                .zip(outline.iter().cycle().skip(1))
                .filter(|(a, b)| (a[1] <= middle) != (b[1] <= middle))
                .map(|(a, b)| a[0] + (middle - a[1]) / (b[1] - a[1]) * (b[0] - a[0]))
                .collect();
            crossings.sort_by(f32::total_cmp);
            for pair in crossings.chunks_exact(2) {
                let (from, to) = (pair[0].round().max(0.0) as usize, (pair[1].round().max(0.0) as usize).min(self.w));
                if from < to {
                    self.v[y * self.w + from..y * self.w + to].fill(value);
                }
            }
        }
    }

    /// A round spot that fades out towards `radius`.
    pub fn spot(&mut self, at: Point, radius: f32, strength: f32) {
        if radius <= 0.0 {
            return;
        }
        let area = self.area([at[0] - radius, at[1] - radius], [at[0] + radius, at[1] + radius]);
        self.mark(area);
        for y in area.y0..area.y1 {
            for x in area.x0..area.x1 {
                let d = ((x as f32 + 0.5 - at[0]).powi(2) + (y as f32 + 0.5 - at[1]).powi(2)).sqrt() / radius;
                if d < 1.0 {
                    let i = y * self.w + x;
                    self.v[i] = self.v[i].max(strength * (1.0 - d * d));
                }
            }
        }
    }

    /// A smooth-edged line from `a` to `b`, `ra` thick on one end and `rb` on the other.
    pub fn stroke(&mut self, a: Point, b: Point, ra: f32, rb: f32) {
        let reach = ra.max(rb) + 1.0;
        let area = self.area([a[0].min(b[0]) - reach, a[1].min(b[1]) - reach], [a[0].max(b[0]) + reach, a[1].max(b[1]) + reach]);
        self.mark(area);
        for y in area.y0..area.y1 {
            for x in area.x0..area.x1 {
                let (distance, t) = to_segment([x as f32 + 0.5, y as f32 + 0.5], a, b);
                let cover = (ra + (rb - ra) * t + 0.5 - distance).clamp(0.0, 1.0);
                let i = y * self.w + x;
                self.v[i] = self.v[i].max(cover);
            }
        }
    }

    /// Soften every edge (a running box average, across and then down).
    pub fn feather(&mut self, radius: usize) {
        let Some(u) = self.used else { return };
        let grown = Area { x0: u.x0.saturating_sub(radius), y0: u.y0.saturating_sub(radius), x1: (u.x1 + radius).min(self.w), y1: (u.y1 + radius).min(self.h) };
        self.used = Some(grown);
        let (w, r) = (self.w, radius as isize);
        let mut line = vec![0.0; self.w.max(self.h)];
        let mut pass = |v: &mut [f32], start: usize, stride: usize, len: usize| {
            for (i, slot) in line.iter_mut().take(len).enumerate() {
                *slot = v[start + i * stride];
            }
            let at = |i: isize| line[i.clamp(0, len as isize - 1) as usize];
            let mut sum: f32 = (-r..=r).map(at).sum();
            for i in 0..len as isize {
                v[start + i as usize * stride] = sum / (2 * r + 1) as f32;
                sum += at(i + r + 1) - at(i - r);
            }
        };
        if grown.x0 >= grown.x1 || grown.y0 >= grown.y1 {
            return;
        }
        for y in grown.y0..grown.y1 {
            pass(&mut self.v, y * w + grown.x0, 1, grown.x1 - grown.x0);
        }
        for x in grown.x0..grown.x1 {
            pass(&mut self.v, grown.y0 * w + x, w, grown.y1 - grown.y0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stroke_covers_the_line_and_fades_at_its_side() {
        let mut p = Plane::new(20, 10);
        p.stroke([2.0, 5.0], [18.0, 5.0], 1.5, 1.5);
        let at = |x: usize, y: usize| p.values()[y * 20 + x];
        assert_eq!(at(10, 4), 1.0);
        assert_eq!(at(10, 1), 0.0);
        assert!(at(10, 3) < 1.0);
    }

    #[test]
    fn feathering_spreads_only_around_what_was_drawn() {
        let mut p = Plane::new(40, 40);
        p.fill(&[[10.0, 10.0], [20.0, 10.0], [20.0, 20.0], [10.0, 20.0]], 1.0);
        p.feather(3);
        assert!(p.values()[15 * 40 + 9] > 0.2);
        assert_eq!(p.values()[35 * 40 + 35], 0.0);
    }

    #[test]
    fn shapes_outside_the_surface_are_ignored() {
        let mut p = Plane::new(8, 8);
        p.fill(&[[50.0, 50.0], [60.0, 50.0], [60.0, 60.0]], 1.0);
        p.stroke([-20.0, -20.0], [-10.0, -10.0], 2.0, 2.0);
        p.feather(2);
        assert!(p.values().iter().all(|v| *v == 0.0));
    }
}
