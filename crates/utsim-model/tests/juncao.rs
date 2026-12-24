//! Regra de entrada numa junção: dois ramos com três itens cada disputam uma esteira que
//! abre a vaga a cada 1 unidade de tempo (espaço 2, velocidade 2).
//!
//! O ramo `a` recebe os itens em 0, 0.1 e 0.2, e o `b` em 0, 0.01 e 0.02. O primeiro item
//! de `a` entra em 0, com a esteira vazia; daí em diante há fila nos dois.

use utsim_core::TraceEvent;
use utsim_model::Model;

fn modelo(entry: &str) -> Model {
    Model::parse(&format!(
        r#"Model(
        name: "junção",
        run: (stop_time: 50.0),
        objects: [
            (name: "sa", kind: Source(interarrival: Const(0.1), first_at_zero: true, max_arrivals: Some(3))),
            (name: "sb", kind: Source(interarrival: Const(0.01), first_at_zero: true, max_arrivals: Some(3))),
            (name: "a", kind: Queue()),
            (name: "b", kind: Queue()),
            (name: "belt", kind: Conveyor(length: 10.0, speed: 2.0, item_length: 2.0{entry})),
            (name: "out", kind: Sink),
        ],
        connections: [("sa", "a"), ("sb", "b"), ("a", "belt"), ("b", "belt"), ("belt", "out")],
    )"#
    ))
    .expect("model parses")
}

/// Os ramos e os instantes de cada entrada na esteira.
fn entradas(entry: &str) -> (String, Vec<f64>) {
    let m = modelo(entry);
    m.validate().expect("model is valid");
    let mut sim = m.build(0);
    let id = |sim: &utsim_core::Simulation, n: &str| sim.block_id(n).expect("block").0;
    let (belt, a) = (id(&sim, "belt"), id(&sim, "a"));
    sim.enable_trace();
    let report = sim.run().expect("run ok");
    assert_eq!(report.block("out").unwrap().input, 6, "todos saem");
    let (mut ramos, mut t) = (String::new(), Vec::new());
    for r in sim.take_trace() {
        if let TraceEvent::Moved { from, to, .. } = r.event {
            if to == belt {
                ramos.push(if from == a { 'a' } else { 'b' });
                t.push(r.t);
            }
        }
    }
    (ramos, t)
}

#[test]
fn cada_regra_escolhe_o_ramo() {
    for (entry, ramos) in [
        ("", "aaabbb"),
        (", entry: Connection", "aaabbb"),
        (", entry: Oldest", "abbbaa"),
        (", entry: Alternate", "ababab"),
        (r#", entry: Priority(["b"])"#, "abbbaa"),
        (r#", entry: Priority(["a", "b"])"#, "aaabbb"),
        (r#", entrada: Prioridade(["b"])"#, "abbbaa"),
        (", entrada: Alternada", "ababab"),
    ] {
        let (obtido, t) = entradas(entry);
        assert_eq!(obtido, ramos, "regra {entry:?}");
        // A regra muda quem entra, nunca quando: a vaga abre a cada 1.
        for (k, t) in t.iter().enumerate() {
            assert!((t - k as f64).abs() < 1e-9, "{entry:?}: entrada {k} em {t}");
        }
    }
}

#[test]
fn a_regra_padrao_fica_fora_do_arquivo_e_a_ruim_e_recusada() {
    let texto = |e: &str| ron::to_string(&modelo(e)).unwrap();
    assert!(!texto("").contains("entry:Connection"));
    assert!(texto(", entry: Alternate").contains("entry:Alternate"));
    let erro = |e: &str| modelo(e).validate().unwrap_err().to_string();
    assert!(erro(r#", entry: Priority(["x"])"#).contains("'x', que não existe"));
    assert!(erro(r#", entry: Priority(["a", "a"])"#).contains("repete o ramo 'a'"));
    // Existe, mas não está ligado na esteira: roda, com aviso.
    let m = modelo(r#", entry: Priority(["sa"])"#);
    m.validate().unwrap();
    assert!(
        m.warnings()
            .iter()
            .any(|w| w.contains("'sa' tem prioridade"))
    );
}
