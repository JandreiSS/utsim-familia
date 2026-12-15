//! A synthetic factory: a UTSim model plays the real plant and "publishes" what the
//! mapping listens to, so a recording can be made without a plant and without network.
//! For examples, lessons and tests (the live twin has `utsim emular` for the same role
//! over OPC UA).
//!
//! Every `dt`, each mapping rule reads its measure of its object from the running model
//! (content, state name, total of inputs or outputs) and an observation is produced when
//! the value changed, with the rule index, as the twin would record it.

use utsim_core::Step;
use utsim_model::Model;

use crate::Error;
use crate::config::{Mapping, Measure};
use crate::obs::{Observation, Quality, Value};
use crate::record::Line;

/// The lines of a recording of `plant` (replication `replication`) read through `mapping`
/// every `dt` from twin time 0 to `until`, closed by its `fim` line. `start_ms` is the
/// wall clock of twin time 0 and one time unit lasts one second (information only).
///
/// Position rules are skipped. The plant should have no warm-up (its statistics would be
/// reset in the middle, which the twin reads as a counter reset).
pub fn record(
    plant: &Model,
    mapping: &Mapping,
    replication: u32,
    until: f64,
    dt: f64,
    start_ms: u64,
) -> Result<Vec<Line>, Error> {
    let mut sim = plant.build(replication);
    sim.begin().map_err(|e| Error::Simulation(e.to_string()))?;
    let index: Vec<Option<usize>> = {
        let status = sim.block_status();
        mapping
            .tags
            .iter()
            .map(|r| {
                if matches!(
                    r.measure,
                    Measure::Position | Measure::Scrap | Measure::Rework | Measure::Characteristic
                ) {
                    return Ok(None);
                }
                status
                    .iter()
                    .position(|(n, _, _)| *n == r.object)
                    .map(Some)
                    .ok_or_else(|| Error::UnknownObject(r.object.clone()))
            })
            .collect::<Result<_, _>>()?
    };
    let mut last: Vec<Option<Value>> = vec![None; mapping.tags.len()];
    let mut lines = Vec::new();
    let mut seq = 0u64;
    let steps = if dt > 0.0 && until >= 0.0 {
        (until / dt).floor() as usize
    } else {
        0
    };
    for k in 0..=steps {
        let t = k as f64 * dt;
        if let Step::Decision(_) = sim
            .run_until(t)
            .map_err(|e| Error::Simulation(e.to_string()))?
        {
            return Err(Error::ExternalDecisions);
        }
        let status = sim.block_status();
        let report = sim.report();
        for (rule, r) in mapping.tags.iter().enumerate() {
            let Some(i) = index[rule] else { continue };
            let (_, state, content) = &status[i];
            let value = match r.measure {
                Measure::Content => Value::Num(*content as f64),
                Measure::State => match state {
                    Some(s) => Value::Text(s.name().to_string()),
                    None => continue,
                },
                Measure::Inputs | Measure::Outputs => {
                    let total = report.block(&r.object).map_or(0, |b| {
                        if r.measure == Measure::Inputs {
                            b.input
                        } else {
                            b.output
                        }
                    });
                    Value::Num(total as f64)
                }
                Measure::Position | Measure::Scrap | Measure::Rework | Measure::Characteristic => {
                    continue;
                }
            };
            if last[rule].as_ref() == Some(&value) {
                continue;
            }
            last[rule] = Some(value.clone());
            lines.push(Line::Obs(Observation {
                t,
                wall_ms: start_ms + (t * 1000.0) as u64,
                source: r.source.clone(),
                seq,
                tag: r.tag.clone(),
                value,
                quality: Quality::Good,
                rule: Some(rule),
            }));
            seq += 1;
        }
    }
    lines.push(Line::End { t: until });
    Ok(lines)
}
