//! O gêmeo na dispersão (duas tags pareadas pelo tempo) e na estratificação (uma tag por
//! nó, cada nó um estrato), com a origem Gêmeo e os avisos.

use std::fmt::Write as _;
use std::path::Path;

use utsim_estudo::calculo::calcular;
use utsim_estudo::{Aplicacao, Ferramenta, Origem};
use utsim_posto_ui::gemeo;

/// Uma sessão com o mapeamento ligando o diâmetro de dois tornos aos nós deles; a
/// temperatura do galpão fica sem nó. O diâmetro do torno 2 é maior e cresce com a
/// temperatura.
fn sessao(pasta: &Path) {
    let s = pasta.join("sessao-20261202-080000");
    std::fs::create_dir_all(&s).unwrap();
    let config = r#"Twin(model: "linha.ron", tags: [(source: "clp", tag: "torno1/diametro", object: "torno1", measure: Content), (source: "clp", tag: "torno2/diametro", object: "torno2", measure: Content)])"#;
    let cabecalho = serde_json::json!({
        "formato": 1, "inicio_ms": 1764662400000u64, "config": config, "modelo": "linha.ron",
        "hash_modelo": "", "anonimizado": true, "retencao_dias": 30
    });
    std::fs::write(s.join("sessao.json"), cabecalho.to_string()).unwrap();
    let mut l = String::new();
    let mut seq = 0u64;
    let mut linha = |t: f64, tag: &str, valor: f64, regra: Option<usize>| {
        seq += 1;
        let r = regra.map_or(String::new(), |r| format!(r#","regra":{r}"#));
        writeln!(
            l,
            r#"{{"tipo":"obs","t":{t},"ts":1764662400000,"fonte":"clp","seq":{seq},"tag":"{tag}","valor":{valor},"qualidade":"Good"{r}}}"#
        )
        .unwrap();
    };
    // Uma leitura do torno 2 antes da primeira temperatura (fica sem par).
    linha(0.5, "torno2/diametro", 25.10, Some(1));
    for i in 0..20 {
        let t = 1.0 + i as f64;
        let temp = 20.0 + i as f64 * 0.5;
        linha(t, "galpao/temperatura", temp, None);
        linha(
            t + 0.2,
            "torno1/diametro",
            25.0 + 0.001 * (i % 3) as f64,
            Some(0),
        );
        linha(
            t + 0.4,
            "torno2/diametro",
            25.1 + 0.002 * (temp - 20.0),
            Some(1),
        );
    }
    std::fs::write(s.join("observacoes-20261202.jsonl"), l).unwrap();
}

#[test]
fn dispersao_com_duas_tags() {
    utsim_idiomas::definir(utsim_idiomas::Idioma::PtBr);
    let dir = tempfile::tempdir().unwrap();
    sessao(dir.path());
    let caminho = dir.path().display().to_string();
    let (t, o, avisos) =
        gemeo::puxar_par(&caminho, "galpao/temperatura", "torno2/diametro").unwrap();
    assert_eq!(t.colunas, ["galpao/temperatura", "torno2/diametro"]);
    // 20 pares: a leitura de 0,5 não tem temperatura antes dela.
    assert_eq!(t.linhas.len(), 20);
    assert_eq!(t.linhas[0][0], utsim_estudo::num(20.0, 6));
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert!(
        avisos[0].contains("1 leitura de torno2/diametro"),
        "{avisos:?}"
    );
    assert!(
        matches!(&o, Origem::Gemeo { tag, leituras: 20, .. } if tag == "galpao/temperatura, torno2/diametro")
    );
    assert!(
        o.descricao()
            .contains("tags galpao/temperatura, torno2/diametro"),
        "{}",
        o.descricao()
    );

    let mut a = Aplicacao::nova("a1", Ferramenta::Dispersao);
    a.tabela = t;
    a.origem = o;
    let r = calcular(&a, "");
    assert!(!r.vazio(), "{:?}", r.avisos);
    let corr = r
        .indicadores
        .iter()
        .find(|k| k.label.starts_with("Correlação"))
        .unwrap();
    assert!(
        corr.value.starts_with("1") || corr.value.starts_with("0,99"),
        "{corr:?}"
    );

    assert!(gemeo::puxar_par(&caminho, "torno1/diametro", "torno1/diametro").is_err());
    assert!(gemeo::puxar_par(&caminho, "galpao/temperatura", "nao/existe").is_err());
}

#[test]
fn estratificacao_com_uma_tag_por_no() {
    utsim_idiomas::definir(utsim_idiomas::Idioma::PtBr);
    let dir = tempfile::tempdir().unwrap();
    sessao(dir.path());
    let caminho = dir.path().display().to_string();
    let rec = gemeo::abrir(&caminho).unwrap();
    let tags = gemeo::tags(&rec);
    let no = |n: &str| tags.iter().find(|t| t.tag == n).unwrap().objeto.clone();
    assert_eq!(no("torno1/diametro").as_deref(), Some("torno1"));
    assert_eq!(no("galpao/temperatura"), None);

    let escolhidas = vec!["torno1/diametro".to_string(), "torno2/diametro".to_string()];
    let (t, o, avisos) = gemeo::puxar_estratos(&caminho, &escolhidas).unwrap();
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(t.colunas, ["Nó", "Valor"]);
    assert_eq!(t.linhas.len(), 41);
    assert_eq!(t.linhas[0][0], "torno1");
    assert_eq!(t.linhas[40][0], "torno2");
    assert!(matches!(&o, Origem::Gemeo { leituras: 41, .. }));

    let mut a = Aplicacao::nova("a1", Ferramenta::Estratificacao);
    a.tabela = t;
    a.origem = o;
    let r = calcular(&a, "");
    assert!(!r.vazio(), "{:?}", r.avisos);
    assert_eq!(r.indicadores[0].value, "2");

    // A tag sem nó vira estrato com o próprio nome; uma tag só é recusada.
    let (t, _, _) = gemeo::puxar_estratos(
        &caminho,
        &[
            "torno1/diametro".to_string(),
            "galpao/temperatura".to_string(),
        ],
    )
    .unwrap();
    assert!(t.linhas.iter().any(|l| l[0] == "galpao/temperatura"));
    assert!(gemeo::puxar_estratos(&caminho, &escolhidas[..1]).is_err());
    assert!(Ferramenta::Dispersao.aceita_gemeo() && Ferramenta::Estratificacao.aceita_gemeo());
}
