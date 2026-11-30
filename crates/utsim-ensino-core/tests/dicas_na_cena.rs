//! Hints that point (ED5): what the second hint shows on the scene, the object each
//! automatic hint talks about, and the switches of the package.

use utsim_ensino_core::campanha::carregar_campanha;
use utsim_ensino_core::cena::Cena;
use utsim_ensino_core::missao::{AlvoDica, Indicador};
use utsim_ensino_core::motor::simular;
use utsim_ensino_core::nota::{Tentativa, corrigir};
use utsim_ensino_core::pacote::{Interacao, PacoteCarregado};
use utsim_ensino_core::serie::instante_do_maximo;
use utsim_ensino_core::validar::validar_missao;

fn pacote() -> PacoteCarregado {
    carregar_campanha().unwrap_or_else(|e| panic!("{}", e.join("\n")))
}

/// Without a word from the mission, the second hint points at what the levers move: the
/// busy time of the machines they buy, or the queue they size.
#[test]
fn a_dica_aponta_o_que_as_alavancas_mexem() {
    let p = pacote();
    let furadeira = p.missao("ato1/furadeira").unwrap();
    assert_eq!(
        furadeira.alvo_da_dica(),
        Some(AlvoDica {
            indicador: Indicador::Ocupacao,
            objetos: vec!["corte".into(), "furacao".into(), "pintura".into()],
        })
    );
    // What the mission says wins.
    let mut dita = furadeira.clone();
    dita.missao.dica_aponta = Some(AlvoDica {
        indicador: Indicador::Fila,
        objetos: vec!["fila_furacao".into()],
    });
    assert_eq!(dita.alvo_da_dica().unwrap().indicador, Indicador::Fila);
    assert!(validar_missao(&dita.missao, &dita.modelo).is_ok());
    // An object that the model does not have is refused when the package is read.
    dita.missao.dica_aponta = Some(AlvoDica {
        indicador: Indicador::Fila,
        objetos: vec!["fila_que_nao_existe".into()],
    });
    let erros = validar_missao(&dita.missao, &dita.modelo).unwrap_err();
    assert!(
        erros.iter().any(|e| e.contains("fila_que_nao_existe")),
        "{erros:?}"
    );
    // Without a second hint there is nothing to point at.
    let mut sem = furadeira.clone();
    sem.missao.dicas.truncate(1);
    assert_eq!(sem.alvo_da_dica(), None);
}

/// In the whole campaign: every object a hint points at exists in the model, and in the
/// missions with a scene at least one of them is in the picture.
#[test]
fn alvos_das_dicas_existem_na_campanha() {
    let p = pacote();
    let (mut com_alvo, mut filas) = (0, 0);
    for mc in &p.missoes {
        let Some(alvo) = mc.alvo_da_dica() else {
            continue;
        };
        com_alvo += 1;
        if alvo.indicador == Indicador::Fila {
            filas += 1;
        }
        assert!(!alvo.objetos.is_empty(), "{}", mc.missao.id);
        let d = mc.missao.decisoes_iniciais();
        for o in &alvo.objetos {
            assert!(
                mc.modelo.objects.iter().any(|x| &x.name == o),
                "{}: '{o}' não é do modelo",
                mc.missao.id
            );
        }
        // With a scene, at least one of them is in the picture (the doctors of the other
        // shifts of the clinic are levers too, and are not drawn).
        if let Some(cc) = &mc.cena {
            let na_imagem = alvo
                .objetos
                .iter()
                .filter(|o| {
                    cc.ancoras
                        .nos
                        .contains_key(&Cena::ancora_de_objeto(&mc.missao, o, &d))
                })
                .count();
            assert!(
                na_imagem > 0,
                "{}: nenhum de {:?} está na imagem",
                mc.missao.id,
                alvo.objetos
            );
        }
    }
    assert!(com_alvo >= 8, "{com_alvo} missões com alvo");
    assert!(filas >= 1, "nenhuma missão aponta uma fila");
}

/// Each automatic hint of a result comes with the object it talks about, when it is about
/// one: the machine bought, the busiest machine.
#[test]
fn dicas_automaticas_dizem_o_objeto() {
    let p = pacote();
    let m = p.missao("ato1/furadeira").unwrap();
    let t = Tentativa {
        decisoes: [("furacao".to_string(), 2.0)].into_iter().collect(),
        ..Default::default()
    };
    let sim = simular(m, "2027001", &t.decisoes, &|_| true).unwrap();
    let r = corrigir(&m.missao, &p.pacote.pesos, &sim, &t).unwrap();
    assert_eq!(r.dicas_automaticas.len(), r.dicas_objetos.len());
    assert!(r.dicas_automaticas.len() >= 2);
    assert_eq!(r.dicas_objetos[0].as_deref(), Some("furacao"));
    // After the second drilling machine, the busiest is the cut.
    assert_eq!(r.dicas_objetos[1].as_deref(), Some("corte"));
    for o in r.dicas_objetos.iter().flatten() {
        assert!(m.modelo.objects.iter().any(|x| &x.name == o), "{o}");
    }
    // A goal not reached is about no object.
    let errada = Tentativa {
        decisoes: [("pintura".to_string(), 2.0)].into_iter().collect(),
        ..Default::default()
    };
    let sim = simular(m, "2027001", &errada.decisoes, &|_| true).unwrap();
    let r = corrigir(&m.missao, &p.pacote.pesos, &sim, &errada).unwrap();
    assert_eq!(r.dicas_automaticas.len(), r.dicas_objetos.len());
    assert_eq!(r.dicas_objetos.last().unwrap(), &None);
    // A result written before the objects reads with none.
    let mut json: serde_json::Value = serde_json::to_value(&r).unwrap();
    json.as_object_mut().unwrap().remove("dicas_objetos");
    let antigo: utsim_ensino_core::nota::Resultado = serde_json::from_value(json).unwrap();
    assert!(antigo.dicas_objetos.is_empty());
    assert_eq!(antigo.dicas_automaticas, r.dicas_automaticas);
}

#[test]
fn instante_do_maior_valor() {
    assert_eq!(instante_do_maximo(&[]), 0.0);
    assert_eq!(
        instante_do_maximo(&[(0.0, 0), (3.0, 2), (5.0, 4), (9.0, 4)]),
        5.0
    );
    assert_eq!(instante_do_maximo(&[(0.0, 1), (2.0, 0)]), 0.0);
}

/// The switches of the package are all on by default, each can be turned off alone, and a
/// package written before them reads with all on.
#[test]
fn chaves_de_interacao_do_pacote() {
    let padrao = Interacao::default();
    assert!(padrao.previa && padrao.apostas && padrao.dicas_na_cena);
    let p = pacote();
    assert_eq!(p.pacote.interacao, padrao);
    let mut pc = p.pacote.clone();
    pc.interacao.dicas_na_cena = false;
    let texto = ron::to_string(&pc).unwrap();
    let lido: utsim_ensino_core::pacote::Pacote = ron::from_str(&texto).unwrap();
    assert!(lido.interacao.previa && lido.interacao.apostas && !lido.interacao.dicas_na_cena);
    // Only one switch written: the others keep the default.
    let so_uma: Interacao = ron::from_str("(apostas: false)").unwrap();
    assert!(so_uma.previa && !so_uma.apostas && so_uma.dicas_na_cena);
}
