//! Time series of a recorded replication: how many items each object held along the run,
//! and how many were in the whole system. The chart of the mission draws them ("the queue
//! over time"), tied to the playback of the same [`Replay`].
//!
//! A series is a step function: `(t, n)` says the object holds `n` items from `t` until
//! the instant of the next point. The numbers are those of the report of the replication
//! (its mean and last content), which the tests check. Only the last of the changes of one
//! instant shows: a peak that lasts no time, which the report counts in its maximum, is
//! not in the series.

use std::collections::BTreeMap;

use utsim_core::TraceEvent;
use utsim_model::replay::Replay;

/// The points of a step function, in order of time, the first at instant 0.
pub type Pontos = Vec<(f64, u32)>;

/// What one object of the model held along the replication.
#[derive(Clone, Debug, PartialEq)]
pub struct Serie {
    pub nome: String,
    /// The kind of the object, as the replay writes it ("Queue", "Processor"...).
    pub kind: String,
    pub pontos: Pontos,
}

/// The series of a replication.
#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    /// The end of the recording.
    pub fim: f64,
    /// One per block of the replay, in its order.
    pub blocos: Vec<Serie>,
    /// Every item in the system: the ones in the objects and the ones on their way between
    /// two of them.
    pub no_sistema: Pontos,
}

/// Writes `n` at `t`: over the last point when the instant is the same (only the last of
/// the changes of one instant shows), and nothing when the number did not change.
fn marcar(p: &mut Pontos, t: f64, n: u32) {
    match p.last_mut() {
        Some(u) if u.0 >= t => u.1 = n,
        Some(u) if u.1 == n => {}
        _ => p.push((t, n)),
    }
    // A point written over may now repeat the one before it.
    if p.len() >= 2 && p[p.len() - 1].1 == p[p.len() - 2].1 {
        p.pop();
    }
}

impl Series {
    /// Reads the trace of `replay`. An item on a timed connection (`Transit`) is in
    /// neither object until it arrives, as in the report.
    pub fn de(replay: &Replay) -> Series {
        let n = replay.blocks.len();
        let mut conteudo = vec![0u32; n];
        let mut pontos: Vec<Pontos> = vec![vec![(0.0, 0)]; n];
        let mut total: Pontos = vec![(0.0, 0)];
        let mut no_sistema = 0u32;
        // Where each item is; `None` while on its way.
        let mut onde: BTreeMap<u64, Option<usize>> = BTreeMap::new();
        let mut mudar = |pontos: &mut Vec<Pontos>, b: usize, t: f64, d: i32| {
            if let Some(c) = conteudo.get_mut(b) {
                *c = c.saturating_add_signed(d);
                marcar(&mut pontos[b], t, *c);
            }
        };
        for r in &replay.records {
            let t = r.t.clamp(0.0, replay.stop_time);
            match &r.event {
                TraceEvent::Created { item, block } | TraceEvent::Unpacked { item, block } => {
                    onde.insert(*item, Some(*block));
                    mudar(&mut pontos, *block, t, 1);
                    no_sistema += 1;
                    marcar(&mut total, t, no_sistema);
                }
                TraceEvent::Transit { item, from, .. } => {
                    if onde.insert(*item, None) == Some(Some(*from)) {
                        mudar(&mut pontos, *from, t, -1);
                    }
                }
                TraceEvent::Moved { item, from, to } => {
                    if onde.insert(*item, Some(*to)) == Some(Some(*from)) {
                        mudar(&mut pontos, *from, t, -1);
                    }
                    mudar(&mut pontos, *to, t, 1);
                }
                TraceEvent::Packed { item, .. } | TraceEvent::Destroyed { item } => {
                    if let Some(lugar) = onde.remove(item) {
                        if let Some(b) = lugar {
                            mudar(&mut pontos, b, t, -1);
                        }
                        no_sistema = no_sistema.saturating_sub(1);
                        marcar(&mut total, t, no_sistema);
                    }
                }
                _ => {}
            }
        }
        Series {
            fim: replay.stop_time,
            blocos: replay
                .blocks
                .iter()
                .zip(pontos)
                .map(|(b, pontos)| Serie {
                    nome: b.name.clone(),
                    kind: b.kind.clone(),
                    pontos,
                })
                .collect(),
            no_sistema: total,
        }
    }

    pub fn bloco(&self, nome: &str) -> Option<&Serie> {
        self.blocos.iter().find(|b| b.nome == nome)
    }
}

/// The value of the step function at `t` (0 before its first point).
pub fn valor_em(p: &[(f64, u32)], t: f64) -> u32 {
    let i = p.partition_point(|x| x.0 <= t);
    if i == 0 { 0 } else { p[i - 1].1 }
}

/// The mean over time from 0 to `fim`.
pub fn media(p: &[(f64, u32)], fim: f64) -> f64 {
    if fim <= 0.0 {
        return 0.0;
    }
    let mut area = 0.0;
    for (i, (t, n)) in p.iter().enumerate() {
        let ate = p.get(i + 1).map_or(fim, |x| x.0).min(fim);
        if ate > *t {
            area += *n as f64 * (ate - t);
        }
    }
    area / fim
}

/// The highest value.
pub fn maximo(p: &[(f64, u32)]) -> u32 {
    p.iter().map(|x| x.1).max().unwrap_or(0)
}

/// The first instant at which the step function reaches its highest value (0 for an
/// empty one): where a click on "show on the scene" takes the playback.
pub fn instante_do_maximo(p: &[(f64, u32)]) -> f64 {
    let m = maximo(p);
    p.iter().find(|x| x.1 == m).map_or(0.0, |x| x.0)
}

/// The sum of step functions (the copies of one machine, the queues of one station).
pub fn soma(series: &[&[(f64, u32)]]) -> Pontos {
    let mut passos: Vec<(f64, i64)> = Vec::new();
    for p in series {
        let mut antes = 0i64;
        for (t, n) in p.iter() {
            passos.push((*t, *n as i64 - antes));
            antes = *n as i64;
        }
    }
    passos.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut saida: Pontos = vec![(0.0, 0)];
    let mut n = 0i64;
    for (t, d) in passos {
        n += d;
        marcar(&mut saida, t, n.max(0) as u32);
    }
    saida
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn degraus_valor_media_e_maximo() {
        let p: Pontos = vec![(0.0, 0), (2.0, 3), (6.0, 1)];
        assert_eq!(valor_em(&p, 0.0), 0);
        assert_eq!(valor_em(&p, 1.9), 0);
        assert_eq!(valor_em(&p, 2.0), 3);
        assert_eq!(valor_em(&p, 100.0), 1);
        assert_eq!(maximo(&p), 3);
        // 0 for 2, 3 for 4, 1 for 4: 16 item-time over 10.
        assert!((media(&p, 10.0) - 1.6).abs() < 1e-12);
        assert_eq!(media(&p, 0.0), 0.0);
    }

    #[test]
    fn marcar_junta_o_mesmo_instante_e_o_mesmo_numero() {
        let mut p: Pontos = vec![(0.0, 0)];
        marcar(&mut p, 1.0, 1);
        marcar(&mut p, 1.0, 2);
        marcar(&mut p, 3.0, 2);
        marcar(&mut p, 4.0, 3);
        // Back to 2 at the same instant: the step to 3 never showed.
        marcar(&mut p, 4.0, 2);
        assert_eq!(p, vec![(0.0, 0), (1.0, 2)]);
    }

    #[test]
    fn soma_de_degraus() {
        let a: Pontos = vec![(0.0, 0), (1.0, 2), (5.0, 0)];
        let b: Pontos = vec![(0.0, 1), (3.0, 4)];
        let s = soma(&[&a, &b]);
        assert_eq!(s, vec![(0.0, 1), (1.0, 3), (3.0, 6), (5.0, 4)]);
        for t in [0.0, 0.5, 1.0, 2.9, 3.0, 4.9, 5.0, 9.0] {
            assert_eq!(
                valor_em(&s, t),
                valor_em(&a, t) + valor_em(&b, t),
                "t = {t}"
            );
        }
    }
}
