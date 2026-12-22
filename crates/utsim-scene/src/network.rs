//! The model's path network in layout space (Y up), for drawing on the ground.

use utsim_model::Model;

use crate::layout;

/// One edge of the path network, in Bevy space.
#[derive(Clone, Debug, PartialEq)]
pub struct NetSeg {
    pub a: [f32; 3],
    pub b: [f32; 3],
    /// The line from `a` to `b` with the curves of the edge, both ends included (two
    /// points on a straight one).
    pub line: Vec<[f32; 3]>,
    pub two_way: bool,
    /// Vehicles allowed on the edge at once (AGV traffic control); `None` = unlimited.
    pub capacity: Option<usize>,
}

/// The model's path network (nodes and edges) ready to draw on the ground.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetworkView {
    pub nodes: Vec<[f32; 3]>,
    pub segments: Vec<NetSeg>,
}

impl NetworkView {
    /// Edges naming a missing node are skipped.
    pub fn of(model: &Model) -> Self {
        let Some(net) = &model.network else {
            return Self::default();
        };
        NetworkView {
            nodes: net
                .nodes
                .iter()
                .map(|n| layout::to_bevy(n.position))
                .collect(),
            segments: net
                .edges
                .iter()
                .filter_map(|e| {
                    let line: Vec<[f32; 3]> =
                        net.edge_line(e)?.into_iter().map(layout::to_bevy).collect();
                    Some(NetSeg {
                        a: line[0],
                        b: line[line.len() - 1],
                        line,
                        two_way: e.two_way,
                        capacity: e.capacity,
                    })
                })
                .collect(),
        }
    }
}
