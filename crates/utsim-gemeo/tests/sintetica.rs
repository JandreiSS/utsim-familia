//! The whole path without network: a synthetic factory is recorded, the recording is
//! written and read back, its windows are computed and the same KPIs are simulated from
//! the model. A plant like the model agrees with it; a slower plant does not.

use utsim_gemeo::config::Mapping;
use utsim_gemeo::record::{Recording, SessionHeader, write_session};
use utsim_gemeo::{Error, model_hash, replay, simdist, synthetic};
use utsim_model::Model;

const WINDOW: f64 = 200.0;

/// Arrivals every 1.0 on average, one machine with mean cycle `cycle` (ρ = cycle).
fn model_text(cycle: f64, stop: f64, warmup: f64) -> String {
    format!(
        r#"Model(
    name: "linha",
    run: (stop_time: {stop:.1}, warmup: {warmup:.1}, seed: 4),
    objects: [
        (name: "chegada", kind: Source(interarrival: Exp(mean: 1.0))),
        (name: "fila", kind: Queue()),
        (name: "maquina", kind: Processor(process: Exp(mean: {cycle}))),
        (name: "saida", kind: Sink),
    ],
    connections: [("chegada", "fila"), ("fila", "maquina"), ("maquina", "saida")],
)"#
    )
}

/// A whole `.gemeo.ron`, with the sections only the live twin reads.
const CONFIG: &str = r#"Twin(
    model: "linha.ron",
    clock: Tag(source: "clp", tag: "UTSim/linha/TempoSimulado"),
    sources: [
        (name: "clp", kind: OpcUa(endpoint: "opc.tcp://127.0.0.1:4840/", namespace: "urn:utsim:emulacao", interval_ms: 20)),
    ],
    tags: [
        (source: "clp", tag: "UTSim/linha/maquina/Saidas", object: "maquina", measure: Outputs),
        (source: "clp", tag: "UTSim/linha/maquina/Estado", object: "maquina", measure: State),
        (source: "clp", tag: "UTSim/linha/fila/Conteudo", object: "fila", measure: Content),
    ],
    shadow: (window: 200.0, replications: 20, warmup: 400.0, samples_per_window: 20),
    record: (anonymize_people: true, keep_days: 30),
)"#;

fn mean(xs: &[f64]) -> f64 {
    xs.iter().sum::<f64>() / xs.len() as f64
}

/// Records a plant with mean cycle `cycle` for `windows` windows and reads it back.
fn recorded(cycle: f64, windows: usize) -> (tempfile::TempDir, Recording) {
    let mapping = Mapping::parse(CONFIG).unwrap();
    let plant = Model::parse(&model_text(cycle, 1e9, 0.0)).unwrap();
    let until = 400.0 + windows as f64 * WINDOW;
    let lines = synthetic::record(&plant, &mapping, 1000, until, 1.0, 1_793_000_000_000).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let header = SessionHeader {
        formato: 1,
        inicio_ms: 1_793_000_000_000,
        config: CONFIG.into(),
        modelo: "linha.ron".into(),
        hash_modelo: model_hash(&model_text(0.6, 20_000.0, 400.0)),
        anonimizado: true,
        retencao_dias: 30,
    };
    write_session(
        dir.path(),
        "sessao-20261026-080000",
        &header,
        "20261026",
        &lines,
    )
    .unwrap();
    let r = Recording::open(dir.path()).unwrap();
    assert_eq!(r.lines, lines, "o que se grava lê igual");
    (dir, r)
}

#[test]
fn simulated_windows_have_the_mapped_kpis() {
    let model = Model::parse(&model_text(0.6, 20_000.0, 400.0)).unwrap();
    let mapping = Mapping::parse(CONFIG).unwrap();
    let per = simdist::simulate_windows(&model, &mapping).unwrap();
    assert_eq!(per.len(), 20);
    assert!(per.iter().all(|r| r.len() == 98));
    let sim = simdist::simulate(&model, &mapping).unwrap();
    let keys: Vec<&str> = sim.kpis.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        [
            "fila.wip",
            "maquina.quebra",
            "maquina.utilizacao",
            "maquina.vazao"
        ]
    );
    // M/M/1 with ρ = 0.6: utilisation and throughput per window of 200 near theory.
    assert!((sim.kpis["maquina.utilizacao"].mean - 0.6).abs() < 0.03);
    assert!((sim.kpis["maquina.vazao"].mean - 200.0).abs() < 8.0);
    assert_eq!(sim.kpis["maquina.vazao"].values.len(), 20 * 98);
    // The same call gives the same windows (the seeds are the model's).
    assert_eq!(simdist::simulate_windows(&model, &mapping).unwrap(), per);
}

#[test]
fn a_plant_like_the_model_agrees_and_a_slower_one_does_not() {
    let model = Model::parse(&model_text(0.6, 20_000.0, 400.0)).unwrap();
    let mapping = Mapping::parse(CONFIG).unwrap();
    let sim = simdist::simulate(&model, &mapping).unwrap();
    for (cycle, same) in [(0.6, true), (0.85, false)] {
        let (_dir, recording) = recorded(cycle, 40);
        assert_eq!(recording.header.as_ref().unwrap().hash_modelo.len(), 22);
        let real = replay(&recording, &recording.mapping().unwrap());
        assert_eq!(real.windows.len(), 40);
        assert_eq!(real.windows[0].start, 400.0);
        assert_eq!(real.end, 400.0 + 40.0 * WINDOW);
        assert_eq!(real.unmapped, 0);
        assert_eq!(
            real.kpis(),
            sim.kpis.keys().cloned().collect::<Vec<_>>(),
            "os mesmos KPIs dos dois lados"
        );
        let util: Vec<f64> = real
            .windows
            .iter()
            .map(|w| w.values["maquina.utilizacao"])
            .collect();
        let z =
            (mean(&util) - sim.kpis["maquina.utilizacao"].mean) / sim.kpis["maquina.utilizacao"].sd;
        if same {
            assert!((mean(&util) - 0.6).abs() < 0.03, "{}", mean(&util));
            assert!(z.abs() < 0.5, "{z}");
        } else {
            assert!((mean(&util) - 0.85).abs() < 0.03, "{}", mean(&util));
            assert!(z > 2.0, "{z}");
        }
        // Throughput follows the arrivals in both plants (ρ < 1).
        let out: Vec<f64> = real
            .windows
            .iter()
            .map(|w| w.values["maquina.vazao"])
            .collect();
        assert!((mean(&out) - 200.0).abs() < 8.0, "{}", mean(&out));
    }
}

#[test]
fn errors_have_their_variants() {
    let mapping = Mapping::parse(CONFIG).unwrap();
    // A run shorter than one window after the warm-up.
    let short = Model::parse(&model_text(0.6, 500.0, 400.0)).unwrap();
    assert!(matches!(
        simdist::simulate_windows(&short, &mapping),
        Err(Error::WindowTooLong { .. })
    ));
    // A mapped object the model does not have.
    let other = Model::parse(&model_text(0.6, 20_000.0, 400.0).replace("\"maquina\"", "\"torno\""))
        .unwrap();
    assert_eq!(
        simdist::simulate_windows(&other, &mapping),
        Err(Error::UnknownObject("maquina".into()))
    );
    assert_eq!(
        synthetic::record(&other, &mapping, 0, 10.0, 1.0, 0),
        Err(Error::UnknownObject("maquina".into()))
    );
}
