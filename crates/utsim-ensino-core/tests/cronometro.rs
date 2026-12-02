//! The stopwatch on the scene (ED8): the true cycles of the observation, the sample timed
//! by the student and the sample against the model.

use utsim_ensino_core::campanha::carregar_campanha;
use utsim_ensino_core::cronometro::{
    Amostra, Ciclo, Cronometro, DESEMPENHO_AMOSTRA_CURTA, DESEMPENHO_NAO_ACEITA, MAX_LEITURAS,
    QuestaoAmostra, ciclos, conferir,
};
use utsim_ensino_core::missao::{Calculo, Previsao};
use utsim_ensino_core::motor::{ciclos_avaliados, observacao, replay, simular};
use utsim_ensino_core::nota::{RespostaPrevisao, Resultado, Tentativa, corrigir};
use utsim_ensino_core::pacote::{MissaoCarregada, PacoteCarregado};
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
    // In 6.4 it is practice; only 6.5 grades the sample.
    assert!(mc.missao.cronometro_avaliado().is_none());
    let com: Vec<&str> = p
        .missoes
        .iter()
        .filter(|m| m.missao.cronometro.is_some())
        .map(|m| m.missao.id.as_str())
        .collect();
    assert_eq!(com, ["ato6/cronometragem", "ato6/cronoanalise"]);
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

/// The attempt of a student of mission 6.5 with sample `a`: every answer computed from
/// the sample itself, and the two right justifications.
fn tentativa_com(mc: &MissaoCarregada, a: &Amostra) -> Tentativa {
    let mut t = Tentativa {
        amostra: Some(a.clone()),
        justificativas: vec![Some(0), Some(0)],
        ..Default::default()
    };
    for q in &mc.missao.previsao {
        if let Previsao::Amostra { id, questao, .. } = q
            && let Some(v) = questao.valor(a)
        {
            t.previsoes.insert(id.clone(), RespostaPrevisao::Valor(v));
        }
    }
    t
}

fn nota(p: &PacoteCarregado, mc: &MissaoCarregada, aluno: &str, t: &Tentativa) -> Resultado {
    let sim = simular(mc, aluno, &t.decisoes, &|_| true).unwrap();
    corrigir(&mc.missao, &p.pacote.pesos, &sim, t).unwrap()
}

/// The first cycles of the observation, as many as the sample itself asks for (never
/// fewer than the minimum of the mission).
fn amostra_do_tamanho_certo(cs: &[Ciclo], minimo: usize, erro: f64) -> Amostra {
    let mut n = minimo;
    loop {
        let a = amostra(cs, 0..n, 0.0, 0.0);
        match a.ciclos_necessarios(erro) {
            Some(k) if (k as usize) > n && (k as usize) <= cs.len() => n = k as usize,
            _ => return a,
        }
    }
}

#[test]
fn a_amostra_vale_nota_na_missao_6_5() {
    let p = pacote();
    let mc = p.missao("ato6/cronoanalise").unwrap();
    let cron = mc.missao.cronometro_avaliado().expect("vale nota").clone();
    assert_eq!((cron.minimo, cron.erro), (10, 0.05));
    // Each student has a station of their own: the true time differs.
    let cs = ciclos_avaliados(mc, "ra001").unwrap();
    let outro = ciclos_avaliados(mc, "ra002").unwrap();
    assert!(cs.len() >= 60 && outro.len() >= 60);
    let media = |v: &[Ciclo]| v.iter().map(Ciclo::tempo).sum::<f64>() / v.len() as f64;
    assert!((media(&cs) - media(&outro)).abs() > 0.05);
    assert!((19.0..25.0).contains(&media(&cs)));
    // The station rests between two cycles: every end and every start can be marked.
    assert!(cs.windows(2).all(|w| w[1].inicio > w[0].fim));
    // The practice mission gives no cycles to the grade.
    assert!(
        ciclos_avaliados(p.missao("ato6/cronometragem").unwrap(), "ra001")
            .unwrap()
            .is_empty()
    );

    // The student who marks the right instants, with the sample of the size its own
    // numbers ask for: sample accepted, every answer right, the mission solved.
    let a = amostra_do_tamanho_certo(&cs, cron.minimo, cron.erro);
    assert!(a.n() >= cron.minimo);
    let t = tentativa_com(mc, &a);
    assert_eq!(t.previsoes.len(), 4);
    let r = nota(&p, mc, "ra001", &t);
    let ra = r.amostra.as_ref().expect("a amostra na nota");
    assert!(ra.aceita, "{ra:?}");
    assert_eq!(ra.n, a.n());
    assert!(ra.erro_de_leitura.unwrap() < 1e-9);
    assert!(ra.erro_da_media.unwrap().abs() <= cron.erro);
    assert_eq!(ra.desempenho, 1.0);
    assert!(r.previsoes.iter().all(|x| x.certa), "{:?}", r.previsoes);
    assert!(r.resolvida);
    assert_eq!((r.estrelas, r.nota), (3, 100.0));
    assert_eq!(r.desempenho, 1.0);
    // The answers are those of the sample: the mean of the readings, and so on.
    assert!((r.previsoes[0].esperado_numero - a.media().unwrap()).abs() < 1e-9);
    assert!((r.previsoes[2].esperado_numero - a.tempo_padrao(0.95, 0.12).unwrap()).abs() < 1e-9);

    // Marking right is enough most of the time, as the 95 % of the recipe promises: of
    // twenty students, each with a station, at least sixteen have the sample accepted.
    let aceitas = (0..20)
        .filter(|i| {
            let aluno = format!("aluno{i:02}");
            let cs = ciclos_avaliados(mc, &aluno).unwrap();
            let a = amostra_do_tamanho_certo(&cs, cron.minimo, cron.erro);
            nota(&p, mc, &aluno, &tentativa_com(mc, &a))
                .amostra
                .unwrap()
                .aceita
        })
        .count();
    assert!(aceitas >= 16, "{aceitas} de 20");

    // The same answers with the sample of another student are not this student's.
    let de_outro = amostra_do_tamanho_certo(&outro, cron.minimo, cron.erro);
    let r = nota(&p, mc, "ra001", &tentativa_com(mc, &de_outro));
    let ra = r.amostra.unwrap();
    assert!(
        ra.erro_de_leitura.unwrap() > 0.5 || ra.sem_ciclo > 0,
        "{ra:?}"
    );

    // An end marked 3 s late in every cycle: the mean is off, the sample is not accepted
    // and the mission is not solved, even with the answers right for that sample.
    let longa = amostra(&cs, 0..a.n(), 0.0, 3.0);
    let r = nota(&p, mc, "ra001", &tentativa_com(mc, &longa));
    let ra = r.amostra.as_ref().unwrap();
    assert!(!ra.aceita && ra.erro_da_media.unwrap() > cron.erro);
    assert!((ra.vies.unwrap() - 3.0).abs() < 1e-9);
    assert!(ra.desempenho < DESEMPENHO_NAO_ACEITA + 1e-12);
    assert!(r.previsoes.iter().all(|x| x.certa));
    assert!(!r.resolvida && r.estrelas == 0);
    assert!(r.nota < 100.0 && r.nota > 0.0);

    // Fewer readings than the mission asks for: the sample is worth nothing.
    let pouca = amostra(&cs, 0..cron.minimo - 1, 0.0, 0.0);
    let r = nota(&p, mc, "ra001", &tentativa_com(mc, &pouca));
    let ra = r.amostra.as_ref().unwrap();
    assert!(!ra.aceita && ra.desempenho == 0.0 && !r.resolvida);
    assert!(r.previsoes.iter().all(|x| x.certa));

    // A good sample with a wrong answer: not solved either.
    let mut t = tentativa_com(mc, &a);
    t.previsoes
        .insert("padrao".into(), RespostaPrevisao::Valor(1.0));
    let r = nota(&p, mc, "ra001", &t);
    assert!(r.amostra.as_ref().unwrap().aceita && !r.resolvida);
    assert!(!r.previsoes[2].certa);

    // No sample at all: no answer is right, and the screen has no number to show.
    let t = Tentativa {
        previsoes: tentativa_com(mc, &a).previsoes,
        ..Default::default()
    };
    let r = nota(&p, mc, "ra001", &t);
    assert!(r.previsoes.iter().all(|x| !x.certa && x.esperado == "?"));
    assert_eq!(r.amostra.as_ref().unwrap().n, 0);
    assert_eq!(r.nota, 0.0);
}

#[test]
fn amostra_curta_e_formato() {
    let p = pacote();
    let mc = p.missao("ato6/cronoanalise").unwrap();
    let cron = mc.missao.cronometro_avaliado().unwrap().clone();
    // A student for whom the first ten cycles give the right mean, though the sample
    // asks for more: accepted, and worth less than a sample of the right size.
    let curta = (0..40).find_map(|i| {
        let aluno = format!("aluno{i:02}");
        let cs = ciclos_avaliados(mc, &aluno).unwrap();
        let a = amostra(&cs, 0..cron.minimo, 0.0, 0.0);
        let r = nota(&p, mc, &aluno, &tentativa_com(mc, &a));
        let ra = r.amostra.clone().unwrap();
        (ra.aceita && ra.necessarios.unwrap() > ra.n as u64).then_some((r, ra))
    });
    let (r, ra) = curta.expect("algum aluno com a amostra curta aceita");
    assert_eq!(ra.desempenho, DESEMPENHO_AMOSTRA_CURTA);
    assert!(r.resolvida);
    assert_eq!(r.estrelas, 2);
    assert!(r.nota < 100.0);

    // The questions about a sample.
    let mut a = Amostra::default();
    for (i, x) in [20.0, 22.0, 24.0, 21.0, 23.0].iter().enumerate() {
        assert!(a.marcar(i as f64 * 40.0, i as f64 * 40.0 + x));
    }
    assert_eq!(QuestaoAmostra::Media.valor(&a), Some(22.0));
    let normal = QuestaoAmostra::TempoNormal { ritmo: 0.95 }
        .valor(&a)
        .unwrap();
    assert!((normal - 20.9).abs() < 1e-9);
    let padrao = QuestaoAmostra::TempoPadrao {
        ritmo: 0.95,
        tolerancia: 0.12,
    }
    .valor(&a)
    .unwrap();
    assert!((padrao - 23.408).abs() < 1e-9);
    // s = 1,5811; n = (1,96 × 1,5811 / (0,05 × 22))² = 7,94.
    assert_eq!(QuestaoAmostra::Ciclos { erro: 0.05 }.valor(&a), Some(8.0));
    assert_eq!(QuestaoAmostra::Media.valor(&Amostra::default()), None);
    // The table for a spreadsheet, as the data of the missions.
    let csv = a.csv();
    assert_eq!(csv.lines().count(), 6);
    assert_eq!(csv.lines().next(), Some("leitura;inicio;fim;tempo"));
    assert_eq!(csv.lines().nth(2), Some("2;40,0000;62,0000;22,0000"));

    // The attempt: no field without a sample (old attempts keep their signature), and the
    // sample goes and comes back.
    let sem = Tentativa::default();
    assert!(!serde_json::to_string(&sem).unwrap().contains("amostra"));
    let com = tentativa_com(mc, &a);
    let lida: Tentativa = serde_json::from_str(&serde_json::to_string(&com).unwrap()).unwrap();
    assert_eq!(lida, com);
    // The result of a mission without a graded sample has no field either.
    let m64 = p.missao("ato6/cronometragem").unwrap();
    let r = nota(&p, m64, "ra001", &Tentativa::default());
    assert!(r.amostra.is_none());
    assert!(!serde_json::to_string(&r).unwrap().contains("amostra"));

    // Not in an exam, and not led in class.
    assert!(!utsim_ensino_core::aula::serve(mc));
    assert!(utsim_ensino_core::aula::serve(m64));
    let regras = [utsim_ensino_core::prova::Regra {
        ato: Some(6),
        conceito: None,
        quantidade: 4,
    }];
    let sorteadas = utsim_ensino_core::prova::sortear(&p, &regras, 7).unwrap();
    assert_eq!(sorteadas.len(), 4);
    assert!(!sorteadas.contains(&"ato6/cronoanalise".to_string()));

    // A question about the sample asks for a stopwatch that grades it.
    let mut m = mc.missao.clone();
    m.cronometro.as_mut().unwrap().vale_nota = false;
    let erros = validar_missao(&m, &mc.modelo).unwrap_err().join("; ");
    assert!(erros.contains("vale_nota"), "{erros}");
    assert!(!ron::to_string(&m.cronometro).unwrap().contains("vale_nota"));

    // The cell of the teacher's matrix tells the sample of the attempt that counts.
    let cs = ciclos_avaliados(mc, "ra001").unwrap();
    let a = amostra_do_tamanho_certo(&cs, cron.minimo, cron.erro);
    let t = tentativa_com(mc, &a);
    let r = nota(&p, mc, "ra001", &t);
    let cel = utsim_ensino_core::turma::Celula::de(
        &[(t, r)],
        utsim_ensino_core::pacote::Registro::Melhor,
    )
    .unwrap();
    let (n, erro) = cel.amostra.expect("a amostra na célula");
    assert_eq!(n, a.n());
    assert!(erro.unwrap().abs() <= cron.erro);
}
