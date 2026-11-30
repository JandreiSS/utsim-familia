//! The student's progress in a package: best and last grade per mission, stars, and
//! which missions are unlocked (each solved mission unlocks the next one).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::missao::Decisoes;
use crate::nota::{Aposta, Direcao, RespostaPrevisao, Resultado, Tentativa, direcao, principal};
use crate::pacote::{PacoteCarregado, Registro};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct RegistroMissao {
    pub tentativas: u32,
    pub melhor_nota: f64,
    pub ultima_nota: f64,
    /// Best stars reached.
    pub estrelas: u8,
    pub resolvida: bool,
    /// Highest hint level ever opened.
    pub dicas: u8,
    /// The predictions the student confirmed before seeing the factory run (the live
    /// sample only starts after them): they come back locked when the mission is opened
    /// again, also before any graded run.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub previsao: BTreeMap<String, RespostaPrevisao>,
    /// How sure the student was of the confirmed predictions (1 to 3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confianca: Option<u8>,
    /// The graded runs of the mission, in order (the last [`MAX_TRILHA`]): the trail the
    /// student sees, with the bets on the direction.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trilha: Vec<Passo>,
    /// The medals earned in the mission ([`crate::medalhas`]), in their order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub medalhas: Vec<crate::medalhas::Medalha>,
}

/// The steps of the trail kept per mission.
pub const MAX_TRILHA: usize = 40;

/// One graded run in the trail of a mission: its decisions and the main measure
/// ([`principal`]), with the bet made before it and what the measure did.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Passo {
    pub rodada: u32,
    pub decisoes: Decisoes,
    pub nota: f64,
    pub resolvida: bool,
    /// The main measure: mean, half the interval and the value in each replication.
    pub media: f64,
    pub meia_largura: f64,
    #[serde(default)]
    pub amostras: Vec<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aposta: Option<Aposta>,
    /// Against the step before it (`None` in the first, or with other decisions missing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direcao: Option<Direcao>,
}

impl RegistroMissao {
    /// The bets on the direction: how many were right, and how many were made.
    pub fn apostas(&self) -> (u32, u32) {
        let mut certas = 0;
        let mut feitas = 0;
        for p in &self.trilha {
            if let (Some(a), Some(d)) = (p.aposta, p.direcao) {
                feitas += 1;
                if a.certa(d) {
                    certas += 1;
                }
            }
        }
        (certas, feitas)
    }
}

impl RegistroMissao {
    pub fn nota(&self, registro: Registro) -> f64 {
        match registro {
            Registro::Melhor => self.melhor_nota,
            Registro::Ultima => self.ultima_nota,
        }
    }
}

/// Progress per package hash is kept by the caller; this is one package.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Progresso {
    pub missoes: BTreeMap<String, RegistroMissao>,
}

impl Progresso {
    /// Records a graded attempt.
    pub fn registrar(&mut self, missao: &str, r: &Resultado, dicas: u8) {
        let e = self.missoes.entry(missao.to_string()).or_default();
        let primeira = e.tentativas == 0;
        e.tentativas += 1;
        e.ultima_nota = r.nota;
        e.melhor_nota = e.melhor_nota.max(r.nota);
        e.estrelas = e.estrelas.max(r.estrelas);
        e.resolvida |= r.resolvida;
        e.dicas = e.dicas.max(dicas);
        for m in crate::medalhas::ganhas(r, primeira, e.dicas) {
            if !e.medalhas.contains(&m) {
                e.medalhas.push(m);
            }
        }
        e.medalhas.sort();
    }

    /// The student compared two different scenarios in the sandbox of `missao`: the medal
    /// of the experiment, once the mission is solved (the sandbox opens after that).
    /// Returns whether the medal is new.
    pub fn marcar_experimento(&mut self, missao: &str) -> bool {
        let Some(e) = self.missoes.get_mut(missao).filter(|e| e.resolvida) else {
            return false;
        };
        if e.medalhas.contains(&crate::medalhas::Medalha::Cientista) {
            return false;
        }
        e.medalhas.push(crate::medalhas::Medalha::Cientista);
        e.medalhas.sort();
        true
    }

    /// Keeps the predictions the student confirmed in `missao`, and how sure of them.
    pub fn confirmar_previsao(
        &mut self,
        missao: &str,
        previsoes: &BTreeMap<String, RespostaPrevisao>,
        confianca: Option<u8>,
    ) {
        let e = self.missoes.entry(missao.to_string()).or_default();
        e.previsao = previsoes.clone();
        e.confianca = confianca;
    }

    /// Adds a graded run to the trail of `missao`: the main measure of `r`, the bet of `t`
    /// and the direction against the step before. A result without measures (a mission of
    /// questions only) leaves no step.
    pub fn registrar_passo(&mut self, missao: &str, t: &Tentativa, r: &Resultado) {
        let Some(m) = principal(r) else { return };
        let e = self.missoes.entry(missao.to_string()).or_default();
        let dir = e
            .trilha
            .last()
            .map(|antes| direcao(&antes.amostras, &m.amostras, m.objetivo));
        e.trilha.push(Passo {
            rodada: t.rodada,
            decisoes: t.decisoes.clone(),
            nota: r.nota,
            resolvida: r.resolvida,
            media: m.aluno.media,
            meia_largura: m.aluno.meia_largura,
            amostras: m.amostras.clone(),
            aposta: t.aposta.filter(|_| dir.is_some()),
            direcao: dir,
        });
        if e.trilha.len() > MAX_TRILHA {
            let sobra = e.trilha.len() - MAX_TRILHA;
            e.trilha.drain(..sobra);
        }
    }

    /// The predictions confirmed in `missao`, when there are any.
    pub fn previsao_confirmada(&self, missao: &str) -> Option<&BTreeMap<String, RespostaPrevisao>> {
        self.missoes
            .get(missao)
            .map(|r| &r.previsao)
            .filter(|p| !p.is_empty())
    }

    pub fn registro(&self, missao: &str) -> Option<&RegistroMissao> {
        self.missoes.get(missao)
    }

    pub fn resolvida(&self, missao: &str) -> bool {
        self.missoes.get(missao).is_some_and(|r| r.resolvida)
    }

    /// Whether mission `i` of `pacote` is unlocked: the first of each act is open when
    /// the previous act is finished (the first act is always open); the others need the
    /// previous mission solved.
    pub fn liberada(&self, pacote: &PacoteCarregado, i: usize) -> bool {
        if i == 0 {
            return true;
        }
        let Some(m) = pacote.missoes.get(i) else {
            return false;
        };
        let anterior = &pacote.missoes[i - 1];
        if anterior.ato == m.ato {
            return self.resolvida(&anterior.missao.id);
        }
        // First of a new act: every mission of the previous act solved.
        pacote
            .missoes
            .iter()
            .filter(|x| x.ato == anterior.ato)
            .all(|x| self.resolvida(&x.missao.id))
    }

    /// Total stars in the package.
    pub fn estrelas(&self) -> u32 {
        self.missoes.values().map(|r| r.estrelas as u32).sum()
    }
}
