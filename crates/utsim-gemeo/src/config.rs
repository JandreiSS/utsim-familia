//! The part of the `.gemeo.ron` file that turns readings into KPIs: the mapping sensor →
//! object and the shadow settings (windows, warm-up, replications).
//!
//! The file has more sections (connections to the plant, the clock, the recording and the
//! forecast settings): they belong to the live twin and are skipped here, so a recording
//! made with any of them reads the same.
//!
//! ```text
//! Twin(
//!     model: "linha.ron",
//!     tags: [
//!         (source: "clp", tag: "UTSim/linha/maquina/Saidas", object: "maquina", measure: Outputs),
//!         (source: "clp", tag: "UTSim/linha/maquina/Estado", object: "maquina", measure: State),
//!         (source: "uns", tag: "fabrica/fila/qtd", object: "fila", measure: Content, deadband: 0.5),
//!     ],
//!     shadow: (window: 600.0, replications: 20),
//! )
//! ```
//!
//! Field names are in English, with Portuguese aliases (`modelo`, `mapeamento`, `sombra`,
//! `objeto`, `medida`, ...), as in the model and the state files.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Error;

/// The mapping and the shadow settings of a `.gemeo.ron` file. The other fields of the
/// file are ignored.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename = "Twin")]
pub struct Mapping {
    /// Model file, relative to the `.gemeo.ron` file.
    #[serde(alias = "modelo")]
    pub model: String,
    /// Hash of the model text when the mapping was written ([`model_hash`]).
    #[serde(
        default,
        alias = "hash_modelo",
        skip_serializing_if = "Option::is_none"
    )]
    pub model_hash: Option<String>,
    #[serde(default, alias = "mapeamento")]
    pub tags: Vec<TagMap>,
    #[serde(default, alias = "sombra")]
    pub shadow: ShadowSettings,
}

fn one() -> f64 {
    1.0
}

/// What a tag measures on its object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Measure {
    /// Count of items that entered.
    #[serde(alias = "Entradas")]
    Inputs,
    /// Count of items that left.
    #[serde(alias = "Saidas")]
    Outputs,
    /// State code (running, stopped, broken down).
    #[serde(alias = "Estado")]
    State,
    /// Items in the object (queue length, WIP).
    #[serde(alias = "Conteudo")]
    Content,
    /// Position of a mobile resource.
    #[serde(alias = "Posicao")]
    Position,
    /// Count of items scrapped at the object (for quality; the shadow ignores it).
    #[serde(alias = "Refugo")]
    Scrap,
    /// Count of items sent to rework at the object (for quality; the shadow ignores it).
    #[serde(alias = "Retrabalho")]
    Rework,
    /// A measured value of a quality characteristic of the part at the object (a
    /// diameter, a weight), named by the rule's `characteristic`. Each good reading is one
    /// measurement, for the quality apps' control charts; the shadow ignores it.
    #[serde(alias = "Caracteristica")]
    Characteristic,
}

impl Measure {
    pub fn label(self) -> &'static str {
        match self {
            Measure::Inputs => "entradas",
            Measure::Outputs => "saídas",
            Measure::State => "estado",
            Measure::Content => "conteúdo",
            Measure::Position => "posição",
            Measure::Scrap => "refugo",
            Measure::Rework => "retrabalho",
            Measure::Characteristic => "característica",
        }
    }

    /// A counter of items (inputs, outputs, scrap, rework).
    pub fn is_count(self) -> bool {
        matches!(
            self,
            Measure::Inputs | Measure::Outputs | Measure::Scrap | Measure::Rework
        )
    }

    /// Read by the shadow (scrap, rework and positions are not).
    pub fn in_shadow(self) -> bool {
        matches!(
            self,
            Measure::Inputs | Measure::Outputs | Measure::State | Measure::Content
        )
    }
}

/// How a counter tag reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Counter {
    /// A running total (the increments are counted; a decrease is a reset).
    #[default]
    Total,
    /// Each reading is an increment (a pulse `true` counts 1).
    #[serde(alias = "Pulso")]
    Pulse,
}

/// The three state classes the shadow tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum StateClass {
    #[serde(alias = "Rodando")]
    Running,
    #[serde(alias = "Parado")]
    Stopped,
    #[serde(alias = "Quebrado")]
    Down,
}

impl StateClass {
    pub fn label(self) -> &'static str {
        match self {
            StateClass::Running => "rodando",
            StateClass::Stopped => "parado",
            StateClass::Down => "quebrado",
        }
    }

    pub fn index(self) -> usize {
        match self {
            StateClass::Running => 0,
            StateClass::Stopped => 1,
            StateClass::Down => 2,
        }
    }

    /// The class of a UTSim state name (`processing`, `down`...) or of the Portuguese
    /// words `rodando`, `parado`, `quebrado`.
    pub fn of_name(name: &str) -> Option<StateClass> {
        Some(match name.trim().to_ascii_lowercase().as_str() {
            "processing" | "setup" | "utilize" | "travel_empty" | "travel_loaded" | "loading"
            | "unloading" | "generating" | "releasing" | "collecting" | "rodando" | "running" => {
                StateClass::Running
            }
            "idle" | "empty" | "blocked" | "waiting_operator" | "waiting_transport"
            | "off_shift" | "stopped" | "parado" => StateClass::Stopped,
            "down" | "failed" | "quebrado" => StateClass::Down,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    X,
    Y,
    Z,
}

/// One mapping rule: a tag of a source → a measure of a model object, with its
/// conversion and filters. The value used is `raw · scale · unit + offset`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TagMap {
    #[serde(alias = "conexao", alias = "fonte")]
    pub source: String,
    /// Node id (OPC UA), topic (MQTT) or `group/edge[/device]/metric` (Sparkplug).
    pub tag: String,
    #[serde(alias = "objeto")]
    pub object: String,
    #[serde(alias = "medida")]
    pub measure: Measure,
    #[serde(default = "one", alias = "escala")]
    pub scale: f64,
    #[serde(default, alias = "deslocamento")]
    pub offset: f64,
    /// Unit of the raw value: `m`, `cm`, `mm` for positions; `un` (or nothing) for counts.
    #[serde(default, alias = "unidade", skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(default, alias = "contador")]
    pub counter: Counter,
    /// The counter wraps around at this value (e.g. 65536).
    #[serde(default, alias = "volta", skip_serializing_if = "Option::is_none")]
    pub rollover: Option<f64>,
    /// Changes smaller than this are ignored (content and position).
    #[serde(
        default,
        alias = "banda_morta",
        skip_serializing_if = "Option::is_none"
    )]
    pub deadband: Option<f64>,
    /// Values outside `[min, max]` are discarded and counted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    /// A new state only counts after lasting this long (model time units).
    #[serde(
        default,
        alias = "atraso_estado",
        skip_serializing_if = "Option::is_none"
    )]
    pub debounce: Option<f64>,
    /// State codes of this tag → class, on top of the UTSim state names.
    #[serde(default, alias = "estados", skip_serializing_if = "BTreeMap::is_empty")]
    pub states: BTreeMap<String, StateClass>,
    /// JSON pointer of the value inside a JSON payload (`/valor`, `/pos/x`).
    #[serde(default, alias = "campo", skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// For positions read one axis per tag.
    #[serde(default, alias = "eixo", skip_serializing_if = "Option::is_none")]
    pub axis: Option<Axis>,
    /// The tag identifies a person: anonymised in the recording.
    #[serde(default, alias = "pessoa")]
    pub person: bool,
    /// For [`Measure::Characteristic`]: the characteristic measured, with the name of the
    /// object's quality characteristic in the model and of the control plan line.
    #[serde(
        default,
        alias = "caracteristica",
        skip_serializing_if = "Option::is_none"
    )]
    pub characteristic: Option<String>,
}

/// Shadow mode settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShadowSettings {
    /// Length of the KPI windows (model time units).
    #[serde(default = "default_window", alias = "janela")]
    pub window: f64,
    /// Replications of the model that give the simulated distribution of each KPI.
    #[serde(default = "default_reps", alias = "replicacoes")]
    pub replications: u32,
    /// Real time ignored at the start (the first window starts here).
    #[serde(default, alias = "aquecimento")]
    pub warmup: f64,
    /// Warm-up of the simulated runs (absent: the model's `run.warmup`).
    #[serde(
        default,
        alias = "aquecimento_simulado",
        skip_serializing_if = "Option::is_none"
    )]
    pub sim_warmup: Option<f64>,
    /// False discovery rate of the window tests (Benjamini-Hochberg).
    #[serde(default = "default_fdr", alias = "taxa_falsas_descobertas")]
    pub fdr: f64,
    /// In-control average run length wanted for the whole set of KPIs (CUSUM and EWMA
    /// limits widen with the number of KPIs).
    #[serde(default = "default_arl0")]
    pub arl0: f64,
    #[serde(default = "default_lambda", alias = "lambda_ewma")]
    pub ewma_lambda: f64,
    #[serde(default = "default_k", alias = "k_cusum")]
    pub cusum_k: f64,
    /// Samples per window taken from the simulated runs.
    #[serde(default = "default_steps", alias = "amostras_por_janela")]
    pub samples_per_window: u32,
}

fn default_window() -> f64 {
    3600.0
}
fn default_reps() -> u32 {
    20
}
fn default_fdr() -> f64 {
    0.10
}
fn default_arl0() -> f64 {
    370.0
}
fn default_lambda() -> f64 {
    0.2
}
fn default_k() -> f64 {
    0.5
}
fn default_steps() -> u32 {
    60
}

impl Default for ShadowSettings {
    fn default() -> Self {
        ShadowSettings {
            window: default_window(),
            replications: default_reps(),
            warmup: 0.0,
            sim_warmup: None,
            fdr: default_fdr(),
            arl0: default_arl0(),
            ewma_lambda: default_lambda(),
            cusum_k: default_k(),
            samples_per_window: default_steps(),
        }
    }
}

/// FNV-1a 64-bit hash of a model text (`fnv64:<16 hex>`): detects that the model
/// changed after the mapping was written. Not a security hash.
pub fn model_hash(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("fnv64:{h:016x}")
}

/// Length units accepted for positions, in metres.
fn length_unit(u: &str) -> Option<f64> {
    Some(match u {
        "m" => 1.0,
        "cm" => 0.01,
        "mm" => 0.001,
        "km" => 1000.0,
        _ => return None,
    })
}

impl TagMap {
    /// Factor of the unit (1 when absent).
    pub fn unit_factor(&self) -> f64 {
        match (&self.measure, self.unit.as_deref()) {
            (Measure::Position, Some(u)) => length_unit(u).unwrap_or(1.0),
            _ => 1.0,
        }
    }
}

impl Mapping {
    pub fn parse(text: &str) -> Result<Mapping, Error> {
        ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
            .from_str(text)
            .map_err(|e| Error::Mapping(e.to_string()))
    }

    /// The model file, resolved against the folder of the `.gemeo.ron` file.
    pub fn model_path(&self, config_path: &Path) -> PathBuf {
        let p = PathBuf::from(&self.model);
        if p.is_absolute() {
            p
        } else {
            config_path.parent().map(|d| d.join(&p)).unwrap_or(p)
        }
    }

    /// `(object, measure)` pairs mapped (positions, scrap and rework left out): the KPIs
    /// come from them.
    pub fn measures(&self) -> Vec<(String, Measure)> {
        let mut v: Vec<(String, Measure)> = self
            .tags
            .iter()
            .filter(|r| r.measure.in_shadow())
            .map(|r| (r.object.clone(), r.measure))
            .collect();
        v.sort();
        v.dedup();
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A whole `.gemeo.ron`, with the sections of the live twin.
    const FULL: &str = r#"// Gêmeo da linha.
Twin(
    model: "linha.ron",
    clock: Tag(source: "clp", tag: "UTSim/linha/TempoSimulado"),
    sources: [
        (name: "clp", kind: OpcUa(endpoint: "opc.tcp://127.0.0.1:4840/",
                                  namespace: "urn:utsim:emulacao", interval_ms: 50,
                                  security: SignAndEncrypt)),
        (name: "uns", kind: Mqtt(host: "broker.local", topics: ["fabrica/linha1/#"],
                                 credentials_env: "UTSIM_MQTT")),
    ],
    tags: [
        (source: "clp", tag: "UTSim/linha/maquina/Saidas", object: "maquina", measure: Outputs,
         rollover: 65536),
        (source: "clp", tag: "UTSim/linha/maquina/Estado", object: "maquina", measure: State,
         states: {"0": Stopped, "1": Running, "3": Down}, debounce: 5.0),
        (source: "uns", tag: "fabrica/linha1/buffer", object: "fila", measure: Content,
         field: "/qtd", deadband: 0.5, max: 500.0),
        (source: "uns", tag: "fabrica/rtls/cracha17", object: "operador",
         measure: Position, person: true, unit: "mm"),
    ],
    shadow: (window: 200.0, replications: 20, warmup: 400.0, samples_per_window: 20),
    record: (anonymize_people: true, keep_days: 30, people: ["rtls"]),
    forecast: (
        every: 500.0,
        horizon: Time(400.0),
        replications: 20,
        targets: {"producao": AtLeast(380.0)},
        limits: [(object: "fila", above: 10.0)],
        watch: ["fila"],
        scenarios: [(name: "máquina mais rápida", set: {"maquina.process": "Exp(mean: 0.5)"})],
    ),
)"#;

    #[test]
    fn reads_the_mapping_and_skips_the_sections_of_the_live_twin() {
        let m = Mapping::parse(FULL).unwrap();
        assert_eq!(m.model, "linha.ron");
        assert_eq!(m.tags.len(), 4);
        assert_eq!(m.tags[0].rollover, Some(65536.0));
        assert_eq!(m.tags[1].states["3"], StateClass::Down);
        assert_eq!(m.tags[2].field.as_deref(), Some("/qtd"));
        assert!(m.tags[3].person);
        assert_eq!(m.tags[3].unit_factor(), 0.001);
        assert_eq!(m.shadow.window, 200.0);
        assert_eq!(m.shadow.warmup, 400.0);
        assert_eq!(m.shadow.samples_per_window, 20);
        assert_eq!(
            m.measures(),
            [
                ("fila".to_string(), Measure::Content),
                ("maquina".to_string(), Measure::Outputs),
                ("maquina".to_string(), Measure::State),
            ]
        );
    }

    #[test]
    fn portuguese_names_and_defaults() {
        let m = Mapping::parse(
            r#"Twin(modelo: "m.ron", mapeamento: [
                (fonte: "s", tag: "a", objeto: "o", medida: Saidas, contador: Pulso),
                (conexao: "s", tag: "b", objeto: "o", medida: Estado, estados: {"2": Quebrado}),
            ], sombra: (janela: 60.0, aquecimento: 10.0))"#,
        )
        .unwrap();
        assert_eq!(m.tags[0].measure, Measure::Outputs);
        assert_eq!(m.tags[0].counter, Counter::Pulse);
        assert_eq!(m.tags[1].states["2"], StateClass::Down);
        assert_eq!(m.shadow.window, 60.0);
        assert_eq!(m.shadow.replications, 20);
        assert!(matches!(
            Mapping::parse("Twin(model: 3)"),
            Err(Error::Mapping(_))
        ));
        assert_eq!(
            m.model_path(Path::new("pasta/x.gemeo.ron")),
            Path::new("pasta").join("m.ron")
        );
    }

    #[test]
    fn model_hash_is_fnv1a() {
        assert_eq!(model_hash(""), "fnv64:cbf29ce484222325");
        assert_eq!(model_hash("a"), "fnv64:af63dc4c8601ec8c");
    }
}
