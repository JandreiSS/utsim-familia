//! The live sample of a mission (one day of factory as the levers move): the day is one of
//! the replications of the graded run, the rule that turns the sample on, the step of a
//! lever and the confirmed predictions in the progress.

use std::collections::BTreeMap;

use utsim_ensino_core::campanha::carregar_campanha;
use utsim_ensino_core::missao::{Alavanca, OpcaoAlavanca};
use utsim_ensino_core::motor::{dia, rodar, valor_metrica};
use utsim_ensino_core::nota::RespostaPrevisao;
use utsim_ensino_core::pacote::{Interacao, MissaoCarregada, PacoteCarregado};
use utsim_ensino_core::progresso::Progresso;

fn missao<'a>(p: &'a PacoteCarregado, id: &str) -> &'a MissaoCarregada {
    p.missoes.iter().find(|m| m.missao.id == id).unwrap()
}

/// Day `k` is replication `k` of the graded run: every metric of the report is the same,
/// and so is the measure of the mission. The mean of the days is the mean of the grade.
#[test]
fn o_dia_e_uma_das_replicacoes_da_nota() {
    let pacote = carregar_campanha().unwrap();
    for id in ["ato1/furadeira", "ato3/pulmao", "ato4/ventilador"] {
        let mc = missao(&pacote, id);
        let d = mc
            .missao
            .completar(&mc.missao.completar(&mc.missao.referencia));
        let oficial = rodar(mc, "2027001", std::slice::from_ref(&d), &|_| true).unwrap();
        let n = mc.missao.rodadas.replicacoes;
        for k in [0, 1, n - 1] {
            let um = dia(mc, "2027001", &d, k).unwrap();
            assert_eq!(um.dia, k);
            assert_eq!(um.cenario.decisoes, oficial[0].decisoes);
            assert_eq!(um.cenario.custo, oficial[0].custo);
            for (chave, v) in &um.cenario.metricas {
                let o = oficial[0].metricas[chave][k as usize];
                assert!(
                    (v[0] - o).abs() <= 1e-9 * (1.0 + o.abs()),
                    "{id}, dia {k}, {chave}: {} no dia, {o} na rodada",
                    v[0]
                );
            }
            let valores = um.valores(&mc.missao);
            assert_eq!(valores.len(), mc.missao.metricas.len());
            for (mt, v) in mc.missao.metricas.iter().zip(&valores) {
                let o = valor_metrica(&mc.missao, mt, &oficial[0]).unwrap()[k as usize];
                let v = v.expect("a medida tem valor no dia");
                assert!(
                    (v - o).abs() <= 1e-9 * (1.0 + o.abs()),
                    "{id}, dia {k}, {}: {v} no dia, {o} na rodada",
                    mt.nome
                );
            }
        }
        // The days differ from one another (it is why the grade uses several), except in
        // the line balanced on paper, where no time varies.
        let a = dia(mc, "2027001", &d, 0).unwrap().cenario.metricas;
        let b = dia(mc, "2027001", &d, 1).unwrap().cenario.metricas;
        if id == "ato4/ventilador" {
            assert_eq!(a, b, "{id}: a linha sem variabilidade deu dias diferentes");
        } else {
            assert_ne!(a, b, "{id}: dois dias iguais");
        }
    }
}

/// The sample is on where there is something to move over a model that runs, and off where
/// the runs are counted, in an exam and where the package or the mission says no.
#[test]
fn regra_da_amostra() {
    let pacote = carregar_campanha().unwrap();
    let p = &pacote.pacote;
    assert_eq!(p.interacao, Interacao::default());
    assert!(p.interacao.previa);
    let furadeira = &missao(&pacote, "ato1/furadeira").missao;
    assert!(furadeira.tem_previa() && p.previa(furadeira));
    // A balanced line and a layout have pieces to move.
    assert!(missao(&pacote, "ato4/ventilador").missao.tem_previa());
    assert!(missao(&pacote, "ato5/oficina").missao.tem_previa());
    // A modelling mission delivers a model: nothing to move here.
    let padaria = &missao(&pacote, "ato7/padaria").missao;
    assert!(padaria.modelagem.is_some() && !padaria.tem_previa());
    // Every mission of the campaign follows the rule (none sets the field).
    assert!(pacote.missoes.iter().all(|m| m.missao.previa.is_none()));

    // Counted runs: planning the experiment is the lesson.
    let mut contada = furadeira.clone();
    contada.rodadas.orcamento = Some(3);
    assert!(!contada.tem_previa());
    contada.previa = Some(true);
    assert!(
        contada.tem_previa(),
        "a missão pode pedir a amostra mesmo assim"
    );
    let mut sem = furadeira.clone();
    sem.previa = Some(false);
    assert!(!sem.tem_previa() && !p.previa(&sem));

    // The package turns it off for every mission; an exam never has it.
    let mut desligado = p.clone();
    desligado.interacao.previa = false;
    assert!(!desligado.previa(furadeira));
    let mut prova = p.clone();
    prova.prova = Some(utsim_ensino_core::prova::Prova {
        semente: 1,
        inicio: 0,
        fim: 1,
        duracao_min: 0,
        tentativas: 1,
        fuso_min: -180,
    });
    assert!(!prova.previa(furadeira));
}

/// The new fields are not written when they say nothing, and an old file reads as before.
#[test]
fn campos_novos_ficam_fora_do_arquivo() {
    let pacote = carregar_campanha().unwrap();
    let escrito = ron::to_string(&pacote.pacote).unwrap();
    assert!(!escrito.contains("interacao"), "{escrito}");
    let m = &missao(&pacote, "ato1/furadeira").missao;
    assert!(!ron::to_string(m).unwrap().contains("previa"));

    let mut p = pacote.pacote.clone();
    p.interacao.previa = false;
    let texto = ron::to_string(&p).unwrap();
    assert!(texto.contains("interacao"));
    let lido: utsim_ensino_core::pacote::Pacote = ron::from_str(&texto).unwrap();
    assert!(!lido.interacao.previa);
    let mut m2 = m.clone();
    m2.previa = Some(false);
    let lida: utsim_ensino_core::missao::Missao =
        ron::from_str(&ron::to_string(&m2).unwrap()).unwrap();
    assert_eq!(lida.previa, Some(false));
}

/// A click on the plus or the minus of a lever: the next accepted value, none at the ends.
#[test]
fn passo_de_cada_alavanca() {
    let q = Alavanca::Quantidade {
        id: "maq".into(),
        rotulo: "Máquinas".into(),
        chave: "maq.capacity".into(),
        de: 1,
        ate: 3,
        inicial: None,
        custo_unitario: 0.0,
        modelo: None,
    };
    assert_eq!(q.vizinho(1.0, 1), Some(2.0));
    assert_eq!(q.vizinho(2.0, 1), Some(3.0));
    assert_eq!(q.vizinho(3.0, 1), None);
    assert_eq!(q.vizinho(1.0, -1), None);
    assert_eq!(q.vizinho(3.0, -1), Some(2.0));
    let v = Alavanca::Valor {
        id: "pulmao".into(),
        rotulo: "Pulmão".into(),
        chave: "fila.capacity".into(),
        de: 0.0,
        ate: 1.0,
        passo: 0.25,
        inicial: None,
        custo_unitario: 0.0,
        modelo: None,
        unidade: String::new(),
    };
    assert_eq!(v.vizinho(0.5, 1), Some(0.75));
    assert_eq!(v.vizinho(0.5, -1), Some(0.25));
    assert_eq!(v.vizinho(1.0, 1), None);
    let opcao = |r: &str| OpcaoAlavanca {
        rotulo: r.into(),
        ajustes: Default::default(),
        custo: 0.0,
        numero: None,
    };
    let e = Alavanca::Escolha {
        id: "regra".into(),
        rotulo: "Regra".into(),
        opcoes: vec![opcao("a"), opcao("b"), opcao("c")],
        inicial: 0,
    };
    assert_eq!(e.vizinho(0.0, 1), Some(1.0));
    assert_eq!(e.vizinho(2.0, 1), None);
    assert_eq!(e.vizinho(0.0, -1), None);
    // Every lever of the campaign walks its whole range by steps.
    let pacote = carregar_campanha().unwrap();
    for mc in &pacote.missoes {
        for a in &mc.missao.alavancas {
            let vs = a.valores();
            let mut x = vs[0];
            let mut passos = 1;
            while let Some(y) = a.vizinho(x, 1) {
                assert!(y > x, "{}: {y} depois de {x}", a.id());
                x = y;
                passos += 1;
            }
            assert_eq!(passos, vs.len(), "{} / {}", mc.missao.id, a.id());
        }
    }
}

/// The confirmed predictions are kept by mission, and a progress file written before them
/// reads as it was.
#[test]
fn previsao_confirmada_no_progresso() {
    let antigo = r#"{"missoes":{"ato1/furadeira":{"tentativas":2,"melhor_nota":90.0,"ultima_nota":70.0,"estrelas":2,"resolvida":true,"dicas":1}}}"#;
    let mut p: Progresso = serde_json::from_str(antigo).unwrap();
    assert_eq!(p.registro("ato1/furadeira").unwrap().tentativas, 2);
    assert!(p.previsao_confirmada("ato1/furadeira").is_none());
    // Written back without the new field: an older app reads it too.
    assert!(!serde_json::to_string(&p).unwrap().contains("previsao"));

    let previsoes = BTreeMap::from([
        ("gargalo".to_string(), RespostaPrevisao::Escolha(1)),
        ("fila".to_string(), RespostaPrevisao::Valor(3.5)),
    ]);
    p.confirmar_previsao("ato1/little", &previsoes, Some(2));
    assert_eq!(p.registro("ato1/little").unwrap().confianca, Some(2));
    // Confirming is not playing: no attempt, no star, the next mission still locked.
    let r = p.registro("ato1/little").unwrap();
    assert_eq!((r.tentativas, r.estrelas, r.resolvida), (0, 0, false));
    let lido: Progresso = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    assert_eq!(lido, p);
    assert_eq!(lido.previsao_confirmada("ato1/little"), Some(&previsoes));
    assert!(lido.previsao_confirmada("ato1/furadeira").is_none());
}
