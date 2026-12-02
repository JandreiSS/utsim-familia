//! Stops with a question (ED9): the animation of a run stops by itself at a notable
//! instant and asks what is happening there, with three answers. The student has to read
//! the scene to answer.
//!
//! The instants come from the trace of the replication, with no work from the author of
//! the mission:
//!
//! - [`Tipo::Fila`]: the instant the largest queue of the run reaches its peak. The
//!   question is why it is so long, and the right answer is the state of the machine it
//!   feeds at that instant (working without pause, broken, blocked, in setup, waiting for
//!   an operator).
//! - [`Tipo::Bloqueio`]: the first time a machine is blocked (a finished piece with nowhere
//!   to go).
//! - [`Tipo::Quebra`]: the first time a machine breaks down.
//!
//! The answers are [`Causa`]s, which the screens turn into words in each language. Nothing
//! here is graded.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use utsim_core::{State, TraceEvent};
use utsim_model::replay::Replay;

/// The stops of one replication at most.
pub const MAX_PARADAS: usize = 3;
/// A queue below this never makes a stop: there is nothing to see in it.
pub const FILA_MINIMA: u32 = 3;

/// What makes a stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Tipo {
    /// The largest queue of the run at its peak.
    Fila,
    /// The first machine blocked.
    Bloqueio,
    /// The first machine broken down.
    Quebra,
}

/// One explanation of what is happening, about a machine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Causa {
    /// The machine works without pause and does not keep up with the pieces that arrive.
    NaoDaConta { maquina: String },
    /// The machine is broken and the pieces wait for the repair.
    Quebrada { maquina: String },
    /// The machine finished a piece, but the next place (`depois`) is full.
    Bloqueada { maquina: String, depois: String },
    /// The machine waits for a piece.
    SemPeca { maquina: String },
    /// The machine is in setup.
    Setup { maquina: String },
    /// The machine waits for a free operator.
    SemOperador { maquina: String },
}

impl Causa {
    /// The machine the explanation talks about.
    pub fn maquina(&self) -> &str {
        match self {
            Causa::NaoDaConta { maquina }
            | Causa::Quebrada { maquina }
            | Causa::Bloqueada { maquina, .. }
            | Causa::SemPeca { maquina }
            | Causa::Setup { maquina }
            | Causa::SemOperador { maquina } => maquina,
        }
    }
}

/// A stop: the instant, what makes it, the object to look at, the three answers and the
/// right one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Parada {
    pub t: f64,
    pub tipo: Tipo,
    /// The queue of a [`Tipo::Fila`] stop, or the machine of the others: what the
    /// question names.
    pub objeto: String,
    /// The machine the answers talk about (the one the queue feeds, for a queue).
    pub maquina: String,
    pub opcoes: Vec<Causa>,
    pub certa: usize,
}

/// Whether a block works on its items (a machine).
fn trabalha(kind: &str) -> bool {
    matches!(kind, "Processor" | "Combiner" | "Separator")
}

fn quebrada(s: State) -> bool {
    matches!(s, State::Down | State::WaitingRepair)
}

/// The cause the state of `maquina` tells, when it tells one.
fn causa_do_estado(s: State, maquina: &str, depois: &str) -> Option<Causa> {
    let maquina = maquina.to_string();
    Some(match s {
        State::Processing => Causa::NaoDaConta { maquina },
        State::Down | State::WaitingRepair => Causa::Quebrada { maquina },
        State::Blocked => Causa::Bloqueada {
            maquina,
            depois: depois.to_string(),
        },
        State::Setup => Causa::Setup { maquina },
        State::WaitingOperator => Causa::SemOperador { maquina },
        _ => return None,
    })
}

/// The three answers of a stop: the right one and the first two other candidates, with the
/// right one at a place that changes from stop to stop (`giro`).
fn opcoes(certa: Causa, candidatas: Vec<Causa>, giro: usize) -> (Vec<Causa>, usize) {
    let mut outras: Vec<Causa> = candidatas
        .into_iter()
        .filter(|c| std::mem::discriminant(c) != std::mem::discriminant(&certa))
        .take(2)
        .collect();
    let i = giro % (outras.len() + 1);
    outras.insert(i, certa);
    (outras, i)
}

/// The stops of a replication, in order of time (at most [`MAX_PARADAS`]). Two stops at
/// about the same instant (within a hundredth of the run) are one: the first.
pub fn paradas(replay: &Replay) -> Vec<Parada> {
    let n = replay.blocks.len();
    let kind = |b: usize| replay.blocks.get(b).map_or("", |x| x.kind.as_str());
    // The place each block sends its pieces to (the first connection), and the machine
    // each queue feeds.
    let mut depois: Vec<Option<usize>> = vec![None; n];
    for (de, para) in &replay.connections {
        if let Some(d) = depois.get_mut(*de)
            && d.is_none()
        {
            *d = Some(*para);
        }
    }
    let alimenta = |q: usize| {
        replay
            .connections
            .iter()
            .find(|(de, para)| *de == q && trabalha(kind(*para)))
            .map(|(_, para)| *para)
    };
    let nome = |b: usize| {
        replay
            .blocks
            .get(b)
            .map_or_else(String::new, |x| x.name.clone())
    };
    let nome_depois = |b: usize| depois[b].map(nome).unwrap_or_default();

    // One pass over the trace: the content of each block, the state of each one, and the
    // instants worth a stop.
    let mut onde: BTreeMap<u64, usize> = BTreeMap::new();
    let mut conteudo = vec![0u32; n];
    let mut estados = vec![State::Idle; n];
    let mut pico: Option<(u32, f64, usize, State)> = None;
    let mut bloqueio: Option<(f64, usize)> = None;
    let mut quebra: Option<(f64, usize)> = None;
    let records = &replay.records;
    let mut i = 0;
    while i < records.len() {
        let t = records[i].t;
        // Every event of one instant, then what the instant shows.
        while i < records.len() && records[i].t == t {
            match &records[i].event {
                TraceEvent::Created { item, block } | TraceEvent::Unpacked { item, block } => {
                    onde.insert(*item, *block);
                    if let Some(c) = conteudo.get_mut(*block) {
                        *c += 1;
                    }
                }
                TraceEvent::Moved { item, from, to } => {
                    if onde.insert(*item, *to) == Some(*from)
                        && let Some(c) = conteudo.get_mut(*from)
                    {
                        *c = c.saturating_sub(1);
                    }
                    if let Some(c) = conteudo.get_mut(*to) {
                        *c += 1;
                    }
                }
                TraceEvent::Transit { item, from, .. } => {
                    if onde.remove(item) == Some(*from)
                        && let Some(c) = conteudo.get_mut(*from)
                    {
                        *c = c.saturating_sub(1);
                    }
                }
                TraceEvent::Packed { item, .. } | TraceEvent::Destroyed { item } => {
                    if let Some(b) = onde.remove(item)
                        && let Some(c) = conteudo.get_mut(b)
                    {
                        *c = c.saturating_sub(1);
                    }
                }
                TraceEvent::State { block, state } => {
                    if let Some(s) = estados.get_mut(*block) {
                        *s = *state;
                    }
                    if trabalha(kind(*block)) {
                        if *state == State::Blocked && bloqueio.is_none() {
                            bloqueio = Some((t, *block));
                        }
                        if quebrada(*state) && quebra.is_none() {
                            quebra = Some((t, *block));
                        }
                    }
                }
                _ => {}
            }
            i += 1;
        }
        // The largest queue so far, with the state of the machine it feeds.
        for q in (0..n).filter(|q| kind(*q) == "Queue") {
            let c = conteudo[q];
            if c >= FILA_MINIMA
                && pico.is_none_or(|p| c > p.0)
                && let Some(m) = alimenta(q)
            {
                pico = Some((c, t, q, estados[m]));
            }
        }
    }

    let mut out = Vec::new();
    if let Some((_, t, q, estado)) = pico
        && let Some(m) = alimenta(q)
        && let Some(certa) = causa_do_estado(estado, &nome(m), &nome_depois(m))
    {
        let maquina = nome(m);
        let candidatas = vec![
            Causa::NaoDaConta {
                maquina: maquina.clone(),
            },
            Causa::Quebrada {
                maquina: maquina.clone(),
            },
            Causa::Bloqueada {
                maquina: maquina.clone(),
                depois: nome_depois(m),
            },
            Causa::SemPeca {
                maquina: maquina.clone(),
            },
        ];
        out.push((t, Tipo::Fila, nome(q), maquina, certa, candidatas));
    }
    if let Some((t, m)) = bloqueio {
        let maquina = nome(m);
        let certa = Causa::Bloqueada {
            maquina: maquina.clone(),
            depois: nome_depois(m),
        };
        let candidatas = vec![
            Causa::Quebrada {
                maquina: maquina.clone(),
            },
            Causa::SemPeca {
                maquina: maquina.clone(),
            },
        ];
        out.push((
            t,
            Tipo::Bloqueio,
            maquina.clone(),
            maquina,
            certa,
            candidatas,
        ));
    }
    if let Some((t, m)) = quebra {
        let maquina = nome(m);
        let certa = Causa::Quebrada {
            maquina: maquina.clone(),
        };
        let candidatas = vec![
            Causa::Bloqueada {
                maquina: maquina.clone(),
                depois: nome_depois(m),
            },
            Causa::SemPeca {
                maquina: maquina.clone(),
            },
        ];
        out.push((t, Tipo::Quebra, maquina.clone(), maquina, certa, candidatas));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let perto = replay.stop_time.max(1e-9) / 100.0;
    let mut paradas: Vec<Parada> = Vec::new();
    // The place of the right answer: from the instant of the first stop, then one place
    // further at each stop (two stops in a row never have it at the same place).
    let base = out.first().map_or(0, |o| o.0.floor().max(0.0) as usize);
    for (t, tipo, objeto, maquina, certa, candidatas) in out {
        if paradas.last().is_some_and(|p| t - p.t < perto) {
            continue;
        }
        let giro = base + paradas.len();
        let (opcoes, certa) = opcoes(certa, candidatas, giro);
        paradas.push(Parada {
            t,
            tipo,
            objeto,
            maquina,
            opcoes,
            certa,
        });
    }
    paradas.truncate(MAX_PARADAS);
    paradas
}
