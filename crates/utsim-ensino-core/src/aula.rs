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
//!
//! The students may also vote from their own apps, with no server: the app of the teacher
//! writes what is being asked ([`Sessao`]) to the class folder, each app of a student
//! writes its answers ([`Cedula`]) there, and the app of the teacher counts them
//! ([`Aula::receber`]). The files themselves are handled by `utsim-ensino-store`.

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
    // Nor one that grades the sample each student times with the stopwatch.
    mc.missao.modelagem.is_none() && mc.missao.cronometro_avaliado().is_none()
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pergunta {
    pub id: String,
    pub texto: String,
    /// The options to vote on; empty when the answer is a number.
    #[serde(default)]
    pub opcoes: Vec<String>,
    /// The unit of a number.
    #[serde(default)]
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
                | Previsao::Amostra { unidade, .. }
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

    /// Counts the votes the students sent from their apps, in place of the hands typed
    /// by the teacher: for a choice, the vote that is open (the last one; a vote already
    /// closed stays as it was counted); for a number, the guesses. Only the ballots of
    /// class `sessao` count, one per student. Answers whether some count changed.
    pub fn receber(&mut self, missao: &Missao, sessao: &str, cedulas: &[Cedula]) -> bool {
        let mut por_aluno: BTreeMap<&str, &Cedula> = BTreeMap::new();
        for c in cedulas.iter().filter(|c| c.sessao == sessao) {
            por_aluno.insert(c.aluno.as_str(), c);
        }
        let mut mudou = false;
        for p in perguntas(missao) {
            let v = self
                .votos
                .entry(p.id.clone())
                .or_insert_with(|| Votos::nova(p.opcoes.len()));
            if p.opcoes.is_empty() {
                let palpites: Vec<f64> = por_aluno
                    .values()
                    .filter_map(|c| match c.voto(&p.id, 0) {
                        Some(RespostaPrevisao::Valor(x)) if x.is_finite() => Some(x),
                        _ => None,
                    })
                    .collect();
                if palpites != v.palpites {
                    v.palpites = palpites;
                    mudou = true;
                }
            } else if let Some(k) = v.votacoes.len().checked_sub(1) {
                let mut conta = vec![0u32; p.opcoes.len()];
                for c in por_aluno.values() {
                    if let Some(RespostaPrevisao::Escolha(i)) = c.voto(&p.id, k)
                        && let Some(x) = conta.get_mut(i)
                    {
                        *x += 1;
                    }
                }
                if conta != v.votacoes[k] {
                    v.votacoes[k] = conta;
                    mudou = true;
                }
            }
        }
        mudou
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

/// The format of the files of a class with the votes of the apps.
pub const FORMATO_AO_VIVO: u32 = 1;
/// A class left open (the app of the teacher was closed without leaving the class) is
/// taken as over after this long.
pub const VALIDADE_MS: i64 = 4 * 60 * 60 * 1000;

/// One question as the apps of the students show it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerguntaAberta {
    #[serde(flatten)]
    pub pergunta: Pergunta,
    /// The vote that is open: 0 the first, 1 the one after the talk in pairs.
    #[serde(default)]
    pub votacao: usize,
}

/// The right answer of one question, told to the apps at the confrontation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gabarito {
    /// The right option of a choice.
    #[serde(default)]
    pub opcao: Option<usize>,
    /// The right number, and how far from it an answer still counts.
    #[serde(default)]
    pub numero: f64,
    #[serde(default)]
    pub faixa: f64,
}

impl Gabarito {
    /// Whether `r` is the right answer.
    pub fn acertou(&self, r: RespostaPrevisao) -> bool {
        match (r, self.opcao) {
            (RespostaPrevisao::Escolha(i), Some(certa)) => i == certa,
            (RespostaPrevisao::Valor(x), None) => (x - self.numero).abs() <= self.faixa + 1e-12,
            _ => false,
        }
    }
}

/// The class the teacher is leading, as the apps of the students read it from the class
/// folder: the mission, its questions, whether the votes are open and, at the
/// confrontation, the right answers. It carries the text of the questions, so the app of
/// the student does not need the package open.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sessao {
    pub formato: u32,
    /// What tells this class from the one before in the same folder.
    pub id: String,
    /// When the teacher opened it (ms).
    pub inicio: i64,
    pub pacote: String,
    pub missao: String,
    /// The number and the title of the mission, as on the projector.
    pub titulo: String,
    pub perguntas: Vec<PerguntaAberta>,
    /// The votes are open (the prediction step is on the projector).
    pub aberta: bool,
    /// The right answers, by the id of the question; empty before the confrontation.
    #[serde(default)]
    pub gabarito: BTreeMap<String, Gabarito>,
}

impl Sessao {
    /// The class as it stands: the questions of `missao` with the vote of each one that
    /// is open in `aula`. `resultado` is given only at the confrontation, and brings the
    /// right answers.
    #[allow(clippy::too_many_arguments)]
    pub fn montar(
        id: &str,
        inicio: i64,
        pacote: &str,
        titulo: &str,
        missao: &Missao,
        aula: &Aula,
        aberta: bool,
        resultado: Option<&Resultado>,
    ) -> Sessao {
        let perguntas = perguntas(missao);
        let gabarito = resultado
            .map(|r| {
                perguntas
                    .iter()
                    .filter_map(|p| {
                        let c = r.previsoes.iter().find(|x| x.id == p.id)?;
                        Some((
                            p.id.clone(),
                            Gabarito {
                                opcao: (!p.opcoes.is_empty()).then_some(c.esperado_numero as usize),
                                numero: c.esperado_numero,
                                faixa: c.faixa,
                            },
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Sessao {
            formato: FORMATO_AO_VIVO,
            id: id.to_string(),
            inicio,
            pacote: pacote.to_string(),
            missao: missao.id.clone(),
            titulo: titulo.to_string(),
            perguntas: perguntas
                .into_iter()
                .map(|p| {
                    let votacao = aula
                        .votos
                        .get(&p.id)
                        .map_or(0, |v| v.votacoes.len().saturating_sub(1));
                    PerguntaAberta {
                        pergunta: p,
                        votacao,
                    }
                })
                .collect(),
            aberta,
            gabarito,
        }
    }

    /// Whether this app can follow the class at `agora` (ms): a format it reads, and a
    /// class not left open for too long.
    pub fn vale(&self, agora: i64) -> bool {
        self.formato <= FORMATO_AO_VIVO && agora - self.inicio < VALIDADE_MS
    }
}

/// The answers of one student in one class: the file the app of the student writes to the
/// class folder. It is not signed and not graded.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cedula {
    pub formato: u32,
    /// The [`Sessao::id`] the answers are for.
    pub sessao: String,
    /// The record of the student.
    pub aluno: String,
    /// By the id of the question, the answer in each vote (`None` where the student did
    /// not vote).
    #[serde(default)]
    pub votos: BTreeMap<String, Vec<Option<RespostaPrevisao>>>,
}

impl Cedula {
    pub fn nova(sessao: &str, aluno: &str) -> Cedula {
        Cedula {
            formato: FORMATO_AO_VIVO,
            sessao: sessao.to_string(),
            aluno: aluno.to_string(),
            votos: BTreeMap::new(),
        }
    }

    /// Sets the answer of `pergunta` in vote `votacao` (the student may change it while
    /// the vote is open). `false` for a vote that does not exist.
    pub fn votar(&mut self, pergunta: &str, votacao: usize, resposta: RespostaPrevisao) -> bool {
        if votacao >= MAX_VOTACOES {
            return false;
        }
        let v = self.votos.entry(pergunta.to_string()).or_default();
        if v.len() <= votacao {
            v.resize(votacao + 1, None);
        }
        v[votacao] = Some(resposta);
        true
    }

    /// The answer of `pergunta` in vote `votacao`.
    pub fn voto(&self, pergunta: &str, votacao: usize) -> Option<RespostaPrevisao> {
        self.votos.get(pergunta)?.get(votacao).copied().flatten()
    }

    /// Whether the student answered something.
    pub fn tem_votos(&self) -> bool {
        self.votos.values().flatten().any(Option::is_some)
    }
}

/// How many students sent some answer in class `sessao`.
pub fn votantes(sessao: &str, cedulas: &[Cedula]) -> usize {
    let alunos: std::collections::BTreeSet<&str> = cedulas
        .iter()
        .filter(|c| c.sessao == sessao && c.tem_votos())
        .map(|c| c.aluno.as_str())
        .collect();
    alunos.len()
}
