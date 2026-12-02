//! Stops with a question (ED9): each kind of stop from a trace made by hand, and the
//! stops of real missions of the campaign.

use utsim_core::{RunReport, State, TraceEvent, TraceRecord};
use utsim_ensino_core::campanha::carregar_campanha;
use utsim_ensino_core::motor::replay;
use utsim_ensino_core::pacote::{Interacao, PacoteCarregado};
use utsim_ensino_core::paradas::{Causa, FILA_MINIMA, MAX_PARADAS, Parada, Tipo, paradas};
use utsim_model::replay::{Replay, ReplayBlock};

fn pacote() -> PacoteCarregado {
    carregar_campanha().unwrap_or_else(|e| panic!("{}", e.join("\n")))
}

/// A line made by hand: entrada (0) → fila (1) → maquina (2) → pulmao (3) → fresa (4) →
/// saida (5), and the events given.
fn linha(eventos: Vec<(f64, TraceEvent)>) -> Replay {
    let bloco = |name: &str, kind: &str| ReplayBlock {
        name: name.into(),
        kind: kind.into(),
        position: [0.0; 3],
    };
    Replay {
        model: "linha".into(),
        replication: 0,
        stop_time: 100.0,
        blocks: vec![
            bloco("entrada", "Source"),
            bloco("fila", "Queue"),
            bloco("maquina", "Processor"),
            bloco("pulmao", "Queue"),
            bloco("fresa", "Processor"),
            bloco("saida", "Sink"),
        ],
        connections: vec![(0, 1), (1, 2), (2, 3), (3, 4), (4, 5)],
        records: eventos
            .into_iter()
            .map(|(t, event)| TraceRecord { t, event })
            .collect(),
        report: RunReport {
            replication: 0,
            seed: 0,
            stats_from: 0.0,
            end_time: 100.0,
            events: 0,
            blocks: Vec::new(),
        },
        fluids: None,
        floor_color: None,
    }
}

/// `n` pieces created at `entrada` and moved to `fila` at instant `t`, with ids from
/// `primeiro`.
fn chegam(t: f64, primeiro: u64, n: u64) -> Vec<(f64, TraceEvent)> {
    let mut v = Vec::new();
    for item in primeiro..primeiro + n {
        v.push((t, TraceEvent::Created { item, block: 0 }));
        v.push((
            t,
            TraceEvent::Moved {
                item,
                from: 0,
                to: 1,
            },
        ));
    }
    v
}

fn estado(t: f64, block: usize, state: State) -> (f64, TraceEvent) {
    (t, TraceEvent::State { block, state })
}

/// The one stop of `replay`.
fn unica(replay: &Replay) -> Parada {
    let v = paradas(replay);
    assert_eq!(v.len(), 1, "{v:#?}");
    v.into_iter().next().unwrap()
}

#[test]
fn fila_com_a_maquina_que_nao_da_conta() {
    let mut ev = vec![estado(1.0, 2, State::Processing)];
    ev.extend(chegam(2.0, 1, 2));
    ev.extend(chegam(5.0, 10, 3));
    // The queue goes down afterwards: the peak is at 5 (five pieces).
    ev.push((
        8.0,
        TraceEvent::Moved {
            item: 1,
            from: 1,
            to: 2,
        },
    ));
    let p = unica(&linha(ev));
    assert_eq!((p.t, p.tipo), (5.0, Tipo::Fila));
    assert_eq!((p.objeto.as_str(), p.maquina.as_str()), ("fila", "maquina"));
    assert_eq!(p.opcoes.len(), 3);
    assert_eq!(
        p.opcoes[p.certa],
        Causa::NaoDaConta {
            maquina: "maquina".into()
        }
    );
    // The other two answers are other causes about the same machine.
    for (i, c) in p.opcoes.iter().enumerate() {
        assert_eq!(c.maquina(), "maquina");
        if i != p.certa {
            assert_ne!(
                std::mem::discriminant(c),
                std::mem::discriminant(&p.opcoes[p.certa])
            );
        }
    }
}

#[test]
fn fila_com_a_maquina_bloqueada_ou_quebrada() {
    // The machine is blocked when the queue peaks: the right answer names the place
    // after it. (The first blocking is a stop of its own, earlier.)
    let mut ev = vec![estado(1.0, 2, State::Blocked)];
    ev.extend(chegam(40.0, 1, 4));
    let v = paradas(&linha(ev));
    assert_eq!(v.len(), 2);
    assert_eq!((v[0].tipo, v[0].t), (Tipo::Bloqueio, 1.0));
    assert_eq!((v[1].tipo, v[1].t), (Tipo::Fila, 40.0));
    assert_eq!(
        v[1].opcoes[v[1].certa],
        Causa::Bloqueada {
            maquina: "maquina".into(),
            depois: "pulmao".into()
        }
    );
    // Broken when the queue peaks.
    let mut ev = vec![estado(1.0, 2, State::Down)];
    ev.extend(chegam(40.0, 1, 4));
    let v = paradas(&linha(ev));
    assert_eq!(
        v.iter().map(|p| p.tipo).collect::<Vec<_>>(),
        [Tipo::Quebra, Tipo::Fila]
    );
    assert_eq!(
        v[1].opcoes[v[1].certa],
        Causa::Quebrada {
            maquina: "maquina".into()
        }
    );
    // Idle with a queue (a moment that tells nothing): no stop for the queue.
    let mut ev = vec![estado(1.0, 2, State::Idle)];
    ev.extend(chegam(40.0, 1, 4));
    assert!(paradas(&linha(ev)).is_empty());
    // A short queue makes no stop.
    let mut ev = vec![estado(1.0, 2, State::Processing)];
    ev.extend(chegam(40.0, 1, u64::from(FILA_MINIMA) - 1));
    assert!(paradas(&linha(ev)).is_empty());
}

#[test]
fn primeiro_bloqueio_e_primeira_quebra() {
    let ev = vec![
        estado(1.0, 2, State::Processing),
        estado(30.0, 2, State::Blocked),
        estado(35.0, 2, State::Processing),
        estado(50.0, 2, State::Blocked),
        estado(70.0, 4, State::WaitingRepair),
        estado(90.0, 4, State::Down),
    ];
    let v = paradas(&linha(ev));
    assert_eq!(v.len(), 2);
    let b = &v[0];
    assert_eq!(
        (b.t, b.tipo, b.maquina.as_str()),
        (30.0, Tipo::Bloqueio, "maquina")
    );
    assert_eq!(
        b.opcoes[b.certa],
        Causa::Bloqueada {
            maquina: "maquina".into(),
            depois: "pulmao".into()
        }
    );
    let q = &v[1];
    assert_eq!(
        (q.t, q.tipo, q.objeto.as_str()),
        (70.0, Tipo::Quebra, "fresa")
    );
    assert_eq!(
        q.opcoes[q.certa],
        Causa::Quebrada {
            maquina: "fresa".into()
        }
    );
    // A blocked queue or source is no machine: no stop.
    let ev = vec![
        estado(1.0, 1, State::Blocked),
        estado(2.0, 0, State::Blocked),
    ];
    assert!(paradas(&linha(ev)).is_empty());
    // Two stops at about the same instant are one; the right answer changes place from
    // one stop to the next.
    let ev = vec![
        estado(10.0, 2, State::Blocked),
        estado(10.5, 4, State::Down),
    ];
    assert_eq!(paradas(&linha(ev)).len(), 1);
    let ev = vec![
        estado(10.0, 2, State::Blocked),
        estado(60.0, 4, State::Down),
    ];
    let v = paradas(&linha(ev));
    assert_eq!(v.len(), 2);
    assert_ne!(v[0].certa, v[1].certa);
    // On disk and back.
    let lida: Vec<Parada> = serde_json::from_str(&serde_json::to_string(&v).unwrap()).unwrap();
    assert_eq!(lida, v);
}

#[test]
fn paradas_nas_missoes_da_campanha() {
    let p = pacote();
    // Mission 1.1: a queue in front of the drill, which does not keep up.
    let m = p.missao("ato1/furadeira").unwrap();
    let v = paradas(&replay(m, "ra001", &m.missao.decisoes_iniciais()).unwrap());
    let fila = v
        .iter()
        .find(|x| x.tipo == Tipo::Fila)
        .expect("a parada da fila");
    assert_eq!(fila.maquina, "furacao");
    assert!(matches!(fila.opcoes[fila.certa], Causa::NaoDaConta { .. }));
    // Mission 3.2: a lathe blocked by the full buffer of the milling machine.
    let m = p.missao("ato3/pulmao").unwrap();
    let v = paradas(&replay(m, "ra001", &m.missao.decisoes_iniciais()).unwrap());
    let b = v
        .iter()
        .find(|x| x.tipo == Tipo::Bloqueio)
        .expect("o bloqueio");
    assert_eq!(b.maquina, "torno");
    assert_eq!(
        b.opcoes[b.certa],
        Causa::Bloqueada {
            maquina: "torno".into(),
            depois: "pulmao".into()
        }
    );
    // Mission 3.3: a machine that breaks down.
    let m = p.missao("ato3/manutencao").unwrap();
    let v = paradas(&replay(m, "ra001", &m.missao.decisoes_iniciais()).unwrap());
    assert!(v.iter().any(|x| x.tipo == Tipo::Quebra), "{v:#?}");
    // Every mission with a model that runs: at most three stops, in order, each with three
    // answers about one machine of the model and the right one among them.
    for mc in &p.missoes {
        if mc.missao.modelagem.is_some() {
            continue;
        }
        let Ok(r) = replay(mc, "ra001", &mc.missao.decisoes_iniciais()) else {
            continue;
        };
        let v = paradas(&r);
        assert!(v.len() <= MAX_PARADAS, "{}", mc.missao.id);
        assert!(v.windows(2).all(|w| w[0].t < w[1].t), "{}", mc.missao.id);
        for x in &v {
            assert_eq!(x.opcoes.len(), 3, "{}", mc.missao.id);
            assert!(x.certa < 3);
            assert!(r.blocks.iter().any(|b| b.name == x.maquina));
            assert!(x.opcoes.iter().all(|o| o.maquina() == x.maquina));
            assert!(x.t >= 0.0 && x.t <= r.stop_time);
        }
    }
    // The package turns them off; an exam never has them.
    let mut pc = p.pacote.clone();
    assert!(pc.paradas());
    pc.interacao = Interacao {
        paradas: false,
        ..Default::default()
    };
    assert!(!pc.paradas());
    let lido: Interacao = ron::from_str("(medalhas: false)").unwrap();
    assert!(lido.paradas && !lido.medalhas);
}
