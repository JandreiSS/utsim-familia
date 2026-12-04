//! The open actions of a unit, in one list: what is still to do in the open 8Ds
//! (containment, corrective and preventive tasks), in the open non-conformities (decide and
//! carry out the disposition) and the answer owed to the customer of a complaint, by
//! deadline. The texts of the screen (what to do, where it came from) stay in the app.

use crate::datas::dias_de_data;
use crate::nc::NaoConformidade;
use crate::oito_d::{OitoD, Tarefa};

/// Where an action comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tipo {
    /// D3 of an 8D.
    Contencao,
    /// D5 and D6 of an 8D.
    Corretiva,
    /// D7 of an 8D.
    Preventiva,
    /// An open NC: decide the disposition and close it.
    Disposicao,
    /// A customer complaint: answer within the customer's deadline.
    Resposta,
}

impl Tipo {
    pub const TODOS: [Tipo; 5] = [
        Tipo::Contencao,
        Tipo::Corretiva,
        Tipo::Preventiva,
        Tipo::Disposicao,
        Tipo::Resposta,
    ];
}

/// The record where the action is saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Onde {
    /// Task `indice` of the list of the action's type in 8D `id`.
    OitoD { id: String, indice: usize },
    /// Non-conformity `id`.
    Nc(String),
}

/// An open action.
#[derive(Clone, Debug, PartialEq)]
pub struct AcaoAberta {
    pub tipo: Tipo,
    pub onde: Onde,
    /// The 8D task's text, as saved (empty for an NC: the app writes it from the NC).
    pub tarefa: String,
    pub responsavel: String,
    /// `AAAA-MM-DD`, or empty. The answer's is the complaint's answer deadline.
    pub prazo: String,
    /// Work station (id in the unit) of the 8D or the NC, if any.
    pub posto: String,
    /// The 8D's title (empty for an NC).
    pub titulo: String,
    /// The NC's position in the list given to [`em_aberto`] (`None` for an 8D task).
    pub nc: Option<usize>,
    /// "Done" can be marked now (an NC closes only with the disposition decided).
    pub pode_fechar: bool,
}

/// How far a deadline is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Situacao {
    /// Overdue for so many days.
    Atrasada(i64),
    VenceHoje,
    /// Due in so many days.
    NoPrazo(i64),
    SemPrazo,
}

impl Situacao {
    pub fn atrasada(self) -> bool {
        matches!(self, Situacao::Atrasada(_))
    }
}

/// How the deadline `prazo` (`AAAA-MM-DD`) stands on `hoje`.
pub fn situacao(prazo: &str, hoje: &str) -> Situacao {
    match (dias_de_data(prazo.trim()), dias_de_data(hoje)) {
        (Some(p), Some(h)) if p < h => Situacao::Atrasada(h - p),
        (Some(p), Some(h)) if p == h => Situacao::VenceHoje,
        (Some(p), Some(h)) => Situacao::NoPrazo(p - h),
        _ => Situacao::SemPrazo,
    }
}

/// The task passed its deadline on `hoje` and was not done.
pub fn tarefa_atrasada(t: &Tarefa, hoje: &str) -> bool {
    !t.feita && situacao(&t.prazo, hoje).atrasada()
}

/// The open actions of the open 8Ds and NCs, by deadline (the oldest first, the ones without
/// deadline at the end; equal deadlines keep the order: 8D tasks, NCs, answers, each in the
/// order given).
pub fn em_aberto(oitos: &[OitoD], ncs: &[NaoConformidade]) -> Vec<AcaoAberta> {
    let mut v = Vec::new();
    for d in oitos.iter().filter(|d| d.encerrado_em.is_empty()) {
        let listas: [(Tipo, Vec<&Tarefa>); 3] = [
            (Tipo::Contencao, d.contencao.iter().collect()),
            (Tipo::Corretiva, d.acoes.iter().map(|a| &a.tarefa).collect()),
            (Tipo::Preventiva, d.prevencao.acoes.iter().collect()),
        ];
        for (tipo, tarefas) in listas {
            for (indice, t) in tarefas.into_iter().enumerate() {
                if t.feita {
                    continue;
                }
                v.push(AcaoAberta {
                    tipo,
                    onde: Onde::OitoD {
                        id: d.id.clone(),
                        indice,
                    },
                    tarefa: t.acao.clone(),
                    responsavel: t.responsavel.clone(),
                    prazo: t.prazo.clone(),
                    posto: d.posto.clone(),
                    titulo: d.titulo.clone(),
                    nc: None,
                    pode_fechar: true,
                });
            }
        }
    }
    for (i, n) in ncs.iter().enumerate().filter(|(_, n)| n.aberta()) {
        v.push(AcaoAberta {
            tipo: Tipo::Disposicao,
            onde: Onde::Nc(n.id.clone()),
            tarefa: String::new(),
            responsavel: n.responsavel.clone(),
            prazo: n.prazo.clone(),
            posto: n.posto.clone(),
            titulo: String::new(),
            nc: Some(i),
            pode_fechar: !n.disposicao_pendente(),
        });
    }
    // The answer to the customer, until it is sent (even with the NC closed).
    for (i, n) in ncs
        .iter()
        .enumerate()
        .filter(|(_, n)| n.resposta_pendente())
    {
        v.push(AcaoAberta {
            tipo: Tipo::Resposta,
            onde: Onde::Nc(n.id.clone()),
            tarefa: String::new(),
            responsavel: n.responsavel.clone(),
            prazo: n.prazo_resposta().unwrap_or_default(),
            posto: n.posto.clone(),
            titulo: String::new(),
            nc: Some(i),
            pode_fechar: true,
        });
    }
    v.sort_by(|a, b| {
        (a.prazo.trim().is_empty(), a.prazo.trim())
            .cmp(&(b.prazo.trim().is_empty(), b.prazo.trim()))
    });
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nc::{Disposicao, Origem};

    fn tarefa(acao: &str, prazo: &str, feita: bool) -> Tarefa {
        Tarefa {
            acao: acao.into(),
            prazo: prazo.into(),
            feita,
            ..Tarefa::default()
        }
    }

    #[test]
    fn open_actions_by_deadline() {
        let d = OitoD {
            id: "d1".into(),
            titulo: "Rebarba".into(),
            posto: "p1".into(),
            contencao: vec![
                tarefa("Separar", "2026-12-02", false),
                tarefa("Avisar", "", true),
            ],
            ..OitoD::default()
        };
        let fechado = OitoD {
            id: "d2".into(),
            contencao: vec![tarefa("x", "2026-01-01", false)],
            encerrado_em: "2026-11-30".into(),
            ..OitoD::default()
        };
        let ncs = [
            NaoConformidade {
                id: "n1".into(),
                data: "2026-12-01".into(),
                defeito: "Risco".into(),
                origem: Origem::Cliente,
                prazo: "2026-12-05".into(),
                ..NaoConformidade::default()
            },
            NaoConformidade {
                id: "n2".into(),
                defeito: "Trinca".into(),
                disposicao: Disposicao::Refugo,
                ..NaoConformidade::default()
            },
            NaoConformidade {
                id: "n3".into(),
                defeito: "Fechada".into(),
                encerrada: true,
                ..NaoConformidade::default()
            },
        ];
        let v = em_aberto(&[d, fechado], &ncs);
        let resumo: Vec<(Tipo, &str)> = v.iter().map(|a| (a.tipo, a.prazo.as_str())).collect();
        assert_eq!(
            resumo,
            [
                (Tipo::Contencao, "2026-12-02"),
                (Tipo::Disposicao, "2026-12-05"),
                (Tipo::Resposta, "2026-12-11"),
                (Tipo::Disposicao, ""),
            ]
        );
        assert_eq!(v[0].titulo, "Rebarba");
        assert_eq!(v[0].posto, "p1");
        assert!(!v[1].pode_fechar);
        assert_eq!((v[1].nc, v[2].nc, v[3].nc), (Some(0), Some(0), Some(1)));
        assert_eq!(v[0].nc, None);
        assert!(v[3].pode_fechar);
        assert_eq!(situacao("2026-12-02", "2026-12-04"), Situacao::Atrasada(2));
        assert_eq!(situacao("2026-12-04", "2026-12-04"), Situacao::VenceHoje);
        assert_eq!(situacao("", "2026-12-04"), Situacao::SemPrazo);
        assert!(tarefa_atrasada(
            &tarefa("a", "2026-12-01", false),
            "2026-12-02"
        ));
    }
}
