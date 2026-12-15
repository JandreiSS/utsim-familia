//! The measurements of quality characteristics read from a recording: each good reading of
//! a rule with [`Measure::Characteristic`] is one measured part, with the object, the
//! characteristic named in the rule, the wall clock of the reading and the value converted
//! as the rule says (scale, offset, `[min, max]`). The quality apps turn them into
//! subgroups of the control plan line of the object and characteristic.

use crate::config::{Mapping, Measure};
use crate::map::{EventKind, Mapper, Skip};
use crate::record::{Line, Recording};

/// One measured value.
#[derive(Clone, Debug, PartialEq)]
pub struct Measurement {
    pub object: String,
    pub characteristic: String,
    /// Wall clock of the reading (ms since 1970, UTC).
    pub wall_ms: u64,
    pub value: f64,
}

/// The measurements of a recording, and the readings left out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measurements {
    /// In the order recorded.
    pub values: Vec<Measurement>,
    /// Readings of bad quality, not a number or outside `[min, max]`.
    pub left_out: usize,
}

/// The measurements of every characteristic rule of `mapping` found in `recording`. A rule
/// without `characteristic` is measured under the name of its tag.
pub fn measurements(recording: &Recording, mapping: &Mapping) -> Measurements {
    let mut mapper = Mapper::new(&mapping.tags);
    let mut out = Measurements::default();
    for line in &recording.lines {
        let Line::Obs(obs) = line else { continue };
        let rule = obs
            .rule
            .filter(|r| *r < mapping.tags.len())
            .or_else(|| mapper.rule_for(&obs.source, &obs.tag));
        let Some(r) = rule else { continue };
        let tm = &mapping.tags[r];
        if tm.measure != Measure::Characteristic {
            continue;
        }
        match mapper.apply(r, obs) {
            Ok(e) => {
                let EventKind::Measurement(value) = e.kind else {
                    continue;
                };
                out.values.push(Measurement {
                    object: e.object,
                    characteristic: tm.characteristic.clone().unwrap_or_else(|| tm.tag.clone()),
                    wall_ms: obs.wall_ms,
                    value,
                });
            }
            Err(Skip::NoChange | Skip::Baseline) => {}
            Err(_) => out.left_out += 1,
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::obs::{Observation, Quality, Value};

    fn obs(ms: u64, tag: &str, value: Value, quality: Quality) -> Line {
        Line::Obs(Observation {
            t: ms as f64 / 1000.0,
            wall_ms: ms,
            source: "s".into(),
            seq: 0,
            tag: tag.into(),
            value,
            quality,
            rule: None,
        })
    }

    #[test]
    fn each_good_reading_is_a_measurement() {
        let mapping = Mapping::parse(
            r#"Twin(model: "m.ron", tags: [
                (source: "s", tag: "torno/diam", objeto: "torno", medida: Caracteristica,
                 caracteristica: "Diâmetro", escala: 0.001, min: 49.0, max: 51.0),
                (source: "s", tag: "torno/peso", object: "torno", measure: Characteristic),
                (source: "s", tag: "torno/saidas", object: "torno", measure: Outputs),
            ])"#,
        )
        .unwrap();
        assert_eq!(mapping.tags[0].characteristic.as_deref(), Some("Diâmetro"));
        let n = |v: f64| Value::Num(v);
        let rec = Recording {
            session: "s".into(),
            header: None,
            lines: vec![
                obs(1000, "torno/diam", n(50_010.0), Quality::Good),
                obs(2000, "torno/diam", n(50_010.0), Quality::Good), // same value, another part
                obs(3000, "torno/diam", n(49_990.0), Quality::Bad),
                obs(4000, "torno/diam", n(60_000.0), Quality::Good), // outside [min, max]
                obs(5000, "torno/diam", Value::Text("x".into()), Quality::Good),
                obs(
                    6000,
                    "torno/peso",
                    Value::Text("{\"valor\": 1.25}".into()),
                    Quality::Good,
                ),
                obs(7000, "torno/saidas", n(10.0), Quality::Good),
            ],
            hash: String::new(),
            truncated: false,
        };
        let m = measurements(&rec, &mapping);
        assert_eq!(m.left_out, 3);
        let v: Vec<_> = m
            .values
            .iter()
            .map(|x| {
                (
                    x.characteristic.as_str(),
                    x.wall_ms,
                    (x.value * 1000.0).round(),
                )
            })
            .collect();
        assert_eq!(
            v,
            [
                ("Diâmetro", 1000, 50_010.0),
                ("Diâmetro", 2000, 50_010.0),
                ("torno/peso", 6000, 1250.0)
            ]
        );
        assert!(m.values.iter().all(|x| x.object == "torno"));
        // The shadow leaves the measurements out.
        assert_eq!(
            mapping.measures(),
            [("torno".to_string(), Measure::Outputs)]
        );
        // Written back with the English names, read again the same.
        let texto = ron::to_string(&mapping).unwrap();
        assert!(texto.contains("Characteristic") && texto.contains("characteristic"));
        assert_eq!(Mapping::parse(&texto).unwrap(), mapping);
    }
}
