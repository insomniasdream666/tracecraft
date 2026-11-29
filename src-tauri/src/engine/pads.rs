//! Board-level pad geometry: library footprint pads placed on the board in world
//! coordinates. Shared by Gerber export, DRC and ratsnest so that all three agree
//! on where copper is.

use std::collections::HashMap;

use crate::model::geometry::Point;
use crate::model::id::{ComponentId, LayerId, NetId};
use crate::model::library::{ComponentRepository, FootprintDef, PadShape};
use crate::model::pcb::PcbBoard;

pub const TOP_CU: LayerId = LayerId(1);
pub const BOT_CU: LayerId = LayerId(2);

/// The copper outline of a pad in world coordinates.
#[derive(Debug, Clone, PartialEq)]
pub enum Copper {
    Circle { center: Point, radius: f64 },
    /// Convex polygon, vertices in order.
    Polygon(Vec<Point>),
}

/// One library pad placed on the board.
#[derive(Debug, Clone)]
pub struct BoardPad {
    /// Arena index of the footprint instance this pad belongs to.
    pub footprint: usize,
    pub refdes: String,
    pub pin: String,
    /// World position of the pad centre.
    pub at: Point,
    pub shape: PadShape,
    /// Pad size before the footprint rotation is applied (mm).
    pub width: f64,
    pub height: f64,
    /// Rotation of the pad rectangle in degrees (the footprint rotation).
    pub angle_deg: f64,
    pub copper: Vec<LayerId>,
    pub drill: Option<f64>,
    /// Net from the board netlist, if the pin is connected.
    pub net: Option<NetId>,
    pub outline: Copper,
}

impl BoardPad {
    pub fn copper_on(&self, layer: LayerId) -> bool {
        self.copper.contains(&layer)
    }

    /// Whether `p` lies on the pad copper, within `tol` mm.
    pub fn contains(&self, p: &Point, tol: f64) -> bool {
        match &self.outline {
            Copper::Circle { center, radius } => center.distance(p) <= radius + tol,
            Copper::Polygon(poly) => point_polygon_distance(p, poly) <= tol,
        }
    }

    /// Shortest copper-to-copper distance between two pads, in mm.
    /// Zero when they touch or overlap.
    pub fn distance_to(&self, other: &BoardPad) -> f64 {
        match (&self.outline, &other.outline) {
            (Copper::Circle { center: a, radius: ra }, Copper::Circle { center: b, radius: rb }) => {
                (a.distance(b) - ra - rb).max(0.0)
            }
            (Copper::Circle { center, radius }, Copper::Polygon(poly))
            | (Copper::Polygon(poly), Copper::Circle { center, radius }) => {
                (point_polygon_distance(center, poly) - radius).max(0.0)
            }
            (Copper::Polygon(a), Copper::Polygon(b)) => polygon_polygon_distance(a, b),
        }
    }

    /// Shortest distance from a trace segment to the pad copper, in mm.
    /// Zero when the segment touches or overlaps the pad.
    pub fn distance_to_segment(&self, a: &Point, b: &Point) -> f64 {
        match &self.outline {
            Copper::Circle { center, radius } => {
                (segment_distance_squared(a, b, center).sqrt() - radius).max(0.0)
            }
            Copper::Polygon(poly) => segment_polygon_distance(a, b, poly),
        }
    }
}

/// The copper outline of a pad: a circle for round pads, otherwise a rotated rectangle.
/// Oval and rounded pads are approximated by their bounding rectangle.
fn pad_outline(at: Point, shape: PadShape, width: f64, height: f64, angle_deg: f64) -> Copper {
    if shape == PadShape::Round && (width - height).abs() < 1e-9 {
        return Copper::Circle { center: at, radius: width / 2.0 };
    }
    let (hw, hh) = (width / 2.0, height / 2.0);
    let rad = angle_deg.to_radians();
    let (c, s) = (rad.cos(), rad.sin());
    let corners = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)].map(|(x, y)| {
        Point::new(at.x + x * c - y * s, at.y + x * s + y * c)
    });
    Copper::Polygon(corners.to_vec())
}

/// Places every pad of every footprint that has a library definition.
/// Pads are mirrored first, then rotated, then moved to the footprint position.
pub fn board_pads(board: &PcbBoard, defs: &HashMap<ComponentId, FootprintDef>) -> Vec<BoardPad> {
    let mut pin_nets: HashMap<(&str, &str), NetId> = HashMap::new();
    for net in &board.netlist.nets {
        for conn in &net.connections {
            pin_nets.insert((conn.refdes.as_str(), conn.pin_number.as_str()), net.id);
        }
    }

    let mut out = Vec::new();
    for (fp_idx, fp) in board.footprints.iter() {
        let Some(def) = defs.get(&fp.component_id) else { continue };
        for pad in &def.pads {
            let mut local = pad.position;
            if fp.mirrored {
                local.x = -local.x;
            }
            let rel = local.rotate(&Point::new(0.0, 0.0), fp.rotation.0);
            let at = Point::new(fp.position.x + rel.x, fp.position.y + rel.y);

            // Library pads are axis-aligned, and mirroring keeps them so; the
            // footprint rotation is therefore the pad rotation in both cases.
            let angle_deg = fp.rotation.0;
            let copper = if pad.drill.is_some() {
                vec![TOP_CU, BOT_CU]
            } else {
                // A surface pad sits on its own layer; mirroring flips the side.
                let on_bottom = (pad.layer == BOT_CU) != fp.mirrored;
                vec![if on_bottom { BOT_CU } else { TOP_CU }]
            };

            out.push(BoardPad {
                footprint: fp_idx,
                refdes: fp.refdes.clone(),
                pin: pad.number.clone(),
                at,
                shape: pad.shape,
                width: pad.size.width,
                height: pad.size.height,
                angle_deg,
                copper,
                drill: pad.drill,
                net: pin_nets.get(&(fp.refdes.as_str(), pad.number.as_str())).copied(),
                outline: pad_outline(at, pad.shape, pad.size.width, pad.size.height, angle_deg),
            });
        }
    }
    out
}

/// Loads the library footprint definition of every footprint on the board.
/// Footprints whose component is missing from the library are left out.
pub async fn load_footprint_defs(
    library: &dyn ComponentRepository,
    board: &PcbBoard,
) -> Result<HashMap<ComponentId, FootprintDef>, String> {
    let mut defs = HashMap::new();
    for (_, fp) in board.footprints.iter() {
        if defs.contains_key(&fp.component_id) {
            continue;
        }
        if let Some(component) = library.get_by_id(fp.component_id).await? {
            defs.insert(fp.component_id, component.footprint);
        }
    }
    Ok(defs)
}

// ─── Geometry helpers ──────────────────────────────────────────────────────

pub fn segment_distance_squared(p1: &Point, p2: &Point, q: &Point) -> f64 {
    let dx = p2.x - p1.x;
    let dy = p2.y - p1.y;
    let len2 = dx * dx + dy * dy;
    if len2 == 0.0 {
        return p1.distance(q).powi(2);
    }
    let t = ((q.x - p1.x) * dx + (q.y - p1.y) * dy) / len2;
    let t = t.clamp(0.0, 1.0);
    let proj = Point::new(p1.x + t * dx, p1.y + t * dy);
    proj.distance(q).powi(2)
}

fn cross(o: &Point, a: &Point, b: &Point) -> f64 {
    (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x)
}

/// Whether `p` is inside or on the convex polygon `poly` (either winding).
fn point_in_convex(p: &Point, poly: &[Point]) -> bool {
    let mut pos = false;
    let mut neg = false;
    for i in 0..poly.len() {
        let c = cross(&poly[i], &poly[(i + 1) % poly.len()], p);
        if c > 1e-12 { pos = true; }
        if c < -1e-12 { neg = true; }
        if pos && neg { return false; }
    }
    true
}

fn point_polygon_distance(p: &Point, poly: &[Point]) -> f64 {
    if point_in_convex(p, poly) {
        return 0.0;
    }
    (0..poly.len())
        .map(|i| segment_distance_squared(&poly[i], &poly[(i + 1) % poly.len()], p).sqrt())
        .fold(f64::INFINITY, f64::min)
}

fn segments_intersect(a1: &Point, a2: &Point, b1: &Point, b2: &Point) -> bool {
    let d1 = cross(b1, b2, a1);
    let d2 = cross(b1, b2, a2);
    let d3 = cross(a1, a2, b1);
    let d4 = cross(a1, a2, b2);
    (d1 * d2 < 0.0) && (d3 * d4 < 0.0)
}

pub fn segments_min_distance(a1: &Point, a2: &Point, b1: &Point, b2: &Point) -> f64 {
    if segments_intersect(a1, a2, b1, b2) {
        return 0.0;
    }
    let d1 = segment_distance_squared(a1, a2, b1).sqrt();
    let d2 = segment_distance_squared(a1, a2, b2).sqrt();
    let d3 = segment_distance_squared(b1, b2, a1).sqrt();
    let d4 = segment_distance_squared(b1, b2, a2).sqrt();
    d1.min(d2).min(d3).min(d4)
}

fn segment_polygon_distance(a: &Point, b: &Point, poly: &[Point]) -> f64 {
    if point_in_convex(a, poly) || point_in_convex(b, poly) {
        return 0.0;
    }
    (0..poly.len())
        .map(|i| segments_min_distance(a, b, &poly[i], &poly[(i + 1) % poly.len()]))
        .fold(f64::INFINITY, f64::min)
}

fn polygon_polygon_distance(a: &[Point], b: &[Point]) -> f64 {
    if a.iter().any(|p| point_in_convex(p, b)) || b.iter().any(|p| point_in_convex(p, a)) {
        return 0.0;
    }
    let mut best = f64::INFINITY;
    for i in 0..a.len() {
        best = best.min(segment_polygon_distance(&a[i], &a[(i + 1) % a.len()], b));
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(w: f64, h: f64, at: Point, angle: f64) -> BoardPad {
        BoardPad {
            footprint: 0,
            refdes: "R1".into(),
            pin: "1".into(),
            at,
            shape: PadShape::Rect,
            width: w,
            height: h,
            angle_deg: angle,
            copper: vec![TOP_CU],
            drill: None,
            net: None,
            outline: pad_outline(at, PadShape::Rect, w, h, angle),
        }
    }

    #[test]
    fn rectangle_contains_points_inside_and_within_tolerance() {
        let p = pad(1.0, 0.5, Point::new(0.0, 0.0), 0.0);
        assert!(p.contains(&Point::new(0.4, 0.2), 0.0));
        assert!(!p.contains(&Point::new(0.6, 0.0), 0.0));
        assert!(p.contains(&Point::new(0.6, 0.0), 0.11));
    }

    #[test]
    fn rotated_rectangle_is_placed_by_its_angle() {
        // A 2 x 0.2 pad rotated 90 degrees runs along y.
        let p = pad(2.0, 0.2, Point::new(0.0, 0.0), 90.0);
        assert!(p.contains(&Point::new(0.0, 0.9), 0.0));
        assert!(!p.contains(&Point::new(0.9, 0.0), 0.0));
    }

    #[test]
    fn segment_distance_to_rectangle_edge() {
        let p = pad(1.0, 1.0, Point::new(0.0, 0.0), 0.0);
        let d = p.distance_to_segment(&Point::new(-1.0, 1.0), &Point::new(1.0, 1.0));
        assert!((d - 0.5).abs() < 1e-9, "got {d}");
        // A segment crossing the pad has distance zero.
        assert_eq!(p.distance_to_segment(&Point::new(-2.0, 0.0), &Point::new(2.0, 0.0)), 0.0);
    }

    #[test]
    fn pad_to_pad_distance_between_rectangles() {
        let a = pad(1.0, 1.0, Point::new(0.0, 0.0), 0.0);
        let b = pad(1.0, 1.0, Point::new(2.0, 0.0), 0.0);
        assert!((a.distance_to(&b) - 1.0).abs() < 1e-9);
        let c = pad(1.0, 1.0, Point::new(0.5, 0.0), 0.0);
        assert_eq!(a.distance_to(&c), 0.0);
    }

    #[test]
    fn circle_to_rectangle_distance_subtracts_radius() {
        let circle = BoardPad {
            outline: Copper::Circle { center: Point::new(3.0, 0.0), radius: 0.5 },
            ..pad(1.0, 1.0, Point::new(0.0, 0.0), 0.0)
        };
        let rect = pad(1.0, 1.0, Point::new(0.0, 0.0), 0.0);
        // Centre at x=3 is 2.5 from the rectangle's right edge (x=0.5); minus the radius.
        assert!((circle.distance_to(&rect) - 2.0).abs() < 1e-9);
    }

    #[test]
    fn crossing_segments_have_zero_distance() {
        let d = segments_min_distance(
            &Point::new(0.0, -1.0), &Point::new(0.0, 1.0),
            &Point::new(-1.0, 0.0), &Point::new(1.0, 0.0),
        );
        assert_eq!(d, 0.0);
    }
}
