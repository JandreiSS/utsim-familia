//! Medals and mastery (ED6): what a graded run earns, what a mission offers, what is still
//! within reach, the experiment of the sandbox and the mastery of each concept, all from
//! the progress alone.

use utsim_ensino_core::campanha::carregar_campanha;
use utsim_ensino_core::medalhas::{Medalha, ainda_possiveis, dominio, ganhas, possiveis};
use utsim_ensino_core::motor::simular;
use utsim_ensino_core::nota::{RespostaPrevisao, Resultado, Tentativa, corrigir};
use utsim_ensino_core::pacote::{Interacao, MissaoCarregada, PacoteCarregado};
use utsim_ensino_core::progresso::Progresso;

fn pacote() -> PacoteCarregado {
    carregar_campanha().unwrap_or_else(|e| panic!("{}", e.join("\n")))
}

/// Mission 1.1 with `decisoes` and the prediction `gargalo` (1 is the right one).
fn furadeira(p: &PacoteCarregado, decisoes: &[(&str, f64)], gargalo: usize) -> Resultado {
    let m = p.missao("ato1/furadeira").unwrap();
    let mut t = Tentativa {
        decisoes: decisoes.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
        ..Default::default()
    };
    t.previsoes
        .insert("gargalo".into(), RespostaPrevisao::Escolha(gargalo));
    let sim = simular(m, "2027001", &t.decisoes, &|_| true).unwrap();
    corrigir(&m.missao, &p.pacote.pesos, &sim, &t).unwrap()
}

#[test]
fn o_que_uma_rodada_ganha() {
    let p = pacote();
    let certa = furadeira(&p, &[("furacao", 2.0)], 1);
    assert!(certa.resolvida);
    // The reference buys the same machine: the student spent what it spends.
    assert_eq!(certa.custo_referencia, 80_000.0);
    assert_eq!(certa.custo, certa.custo_referencia);
    assert_eq!(
        ganhas(&certa, true, 0),
        vec![Medalha::DePrimeira, Medalha::Enxuta, Medalha::SemDicas]
    );
    // Not the first run, or a hint opened: one medal less each.
    assert_eq!(
        ganhas(&certa, false, 0),
        vec![Medalha::Enxuta, Medalha::SemDicas]
    );
    assert_eq!(
        ganhas(&certa, true, 2),
        vec![Medalha::DePrimeira, Medalha::Enxuta]
    );
    // Solved at the first run with the wrong prediction: not "first try".
    let palpite = furadeira(&p, &[("furacao", 2.0)], 0);
    assert!(palpite.resolvida && !palpite.previsoes[0].certa);
    assert!(!ganhas(&palpite, true, 0).contains(&Medalha::DePrimeira));
    // A run that does not solve the mission earns nothing.
    let errada = furadeira(&p, &[("pintura", 2.0)], 1);
    assert!(!errada.resolvida);
    assert!(ganhas(&errada, true, 0).is_empty());
    // A result written before the cost of the reference reads with zero: no lean medal.
    let mut json = serde_json::to_value(&certa).unwrap();
    json.as_object_mut().unwrap().remove("custo_referencia");
    let antigo: Resultado = serde_json::from_value(json).unwrap();
    assert_eq!(antigo.custo_referencia, 0.0);
    assert!(!ganhas(&antigo, true, 0).contains(&Medalha::Enxuta));
}

#[test]
fn o_que_cada_missao_oferece() {
    let p = pacote();
    let m = |id: &str| -> &MissaoCarregada { p.missao(id).unwrap() };
    assert_eq!(
        possiveis(m("ato1/furadeira")),
        vec![
            Medalha::DePrimeira,
            Medalha::Enxuta,
            Medalha::SemDicas,
            Medalha::Cientista
        ]
    );
    // A modelling mission has no levers to compare in the sandbox.
    let padaria = possiveis(m("ato7/padaria"));
    assert!(padaria.contains(&Medalha::DePrimeira));
    assert!(!padaria.contains(&Medalha::Cientista) && !padaria.contains(&Medalha::Enxuta));
    // Every mission offers the first one, and the lean one only where the reference spends.
    for mc in &p.missoes {
        let v = possiveis(mc);
        assert_eq!(v[0], Medalha::DePrimeira, "{}", mc.missao.id);
        let gasta = mc.missao.custo(&mc.missao.completar(&mc.missao.referencia)) > 0.0;
        assert_eq!(v.contains(&Medalha::Enxuta), gasta, "{}", mc.missao.id);
        assert_eq!(
            v.contains(&Medalha::SemDicas),
            !mc.missao.dicas.is_empty(),
            "{}",
            mc.missao.id
        );
    }
}

#[test]
fn medalhas_no_progresso() {
    let p = pacote();
    let mc = p.missao("ato1/furadeira").unwrap();
    let id = &mc.missao.id;
    let mut progresso = Progresso::default();
    assert_eq!(ainda_possiveis(mc, &progresso), possiveis(mc));
    // The experiment only counts in a solved mission (the sandbox opens after that).
    assert!(!progresso.marcar_experimento(id));

    // First run: the wrong purchase, with a hint open. Nothing earned, and two medals are
    // out of reach from now on.
    progresso.registrar(id, &furadeira(&p, &[("pintura", 2.0)], 1), 1);
    assert!(progresso.registro(id).unwrap().medalhas.is_empty());
    assert_eq!(
        ainda_possiveis(mc, &progresso),
        vec![Medalha::Enxuta, Medalha::Cientista]
    );
    // Second run: solved, lean. Not "first try" (it is the second), not "no hints".
    progresso.registrar(id, &furadeira(&p, &[("furacao", 2.0)], 1), 1);
    assert_eq!(
        progresso.registro(id).unwrap().medalhas,
        vec![Medalha::Enxuta]
    );
    // The same run again earns nothing new.
    progresso.registrar(id, &furadeira(&p, &[("furacao", 2.0)], 1), 1);
    assert_eq!(
        progresso.registro(id).unwrap().medalhas,
        vec![Medalha::Enxuta]
    );
    // The experiment: once.
    assert!(progresso.marcar_experimento(id));
    assert!(!progresso.marcar_experimento(id));
    assert_eq!(
        progresso.registro(id).unwrap().medalhas,
        vec![Medalha::Enxuta, Medalha::Cientista]
    );
    assert!(ainda_possiveis(mc, &progresso).is_empty());

    // On disk and back; a progress written before the medals reads with none.
    let lido: Progresso =
        serde_json::from_str(&serde_json::to_string(&progresso).unwrap()).unwrap();
    assert_eq!(lido, progresso);
    let antigo = r#"{"missoes":{"ato1/furadeira":{"tentativas":2,"melhor_nota":90.0,"ultima_nota":70.0,"estrelas":2,"resolvida":true,"dicas":0}}}"#;
    let velho: Progresso = serde_json::from_str(antigo).unwrap();
    assert!(velho.registro(id).unwrap().medalhas.is_empty());
    assert!(!serde_json::to_string(&velho).unwrap().contains("medalhas"));
    // The first run is past in the old progress too; the hints were never opened.
    assert_eq!(
        ainda_possiveis(mc, &velho),
        vec![Medalha::Enxuta, Medalha::SemDicas, Medalha::Cientista]
    );

    // A clean first run earns the three of a run at once.
    let mut limpo = Progresso::default();
    limpo.registrar(id, &furadeira(&p, &[("furacao", 2.0)], 1), 0);
    assert_eq!(
        limpo.registro(id).unwrap().medalhas,
        vec![Medalha::DePrimeira, Medalha::Enxuta, Medalha::SemDicas]
    );
}

#[test]
fn dominio_dos_conceitos() {
    let p = pacote();
    let vazio = dominio(&p, &Progresso::default());
    assert!(vazio.len() >= 10, "{} conceitos", vazio.len());
    assert!(vazio.iter().all(|d| d.feitas == 0 && d.total >= 1));
    // Every concept listed is of the glossary, in its order, and used by some mission.
    let ordem: Vec<&str> = p.glossario.termos.iter().map(|t| t.id.as_str()).collect();
    let mut ultimo = 0;
    for d in &vazio {
        let i = ordem
            .iter()
            .position(|c| *c == d.conceito)
            .expect("do glossário");
        assert!(i >= ultimo);
        ultimo = i;
        let usa = p
            .missoes
            .iter()
            .filter(|m| m.missao.conceitos.contains(&d.conceito))
            .count() as u32;
        assert_eq!(d.total, usa, "{}", d.conceito);
    }
    // Mission 1.1 with three stars counts for its three concepts.
    let mut progresso = Progresso::default();
    progresso.registrar("ato1/furadeira", &furadeira(&p, &[("furacao", 2.0)], 1), 0);
    let depois = dominio(&p, &progresso);
    let conceitos = &p.missao("ato1/furadeira").unwrap().missao.conceitos;
    for d in &depois {
        let esperado = u32::from(conceitos.contains(&d.conceito));
        assert_eq!(d.feitas, esperado, "{}", d.conceito);
    }
    // One star is not mastery.
    let mut fraco = Progresso::default();
    let mut r = furadeira(&p, &[("furacao", 2.0)], 1);
    r.estrelas = 1;
    fraco.registrar("ato1/furadeira", &r, 0);
    assert!(dominio(&p, &fraco).iter().all(|d| d.feitas == 0));

    assert!(Interacao::default().medalhas);
}
