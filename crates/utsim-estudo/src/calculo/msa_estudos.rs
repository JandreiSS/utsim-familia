//! Os estudos de MSA além do R&R, sobre os núcleos de `utsim_quality`:
//!
//! - **Tipo 1**: uma peça de referência medida várias vezes pelo mesmo instrumento. Dá o
//!   viés com o teste t e os índices Cg e Cgk (20 % da tolerância contra 6 desvios; o Cgk
//!   desconta o viés de 10 % da tolerância). Aceito com Cg e Cgk ≥ 1,33.
//! - **Linearidade**: peças de referências diferentes medidas várias vezes. A reta do viés
//!   contra a referência diz se o instrumento erra mais numa ponta da faixa.
//! - **Atributos**: peças avaliadas (aprovada, reprovada...) por vários avaliadores, com
//!   ou sem a resposta padrão. Concordância de cada avaliador consigo, com o padrão e entre
//!   todos, com o kappa de Fleiss e de Cohen.

use utsim_ferramentas::relatorios::{Chart, ChartKind, Tone};
use utsim_quality::attribute::{self, Rating};
use utsim_quality::msa;

use super::{Resultado, avisar_invalidas, col};
use crate::tabela::numero;
use crate::{Aplicacao, num};

/// O nível de confiança dos intervalos dos estudos.
const NIVEL: f64 = 0.95;
/// O mínimo usual de Cg e Cgk.
pub const CG_MINIMO: f64 = 1.33;

fn tolerancia(a: &Aplicacao) -> Option<f64> {
    let p = &a.parametros;
    p.tolerancia
        .or_else(|| p.lse.zip(p.lie).map(|(s, i)| s - i))
        .filter(|t| *t > 0.0)
}

fn tom_p(p: f64) -> Tone {
    if p < 0.05 { Tone::Warn } else { Tone::Ok }
}

/// Estudo tipo 1: viés, Cg e Cgk de uma referência.
pub(super) fn tipo1(a: &Aplicacao, r: &mut Resultado) {
    let cv = col(a, 0, 0);
    avisar_invalidas(a, r, cv);
    let valores = a.tabela.numeros(cv);
    let Some(referencia) = a.parametros.referencia else {
        r.avisos
            .push("Informe o valor de referência da peça padrão nos parâmetros.".into());
        return;
    };
    let b = match msa::bias(referencia, &valores, NIVEL) {
        Ok(b) => b,
        Err(e) => {
            r.avisos
                .push(format!("O estudo tipo 1 não pôde ser calculado: {e}."));
            return;
        }
    };
    if valores.len() < 25 {
        r.avisos.push(format!(
            "O estudo tipo 1 pede ao menos 25 medições (o usual é 50); há {}.",
            valores.len()
        ));
    }
    r.kpi("Viés", num(b.bias, 5), "média − referência");
    r.kpi("p do viés", num(b.p_value, 4), "teste t de viés = 0");
    let mut aceito = None;
    match tolerancia(a) {
        Some(t) if b.sd > 0.0 => {
            let cg = 0.2 * t / (6.0 * b.sd);
            let cgk = (0.1 * t - b.bias.abs()) / (3.0 * b.sd);
            r.kpi("Cg", num(cg, 2), "0,2·T / 6s (≥ 1,33)");
            r.kpi("Cgk", num(cgk, 2), "(0,1·T − |viés|) / 3s (≥ 1,33)");
            aceito = Some(cg >= CG_MINIMO && cgk >= CG_MINIMO);
            r.quadro(
                "Índices do instrumento",
                &["Índice", "Valor", "Mínimo"],
                vec![
                    vec!["Cg".into(), num(cg, 3), num(CG_MINIMO, 2)],
                    vec!["Cgk".into(), num(cgk, 3), num(CG_MINIMO, 2)],
                ],
                &[],
            );
        }
        Some(_) => r.avisos.push(
            "As medições são todas iguais: o desvio é zero e Cg e Cgk não se calculam.".into(),
        ),
        None => r
            .avisos
            .push("Informe a tolerância (ou LIE e LSE) para calcular Cg e Cgk.".into()),
    }
    r.quadro(
        "Viés",
        &[
            "Referência",
            "n",
            "Média",
            "Desvio",
            "Viés",
            "IC 95 %",
            "t",
            "p",
        ],
        vec![vec![
            num(b.reference, 5),
            b.n.to_string(),
            num(b.mean, 5),
            num(b.sd, 5),
            num(b.bias, 5),
            format!("{} a {}", num(b.ci.0, 5), num(b.ci.1, 5)),
            num(b.t, 3),
            num(b.p_value, 4),
        ]],
        &[],
    );
    r.achado(
        tom_p(b.p_value),
        "Viés",
        if b.p_value < 0.05 {
            format!(
                "O instrumento tem viés significativo de {} (p = {}): ajuste ou corrija a leitura.",
                num(b.bias, 5),
                num(b.p_value, 4)
            )
        } else {
            format!(
                "O viés de {} não é significativo (p = {}).",
                num(b.bias, 5),
                num(b.p_value, 4)
            )
        },
    );
    if let Some(ok) = aceito {
        r.achado(
            if ok { Tone::Ok } else { Tone::Danger },
            "Instrumento",
            if ok {
                "Cg e Cgk atingem 1,33: o instrumento serve para esta tolerância.".into()
            } else {
                "Cg ou Cgk abaixo de 1,33: o instrumento não serve para esta tolerância sem melhoria.".into()
            },
        );
    }
    let mut hlines = vec![("Referência".into(), referencia)];
    if let Some(t) = tolerancia(a) {
        hlines.push(("Ref. + 0,1·T".into(), referencia + 0.1 * t));
        hlines.push(("Ref. − 0,1·T".into(), referencia - 0.1 * t));
    }
    r.graficos.push(Chart {
        title: "Medições da peça de referência".into(),
        labels: (1..=valores.len()).map(|i| i.to_string()).collect(),
        series: vec![("Medição".into(), valores)],
        hlines,
        kind: ChartKind::Lines,
        ..Chart::default()
    });
}

/// Linearidade e viés por referência.
pub(super) fn linearidade(a: &Aplicacao, r: &mut Resultado) {
    let (cr, cv) = (col(a, 0, 0), col(a, 1, 1));
    avisar_invalidas(a, r, cr);
    avisar_invalidas(a, r, cv);
    let pares: Vec<(f64, f64)> = a
        .tabela
        .linhas
        .iter()
        .filter_map(|l| Some((numero(l.get(cr)?)?, numero(l.get(cv)?)?)))
        .collect();
    let l = match msa::linearity(&pares, tolerancia(a), NIVEL) {
        Ok(l) => l,
        Err(e) => {
            r.avisos.push(format!(
                "O estudo de linearidade não pôde ser calculado: {e}."
            ));
            return;
        }
    };
    r.kpi(
        "Inclinação",
        num(l.slope, 5),
        "viés por unidade de referência",
    );
    r.kpi("p da inclinação", num(l.p_slope, 4), "");
    r.kpi(
        "%Linearidade",
        format!("{} %", num(l.pct_linearity, 2)),
        "100·|inclinação|",
    );
    if let Some(v) = l.linearity {
        r.kpi("Linearidade", num(v, 5), "|inclinação|·tolerância");
    }
    r.kpi("R²", num(l.r2, 3), "");
    r.quadro(
        "Viés por referência",
        &["Referência", "n", "Média", "Viés", "IC 95 %", "p"],
        l.per_reference
            .iter()
            .map(|b| {
                vec![
                    num(b.reference, 5),
                    b.n.to_string(),
                    num(b.mean, 5),
                    num(b.bias, 5),
                    format!("{} a {}", num(b.ci.0, 5), num(b.ci.1, 5)),
                    num(b.p_value, 4),
                ]
            })
            .collect(),
        &[],
    );
    r.quadro(
        "Reta do viés",
        &["Termo", "Coeficiente", "Erro padrão", "p"],
        vec![
            vec![
                "Intercepto".into(),
                num(l.intercept, 5),
                num(l.se_intercept, 5),
                num(l.p_intercept, 4),
            ],
            vec![
                "Inclinação".into(),
                num(l.slope, 5),
                num(l.se_slope, 5),
                num(l.p_slope, 4),
            ],
        ],
        &[],
    );
    r.achado(
        tom_p(l.p_slope),
        "Linearidade",
        if l.p_slope < 0.05 {
            format!(
                "O viés muda ao longo da faixa (inclinação {}, p = {}): o instrumento erra mais numa das pontas.",
                num(l.slope, 5),
                num(l.p_slope, 4)
            )
        } else {
            format!(
                "O viés não muda ao longo da faixa (p da inclinação = {}).",
                num(l.p_slope, 4)
            )
        },
    );
    let com_vies: Vec<String> = l
        .per_reference
        .iter()
        .filter(|b| b.p_value < 0.05)
        .map(|b| num(b.reference, 4))
        .collect();
    r.achado(
        if com_vies.is_empty() {
            Tone::Ok
        } else {
            Tone::Warn
        },
        "Viés",
        if com_vies.is_empty() {
            "Nenhuma referência tem viés significativo.".into()
        } else {
            format!(
                "Viés significativo nas referências {}.",
                com_vies.join(", ")
            )
        },
    );
    r.graficos.push(Chart {
        title: "Viés contra a referência".into(),
        series: vec![
            ("Referência".into(), pares.iter().map(|p| p.0).collect()),
            ("Viés".into(), pares.iter().map(|p| p.1 - p.0).collect()),
        ],
        hlines: vec![("Viés zero".into(), 0.0)],
        kind: ChartKind::Scatter,
        ..Chart::default()
    });
}

/// Concordância por atributos.
pub(super) fn atributos(a: &Aplicacao, r: &mut Resultado) {
    let (cp, ca, cr, cs) = (col(a, 0, 0), col(a, 1, 1), col(a, 2, 2), col(a, 3, 3));
    let celula = |l: &Vec<String>, c: usize| l.get(c).map(|t| t.trim().to_string());
    let notas: Vec<Rating> = a
        .tabela
        .linhas
        .iter()
        .filter_map(|l| {
            Some(Rating {
                item: celula(l, cp)?,
                appraiser: celula(l, ca)?,
                response: celula(l, cr)?,
                standard: celula(l, cs).filter(|s| !s.is_empty()),
            })
        })
        .filter(|n| !n.item.is_empty() && !n.appraiser.is_empty() && !n.response.is_empty())
        .collect();
    let e = match attribute::attribute_agreement(&notas, NIVEL) {
        Ok(e) => e,
        Err(e) => {
            r.avisos.push(format!(
                "O estudo por atributos não pôde ser calculado: {e}."
            ));
            return;
        }
    };
    r.avisos.extend(e.warnings.iter().cloned());
    let pct = |g: &attribute::Agreement| format!("{} %", num(g.percent, 1));
    r.kpi(
        "Entre avaliadores",
        pct(&e.between),
        "peças com todas as notas iguais",
    );
    if let Some(g) = &e.all_vs_standard {
        r.kpi("Todos × padrão", pct(g), "peças com todas as notas certas");
    }
    if let Some(f) = &e.fleiss_all {
        r.kpi(
            "Kappa de Fleiss",
            num(f.overall.kappa, 3),
            "todas as notas (≥ 0,75 bom)",
        );
    }
    r.kpi(
        "Estudo",
        format!("{} × {} × {}", e.items, e.appraisers.len(), e.trials),
        "peças × avaliadores × repetições",
    );
    let opt = |g: &Option<attribute::Agreement>| {
        g.as_ref().map_or("—".into(), |g| {
            format!("{} ({}/{})", pct(g), g.matched, g.inspected)
        })
    };
    let k = |v: Option<f64>| v.map_or("—".into(), |v| num(v, 3));
    r.quadro(
        "Por avaliador",
        &[
            "Avaliador",
            "Consigo",
            "Kappa consigo",
            "× padrão",
            "Kappa × padrão",
        ],
        e.appraisers
            .iter()
            .map(|x| {
                vec![
                    x.appraiser.clone(),
                    opt(&x.within),
                    k(x.kappa_within),
                    opt(&x.vs_standard),
                    k(x.kappa_vs_standard),
                ]
            })
            .collect(),
        &[],
    );
    let kappa = e
        .fleiss_all
        .as_ref()
        .map(|f| f.overall.kappa)
        .unwrap_or(f64::NAN);
    r.achado(
        if kappa >= 0.9 {
            Tone::Ok
        } else if kappa >= 0.75 {
            Tone::Warn
        } else {
            Tone::Danger
        },
        "Sistema de inspeção",
        if kappa >= 0.9 {
            format!("Concordância excelente (kappa {}).", num(kappa, 3))
        } else if kappa >= 0.75 {
            format!(
                "Concordância boa, mas abaixo de 0,9 (kappa {}): reveja os critérios com a equipe.",
                num(kappa, 3)
            )
        } else {
            format!(
                "Concordância fraca (kappa {}): o critério de aprovação não está claro para os avaliadores.",
                num(kappa, 3)
            )
        },
    );
    let fracos: Vec<&str> = e
        .appraisers
        .iter()
        .filter(|x| x.kappa_vs_standard.is_some_and(|k| k < 0.75))
        .map(|x| x.appraiser.as_str())
        .collect();
    if !fracos.is_empty() {
        r.achado(
            Tone::Warn,
            "Treino",
            format!("Discordam do padrão (kappa < 0,75): {}.", fracos.join(", ")),
        );
    }
    let barras = |f: &dyn Fn(&attribute::AppraiserResult) -> Option<f64>| {
        e.appraisers.iter().map(|x| f(x).unwrap_or(0.0)).collect()
    };
    let mut series = vec![(
        "Consigo".into(),
        barras(&|x| x.within.as_ref().map(|g| g.percent)),
    )];
    if e.appraisers.iter().any(|x| x.vs_standard.is_some()) {
        series.push((
            "× padrão".into(),
            barras(&|x| x.vs_standard.as_ref().map(|g| g.percent)),
        ));
    }
    r.graficos.push(Chart {
        title: "Concordância por avaliador (%)".into(),
        bars: true,
        labels: e.appraisers.iter().map(|x| x.appraiser.clone()).collect(),
        series,
        hlines: vec![("90 %".into(), 90.0)],
        kind: ChartKind::Bars,
        ..Chart::default()
    });
}
