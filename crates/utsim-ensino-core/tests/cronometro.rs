//! The stopwatch on the scene (ED8): the true cycles of the observation, the sample timed
//! by the student and the sample against the model.

use utsim_ensino_core::campanha::carregar_campanha;
use utsim_ensino_core::cronometro::{Amostra, Ciclo, Cronometro, MAX_LEITURAS, ciclos, conferir};
use utsim_ensino_core::missao::Calculo;
use utsim_ensino_core::motor::{observacao, replay};
use utsim_ensino_core::pacote::PacoteCarregado;
use utsim_ensino_core::validar::validar_missao;

fn pacote() -> PacoteCarregado {
    carregar_campanha().unwrap_or_else(|e| panic!("{}", e.join("\n")))
}

/// A sample that times cycles `quais` with a delay at the start and at the end.
fn amostra(cs: &[Ciclo], quais: std::ops::Range<usize>, no_inicio: f64, no_fim: f64) -> Amostra {
    let mut a = Amostra::default();
    for c in &cs[quais] {
        assert!(a.marcar(c.inicio + no_inicio, c.fim + no_fim));
    }
    a
}

#[test]
fn quem_marca_os_ciclos_certos_recupera_o_tempo_do_modelo() {
    let p = pacote();
    let mc = p.missao("ato6/cronometragem").unwrap();
    let cron = mc.missao.cronometro.as_ref().expect("o cronômetro da 6.4");
    assert_eq!(cron.objeto, "aperto");
    let rep = observacao(mc, "ra001").unwrap();
    assert_eq!(rep.stop_time, 1800.0);
    let cs = ciclos(&rep, "aperto");
    // One piece every 30 s, half an hour of observation.
    assert!((55..=60).contains(&cs.len()), "{}", cs.len());
    for w in cs.windows(2) {
        // One piece at a time, and the station rests between two cycles.
        assert!(w[0].fim <= w[1].inicio);
    }
    for c in &cs {
        assert!((18.0..33.0).contains(&c.tempo()), "{c:?}");
    }
    // The observation is the same for the student and for whoever checks it, and its
    // first minutes are the animation of the mission.
    assert_eq!(ciclos(&observacao(mc, "ra001").unwrap(), "aperto"), cs);
    let curto = ciclos(
        &replay(mc, "ra001", &mc.missao.decisoes_iniciais()).unwrap(),
        "aperto",
    );
    assert!(curto.len() >= 18);
    assert_eq!(curto[..], cs[..curto.len()]);
    assert!(ciclos(&rep, "nada").is_empty());

    // The student who marks every start and every end at the right instant: the sample
    // is the cycles themselves, and its mean is the time of the model (25,5 s) within
    // the 5 % the mission aims at.
    let a = amostra(&cs, 0..12, 0.0, 0.0);
    assert_eq!(a.n(), 12);
    let c = conferir(&a, &cs);
    assert_eq!(c.ciclos, cs.len());
    assert_eq!((c.sem_ciclo, c.repetidas), (0, 0));
    assert!(c.erro_de_leitura.unwrap() < 1e-9 && c.vies.unwrap().abs() < 1e-9);
    assert!((a.media().unwrap() - c.media_dos_medidos.unwrap()).abs() < 1e-9);
    let verdadeira = c.media_verdadeira.unwrap();
    assert!((verdadeira - 25.5).abs() < 0.5, "{verdadeira}");
    assert!((c.desvio_verdadeiro.unwrap() - 1.6).abs() < 0.5);
    assert!(c.erro_da_media(&a).unwrap().abs() < cron.erro);
    // With the whole observation the sample is the truth.
    let tudo = amostra(&cs, 0..cs.len(), 0.0, 0.0);
    assert!(conferir(&tudo, &cs).erro_da_media(&tudo).unwrap().abs() < 1e-9);
    // The cycles to time, from the sample as the pilot: enough for this station.
    let n = a.ciclos_necessarios(cron.erro).unwrap();
    assert!((1..=12).contains(&n), "{n}");
    // The recipes are those of the calculation questions of the mission.
    let tempos = a.tempos();
    let igual = |x: f64, y: f64| (x - y).abs() < 1e-9;
    assert!(igual(
        a.tempo_normal(1.1).unwrap(),
        Calculo::TempoNormal {
            tempos: tempos.clone(),
            ritmo: 1.1
        }
        .valor()
    ));
    assert!(igual(
        a.tempo_padrao(1.1, 0.15).unwrap(),
        Calculo::TempoPadrao {
            tempos: tempos.clone(),
            ritmo: 1.1,
            tolerancia: 0.15
        }
        .valor()
    ));
    assert!(igual(
        n as f64,
        Calculo::Ciclos {
            tempos,
            erro: cron.erro
        }
        .valor()
    ));
}

#[test]
fn erro_de_leitura_e_leituras_erradas() {
    let p = pacote();
    let mc = p.missao("ato6/cronometragem").unwrap();
    let cs = ciclos(&observacao(mc, "").unwrap(), "aperto");
    // The same delay at the start and at the end cancels out: the times are right.
    let atrasado = amostra(&cs, 0..10, 0.4, 0.4);
    let c = conferir(&atrasado, &cs);
    assert!(c.erro_de_leitura.unwrap() < 1e-9);
    // A late end alone reads long, by that much.
    let longo = amostra(&cs, 0..10, 0.0, 0.5);
    let c = conferir(&longo, &cs);
    assert!((c.vies.unwrap() - 0.5).abs() < 1e-9);
    assert!((c.erro_de_leitura.unwrap() - 0.5).abs() < 1e-9);
    assert!((longo.media().unwrap() - c.media_dos_medidos.unwrap() - 0.5).abs() < 1e-9);
    assert_eq!(c.leituras[3].ciclo, Some(cs[3]));
    assert!((c.leituras[3].erro.unwrap() - 0.5).abs() < 1e-9);

    // A reading with the station idle, a cycle timed twice, and a reading that ran over
    // the next cycle (it stays with the cycle it covers most of).
    let mut a = Amostra::default();
    assert!(a.marcar(cs[0].inicio, cs[0].fim));
    assert!(a.marcar(cs[0].inicio + 1.0, cs[0].fim));
    let folga = (cs[0].fim + cs[1].inicio) / 2.0;
    assert!(a.marcar(cs[0].fim + 0.1, folga));
    assert!(a.marcar(cs[2].inicio, cs[3].inicio + 2.0));
    let c = conferir(&a, &cs);
    assert_eq!((c.sem_ciclo, c.repetidas), (1, 1));
    assert_eq!(c.leituras[2].ciclo, None);
    assert_eq!(c.leituras[2].erro, None);
    assert_eq!(c.leituras[3].ciclo, Some(cs[2]));
    assert!(c.leituras[3].erro.unwrap() > 4.0);
    // The cycles timed: the first and the third, each once.
    let esperado = (cs[0].tempo() + cs[2].tempo()) / 2.0;
    assert!((c.media_dos_medidos.unwrap() - esperado).abs() < 1e-9);

    // What is not a reading.
    let mut a = Amostra::default();
    assert!(!a.marcar(10.0, 10.0));
    assert!(!a.marcar(10.0, 9.0));
    assert!(!a.marcar(f64::NAN, 9.0));
    assert_eq!(a.n(), 0);
    assert_eq!(
        (a.media(), a.desvio(), a.ciclos_necessarios(0.05)),
        (None, None, None)
    );
    let vazio = conferir(&a, &cs);
    assert_eq!(
        (vazio.erro_de_leitura, vazio.media_dos_medidos),
        (None, None)
    );
    assert!(vazio.erro_da_media(&a).is_none());
    assert!(a.marcar(0.0, 25.0));
    // One reading has a mean and no deviation.
    assert_eq!((a.media(), a.desvio()), (Some(25.0), None));
    for i in 1..MAX_LEITURAS {
        assert!(a.marcar(i as f64 * 30.0, i as f64 * 30.0 + 25.0));
    }
    assert!(!a.marcar(1e6, 1e6 + 25.0));
    assert_eq!(a.n(), MAX_LEITURAS);
    // On disk and back.
    let lida: Amostra = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
    assert_eq!(lida, a);
}

#[test]
fn cronometro_na_missao() {
    let p = pacote();
    let mc = p.missao("ato6/cronometragem").unwrap();
    // The other missions have none.
    assert_eq!(
        p.missoes
            .iter()
            .filter(|m| m.missao.cronometro.is_some())
            .count(),
        1
    );
    // What the mission may leave out.
    let c: Cronometro = ron::from_str("(objeto: \"aperto\")").unwrap();
    assert_eq!((c.minimo, c.erro, c.duracao), (5, 0.05, None));
    // A mission without the field writes no field.
    let mut sem = mc.missao.clone();
    sem.cronometro = None;
    assert!(!ron::to_string(&sem).unwrap().contains("cronometro"));
    // Checked against the model: the object exists and is a machine.
    let erro = |c: Cronometro| {
        let mut m = mc.missao.clone();
        m.cronometro = Some(c);
        validar_missao(&m, &mc.modelo)
            .err()
            .unwrap_or_default()
            .join("; ")
    };
    let certo = mc.missao.cronometro.clone().unwrap();
    assert_eq!(erro(certo.clone()), "");
    let com = |f: &dyn Fn(&mut Cronometro)| {
        let mut c = certo.clone();
        f(&mut c);
        erro(c)
    };
    assert!(com(&|c| c.objeto = "nada".into()).contains("não existe"));
    assert!(com(&|c| c.objeto = "fila".into()).contains("processador"));
    assert!(com(&|c| c.minimo = 1).contains("mínimo"));
    assert!(com(&|c| c.erro = 0.0).contains("fração"));
    assert!(com(&|c| c.duracao = Some(0.0)).contains("duração"));
}
