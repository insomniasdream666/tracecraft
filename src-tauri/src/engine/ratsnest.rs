use serde::{Deserialize, Serialize};
use crate::engine::pads::BoardPad;
use crate::model::pcb::PcbBoard;
use crate::model::geometry::Point;
use crate::model::id::NetId;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RatsnestLine {
    pub net_id: Option<NetId>,
    pub start: Point,
    pub end: Point,
    /// Always false: only unrouted links are returned, since those are the ones drawn.
    pub connected: bool,
}

/// Distance within which a trace end, via or pad is taken to touch copper, in mm.
const TOUCH_TOLERANCE: f64 = 0.01;

/// Unrouted links for every net, from the pads placed on the board.
///
/// Copper is grouped first: pads, traces and vias are joined when they touch on a
/// shared layer. Each net's pads are then linked by a minimum spanning tree over the
/// groups they fall into, and only the links that cross a group boundary are returned.
pub fn compute_ratsnest(board: &PcbBoard, pads: &[BoardPad]) -> Vec<RatsnestLine> {
    let copper = connected_groups(board, pads);

    let mut lines = Vec::new();
    for net in &board.netlist.nets {
        let members: Vec<usize> = (0..pads.len())
            .filter(|&i| pads[i].net == Some(net.id))
            .collect();
        if members.len() < 2 {
            continue;
        }

        // Pads already joined by copper start in one component.
        let mut comp = Dsu::new(members.len());
        for a in 0..members.len() {
            for b in (a + 1)..members.len() {
                if copper[members[a]] == copper[members[b]] {
                    comp.union(a, b);
                }
            }
        }

        // Kruskal over the pad pairs: each accepted edge is one unrouted link.
        let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
        for a in 0..members.len() {
            for b in (a + 1)..members.len() {
                let d = pads[members[a]].at.distance(&pads[members[b]].at);
                pairs.push((d, a, b));
            }
        }
        pairs.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));

        for (_, a, b) in pairs {
            if comp.union(a, b) {
                lines.push(RatsnestLine {
                    net_id: Some(net.id),
                    start: pads[members[a]].at,
                    end: pads[members[b]].at,
                    connected: false,
                });
            }
        }
    }
    lines
}

/// Returns, for each pad, the id of the copper group it belongs to.
fn connected_groups(board: &PcbBoard, pads: &[BoardPad]) -> Vec<usize> {
    let trace_list: Vec<_> = board.traces.iter().collect();
    let via_list: Vec<_> = board.vias.iter().collect();
    let p = pads.len();
    let t = trace_list.len();
    let mut dsu = Dsu::new(p + t + via_list.len());
    let trace_node = |i: usize| p + i;
    let via_node = |i: usize| p + t + i;

    for (i, (_, trace)) in trace_list.iter().enumerate() {
        let Some(first) = trace.points.first() else { continue };
        let Some(last) = trace.points.last() else { continue };
        for end in [first, last] {
            // A trace end touching a pad on its layer.
            for (k, pad) in pads.iter().enumerate() {
                if pad.copper_on(trace.layer) && pad.contains(end, TOUCH_TOLERANCE) {
                    dsu.union(trace_node(i), k);
                }
            }
            // A trace end touching another trace end on the same layer.
            for (j, (_, other)) in trace_list.iter().enumerate().skip(i + 1) {
                if other.layer != trace.layer {
                    continue;
                }
                let touches = [other.points.first(), other.points.last()]
                    .into_iter()
                    .flatten()
                    .any(|q| q.distance(end) <= TOUCH_TOLERANCE);
                if touches {
                    dsu.union(trace_node(i), trace_node(j));
                }
            }
            // A trace end sitting on a via.
            for (v, (_, via)) in via_list.iter().enumerate() {
                if via.position.distance(end) <= TOUCH_TOLERANCE {
                    dsu.union(trace_node(i), via_node(v));
                }
            }
        }
    }

    // A via joins the pads its barrel passes through.
    for (v, (_, via)) in via_list.iter().enumerate() {
        for (k, pad) in pads.iter().enumerate() {
            if pad.contains(&via.position, via.drill / 2.0) {
                dsu.union(via_node(v), k);
            }
        }
    }

    (0..p).map(|k| dsu.find(k)).collect()
}

/// Disjoint-set forest with path halving.
struct Dsu {
    parent: Vec<usize>,
}

impl Dsu {
    fn new(n: usize) -> Self {
        Self { parent: (0..n).collect() }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    /// Joins the two sets. Returns false if they were already joined.
    fn union(&mut self, a: usize, b: usize) -> bool {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra == rb {
            return false;
        }
        self.parent[ra] = rb;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::pads::{Copper, TOP_CU};
    use crate::model::library::PadShape;
    use crate::model::netlist::{Net, PinRef};
    use crate::model::pcb::Trace;
    use crate::model::id::LayerId;

    fn pad(at: Point, net: NetId, pin: &str) -> BoardPad {
        BoardPad {
            footprint: 0,
            refdes: "R1".into(),
            pin: pin.into(),
            at,
            shape: PadShape::Round,
            width: 1.0,
            height: 1.0,
            angle_deg: 0.0,
            copper: vec![TOP_CU],
            drill: None,
            net: Some(net),
            outline: Copper::Circle { center: at, radius: 0.5 },
        }
    }

    fn board_with_net(net: NetId) -> PcbBoard {
        let mut board = PcbBoard::default();
        board.netlist.nets.push(Net {
            id: net,
            name: "N".into(),
            connections: vec![
                PinRef { refdes: "R1".into(), pin_number: "1".into() },
                PinRef { refdes: "R2".into(), pin_number: "1".into() },
            ],
        });
        board
    }

    fn trace(points: Vec<Point>) -> Trace {
        Trace { net_id: None, layer: LayerId(1), width: 0.2, points, attenuation_db_per_m: 0.0 }
    }

    #[test]
    fn unrouted_pads_give_one_link_between_pads() {
        let net = NetId::default();
        let board = board_with_net(net);
        let pads = vec![pad(Point::new(0.0, 0.0), net, "1"), pad(Point::new(10.0, 0.0), net, "1")];
        let lines = compute_ratsnest(&board, &pads);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].start, Point::new(0.0, 0.0));
        assert_eq!(lines[0].end, Point::new(10.0, 0.0));
    }

    #[test]
    fn a_trace_between_the_pads_removes_the_link() {
        let net = NetId::default();
        let mut board = board_with_net(net);
        board.traces.insert(trace(vec![Point::new(0.0, 0.0), Point::new(10.0, 0.0)]));
        let pads = vec![pad(Point::new(0.0, 0.0), net, "1"), pad(Point::new(10.0, 0.0), net, "1")];
        assert!(compute_ratsnest(&board, &pads).is_empty());
    }

    #[test]
    fn a_trace_that_stops_short_of_a_pad_leaves_it_unrouted() {
        let net = NetId::default();
        let mut board = board_with_net(net);
        board.traces.insert(trace(vec![Point::new(0.0, 0.0), Point::new(5.0, 0.0)]));
        let pads = vec![pad(Point::new(0.0, 0.0), net, "1"), pad(Point::new(10.0, 0.0), net, "1")];
        assert_eq!(compute_ratsnest(&board, &pads).len(), 1);
    }

    #[test]
    fn two_traces_joined_end_to_end_connect_their_pads() {
        let net = NetId::default();
        let mut board = board_with_net(net);
        board.traces.insert(trace(vec![Point::new(0.0, 0.0), Point::new(5.0, 0.0)]));
        board.traces.insert(trace(vec![Point::new(5.0, 0.0), Point::new(10.0, 0.0)]));
        let pads = vec![pad(Point::new(0.0, 0.0), net, "1"), pad(Point::new(10.0, 0.0), net, "1")];
        assert!(compute_ratsnest(&board, &pads).is_empty());
    }

    #[test]
    fn three_pads_need_two_links() {
        let net = NetId::default();
        let board = board_with_net(net);
        let pads = vec![
            pad(Point::new(0.0, 0.0), net, "1"),
            pad(Point::new(10.0, 0.0), net, "2"),
            pad(Point::new(20.0, 0.0), net, "3"),
        ];
        assert_eq!(compute_ratsnest(&board, &pads).len(), 2);
    }
}
