//! The production of each model object read from a recording, by day: the items that left
//! it (`Outputs`), the ones scrapped there (`Scrap`) and the ones sent to rework
//! (`Rework`), with the counters converted as the shadow converts them (scale, totals,
//! wrap-around, pulses). The day is the UTC date of the reading's wall clock, the same
//! day as the name of the observation file.

use std::collections::BTreeMap;

use crate::config::{Mapping, Measure};
use crate::map::Mapper;
use crate::record::{Line, Recording, date_time};

/// What an object produced in a day.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DayCount {
    pub object: String,
    /// `AAAA-MM-DD` (UTC).
    pub day: String,
    /// Items that left the object, good and bad.
    pub outputs: f64,
    pub scrap: f64,
    pub rework: f64,
}

/// The counts of a recording, by object and day (in object then day order). Objects
/// without any production counter mapped are left out; a day appears once one of its
/// counters moved.
pub fn production(recording: &Recording, mapping: &Mapping) -> Vec<DayCount> {
    let mut mapper = Mapper::new(&mapping.tags);
    let mut by: BTreeMap<(String, String), DayCount> = BTreeMap::new();
    for line in &recording.lines {
        let Line::Obs(obs) = line else { continue };
        let rule = obs
            .rule
            .filter(|r| *r < mapping.tags.len())
            .or_else(|| mapper.rule_for(&obs.source, &obs.tag));
        let Some(r) = rule else { continue };
        let measure = mapping.tags[r].measure;
        if !matches!(measure, Measure::Outputs | Measure::Scrap | Measure::Rework) {
            continue;
        }
        let Ok(e) = mapper.apply(r, obs) else {
            continue;
        };
        let crate::map::EventKind::Count { delta, .. } = e.kind else {
            continue;
        };
        let day = date_time(obs.wall_ms)[..10].to_string();
        let c = by
            .entry((e.object.clone(), day.clone()))
            .or_insert_with(|| DayCount {
                object: e.object.clone(),
                day,
                ..DayCount::default()
            });
        match measure {
            Measure::Outputs => c.outputs += delta,
            Measure::Scrap => c.scrap += delta,
            _ => c.rework += delta,
        }
    }
    by.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::obs::{Observation, Quality, Value};

    const DIA: u64 = 86_400_000;

    fn obs(ms: u64, tag: &str, v: f64) -> Line {
        Line::Obs(Observation {
            t: ms as f64 / 1000.0,
            wall_ms: ms,
            source: "s".into(),
            seq: 0,
            tag: tag.into(),
            value: Value::Num(v),
            quality: Quality::Good,
            rule: None,
        })
    }

    #[test]
    fn outputs_scrap_and_rework_by_day() {
        let mapping = Mapping::parse(
            r#"Twin(model: "m.ron", tags: [
                (source: "s", tag: "saidas", object: "torno", measure: Outputs),
                (source: "s", tag: "refugo", object: "torno", measure: Refugo, contador: Pulso),
                (source: "s", tag: "retrabalho", object: "torno", measure: Retrabalho),
                (source: "s", tag: "fila", object: "torno", measure: Content),
            ])"#,
        )
        .unwrap();
        // 2026-12-01 and 2026-12-02 (UTC).
        let d1 = 20_788 * DIA;
        let d2 = d1 + DIA;
        let rec = Recording {
            session: "s".into(),
            header: None,
            lines: vec![
                obs(d1, "saidas", 100.0), // baseline of the total
                obs(d1 + 10, "saidas", 140.0),
                obs(d1 + 20, "refugo", 1.0),
                obs(d1 + 30, "refugo", 1.0),
                obs(d1 + 40, "retrabalho", 5.0), // baseline
                obs(d1 + 50, "retrabalho", 8.0),
                obs(d1 + 60, "fila", 3.0),
                obs(d2, "saidas", 10.0), // reset of the counter
                obs(d2 + 10, "refugo", 1.0),
            ],
            hash: String::new(),
            truncated: false,
        };
        let v = production(&rec, &mapping);
        assert_eq!(v.len(), 2);
        assert_eq!(
            (v[0].day.as_str(), v[0].outputs, v[0].scrap, v[0].rework),
            ("2026-12-01", 40.0, 2.0, 3.0)
        );
        assert_eq!(
            (v[1].day.as_str(), v[1].outputs, v[1].scrap, v[1].rework),
            ("2026-12-02", 10.0, 1.0, 0.0)
        );
        assert_eq!(v[1].object, "torno");
        // The shadow leaves scrap and rework out.
        assert_eq!(
            mapping.measures(),
            [
                ("torno".to_string(), Measure::Outputs),
                ("torno".to_string(), Measure::Content)
            ]
        );
    }
}
