//! The class mode (ED7): a mission led by the teacher on the projector, in steps, with the
//! votes of the class on its predictions.
//!
//! The teacher asks the question, counts the raised hands of each option and types the
//! counts; after the students talk in pairs, the class may vote once more, and the first
//! count stays. For a question whose answer is a number, the teacher types some guesses.
//! After the run the votes are set against the right answer: how many got it in each vote,
//! and what the talk in pairs changed.
//!
//! Nothing here is graded and nothing goes to the progress or to the journal of the
//! teacher. The votes may be kept as lines of a table ([`LinhaAta`]), to compare classes.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::missao::{Missao, Previsao};
use crate::nota::{RespostaPrevisao, Resultado, fmt_num};
use crate::pacote::MissaoCarregada;

/// The steps of a mission in class, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Passo {
    /// The statement and the scene.
    Situacao,
    /// The class votes on the predictions.
    Previsao,
    /// The class decides the levers.
    Decisao,
    /// The run of the decision, with the factory on the scene.
    Rodada,
    /// The votes against the right answer, and the result against the goal.
    Confronto,
}

/// The votes at most: one before and one after the talk in pairs.
pub const MAX_VOTACOES: usize = 2;
/// The guesses of a number at most.
pub const MAX_PALPITES: usize = 12;

/// Whether the mission can be led in class: a modelling mission asks for a model file of
/// each student, not for a decision of the class.
pub fn serve(mc: &MissaoCarregada) -> bool {
    mc.missao.modelagem.is_none()
}

/// The steps the mission has in class: no prediction step without predictions, no
/// decision step without levers or pieces.
pub fn passos(missao: &Missao) -> Vec<Passo> {
    let mut v = vec![Passo::Situacao];
    if !missao.previsao.is_empty() {
        v.push(Passo::Previsao);
    }
    if !missao.alavancas.is_empty() || missao.tem_pecas() {
        v.push(Passo::Decisao);
    }
    v.push(Passo::Rodada);
    v.push(Passo::Confronto);
    v
}

/// One prediction as it is asked to the class.
#[derive(Clone, Debug, PartialEq)]
pub struct Pergunta {
    pub id: String,
    pub texto: String,
    /// The options to vote on; empty when the answer is a number.
    pub opcoes: Vec<String>,
    /// The unit of a number.
    pub unidade: String,
}

/// The predictions of the mission as questions to the class.
pub fn perguntas(missao: &Missao) -> Vec<Pergunta> {
    missao
        .previsao
        .iter()
        .map(|p| {
            let (opcoes, unidade) = match p {
                Previsao::Escolha { opcoes, .. } => (
                    opcoes.iter().map(|o| o.rotulo.clone()).collect(),
                    String::new(),
                ),
                Previsao::Dados {
                    conjunto, questao, ..
                } if questao.e_escolha() => (
                    missao
                        .conjunto(conjunto)
                        .map(|c| questao.opcoes(c))
                        .unwrap_or_default(),
                    String::new(),
                ),
                Previsao::Valor { unidade, .. }
                | Previsao::Calculo { unidade, .. }
                | Previsao::Dados { unidade, .. } => (Vec::new(), unidade.clone()),
            };
            Pergunta {
                id: p.id().to_string(),
                texto: p.pergunta().to_string(),
                opcoes,
                unidade,
            }
        })
        .collect()
}

/// The votes of the class on one question.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Votos {
    /// One count of hands per option, per vote (at most [`MAX_VOTACOES`]).
    #[serde(default)]
    pub votacoes: Vec<Vec<u32>>,
    /// The guesses of a question whose answer is a number.
    #[serde(default)]
    pub palpites: Vec<f64>,
}

impl Votos {
    /// The first vote, with no hands yet (no vote for a number).
    pub fn nova(opcoes: usize) -> Votos {
        Votos {
            votacoes: if opcoes > 0 {
                vec![vec![0; opcoes]]
            } else {
                Vec::new()
            },
            palpites: Vec::new(),
        }
    }

    /// The hands counted in vote `v`.
    pub fn total(&self, v: usize) -> u32 {
        self.votacoes.get(v).map_or(0, |x| x.iter().sum())
    }

    /// The share of vote `v` that went to `opcao` (0 without hands).
    pub fn fracao(&self, v: usize, opcao: usize) -> f64 {
        let total = self.total(v);
        if total == 0 {
            return 0.0;
        }
        let n = self
            .votacoes
            .get(v)
            .and_then(|x| x.get(opcao))
            .copied()
            .unwrap_or(0);
        f64::from(n) / f64::from(total)
    }

    /// The last vote that has hands.
    pub fn ultima(&self) -> Option<usize> {
        (0..self.votacoes.len()).rev().find(|v| self.total(*v) > 0)
    }

    /// The option the class picked: the one with the most hands in the last vote. `None`
    /// without hands, or with a tie at the top (the class has no prediction then).
    pub fn mais_votada(&self) -> Option<usize> {
        let v = &self.votacoes[self.ultima()?];
        let maior = *v.iter().max()?;
        let mut com_maior = v.iter().enumerate().filter(|(_, n)| **n == maior);
        let (i, _) = com_maior.next()?;
        com_maior.next().is_none().then_some(i)
    }

    /// Whether the last vote has a tie at the top.
    pub fn empate(&self) -> bool {
        self.ultima().is_some() && self.mais_votada().is_none()
    }

    /// Opens the vote after the talk in pairs. `false` when there is no first count yet,
    /// or the class already voted twice.
    pub fn votar_de_novo(&mut self) -> bool {
        if self.votacoes.len() != 1 || self.total(0) == 0 {
            return false;
        }
        let n = self.votacoes[0].len();
        self.votacoes.push(vec![0; n]);
        true
    }

    /// Drops the second vote.
    pub fn apagar_segunda(&mut self) {
        self.votacoes.truncate(1);
    }

    /// How many of vote `v` picked the right option, and how many voted.
    pub fn acertos(&self, v: usize, certa: usize) -> (u32, u32) {
        let n = self
            .votacoes
            .get(v)
            .and_then(|x| x.get(certa))
            .copied()
            .unwrap_or(0);
        (n, self.total(v))
    }

    /// What the talk in pairs changed: the share of right answers of the second vote
    /// minus that of the first, in percentage points. `None` without two votes with hands.
    pub fn ganho(&self, certa: usize) -> Option<f64> {
        if self.votacoes.len() < 2 || self.total(0) == 0 || self.total(1) == 0 {
            return None;
        }
        Some(100.0 * (self.fracao(1, certa) - self.fracao(0, certa)))
    }

    /// The guess in the middle (the mean of the two in the middle for an even count).
    pub fn mediana(&self) -> Option<f64> {
        let mut v: Vec<f64> = self
            .palpites
            .iter()
            .copied()
            .filter(|x| x.is_finite())
            .collect();
        if v.is_empty() {
            return None;
        }
        v.sort_by(f64::total_cmp);
        let n = v.len();
        Some(if n % 2 == 1 {
            v[n / 2]
        } else {
            (v[n / 2 - 1] + v[n / 2]) / 2.0
        })
    }

    /// How many guesses are within `faixa` of the right value, and how many there are.
    pub fn dentro(&self, esperado: f64, faixa: f64) -> (u32, u32) {
        let dentro = self
            .palpites
            .iter()
            .filter(|x| (*x - esperado).abs() <= faixa + 1e-12)
            .count();
        (dentro as u32, self.palpites.len() as u32)
    }
}

/// Reads the guesses typed by the teacher: numbers apart by `;` or by spaces, with a
/// decimal comma or point. What is not a number is left out; at most [`MAX_PALPITES`].
pub fn ler_palpites(texto: &str) -> Vec<f64> {
    texto
        .split(|c: char| c == ';' || c.is_whitespace())
        .filter_map(|t| t.trim().replace(',', ".").parse::<f64>().ok())
        .filter(|x| x.is_finite())
        .take(MAX_PALPITES)
        .collect()
}

/// The votes of one class on one mission, by the id of the prediction.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Aula {
    pub votos: BTreeMap<String, Votos>,
}

impl Aula {
    /// No hands yet in any question of the mission.
    pub fn nova(missao: &Missao) -> Aula {
        Aula {
            votos: perguntas(missao)
                .into_iter()
                .map(|p| (p.id, Votos::nova(p.opcoes.len())))
                .collect(),
        }
    }

    /// Whether the class voted or guessed in some question.
    pub fn tem_votos(&self) -> bool {
        self.votos
            .values()
            .any(|v| v.ultima().is_some() || !v.palpites.is_empty())
    }

    /// The predictions of the class, as the answers of an attempt: the option with the
    /// most hands in the last vote, and the guess in the middle of a number. A question
    /// without votes, or with a tie at the top, has no answer.
    pub fn previsao_da_turma(&self, missao: &Missao) -> BTreeMap<String, RespostaPrevisao> {
        let mut out = BTreeMap::new();
        for p in perguntas(missao) {
            let Some(v) = self.votos.get(&p.id) else {
                continue;
            };
            let r = if p.opcoes.is_empty() {
                v.mediana().map(RespostaPrevisao::Valor)
            } else {
                v.mais_votada().map(RespostaPrevisao::Escolha)
            };
            if let Some(r) = r {
                out.insert(p.id, r);
            }
        }
        out
    }

    /// The votes as lines of a table, one per option (and one per guess of a number).
    /// With the result of a run, each line says whether it is the right answer.
    pub fn ata(
        &self,
        quando: &str,
        pacote: &str,
        missao: &Missao,
        resultado: Option<&Resultado>,
    ) -> Vec<LinhaAta> {
        let mut out = Vec::new();
        for p in perguntas(missao) {
            let Some(v) = self.votos.get(&p.id) else {
                continue;
            };
            let certa = resultado.and_then(|r| r.previsoes.iter().find(|x| x.id == p.id));
            let linha = |resposta: String, certa: Option<bool>, votos: Vec<u32>| LinhaAta {
                quando: quando.to_string(),
                pacote: pacote.to_string(),
                missao: missao.id.clone(),
                pergunta: p.id.clone(),
                resposta,
                certa,
                votos,
            };
            if p.opcoes.is_empty() {
                for x in &v.palpites {
                    out.push(linha(
                        fmt_num(*x, 4),
                        certa.map(|c| (x - c.esperado_numero).abs() <= c.faixa + 1e-12),
                        vec![1],
                    ));
                }
            } else if v.ultima().is_some() {
                for (i, o) in p.opcoes.iter().enumerate() {
                    out.push(linha(
                        o.clone(),
                        certa.map(|c| c.esperado_numero as usize == i),
                        v.votacoes
                            .iter()
                            .map(|x| x.get(i).copied().unwrap_or(0))
                            .collect(),
                    ));
                }
            }
        }
        out
    }
}

/// One line of the table of votes.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaAta {
    /// `AAAA-MM-DD HH:MM`.
    pub quando: String,
    pub pacote: String,
    pub missao: String,
    /// The id of the prediction.
    pub pergunta: String,
    /// The label of the option, or the guess.
    pub resposta: String,
    /// Whether it is the right answer, once a run told it.
    pub certa: Option<bool>,
    /// The hands in each vote.
    pub votos: Vec<u32>,
}

/// The first line of the table of votes.
pub const CABECALHO_ATA: &str = "quando;pacote;missao;pergunta;resposta;certa;votos_1;votos_2";

fn campo(s: &str) -> String {
    if s.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// The lines as CSV with `;` (as the data of the missions), without the first line.
pub fn csv(linhas: &[LinhaAta]) -> String {
    let mut s = String::new();
    for l in linhas {
        let voto = |v: usize| l.votos.get(v).map(|n| n.to_string()).unwrap_or_default();
        let certa = match l.certa {
            Some(true) => "1",
            Some(false) => "0",
            None => "",
        };
        s.push_str(&format!(
            "{};{};{};{};{};{};{};{}\n",
            campo(&l.quando),
            campo(&l.pacote),
            campo(&l.missao),
            campo(&l.pergunta),
            campo(&l.resposta),
            certa,
            voto(0),
            voto(1),
        ));
    }
    s
}
