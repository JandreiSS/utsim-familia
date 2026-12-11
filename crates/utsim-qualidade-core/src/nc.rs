//! The non-conformities UTSim Qualidade records in the unit folder (collection [`COLECAO`]):
//! the record as saved, what is still open, and the deadlines of a customer complaint
//! (containment in 24 h and the answer within the agreed days). The names and the texts of
//! the screens stay in the app.

use serde::{Deserialize, Serialize};

use crate::datas::{data_de_dias, dias_de_data};

/// Collection of the non-conformities.
pub const COLECAO: &str = "nao_conformidades";

/// Days the customer gives for the containment of a complaint.
pub const CONTENCAO_DIAS: i64 = 1;

/// Days to answer a complaint when nothing else was agreed.
pub const RESPOSTA_DIAS: u32 = 10;

/// Where the non-conformity was found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origem {
    #[default]
    Interna,
    /// A customer complaint.
    Cliente,
    /// A supplier's lot.
    Fornecedor,
}

impl Origem {
    pub const TODAS: [Origem; 3] = [Origem::Interna, Origem::Cliente, Origem::Fornecedor];
}

/// What is done with the parts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Disposicao {
    /// Not decided yet.
    #[default]
    Pendente,
    Refugo,
    Retrabalho,
    Concessao,
    Devolucao,
}

impl Disposicao {
    pub const TODAS: [Disposicao; 5] = [
        Disposicao::Pendente,
        Disposicao::Refugo,
        Disposicao::Retrabalho,
        Disposicao::Concessao,
        Disposicao::Devolucao,
    ];
}

/// A non-conformity, as UTSim Qualidade saves it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NaoConformidade {
    #[serde(default)]
    pub id: String,
    /// `AAAA-MM-DD`.
    #[serde(default)]
    pub data: String,
    /// Work station (id in the unit), if any.
    #[serde(default)]
    pub posto: String,
    /// Node of the model, if any.
    #[serde(default)]
    pub objeto: String,
    #[serde(default)]
    pub caracteristica: String,
    pub defeito: String,
    #[serde(default)]
    pub descricao: String,
    #[serde(default)]
    pub quantidade: u32,
    #[serde(default)]
    pub origem: Origem,
    #[serde(default)]
    pub disposicao: Disposicao,
    #[serde(default)]
    pub custo: f64,
    #[serde(default)]
    pub encerrada: bool,
    /// Who decides and carries out the disposition (out of the file when empty).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub responsavel: String,
    /// `AAAA-MM-DD` (out of the file when empty).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prazo: String,
    /// The 8D opened from this NC.
    #[serde(default)]
    pub oito_d: Option<String>,
    #[serde(default)]
    pub autor: String,
    /// The customer of a complaint (out of the file when empty).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cliente: String,
    /// The customer's complaint number.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reclamacao: String,
    /// Days agreed to answer (0: [`RESPOSTA_DIAS`]).
    #[serde(default, skip_serializing_if = "e_zero")]
    pub dias_resposta: u32,
    /// When the answer was sent (`AAAA-MM-DD`; empty: not yet).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub respondida_em: String,
    /// The supplier of a supplier NC.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fornecedor: String,
    /// Lot or production order (the received lot, for a supplier).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lote: String,
    /// Who was operating when the nonconformity was made (out of the file when empty), so
    /// an app can tell whether that person was qualified for the station.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub operador: String,
}

fn e_zero(n: &u32) -> bool {
    *n == 0
}

impl NaoConformidade {
    /// Still open (not closed).
    pub fn aberta(&self) -> bool {
        !self.encerrada
    }

    /// No decision on the parts yet.
    pub fn disposicao_pendente(&self) -> bool {
        self.disposicao == Disposicao::Pendente
    }

    /// The deadline (`AAAA-MM-DD`) passed on `hoje` with the NC still open.
    pub fn atrasada(&self, hoje: &str) -> bool {
        self.aberta() && atrasado(&self.prazo, hoje)
    }

    fn depois(&self, dias: i64) -> Option<String> {
        dias_de_data(&self.data).map(|d| data_de_dias(d + dias))
    }

    /// The containment deadline of a complaint ([`CONTENCAO_DIAS`] after the date).
    pub fn prazo_contencao(&self) -> Option<String> {
        (self.origem == Origem::Cliente)
            .then(|| self.depois(CONTENCAO_DIAS))
            .flatten()
    }

    /// The days to answer: the agreed ones, or [`RESPOSTA_DIAS`].
    pub fn dias_para_responder(&self) -> u32 {
        if self.dias_resposta == 0 {
            RESPOSTA_DIAS
        } else {
            self.dias_resposta
        }
    }

    /// The answer deadline of a complaint.
    pub fn prazo_resposta(&self) -> Option<String> {
        (self.origem == Origem::Cliente)
            .then(|| self.depois(i64::from(self.dias_para_responder())))
            .flatten()
    }

    /// A complaint not answered yet (even with the NC closed).
    pub fn resposta_pendente(&self) -> bool {
        self.origem == Origem::Cliente && self.respondida_em.trim().is_empty()
    }

    /// The answer is due and its deadline passed on `hoje`.
    pub fn resposta_atrasada(&self, hoje: &str) -> bool {
        self.resposta_pendente() && self.prazo_resposta().is_some_and(|p| p.as_str() < hoje)
    }
}

/// A date `AAAA-MM-DD` passed on `hoje` (empty or not a date: no).
pub fn atrasado(prazo: &str, hoje: &str) -> bool {
    match (dias_de_data(prazo), dias_de_data(hoje)) {
        (Some(p), Some(h)) => p < h,
        _ => false,
    }
}

/// The NCs, newest first (by date, then by id).
pub fn ordenar(ncs: &mut [NaoConformidade]) {
    ncs.sort_by(|a, b| b.data.cmp(&a.data).then(b.id.cmp(&a.id)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complaint_deadlines_and_open() {
        let mut n = NaoConformidade {
            data: "2026-12-01".into(),
            defeito: "Rebarba".into(),
            origem: Origem::Cliente,
            prazo: "2026-12-03".into(),
            ..NaoConformidade::default()
        };
        assert!(n.aberta() && n.disposicao_pendente());
        assert_eq!(n.prazo_contencao().as_deref(), Some("2026-12-02"));
        assert_eq!(n.prazo_resposta().as_deref(), Some("2026-12-11"));
        assert!(n.atrasada("2026-12-04"));
        assert!(!n.atrasada("2026-12-03"));
        assert!(n.resposta_atrasada("2026-12-12"));
        n.respondida_em = "2026-12-05".into();
        assert!(!n.resposta_pendente());
        n.encerrada = true;
        assert!(!n.atrasada("2026-12-04"));
        n.origem = Origem::Interna;
        assert_eq!(n.prazo_resposta(), None);
    }

    #[test]
    fn the_saved_format_keeps_empty_fields_out() {
        let n = NaoConformidade {
            id: "a".into(),
            defeito: "Risco".into(),
            ..NaoConformidade::default()
        };
        let v = serde_json::to_value(&n).unwrap();
        for k in [
            "responsavel",
            "prazo",
            "cliente",
            "dias_resposta",
            "lote",
            "operador",
        ] {
            assert!(v.get(k).is_none(), "{k}");
        }
        assert_eq!(v["disposicao"], "pendente");
        assert_eq!(v["origem"], "interna");
        let de_volta: NaoConformidade = serde_json::from_value(v).unwrap();
        assert_eq!(de_volta, n);
    }
}
