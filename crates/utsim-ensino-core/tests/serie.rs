//! The time series of a replication (`serie`) against the report of the same replication:
//! what the chart of the mission draws is what the simulation measured.

use utsim_ensino_core::campanha::carregar_campanha;
use utsim_ensino_core::motor::replay;
use utsim_ensino_core::serie::{Series, maximo, media, soma, valor_em};

/// In every mission of the campaign that runs a model, the series of each queue and each
/// machine has the mean, the maximum and the last content of the report.
#[test]
fn series_batem_com_o_relatorio_da_replicacao() {
    let pacote = carregar_campanha().unwrap();
    let mut conferidos = 0;
    for mc in &pacote.missoes {
        if mc.missao.modelagem.is_some() {
            continue;
        }
        let d = mc.missao.decisoes_iniciais();
        let Ok(rep) = replay(mc, "2027001", &d) else {
            continue;
        };
        let s = Series::de(&rep);
        assert_eq!(s.fim, rep.stop_time);
        assert_eq!(s.blocos.len(), rep.blocks.len());
        for b in &s.blocos {
            if !matches!(b.kind.as_str(), "Queue" | "Processor") {
                continue;
            }
            let Some(br) = rep.report.block(&b.nome) else {
                continue;
            };
            let onde = format!("{} / {}", mc.missao.id, b.nome);
            assert_eq!(b.pontos[0].0, 0.0, "{onde}");
            assert!(b.pontos.windows(2).all(|w| w[0].0 < w[1].0), "{onde}");
            assert_eq!(
                valor_em(&b.pontos, s.fim) as usize,
                br.content_now,
                "{onde}: conteúdo no fim"
            );
            // The report also counts a peak that lasts no time (an item that comes in and
            // goes out at the same instant); the series only has what can be seen.
            assert!(
                maximo(&b.pontos) as f64 <= br.content_max,
                "{onde}: máximo {} acima do relatório {}",
                maximo(&b.pontos),
                br.content_max
            );
            let m = media(&b.pontos, s.fim);
            assert!(
                (m - br.content_mean).abs() <= 1e-6 * (1.0 + br.content_mean.abs()),
                "{onde}: média {m}, relatório {}",
                br.content_mean
            );
            conferidos += 1;
        }
        // The whole system: never below the sum of the queues and machines, and it ends
        // with what is still inside.
        let partes: Vec<&[(f64, u32)]> = s
            .blocos
            .iter()
            .filter(|b| matches!(b.kind.as_str(), "Queue" | "Processor"))
            .map(|b| b.pontos.as_slice())
            .collect();
        let dentro = soma(&partes);
        for (t, n) in &dentro {
            assert!(
                valor_em(&s.no_sistema, *t) >= *n,
                "{}: no sistema em t = {t}",
                mc.missao.id
            );
        }
    }
    assert!(conferidos > 100, "só {conferidos} objetos conferidos");
}

/// Mission 1.1: with one drilling machine the queue before it is the largest of the line,
/// and the second machine empties it. This is the picture the chart shows.
#[test]
fn a_fila_do_gargalo_aparece_e_some() {
    let pacote = carregar_campanha().unwrap();
    let mc = pacote
        .missoes
        .iter()
        .find(|m| m.missao.id == "ato1/furadeira")
        .unwrap();
    let antes = Series::de(&replay(mc, "2027001", &mc.missao.decisoes_iniciais()).unwrap());
    let mut d = mc.missao.decisoes_iniciais();
    d.insert("furacao".into(), 2.0);
    let depois = Series::de(&replay(mc, "2027001", &d).unwrap());
    let fila = |s: &Series, nome: &str| media(&s.bloco(nome).unwrap().pontos, s.fim);
    assert!(fila(&antes, "fila_furacao") > fila(&antes, "fila_corte"));
    assert!(fila(&antes, "fila_furacao") > fila(&antes, "fila_pintura"));
    assert!(fila(&depois, "fila_furacao") < 0.25 * fila(&antes, "fila_furacao"));
    assert!(media(&depois.no_sistema, depois.fim) < media(&antes.no_sistema, antes.fim));
}
