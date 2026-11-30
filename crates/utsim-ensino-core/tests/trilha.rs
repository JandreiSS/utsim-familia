//! Predict, observe, explain in every run (ED4): the direction of a measure from one graded
//! run to the next, the bet on it, the trail of the runs in the progress, what the teacher
//! sees of both, the objects of a prediction on the scene and the band of a numeric answer.

use utsim_ensino_core::campanha::carregar_campanha;
use utsim_ensino_core::cena::alvos_da_previsao;
use utsim_ensino_core::missao::Objetivo;
use utsim_ensino_core::motor::simular;
use utsim_ensino_core::nota::{
    Aposta, Direcao, RespostaPrevisao, Resultado, Tentativa, corrigir, direcao, principal,
};
use utsim_ensino_core::pacote::{MissaoCarregada, PacoteCarregado, Registro};
use utsim_ensino_core::progresso::{MAX_TRILHA, Progresso};
use utsim_ensino_core::turma::Celula;

fn pacote() -> PacoteCarregado {
    carregar_campanha().unwrap_or_else(|e| panic!("{}", e.join("\n")))
}

fn rodar(p: &PacoteCarregado, m: &MissaoCarregada, t: &Tentativa) -> Resultado {
    let sim = simular(m, "2027001", &t.decisoes, &|_| true).unwrap();
    corrigir(&m.missao, &p.pacote.pesos, &sim, t).unwrap()
}

fn tentativa(decisoes: &[(&str, f64)], rodada: u32) -> Tentativa {
    Tentativa {
        decisoes: decisoes.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
        rodada,
        ..Default::default()
    }
}

#[test]
fn direcao_pela_diferenca_pareada() {
    let antes = [10.0, 12.0, 11.0, 13.0, 12.5];
    // Every replication lower by about 4: better for "less is better", worse for "more".
    let depois = [6.0, 8.2, 7.1, 8.9, 8.4];
    assert_eq!(direcao(&antes, &depois, Objetivo::Menor), Direcao::Melhorou);
    assert_eq!(direcao(&antes, &depois, Objetivo::Maior), Direcao::Piorou);
    assert_eq!(direcao(&depois, &antes, Objetivo::Menor), Direcao::Piorou);
    // The same numbers: the same.
    assert_eq!(direcao(&antes, &antes, Objetivo::Menor), Direcao::Igual);
    // A difference that changes sign from one replication to the next is not told from
    // chance, although the means differ.
    let ruido = [10.6, 11.2, 11.9, 12.1, 13.0];
    assert_eq!(direcao(&antes, &ruido, Objetivo::Menor), Direcao::Igual);
    // Without pairs (other number of replications, or one only), the means decide.
    assert_eq!(direcao(&[10.0], &[9.0], Objetivo::Menor), Direcao::Melhorou);
    assert_eq!(
        direcao(&antes, &[20.0, 21.0], Objetivo::Menor),
        Direcao::Piorou
    );
    assert_eq!(direcao(&[5.0], &[5.0], Objetivo::Maior), Direcao::Igual);

    assert!(Aposta::Melhora.certa(Direcao::Melhorou));
    assert!(Aposta::Igual.certa(Direcao::Igual));
    assert!(Aposta::Piora.certa(Direcao::Piorou));
    assert!(!Aposta::Melhora.certa(Direcao::Igual));
    assert!(!Aposta::Piora.certa(Direcao::Melhorou));
}

/// The bet and the confidence are optional in an attempt: one written before them reads as
/// it was, and one without them is written as before (the signed journal keeps its form).
#[test]
fn tentativa_antiga_le_igual() {
    let antiga = r#"{"decisoes":{"furacao":2.0},"previsoes":{"gargalo":{"Escolha":1}},"justificativas":[0],"dicas":1,"rodada":3}"#;
    let t: Tentativa = serde_json::from_str(antiga).unwrap();
    assert_eq!(t.rodada, 3);
    assert_eq!((t.aposta, t.confianca), (None, None));
    let escrita = serde_json::to_string(&t).unwrap();
    assert!(
        !escrita.contains("aposta") && !escrita.contains("confianca"),
        "{escrita}"
    );
    let mut nova = t.clone();
    nova.aposta = Some(Aposta::Melhora);
    nova.confianca = Some(3);
    let lida: Tentativa = serde_json::from_str(&serde_json::to_string(&nova).unwrap()).unwrap();
    assert_eq!(lida, nova);
}

/// Mission 1.1 in three graded runs: the initial state, the second drilling machine (the
/// bottleneck: better) and a second painting booth instead (not the bottleneck). The trail
/// keeps each run, the direction against the one before and the bets.
#[test]
fn trilha_das_rodadas_com_as_apostas() {
    let p = pacote();
    let m = p.missao("ato1/furadeira").unwrap();
    let mut progresso = Progresso::default();
    let mut feitas: Vec<(Tentativa, Resultado)> = Vec::new();

    let mut t1 = tentativa(&[], 1);
    t1.previsoes
        .insert("gargalo".into(), RespostaPrevisao::Escolha(0));
    t1.confianca = Some(3);
    // A bet in the first run has nothing to compare with: it is dropped.
    t1.aposta = Some(Aposta::Piora);
    let r1 = rodar(&p, m, &t1);
    let medida = principal(&r1).expect("a medida principal");
    assert_eq!(medida.nome, "permanencia");
    assert_eq!(medida.amostras.len(), m.missao.rodadas.replicacoes as usize);
    let media = medida.amostras.iter().sum::<f64>() / medida.amostras.len() as f64;
    assert!((media - medida.aluno.media).abs() < 1e-9);
    progresso.registrar_passo(&m.missao.id, &t1, &r1);
    feitas.push((t1, r1));

    let mut t2 = tentativa(&[("furacao", 2.0)], 2);
    t2.aposta = Some(Aposta::Melhora);
    let r2 = rodar(&p, m, &t2);
    progresso.registrar_passo(&m.missao.id, &t2, &r2);
    feitas.push((t2, r2));

    let mut t3 = tentativa(&[("pintura", 2.0)], 3);
    t3.aposta = Some(Aposta::Melhora);
    let r3 = rodar(&p, m, &t3);
    progresso.registrar_passo(&m.missao.id, &t3, &r3);
    feitas.push((t3, r3));

    let reg = progresso.registro(&m.missao.id).unwrap();
    assert_eq!(reg.trilha.len(), 3);
    assert_eq!((reg.trilha[0].aposta, reg.trilha[0].direcao), (None, None));
    assert_eq!(reg.trilha[1].direcao, Some(Direcao::Melhorou));
    assert_eq!(reg.trilha[1].decisoes["furacao"], 2.0);
    assert!(reg.trilha[1].resolvida && !reg.trilha[0].resolvida);
    // Buying where the bottleneck is not, after the right purchase: worse.
    assert_eq!(reg.trilha[2].direcao, Some(Direcao::Piorou));
    assert_eq!(reg.apostas(), (1, 2));
    // The trail is not an attempt: the counters of the mission are the caller's.
    assert_eq!(reg.tentativas, 0);

    // Written and read back; an old progress has no trail.
    let lido: Progresso =
        serde_json::from_str(&serde_json::to_string(&progresso).unwrap()).unwrap();
    assert_eq!(lido, progresso);

    // What the teacher sees in the cell of the student: the same count of bets, the
    // confidence of the first run and the wrong prediction held with certainty.
    let c = Celula::de(&feitas, Registro::Melhor).unwrap();
    assert_eq!((c.apostas_certas, c.apostas), (1, 2));
    assert_eq!(c.confianca, Some(3));
    assert_eq!(c.previsao_certa, Some(false));
    assert_eq!(c.tentativas, 3);

    // Only the last steps are kept.
    for k in 0..MAX_TRILHA as u32 + 5 {
        let (t, r) = &feitas[1];
        let mut t = t.clone();
        t.rodada = 10 + k;
        progresso.registrar_passo(&m.missao.id, &t, r);
    }
    let reg = progresso.registro(&m.missao.id).unwrap();
    assert_eq!(reg.trilha.len(), MAX_TRILHA);
    assert_eq!(
        reg.trilha.last().unwrap().rodada,
        10 + MAX_TRILHA as u32 + 4
    );
    // The same decisions again: the same replications, the same.
    assert_eq!(reg.trilha.last().unwrap().direcao, Some(Direcao::Igual));
}

/// "Which station is the bottleneck?" is answered on the scene: each option is one object
/// of the picture. A layout has no such objects, and a question of concept has none.
#[test]
fn previsao_respondida_na_cena() {
    let p = pacote();
    let m = p.missao("ato1/furadeira").unwrap();
    let ancoras = &m.cena.as_ref().unwrap().ancoras.nos;
    let (id, alvos) = alvos_da_previsao(&m.missao, |no| ancoras.contains_key(no)).unwrap();
    assert_eq!(id, "gargalo");
    assert_eq!(
        alvos,
        vec![
            (0, "corte".to_string()),
            (1, "furacao".to_string()),
            (2, "pintura".to_string())
        ]
    );
    // An object that is not in the picture: no clicking (the list of options stays).
    assert!(alvos_da_previsao(&m.missao, |no| no != "pintura").is_none());
    let oficina = p.missao("ato5/oficina").unwrap();
    assert!(alvos_da_previsao(&oficina.missao, |_| true).is_none());
    // In the whole campaign, every target is an object the scene has.
    let mut com_alvos = 0;
    for mc in &p.missoes {
        let Some(cc) = &mc.cena else { continue };
        if let Some((_, alvos)) =
            alvos_da_previsao(&mc.missao, |no| cc.ancoras.nos.contains_key(no))
        {
            com_alvos += 1;
            assert!(alvos.len() >= 2, "{}", mc.missao.id);
        }
    }
    assert!(com_alvos >= 2, "{com_alvos} missões com previsão na cena");
}

/// A numeric prediction carries the band of accepted answers, for the ruler of the result.
#[test]
fn previsao_numerica_traz_a_faixa() {
    let p = pacote();
    let m = p.missao("ato1/little").unwrap();
    let mut t = tentativa(&[], 1);
    let id = m.missao.previsao[0].id().to_string();
    t.previsoes.insert(id, RespostaPrevisao::Valor(1.0));
    let r = rodar(&p, m, &t);
    let prev = &r.previsoes[0];
    assert!(prev.faixa > 0.0, "{prev:?}");
    assert!(prev.esperado_numero.is_finite());
    // Inside the band is right, outside is wrong.
    let mut certa = t.clone();
    certa.previsoes.insert(
        m.missao.previsao[0].id().to_string(),
        RespostaPrevisao::Valor(prev.esperado_numero + 0.9 * prev.faixa),
    );
    assert!(rodar(&p, m, &certa).previsoes[0].certa);
    // A choice has no band.
    let f = p.missao("ato1/furadeira").unwrap();
    let rf = rodar(&p, f, &tentativa(&[], 1));
    assert_eq!(rf.previsoes[0].faixa, 0.0);
}
