//! The stopwatch on the scene (ED8): the student times the cycles of a station while the
//! replication plays, as an analyst with a stopwatch on the shop floor.
//!
//! The student marks the start and the end of each cycle; each pair is a [`Leitura`], and
//! the readings are the [`Amostra`]. From the sample come the mean, the standard deviation,
//! the normal and the standard time and the number of cycles that should have been timed.
//! The true cycles are in the recorded replication ([`ciclos`]): [`conferir`] sets each
//! reading against the cycle it timed, and tells the reading error of the student apart
//! from the sampling error of a small sample.
//!
//! The observation ([`crate::motor::observacao`]) is replication 0 of the initial state of
//! the student: the same for the student and for whoever checks the sample later.
//!
//! A mission may grade the sample (`vale_nota`): it travels in the attempt, signed with
//! it; the questions of the mission are about it ([`QuestaoAmostra`]: the right answer
//! comes from the sample of the student); and the grade sets it against the model
//! ([`avaliar`]): accepted when it has the readings the mission asks for and its mean is
//! within the error of the true time of the station.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use utsim_core::TraceEvent;
use utsim_model::replay::Replay;

/// The readings of a sample at most.
pub const MAX_LEITURAS: usize = 200;

fn cinco() -> usize {
    5
}
fn cinco_por_cento() -> f64 {
    0.05
}
fn falso(b: &bool) -> bool {
    !*b
}

/// The stopwatch of a mission (`cronometro` in `missao.ron`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Cronometro {
    /// The object of the model whose cycles the student times: a cycle goes from the
    /// instant an item enters it to the instant the item leaves.
    pub objeto: String,
    /// How long the observation lasts, in the time of the model (default: the duration
    /// of the animation of the mission).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duracao: Option<f64>,
    /// Readings before the student may check the sample against the model.
    #[serde(default = "cinco")]
    pub minimo: usize,
    /// The error of the mean, as a fraction of it, that "cycles to time" aims at, with
    /// 95 % confidence.
    #[serde(default = "cinco_por_cento")]
    pub erro: f64,
    /// The sample is graded: it goes in the attempt, the mission asks about it and the
    /// grade sets it against the model. Without it the stopwatch is practice.
    #[serde(default, skip_serializing_if = "falso")]
    pub vale_nota: bool,
}

/// One true cycle of the station in the observation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ciclo {
    pub inicio: f64,
    pub fim: f64,
}

impl Ciclo {
    pub fn tempo(&self) -> f64 {
        self.fim - self.inicio
    }
}

/// The cycles of object `objeto` in a recorded replication, in order: each item that
/// entered it and left it. An item still inside when the recording ends is no cycle.
pub fn ciclos(replay: &Replay, objeto: &str) -> Vec<Ciclo> {
    let Some(bloco) = replay.blocks.iter().position(|b| b.name == objeto) else {
        return Vec::new();
    };
    let mut dentro: BTreeMap<u64, f64> = BTreeMap::new();
    let mut out = Vec::new();
    let mut sai = |dentro: &mut BTreeMap<u64, f64>, item: &u64, t: f64| {
        if let Some(inicio) = dentro.remove(item) {
            out.push(Ciclo { inicio, fim: t });
        }
    };
    for r in &replay.records {
        match &r.event {
            TraceEvent::Created { item, block } | TraceEvent::Unpacked { item, block }
                if *block == bloco =>
            {
                dentro.insert(*item, r.t);
            }
            TraceEvent::Moved { item, from, to } => {
                if *from == bloco {
                    sai(&mut dentro, item, r.t);
                }
                if *to == bloco {
                    dentro.insert(*item, r.t);
                }
            }
            TraceEvent::Transit { item, from, .. } if *from == bloco => {
                sai(&mut dentro, item, r.t);
            }
            TraceEvent::Packed { item, .. } | TraceEvent::Destroyed { item } => {
                sai(&mut dentro, item, r.t);
            }
            _ => {}
        }
    }
    out.sort_by(|a, b| a.inicio.total_cmp(&b.inicio));
    out
}

/// One reading of the student: the instants marked as the start and the end of a cycle,
/// in the time of the model.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Leitura {
    pub inicio: f64,
    pub fim: f64,
}

impl Leitura {
    pub fn tempo(&self) -> f64 {
        self.fim - self.inicio
    }
}

/// The sample the student collected.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Amostra {
    #[serde(default)]
    pub leituras: Vec<Leitura>,
}

impl Amostra {
    /// Adds a reading. `false` (and nothing kept) for an end that is not after the start,
    /// an instant that is not a number, or a sample already full.
    pub fn marcar(&mut self, inicio: f64, fim: f64) -> bool {
        if !(inicio.is_finite() && fim.is_finite())
            || fim <= inicio
            || self.leituras.len() >= MAX_LEITURAS
        {
            return false;
        }
        self.leituras.push(Leitura { inicio, fim });
        true
    }

    pub fn n(&self) -> usize {
        self.leituras.len()
    }

    /// The timed cycles, in the order they were timed.
    pub fn tempos(&self) -> Vec<f64> {
        self.leituras.iter().map(Leitura::tempo).collect()
    }

    pub fn media(&self) -> Option<f64> {
        media(&self.tempos())
    }

    /// The sample standard deviation (two readings or more).
    pub fn desvio(&self) -> Option<f64> {
        desvio(&self.tempos())
    }

    /// Normal time: the mean × the rating (`1.1` is 110 %).
    pub fn tempo_normal(&self, ritmo: f64) -> Option<f64> {
        Some(utsim_diagram::tempos::formulas::tempo_normal(
            self.media()?,
            ritmo,
        ))
    }

    /// Standard time: the normal time × (1 + allowances).
    pub fn tempo_padrao(&self, ritmo: f64, tolerancia: f64) -> Option<f64> {
        Some(utsim_diagram::tempos::formulas::tempo_padrao(
            self.tempo_normal(ritmo)?,
            tolerancia,
        ))
    }

    /// The readings as CSV with `;` and the decimal comma, as the data of the missions:
    /// one row per reading, with its instants and the time of the cycle.
    pub fn csv(&self) -> String {
        use crate::nota::fmt_num;
        let mut s = String::from("leitura;inicio;fim;tempo\n");
        for (i, l) in self.leituras.iter().enumerate() {
            s.push_str(&format!(
                "{};{};{};{}\n",
                i + 1,
                fmt_num(l.inicio, 4),
                fmt_num(l.fim, 4),
                fmt_num(l.tempo(), 4)
            ));
        }
        s
    }

    /// Cycles to time for a relative error `erro` of the mean at 95 % confidence, with
    /// this sample as the pilot: `n = (1,96 · s / (erro · média))²`, rounded up (the
    /// recipe of `Calculo::Ciclos`). `None` with fewer than two readings.
    pub fn ciclos_necessarios(&self, erro: f64) -> Option<u64> {
        let (m, s) = (self.media()?, self.desvio()?);
        if erro <= 0.0 || m <= 0.0 {
            return None;
        }
        Some(((1.96 * s / (erro * m)).powi(2) - 1e-9).ceil().max(1.0) as u64)
    }
}

fn media(xs: &[f64]) -> Option<f64> {
    (!xs.is_empty()).then(|| xs.iter().sum::<f64>() / xs.len() as f64)
}

fn desvio(xs: &[f64]) -> Option<f64> {
    let m = media(xs)?;
    (xs.len() >= 2)
        .then(|| (xs.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (xs.len() - 1) as f64).sqrt())
}

/// One reading set against the cycle it timed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeituraConferida {
    pub leitura: Leitura,
    /// The true cycle the reading covers most of (`None`: the station was idle all along
    /// the reading).
    pub ciclo: Option<Ciclo>,
    /// The time read minus the true time of that cycle.
    pub erro: Option<f64>,
}

/// The sample against the true cycles of the observation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conferencia {
    pub leituras: Vec<LeituraConferida>,
    /// The mean of the true times of the cycles the student timed (each cycle once).
    pub media_dos_medidos: Option<f64>,
    /// The mean and the standard deviation of every cycle of the observation: the true
    /// time of the station.
    pub media_verdadeira: Option<f64>,
    pub desvio_verdadeiro: Option<f64>,
    /// The cycles of the observation.
    pub ciclos: usize,
    /// The mean of the reading errors without their sign: how far a reading is from the
    /// cycle it timed.
    pub erro_de_leitura: Option<f64>,
    /// The mean of the reading errors with their sign: above zero, the student reads
    /// long.
    pub vies: Option<f64>,
    /// Readings taken with the station idle.
    pub sem_ciclo: usize,
    /// Readings of a cycle another reading had already timed.
    pub repetidas: usize,
}

impl Conferencia {
    /// How far the mean of the sample is from the true mean, as a fraction of it.
    pub fn erro_da_media(&self, amostra: &Amostra) -> Option<f64> {
        let (m, v) = (amostra.media()?, self.media_verdadeira?);
        (v.abs() > 1e-12).then(|| (m - v) / v)
    }
}

/// Sets each reading of `amostra` against the cycle of `ciclos` it covers most of.
pub fn conferir(amostra: &Amostra, ciclos: &[Ciclo]) -> Conferencia {
    let mut usados: BTreeMap<usize, usize> = BTreeMap::new();
    let mut leituras = Vec::with_capacity(amostra.n());
    for l in &amostra.leituras {
        let melhor = ciclos
            .iter()
            .enumerate()
            .map(|(i, c)| (i, l.fim.min(c.fim) - l.inicio.max(c.inicio)))
            .filter(|(_, sobre)| *sobre > 0.0)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i);
        if let Some(i) = melhor {
            *usados.entry(i).or_default() += 1;
        }
        let ciclo = melhor.map(|i| ciclos[i]);
        leituras.push(LeituraConferida {
            leitura: *l,
            ciclo,
            erro: ciclo.map(|c| l.tempo() - c.tempo()),
        });
    }
    let erros: Vec<f64> = leituras.iter().filter_map(|l| l.erro).collect();
    let absolutos: Vec<f64> = erros.iter().map(|e| e.abs()).collect();
    let medidos: Vec<f64> = usados.keys().map(|i| ciclos[*i].tempo()).collect();
    let todos: Vec<f64> = ciclos.iter().map(Ciclo::tempo).collect();
    Conferencia {
        sem_ciclo: leituras.iter().filter(|l| l.ciclo.is_none()).count(),
        repetidas: usados.values().map(|n| n - 1).sum(),
        leituras,
        media_dos_medidos: media(&medidos),
        media_verdadeira: media(&todos),
        desvio_verdadeiro: desvio(&todos),
        ciclos: ciclos.len(),
        erro_de_leitura: media(&absolutos),
        vies: media(&erros),
    }
}

/// What a question asks about the sample of the student.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum QuestaoAmostra {
    /// The mean of the timed cycles.
    Media,
    /// Normal time: the mean × the rating (`1.1` is 110 %).
    TempoNormal { ritmo: f64 },
    /// Standard time: the normal time × (1 + allowances).
    TempoPadrao { ritmo: f64, tolerancia: f64 },
    /// Cycles to time for a relative error `erro` at 95 % confidence, with the sample as
    /// the pilot.
    Ciclos { erro: f64 },
}

impl QuestaoAmostra {
    /// The right answer for `amostra` (`None` when the sample is too small for it).
    pub fn valor(&self, amostra: &Amostra) -> Option<f64> {
        match self {
            QuestaoAmostra::Media => amostra.media(),
            QuestaoAmostra::TempoNormal { ritmo } => amostra.tempo_normal(*ritmo),
            QuestaoAmostra::TempoPadrao { ritmo, tolerancia } => {
                amostra.tempo_padrao(*ritmo, *tolerancia)
            }
            QuestaoAmostra::Ciclos { erro } => amostra.ciclos_necessarios(*erro).map(|n| n as f64),
        }
    }
}

/// The share of the performance of an accepted sample that is smaller than the size its
/// own numbers ask for: the mean came out right, with fewer cycles than it takes to trust
/// it.
pub const DESEMPENHO_AMOSTRA_CURTA: f64 = 0.85;
/// The most a sample that is not accepted is worth.
pub const DESEMPENHO_NAO_ACEITA: f64 = 0.7;

/// The sample of an attempt as the grade sees it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ResultadoAmostra {
    /// The readings of the sample, and those the mission asks for.
    pub n: usize,
    pub minimo: usize,
    pub media: Option<f64>,
    /// The true time of the station: the mean of every cycle of the observation.
    pub media_verdadeira: Option<f64>,
    /// How far the mean of the sample is from it, as a fraction of it (with its sign).
    pub erro_da_media: Option<f64>,
    /// The error the mission accepts.
    pub alvo: f64,
    /// The mean reading error (without sign) and the bias (with it).
    pub erro_de_leitura: Option<f64>,
    pub vies: Option<f64>,
    /// Readings taken with the station idle, and readings of a cycle already timed.
    pub sem_ciclo: usize,
    pub repetidas: usize,
    /// The cycles the sample itself says should be timed.
    pub necessarios: Option<u64>,
    /// Enough readings and the mean within the error.
    pub aceita: bool,
    /// What the sample is worth in the grade, 0 to 1.
    pub desempenho: f64,
}

/// Grades `amostra` against the true `ciclos` of the observation: accepted with at least
/// `cfg.minimo` readings and the mean within `cfg.erro` of the true one. An accepted
/// sample is worth everything when it also has the cycles its own numbers ask for, and
/// [`DESEMPENHO_AMOSTRA_CURTA`] otherwise. One that is not accepted loses value as the
/// mean goes from the error to twice the error.
pub fn avaliar(cfg: &Cronometro, amostra: Option<&Amostra>, ciclos: &[Ciclo]) -> ResultadoAmostra {
    let vazia = Amostra::default();
    let amostra = amostra.unwrap_or(&vazia);
    let conf = conferir(amostra, ciclos);
    let erro = conf.erro_da_media(amostra);
    let n = amostra.n();
    let necessarios = amostra.ciclos_necessarios(cfg.erro);
    let aceita = n >= cfg.minimo && erro.is_some_and(|e| e.abs() <= cfg.erro + 1e-12);
    let desempenho = match erro {
        _ if n < cfg.minimo => 0.0,
        Some(_) if aceita => {
            if necessarios.is_some_and(|k| n as u64 >= k) {
                1.0
            } else {
                DESEMPENHO_AMOSTRA_CURTA
            }
        }
        Some(e) => DESEMPENHO_NAO_ACEITA * (2.0 - e.abs() / cfg.erro).clamp(0.0, 1.0),
        None => 0.0,
    };
    ResultadoAmostra {
        n,
        minimo: cfg.minimo,
        media: amostra.media(),
        media_verdadeira: conf.media_verdadeira,
        erro_da_media: erro,
        alvo: cfg.erro,
        erro_de_leitura: conf.erro_de_leitura,
        vies: conf.vies,
        sem_ciclo: conf.sem_ciclo,
        repetidas: conf.repetidas,
        necessarios,
        aceita,
        desempenho,
    }
}
