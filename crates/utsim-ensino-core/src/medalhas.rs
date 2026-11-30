//! Medals and mastery: what the progress of a student says about the reasoning, not about
//! the insistence. A medal goes to a mission solved with the prediction right at the first
//! run, spending no more than the reference, without a hint, or after an experiment in its
//! sandbox. The mastery of a concept of the glossary is the share of its missions solved
//! with two stars or more. Both come from the progress alone: no points, no ranking.

use serde::{Deserialize, Serialize};

use crate::nota::Resultado;
use crate::pacote::{MissaoCarregada, PacoteCarregado};
use crate::progresso::Progresso;

/// A medal of a mission.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum Medalha {
    /// The predictions right and the mission solved at the first graded run.
    DePrimeira,
    /// Solved spending no more than the reference solution.
    Enxuta,
    /// Solved without opening a hint.
    SemDicas,
    /// Two different scenarios compared in the sandbox of the mission.
    Cientista,
}

/// The medals a mission offers: the lean one only where the reference spends something,
/// the one of the hints only where there are hints, the one of the experiment only where
/// the sandbox has levers to compare.
pub fn possiveis(mc: &MissaoCarregada) -> Vec<Medalha> {
    let m = &mc.missao;
    let mut v = vec![Medalha::DePrimeira];
    if m.custo(&m.completar(&m.referencia)) > 1e-9 {
        v.push(Medalha::Enxuta);
    }
    if !m.dicas.is_empty() {
        v.push(Medalha::SemDicas);
    }
    if !m.alavancas.is_empty() && m.modelagem.is_none() {
        v.push(Medalha::Cientista);
    }
    v
}

/// The medals a graded run earns. `primeira`: it is the first graded run of the mission.
/// `dicas`: the highest hint level the student ever opened in it. A run that does not
/// solve the mission earns none.
pub fn ganhas(r: &Resultado, primeira: bool, dicas: u8) -> Vec<Medalha> {
    let mut v = Vec::new();
    if !r.resolvida {
        return v;
    }
    if primeira && r.previsoes.iter().all(|p| p.certa) {
        v.push(Medalha::DePrimeira);
    }
    if r.custo_referencia > 1e-9 && r.custo <= r.custo_referencia + 1e-9 {
        v.push(Medalha::Enxuta);
    }
    if dicas == 0 {
        v.push(Medalha::SemDicas);
    }
    v
}

/// The medals of a mission the student can still earn: not the one of the first run once
/// there was one, nor the one of the hints once a hint was opened.
pub fn ainda_possiveis(mc: &MissaoCarregada, progresso: &Progresso) -> Vec<Medalha> {
    let reg = progresso.registro(&mc.missao.id);
    let tem = |m: Medalha| reg.is_some_and(|r| r.medalhas.contains(&m));
    possiveis(mc)
        .into_iter()
        .filter(|m| !tem(*m))
        .filter(|m| match m {
            Medalha::DePrimeira => reg.is_none_or(|r| r.tentativas == 0),
            Medalha::SemDicas => reg.is_none_or(|r| r.dicas == 0),
            _ => true,
        })
        .collect()
}

/// The mastery of one concept of the glossary.
#[derive(Clone, Debug, PartialEq)]
pub struct Dominio {
    /// The id of the concept.
    pub conceito: String,
    pub nome: String,
    /// Missions of the concept solved with two stars or more.
    pub feitas: u32,
    /// Missions of the concept in the package.
    pub total: u32,
}

/// The mastery of each concept of the glossary that some mission of the package uses, in
/// the order of the glossary.
pub fn dominio(pacote: &PacoteCarregado, progresso: &Progresso) -> Vec<Dominio> {
    pacote
        .glossario
        .termos
        .iter()
        .filter_map(|t| {
            let missoes: Vec<&MissaoCarregada> = pacote
                .missoes
                .iter()
                .filter(|m| m.missao.conceitos.contains(&t.id))
                .collect();
            if missoes.is_empty() {
                return None;
            }
            let feitas = missoes
                .iter()
                .filter(|m| {
                    progresso
                        .registro(&m.missao.id)
                        .is_some_and(|r| r.resolvida && r.estrelas >= 2)
                })
                .count() as u32;
            Some(Dominio {
                conceito: t.id.clone(),
                nome: t.nome.clone(),
                feitas,
                total: missoes.len() as u32,
            })
        })
        .collect()
}
