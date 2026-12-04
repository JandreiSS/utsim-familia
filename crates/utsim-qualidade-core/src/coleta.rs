//! The glue between the control plan and the control charts, as UTSim Qualidade saves it in
//! the unit folder: the frozen limits of a phase I (collection [`LIMITES`]), the measurements
//! launched on a control-plan line (collection [`MEDICOES`]), which limits apply to a line
//! and how its launches are cut into subgroups for phase II ([`crate::cep::fase2`]).

use serde::{Deserialize, Serialize};
use utsim_posto::Posto;
use utsim_quality::Limits;

use crate::planos::LinhaControle;

/// Collection of the frozen limits.
pub const LIMITES: &str = "cep_limites";

/// Collection of the measurements launched through the control plan.
pub const MEDICOES: &str = "cep_medicoes";

/// The limits of a phase I kept in the unit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LimitesCongelados {
    #[serde(default)]
    pub id: String,
    pub caracteristica: String,
    /// File (or name) of the study's data and its SHA-256.
    #[serde(default)]
    pub dados: String,
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub congelado_em: String,
    pub limites: Limits,
    /// The project's model and the characteristic's node, when the limits were frozen in a
    /// project (empty in a standalone study and in limits of earlier versions).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub modelo: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub objeto: String,
}

impl LimitesCongelados {
    /// The id in the unit: the characteristic, and the node when there is one (a
    /// characteristic of the same name in two nodes keeps two limits).
    pub fn chave(&self) -> String {
        if self.objeto.is_empty() {
            self.caracteristica.clone()
        } else {
            format!("{}@{}", self.caracteristica, self.objeto)
        }
    }
}

/// The measurements of one shift on a control-plan line.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Lancamento {
    #[serde(default)]
    pub id: String,
    /// Id of the control-plan line.
    pub linha: String,
    pub caracteristica: String,
    /// The node of the limits applied (empty when the limits have no node).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub objeto: String,
    /// Date and time of the launch (`AAAA-MM-DDTHH:MM:SSZ`), which gives the order.
    pub quando: String,
    /// The launch's number on the line (1, 2...), which breaks a tie in the same second.
    #[serde(default)]
    pub ordem: usize,
    #[serde(default)]
    pub autor: String,
    pub valores: Vec<f64>,
    /// The lot or production order of the parts measured (empty when not said).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lote: String,
}

impl Lancamento {
    /// The day of the launch (`AAAA-MM-DD`).
    pub fn dia(&self) -> &str {
        self.quando.get(..10).unwrap_or(&self.quando)
    }
}

/// The subgroup size of the limits (1 for individual values). `None` for attribute charts,
/// which are not launched by values.
pub fn tamanho(l: &Limits) -> Option<usize> {
    match l {
        Limits::Variables { n, .. } => Some((*n).max(1)),
        Limits::Fixed { .. } => Some(1),
        _ => None,
    }
}

/// The node of the line: the one of the model it came from, or its work station's.
pub fn no_da_linha(l: &LinhaControle, postos: &[Posto]) -> String {
    if let Some(o) = l.objeto_modelo.as_ref().filter(|o| !o.is_empty()) {
        return o.clone();
    }
    postos
        .iter()
        .find(|p| p.id == l.posto)
        .and_then(|p| p.objeto.clone())
        .unwrap_or_default()
}

/// The frozen limits that apply to the line among `congelados`: the ones of its node
/// ([`no_da_linha`]); without them, the ones without node; or the only record of the
/// characteristic.
pub fn limites_da_linha<'a>(
    l: &LinhaControle,
    postos: &[Posto],
    congelados: &'a [LimitesCongelados],
) -> Option<&'a LimitesCongelados> {
    let nome = l.caracteristica.trim();
    let todos: Vec<&LimitesCongelados> = congelados
        .iter()
        .filter(|r| r.caracteristica == nome)
        .collect();
    let no = no_da_linha(l, postos);
    if !no.is_empty()
        && let Some(r) = todos.iter().find(|r| r.objeto == no)
    {
        return Some(r);
    }
    if let Some(r) = todos.iter().find(|r| r.objeto.is_empty()) {
        return Some(r);
    }
    match todos.as_slice() {
        [r] => Some(r),
        _ => None,
    }
}

/// The launches in order: by time, then by number.
pub fn ordenar(lancamentos: &mut [Lancamento]) {
    lancamentos.sort_by(|a, b| a.quando.cmp(&b.quando).then(a.ordem.cmp(&b.ordem)));
}

/// The launches of line `linha` among `todos`, in order.
pub fn da_linha(todos: &[Lancamento], linha: &str) -> Vec<Lancamento> {
    let mut v: Vec<Lancamento> = todos.iter().filter(|x| x.linha == linha).cloned().collect();
    ordenar(&mut v);
    v
}

/// The subgroups of size `n` of the launches, in the order given (the values of all the
/// launches in a row, cut every `n`; an incomplete last one is left out).
pub fn subgrupos(lancamentos: &[Lancamento], n: usize) -> Vec<Vec<f64>> {
    let n = n.max(1);
    let valores: Vec<f64> = lancamentos
        .iter()
        .flat_map(|x| x.valores.iter().copied())
        .collect();
    valores.chunks_exact(n).map(<[f64]>::to_vec).collect()
}

/// The lot of each subgroup of size `n`, in the order of the launches.
pub fn lotes_por_subgrupo(lancamentos: &[Lancamento], n: usize) -> Vec<String> {
    let n = n.max(1);
    lancamentos
        .iter()
        .flat_map(|x| std::iter::repeat_n(x.lote.trim().to_string(), x.valores.len() / n))
        .collect()
}

/// The launch that brought subgroup `subgrupo` (counted from 1, as on the chart).
pub fn lancamento_do_subgrupo(
    lancamentos: &[Lancamento],
    n: usize,
    subgrupo: usize,
) -> Option<&Lancamento> {
    let n = n.max(1);
    let mut ate = 0;
    lancamentos.iter().find(|x| {
        ate += x.valores.len();
        ate / n >= subgrupo
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limites(car: &str, objeto: &str) -> LimitesCongelados {
        LimitesCongelados {
            id: String::new(),
            caracteristica: car.into(),
            dados: String::new(),
            hash: String::new(),
            congelado_em: String::new(),
            limites: Limits::Fixed {
                center: 0.0,
                lcl: -1.0,
                ucl: 1.0,
            },
            modelo: String::new(),
            objeto: objeto.into(),
        }
    }

    fn lanc(quando: &str, ordem: usize, valores: &[f64], lote: &str) -> Lancamento {
        Lancamento {
            linha: "l1".into(),
            caracteristica: "d".into(),
            quando: quando.into(),
            ordem,
            valores: valores.to_vec(),
            lote: lote.into(),
            ..Lancamento::default()
        }
    }

    #[test]
    fn the_limits_of_the_line() {
        let postos = [Posto {
            id: "p1".into(),
            objeto: Some("Torno".into()),
            ..Posto::default()
        }];
        let l = LinhaControle {
            posto: "p1".into(),
            caracteristica: "d".into(),
            ..LinhaControle::default()
        };
        assert_eq!(no_da_linha(&l, &postos), "Torno");
        let todos = [limites("d", ""), limites("d", "Torno"), limites("x", "")];
        assert_eq!(
            limites_da_linha(&l, &postos, &todos).unwrap().objeto,
            "Torno"
        );
        assert_eq!(limites_da_linha(&l, &[], &todos).unwrap().objeto, "");
        assert_eq!(
            limites_da_linha(&l, &[], &[limites("d", "Fresa")])
                .unwrap()
                .objeto,
            "Fresa"
        );
        assert!(limites_da_linha(&l, &[], &[limites("d", "A"), limites("d", "B")]).is_none());
        assert_eq!(limites("d", "Torno").chave(), "d@Torno");
    }

    #[test]
    fn launches_cut_into_subgroups() {
        let mut outra = lanc("2026-12-01T09:00:00Z", 1, &[9.0], "");
        outra.linha = "l2".into();
        let todos = [
            lanc("2026-12-02T08:00:00Z", 2, &[4.0, 5.0, 6.0], "B"),
            lanc("2026-12-01T08:00:00Z", 1, &[1.0, 2.0, 3.0], "A"),
            outra,
        ];
        let v = da_linha(&todos, "l1");
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].dia(), "2026-12-01");
        assert_eq!(
            subgrupos(&v, 2),
            [vec![1.0, 2.0], vec![3.0, 4.0], vec![5.0, 6.0]]
        );
        assert_eq!(lotes_por_subgrupo(&v, 3), ["A", "B"]);
        assert_eq!(lancamento_do_subgrupo(&v, 2, 2).unwrap().lote, "B");
        assert_eq!(lancamento_do_subgrupo(&v, 2, 1).unwrap().lote, "A");
        assert!(lancamento_do_subgrupo(&v, 2, 4).is_none());
        assert_eq!(tamanho(&limites("d", "").limites), Some(1));
    }
}
