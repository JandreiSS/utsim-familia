//! Composition of the scene: where every block, item, mobile resource and fluid node is,
//! and what it is doing, at any time `t`.
//!
//! [`Scene::build`] indexes a [`Replay`] once ([`Timeline`]), places the blocks
//! ([`layout`]), sizes them ([`geometry`]) and lays out the fluid network ([`fluids`]).
//! Those modules work in *layout space*, the Y-up frame of the Bevy viewer
//! (`layout::to_bevy`), and the viewer reads it directly through [`Scene::base_at`] and
//! [`Scene::items_at`]. The engine-independent output ([`Scene::static_scene`],
//! [`Scene::frame`]) converts every point to model coordinates (Z up) with
//! [`layout::to_model`], so both views come from the same numbers.
//!
//! # Derivation rules
//! - **Role** of a transporter ([`MobileRole`]), first match wins:
//!   1. `visual.asset` names the family: contains "empilhadeira" or "forklift" →
//!      `Forklift`; "agv" → `Agv`; "operador", "pessoa" or "person" → `Person`;
//!   2. `agv: true` → `Agv`;
//!   3. it serves a rack (an object whose `transport` is the transporter, or a
//!      dispatcher whose team includes it, is a `Rack` or is connected to one) →
//!      `Forklift`;
//!   4. it is an operator (its name, or a dispatcher whose team includes it, is the
//!      `operators.team` of a processor) → `Person`;
//!   5. otherwise `Vehicle` (also every transporter of a replay read without its model).
//! - **Position**: the end of the latest `Travel` leg, interpolated linearly in time
//!   along the path by arc length (the trace carries path and duration, not the speed
//!   profile), with every corner rounded over [`turning::TURN_HALF`] of path on each side
//!   ([`turning`]; also the corner between two legs driven without a stop); the layout
//!   position before the first leg. A forklift loading or unloading at a rack cell
//!   moves to the aisle in front of the cell, facing it ([`rack_approach`]).
//! - **Yaw**: the direction of the path piece being driven, turning at a constant rate
//!   through the rounded corners; between legs and while stopped, the heading at the
//!   end of the last leg with length; 0 before any travel.
//! - **Distance** ([`Scene::distance_at`]): the path length driven so far, from the
//!   legs alone, so wheels and walk cycles depend on `t` only.
//! - **Motion**, first match wins: `Stopped` in state `down`, `off_shift` or `stopped`;
//!   `Moving` while a leg with length is being driven; `Loading`/`Unloading` in those
//!   states; `Working` in state `utilize` (an operator at a station); `Blocked` in state
//!   `blocked`; otherwise `Idle`. Fixed blocks: `Working` while `processing` or `setup`,
//!   `Blocked`, `Stopped` as above, else `Idle`.
//! - **Speed** while `Moving`: the leg's length over its duration. When the model gives
//!   the transporter an acceleration or deceleration and the trapezoidal profile of the
//!   leg's own length lasts the leg's duration (within 0.5 %), the instantaneous speed of
//!   that profile instead. AGV pieces are slices of a whole-route profile, so they keep
//!   the mean speed of the piece.
//! - **Load and unload windows**: a `loading` state spans the load times of every item
//!   of the trip. Each pick-up (`Moved` into the carrier) closes one window and opens the
//!   next; `progress` runs 0 → 1 over the window containing `t`. Unloading is the same
//!   with the drop-offs (`Moved` out of the carrier).
//! - **Lift**: forklifts rest their forks at [`FORK_LOWERED`] empty and [`CARRY_HEIGHT`]
//!   loaded. Loading or unloading at a rack, the forks rise to the bottom of the item's
//!   cell, reach it in the middle of the window and return to the travel height. At any
//!   other block they move between the two rest heights. People hold carried items at
//!   [`HAND_HEIGHT`]; other vehicles report 0.
//! - **Hand-off**: the item of a load or unload window changes hands at
//!   [`HANDOFF_AT`] (the middle) of the window, when the forks are at the rack cell,
//!   not at the trace's `Moved` event at the end of it: from then on it is drawn where
//!   it goes (the rack cell, the belt spot or the queue stack it will have, or the
//!   carrier). Unloading at a rack, the load rides the forks up, enters the cell at the
//!   top and the forks come down empty; picking is the mirror image.
//! - **Parent**: an item resting in a block (queue, rack cell, belt, carrier) has that
//!   block as parent; an item packed in a container has the container; an item in
//!   transit between two blocks has none. Loads of a forklift ride on its forks:
//!   [`FORK_REACH`] ahead, the bottom at the lift height, at the size of a rack load.
//! - **Fill**: a tank's level over its capacity, linear between the trace samples.

use std::collections::HashMap;
use std::f32::consts::PI;

use utsim_core::State;
use utsim_model::replay::Replay;
use utsim_model::{Model, ObjectKind, VisualDef};

use crate::fluids::{self, FluidView, NodeShape};
use crate::geometry::{self, Geom};
use crate::handling::{BeltParams, Handling, RackParams};
use crate::layout;
use crate::network::NetworkView;
use crate::style::{self, Shape};
use crate::timeline::{FluidSample, ItemPos, Timeline, TransitSetting, TravelLeg};
use crate::turning::{self, Neighbour};
use crate::{
    AreaShape, EntityId, EntityKind, Frame, Header, ItemTypeStyle, LinkLine, MobileRole, Motion,
    PROTOCOL, Pose, Segment, StaticEntity, StaticScene,
};

/// Edge of the default item cube, metres.
pub const ITEM_SIZE: f32 = 0.3;
/// Fork height of an empty forklift, metres.
pub const FORK_LOWERED: f32 = 0.1;
/// Fork height of a loaded forklift while driving, metres.
pub const CARRY_HEIGHT: f32 = 0.3;
/// Hand height of a person carrying an item, metres.
pub const HAND_HEIGHT: f32 = 1.0;
/// Distance from a forklift's origin (between the front wheels) to the centre of its
/// forks, metres. The same number as the library model's
/// (`utsim_assets::dims::FORK_CENTER`).
pub const FORK_REACH: f32 = 1.555;
/// Fraction of a load or unload window at which the item changes hands: the forks are
/// at the rack cell then (see the module docs).
pub const HANDOFF_AT: f32 = 0.5;
/// Height of the arc an item follows when it moves between two fixed blocks.
const TRANSIT_HEIGHT: f32 = 1.2;
const TRANSIT_ARC: f32 = 0.7;

/// What the scene is built from, besides the replay.
#[derive(Clone, Copy, Debug)]
pub struct SceneOptions<'a> {
    /// Length of the visual transit of an item between two fixed blocks.
    pub transit: TransitSetting,
    /// The model that produced the replay, when available: conveyor and rack sizes,
    /// the path network, `visual` and the transporter parameters come from it. Objects
    /// are matched by name. Without it (a `.json` replay) belts are 5 units long at
    /// speed 1 with items of length 1, racks are guessed from the highest slot used and
    /// every transporter is a [`MobileRole::Vehicle`].
    pub model: Option<&'a Model>,
}

/// The first `records` records of `replay` (all of them when it has fewer), with the rest
/// of the replay as it is; a run without a stop time ends, for the start too, at the last
/// record of the whole, so both have the same length. See [`Scene::build_head`].
pub fn head(replay: &Replay, records: usize) -> Replay {
    let n = records.min(replay.records.len());
    let stop_time = if replay.stop_time.is_finite() {
        replay.stop_time
    } else {
        replay.records.last().map_or(0.0, |r| r.t)
    };
    Replay {
        model: replay.model.clone(),
        replication: replay.replication,
        stop_time,
        blocks: replay.blocks.clone(),
        connections: replay.connections.clone(),
        records: replay.records[..n].to_vec(),
        report: replay.report.clone(),
        fluids: replay.fluids.clone(),
        floor_color: replay.floor_color.clone(),
    }
}

/// Until when the start of a trace of `records` records answers as the whole trace: the
/// time of the first record left out (every record before it is in), `+inf` when none is.
pub fn head_end(replay: &Replay, records: usize) -> f64 {
    replay.records.get(records).map_or(f64::INFINITY, |r| r.t)
}

/// Highest slot used in each rack block, from the `Slot` events (no item lookup).
fn max_slots(replay: &Replay) -> HashMap<usize, usize> {
    let mut out: HashMap<usize, usize> = HashMap::new();
    for r in &replay.records {
        if let utsim_core::TraceEvent::Slot { block, slot, .. } = r.event {
            let m = out.entry(block).or_insert(0);
            *m = (*m).max(slot);
        }
    }
    out
}

impl Default for SceneOptions<'_> {
    fn default() -> Self {
        SceneOptions {
            transit: TransitSetting::Auto,
            model: None,
        }
    }
}

/// Blocks of a replay that are not objects of the 3D scene: token flows (drawn in the
/// flows panel) and fluid networks (their nodes are drawn instead).
pub fn hidden_kind(kind: &str) -> bool {
    kind == "Flow" || kind == "Fluid"
}

/// Speed profile of a transporter, from the model.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Profile {
    speed: f64,
    accel: f64,
    decel: f64,
}

impl Profile {
    /// Peak speed, time to reach it and time to stop from it, and total time for a
    /// trip of `length` (the same profile as the engine's).
    fn plan(&self, length: f64) -> (f64, f64, f64, f64) {
        let (a, d) = (self.accel, self.decel);
        let inv = 1.0 / a + 1.0 / d;
        let peak = if self.speed * self.speed / 2.0 * inv <= length {
            self.speed
        } else {
            (2.0 * length / inv).sqrt()
        };
        let (sa, sd) = (peak * peak / (2.0 * a), peak * peak / (2.0 * d));
        let (ta, td) = (peak / a, peak / d);
        (peak, ta, td, ta + (length - sa - sd).max(0.0) / peak + td)
    }

    /// Instantaneous speed `elapsed` into a leg of `length` lasting `duration`, when the
    /// profile explains that duration.
    fn speed_at(&self, length: f64, duration: f64, elapsed: f64) -> Option<f64> {
        if self.speed <= 0.0 || length <= 0.0 {
            return None;
        }
        let (peak, ta, td, total) = self.plan(length);
        if (total - duration).abs() > 0.005 * duration.max(1e-9) {
            return None;
        }
        Some(if elapsed < ta {
            self.accel * elapsed
        } else if elapsed > total - td {
            self.decel * (total - elapsed).max(0.0)
        } else {
            peak
        })
    }
}

/// Per replay block, what the scene knows besides its position and geometry.
#[derive(Clone, Debug, Default)]
struct BlockInfo {
    name: String,
    kind: String,
    visual: Option<VisualDef>,
    /// `Some` for transporters (the moving entities).
    role: Option<MobileRole>,
    profile: Option<Profile>,
    /// Heading held after each travel leg (latest leg with length).
    headings: Vec<Option<f32>>,
    /// Per travel leg: the pieces of the legs that continue it without a stop, before
    /// and after (their shared corners are rounded, see [`turning`]).
    corners: Vec<(Option<Neighbour>, Option<Neighbour>)>,
    /// Distance driven before each travel leg, metres.
    odometer: Vec<f64>,
}

/// Where an item is drawn at one instant, in layout space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemPlacement {
    /// Dense item index of the [`Timeline`].
    pub item: usize,
    /// Trace id of the item.
    pub id: u64,
    /// Center of the item cube (layout space, Y up).
    pub center: [f32; 3],
    /// Scale of the [`ITEM_SIZE`] cube (belt and rack items take their slot's size, a
    /// container holding items is drawn larger).
    pub scale: f32,
    /// Heading (riding a carrier: the carrier's; on a belt: the belt's).
    pub yaw: f32,
    pub parent: Option<EntityId>,
    /// `false` for items the viewer does not draw: packed in a container, or beyond the
    /// visible stack of a queue (they still exist and are in the frames).
    pub drawn: bool,
}

/// Pose of a mobile resource at one instant (position in layout space).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MobilePose {
    pub position: [f32; 3],
    pub yaw: f32,
    pub motion: Motion,
    pub lift: f32,
}

/// The composed scene of one replay. See the module docs for the rules.
#[derive(Clone, Debug)]
pub struct Scene {
    pub timeline: Timeline,
    /// Layout-space base position of each replay block (hidden blocks are parked on the
    /// first object).
    pub positions: Vec<[f32; 3]>,
    /// Footprint and orientation of each block (zero size for hidden blocks).
    pub geoms: Vec<Geom>,
    /// Layout of the model's fluid network (empty when it has none).
    pub fluid: FluidView,
    /// Path network of the model (empty without a model or a network).
    pub network: NetworkView,
    /// End of the animation, in simulation time.
    pub end: f64,
    /// Scale of the [`ITEM_SIZE`] cube of a load on forks (the largest rack load; 1
    /// without racks).
    pub fork_scale: f32,
    model: String,
    blocks: Vec<BlockInfo>,
    /// Item types of the model (empty without a model or without types).
    item_types: Vec<ItemTypeStyle>,
    /// Floor areas of the model (empty without a model or without areas).
    areas: Vec<AreaShape>,
    /// Team and request links of the model (empty without a model).
    links: Vec<LinkLine>,
}

impl Scene {
    /// Indexes `replay` and places everything (model positions, or an automatic layout
    /// when every object sits at the origin).
    pub fn build(replay: &Replay, opts: &SceneOptions) -> Scene {
        Self::build_with(replay, None, opts)
    }

    /// The scene of the start of a trace ([`head`] of `whole`), for a playback that opens
    /// before the whole trace is indexed: it answers as the scene of `whole` until
    /// [`Scene::head_until`], and its fixed parts (the rack sizes, which come from the
    /// highest slot used) are those of `whole`, so the scene of `whole` can take its place
    /// without changing what is drawn.
    pub fn build_head(head: &Replay, whole: &Replay, opts: &SceneOptions) -> Scene {
        Self::build_with(head, Some(whole), opts)
    }

    /// Until when the scene of the start of `whole` ([`Scene::build_head`] of
    /// [`head`]`(whole, records)`) answers as the scene of `whole`: the first record left
    /// out ([`head_end`]) or, earlier, the creation of an item whose visual transit the
    /// start cannot know yet ([`Timeline::settled_until`]). What happens next may already
    /// shape a frame just before it (the end of a move, of a state): a playback stays a
    /// little before.
    pub fn head_until(&self, whole: &Replay, records: usize) -> f64 {
        head_end(whole, records).min(self.timeline.settled_until())
    }

    fn build_with(replay: &Replay, whole: Option<&Replay>, opts: &SceneOptions) -> Scene {
        let mut timeline = match whole {
            Some(w) => Timeline::build_head(replay, w, opts.transit),
            None => Timeline::build(replay, opts.transit),
        };
        // Rack sizes: the highest slot used in the whole trace.
        let slots: HashMap<usize, usize> = match whole {
            Some(w) => max_slots(w),
            None => (0..replay.blocks.len())
                .filter_map(|b| timeline.max_slot(b).map(|m| (b, m)))
                .collect(),
        };
        // Hidden blocks come after the objects; they are left out of the layout and
        // parked on the first object.
        let objects = replay
            .blocks
            .iter()
            .filter(|b| !hidden_kind(&b.kind))
            .count();
        let raw: Vec<[f64; 3]> = replay
            .blocks
            .iter()
            .filter(|b| !hidden_kind(&b.kind))
            .map(|b| b.position)
            .collect();
        let object_links: Vec<(usize, usize)> = replay
            .connections
            .iter()
            .copied()
            .filter(|&(a, b)| a < objects && b < objects)
            .collect();
        let mut positions = layout::place(&raw, &object_links);
        let anchor = positions.first().copied().unwrap_or_default();
        positions.resize(replay.blocks.len(), anchor);
        let end = if replay.stop_time.is_finite() {
            replay.stop_time
        } else {
            timeline.last_event_time()
        }
        .max(timeline.last_event_time());

        let object = |name: &str| {
            opts.model
                .and_then(|m| m.objects.iter().find(|o| o.name == name))
        };
        let handlings: Vec<Option<Handling>> = replay
            .blocks
            .iter()
            .enumerate()
            .map(|(b, block)| {
                let from_model = object(&block.name).and_then(|o| Handling::of(&o.kind));
                if let Some(Handling::Conveyor(p)) = from_model {
                    timeline.set_belt_params(b, p);
                }
                from_model.or(match block.kind.as_str() {
                    "Conveyor" => Some(Handling::Conveyor(BeltParams::default())),
                    "Rack" => Some(Handling::Rack(RackParams::guess(slots.get(&b).copied()))),
                    _ => None,
                })
            })
            .collect();
        let kinds: Vec<&str> = replay.blocks.iter().map(|b| b.kind.as_str()).collect();
        let mut geoms = geometry::build(&kinds, &handlings, &positions, &replay.connections);
        for (b, (geom, kind)) in geoms.iter_mut().zip(&kinds).enumerate() {
            if hidden_kind(kind) {
                geom.half = [0.0; 3];
            }
            // Dimensions given in the model (`size`: length, width, height) are the box
            // of the block (Y up), as the navigation sees its footprint. Belts and racks
            // keep the sizes of their own fields.
            let size = object(&replay.blocks[b].name).and_then(|o| o.size);
            if let Some(d) = size.filter(|d| d.iter().all(|v| v.is_finite() && *v > 0.0))
                && !hidden_kind(kind)
                && !matches!(geom.shape, Shape::Belt | Shape::Rack)
            {
                geom.half = [d[0] as f32 / 2.0, d[2] as f32 / 2.0, d[1] as f32 / 2.0];
            }
            // A belt turned by the user (`visual.yaw`) points that way, not to its
            // connection, as the navigation sees it (`Model::nav_bodies`).
            let yaw = object(&replay.blocks[b].name)
                .and_then(|o| o.visual.as_ref())
                .and_then(|v| v.yaw)
                .filter(|y| y.is_finite());
            if geom.shape == Shape::Belt
                && let Some(y) = yaw
            {
                let r = y.to_radians() as f32;
                *geom = Geom::new(kind, geom.handling, Some([r.cos(), -r.sin()]));
            }
            // A belt drawn by nodes follows its route (model x, y, z → scene x, z, −y).
            let route = object(&replay.blocks[b].name)
                .and_then(|o| utsim_model::trajeto::valid_route(&o.kind));
            if let (Some(r), Shape::Belt) = (route, geom.shape) {
                let line = utsim_model::trajeto::sample(&r.nodes)
                    .into_iter()
                    .map(|p| [p[0] as f32, p[2] as f32, -p[1] as f32])
                    .collect();
                geom.set_route(line);
            }
        }

        let net = replay.blocks.iter().position(|b| b.kind == "Fluid");
        let fluid = match (&replay.fluids, net) {
            (Some(def), Some(net)) => {
                let drawn: Vec<[f32; 3]> = positions
                    .iter()
                    .zip(&replay.blocks)
                    .filter(|(_, b)| !hidden_kind(&b.kind))
                    .map(|(p, _)| *p)
                    .collect();
                FluidView::build(def, net, &replay.blocks, &drawn)
            }
            _ => FluidView::default(),
        };

        let blocks = replay
            .blocks
            .iter()
            .enumerate()
            .map(|(b, block)| {
                let obj = object(&block.name);
                let mobile = block.kind == "Transporter";
                let profile = obj.and_then(|o| match o.kind {
                    ObjectKind::Transporter {
                        speed,
                        acceleration,
                        deceleration,
                        ..
                    } if acceleration.is_some() || deceleration.is_some() => Some(Profile {
                        speed,
                        accel: acceleration.unwrap_or(f64::INFINITY),
                        decel: deceleration.unwrap_or(f64::INFINITY),
                    }),
                    _ => None,
                });
                let legs = timeline.legs(b);
                let mut held = None;
                let headings = legs
                    .iter()
                    .map(|leg| {
                        held = leg.final_heading().map(|h| h as f32).or(held);
                        held
                    })
                    .collect();
                let corners = (0..legs.len())
                    .map(|k| {
                        let before = k
                            .checked_sub(1)
                            .filter(|&p| continues(&legs[p], &legs[k]))
                            .and_then(|p| {
                                let (path, cum) = legs[p].path();
                                turning::last_piece(path, cum)
                            });
                        let after = legs
                            .get(k + 1)
                            .filter(|next| continues(&legs[k], next))
                            .and_then(|next| {
                                let (path, cum) = next.path();
                                turning::first_piece(path, cum)
                            });
                        (before, after)
                    })
                    .collect();
                let mut driven = 0.0;
                let odometer = legs
                    .iter()
                    .map(|leg| {
                        let start = driven;
                        driven += leg.length();
                        start
                    })
                    .collect();
                BlockInfo {
                    name: block.name.clone(),
                    kind: block.kind.clone(),
                    visual: obj.and_then(|o| o.visual.clone()),
                    role: mobile.then(|| role_of(&block.name, opts.model)),
                    profile,
                    headings,
                    corners,
                    odometer,
                }
            })
            .collect();

        // Loads on forks keep the size they have in a rack cell.
        let fork_scale = geoms
            .iter()
            .filter_map(|g| g.rack_params())
            .map(|p| p.item_size())
            .fold(None, |a: Option<f32>, s| Some(a.map_or(s, |a| a.max(s))))
            .map_or(1.0, |s| s / ITEM_SIZE);
        Scene {
            timeline,
            positions,
            geoms,
            fork_scale,
            fluid,
            network: opts.model.map(NetworkView::of).unwrap_or_default(),
            end,
            model: replay.model.clone(),
            blocks,
            item_types: opts.model.map_or(Vec::new(), |m| {
                m.item_types
                    .iter()
                    .enumerate()
                    .map(|(k, t)| ItemTypeStyle {
                        index: k as u32 + 1,
                        name: t.name.clone(),
                        color: t.color.clone(),
                        asset: t.asset.clone(),
                    })
                    .collect()
            }),
            areas: opts.model.map_or(Vec::new(), |m| {
                m.areas
                    .iter()
                    .map(|a| AreaShape {
                        name: a.name.clone(),
                        position: a.position.map(|v| v as f32),
                        size: a.size.map(|v| v as f32),
                    })
                    .collect()
            }),
            links: opts.model.map_or(Vec::new(), crate::links::team_links),
        }
    }

    /// Item types of the model (see [`StaticScene::item_types`]).
    pub fn item_types(&self) -> &[ItemTypeStyle] {
        &self.item_types
    }

    /// Whether replay block `b` is not drawn as an object (token flow or fluid network).
    pub fn is_hidden(&self, b: usize) -> bool {
        self.blocks.get(b).is_some_and(|x| hidden_kind(&x.kind))
    }

    /// Replay block index of the token flow called `name`.
    pub fn flow_block(&self, name: &str) -> Option<usize> {
        self.blocks
            .iter()
            .position(|b| b.kind == "Flow" && b.name == name)
    }

    /// Role of replay block `b` when it is a transporter.
    pub fn role(&self, b: usize) -> Option<MobileRole> {
        self.blocks.get(b).and_then(|x| x.role)
    }

    /// The model's `visual` of replay block `b`, when set.
    pub fn visual(&self, b: usize) -> Option<&VisualDef> {
        self.blocks.get(b).and_then(|x| x.visual.as_ref())
    }

    /// How fixed block `b` is turned about the vertical (radians, counter-clockwise seen
    /// from above): a belt's heading ([`Geom::yaw`], `visual.yaw` when set), else the
    /// model's `visual.yaw`; 0 for the mobiles, whose `visual.yaw` only turns the drawing.
    /// The items resting on it and the rack cells turn with it.
    pub fn turn(&self, b: usize) -> f32 {
        let Some(info) = self.blocks.get(b) else {
            return 0.0;
        };
        if info.role.is_some() {
            return 0.0;
        }
        if self.geoms[b].shape == Shape::Belt {
            return self.geoms[b].yaw;
        }
        info.visual
            .as_ref()
            .and_then(|v| v.yaw)
            .filter(|y| y.is_finite())
            .map_or(0.0, |y| (y as f32).to_radians())
    }

    /// Level and rate of fluid node `node` at `t`; before the first sample a tank is at
    /// its initial level and idle.
    pub fn fluid_sample(&self, node: usize, t: f64) -> FluidSample {
        let n = &self.fluid.nodes[node];
        let capacity = (n.capacity > 0.0).then_some(n.capacity);
        self.fluid
            .net
            .and_then(|net| self.timeline.fluid_at(net, node, t, capacity))
            .unwrap_or(FluidSample {
                level: n.initial,
                rate: 0.0,
            })
    }

    /// Layout-space base of block `b` at `t`: its layout position or, for a mobile
    /// resource, where [`Scene::mobile_at`] puts it (along its travels, with the corners
    /// rounded, in front of a rack cell while it serves one).
    pub fn base_at(&self, b: usize, t: f64) -> [f32; 3] {
        match self.mobile_at(b, t) {
            Some(m) => m.position,
            None => self.travel_base(b, t),
        }
    }

    /// Where the trace puts block `b` at `t` (layout space), with rounded corners, and
    /// its heading while it is driving a leg with length.
    fn travel_at(&self, b: usize, t: f64) -> Option<([f32; 3], Option<f32>)> {
        let legs = self.timeline.legs(b);
        let k = legs.partition_point(|l| l.t0 <= t).checked_sub(1)?;
        let leg = &legs[k];
        if !leg.is_moving(t) {
            return Some((layout::to_bevy(leg.at(t)), None));
        }
        let (before, after) = self.blocks[b].corners.get(k).copied().unwrap_or_default();
        let (path, cum) = leg.path();
        let (point, heading) = turning::sample(path, cum, leg.driven(t), before, after);
        Some((layout::to_bevy(point), heading.map(|h| h as f32)))
    }

    /// Layout position of block `b` from its travels alone (no rack approach).
    fn travel_base(&self, b: usize, t: f64) -> [f32; 3] {
        self.travel_at(b, t).map_or(self.positions[b], |(p, _)| p)
    }

    /// Distance mobile block `b` has driven or walked by `t`, metres (0 for a fixed
    /// block). Engines drive wheels and walk cycles from it, so a frame at `t` looks the
    /// same however the clock got there.
    pub fn distance_at(&self, b: usize, t: f64) -> f64 {
        let legs = self.timeline.legs(b);
        let Some(k) = legs.partition_point(|l| l.t0 <= t).checked_sub(1) else {
            return 0.0;
        };
        let start = self.blocks[b].odometer.get(k).copied().unwrap_or(0.0);
        start + legs[k].driven(t)
    }

    /// Heading of block `b` at `t` (see the module docs).
    fn yaw_at(&self, b: usize, t: f64) -> f32 {
        let legs = self.timeline.legs(b);
        let Some(k) = legs.partition_point(|l| l.t0 <= t).checked_sub(1) else {
            return self.geoms[b].yaw;
        };
        if let Some((_, Some(h))) = self.travel_at(b, t) {
            return h;
        }
        self.blocks[b]
            .headings
            .get(k)
            .copied()
            .flatten()
            .unwrap_or(self.geoms[b].yaw)
    }

    /// Pose of mobile block `b` at `t` (`None` when `b` is not a transporter).
    pub fn mobile_at(&self, b: usize, t: f64) -> Option<MobilePose> {
        let info = self.blocks.get(b)?;
        let role = info.role?;
        let tl = &self.timeline;
        let content = tl.block_content(b, t);
        let span = tl.state_span(b, t);
        let state = span.map(|s| s.0);
        let legs = tl.legs(b);
        let leg = legs
            .partition_point(|l| l.t0 <= t)
            .checked_sub(1)
            .map(|k| &legs[k])
            .filter(|l| l.is_moving(t));

        let rest = match role {
            MobileRole::Forklift if content > 0 => CARRY_HEIGHT,
            MobileRole::Forklift => FORK_LOWERED,
            MobileRole::Person if content > 0 => HAND_HEIGHT,
            _ => 0.0,
        };
        let mut lift = rest;
        let mut position = self.travel_base(b, t);
        let mut yaw = self.yaw_at(b, t);
        let motion = match (state, leg) {
            (
                Some(
                    State::Down
                    | State::OffShift
                    | State::Stopped
                    | State::WaitingRepair
                    | State::Maintenance,
                ),
                _,
            ) => Motion::Stopped,
            (_, Some(leg)) => {
                let length = leg.length();
                let mean = length / leg.duration;
                let speed = info
                    .profile
                    .and_then(|p| p.speed_at(length, leg.duration, t - leg.t0))
                    .unwrap_or(mean);
                Motion::Moving {
                    speed: speed as f32,
                }
            }
            (Some(s @ (State::Loading | State::Unloading)), _) => {
                let (_, start, end) = span.unwrap_or((s, t, t));
                let pickup = s == State::Loading;
                let (progress, handoff) = self.window(b, t, start, end, pickup);
                if role == MobileRole::Forklift {
                    let (from, to) = if pickup {
                        (rest, CARRY_HEIGHT)
                    } else {
                        let after = if content > 1 {
                            CARRY_HEIGHT
                        } else {
                            FORK_LOWERED
                        };
                        (CARRY_HEIGHT, after)
                    };
                    lift = match handoff.and_then(|h| self.cell_height(h, pickup, t)) {
                        Some(cell) => {
                            let u = ((progress.min(1.0 - progress)) / 0.4).clamp(0.0, 1.0);
                            let base = if progress < HANDOFF_AT { from } else { to };
                            base + (cell - base) * u
                        }
                        None => from + (to - from) * progress,
                    };
                    if let Some((rack, slot)) = self.rack_target(b, t)
                        && let Some((offset, _)) = self.geoms[rack].rack_item(slot)
                    {
                        (position, yaw) = rack_approach(
                            position,
                            yaw,
                            progress,
                            self.positions[rack],
                            offset[0],
                            self.turn(rack),
                        );
                    }
                }
                if pickup {
                    Motion::Loading { progress }
                } else {
                    Motion::Unloading { progress }
                }
            }
            (Some(State::Utilize), _) => Motion::Working,
            (Some(State::Blocked), _) => Motion::Blocked,
            _ => Motion::Idle,
        };
        Some(MobilePose {
            position,
            yaw,
            motion,
            lift,
        })
    }

    /// Progress through the load (`pickup`) or unload window of carrier `b` that
    /// contains `t`, inside a state span `start..end`, and the hand-off closing it.
    fn window(
        &self,
        b: usize,
        t: f64,
        start: f64,
        end: f64,
        pickup: bool,
    ) -> (f32, Option<crate::timeline::Handoff>) {
        let list = self.timeline.handoffs(b);
        let mine = || list.iter().filter(|h| h.pickup == pickup);
        let next = mine().find(|h| h.t > t && h.t <= end).copied();
        let w0 = mine()
            .filter(|h| h.t <= t)
            .map(|h| h.t)
            .fold(start, f64::max);
        let w1 = next.map_or(end, |h| h.t);
        let progress = if w1.is_finite() && w1 > w0 {
            ((t - w0) / (w1 - w0)).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        (progress, next)
    }

    /// The hand-off of mobile block `b` whose item has already changed hands visually at
    /// `t`: the block is loading or unloading, past [`HANDOFF_AT`] of the window, and the
    /// item is still where the trace has it until the hand-off.
    fn handing(&self, b: usize, t: f64) -> Option<crate::timeline::Handoff> {
        self.blocks.get(b)?.role?;
        let (state, start, end) = self.timeline.state_span(b, t)?;
        let pickup = match state {
            State::Loading => true,
            State::Unloading => false,
            _ => return None,
        };
        let (progress, handoff) = self.window(b, t, start, end, pickup);
        let h = handoff?;
        let holder = if pickup { h.other } else { b };
        (progress >= HANDOFF_AT && self.timeline.item_pos(h.item, t) == ItemPos::At(holder))
            .then_some(h)
    }

    /// Rack cell that mobile block `b` is loading from or unloading into at `t`:
    /// `(rack block, slot)` of the hand-off that closes its current window, when the
    /// other block is a rack. Engines use it to turn a forklift towards the cell.
    pub fn rack_target(&self, b: usize, t: f64) -> Option<(usize, usize)> {
        let (state, start, end) = self.timeline.state_span(b, t)?;
        let pickup = match state {
            State::Loading => true,
            State::Unloading => false,
            _ => return None,
        };
        let (_, handoff) = self.window(b, t, start, end, pickup);
        let h = handoff?;
        if self.blocks.get(h.other)?.kind != "Rack" {
            return None;
        }
        let at = if pickup { t } else { h.t };
        Some((h.other, self.timeline.rack_slot(h.other, h.item, at)?))
    }

    /// Height of the bottom of the rack cell involved in hand-off `h`, when the other
    /// block is a rack.
    fn cell_height(&self, h: crate::timeline::Handoff, pickup: bool, t: f64) -> Option<f32> {
        let rack = h.other;
        if self.blocks.get(rack)?.kind != "Rack" {
            return None;
        }
        // Picking: the item is still in its cell. Dropping: its cell is known from the
        // `Slot` event of the drop-off.
        let at = if pickup { t } else { h.t };
        let slot = self.timeline.rack_slot(rack, h.item, at)?;
        let (center, size) = self.geoms[rack].rack_item(slot)?;
        Some(self.positions[rack][1] + center[1] - size / 2.0)
    }

    /// The items resting on block `b` at `t`, oldest first: `(item, arrival number)` (see
    /// [`crate::timeline::Timeline::item_visit`]), as [`Scene::items_at`] lays them on the block.
    pub fn resting_at(&self, b: usize, t: f64) -> Vec<(usize, Option<u32>)> {
        let tl = &self.timeline;
        let mut live = Vec::new();
        tl.live_items(t, &mut live);
        let mut list: Vec<(f64, usize)> = live
            .into_iter()
            .filter_map(|i| match tl.item_pos_since(i, t) {
                (ItemPos::At(at), since) if at == b => Some((since, i)),
                _ => None,
            })
            .collect();
        list.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        list.into_iter()
            .map(|(_, i)| (i, tl.item_visit(i, t)))
            .collect()
    }

    /// The place `item` has (or gets, when it is being dropped there at `t`) among the
    /// items resting on block `b`, with `n` places ([`style::pick_slots`]).
    pub fn slot_of(&self, b: usize, item: usize, t: f64, n: usize) -> Option<usize> {
        let mut list = self.resting_at(b, t);
        if !list.iter().any(|&(i, _)| i == item) {
            list.push((item, self.timeline.item_visit(item, t)));
        }
        let seqs: Vec<Option<u32>> = list.iter().map(|&(_, s)| s).collect();
        let k = list.iter().position(|&(i, _)| i == item)?;
        style::pick_slots(&seqs, n)[k]
    }

    /// Centre of the place of `item` on fixed block `b` at `t` (layout space), as the
    /// simple shapes lay their resting items. On a belt (straight or drawn by nodes) it is
    /// where the item rides at `t`, or the entry when it is just being dropped there;
    /// `None` for racks and mobiles.
    pub fn slot_center(&self, b: usize, item: usize, t: f64) -> Option<[f32; 3]> {
        let geom = self.geoms.get(b)?;
        if self.blocks.get(b)?.role.is_some() || geom.shape == style::Shape::Rack {
            return None;
        }
        if geom.shape == style::Shape::Belt {
            let distance = self
                .timeline
                .belt_position(b, item, t)
                .unwrap_or(geom.belt_params()?.item_length);
            let (offset, _) = geom.belt_item(distance)?;
            return Some(add(self.base_at(b, t), offset));
        }
        let n = style::visible_slots_in(geom.shape, geom.half);
        let k = self.slot_of(b, item, t, n)?;
        Some(add(
            self.base_at(b, t),
            turned(
                style::slot_offset_in(geom.shape, k, geom.half),
                self.turn(b),
            ),
        ))
    }

    /// The hand-off mobile block `b` is loading or unloading at `t`: the hand-off that
    /// closes its window, whether it picks up, and the progress through the window.
    pub fn carrier_window(
        &self,
        b: usize,
        t: f64,
    ) -> Option<(crate::timeline::Handoff, bool, f32)> {
        self.blocks.get(b)?.role?;
        let (state, start, end) = self.timeline.state_span(b, t)?;
        let pickup = match state {
            State::Loading => true,
            State::Unloading => false,
            _ => return None,
        };
        let (progress, handoff) = self.window(b, t, start, end, pickup);
        Some((handoff?, pickup, progress))
    }

    /// Where every live item is at `t` (layout space), sorted by item index.
    pub fn items_at(&self, t: f64) -> Vec<ItemPlacement> {
        let tl = &self.timeline;
        let n = self.positions.len();
        let mut live = Vec::new();
        tl.live_items(t, &mut live);
        let id = |i: usize| tl.item_id(i).unwrap_or(i as u64);

        // An item changing hands in the second half of a load or unload window is
        // already where it goes: `(block, time of the hand-off)`.
        let early: HashMap<usize, (usize, f64)> = (0..n)
            .filter_map(|b| {
                let h = self.handing(b, t)?;
                Some((h.item, (if h.pickup { b } else { h.other }, h.t)))
            })
            .collect();
        // Resting items per block (ordered by arrival, with the time at which to look up
        // their belt distance or rack cell), transiting items, container fill.
        let mut resting: HashMap<usize, Vec<(f64, usize, f64)>> = HashMap::new();
        let mut placed: Vec<ItemPlacement> = Vec::new();
        let mut fill: HashMap<usize, usize> = HashMap::new();
        let mut packed: Vec<(usize, usize)> = Vec::new();
        for &i in &live {
            let (mut pos, mut since) = tl.item_pos_since(i, t);
            let mut at = t;
            if let Some(&(b, when)) = early.get(&i) {
                (pos, since, at) = (ItemPos::At(b), when, when);
            }
            match pos {
                ItemPos::At(b) if b < n => {
                    resting.entry(b).or_default().push((since, i, at));
                }
                ItemPos::Transit { from, to, progress } if from < n && to < n => {
                    let s = progress as f32;
                    let s = s * s * (3.0 - 2.0 * s);
                    let (a, b) = (self.base_at(from, t), self.base_at(to, t));
                    let arc = (PI * s).sin() * TRANSIT_ARC;
                    placed.push(ItemPlacement {
                        item: i,
                        id: id(i),
                        center: [
                            a[0] + (b[0] - a[0]) * s,
                            a[1] + TRANSIT_HEIGHT + (b[1] - a[1]) * s + arc,
                            a[2] + (b[2] - a[2]) * s,
                        ],
                        scale: 1.0,
                        yaw: 0.0,
                        parent: None,
                        drawn: true,
                    });
                }
                ItemPos::Flight {
                    from,
                    to,
                    progress,
                    flight,
                } if from < n && to < n => {
                    // Constant speed along the connection: straight between the two
                    // objects as drawn, or along the network route the kernel took.
                    let s = progress as f32;
                    let routed = tl
                        .flight_is_routed(flight)
                        .then(|| tl.flight_point(flight, progress))
                        .flatten();
                    let mut center = match routed {
                        Some(point) => layout::to_bevy(point),
                        None => {
                            let (a, b) = (self.base_at(from, t), self.base_at(to, t));
                            [
                                a[0] + (b[0] - a[0]) * s,
                                a[1] + (b[1] - a[1]) * s,
                                a[2] + (b[2] - a[2]) * s,
                            ]
                        }
                    };
                    center[1] += TRANSIT_HEIGHT;
                    placed.push(ItemPlacement {
                        item: i,
                        id: id(i),
                        center,
                        scale: 1.0,
                        yaw: 0.0,
                        parent: None,
                        drawn: true,
                    });
                }
                ItemPos::Inside(c) => {
                    *fill.entry(c).or_default() += 1;
                    packed.push((i, c));
                }
                _ => {}
            }
        }
        for (&b, list) in &mut resting {
            list.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
            let geom = &self.geoms[b];
            // Items inside a transporter ride on it (stacked on its body, or on the forks).
            let base = self.base_at(b, t);
            let parent = Some(EntityId::Block(b as u32));
            let carrier = self.mobile_at(b, t);
            // On a fixed block the items turn with it (a belt: its heading).
            let turn = self.turn(b);
            let yaw = if let Some(m) = carrier { m.yaw } else { turn };
            let hidden = |i: usize| ItemPlacement {
                item: i,
                id: id(i),
                center: [base[0], base[1] + ITEM_SIZE / 2.0, base[2]],
                scale: 1.0,
                yaw,
                parent,
                drawn: false,
            };
            let forks = carrier.filter(|_| self.blocks[b].role == Some(MobileRole::Forklift));
            match (geom.shape, forks) {
                // A forklift carries its loads on the forks, stacked from the lift height.
                (_, Some(m)) => {
                    let size = self.fork_scale * ITEM_SIZE;
                    let (s, c) = m.yaw.sin_cos();
                    for (k, &(_, i, _)) in list.iter().enumerate() {
                        placed.push(ItemPlacement {
                            center: [
                                m.position[0] + FORK_REACH * c,
                                m.position[1] + m.lift + size / 2.0 + k as f32 * size,
                                m.position[2] - FORK_REACH * s,
                            ],
                            scale: self.fork_scale,
                            drawn: true,
                            ..hidden(i)
                        });
                    }
                }
                // Belts and racks put every item where the trace says it is.
                (Shape::Belt | Shape::Rack, None) => {
                    for &(_, i, at) in list.iter() {
                        let distance = (geom.shape == Shape::Belt)
                            .then(|| tl.belt_position(b, i, at))
                            .flatten();
                        // On a drawn belt the item turns with the route.
                        let item_yaw = distance.and_then(|d| geom.belt_item_yaw(d)).unwrap_or(yaw);
                        let spot = if geom.shape == Shape::Belt {
                            distance.and_then(|d| geom.belt_item(d))
                        } else {
                            tl.rack_slot(b, i, at).and_then(|slot| geom.rack_item(slot))
                        };
                        placed.push(match spot {
                            Some((offset, size)) => ItemPlacement {
                                // A belt's offset already follows its heading.
                                center: add(
                                    base,
                                    if geom.shape == Shape::Belt {
                                        offset
                                    } else {
                                        turned(offset, turn)
                                    },
                                ),
                                scale: size / ITEM_SIZE,
                                drawn: true,
                                yaw: item_yaw,
                                ..hidden(i)
                            },
                            None => hidden(i),
                        });
                    }
                }
                (shape, None) => {
                    // Each item keeps its place while it rests (its arrival number);
                    // the stack is capped and the label shows how many are not drawn.
                    let seqs: Vec<Option<u32>> = list
                        .iter()
                        .map(|&(_, i, at)| tl.item_visit(i, at))
                        .collect();
                    let slots = style::pick_slots(&seqs, style::visible_slots_in(shape, geom.half));
                    for (&(_, i, _), slot) in list.iter().zip(slots) {
                        let Some(slot) = slot else {
                            placed.push(hidden(i));
                            continue;
                        };
                        placed.push(ItemPlacement {
                            center: add(
                                base,
                                turned(style::slot_offset_in(shape, slot, geom.half), turn),
                            ),
                            drawn: true,
                            ..hidden(i)
                        });
                    }
                }
            }
        }
        for entry in &mut placed {
            if let Some(&k) = fill.get(&entry.item) {
                // A container that holds items is drawn slightly larger.
                entry.scale = 1.0 + 0.18 * k.min(5) as f32 + 0.2;
            }
        }
        // Packed items ride inside their container, not drawn.
        let containers: HashMap<usize, ItemPlacement> =
            placed.iter().map(|p| (p.item, *p)).collect();
        for (i, c) in packed {
            if let Some(container) = containers.get(&c) {
                placed.push(ItemPlacement {
                    item: i,
                    id: id(i),
                    scale: 1.0,
                    parent: Some(EntityId::Item(container.id)),
                    drawn: false,
                    ..*container
                });
            }
        }
        placed.sort_by_key(|p| p.item);
        placed
    }

    /// The layout, in model coordinates (see the crate conventions).
    pub fn static_scene(&self) -> StaticScene {
        let mut entities = Vec::new();
        let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
        let mut grow = |p: [f32; 3]| {
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        };
        for (b, info) in self.blocks.iter().enumerate() {
            if hidden_kind(&info.kind) {
                continue;
            }
            let (pos, mut h) = (self.positions[b], self.geoms[b].half);
            // The box around the turned footprint (a belt's `half` already is).
            let turn = self.turn(b);
            if turn != 0.0 && self.geoms[b].shape != Shape::Belt {
                let (s, c) = (turn.sin().abs(), turn.cos().abs());
                h = [c * h[0] + s * h[2], h[1], s * h[0] + c * h[2]];
            }
            grow(layout::to_model([pos[0] - h[0], pos[1], pos[2] - h[2]]));
            grow(layout::to_model([
                pos[0] + h[0],
                pos[1] + 2.0 * h[1],
                pos[2] + h[2],
            ]));
            let kind = match info.role {
                Some(role) => EntityKind::Mobile {
                    name: info.name.clone(),
                    kind: info.kind.clone(),
                    role,
                },
                None => EntityKind::Block {
                    name: info.name.clone(),
                    kind: info.kind.clone(),
                },
            };
            entities.push(StaticEntity {
                id: EntityId::Block(b as u32),
                kind,
                position: layout::to_model(pos),
                yaw: self.geoms[b].yaw,
                size: [2.0 * h[0], 2.0 * h[2], 2.0 * h[1]],
                visual: info.visual.clone(),
            });
        }
        for (i, node) in self.fluid.nodes.iter().enumerate() {
            let h = fluids::node_half(node);
            let pos = node.pos;
            grow(layout::to_model([pos[0] - h[0], pos[1], pos[2] - h[2]]));
            grow(layout::to_model([
                pos[0] + h[0],
                pos[1] + 2.0 * h[1],
                pos[2] + h[2],
            ]));
            entities.push(StaticEntity {
                id: EntityId::FluidNode(i as u32),
                kind: EntityKind::FluidNode {
                    name: node.name.clone(),
                    kind: node_kind(node.shape).to_string(),
                },
                position: layout::to_model(pos),
                yaw: 0.0,
                size: [2.0 * h[0], 2.0 * h[2], 2.0 * h[1]],
                visual: None,
            });
        }
        let network: Vec<Segment> = self
            .network
            .segments
            .iter()
            .flat_map(|s| {
                s.line.windows(2).map(|w| Segment {
                    from: layout::to_model(w[0]),
                    to: layout::to_model(w[1]),
                    capacity: s.capacity,
                })
            })
            .collect();
        for s in &network {
            grow(s.from);
            grow(s.to);
        }
        if entities.is_empty() && network.is_empty() {
            (min, max) = ([0.0; 3], [0.0; 3]);
        }
        StaticScene {
            entities,
            network,
            bounds: (min, max),
            item_types: self.item_types.clone(),
            areas: self.areas.clone(),
            links: self.links.clone(),
        }
    }

    /// First line of a scene stream.
    pub fn header(&self) -> Header {
        Header {
            protocol: PROTOCOL.to_string(),
            model: self.model.clone(),
            units: "m".to_string(),
            up: "z".to_string(),
            start: 0.0,
            end: self.end,
            scene: self.static_scene(),
        }
    }

    /// Everything that moves or changes at `t`, in model coordinates: blocks (in index
    /// order), fluid nodes, then the live items (by item index).
    pub fn frame(&self, t: f64) -> Frame {
        let mut poses = Vec::new();
        for (b, info) in self.blocks.iter().enumerate() {
            if hidden_kind(&info.kind) {
                continue;
            }
            let state = self.timeline.block_state(b, t);
            let pose = match self.mobile_at(b, t) {
                Some(m) => Pose {
                    id: EntityId::Block(b as u32),
                    position: layout::to_model(m.position),
                    yaw: m.yaw,
                    motion: m.motion,
                    lift: m.lift,
                    parent: None,
                    state: state.map(|s| s.name().to_string()),
                    fill: None,
                    item_type: None,
                    task_target: self
                        .timeline
                        .travel_target(b, t)
                        .map(|p| p.map(|v| v as f32)),
                },
                None => Pose {
                    id: EntityId::Block(b as u32),
                    position: layout::to_model(self.base_at(b, t)),
                    yaw: self.geoms[b].yaw,
                    motion: block_motion(state),
                    lift: 0.0,
                    parent: None,
                    state: state.map(|s| s.name().to_string()),
                    fill: None,
                    item_type: None,
                    task_target: None,
                },
            };
            poses.push(pose);
        }
        for (i, node) in self.fluid.nodes.iter().enumerate() {
            let sample = self.fluid_sample(i, t);
            let tank = node.shape == NodeShape::Tank;
            let active = sample.rate.abs() > 1e-9;
            poses.push(Pose {
                id: EntityId::FluidNode(i as u32),
                position: layout::to_model(node.pos),
                yaw: 0.0,
                motion: if active {
                    Motion::Working
                } else {
                    Motion::Idle
                },
                lift: 0.0,
                parent: None,
                state: None,
                fill: tank.then(|| fluids::fill_fraction(sample.level, node.capacity)),
                item_type: None,
                task_target: None,
            });
        }
        for p in self.items_at(t) {
            let mut position = layout::to_model(p.center);
            position[2] -= p.scale * ITEM_SIZE / 2.0;
            poses.push(Pose {
                id: EntityId::Item(p.id),
                position,
                yaw: p.yaw,
                motion: Motion::Idle,
                lift: 0.0,
                parent: p.parent,
                state: None,
                fill: None,
                item_type: self.timeline.item_type(p.item),
                task_target: None,
            });
        }
        Frame { time: t, poses }
    }
}

/// Whether leg `next` goes on from where and when leg `prev` ends, without a stop: their
/// shared corner is rounded across both.
fn continues(prev: &TravelLeg, next: &TravelLeg) -> bool {
    let (a, _) = prev.path();
    let (b, _) = next.path();
    let (Some(end), Some(start)) = (a.last(), b.first()) else {
        return false;
    };
    prev.duration > 0.0
        && next.duration > 0.0
        && prev.length() > 0.0
        && next.length() > 0.0
        && (next.t0 - prev.end()).abs() <= 1e-9 * prev.end().abs().max(1.0)
        && (0..3).all(|k| (end[k] - start[k]).abs() <= 1e-6)
}

/// Where a forklift stands while it loads or unloads at a rack cell: in the aisle in
/// front of the cell (the rack's `+Z` side in layout space, the model's `-y`), facing
/// the rack, so the fork centre ([`FORK_REACH`] ahead) is under the cell. The trace
/// puts the vehicle at the rack's network node instead; the pose moves there over the
/// first and last 15 % of the window (`progress`) and turns the short way round.
/// `position` and `rack_base` are layout space, `cell_x` is the cell centre along the
/// rack; returns the layout position and the heading.
pub fn rack_approach(
    position: [f32; 3],
    yaw: f32,
    progress: f32,
    rack_base: [f32; 3],
    cell_x: f32,
    rack_yaw: f32,
) -> ([f32; 3], f32) {
    // In front of the cell (the rack's local +Z side), turned with the rack.
    let front = turned([cell_x, 0.0, FORK_REACH], rack_yaw);
    let target = [
        rack_base[0] + front[0],
        position[1],
        rack_base[2] + front[2],
    ];
    // Facing the rack's local -Z is a heading of +pi/2 plus the rack's turn.
    let facing = PI / 2.0 + rack_yaw;
    let u = (progress.min(1.0 - progress) / 0.15).clamp(0.0, 1.0);
    let u = u * u * (3.0 - 2.0 * u);
    let mut turn = (facing - yaw).rem_euclid(2.0 * PI);
    if turn > PI {
        turn -= 2.0 * PI;
    }
    (
        [
            position[0] + (target[0] - position[0]) * u,
            position[1],
            position[2] + (target[2] - position[2]) * u,
        ],
        yaw + turn * u,
    )
}

/// Pose of a carrier that picks an item up from (or drops it at) its own place on a
/// block, `target` (the item's centre, layout space), not at the block's access point
/// where the trace leaves it: over the first and last 15 % of the window (`progress`) it
/// goes from `position` to `reach` short of the item, facing it (the forks or the hands
/// under it), and back.
pub fn slot_approach(
    position: [f32; 3],
    yaw: f32,
    progress: f32,
    target: [f32; 3],
    reach: f32,
) -> ([f32; 3], f32) {
    let d = [target[0] - position[0], target[2] - position[2]];
    let len = (d[0] * d[0] + d[1] * d[1]).sqrt();
    if len <= reach + 1e-3 {
        return (position, yaw);
    }
    let u_dir = [d[0] / len, d[1] / len];
    let stand = [
        target[0] - u_dir[0] * reach,
        position[1],
        target[2] - u_dir[1] * reach,
    ];
    // Heading `yaw` points along (cos, -sin) in (x, z).
    let facing = (-u_dir[1]).atan2(u_dir[0]);
    let u = (progress.min(1.0 - progress) / 0.15).clamp(0.0, 1.0);
    let u = u * u * (3.0 - 2.0 * u);
    let mut turn = (facing - yaw).rem_euclid(2.0 * PI);
    if turn > PI {
        turn -= 2.0 * PI;
    }
    (
        [
            position[0] + (stand[0] - position[0]) * u,
            position[1],
            position[2] + (stand[2] - position[2]) * u,
        ],
        yaw + turn * u,
    )
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// A vector of a block's own frame turned by `yaw` about the vertical (layout space:
/// `x' = x cos + z sin`, `z' = -x sin + z cos`).
pub fn turned(v: [f32; 3], yaw: f32) -> [f32; 3] {
    if yaw == 0.0 {
        return v;
    }
    let (s, c) = yaw.sin_cos();
    [v[0] * c + v[2] * s, v[1], -v[0] * s + v[2] * c]
}

/// Motion of a fixed block from its state.
fn block_motion(state: Option<State>) -> Motion {
    match state {
        Some(State::Processing | State::Setup) => Motion::Working,
        Some(State::Blocked) => Motion::Blocked,
        Some(
            State::Down
            | State::OffShift
            | State::Stopped
            | State::WaitingRepair
            | State::Maintenance,
        ) => Motion::Stopped,
        _ => Motion::Idle,
    }
}

/// Kind name of a fluid node for [`EntityKind::FluidNode`].
fn node_kind(shape: NodeShape) -> &'static str {
    match shape {
        NodeShape::Tank => "Tank",
        NodeShape::Source => "Source",
        NodeShape::Sink => "Sink",
        NodeShape::Pipe => "Pipe",
        NodeShape::Converter => "Converter",
    }
}

/// Role of the transporter called `name` (see the module docs).
pub fn role_of(name: &str, model: Option<&Model>) -> MobileRole {
    let Some(model) = model else {
        return MobileRole::Vehicle;
    };
    let Some(me) = model.objects.iter().find(|o| o.name == name) else {
        return MobileRole::Vehicle;
    };
    let asset = me
        .visual
        .as_ref()
        .and_then(|v| v.asset.as_deref())
        .unwrap_or("")
        .to_lowercase();
    if asset.contains("empilhadeira") || asset.contains("forklift") {
        return MobileRole::Forklift;
    }
    if asset.contains("agv") {
        return MobileRole::Agv;
    }
    if ["operador", "pessoa", "person"]
        .iter()
        .any(|w| asset.contains(w))
    {
        return MobileRole::Person;
    }
    if matches!(me.kind, ObjectKind::Transporter { agv: true, .. }) {
        return MobileRole::Agv;
    }
    // The transporter itself and the dispatchers whose team includes it.
    let mut names = vec![name];
    for o in &model.objects {
        if let ObjectKind::Dispatcher { team, .. } = &o.kind
            && team.iter().any(|m| m == name)
        {
            names.push(&o.name);
        }
    }
    let is_rack = |n: &str| {
        model
            .objects
            .iter()
            .any(|o| o.name == n && matches!(o.kind, ObjectKind::Rack { .. }))
    };
    let serves_rack = model.objects.iter().any(|o| {
        o.transport.as_deref().is_some_and(|t| names.contains(&t))
            && (is_rack(&o.name)
                || model
                    .connections
                    .iter()
                    .any(|(a, b)| a == &o.name && is_rack(b)))
    });
    if serves_rack {
        return MobileRole::Forklift;
    }
    let operates = model.objects.iter().any(|o| {
        o.kind
            .operator_uses()
            .any(|op| names.contains(&op.team.as_str()))
    });
    if operates {
        MobileRole::Person
    } else {
        MobileRole::Vehicle
    }
}
