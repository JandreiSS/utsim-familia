//! The class mode (ED7): the steps of a mission on the projector, the votes of the class
//! before and after the talk in pairs, the prediction of the class and the table of votes.

use utsim_ensino_core::aula::{
    Aula, CABECALHO_ATA, Cedula, MAX_PALPITES, Passo, Sessao, VALIDADE_MS, Votos, csv,
    ler_palpites, passos, perguntas, serve, votantes,
};
use utsim_ensino_core::campanha::carregar_campanha;
use utsim_ensino_core::motor::simular;
use utsim_ensino_core::nota::{RespostaPrevisao, Tentativa, corrigir};
use utsim_ensino_core::pacote::PacoteCarregado;

fn pacote() -> PacoteCarregado {
    carregar_campanha().unwrap_or_else(|e| panic!("{}", e.join("\n")))
}

#[test]
fn passos_de_cada_missao() {
    let p = pacote();
    let m = p.missao("ato1/furadeira").unwrap();
    assert!(serve(m));
    assert_eq!(
        passos(&m.missao),
        vec![
            Passo::Situacao,
            Passo::Previsao,
            Passo::Decisao,
            Passo::Rodada,
            Passo::Confronto
        ]
    );
    // A modelling mission asks for a file of each student: not led in class.
    assert!(!serve(p.missao("ato7/padaria").unwrap()));
    for mc in &p.missoes {
        let v = passos(&mc.missao);
        assert_eq!(v.first(), Some(&Passo::Situacao), "{}", mc.missao.id);
        assert_eq!(v.last(), Some(&Passo::Confronto), "{}", mc.missao.id);
        assert!(v.windows(2).all(|w| w[0] < w[1]), "{}", mc.missao.id);
        assert_eq!(
            v.contains(&Passo::Previsao),
            !mc.missao.previsao.is_empty(),
            "{}",
            mc.missao.id
        );
        // One question per prediction, and a question to vote on has two options or more.
        let qs = perguntas(&mc.missao);
        assert_eq!(qs.len(), mc.missao.previsao.len(), "{}", mc.missao.id);
        for q in &qs {
            assert!(q.opcoes.len() != 1, "{}: {}", mc.missao.id, q.id);
            assert!(!q.texto.is_empty());
        }
    }
}

#[test]
fn votos_antes_e_depois_da_conversa() {
    let mut v = Votos::nova(3);
    assert_eq!(v.total(0), 0);
    assert_eq!(v.mais_votada(), None);
    assert!(!v.empate());
    // No second vote before a first count.
    assert!(!v.votar_de_novo());
    v.votacoes[0] = vec![14, 10, 6];
    assert_eq!(v.total(0), 30);
    assert!((v.fracao(0, 1) - 10.0 / 30.0).abs() < 1e-12);
    assert_eq!(v.mais_votada(), Some(0));
    assert_eq!(v.acertos(0, 1), (10, 30));
    assert_eq!(v.ganho(1), None);
    // The talk in pairs: the first count stays, and the class votes once more.
    assert!(v.votar_de_novo());
    assert!(!v.votar_de_novo());
    // The second vote has no hands yet: the first one still tells the class.
    assert_eq!(v.ultima(), Some(0));
    assert_eq!(v.mais_votada(), Some(0));
    v.votacoes[1] = vec![6, 21, 3];
    assert_eq!(v.ultima(), Some(1));
    assert_eq!(v.mais_votada(), Some(1));
    assert_eq!(v.acertos(1, 1), (21, 30));
    assert!((v.ganho(1).unwrap() - (70.0 - 100.0 / 3.0)).abs() < 1e-9);
    // A tie at the top: the class has no prediction.
    v.votacoes[1] = vec![12, 12, 6];
    assert!(v.empate());
    assert_eq!(v.mais_votada(), None);
    v.apagar_segunda();
    assert_eq!(v.votacoes.len(), 1);
    assert_eq!(v.mais_votada(), Some(0));
    // An option out of range counts nothing.
    assert_eq!(v.fracao(0, 9), 0.0);
    assert_eq!(v.acertos(5, 0), (0, 0));
}

#[test]
fn palpites_de_um_numero() {
    assert_eq!(ler_palpites("0,5; 0.8;  0,95"), vec![0.5, 0.8, 0.95]);
    assert_eq!(ler_palpites("12 15;abc; 20"), vec![12.0, 15.0, 20.0]);
    assert!(ler_palpites("").is_empty());
    let muitos = (0..40).map(|i| i.to_string()).collect::<Vec<_>>().join(";");
    assert_eq!(ler_palpites(&muitos).len(), MAX_PALPITES);
    let mut v = Votos::nova(0);
    assert!(v.votacoes.is_empty());
    assert_eq!(v.mediana(), None);
    v.palpites = vec![0.9, 0.5, 0.7];
    assert_eq!(v.mediana(), Some(0.7));
    v.palpites.push(0.8);
    assert_eq!(v.mediana(), Some(0.75));
    assert_eq!(v.dentro(0.72, 0.08), (2, 4));
}

#[test]
fn previsao_da_turma_e_ata() {
    let p = pacote();
    let mc = p.missao("ato1/furadeira").unwrap();
    let mut aula = Aula::nova(&mc.missao);
    assert!(!aula.tem_votos());
    assert!(aula.previsao_da_turma(&mc.missao).is_empty());
    assert!(
        aula.ata("2027-03-01 08:00", "campanha", &mc.missao, None)
            .is_empty()
    );
    {
        let v = aula.votos.get_mut("gargalo").unwrap();
        v.votacoes[0] = vec![14, 10, 6];
        assert!(v.votar_de_novo());
        v.votacoes[1] = vec![6, 21, 3];
    }
    assert!(aula.tem_votos());
    let previsoes = aula.previsao_da_turma(&mc.missao);
    assert_eq!(
        previsoes.get("gargalo"),
        Some(&RespostaPrevisao::Escolha(1))
    );
    // The run of the class: its prediction, and the decision that solves the mission.
    let t = Tentativa {
        decisoes: [("furacao".to_string(), 2.0)].into_iter().collect(),
        previsoes,
        ..Default::default()
    };
    let sim = simular(mc, "prof", &t.decisoes, &|_| true).unwrap();
    let r = corrigir(&mc.missao, &p.pacote.pesos, &sim, &t).unwrap();
    assert!(r.previsoes[0].certa);
    let certa = r.previsoes[0].esperado_numero as usize;
    assert_eq!(certa, 1);
    let v = &aula.votos["gargalo"];
    assert_eq!(v.acertos(0, certa), (10, 30));
    assert_eq!(v.acertos(1, certa), (21, 30));
    // Before a run the table does not say which is right; after it, it does.
    let antes = aula.ata("2027-03-01 08:00", "campanha", &mc.missao, None);
    assert_eq!(antes.len(), 3);
    assert!(antes.iter().all(|l| l.certa.is_none()));
    let ata = aula.ata("2027-03-01 08:00", "campanha", &mc.missao, Some(&r));
    assert_eq!(ata.len(), 3);
    assert_eq!(ata[1].resposta, "Furação");
    assert_eq!(ata[1].certa, Some(true));
    assert_eq!(ata[0].certa, Some(false));
    assert_eq!(ata[1].votos, vec![10, 21]);
    let texto = csv(&ata);
    assert_eq!(texto.lines().count(), 3);
    assert_eq!(
        texto.lines().nth(1).unwrap(),
        "2027-03-01 08:00;campanha;ato1/furadeira;gargalo;Furação;1;10;21"
    );
    for l in texto.lines() {
        assert_eq!(l.split(';').count(), CABECALHO_ATA.split(';').count());
    }
    // On disk and back (the votes by the class folder, later, travel like this).
    let lido: Aula = serde_json::from_str(&serde_json::to_string(&aula).unwrap()).unwrap();
    assert_eq!(lido, aula);
}

#[test]
fn turma_que_preve_um_numero() {
    let p = pacote();
    let mc = p.missao("ato6/celula").unwrap();
    let qs = perguntas(&mc.missao);
    assert!(qs[0].opcoes.is_empty());
    let mut aula = Aula::nova(&mc.missao);
    aula.votos.get_mut("ocupacao").unwrap().palpites = ler_palpites("0,5; 0,7; 0,95");
    assert!(aula.tem_votos());
    assert_eq!(
        aula.previsao_da_turma(&mc.missao).get("ocupacao"),
        Some(&RespostaPrevisao::Valor(0.7))
    );
    let ata = aula.ata("2027-03-01 08:00", "campanha", &mc.missao, None);
    assert_eq!(ata.len(), 3);
    assert_eq!(ata[0].votos, vec![1]);
    // A label with the separator is quoted.
    let mut l = ata[0].clone();
    l.resposta = "a;b \"c\"".into();
    assert!(csv(&[l]).contains("\"a;b \"\"c\"\"\""));
}

/// The ballots of `n` students of class `sessao`: student `i` answers `voto(i)` to
/// `pergunta` in vote `votacao`.
fn cedulas(
    sessao: &str,
    n: usize,
    pergunta: &str,
    votacao: usize,
    voto: impl Fn(usize) -> RespostaPrevisao,
) -> Vec<Cedula> {
    (0..n)
        .map(|i| {
            let mut c = Cedula::nova(sessao, &format!("ra{i:03}"));
            assert!(c.votar(pergunta, votacao, voto(i)));
            c
        })
        .collect()
}

#[test]
fn votos_dos_apps_dos_alunos() {
    let p = pacote();
    let mc = p.missao("ato1/furadeira").unwrap();
    let mut aula = Aula::nova(&mc.missao);
    let s = Sessao::montar(
        "s1",
        1_000,
        "campanha",
        "1.1 A furadeira",
        &mc.missao,
        &aula,
        true,
        None,
    );
    assert_eq!(s.missao, "ato1/furadeira");
    assert_eq!(s.perguntas.len(), 1);
    assert_eq!(s.perguntas[0].pergunta.id, "gargalo");
    assert_eq!(s.perguntas[0].pergunta.opcoes.len(), 3);
    assert_eq!(s.perguntas[0].votacao, 0);
    assert!(s.aberta && s.gabarito.is_empty());
    // A class left open is over after some hours; a newer format is not followed.
    assert!(s.vale(1_000) && s.vale(1_000 + VALIDADE_MS - 1));
    assert!(!s.vale(1_000 + VALIDADE_MS));
    let mut novo = s.clone();
    novo.formato += 1;
    assert!(!novo.vale(1_000));
    // On disk and back.
    let lida: Sessao = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(lida, s);

    // Thirty students vote from their apps: 14, 10 and 6.
    let primeira = |i: usize| {
        RespostaPrevisao::Escolha(if i < 14 {
            0
        } else if i < 24 {
            1
        } else {
            2
        })
    };
    let mut cs = cedulas("s1", 30, "gargalo", 0, primeira);
    // What does not count: the ballot of another class, an option that does not exist, a
    // number where a choice is asked, and a second ballot of the same student (the last
    // one stands).
    cs.extend(cedulas("s0", 5, "gargalo", 0, |_| {
        RespostaPrevisao::Escolha(2)
    }));
    cs.extend(cedulas("s1", 1, "gargalo", 0, |_| {
        RespostaPrevisao::Escolha(0)
    }));
    let mut fora = Cedula::nova("s1", "ra900");
    fora.votar("gargalo", 0, RespostaPrevisao::Escolha(9));
    cs.push(fora);
    let mut numero = Cedula::nova("s1", "ra901");
    numero.votar("gargalo", 0, RespostaPrevisao::Valor(1.0));
    cs.push(numero);
    assert_eq!(votantes("s1", &cs), 32);
    assert!(aula.receber(&mc.missao, "s1", &cs));
    assert_eq!(aula.votos["gargalo"].votacoes, vec![vec![14, 10, 6]]);
    // The same ballots again change nothing.
    assert!(!aula.receber(&mc.missao, "s1", &cs));

    // The vote after the talk in pairs: the first count stays, the second is counted
    // from the second answer of each ballot.
    assert!(aula.votos.get_mut("gargalo").unwrap().votar_de_novo());
    let s2 = Sessao::montar(
        "s1",
        1_000,
        "campanha",
        "1.1 A furadeira",
        &mc.missao,
        &aula,
        true,
        None,
    );
    assert_eq!(s2.perguntas[0].votacao, 1);
    assert_eq!(aula.votos["gargalo"].total(1), 0);
    // The repeated ballot goes away: each student has one file in the folder.
    assert_eq!(cs.remove(35).aluno, "ra000");
    for (i, c) in cs.iter_mut().take(30).enumerate() {
        let segunda = if i < 6 {
            0
        } else if i < 27 {
            1
        } else {
            2
        };
        assert!(c.votar("gargalo", 1, RespostaPrevisao::Escolha(segunda)));
        assert_eq!(c.voto("gargalo", 0), Some(primeira(i)));
    }
    assert!(aula.receber(&mc.missao, "s1", &cs));
    assert_eq!(
        aula.votos["gargalo"].votacoes,
        vec![vec![14, 10, 6], vec![6, 21, 3]]
    );
    assert_eq!(
        aula.previsao_da_turma(&mc.missao).get("gargalo"),
        Some(&RespostaPrevisao::Escolha(1))
    );
    // There is no third vote.
    assert!(!cs[0].votar("gargalo", 2, RespostaPrevisao::Escolha(0)));

    // At the confrontation the class file brings the right answer.
    let t = Tentativa {
        decisoes: [("furacao".to_string(), 2.0)].into_iter().collect(),
        previsoes: aula.previsao_da_turma(&mc.missao),
        ..Default::default()
    };
    let sim = simular(mc, "prof", &t.decisoes, &|_| true).unwrap();
    let r = corrigir(&mc.missao, &p.pacote.pesos, &sim, &t).unwrap();
    let s3 = Sessao::montar(
        "s1",
        1_000,
        "campanha",
        "1.1 A furadeira",
        &mc.missao,
        &aula,
        false,
        Some(&r),
    );
    let g = &s3.gabarito["gargalo"];
    assert_eq!(g.opcao, Some(1));
    assert!(g.acertou(RespostaPrevisao::Escolha(1)));
    assert!(!g.acertou(RespostaPrevisao::Escolha(0)));
    assert!(!g.acertou(RespostaPrevisao::Valor(1.0)));
    let lida: Sessao = serde_json::from_str(&serde_json::to_string(&s3).unwrap()).unwrap();
    assert_eq!(lida, s3);
}

#[test]
fn palpites_dos_apps_dos_alunos() {
    let p = pacote();
    let mc = p.missao("ato6/celula").unwrap();
    let mut aula = Aula::nova(&mc.missao);
    let s = Sessao::montar("s1", 0, "campanha", "6.1", &mc.missao, &aula, true, None);
    assert!(s.perguntas[0].pergunta.opcoes.is_empty());
    // More guesses than the teacher could type: every student sends one.
    let cs = cedulas("s1", 30, "ocupacao", 0, |i| {
        RespostaPrevisao::Valor(0.40 + 0.02 * i as f64)
    });
    assert!(cs.len() > MAX_PALPITES);
    assert!(aula.receber(&mc.missao, "s1", &cs));
    assert_eq!(aula.votos["ocupacao"].palpites.len(), 30);
    let meio = aula.votos["ocupacao"].mediana().unwrap();
    assert!((meio - 0.69).abs() < 1e-9);
    assert_eq!(
        aula.previsao_da_turma(&mc.missao).get("ocupacao"),
        Some(&RespostaPrevisao::Valor(meio))
    );
    // A ballot without answers is not a voter.
    let vazia = Cedula::nova("s1", "ra999");
    assert!(!vazia.tem_votos());
    assert_eq!(votantes("s1", &[vazia]), 0);
    // A number within the range is right.
    let t = Tentativa {
        previsoes: aula.previsao_da_turma(&mc.missao),
        ..Default::default()
    };
    let sim = simular(mc, "prof", &mc.missao.completar(&t.decisoes), &|_| true).unwrap();
    let r = corrigir(&mc.missao, &p.pacote.pesos, &sim, &t).unwrap();
    let s = Sessao::montar(
        "s1",
        0,
        "campanha",
        "6.1",
        &mc.missao,
        &aula,
        false,
        Some(&r),
    );
    let g = &s.gabarito["ocupacao"];
    assert_eq!(g.opcao, None);
    assert!(g.acertou(RespostaPrevisao::Valor(g.numero)));
    assert!(!g.acertou(RespostaPrevisao::Valor(g.numero + g.faixa * 2.0 + 1.0)));
}
