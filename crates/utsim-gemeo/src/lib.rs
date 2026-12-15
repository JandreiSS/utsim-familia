//! Data of the digital twin of a UTSim model, without network and without clock: what an
//! app needs to study a recording of the twin next to the model.
//!
//! ```text
//!  recording (sessao.json + observacoes-AAAAMMDD.jsonl)        model (.ron)
//!         |  [record]  the format and its reader                   |
//!         v                                                        v
//!  observations --[config, map]--> events --[shadow]--> KPIs per window, real
//!                                                 [simdist] KPIs per window, simulated
//! ```
//!
//! - [`obs`], [`record`]: an observation as the twin writes it, the session header, the
//!   lines of a recording and [`record::Recording::open`];
//! - [`config`]: the mapping and the shadow settings of the `.gemeo.ron` text stored in
//!   the session header (the connections, the clock and the forecast are skipped);
//! - [`map`]: an observation of a tag becomes an event on a model object (scale, unit,
//!   offset, counters, state codes, dead band, debounce, range, JSON fields);
//! - [`shadow`]: the observed state and the KPIs of each time window;
//! - [`real`]: the windows of a recording, as the twin computed them in the session;
//! - [`simdist`]: the same KPIs from replications of the model, read like a sensor would
//!   read it and cut in the same windows;
//! - [`production`]: the items each object produced, scrapped and sent to rework, by day
//!   (the counters `Outputs`, `Scrap` and `Rework`), for the quality apps;
//! - [`panel`]: the report of a running twin (closed windows, what the model expects,
//!   alerts), as its local panel serves it;
//! - [`validation`]: real against simulated for one KPI (difference of the means with
//!   the autocorrelation of the windows, Kolmogorov-Smirnov, precision);
//! - [`synthetic`]: a model plays the plant and gives the lines of a recording (examples,
//!   lessons and tests).
//!
//! The live twin (the connectors to the plant, the alerts, the forecast and the writer of
//! the recordings) lives in the simulator; nothing here opens a connection. See the manual
//! page "Gêmeo digital (sombra e previsão)".

pub mod config;
pub mod map;
pub mod measurements;
pub mod obs;
pub mod panel;
pub mod production;
pub mod real;
pub mod record;
pub mod shadow;
pub mod simdist;
pub mod synthetic;
pub mod validation;

pub use config::{Mapping, model_hash};
pub use measurements::{Measurement, Measurements, measurements};
pub use production::{DayCount, production};
pub use real::{Real, replay};
pub use record::Recording;

/// What can go wrong reading a recording or simulating its model. The messages are in
/// Portuguese; an app with other languages matches on the variant.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum Error {
    /// A file or folder could not be read: the path and the system message.
    #[error("{0}: {1}")]
    Io(String, String),
    /// No session (`sessao.json`) in the folder.
    #[error("{0}: nenhuma gravação do gêmeo (sessao.json) encontrada")]
    NoRecording(String),
    /// `sessao.json` is not a session header.
    #[error("{0}: {1}")]
    Header(String, String),
    /// A line of an observation file is not a recording line.
    #[error("{file}, linha {line}: {message}")]
    Line {
        file: String,
        line: usize,
        message: String,
    },
    /// The recording has no session header, so no mapping (a lone `.jsonl` file).
    #[error("a gravação não tem o arquivo do gêmeo (sessao.json): sem mapeamento não há KPIs")]
    NoMapping,
    /// The `.gemeo.ron` text does not parse.
    #[error("erro de sintaxe no arquivo do gêmeo: {0}")]
    Mapping(String),
    /// A mapped object is not in the model.
    #[error("o objeto '{0}' não existe no modelo")]
    UnknownObject(String),
    /// The model run is shorter than one window.
    #[error("a rodada do modelo não cabe numa janela de {window} (de {origin} a {stop})")]
    WindowTooLong { window: f64, origin: f64, stop: f64 },
    /// The model waits for decisions of an external agent.
    #[error("o modelo pede decisões externas (agente); o gêmeo não suporta")]
    ExternalDecisions,
    /// The simulation stopped with an error.
    #[error("{0}")]
    Simulation(String),
    /// The text is not the report of a twin panel.
    #[error("a resposta não é do painel do gêmeo: {0}")]
    Panel(String),
}
