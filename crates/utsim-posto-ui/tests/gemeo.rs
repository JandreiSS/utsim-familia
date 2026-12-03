//! A gravação do gêmeo digital como origem das ferramentas: as tags numéricas, os valores
//! de uma tag na tabela (a carta ganha o subgrupo) e a origem Gêmeo com o hash.

use std::fmt::Write as _;
use std::path::Path;

use utsim_estudo::calculo::calcular;
use utsim_estudo::{Aplicacao, Ferramenta, Origem};
use utsim_posto_ui::gemeo;

/// Uma sessão gravada: o diâmetro na saída do torno (com uma leitura ruim) e um contador.
fn sessao(pasta: &Path, n: usize) {
    let s = pasta.join("sessao-20261201-080000");
    std::fs::create_dir_all(&s).unwrap();
    std::fs::write(
        s.join("sessao.json"),
        r#"{"formato":1,"inicio_ms":1764576000000,"config":"","modelo":"linha.ron","hash_modelo":"","anonimizado":true,"retencao_dias":30}"#,
    )
    .unwrap();
    let mut l = String::new();
    let mut linha = |seq: usize, tag: &str, valor: &str, qualidade: &str| {
        writeln!(
            l,
            r#"{{"tipo":"obs","t":{seq},"ts":1764576000000,"fonte":"clp","seq":{seq},"tag":"{tag}","valor":{valor},"qualidade":"{qualidade}"}}"#
        )
        .unwrap();
    };
    let mut seq = 0;
    for i in 0..n {
        let d = 25.0 + 0.004 * ((i * 7 % 11) as f64 - 5.0) / 5.0;
        seq += 1;
        linha(seq, "torno/diametro", &d.to_string(), "Good");
        seq += 1;
        linha(seq, "torno/contador", &i.to_string(), "Good");
    }
    linha(seq + 1, "torno/diametro", "99.0", "Bad");
    std::fs::write(s.join("observacoes-20261201.jsonl"), l).unwrap();
}

#[test]
fn as_ferramentas_puxam_uma_tag_da_gravacao() {
    utsim_idiomas::definir(utsim_idiomas::Idioma::PtBr);
    let dir = tempfile::tempdir().unwrap();
    sessao(dir.path(), 30);
    let caminho = dir.path().display().to_string();
    let rec = gemeo::abrir(&caminho).unwrap();
    let tags = gemeo::tags(&rec);
    let nomes: Vec<&str> = tags.iter().map(|t| t.tag.as_str()).collect();
    assert_eq!(nomes, ["torno/contador", "torno/diametro"]);
    assert_eq!(tags[1].n, 30);

    // Capacidade: uma coluna de valores, origem Gêmeo com o hash e o aviso da leitura ruim.
    let (t, o, avisos) =
        gemeo::puxar(&caminho, "torno/diametro", Ferramenta::Capacidade, 1).unwrap();
    assert_eq!(t.colunas, ["Valor"]);
    assert_eq!(t.linhas.len(), 30);
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    let Origem::Gemeo {
        tag,
        leituras,
        hash,
        sessao,
        ..
    } = &o
    else {
        panic!("{o:?}")
    };
    assert_eq!((tag.as_str(), *leituras), ("torno/diametro", 30));
    assert_eq!(*hash, rec.hash);
    assert_eq!(sessao, "sessao-20261201-080000");
    assert_eq!(o.rotulo(), "Gêmeo");
    assert!(
        o.descricao().contains("tag torno/diametro"),
        "{}",
        o.descricao()
    );

    // A capacidade calcula com esses dados.
    let mut a = Aplicacao::nova("a1", Ferramenta::Capacidade);
    a.tabela = t;
    a.origem = o;
    a.parametros.lie = Some(24.99);
    a.parametros.lse = Some(25.01);
    let r = calcular(&a, "");
    assert!(!r.vazio(), "{:?}", r.avisos);

    // Carta de controle: subgrupos de 5 numerados.
    let (t, _, _) = gemeo::puxar(&caminho, "torno/diametro", Ferramenta::CartaControle, 5).unwrap();
    assert_eq!(t.colunas, ["Subgrupo", "Valor"]);
    assert_eq!(t.linhas[4][0], "1");
    assert_eq!(t.linhas[5][0], "2");

    assert!(gemeo::puxar(&caminho, "nao/existe", Ferramenta::Histograma, 1).is_err());
    assert!(Ferramenta::MsaTipo1.aceita_gemeo() && !Ferramenta::Pareto.aceita_gemeo());
}
