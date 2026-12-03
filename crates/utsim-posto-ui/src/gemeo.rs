//! A gravação do gêmeo digital (os sensores da fábrica) como origem dos dados das
//! ferramentas: as tags com valor numérico e os valores de uma tag, em ordem, na tabela da
//! ferramenta, com a origem Gêmeo rastreada pelo SHA-256 dos arquivos de observação.

use std::collections::BTreeMap;
use std::path::Path;

use utsim_estudo::{Ferramenta, Origem, Tabela, tabela_de_valores};
use utsim_gemeo::Recording;
use utsim_gemeo::obs::Quality;

use crate::texto::{fx, tx, vx};

/// Uma tag da gravação com valores numéricos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    pub tag: String,
    /// Leituras boas com valor numérico.
    pub n: usize,
    /// O nó do modelo a que o mapeamento liga a tag, se liga.
    pub objeto: Option<String>,
}

/// Lê a gravação: a pasta da sessão, a pasta das sessões (a mais recente) ou um `.jsonl`.
pub fn abrir(caminho: &str) -> Result<Recording, String> {
    Recording::open(Path::new(caminho.trim())).map_err(|e| e.to_string())
}

/// As tags com leituras numéricas boas, em ordem de nome.
pub fn tags(rec: &Recording) -> Vec<Tag> {
    let mapa = rec.mapping().ok();
    let mut contagem: BTreeMap<String, (usize, Option<String>)> = BTreeMap::new();
    for o in rec.observations() {
        if o.quality != Quality::Good || o.value.as_f64().is_none() {
            continue;
        }
        let e = contagem.entry(o.tag.clone()).or_default();
        e.0 += 1;
        if e.1.is_none()
            && let (Some(m), Some(r)) = (&mapa, o.rule)
        {
            e.1 = m.tags.get(r).map(|t| t.object.clone());
        }
    }
    contagem
        .into_iter()
        .map(|(tag, (n, objeto))| Tag { tag, n, objeto })
        .collect()
}

/// Os valores de uma tag na tabela da ferramenta, com a origem e os avisos (leituras ruins
/// deixadas de fora, sessão ainda em gravação). `subgrupo` corta a carta de controle.
pub fn puxar(
    caminho: &str,
    tag: &str,
    f: Ferramenta,
    subgrupo: usize,
) -> Result<(Tabela, Origem, Vec<String>), String> {
    let rec = abrir(caminho)?;
    let mut valores = Vec::new();
    let mut fora = 0usize;
    for o in rec.observations().filter(|o| o.tag == tag) {
        match o.value.as_f64() {
            Some(v) if o.quality == Quality::Good => valores.push(v),
            _ => fora += 1,
        }
    }
    if valores.is_empty() {
        return Err(fx(
            "ferramentas-a_tag_nao_tem_valores",
            &[("tag", vx(&tag))],
        ));
    }
    let mut avisos = Vec::new();
    if fora > 0 {
        avisos.push(fx(
            "ferramentas-leituras_do_gemeo_fora",
            &[("n", vx(&fora))],
        ));
    }
    if rec.truncated {
        avisos.push(tx("ferramentas-sessao_em_gravacao").to_string());
    }
    let sessao = rec
        .session
        .file_name()
        .map_or(String::new(), |n| n.to_string_lossy().to_string());
    let origem = Origem::Gemeo {
        gravacao: caminho.trim().to_string(),
        sessao,
        tag: tag.to_string(),
        leituras: valores.len(),
        hash: rec.hash.clone(),
    };
    Ok((tabela_de_valores(f, &valores, subgrupo), origem, avisos))
}

/// O separador das tags na origem quando a tabela vem de mais de uma.
pub const SEPARADOR: &str = ", ";

fn sessao_de(rec: &Recording) -> String {
    rec.session
        .file_name()
        .map_or(String::new(), |n| n.to_string_lossy().to_string())
}

/// As leituras boas e numéricas de uma tag, `(tempo do gêmeo, valor)` em ordem de tempo, e
/// quantas ficaram de fora (ruins, incertas ou sem número).
fn serie(rec: &Recording, tag: &str) -> (Vec<(f64, f64)>, usize) {
    let mut v = Vec::new();
    let mut fora = 0usize;
    for o in rec.observations().filter(|o| o.tag == tag) {
        match o.value.as_f64() {
            Some(x) if o.quality == Quality::Good => v.push((o.t, x)),
            _ => fora += 1,
        }
    }
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    (v, fora)
}

fn avisos_comuns(rec: &Recording, fora: usize) -> Vec<String> {
    let mut avisos = Vec::new();
    if fora > 0 {
        avisos.push(fx(
            "ferramentas-leituras_do_gemeo_fora",
            &[("n", vx(&fora))],
        ));
    }
    if rec.truncated {
        avisos.push(tx("ferramentas-sessao_em_gravacao").to_string());
    }
    avisos
}

/// O diagrama de dispersão com duas tags: cada leitura da tag `y` faz par com a última
/// leitura da tag `x` até o mesmo instante (os sensores não leem juntos). As leituras de `y`
/// antes da primeira de `x` ficam de fora, com aviso. As colunas levam o nome das tags.
pub fn puxar_par(caminho: &str, x: &str, y: &str) -> Result<(Tabela, Origem, Vec<String>), String> {
    if x == y {
        return Err(tx("ferramentas-escolha_duas_tags_diferentes").to_string());
    }
    let rec = abrir(caminho)?;
    let (sx, fx_) = serie(&rec, x);
    let (sy, fy) = serie(&rec, y);
    for (s, tag) in [(&sx, x), (&sy, y)] {
        if s.is_empty() {
            return Err(fx(
                "ferramentas-a_tag_nao_tem_valores",
                &[("tag", vx(&tag))],
            ));
        }
    }
    let mut linhas = Vec::new();
    let mut antes = 0usize;
    let mut i = 0usize;
    let mut ultimo: Option<f64> = None;
    for (t, vy) in &sy {
        while i < sx.len() && sx[i].0 <= *t {
            ultimo = Some(sx[i].1);
            i += 1;
        }
        match ultimo {
            Some(vx_) => linhas.push(vec![utsim_estudo::num(vx_, 6), utsim_estudo::num(*vy, 6)]),
            None => antes += 1,
        }
    }
    let mut avisos = avisos_comuns(&rec, fx_ + fy);
    if antes > 0 {
        avisos.push(fx(
            "ferramentas-pares_antes_de_x",
            &[("n", vx(&antes)), ("x", vx(&x)), ("y", vx(&y))],
        ));
    }
    if linhas.is_empty() {
        return Err(fx(
            "ferramentas-sem_pares_no_gemeo",
            &[("x", vx(&x)), ("y", vx(&y))],
        ));
    }
    let mut t = Tabela::nova(&[x, y]);
    let leituras = linhas.len();
    t.linhas = linhas;
    let origem = Origem::Gemeo {
        gravacao: caminho.trim().to_string(),
        sessao: sessao_de(&rec),
        tag: format!("{x}{SEPARADOR}{y}"),
        leituras,
        hash: rec.hash.clone(),
    };
    Ok((t, origem, avisos))
}

/// A estratificação com uma tag por nó: as leituras boas de cada tag, com o estrato na
/// primeira coluna. O estrato é o nó a que o mapeamento liga a tag; quando a tag não tem
/// nó, ou duas das tags escolhidas caem no mesmo nó, é o nome da tag.
pub fn puxar_estratos(
    caminho: &str,
    escolhidas: &[String],
) -> Result<(Tabela, Origem, Vec<String>), String> {
    if escolhidas.len() < 2 {
        return Err(tx("ferramentas-marque_duas_tags").to_string());
    }
    let rec = abrir(caminho)?;
    let todas = tags(&rec);
    let no = |tag: &str| {
        todas
            .iter()
            .find(|t| t.tag == tag)
            .and_then(|t| t.objeto.clone())
    };
    let mut linhas = Vec::new();
    let mut fora = 0usize;
    for tag in escolhidas {
        let (s, f) = serie(&rec, tag);
        if s.is_empty() {
            return Err(fx("ferramentas-a_tag_nao_tem_valores", &[("tag", vx(tag))]));
        }
        fora += f;
        let estrato = match no(tag) {
            Some(o)
                if escolhidas
                    .iter()
                    .filter(|u| no(u).as_deref() == Some(o.as_str()))
                    .count()
                    == 1 =>
            {
                o
            }
            _ => tag.clone(),
        };
        linhas.extend(
            s.iter()
                .map(|(_, v)| vec![estrato.clone(), utsim_estudo::num(*v, 6)]),
        );
    }
    let mut t = Tabela::nova(&["Nó", "Valor"]);
    let leituras = linhas.len();
    t.linhas = linhas;
    let origem = Origem::Gemeo {
        gravacao: caminho.trim().to_string(),
        sessao: sessao_de(&rec),
        tag: escolhidas.join(SEPARADOR),
        leituras,
        hash: rec.hash.clone(),
    };
    Ok((t, origem, avisos_comuns(&rec, fora)))
}
