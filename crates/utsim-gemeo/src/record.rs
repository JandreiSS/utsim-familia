//! The recording of a twin session and its reader.
//!
//! `utsim gemeo --gravar pasta` creates `pasta/sessao-AAAAMMDD-HHMMSS/` with:
//! - `sessao.json`: the `.gemeo.ron` text, the model path and hash, the start;
//! - `observacoes-AAAAMMDD.jsonl`: one JSON object per line, one file per day (UTC):
//!   `{"tipo":"obs","t":…,"ts":…,"fonte":…,"seq":…,"tag":…,"valor":…,"qualidade":…,"regra":…}`
//!   `{"tipo":"previsao","t":…,"pedido":…}` where a forecast was taken
//!   and, on a clean end, `{"tipo":"fim","t":…}`.
//!
//! People are already anonymised in the files (tags and texts become `pessoa-…`
//! nicknames that cannot be reversed), so a reader never sees a name.
//!
//! [`Recording::open`] reads a session folder, the most recent session of a folder of
//! sessions, or a lone `.jsonl` file (no header then). A session still being written
//! reads too: a last line cut in the middle is left out.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::Error;
use crate::config::Mapping;
use crate::obs::Observation;

/// File name of the session header.
pub const HEADER: &str = "sessao.json";
/// Prefix of the observation files (`observacoes-AAAAMMDD.jsonl`).
pub const PREFIX: &str = "observacoes-";
/// Prefix of the session folders (`sessao-AAAAMMDD-HHMMSS`).
pub const SESSION_PREFIX: &str = "sessao-";

/// Header of a recording.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionHeader {
    pub formato: u32,
    /// Wall clock at the start, milliseconds since 1970.
    pub inicio_ms: u64,
    /// Text of the `.gemeo.ron` file.
    pub config: String,
    /// Model file as given on the command line.
    pub modelo: String,
    pub hash_modelo: String,
    pub anonimizado: bool,
    pub retencao_dias: u32,
}

impl SessionHeader {
    /// The mapping and the shadow settings of the session.
    pub fn mapping(&self) -> Result<Mapping, Error> {
        Mapping::parse(&self.config)
    }
}

/// One line of a recording.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo")]
pub enum Line {
    #[serde(rename = "obs")]
    Obs(Observation),
    #[serde(rename = "fim")]
    End { t: f64 },
    /// A forecast was taken from the observed state at twin time `t` (scheduled, or on
    /// request): the replay takes it at the same point of the sequence.
    #[serde(rename = "previsao")]
    Forecast {
        t: f64,
        #[serde(default, rename = "pedido")]
        on_request: bool,
    },
    /// A kind of line this version does not know (written by a newer twin): skipped.
    #[serde(other, rename = "outro")]
    Other,
}

/// A recording read back.
#[derive(Clone, Debug, PartialEq)]
pub struct Recording {
    /// The session folder (or the `.jsonl` file).
    pub session: PathBuf,
    /// The session header; `None` for a lone `.jsonl` file.
    pub header: Option<SessionHeader>,
    pub lines: Vec<Line>,
    /// SHA-256 (hex) of the observation files, in the order read.
    pub hash: String,
    /// A last line cut in the middle was left out (a session still being written).
    pub truncated: bool,
}

/// Civil date `(year, month, day)` of a day count since 1970-01-01 (H. Hinnant).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// `AAAAMMDD` of a wall time in milliseconds since 1970 (UTC): the day in the name of an
/// observation file.
pub fn day_stamp(ms: u64) -> String {
    let (y, m, d) = civil((ms / 86_400_000) as i64);
    format!("{y:04}{m:02}{d:02}")
}

/// `AAAA-MM-DD HH:MM:SS` of a wall time in milliseconds since 1970 (UTC), to show the
/// `ts` of an observation.
pub fn date_time(ms: u64) -> String {
    let (y, m, d) = civil((ms / 86_400_000) as i64);
    let s = (ms / 1000) % 86_400;
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}",
        s / 3600,
        (s / 60) % 60,
        s % 60
    )
}

fn io(path: &Path, e: impl std::fmt::Display) -> Error {
    Error::Io(path.display().to_string(), e.to_string())
}

/// The session folders of a folder of recordings, oldest first (the folder itself when it
/// is a session).
pub fn sessions(path: &Path) -> Result<Vec<PathBuf>, Error> {
    if path.join(HEADER).is_file() {
        return Ok(vec![path.to_path_buf()]);
    }
    let mut v: Vec<PathBuf> = fs::read_dir(path)
        .map_err(|e| io(path, e))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join(HEADER).is_file())
        .collect();
    v.sort();
    Ok(v)
}

/// The observation files of a session folder, in day order.
fn day_files(session: &Path) -> Result<Vec<PathBuf>, Error> {
    let mut files: Vec<PathBuf> = fs::read_dir(session)
        .map_err(|e| io(session, e))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(PREFIX) && n.ends_with(".jsonl"))
        })
        .collect();
    files.sort();
    Ok(files)
}

impl Recording {
    /// Opens a session folder, the most recent session of a recording folder, or a lone
    /// `.jsonl` file.
    pub fn open(path: &Path) -> Result<Recording, Error> {
        if path.is_file() {
            return Recording::read(path.to_path_buf(), None, &[path.to_path_buf()]);
        }
        let session = sessions(path)?
            .pop()
            .ok_or_else(|| Error::NoRecording(path.display().to_string()))?;
        let head = session.join(HEADER);
        let text = fs::read_to_string(&head).map_err(|e| io(&head, e))?;
        let header: SessionHeader = serde_json::from_str(&text)
            .map_err(|e| Error::Header(head.display().to_string(), e.to_string()))?;
        let files = day_files(&session)?;
        Recording::read(session, Some(header), &files)
    }

    fn read(
        session: PathBuf,
        header: Option<SessionHeader>,
        files: &[PathBuf],
    ) -> Result<Recording, Error> {
        let mut lines = Vec::new();
        let mut hasher = Sha256::new();
        let mut truncated = false;
        for (k, f) in files.iter().enumerate() {
            let bytes = fs::read(f).map_err(|e| io(f, e))?;
            hasher.update(&bytes);
            let text = String::from_utf8_lossy(&bytes);
            let rows: Vec<(usize, &str)> = text
                .lines()
                .enumerate()
                .filter(|(_, l)| !l.trim().is_empty())
                .collect();
            for (j, (i, l)) in rows.iter().enumerate() {
                match serde_json::from_str::<Line>(l) {
                    Ok(Line::Other) => {}
                    Ok(line) => lines.push(line),
                    // The writer may be in the middle of the last line of the last file.
                    Err(_) if k + 1 == files.len() && j + 1 == rows.len() => truncated = true,
                    Err(e) => {
                        return Err(Error::Line {
                            file: f.display().to_string(),
                            line: i + 1,
                            message: e.to_string(),
                        });
                    }
                }
            }
        }
        let hash = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Ok(Recording {
            session,
            header,
            lines,
            hash,
            truncated,
        })
    }

    /// The observations, in the order recorded.
    pub fn observations(&self) -> impl Iterator<Item = &Observation> {
        self.lines.iter().filter_map(|l| match l {
            Line::Obs(o) => Some(o),
            _ => None,
        })
    }

    /// The mapping of the session ([`Error::NoMapping`] without a header).
    pub fn mapping(&self) -> Result<Mapping, Error> {
        self.header.as_ref().ok_or(Error::NoMapping)?.mapping()
    }

    /// Twin time of the clean end of the session (its `fim` line), when there is one.
    pub fn end(&self) -> Option<f64> {
        self.lines.iter().rev().find_map(|l| match l {
            Line::End { t } => Some(*t),
            _ => None,
        })
    }
}

/// Writes a session folder `root/name` with the header and one observation file (`day`
/// is its `AAAAMMDD`). For examples and tests: the live twin has its own writer, with
/// anonymisation and retention. Returns the session folder.
pub fn write_session(
    root: &Path,
    name: &str,
    header: &SessionHeader,
    day: &str,
    lines: &[Line],
) -> Result<PathBuf, Error> {
    let session = root.join(name);
    fs::create_dir_all(&session).map_err(|e| io(&session, e))?;
    let head = session.join(HEADER);
    let text = serde_json::to_string_pretty(header).map_err(|e| io(&head, e))?;
    fs::write(&head, text).map_err(|e| io(&head, e))?;
    let file = session.join(format!("{PREFIX}{day}.jsonl"));
    let mut out = String::new();
    for l in lines {
        out.push_str(&serde_json::to_string(l).map_err(|e| io(&file, e))?);
        out.push('\n');
    }
    fs::write(&file, out).map_err(|e| io(&file, e))?;
    Ok(session)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::obs::{Quality, Value};

    fn header() -> SessionHeader {
        SessionHeader {
            formato: 1,
            inicio_ms: 0,
            config: r#"Twin(model: "m.ron", tags: [(source: "s", tag: "a", object: "o", measure: Content)])"#
                .into(),
            modelo: "m.ron".into(),
            hash_modelo: "fnv64:0".into(),
            anonimizado: true,
            retencao_dias: 30,
        }
    }

    fn obs(t: f64, v: f64) -> Line {
        Line::Obs(Observation {
            t,
            wall_ms: 5,
            source: "s".into(),
            seq: 1,
            tag: "a".into(),
            value: Value::Num(v),
            quality: Quality::Good,
            rule: Some(0),
        })
    }

    #[test]
    fn dates() {
        assert_eq!(day_stamp(0), "19700101");
        // 2026-11-03 00:00 UTC is day 20760.
        assert_eq!(day_stamp(20_760 * 86_400_000), "20261103");
        assert_eq!(
            date_time(20_760 * 86_400_000 + 3_723_000),
            "2026-11-03 01:02:03"
        );
        assert_eq!(date_time(19_782 * 86_400_000 + 5), "2024-02-29 00:00:00");
    }

    #[test]
    fn lines_as_the_twin_writes_them() {
        let text = r#"{"tipo":"obs","t":812.4,"ts":1793691460123,"fonte":"clp","seq":881,"tag":"UTSim/linha/fila/Conteudo","valor":4.0,"qualidade":"Good","regra":2}"#;
        let Line::Obs(o) = serde_json::from_str::<Line>(text).unwrap() else {
            panic!()
        };
        assert_eq!(
            (o.t, o.wall_ms, o.seq, o.rule),
            (812.4, 1793691460123, 881, Some(2))
        );
        assert_eq!(o.value, Value::Num(4.0));
        assert_eq!(
            serde_json::to_string(&Line::Obs(o)).unwrap(),
            text,
            "o que se lê grava igual"
        );
        assert_eq!(
            serde_json::from_str::<Line>(r#"{"tipo":"fim","t":2400.0}"#).unwrap(),
            Line::End { t: 2400.0 }
        );
        assert_eq!(
            serde_json::from_str::<Line>(r#"{"tipo":"previsao","t":3.0}"#).unwrap(),
            Line::Forecast {
                t: 3.0,
                on_request: false
            }
        );
        assert_eq!(
            serde_json::from_str::<Line>(r#"{"tipo":"calibracao","t":3.0,"x":[1]}"#).unwrap(),
            Line::Other
        );
    }

    #[test]
    fn opens_the_latest_session_and_hashes_the_files() {
        let dir = tempfile::tempdir().unwrap();
        let lines = [obs(1.0, 2.0), obs(2.0, 3.0), Line::End { t: 9.0 }];
        write_session(
            dir.path(),
            "sessao-20261101-080000",
            &header(),
            "20261101",
            &lines[..1],
        )
        .unwrap();
        let s = write_session(
            dir.path(),
            "sessao-20261102-080000",
            &header(),
            "20261102",
            &lines,
        )
        .unwrap();
        let r = Recording::open(dir.path()).unwrap();
        assert_eq!(r.session, s);
        assert_eq!(r.lines, lines);
        assert_eq!(r.end(), Some(9.0));
        assert_eq!(r.observations().count(), 2);
        assert_eq!(r.hash.len(), 64);
        assert!(!r.truncated);
        assert_eq!(r.mapping().unwrap().tags[0].object, "o");
        // The session folder itself, and the lone file (no header, no mapping).
        assert_eq!(Recording::open(&s).unwrap(), r);
        let lone = Recording::open(&s.join("observacoes-20261102.jsonl")).unwrap();
        assert_eq!((lone.lines.len(), &lone.hash), (3, &r.hash));
        assert_eq!(lone.mapping(), Err(Error::NoMapping));
        assert_eq!(sessions(dir.path()).unwrap().len(), 2);
    }

    #[test]
    fn a_cut_last_line_is_left_out_and_a_bad_line_in_the_middle_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let s = write_session(
            dir.path(),
            "sessao-x",
            &header(),
            "20261102",
            &[obs(1.0, 2.0)],
        )
        .unwrap();
        let f = s.join("observacoes-20261102.jsonl");
        let good = fs::read_to_string(&f).unwrap();
        fs::write(&f, format!("{good}{}", r#"{"tipo":"obs","t":2.0,"ts"#)).unwrap();
        let r = Recording::open(&s).unwrap();
        assert!(r.truncated);
        assert_eq!(r.lines.len(), 1);
        fs::write(&f, format!("{{nada\n{good}")).unwrap();
        assert!(matches!(
            Recording::open(&s),
            Err(Error::Line { line: 1, .. })
        ));
        assert!(matches!(
            Recording::open(&dir.path().join("vazia")),
            Err(Error::Io(..))
        ));
        fs::create_dir(dir.path().join("vazia")).unwrap();
        assert!(matches!(
            Recording::open(&dir.path().join("vazia")),
            Err(Error::NoRecording(_))
        ));
    }
}
