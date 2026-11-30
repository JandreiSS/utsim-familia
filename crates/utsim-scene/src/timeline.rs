//! Pure replay index: answers "what does the world look like at time `t`?" for any `t`.
//!
//! No Bevy types here. The index is built once from a [`Replay`]; every query is a
//! binary search over a sorted per-entity event list (`O(log n)` per entity), so
//! scrubbing anywhere in a long recording costs the same as playing forward.
//!
//! Semantics. A query at time `t` sees every record with `record.t <= t` (all events
//! of an instant are applied). Transfers are instantaneous in the simulation; for the
//! eye, a `Moved` event is drawn as a *transit* from `from` to `to` that starts at the
//! event time and lasts `transit` time units (never past the item's next event). The
//! simulation-true content counts already include a transiting item in `to`. With
//! [`TransitSetting::Auto`], `transit` is 0.4 x the median of the item's first
//! [`ITEM_GAPS`] gaps between steps (an item without gaps: the median of the gaps at the
//! start of the trace, [`TRANSIT_SAMPLE_RECORDS`]). Neither needs the whole trace, so the
//! index of the start of a trace ([`Timeline::build_head`]) answers as the index of the
//! whole for its items that already have those gaps ([`Timeline::settled_until`]).
//!
//! Mobile resources (phase 4). Moves into or out of a transporter are real pick-ups
//! and drop-offs, so they get no visual transit: the item simply sits inside the
//! carrier ([`ItemPos::At`] of the transporter block) and the carrier's own motion,
//! from `Travel` events, shows the movement. The carrier's position is piecewise
//! linear along the path by arc length, and linear in time over the leg's duration.
//! The trapezoidal speed profile (acceleration/deceleration) cannot be inferred from
//! the trace alone, which carries only path and duration, so it is not applied; the
//! leg endpoints and total time are exact, only the mid-leg phase differs.
//!
//! Material handling (phase 5). Moves into or out of a conveyor or a rack are not
//! tweened either: an item on a belt is at the distance [`Timeline::belt_position`]
//! reconstructs (see [`crate::handling`]), and an item in a rack sits in the slot of
//! its `Slot` event ([`Timeline::rack_slot`]).

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use utsim_core::{State, TraceEvent};
use utsim_model::replay::Replay;

use crate::handling::{BeltEv, BeltParams, BeltTrack};

/// Where an item is, at one instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ItemPos {
    /// Not created yet.
    NotYet,
    /// Resting inside block `b`.
    At(usize),
    /// On a timed direct connection (`TransferDef`): left `from`, arriving at `to`;
    /// `progress` in `0..1` along the connection (0 while it waits out the fixed delay).
    /// `flight` indexes [`Timeline::flight_point`].
    Flight {
        from: usize,
        to: usize,
        progress: f64,
        flight: usize,
    },
    /// Moving from block `from` to block `to`; `progress` in `0..1`.
    Transit {
        from: usize,
        to: usize,
        progress: f64,
    },
    /// Packed inside another item (dense item index).
    Inside(usize),
    /// Already left the model.
    Gone,
}

/// How long the visual transit of a move lasts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TransitSetting {
    /// 0.4 x median gap between consecutive events of the item, clamped.
    Auto,
    /// A fixed duration in simulation time units (still cut at the next event).
    Fixed(f64),
}

/// One step of an item, 16 bytes (24 with its time): a long trace has tens of millions of
/// them. Block and item indices are `u32`; the visual transit of a move is computed when
/// asked ([`Timeline::transit_of`]) and the wait of a timed connection is the start of its
/// path (`Timeline::flights`), so neither is stored per step.
#[derive(Clone, Copy, Debug)]
enum ItemStep {
    Created(u32),
    Moved {
        from: u32,
        to: u32,
        /// How many items had arrived at `to` before this one (its arrival number there):
        /// it gives the item a place on the block that it keeps while it rests there.
        seq: u32,
    },
    /// Left `from` on a timed direct connection; the `Moved` that follows is the arrival.
    /// `flight` indexes `Timeline::flights`, whose `t0` is the end of the wait.
    Flight {
        from: u32,
        to: u32,
        flight: u32,
    },
    Packed(u32),
    Unpacked(u32),
    Destroyed,
}

/// Index or count as stored in the compact tracks.
fn small(v: usize) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}

#[derive(Clone, Debug, Default)]
struct ItemTrack {
    /// Sorted by time (ties keep trace order).
    steps: Vec<(f64, ItemStep)>,
    /// Longest visual transit of a move of this item (cut at its next event).
    transit: f64,
    created: f64,
    destroyed: f64,
    /// Item type (1-based index in the model's `item_types`), when the model has types.
    item_type: Option<u32>,
}

/// One `Travel` event of a mobile resource.
#[derive(Clone, Debug)]
pub(crate) struct TravelLeg {
    pub(crate) t0: f64,
    pub(crate) duration: f64,
    path: Vec<[f64; 3]>,
    /// Arc length from the start of the path to each point.
    cum: Vec<f64>,
}

/// An item handed to (`pickup`) or taken from a mobile resource: the `Moved` event
/// between the carrier and `other`, at `t`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Handoff {
    pub t: f64,
    pub item: usize,
    pub other: usize,
    pub pickup: bool,
}

impl TravelLeg {
    fn new(t0: f64, duration: f64, path: &[[f64; 3]]) -> Option<Self> {
        if path.is_empty() {
            return None;
        }
        let mut cum = Vec::with_capacity(path.len());
        let mut total = 0.0;
        cum.push(0.0);
        for w in path.windows(2) {
            total += dist3(w[0], w[1]);
            cum.push(total);
        }
        Some(TravelLeg {
            t0,
            duration,
            path: path.to_vec(),
            cum,
        })
    }

    /// Total path length.
    pub(crate) fn length(&self) -> f64 {
        self.cum.last().copied().unwrap_or(0.0)
    }

    /// Whether the carrier is driving along this leg at `t`.
    pub(crate) fn is_moving(&self, t: f64) -> bool {
        self.duration > 0.0 && self.length() > 0.0 && t >= self.t0 && t < self.t0 + self.duration
    }

    /// Heading (model plan, radians from `+x`, counter-clockwise) of the path piece the
    /// carrier is on at `t`; `None` for a leg without length.
    pub(crate) fn heading_at(&self, t: f64) -> Option<f64> {
        let total = self.length();
        if total <= 0.0 {
            return None;
        }
        let f = if self.duration > 0.0 {
            ((t - self.t0) / self.duration).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let target = f * total;
        // The piece that contains `target`, skipping zero-length pieces.
        let last = self.path.len() - 1;
        let k = self.cum.partition_point(|&c| c < target).clamp(1, last);
        let pieces = (1..=last).filter(|&j| self.cum[j] > self.cum[j - 1]);
        let j = pieces
            .clone()
            .find(|&j| j >= k)
            .or_else(|| pieces.clone().next_back())?;
        let (a, b) = (self.path[j - 1], self.path[j]);
        Some((b[1] - a[1]).atan2(b[0] - a[0]))
    }

    /// Heading at the end of the leg (`None` without length).
    pub(crate) fn final_heading(&self) -> Option<f64> {
        self.heading_at(self.t0 + self.duration)
    }

    /// Points of the path and the arc length at each one.
    pub(crate) fn path(&self) -> (&[[f64; 3]], &[f64]) {
        (&self.path, &self.cum)
    }

    /// Time the leg ends.
    pub(crate) fn end(&self) -> f64 {
        self.t0 + self.duration
    }

    /// Arc length driven along this leg by `t` (linear in time, like [`Self::at`]).
    pub(crate) fn driven(&self, t: f64) -> f64 {
        let total = self.length();
        if self.duration <= 0.0 {
            return if t >= self.t0 { total } else { 0.0 };
        }
        ((t - self.t0) / self.duration).clamp(0.0, 1.0) * total
    }

    pub(crate) fn at(&self, t: f64) -> [f64; 3] {
        let last = self.path.len() - 1;
        let total = self.cum[last];
        let elapsed = t - self.t0;
        if self.duration <= 0.0 || elapsed >= self.duration || total <= 0.0 {
            return self.path[last];
        }
        let target = (elapsed / self.duration).clamp(0.0, 1.0) * total;
        let k = self.cum.partition_point(|&c| c <= target).clamp(1, last);
        let (c0, c1) = (self.cum[k - 1], self.cum[k]);
        let f = if c1 > c0 {
            (target - c0) / (c1 - c0)
        } else {
            0.0
        };
        let (a, b) = (self.path[k - 1], self.path[k]);
        [
            a[0] + (b[0] - a[0]) * f,
            a[1] + (b[1] - a[1]) * f,
            a[2] + (b[2] - a[2]) * f,
        ]
    }
}

fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Block kinds that move (their items are carried, not shown on a fixed surface).
pub fn is_mobile_kind(kind: &str) -> bool {
    matches!(kind, "Transporter" | "Dispatcher")
}

#[derive(Clone, Debug, Default)]
struct BlockTrack {
    states: Vec<(f64, State)>,
    /// Times of the content changes (sorted, one entry per instant) and the count right
    /// after each, in two vectors (12 bytes a change, not 16).
    content_t: Vec<f64>,
    content_n: Vec<u32>,
    /// Times at which an item moved into the block (sorted).
    arrivals: Vec<f64>,
}

/// Interval-stabbing helper: items sorted by creation time with a max-destroy segment
/// tree on top, so "alive at `t`" costs `O(k log n)` for `k` results.
#[derive(Clone, Debug, Default)]
struct LiveIndex {
    /// Item indices sorted by creation time.
    order: Vec<usize>,
    created: Vec<f64>,
    /// Segment tree of max `destroyed`, size `2 * size`.
    tree: Vec<f64>,
    size: usize,
}

impl LiveIndex {
    fn build(items: &[ItemTrack]) -> Self {
        let mut order: Vec<usize> = (0..items.len()).collect();
        order.sort_by(|&a, &b| items[a].created.total_cmp(&items[b].created));
        let created: Vec<f64> = order.iter().map(|&i| items[i].created).collect();
        let destroyed: Vec<f64> = order.iter().map(|&i| items[i].destroyed).collect();
        let size = order.len().next_power_of_two().max(1);
        let mut tree = vec![f64::NEG_INFINITY; 2 * size];
        tree[size..size + destroyed.len()].copy_from_slice(&destroyed);
        for i in (1..size).rev() {
            tree[i] = tree[2 * i].max(tree[2 * i + 1]);
        }
        Self {
            order,
            created,
            tree,
            size,
        }
    }

    fn collect(
        &self,
        node: usize,
        lo: usize,
        hi: usize,
        limit: usize,
        t: f64,
        out: &mut Vec<usize>,
    ) {
        // Range [lo, hi) of the node; only positions < limit were created by t.
        if lo >= limit || self.tree[node] <= t {
            return;
        }
        if hi - lo == 1 {
            out.push(self.order[lo]);
            return;
        }
        let mid = (lo + hi) / 2;
        self.collect(2 * node, lo, mid, limit, t, out);
        self.collect(2 * node + 1, mid, hi, limit, t, out);
    }

    /// Items with `created <= t < destroyed`.
    fn alive(&self, t: f64, out: &mut Vec<usize>) {
        let limit = self.created.partition_point(|&c| c <= t);
        if limit > 0 {
            self.collect(1, 0, self.size, limit, t, out);
        }
    }
}

/// Records from which [`Timeline::build`] splits its work over threads.
const PARALLEL_RECORDS: usize = 200_000;

fn new_item() -> ItemTrack {
    ItemTrack {
        steps: Vec::new(),
        transit: 0.0,
        created: f64::INFINITY,
        destroyed: f64::INFINITY,
        item_type: None,
    }
}

/// Dense index of the item with trace id `key`, numbered by first appearance; `fresh`
/// runs once for a new item.
fn dense(index: &mut FxMap<u64, usize>, key: u64, mut fresh: impl FnMut()) -> usize {
    let n = index.len();
    *index.entry(key).or_insert_with(|| {
        fresh();
        n
    })
}

/// The items' steps, creation and end, and types.
struct ItemPass {
    items: Vec<ItemTrack>,
    index: FxMap<u64, usize>,
}

/// Positive gaps between the steps of each item in the first `sample` records of
/// `replay`, in trace order.
fn sample_gaps(replay: &Replay, sample: usize) -> Vec<f64> {
    let mut last: FxMap<u64, f64> = FxMap::default();
    let mut gaps = Vec::new();
    for rec in replay.records.iter().take(sample) {
        let Some(key) = step_item(&rec.event) else {
            continue;
        };
        if let Some(prev) = last.insert(key, rec.t)
            && rec.t > prev
        {
            gaps.push(rec.t - prev);
        }
    }
    gaps
}

/// The item whose own step `event` is (the item a `Packed` puts away, not its container).
fn step_item(event: &TraceEvent) -> Option<u64> {
    match event {
        TraceEvent::Created { item, .. }
        | TraceEvent::Moved { item, .. }
        | TraceEvent::Transit { item, .. }
        | TraceEvent::Packed { item, .. }
        | TraceEvent::Unpacked { item, .. }
        | TraceEvent::Destroyed { item } => Some(*item),
        _ => None,
    }
}

impl ItemPass {
    fn run(replay: &Replay, n_blocks: usize) -> Self {
        let mut items: Vec<ItemTrack> = Vec::new();
        let mut index: FxMap<u64, usize> = FxMap::default();
        // Items moved into each block so far (the arrival number of the next one).
        let mut arrivals = vec![0u32; n_blocks];
        let mut n_flights = 0usize;
        // Steps of the last item that left: room for a new item's steps (the items of a
        // line take the same path), so the vectors do not grow step by step.
        let mut hint = 0usize;
        let of =
            |key: u64, index: &mut FxMap<u64, usize>, items: &mut Vec<ItemTrack>, hint: usize| {
                dense(index, key, || {
                    let mut it = new_item();
                    it.steps.reserve_exact(hint);
                    items.push(it);
                })
            };
        for rec in &replay.records {
            let t = rec.t;
            match &rec.event {
                TraceEvent::Created { item, block } => {
                    let i = of(*item, &mut index, &mut items, hint);
                    items[i].created = items[i].created.min(t);
                    items[i].steps.push((t, ItemStep::Created(small(*block))));
                }
                TraceEvent::Moved { item, from, to } => {
                    let i = of(*item, &mut index, &mut items, hint);
                    if items[i].created.is_infinite() {
                        items[i].created = t;
                    }
                    let seq = arrivals.get(*to).copied().unwrap_or(0);
                    if let Some(a) = arrivals.get_mut(*to) {
                        *a += 1;
                    }
                    items[i].steps.push((
                        t,
                        ItemStep::Moved {
                            from: small(*from),
                            to: small(*to),
                            seq,
                        },
                    ));
                }
                TraceEvent::Transit { item, from, to, .. } => {
                    let i = of(*item, &mut index, &mut items, hint);
                    let k = n_flights;
                    n_flights += 1;
                    items[i].steps.push((
                        t,
                        ItemStep::Flight {
                            from: small(*from),
                            to: small(*to),
                            flight: small(k),
                        },
                    ));
                }
                TraceEvent::Packed { item, container } => {
                    let i = of(*item, &mut index, &mut items, hint);
                    let c = of(*container, &mut index, &mut items, hint);
                    items[i].steps.push((t, ItemStep::Packed(small(c))));
                }
                TraceEvent::Unpacked { item, block } => {
                    let i = of(*item, &mut index, &mut items, hint);
                    items[i].steps.push((t, ItemStep::Unpacked(small(*block))));
                }
                TraceEvent::Destroyed { item } => {
                    let i = of(*item, &mut index, &mut items, hint);
                    items[i].steps.push((t, ItemStep::Destroyed));
                    items[i].destroyed = items[i].destroyed.min(t);
                    hint = items[i].steps.len();
                }
                TraceEvent::Slot { item, .. } => {
                    of(*item, &mut index, &mut items, hint);
                }
                TraceEvent::ItemType { item, item_type } => {
                    let i = of(*item, &mut index, &mut items, hint);
                    items[i].item_type = Some(*item_type);
                }
                _ => {}
            }
        }
        for it in &mut items {
            if it.steps.capacity() > it.steps.len() + it.steps.len() / 8 {
                it.steps.shrink_to_fit();
            }
        }
        ItemPass { items, index }
    }
}

/// The blocks' states, content and arrivals, the belt events, the rack slots and the
/// hand-offs of the carriers.
struct BlockPass {
    blocks: Vec<BlockTrack>,
    belt_events: HashMap<usize, Vec<BeltEv>>,
    slots: FxMap<(usize, usize), Vec<(f64, usize)>>,
    max_slot: HashMap<usize, usize>,
    handoffs: HashMap<usize, Vec<Handoff>>,
}

impl BlockPass {
    fn run(replay: &Replay, mobile: &[bool], belt: &[bool]) -> Self {
        let n_blocks = replay.blocks.len();
        let is_mobile = |b: usize| mobile.get(b).copied().unwrap_or(false);
        let is_belt = |b: usize| belt.get(b).copied().unwrap_or(false);
        let mut blocks = vec![BlockTrack::default(); n_blocks];
        // The sizes first, by block index only (no item lookup): growing a thousand
        // vectors of a hundred thousand entries by doubling costs more than this count.
        // Content changes are counted at most (several at one instant keep one entry).
        {
            let mut content = vec![0usize; n_blocks];
            let mut arrivals = vec![0usize; n_blocks];
            let mut states = vec![0usize; n_blocks];
            let add = |v: &mut Vec<usize>, b: usize| {
                if let Some(n) = v.get_mut(b) {
                    *n += 1;
                }
            };
            for rec in &replay.records {
                match &rec.event {
                    TraceEvent::Created { block, .. } | TraceEvent::Unpacked { block, .. } => {
                        add(&mut content, *block)
                    }
                    TraceEvent::Moved { from, to, .. } => {
                        add(&mut content, *from);
                        add(&mut content, *to);
                        add(&mut arrivals, *to);
                    }
                    TraceEvent::Transit { from, .. } => add(&mut content, *from),
                    TraceEvent::State { block, .. } => add(&mut states, *block),
                    _ => {}
                }
            }
            for (b, track) in blocks.iter_mut().enumerate() {
                track.content_t.reserve_exact(content[b]);
                track.content_n.reserve_exact(content[b]);
                track.arrivals.reserve_exact(arrivals[b]);
                track.states.reserve_exact(states[b]);
            }
        }
        let mut counts = vec![0usize; n_blocks];
        let mut index: FxMap<u64, usize> = FxMap::default();
        // Current block of each item (None while packed or gone), for the counters, and
        // whether its last step was the departure of a timed connection.
        let mut at: Vec<Option<usize>> = Vec::new();
        let mut flying: Vec<bool> = Vec::new();
        let mut belt_events: HashMap<usize, Vec<BeltEv>> = HashMap::new();
        let mut belt_halted: HashMap<usize, bool> = HashMap::new();
        let mut slots: FxMap<(usize, usize), Vec<(f64, usize)>> = FxMap::default();
        let mut max_slot: HashMap<usize, usize> = HashMap::new();
        let mut handoffs: HashMap<usize, Vec<Handoff>> = HashMap::new();
        let mut of = |key: u64, at: &mut Vec<Option<usize>>, flying: &mut Vec<bool>| {
            dense(&mut index, key, || {
                at.push(None);
                flying.push(false);
            })
        };
        let mut belt_ev = |b: usize, ev: BeltEv| {
            if is_belt(b) {
                belt_events.entry(b).or_default().push(ev);
            }
        };
        for rec in &replay.records {
            let t = rec.t;
            match &rec.event {
                TraceEvent::Created { item, block } => {
                    let i = of(*item, &mut at, &mut flying);
                    flying[i] = false;
                    at[i] = Some(*block);
                    bump(&mut blocks, &mut counts, *block, t, true);
                    belt_ev(*block, BeltEv::In { t, item: i });
                }
                TraceEvent::Moved { item, from, to } => {
                    let i = of(*item, &mut at, &mut flying);
                    // The arrival of a timed transfer: the departure was already counted.
                    let arriving = flying[i];
                    flying[i] = false;
                    if !arriving {
                        bump(&mut blocks, &mut counts, *from, t, false);
                    }
                    bump(&mut blocks, &mut counts, *to, t, true);
                    if let Some(track) = blocks.get_mut(*to) {
                        track.arrivals.push(t);
                    }
                    for (carrier, other, pickup) in [(*to, *from, true), (*from, *to, false)] {
                        if is_mobile(carrier) && !(arriving && !pickup) {
                            handoffs.entry(carrier).or_default().push(Handoff {
                                t,
                                item: i,
                                other,
                                pickup,
                            });
                        }
                    }
                    if !arriving {
                        belt_ev(*from, BeltEv::Out { t, item: i });
                    }
                    belt_ev(*to, BeltEv::In { t, item: i });
                    at[i] = Some(*to);
                }
                TraceEvent::Transit { item, from, .. } => {
                    let i = of(*item, &mut at, &mut flying);
                    flying[i] = true;
                    bump(&mut blocks, &mut counts, *from, t, false);
                    belt_ev(*from, BeltEv::Out { t, item: i });
                    at[i] = None;
                }
                TraceEvent::Packed { item, container } => {
                    let i = of(*item, &mut at, &mut flying);
                    of(*container, &mut at, &mut flying);
                    flying[i] = false;
                    if let Some(b) = at[i].take() {
                        bump(&mut blocks, &mut counts, b, t, false);
                        belt_ev(b, BeltEv::Out { t, item: i });
                    }
                }
                TraceEvent::Unpacked { item, block } => {
                    let i = of(*item, &mut at, &mut flying);
                    flying[i] = false;
                    at[i] = Some(*block);
                    bump(&mut blocks, &mut counts, *block, t, true);
                    belt_ev(*block, BeltEv::In { t, item: i });
                }
                TraceEvent::Destroyed { item } => {
                    let i = of(*item, &mut at, &mut flying);
                    flying[i] = false;
                    if let Some(b) = at[i].take() {
                        bump(&mut blocks, &mut counts, b, t, false);
                        belt_ev(b, BeltEv::Out { t, item: i });
                    }
                }
                TraceEvent::State { block, state } => {
                    if let Some(track) = blocks.get_mut(*block) {
                        track.states.push((t, *state));
                    }
                    if is_belt(*block) {
                        // A breakdown or a shift stops the belt (the kernel shows these states).
                        let on = matches!(state, State::Down | State::OffShift);
                        let was = belt_halted.insert(*block, on).unwrap_or(false);
                        if on != was {
                            belt_ev(*block, BeltEv::Halt { t, on });
                        }
                    }
                }
                TraceEvent::Slot { item, block, slot } => {
                    let i = of(*item, &mut at, &mut flying);
                    slots.entry((*block, i)).or_default().push((t, *slot));
                    let m = max_slot.entry(*block).or_insert(0);
                    *m = (*m).max(*slot);
                }
                TraceEvent::ItemType { item, .. } => {
                    of(*item, &mut at, &mut flying);
                }
                _ => {}
            }
        }
        drop(belt_ev);
        for track in &mut blocks {
            track.content_t.shrink_to_fit();
            track.content_n.shrink_to_fit();
        }
        BlockPass {
            blocks,
            belt_events,
            slots,
            max_slot,
            handoffs,
        }
    }
}

/// Content count of block `b` after one item came in (`up`) or went out, at `t`.
fn bump(blocks: &mut [BlockTrack], counts: &mut [usize], b: usize, t: f64, up: bool) {
    if b >= counts.len() {
        return;
    }
    if up {
        counts[b] += 1;
    } else {
        counts[b] = counts[b].saturating_sub(1);
    }
    // Several changes at one instant keep only the last count: the query reads the last
    // change at or before `t`, so the result is the same.
    let track = &mut blocks[b];
    let n = small(counts[b]);
    match (track.content_t.last(), track.content_n.last_mut()) {
        (Some(&last), Some(c)) if last == t => *c = n,
        _ => {
            track.content_t.push(t);
            track.content_n.push(n);
        }
    }
}

/// The event times, the travels of the carriers, the paths of the timed connections, the
/// tokens and the fluids.
struct MiscPass {
    event_times: Vec<f64>,
    legs: HashMap<usize, Vec<TravelLeg>>,
    n_travels: usize,
    tokens: crate::tokens::TokenTrack,
    fluid: FluidSeries,
    flights: Vec<TravelLeg>,
}

impl MiscPass {
    fn run(replay: &Replay) -> Self {
        let mut event_times: Vec<f64> = Vec::new();
        let mut legs: HashMap<usize, Vec<TravelLeg>> = HashMap::new();
        let mut n_travels = 0usize;
        let mut tokens = crate::tokens::TokenTrack::default();
        let mut fluid = FluidSeries::new();
        let mut flights: Vec<TravelLeg> = Vec::new();
        for rec in &replay.records {
            let t = rec.t;
            if event_times.last() != Some(&t) {
                event_times.push(t);
            }
            match &rec.event {
                TraceEvent::Transit {
                    delay,
                    duration,
                    path,
                    ..
                } => flights.push(TravelLeg::new(t + delay, *duration, path).unwrap_or_else(
                    || TravelLeg::new(t + delay, 0.0, &[[0.0; 3]]).expect("point"),
                )),
                TraceEvent::Travel {
                    carrier,
                    path,
                    duration,
                } => {
                    n_travels += 1;
                    if let Some(leg) = TravelLeg::new(t, *duration, path) {
                        legs.entry(*carrier).or_default().push(leg);
                    }
                }
                TraceEvent::Tokens {
                    flow,
                    activity,
                    count,
                } => tokens.push(t, *flow, *activity, *count),
                TraceEvent::Fluid {
                    net,
                    node,
                    level,
                    rate,
                } => fluid
                    .entry((*net, *node))
                    .or_default()
                    .push((t, *level, *rate)),
                _ => {}
            }
        }
        MiscPass {
            event_times,
            legs,
            n_travels,
            tokens,
            fluid,
            flights,
        }
    }
}

/// The replay index. See the module docs.
#[derive(Clone, Debug)]
pub struct Timeline {
    blocks: Vec<BlockTrack>,
    items: Vec<ItemTrack>,
    live: LiveIndex,
    /// Sorted distinct times of all trace records.
    event_times: Vec<f64>,
    n_records: usize,
    transit_default: f64,
    /// Creation of the first item still in the trace without its first [`ITEM_GAPS`] gaps
    /// (`+inf`: none).
    settled: f64,
    /// Per block: whether it is a mobile resource.
    mobile: Vec<bool>,
    /// Per block: whether the moves into and out of it are drawn as a transit (neither a
    /// carrier nor a block with modelled positions).
    tween: Vec<bool>,
    /// Travel legs per mobile block, in time order.
    legs: HashMap<usize, Vec<TravelLeg>>,
    n_travels: usize,
    /// Per conveyor block: its events in trace order, and the motion rebuilt from them.
    belt_events: HashMap<usize, Vec<BeltEv>>,
    belts: HashMap<usize, BeltTrack>,
    /// End of the recording, used to finish the open belt visits.
    end: f64,
    /// Storage slots per (rack block, item), in time order.
    slots: FxMap<(usize, usize), Vec<(f64, usize)>>,
    /// Highest slot seen per rack block.
    max_slot: HashMap<usize, usize>,
    /// Token counts per (flow block, activity), from the flow engine's trace events.
    tokens: crate::tokens::TokenTrack,
    /// Fluid samples per (network block, node): `(t, level, rate)` in time order.
    fluid: FluidSeries,
    /// Paths of the timed direct connections, in trace order (`t0` = start of the motion).
    flights: Vec<TravelLeg>,
    /// Trace id of each item (by dense index).
    ids: Vec<u64>,
    /// Items handed to or taken from each mobile block, in time order.
    handoffs: HashMap<usize, Vec<Handoff>>,
}

/// Cheap multiplicative hasher (the FxHash scheme) for the integer keys of the index: the
/// default SipHash showed up as the top cost of `Timeline::build` (one lookup per record).
/// The keys are trace ids and block/item indices, never attacker-controlled.
#[derive(Clone, Copy, Default)]
pub struct FxHasher(u64);

impl FxHasher {
    fn mix(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl Hasher for FxHasher {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.mix(u64::from(b));
        }
    }

    fn write_u32(&mut self, i: u32) {
        self.mix(u64::from(i));
    }

    fn write_u64(&mut self, i: u64) {
        self.mix(i);
    }

    fn write_usize(&mut self, i: usize) {
        self.mix(i as u64);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// A hash map with the fast hasher of the timeline (integer keys of the trace).
pub type FxMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHasher>>;

/// Samples `(t, level, rate)` of each fluid node, by (network block, node).
type FluidSeries = HashMap<(usize, usize), Vec<(f64, f64, f64)>>;

/// Level and rate of a fluid node at one instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FluidSample {
    pub level: f64,
    /// Change per time unit (tanks: net rate; other nodes: flow through them).
    pub rate: f64,
}

/// Block kinds whose items sit at a modelled position (no visual transit).
fn is_positioned_kind(kind: &str) -> bool {
    matches!(kind, "Conveyor" | "Rack")
}

fn median(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    // Selection instead of a full sort: the same element, in linear time.
    let mid = values.len() / 2;
    Some(*values.select_nth_unstable_by(mid, f64::total_cmp).1)
}

/// Records at the start of a trace whose step gaps give the visual transit of the items
/// without gaps of their own ([`TransitSetting::Auto`]).
pub const TRANSIT_SAMPLE_RECORDS: usize = 1_000_000;

/// Gaps between steps of an item that give its visual transit ([`TransitSetting::Auto`]):
/// its first ones, so the transit is known as soon as the item made them.
pub const ITEM_GAPS: usize = 16;

impl Timeline {
    pub fn build(replay: &Replay, setting: TransitSetting) -> Self {
        Self::build_with(
            replay,
            setting,
            replay.records.len() >= PARALLEL_RECORDS,
            TRANSIT_SAMPLE_RECORDS,
            replay,
        )
    }

    /// The index of `head`, the start of `whole` ([`crate::compose::head`]): the transit of
    /// the items without gaps comes from `whole`, so the index answers as the one of
    /// `whole` until [`Self::settled_until`] and the end of `head`.
    pub fn build_head(head: &Replay, whole: &Replay, setting: TransitSetting) -> Self {
        Self::build_with(
            head,
            setting,
            head.records.len() >= PARALLEL_RECORDS,
            TRANSIT_SAMPLE_RECORDS,
            whole,
        )
    }

    /// [`Self::build`], with the passes on threads or not; the transit of the items without
    /// gaps from the first `sample` records of `source` (the trace itself, or the whole one
    /// `replay` is the start of).
    fn build_with(
        replay: &Replay,
        setting: TransitSetting,
        parallel: bool,
        sample: usize,
        source: &Replay,
    ) -> Self {
        let n_blocks = replay.blocks.len();
        let mobile: Vec<bool> = replay
            .blocks
            .iter()
            .map(|b| is_mobile_kind(&b.kind))
            .collect();
        let is_mobile = |b: usize| mobile.get(b).copied().unwrap_or(false);
        let positioned: Vec<bool> = replay
            .blocks
            .iter()
            .map(|b| is_positioned_kind(&b.kind))
            .collect();
        let is_positioned = |b: usize| positioned.get(b).copied().unwrap_or(false);
        // Per block, once: the test runs several times for each of millions of records.
        let belt: Vec<bool> = replay.blocks.iter().map(|b| b.kind == "Conveyor").collect();

        // Three passes over the trace, each on a thread of its own for a long trace: the
        // items, the blocks and the rest. Each pass numbers the items the same way (first
        // appearance), so the result is the one of a single pass.
        let (ItemPass { mut items, index }, block_pass, misc) = if !parallel {
            (
                ItemPass::run(replay, n_blocks),
                BlockPass::run(replay, &mobile, &belt),
                MiscPass::run(replay),
            )
        } else {
            std::thread::scope(|s| {
                let items = s.spawn(|| ItemPass::run(replay, n_blocks));
                let blocks = s.spawn(|| BlockPass::run(replay, &mobile, &belt));
                let misc = MiscPass::run(replay);
                (
                    items
                        .join()
                        .unwrap_or_else(|e| std::panic::resume_unwind(e)),
                    blocks
                        .join()
                        .unwrap_or_else(|e| std::panic::resume_unwind(e)),
                    misc,
                )
            })
        };
        let BlockPass {
            blocks,
            belt_events,
            slots,
            max_slot,
            handoffs,
        } = block_pass;
        let MiscPass {
            event_times,
            legs,
            n_travels,
            tokens,
            fluid,
            flights,
        } = misc;
        // Items only seen as containers (no own event) never exist visually.
        for it in &mut items {
            if it.created.is_infinite() {
                it.destroyed = f64::NEG_INFINITY;
            }
        }

        let span = event_times
            .last()
            .copied()
            .unwrap_or(0.0)
            .max(replay.stop_time.min(1e300));
        let span = if span.is_finite() { span } else { 0.0 };
        let (lo, hi) = ((span * 1e-4).max(1e-9), (span / 50.0).max(1e-9));

        // Items without gaps: 0.4 x the median gap between the steps of the items at the
        // start of the trace (of the whole one, for the start of a trace).
        let global_default = match setting {
            TransitSetting::Auto => {
                let mut gaps = sample_gaps(source, sample);
                (0.4 * median(&mut gaps).unwrap_or(hi)).clamp(lo, hi)
            }
            // Not used with a fixed transit time.
            TransitSetting::Fixed(_) => hi,
        };
        // Each item: 0.4 x the median of its first gaps. An item still in the trace without
        // them may get another transit from a longer trace: the index answers as that one
        // only before such an item is created.
        let mut settled = f64::INFINITY;
        let mut gaps: Vec<f64> = Vec::with_capacity(ITEM_GAPS);
        for it in &mut items {
            gaps.clear();
            gaps.extend(
                it.steps
                    .windows(2)
                    .map(|w| w[1].0 - w[0].0)
                    .filter(|g| *g > 0.0)
                    .take(ITEM_GAPS),
            );
            if gaps.len() < ITEM_GAPS && it.destroyed == f64::INFINITY {
                settled = settled.min(it.created);
            }
            it.transit = match setting {
                TransitSetting::Fixed(v) => v.max(0.0),
                TransitSetting::Auto => {
                    median(&mut gaps).map_or(global_default, |m| (0.4 * m).clamp(lo, hi))
                }
            };
        }
        // Pick-ups and drop-offs by a carrier are not tweened (see module docs).
        let tween: Vec<bool> = (0..n_blocks)
            .map(|b| !is_mobile(b) && !is_positioned(b))
            .collect();

        let live = LiveIndex::build(&items);
        let mut ids = vec![0u64; items.len()];
        for (&key, &i) in &index {
            ids[i] = key;
        }
        let transit_default = match setting {
            TransitSetting::Fixed(v) => v,
            TransitSetting::Auto => global_default,
        };
        let end = if replay.stop_time.is_finite() {
            replay.stop_time
        } else {
            span
        }
        .max(span);
        let belts = belt_events
            .iter()
            .map(|(&b, ev)| (b, BeltTrack::build(BeltParams::default(), ev, end)))
            .collect();
        Timeline {
            blocks,
            items,
            live,
            event_times,
            n_records: replay.records.len(),
            transit_default,
            settled,
            mobile,
            tween,
            legs,
            n_travels,
            belt_events,
            belts,
            end,
            slots,
            max_slot,
            tokens,
            fluid,
            flights,
            ids,
            handoffs,
        }
    }

    /// Trace id of item `item` (dense index).
    pub fn item_id(&self, item: usize) -> Option<u64> {
        self.ids.get(item).copied()
    }

    /// End of the travel mobile block `b` is moving along at `t` (model coordinates).
    pub fn travel_target(&self, b: usize, t: f64) -> Option<[f64; 3]> {
        self.legs(b)
            .iter()
            .rev()
            .find(|l| l.is_moving(t))
            .and_then(|l| l.path.last().copied())
    }

    /// Item type of item `item` (dense index): 1-based index in the model's `item_types`.
    pub fn item_type(&self, item: usize) -> Option<u32> {
        self.items.get(item).and_then(|it| it.item_type)
    }

    /// Travel legs of mobile block `b`, in time order.
    pub(crate) fn legs(&self, b: usize) -> &[TravelLeg] {
        self.legs.get(&b).map_or(&[], Vec::as_slice)
    }

    /// Items handed to or taken from mobile block `b`, in time order.
    pub fn handoffs(&self, b: usize) -> &[Handoff] {
        self.handoffs.get(&b).map_or(&[], Vec::as_slice)
    }

    /// State of block `b` at `t` with the time it started and the time of the next
    /// state change (`f64::INFINITY` when it is the last one).
    pub fn state_span(&self, b: usize, t: f64) -> Option<(State, f64, f64)> {
        let states = &self.blocks.get(b)?.states;
        let k = states.partition_point(|s| s.0 <= t).checked_sub(1)?;
        let end = states.get(k + 1).map_or(f64::INFINITY, |s| s.0);
        // A state set again without a change does not restart it.
        let mut first = k;
        while first > 0 && states[first - 1].1 == states[k].1 {
            first -= 1;
        }
        Some((states[k].1, states[first].0, end))
    }

    /// Rebuilds the motion on conveyor block `b` with its real parameters (a replay
    /// carries only kind names; the model has the rest).
    pub fn set_belt_params(&mut self, b: usize, params: BeltParams) {
        if let Some(events) = self.belt_events.get(&b) {
            self.belts
                .insert(b, BeltTrack::build(params, events, self.end));
        }
    }

    /// Motion rebuilt for conveyor block `b` (`None` when it never carried an item).
    pub fn belt_track(&self, b: usize) -> Option<&BeltTrack> {
        self.belts.get(&b)
    }

    /// Distance from the start of conveyor `b` of `item` at `t`.
    pub fn belt_position(&self, b: usize, item: usize, t: f64) -> Option<f64> {
        self.belts.get(&b)?.position_of(item, t)
    }

    /// Storage slot (`level * bays + bay`) of `item` in rack `b` at `t`.
    pub fn rack_slot(&self, b: usize, item: usize, t: f64) -> Option<usize> {
        let list = self.slots.get(&(b, item))?;
        let k = list.partition_point(|s| s.0 <= t).checked_sub(1)?;
        Some(list[k].1)
    }

    /// Highest storage slot seen in rack `b`.
    pub fn max_slot(&self, b: usize) -> Option<usize> {
        self.max_slot.get(&b).copied()
    }

    /// Whether block `b` is a mobile resource (transporter or dispatcher).
    pub fn is_mobile(&self, b: usize) -> bool {
        self.mobile.get(b).copied().unwrap_or(false)
    }

    /// Number of mobile resources (transporters and dispatchers).
    pub fn mobile_count(&self) -> usize {
        self.mobile.iter().filter(|m| **m).count()
    }

    /// Number of `Travel` events in the trace.
    pub fn travel_count(&self) -> usize {
        self.n_travels
    }

    /// Model-space position `(x, y, z)` of mobile block `b` at `t`, or `None` while it
    /// has not started any travel (then it rests at its layout position). Stationary at
    /// the last point of its latest leg between and after travels.
    pub fn carrier_pos(&self, b: usize, t: f64) -> Option<[f64; 3]> {
        let legs = self.legs.get(&b)?;
        let k = legs.partition_point(|l| l.t0 <= t).checked_sub(1)?;
        Some(legs[k].at(t))
    }

    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    pub fn item_count(&self) -> usize {
        self.items.len()
    }

    pub fn record_count(&self) -> usize {
        self.n_records
    }

    /// Bytes held by the per-record vectors of the index (the steps of the items, the
    /// states, content changes and arrivals of the blocks, the event times and the live
    /// index), by their capacity: the measure of `frame_cost_of_a_large_scene`.
    pub fn heap_bytes(&self) -> usize {
        fn bytes<T>(v: &Vec<T>) -> usize {
            v.capacity() * std::mem::size_of::<T>()
        }
        let blocks: usize = self
            .blocks
            .iter()
            .map(|b| {
                bytes(&b.states) + bytes(&b.content_t) + bytes(&b.content_n) + bytes(&b.arrivals)
            })
            .sum();
        let items: usize = self.items.iter().map(|i| bytes(&i.steps)).sum();
        blocks
            + items
            + bytes(&self.blocks)
            + bytes(&self.items)
            + bytes(&self.event_times)
            + bytes(&self.live.order)
            + bytes(&self.live.created)
            + bytes(&self.live.tree)
            + bytes(&self.ids)
    }

    /// Visual transit of step `k` of `track` (a move): the item's transit, cut at its next
    /// event; none after a timed connection or into or out of a carrier.
    fn transit_of(&self, track: &ItemTrack, k: usize) -> f64 {
        let (here, ItemStep::Moved { from, to, .. }) = track.steps[k] else {
            return 0.0;
        };
        if k > 0 && matches!(track.steps[k - 1].1, ItemStep::Flight { .. }) {
            return 0.0;
        }
        let tween = |b: u32| self.tween.get(b as usize).copied().unwrap_or(true);
        if !tween(from) || !tween(to) {
            return 0.0;
        }
        let gap = track.steps.get(k + 1).map_or(f64::INFINITY, |s| s.0 - here);
        track.transit.min(gap)
    }

    /// Until when this index, of the start of a trace ([`Self::build_head`]), surely
    /// answers as the index of the whole for the visual transits: the creation of the first
    /// item still in the trace that has not made its first [`ITEM_GAPS`] gaps (a longer
    /// trace may give it another transit); `+inf` when there is none.
    pub fn settled_until(&self) -> f64 {
        self.settled
    }

    /// Global default transit length (informational, for the UI).
    pub fn transit_default(&self) -> f64 {
        self.transit_default
    }

    /// Time of the last trace record (0 when empty).
    pub fn last_event_time(&self) -> f64 {
        self.event_times.last().copied().unwrap_or(0.0)
    }

    /// First event time strictly after `t`.
    pub fn next_event_time(&self, t: f64) -> Option<f64> {
        let k = self.event_times.partition_point(|&e| e <= t);
        self.event_times.get(k).copied()
    }

    /// Last event time strictly before `t`.
    pub fn prev_event_time(&self, t: f64) -> Option<f64> {
        let k = self.event_times.partition_point(|&e| e < t);
        k.checked_sub(1).map(|k| self.event_times[k])
    }

    /// State of block `b` at `t` (`None` before its first state change).
    pub fn block_state(&self, b: usize, t: f64) -> Option<State> {
        let states = &self.blocks.get(b)?.states;
        let k = states.partition_point(|s| s.0 <= t);
        k.checked_sub(1).map(|k| states[k].1)
    }

    /// Simulation-true content count of block `b` at `t`.
    pub fn block_content(&self, b: usize, t: f64) -> usize {
        let Some(track) = self.blocks.get(b) else {
            return 0;
        };
        let k = track.content_t.partition_point(|&s| s <= t);
        k.checked_sub(1).map_or(0, |k| track.content_n[k] as usize)
    }

    /// Tokens in activity `activity` of flow block `flow` at time `t`.
    pub fn tokens_at(&self, flow: usize, activity: usize, t: f64) -> u32 {
        self.tokens.at(flow, activity, t)
    }

    /// Level and rate of node `node` of fluid network `net` (its block index) at `t`, or
    /// `None` before the first sample. Between samples the level changes linearly:
    /// `level + rate * (t - t_sample)`, kept within `0..=capacity` (`None` = no upper
    /// bound; pass the tank's capacity).
    pub fn fluid_at(
        &self,
        net: usize,
        node: usize,
        t: f64,
        capacity: Option<f64>,
    ) -> Option<FluidSample> {
        let samples = self.fluid.get(&(net, node))?;
        let k = samples.partition_point(|s| s.0 <= t).checked_sub(1)?;
        let (t0, level, rate) = samples[k];
        let level = (level + rate * (t - t0)).max(0.0);
        let level = capacity.map_or(level, |c| level.min(c));
        Some(FluidSample { level, rate })
    }

    /// Whether the trace has any fluid sample (the model has a fluid network).
    pub fn has_fluid(&self) -> bool {
        !self.fluid.is_empty()
    }

    /// Whether the trace has any token count (the model has a running flow).
    pub fn has_tokens(&self) -> bool {
        !self.tokens.is_empty()
    }

    /// Items that had arrived at block `b` by `t` (what a sink shows: it holds nothing).
    pub fn block_received(&self, b: usize, t: f64) -> usize {
        self.blocks
            .get(b)
            .map_or(0, |track| track.arrivals.partition_point(|&a| a <= t))
    }

    /// The state records of block `b` (time, state), in order.
    pub fn block_states(&self, b: usize) -> &[(f64, State)] {
        self.blocks
            .get(b)
            .map_or(&[], |track| track.states.as_slice())
    }

    /// The times items arrived at block `b`, in order.
    pub fn block_arrivals(&self, b: usize) -> &[f64] {
        self.blocks
            .get(b)
            .map_or(&[], |track| track.arrivals.as_slice())
    }

    /// Creation block of an item (for coloring), if known.
    pub fn item_origin(&self, item: usize) -> Option<usize> {
        match self.items.get(item)?.steps.first()?.1 {
            ItemStep::Created(b) => Some(b as usize),
            ItemStep::Moved { from, .. } => Some(from as usize),
            _ => None,
        }
    }

    /// Model-space point of a timed direct connection after `progress` (0..1) of its path.
    pub fn flight_point(&self, flight: usize, progress: f64) -> Option<[f64; 3]> {
        let leg = self.flights.get(flight)?;
        Some(leg.at(leg.t0 + progress.clamp(0.0, 1.0) * leg.duration))
    }

    /// Whether the connection's path has more than two points (a network route).
    pub fn flight_is_routed(&self, flight: usize) -> bool {
        self.flights.get(flight).is_some_and(|l| l.path.len() > 2)
    }

    pub fn item_pos(&self, item: usize, t: f64) -> ItemPos {
        self.item_pos_since(item, t).0
    }

    /// Position of the item plus the time of the event that put it there
    /// (used to keep queue order: older items sit closer to the exit).
    pub fn item_pos_since(&self, item: usize, t: f64) -> (ItemPos, f64) {
        let Some(track) = self.items.get(item) else {
            return (ItemPos::NotYet, f64::INFINITY);
        };
        let k = track.steps.partition_point(|s| s.0 <= t);
        let Some(k) = k.checked_sub(1) else {
            return (ItemPos::NotYet, f64::INFINITY);
        };
        let (te, step) = track.steps[k];
        let pos = match step {
            ItemStep::Created(b) | ItemStep::Unpacked(b) => ItemPos::At(b as usize),
            ItemStep::Moved { from, to, .. } => {
                let transit = self.transit_of(track, k);
                if transit > 0.0 && t < te + transit {
                    ItemPos::Transit {
                        from: from as usize,
                        to: to as usize,
                        progress: ((t - te) / transit).clamp(0.0, 1.0),
                    }
                } else {
                    ItemPos::At(to as usize)
                }
            }
            ItemStep::Flight { from, to, flight } => {
                let leg = &self.flights[flight as usize];
                // The leg starts after the wait (`t0` = the departure plus the delay).
                let progress = if leg.duration > 0.0 {
                    ((t - leg.t0) / leg.duration).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                ItemPos::Flight {
                    from: from as usize,
                    to: to as usize,
                    progress,
                    flight: flight as usize,
                }
            }
            ItemStep::Packed(c) => ItemPos::Inside(c as usize),
            ItemStep::Destroyed => ItemPos::Gone,
        };
        (pos, te)
    }

    /// Appends the dense indices of the items that exist at `t`.
    /// Arrival number of `item` at the block it rests on at `t` (how many items had
    /// arrived there before it), when it came by a move; `None` when it was created or
    /// unpacked there, or is not resting.
    pub fn item_visit(&self, item: usize, t: f64) -> Option<u32> {
        let track = self.items.get(item)?;
        let k = track.steps.partition_point(|s| s.0 <= t).checked_sub(1)?;
        match track.steps[k].1 {
            ItemStep::Moved { seq, .. } => Some(seq),
            _ => None,
        }
    }

    pub fn live_items(&self, t: f64, out: &mut Vec<usize>) {
        self.live.alive(t, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use utsim_model::Model;

    const MODEL: &str = r#"Model(
        name: "t",
        run: (stop_time: 20.0, seed: 7, replications: 1, sample_interval: Some(0.37)),
        objects: [
            (name: "src", kind: Source(interarrival: Const(1.0)), position: (0.0, 0.0, 0.0)),
            (name: "q", kind: Queue(), position: (3.0, 0.0, 0.0)),
            (name: "proc", kind: Processor(process: Const(1.5)), position: (6.0, 0.0, 0.0)),
            (name: "sink", kind: Sink, position: (9.0, 0.0, 0.0)),
        ],
        connections: [("src", "q"), ("q", "proc"), ("proc", "sink")],
    )"#;

    fn replay_of(text: &str) -> Replay {
        Model::parse(text).unwrap().replay(0).unwrap()
    }

    fn compare_series(rep: &Replay) {
        let tl = Timeline::build(rep, TransitSetting::Auto);
        let mut checked = 0;
        for (b, br) in rep.report.blocks.iter().enumerate() {
            assert!(!br.series.is_empty(), "{} has no series", br.name);
            for p in &br.series {
                assert_eq!(
                    tl.block_content(b, p.t),
                    p.content,
                    "content of {} at t={}",
                    br.name,
                    p.t
                );
                let state = tl.block_state(b, p.t).map_or("none", State::name);
                assert_eq!(state, p.state, "state of {} at t={}", br.name, p.t);
                checked += 1;
            }
        }
        assert!(checked > 50);
    }

    #[test]
    fn content_and_state_match_the_sampled_series() {
        compare_series(&replay_of(MODEL));
    }

    #[test]
    fn combiner_example_matches_the_sampled_series() {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/montagem_paletes.ron"
        ))
        .unwrap();
        let mut model = Model::parse(&text).unwrap();
        model.run.stop_time = 300.0;
        model.run.warmup = 0.0;
        model.run.sample_interval = Some(0.37);
        compare_series(&model.replay(0).unwrap());
    }

    #[test]
    fn chosen_instants_of_the_deterministic_model() {
        let rep = replay_of(MODEL);
        let tl = Timeline::build(&rep, TransitSetting::Fixed(0.2));
        let (q, p, s) = (1, 2, 3);
        // Items are created at t = 1, 2, 3...; the processor takes 1.5 each.
        assert_eq!(tl.block_content(p, 0.5), 0);
        assert_eq!(tl.block_state(p, 0.5), Some(State::Idle));
        assert_eq!(tl.block_content(p, 1.5), 1);
        assert_eq!(tl.block_state(p, 1.5), Some(State::Processing));
        assert_eq!(tl.block_content(q, 1.5), 0);
        // t = 2.2: item 1 is still being processed (until 2.5), item 2 waits in the queue.
        assert_eq!(tl.block_content(q, 2.2), 1);
        assert_eq!(tl.block_content(p, 2.2), 1);
        // t = 2.6: item 2 took over the processor and the queue is empty again.
        assert_eq!(tl.block_content(q, 2.6), 0);
        assert_eq!(tl.block_content(p, 2.6), 1);
        // The sink destroys what arrives, so it never holds anything.
        assert_eq!(tl.block_content(s, 2.6), 0);
        assert_eq!(tl.block_content(q, 100.0), tl.block_content(q, 20.0));
    }

    #[test]
    fn sink_counts_what_it_received() {
        let rep = replay_of(MODEL);
        let tl = Timeline::build(&rep, TransitSetting::Auto);
        let sink = 3;
        assert_eq!(tl.block_received(sink, 0.0), 0);
        let (mid, end) = (tl.block_received(sink, 10.0), tl.block_received(sink, 20.0));
        assert!(mid > 0 && end > mid);
        assert_eq!(end, rep.report.blocks[sink].input as usize);
        assert_eq!(tl.block_content(sink, 20.0), 0, "a sink holds nothing");
        assert_eq!(tl.block_received(99, 20.0), 0);
    }

    /// The passes on threads give the index of a single pass.
    #[test]
    fn the_parallel_build_is_the_sequential_one() {
        for text in [MODEL, include_str!("../../../examples/agvs.ron")] {
            let rep = replay_of(text);
            let one = Timeline::build_with(
                &rep,
                TransitSetting::Auto,
                false,
                TRANSIT_SAMPLE_RECORDS,
                &rep,
            );
            let par = Timeline::build_with(
                &rep,
                TransitSetting::Auto,
                true,
                TRANSIT_SAMPLE_RECORDS,
                &rep,
            );
            let sorted = |m: &HashMap<usize, Vec<Handoff>>| {
                let mut v: Vec<_> = m.iter().map(|(k, v)| (*k, format!("{v:?}"))).collect();
                v.sort();
                v
            };
            assert_eq!(format!("{:?}", one.items), format!("{:?}", par.items));
            assert_eq!(format!("{:?}", one.blocks), format!("{:?}", par.blocks));
            assert_eq!(one.event_times, par.event_times);
            assert_eq!(one.ids, par.ids);
            assert_eq!(format!("{:?}", one.flights), format!("{:?}", par.flights));
            assert_eq!(sorted(&one.handoffs), sorted(&par.handoffs));
            assert_eq!(one.transit_default, par.transit_default);
            assert_eq!(one.n_travels, par.n_travels);
            assert!(one.item_count() > 0);
        }
    }

    /// The start of a trace has the transits of the whole: the items without gaps take it
    /// from the start of the whole, and each settled item from its own first gaps.
    #[test]
    fn the_start_of_a_trace_has_the_transits_of_the_whole() {
        let rep = replay_of(MODEL);
        let whole = Timeline::build(&rep, TransitSetting::Auto);
        let n = rep.records.len();
        for k in [n / 4, n / 2, n - 1] {
            let start = crate::compose::head(&rep, k);
            let early = Timeline::build_head(&start, &rep, TransitSetting::Auto);
            assert_eq!(early.transit_default, whole.transit_default, "{k}");
            let settled = early.settled_until();
            let mut checked = 0;
            for (a, b) in early.items.iter().zip(&whole.items) {
                if a.created < settled {
                    assert_eq!(a.transit, b.transit, "{k}");
                    checked += 1;
                }
            }
            assert!(checked > 0, "{k}");
        }
        let fixed = Timeline::build(&rep, TransitSetting::Fixed(0.4));
        assert!(fixed.items.iter().all(|it| it.transit == 0.4));
    }

    #[test]
    fn transit_is_bounded_and_ends_at_destination() {
        let rep = replay_of(MODEL);
        let tl = Timeline::build(&rep, TransitSetting::Fixed(0.4));
        // Find the first item that sits in the queue and later moves to the processor.
        let mut seen = false;
        for i in 0..tl.item_count() {
            let track = &tl.items[i];
            for (k, (te, step)) in track.steps.iter().enumerate() {
                let ItemStep::Moved { from, to, .. } = *step else {
                    continue;
                };
                let (from, to) = (&(from as usize), &(to as usize));
                let transit = &tl.transit_of(track, k);
                if let Some(next) = track.steps.get(k + 1) {
                    assert!(
                        te + transit <= next.0 + 1e-12,
                        "transit overlaps next event"
                    );
                }
                if *transit > 0.0 {
                    match tl.item_pos(i, te + transit * 0.5) {
                        ItemPos::Transit {
                            from: f,
                            to: d,
                            progress,
                        } => {
                            assert_eq!((f, d), (*from, *to));
                            assert!((progress - 0.5).abs() < 1e-9);
                        }
                        other => panic!("expected a transit, got {other:?}"),
                    }
                    assert_eq!(tl.item_pos(i, te + transit), ItemPos::At(*to));
                    seen = true;
                }
            }
        }
        assert!(seen);
    }

    #[test]
    fn auto_transit_is_positive_and_clamped() {
        let rep = replay_of(MODEL);
        let tl = Timeline::build(&rep, TransitSetting::Auto);
        let span = tl.last_event_time();
        assert!(tl.transit_default() >= span * 1e-4 - 1e-12);
        assert!(tl.transit_default() <= span / 50.0 + 1e-12);
    }

    #[test]
    fn live_items_match_brute_force_everywhere() {
        let rep = replay_of(MODEL);
        let tl = Timeline::build(&rep, TransitSetting::Auto);
        let mut t = 0.0;
        while t < 21.0 {
            let mut fast = Vec::new();
            tl.live_items(t, &mut fast);
            fast.sort_unstable();
            let slow: Vec<usize> = (0..tl.item_count())
                .filter(|&i| !matches!(tl.item_pos(i, t), ItemPos::NotYet | ItemPos::Gone))
                .collect();
            assert_eq!(fast, slow, "at t={t}");
            t += 0.173;
        }
    }

    #[test]
    fn event_navigation() {
        let rep = replay_of(MODEL);
        let tl = Timeline::build(&rep, TransitSetting::Auto);
        assert_eq!(tl.next_event_time(-1.0), Some(0.0));
        let n = tl.next_event_time(0.0).unwrap();
        assert_eq!(tl.prev_event_time(n), Some(0.0));
        assert_eq!(tl.next_event_time(1e9), None);
        assert_eq!(tl.prev_event_time(0.0), None);
    }

    #[test]
    fn packed_items_are_inside_their_container() {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/montagem_paletes.ron"
        ))
        .unwrap();
        let mut model = Model::parse(&text).unwrap();
        model.run.stop_time = 100.0;
        model.run.warmup = 0.0;
        let rep = model.replay(0).unwrap();
        let tl = Timeline::build(&rep, TransitSetting::Auto);
        let packed = rep
            .records
            .iter()
            .find_map(|r| match r.event {
                TraceEvent::Packed { .. } => Some(r.t),
                _ => None,
            })
            .expect("the example packs items");
        let mut inside = 0;
        let mut live = Vec::new();
        tl.live_items(packed, &mut live);
        for i in live {
            if let ItemPos::Inside(c) = tl.item_pos(i, packed) {
                assert_ne!(c, i);
                inside += 1;
            }
        }
        assert!(inside > 0);
    }

    const CARRIER_MODEL: &str = r#"Model(
        name: "t",
        run: (stop_time: 40.0, seed: 1, replications: 1),
        objects: [
            (name: "src", kind: Source(interarrival: Const(5.0), first_at_zero: true, max_arrivals: 2),
                position: (0.0, 0.0, 0.0), transport: Some("emp")),
            (name: "proc", kind: Processor(process: Const(1.0)), position: (10.0, 0.0, 0.0)),
            (name: "sink", kind: Sink, position: (20.0, 0.0, 0.0)),
            (name: "emp", kind: Transporter(speed: 2.0), position: (0.0, 4.0, 0.0)),
        ],
        connections: [("src", "proc"), ("proc", "sink")],
    )"#;

    #[test]
    fn carrier_moves_along_its_travels_and_carries_items() {
        let rep = replay_of(CARRIER_MODEL);
        let tl = Timeline::build(&rep, TransitSetting::Fixed(0.3));
        let emp = rep.blocks.iter().position(|b| b.name == "emp").unwrap();
        assert!(tl.is_mobile(emp));
        assert_eq!(tl.mobile_count(), 1);
        assert!(tl.travel_count() > 0);
        // Before the first travel it has no trace position.
        assert_eq!(tl.carrier_pos(emp, -1.0), None);
        let (t0, path, duration) = rep
            .records
            .iter()
            .find_map(|r| match &r.event {
                TraceEvent::Travel {
                    carrier,
                    path,
                    duration,
                } if *carrier == emp && *duration > 0.0 => Some((r.t, path.clone(), *duration)),
                _ => None,
            })
            .unwrap();
        let start = tl.carrier_pos(emp, t0).unwrap();
        assert_eq!(start, path[0]);
        let end = tl.carrier_pos(emp, t0 + duration).unwrap();
        assert_eq!(end, *path.last().unwrap());
        // Items moved into/out of the carrier have no visual transit.
        let mut checked = false;
        for r in &rep.records {
            if let TraceEvent::Moved { to, from, .. } = r.event
                && (to == emp || from == emp)
            {
                for i in 0..tl.item_count() {
                    let p = tl.item_pos(i, r.t + 1e-6);
                    assert!(
                        !matches!(p, ItemPos::Transit { from: f, to: d, .. } if f == emp || d == emp),
                        "{p:?}"
                    );
                }
                checked = true;
            }
        }
        assert!(checked, "the example must move items through the carrier");
        // Some item sits inside the carrier at some instant.
        let mut inside = false;
        let mut t = 0.0;
        while t < 40.0 {
            let mut live = Vec::new();
            tl.live_items(t, &mut live);
            inside |= live.iter().any(|&i| tl.item_pos(i, t) == ItemPos::At(emp));
            t += 0.05;
        }
        assert!(inside);
    }

    #[test]
    fn travel_leg_interpolates_by_arc_length() {
        let leg = TravelLeg::new(
            10.0,
            4.0,
            &[[0.0, 0.0, 0.0], [3.0, 0.0, 0.0], [3.0, 1.0, 0.0]],
        )
        .unwrap();
        assert_eq!(leg.at(10.0), [0.0, 0.0, 0.0]);
        assert_eq!(leg.at(13.0), [3.0, 0.0, 0.0]);
        assert_eq!(leg.at(11.0), [1.0, 0.0, 0.0]);
        assert_eq!(leg.at(100.0), [3.0, 1.0, 0.0]);
        assert!(TravelLeg::new(0.0, 1.0, &[]).is_none());
        let still = TravelLeg::new(0.0, 0.0, &[[1.0, 2.0, 3.0]]).unwrap();
        assert_eq!(still.at(5.0), [1.0, 2.0, 3.0]);
    }

    #[test]
    fn token_events_become_a_step_function_per_activity() {
        let mut rep = replay_of(MODEL);
        let at = |t, flow, activity, count| utsim_core::TraceRecord {
            t,
            event: TraceEvent::Tokens {
                flow,
                activity,
                count,
            },
        };
        let n = rep.blocks.len();
        rep.records.push(at(30.0, n, 1, 2));
        rep.records.push(at(40.0, n, 1, 0));
        let tl = Timeline::build(&rep, TransitSetting::Auto);
        assert!(tl.has_tokens());
        assert_eq!(tl.tokens_at(n, 1, 29.9), 0);
        assert_eq!(tl.tokens_at(n, 1, 35.0), 2);
        assert_eq!(tl.tokens_at(n, 1, 40.0), 0);
        assert_eq!(tl.tokens_at(n, 0, 35.0), 0);
    }

    #[test]
    fn fluid_example_levels_match_the_next_trace_sample() {
        // Linear extrapolation from one sample must land on the next sample's level
        // (tanks only), which is what makes the 3D animation continuous.
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/tanques.ron"
        ))
        .unwrap();
        let mut model = Model::parse(&text).unwrap();
        model.run.stop_time = 300.0;
        model.run.warmup = 0.0;
        let rep = model.replay(0).unwrap();
        let net = rep.blocks.iter().position(|b| b.kind == "Fluid").unwrap();
        let tl = Timeline::build(&rep, TransitSetting::Auto);
        assert!(tl.has_fluid());
        // Node 1 is the storage tank (capacity 100, initial level 20).
        let start = tl.fluid_at(net, 1, 0.0, Some(100.0)).unwrap();
        assert_eq!(start.level, 20.0);
        let mut checked = 0;
        let samples: Vec<(f64, f64)> = rep
            .records
            .iter()
            .filter_map(|r| match r.event {
                TraceEvent::Fluid {
                    net: n,
                    node: 1,
                    level,
                    ..
                } if n == net => Some((r.t, level)),
                _ => None,
            })
            .collect();
        for w in samples.windows(2) {
            let ((t0, _), (t1, l1)) = (w[0], w[1]);
            if t1 > t0 {
                // Just before the next sample the extrapolated level approaches it,
                // unless that sample is a jump (a truck unloading), which is the
                // case when the extrapolation stops short of it.
                let before = tl.fluid_at(net, 1, t1 - 1e-9, Some(100.0)).unwrap().level;
                if (before - l1).abs() < 1e-6 {
                    checked += 1;
                }
            }
        }
        assert!(checked > 5, "only {checked} continuous segments");
    }

    #[test]
    fn fluid_levels_interpolate_linearly_and_stay_in_range() {
        let mut rep = replay_of(MODEL);
        let at = |t, node, level, rate| utsim_core::TraceRecord {
            t,
            event: TraceEvent::Fluid {
                net: 9,
                node,
                level,
                rate,
            },
        };
        rep.records.push(at(10.0, 0, 20.0, 2.0));
        rep.records.push(at(20.0, 0, 40.0, -4.0));
        rep.records.push(at(30.0, 0, 0.0, 0.0));
        rep.records.push(at(10.0, 1, 0.0, 1.5));
        rep.records.push(at(10.0, 3, 5.0, -2.0));
        let tl = Timeline::build(&rep, TransitSetting::Auto);
        assert!(tl.has_fluid());
        // Before the first sample nothing is known.
        assert_eq!(tl.fluid_at(9, 0, 9.9, Some(100.0)), None);
        let s = tl.fluid_at(9, 0, 10.0, Some(100.0)).unwrap();
        assert_eq!((s.level, s.rate), (20.0, 2.0));
        // Filling: 20 + 2 * 5.
        assert_eq!(tl.fluid_at(9, 0, 15.0, Some(100.0)).unwrap().level, 30.0);
        // Draining: 40 - 4 * 2.5.
        let s = tl.fluid_at(9, 0, 22.5, Some(100.0)).unwrap();
        assert_eq!((s.level, s.rate), (30.0, -4.0));
        // Never below zero nor above the capacity, even past the next event.
        assert_eq!(tl.fluid_at(9, 0, 100.0, Some(100.0)).unwrap().level, 0.0);
        assert_eq!(tl.fluid_at(9, 0, 29.0, Some(100.0)).unwrap().level, 4.0);
        assert_eq!(tl.fluid_at(9, 3, 100.0, Some(100.0)).unwrap().level, 0.0);
        assert_eq!(tl.fluid_at(9, 1, 1000.0, Some(50.0)).unwrap().level, 50.0);
        assert_eq!(tl.fluid_at(9, 1, 1000.0, None).unwrap().level, 1485.0);
        // Another node or network has its own series.
        assert_eq!(tl.fluid_at(9, 2, 15.0, None), None);
        assert_eq!(tl.fluid_at(8, 0, 15.0, None), None);
    }
}
