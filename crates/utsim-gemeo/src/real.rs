//! The real side of a recording: its observations go through the mapping and the window
//! accumulator, in the order and at the twin times recorded, exactly as the twin processed
//! them in the session. The KPIs of the closed windows are the ones the twin compared
//! with the model.

use std::collections::BTreeMap;

use crate::config::{Counter, Mapping, Measure};
use crate::map::{Mapper, RuleStats, Skip};
use crate::record::{Line, Recording};
use crate::shadow::{Accumulator, ObjectState, WindowKpis};

/// What a recording says about the plant.
#[derive(Clone, Debug, PartialEq)]
pub struct Real {
    /// The closed windows, in order.
    pub windows: Vec<WindowKpis>,
    /// Counts of each mapping rule (received, events, discarded and why).
    pub rules: Vec<RuleStats>,
    /// The observed state of each object at the end.
    pub objects: BTreeMap<String, ObjectState>,
    /// Observations in the recording.
    pub received: u64,
    /// Observations of tags no rule maps.
    pub unmapped: u64,
    /// Twin time reached.
    pub end: f64,
}

impl Real {
    /// The KPI names that appear in some window, sorted.
    pub fn kpis(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .windows
            .iter()
            .flat_map(|w| w.values.keys().cloned())
            .collect();
        v.sort();
        v.dedup();
        v
    }
}

/// Replays the observations of a recording through a mapping.
pub fn replay(recording: &Recording, mapping: &Mapping) -> Real {
    let s = &mapping.shadow;
    let mut acc = Accumulator::new(s.window, s.warmup, &mapping.measures(), None);
    for r in &mapping.tags {
        if r.counter == Counter::Pulse && matches!(r.measure, Measure::Inputs | Measure::Outputs) {
            acc.baseline(&r.object, r.measure, s.warmup);
        }
    }
    let mut mapper = Mapper::new(&mapping.tags);
    let (mut received, mut unmapped) = (0, 0);
    let mut end = None;
    for line in &recording.lines {
        match line {
            Line::Obs(obs) => {
                received += 1;
                // The rule index is recorded (an anonymised tag no longer matches its rule).
                let rule = obs
                    .rule
                    .filter(|r| *r < mapping.tags.len())
                    .or_else(|| mapper.rule_for(&obs.source, &obs.tag));
                match rule {
                    Some(r) => match mapper.apply(r, obs) {
                        Ok(e) => acc.apply(&e),
                        Err(Skip::Baseline) => {
                            let rule = &mapping.tags[r];
                            acc.advance(obs.t);
                            acc.baseline(&rule.object, rule.measure, obs.t);
                        }
                        Err(_) => acc.advance(obs.t),
                    },
                    None => {
                        unmapped += 1;
                        acc.advance(obs.t);
                    }
                }
            }
            Line::End { t } => end = Some(*t),
            Line::Forecast { .. } | Line::Other => {}
        }
    }
    if let Some(t) = end {
        acc.advance(t.max(acc.now()));
    }
    Real {
        windows: acc.closed().to_vec(),
        rules: mapper.stats.clone(),
        objects: acc.objects(),
        received,
        unmapped,
        end: acc.now().max(0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::obs::{Observation, Quality, Value};

    fn obs(t: f64, tag: &str, value: Value, rule: Option<usize>) -> Line {
        Line::Obs(Observation {
            t,
            wall_ms: 0,
            source: "s".into(),
            seq: 0,
            tag: tag.into(),
            value,
            quality: Quality::Good,
            rule,
        })
    }

    #[test]
    fn windows_of_a_recording_by_hand() {
        let mapping = Mapping::parse(
            r#"Twin(model: "m.ron", tags: [
                (source: "s", tag: "saidas", object: "m", measure: Outputs),
                (source: "s", tag: "estado", object: "m", measure: State),
                (source: "s", tag: "fila", object: "f", measure: Content),
            ], shadow: (window: 10.0))"#,
        )
        .unwrap();
        let num = Value::Num;
        let text = |s: &str| Value::Text(s.into());
        let recording = Recording {
            session: "x".into(),
            header: None,
            hash: String::new(),
            truncated: false,
            lines: vec![
                obs(0.0, "saidas", num(100.0), Some(0)),
                obs(0.0, "estado", text("processing"), Some(1)),
                obs(0.0, "fila", num(2.0), Some(2)),
                obs(4.0, "fila", num(4.0), Some(2)),
                obs(5.0, "saidas", num(101.0), Some(0)),
                obs(6.0, "estado", text("idle"), Some(1)),
                // Found by source and tag when the rule index is missing.
                obs(12.0, "saidas", num(103.0), None),
                obs(13.0, "temperatura", num(71.5), None),
                Line::Forecast {
                    t: 14.0,
                    on_request: true,
                },
                Line::End { t: 20.0 },
            ],
        };
        let r = replay(&recording, &mapping);
        assert_eq!((r.received, r.unmapped, r.end), (8, 1, 20.0));
        assert_eq!(r.windows.len(), 2);
        let w = &r.windows[0].values;
        assert_eq!(w["m.vazao"], 1.0);
        assert!((w["m.utilizacao"] - 0.6).abs() < 1e-12);
        assert!((w["f.wip"] - 3.2).abs() < 1e-12);
        assert_eq!(r.windows[1].values["m.vazao"], 2.0);
        assert_eq!(r.windows[1].values["f.wip"], 4.0);
        assert_eq!(r.kpis(), ["f.wip", "m.quebra", "m.utilizacao", "m.vazao"]);
        assert_eq!(r.rules[0].recebidas, 3);
        assert_eq!(r.rules[0].eventos, 2);
        assert_eq!(r.objects["f"].conteudo, Some(4.0));
        assert_eq!(r.objects["m"].saidas, 3.0);
    }
}
