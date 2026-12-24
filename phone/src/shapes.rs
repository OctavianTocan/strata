//! The nine shapes of Material that projects have, as distances from the middle in every direction.
use std::{f32::consts::TAU, sync::LazyLock};

/// In how many directions a shape is measured.
pub const WAYS: usize = 240;
/// How far a shape reaches in each direction, starting at the right and going round clockwise. Its longer side is 1.
pub type Reach = [f32; WAYS];

type Point = [f32; 2];

fn turned(p: Point, by: f32) -> Point {
    let (sin, cos) = by.sin_cos();
    [p[0] * cos - p[1] * sin, p[0] * sin + p[1] * cos]
}

fn minus(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

fn long(p: Point) -> f32 {
    p[0].hypot(p[1])
}

/// Points of a star around 0, every one of them rounded by the same circle.
fn star(points: usize, inner: f32, round: f32) -> Vec<(Point, f32)> {
    (0..points * 2)
        .map(|i| (turned([if i % 2 == 0 { 1.0 } else { inner }, 0.0], TAU * i as f32 / (points * 2) as f32 - TAU / 4.0), round))
        .collect()
}

/// Some points around the middle (0.5, 0.5) that come back `times` times, `mirrored` in between.
fn repeated(points: &[(Point, f32)], times: usize, mirrored: bool) -> Vec<(Point, f32)> {
    let points: Vec<_> = points.iter().map(|(p, round)| (minus(*p, [0.5, 0.5]), *round)).collect();
    if !mirrored {
        return (0..times).flat_map(|i| points.iter().map(move |(p, round)| (turned(*p, TAU * i as f32 / times as f32), *round))).collect();
    }
    let part = TAU / (times * 2) as f32;
    let angle = |i: usize| points[i].0[1].atan2(points[i].0[0]);
    let mut all = Vec::new();
    for turn in 0..times * 2 {
        for index in 0..points.len() {
            let back = turn % 2 == 1;
            let i = if back { points.len() - 1 - index } else { index };
            if back && i == 0 {
                continue;
            }
            let at = part * turn as f32 + if back { part - angle(i) + 2.0 * angle(0) } else { angle(i) };
            all.push((turned([long(points[i].0), 0.0], at), points[i].1));
        }
    }
    all
}

/// The outline of rounded corners. Two circles that don't both fit on an edge get smaller together.
fn outline(corners: &[(Point, f32)]) -> Vec<Point> {
    let count = corners.len();
    let at = |i: usize| corners[i % count].0;
    // How much of its edges the circle of a corner needs.
    let cut: Vec<f32> = (0..count)
        .map(|i| {
            let (a, b) = (minus(at(i + count - 1), at(i)), minus(at(i + 1), at(i)));
            let cos = (a[0] * b[0] + a[1] * b[1]) / (long(a) * long(b));
            let sin = (1.0 - cos * cos).max(0.0).sqrt();
            if sin > 1e-3 { corners[i].1 * (cos + 1.0) / sin } else { 0.0 }
        })
        .collect();
    let fits = |i: usize| (long(minus(at(i + 1), at(i))) / (cut[i % count] + cut[(i + 1) % count]).max(1e-6)).min(1.0);
    let mut line = Vec::new();
    for i in 0..count {
        let share = fits(i + count - 1).min(fits(i));
        let (used, round) = (cut[i] * share, corners[i].1 * share);
        if used < 1e-4 {
            line.push(at(i));
            continue;
        }
        let way = |to: Point| {
            let way = minus(to, at(i));
            [way[0] / long(way), way[1] / long(way)]
        };
        let (a, b) = (way(at(i + count - 1)), way(at(i + 1)));
        let half = [a[0] + b[0], a[1] + b[1]];
        let far = round.hypot(used) / long(half);
        let middle = [at(i)[0] + half[0] * far, at(i)[1] + half[1] * far];
        let from = minus([at(i)[0] + a[0] * used, at(i)[1] + a[1] * used], middle);
        let to = minus([at(i)[0] + b[0] * used, at(i)[1] + b[1] * used], middle);
        let sweep = (from[0] * to[1] - from[1] * to[0]).atan2(from[0] * to[0] + from[1] * to[1]);
        for step in 0..=12 {
            let p = turned(from, sweep * step as f32 / 12.0);
            line.push([middle[0] + p[0], middle[1] + p[1]]);
        }
    }
    line
}

/// Measures an outline from the middle of the box around it.
fn measured(corners: &[(Point, f32)]) -> Reach {
    let line = outline(corners);
    let end = |side: usize, pick: fn(f32, f32) -> f32| line.iter().map(|p| p[side]).reduce(pick).unwrap();
    let (left, right, top, bottom) = (end(0, f32::min), end(0, f32::max), end(1, f32::min), end(1, f32::max));
    let middle = [(left + right) / 2.0, (top + bottom) / 2.0];
    let side = (right - left).max(bottom - top);
    std::array::from_fn(|i| {
        let (y, x) = (TAU * i as f32 / WAYS as f32).sin_cos();
        let mut reach = 0.0f32;
        for (j, p) in line.iter().enumerate() {
            let (a, b) = (minus(*p, middle), minus(line[(j + 1) % line.len()], middle));
            let edge = minus(b, a);
            let cross = x * edge[1] - y * edge[0];
            if cross.abs() > 1e-9 {
                let (far, along) = ((a[0] * edge[1] - a[1] * edge[0]) / cross, (a[0] * y - a[1] * x) / cross);
                if far > 0.0 && (-1e-4..=1.0001).contains(&along) {
                    reach = reach.max(far);
                }
            }
        }
        reach / side
    })
}

/// The shapes in the order in which projects get them.
pub static SHAPES: LazyLock<[Reach; 9]> = LazyLock::new(|| {
    [
        measured(&star(9, 0.8, 0.5)),
        measured(&repeated(&[([0.5, 0.036], 0.0), ([0.758, -0.101], 0.209)], 8, false)),
        measured(&repeated(&[([0.723, 0.884], 0.394), ([0.5, 1.099], 0.398)], 6, false)),
        measured(&star(8, 0.8, 0.15)),
        measured(&star(12, 0.8, 0.5)),
        measured(&repeated(&[([0.5, 0.074], 0.0), ([0.725, -0.099], 0.476)], 4, true)),
        measured(&star(7, 0.75, 0.5)),
        measured(&repeated(&[([0.193, 0.277], 0.053), ([0.176, 0.055], 0.053)], 10, false)),
        measured(&repeated(&[([0.37, 0.187], 0.0), ([0.416, 0.049], 0.381), ([0.479, 0.001], 0.095)], 8, true)),
    ]
});
/// What has no project is round.
pub static ROUND: Reach = [0.5; WAYS];

/// The shape of the project with this `number`, or a circle.
pub fn shape(number: Option<i32>) -> &'static Reach {
    number.map_or(&ROUND, |number| &SHAPES[number.rem_euclid(9) as usize])
}

/// The outline of what is `along` the way from one shape to another, `size` wide in a square of `room`, turned by `by`.
pub fn drawn(from: &Reach, to: &Reach, along: f32, size: f32, room: f32, by: f32) -> Vec<Point> {
    (0..WAYS)
        .map(|i| {
            let p = turned([(from[i] + (to[i] - from[i]) * along) * size, 0.0], TAU * i as f32 / WAYS as f32 + by);
            [room / 2.0 + p[0], room / 2.0 + p[1]]
        })
        .collect()
}
