//! The side of the student of a class led by the teacher (ED7, step 2).
//!
//! While the teacher leads a mission in class mode with the votes of the apps on, the
//! class folder has `aula/sessao.json`. The app of a student who joined the class by that
//! folder reads it every few seconds: a band at the top of the window says a class is on,
//! and this screen shows its questions. Each answer is written at once to the ballot of
//! the student in the folder (`aula/votos/<registro>.json`), and may change while the vote
//! is open. At the confrontation the screen shows the right answer beside the student's.
//!
//! Nothing here is graded, and nothing goes to the progress or to the journal.

use std::collections::BTreeMap;
use std::path::PathBuf;

use egui::{Color32, RichText, TextStyle, Ui};
use utsim_ensino_core::aula::{Cedula, Pergunta, Sessao};
use utsim_ensino_core::nota::{RespostaPrevisao, fmt_num};
use utsim_ensino_store::pasta::PastaTurma;

use crate::missao::VERDE;
use crate::{App, ROXO, Tela, texto};

/// How often the class folder is read again for a class, in seconds.
const INTERVALO: f64 = 3.0;

/// The class the student is following.
#[derive(Default)]
pub struct EstadoVoto {
    /// The class the teacher is leading now.
    pub sessao: Option<Sessao>,
    /// What the student already answered in it.
    pub cedula: Option<Cedula>,
    /// The numbers as typed, by the id of the question.
    pub digitado: BTreeMap<String, String>,
    /// Why an answer was not sent.
    pub aviso: Option<String>,
    /// When the folder was read last, in seconds of the screen.
    lida: Option<f64>,
}

impl App {
    /// The class folder, when the student can follow a class now: a student who joined a
    /// class with a folder, out of an exam and not leading a class.
    fn pasta_da_aula(&self) -> Option<PathBuf> {
        if matches!(self.tela, Tela::Aula | Tela::Identidade) {
            return None;
        }
        if self
            .pacote
            .as_ref()
            .is_some_and(|p| p.pacote.prova.is_some())
        {
            return None;
        }
        self.config.identidade.as_ref()?;
        self.config.turma.as_ref()?.pasta.clone()
    }

    /// Reads the class the teacher is leading from the class folder. A file half synced
    /// changes nothing: the next reading settles it.
    pub fn ler_aula(&mut self) {
        let Some(dir) = self.pasta_da_aula() else {
            self.voto = EstadoVoto::default();
            return;
        };
        let pasta = PastaTurma { dir };
        let Ok(lida) = pasta.aula() else {
            return;
        };
        let agora = (self.relogio)();
        let sessao = lida.filter(|s| s.vale(agora));
        let id = |s: &Option<Sessao>| s.as_ref().map(|s| s.id.clone());
        if id(&sessao) != id(&self.voto.sessao) {
            // Another class: the ballot the student may already have in it (the app was
            // closed and opened in the middle of the class).
            let aluno = self.aluno();
            self.voto.cedula = sessao.as_ref().and_then(|s| pasta.cedula(&s.id, &aluno));
            self.voto.digitado.clear();
            self.voto.aviso = None;
        }
        self.voto.sessao = sessao;
    }

    /// Sends the answer of the student to question `pergunta`, in the vote that is open.
    /// `false` when no vote is open, the answer does not fit the question, or the folder
    /// could not be written.
    pub fn votar(&mut self, pergunta: &str, resposta: RespostaPrevisao) -> bool {
        let (Some(dir), Some(s)) = (self.pasta_da_aula(), self.voto.sessao.as_ref()) else {
            return false;
        };
        let Some(p) = s
            .perguntas
            .iter()
            .find(|p| s.aberta && p.pergunta.id == pergunta)
        else {
            return false;
        };
        let cabe = match resposta {
            RespostaPrevisao::Escolha(i) => i < p.pergunta.opcoes.len(),
            RespostaPrevisao::Valor(x) => p.pergunta.opcoes.is_empty() && x.is_finite(),
        };
        if !cabe {
            return false;
        }
        let mut c = self
            .voto
            .cedula
            .clone()
            .filter(|c| c.sessao == s.id)
            .unwrap_or_else(|| Cedula::nova(&s.id, &self.aluno()));
        if !c.votar(pergunta, p.votacao, resposta) {
            return false;
        }
        match (PastaTurma { dir }).votar(&c) {
            Ok(_) => {
                self.voto.cedula = Some(c);
                self.voto.aviso = None;
                true
            }
            Err(e) => {
                self.voto.aviso = Some(texto::f(texto::voto_erro(), &[&e]));
                false
            }
        }
    }

    /// Every frame: reads the class folder again when it is time.
    pub(crate) fn acompanhar_aula(&mut self, ui: &Ui) {
        if self.pasta_da_aula().is_none() {
            if self.voto.sessao.is_some() {
                self.voto = EstadoVoto::default();
            }
            return;
        }
        let agora = ui.input(|i| i.time);
        if self.voto.lida.is_none_or(|t| agora - t >= INTERVALO) {
            self.ler_aula();
            self.voto.lida = Some(agora);
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(INTERVALO));
    }

    /// The band at the top of the window while a class is on: what it is, and the way to
    /// the questions.
    pub(crate) fn faixa_da_aula(&mut self, ui: &mut Ui) {
        if self.tela == Tela::Voto {
            return;
        }
        let Some(s) = &self.voto.sessao else {
            return;
        };
        let rotulo = if s.aberta {
            texto::voto_votar()
        } else {
            texto::voto_ver()
        };
        let titulo = texto::f_literal(texto::voto_faixa(), &[&s.titulo]);
        let mut abrir = false;
        egui::Panel::top("aula_ao_vivo").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(titulo).color(ROXO).strong());
                abrir = ui
                    .add(
                        egui::Button::new(RichText::new(rotulo).strong().color(Color32::WHITE))
                            .fill(ROXO),
                    )
                    .clicked();
            });
        });
        if abrir {
            self.tela = Tela::Voto;
        }
    }
}

/// An answer as the student reads it: the label of the option, or the number.
fn rotulo(p: &Pergunta, r: RespostaPrevisao) -> String {
    match r {
        RespostaPrevisao::Escolha(i) => p.opcoes.get(i).cloned().unwrap_or_default(),
        RespostaPrevisao::Valor(x) => numero(p, x),
    }
}

fn numero(p: &Pergunta, x: f64) -> String {
    format!("{} {}", fmt_num(x, 2), p.unidade)
        .trim()
        .to_string()
}

/// The questions of the class the teacher is leading, to answer.
pub fn tela_voto(app: &mut App, ui: &mut Ui) {
    ui.heading(texto::voto_titulo());
    let Some(s) = app.voto.sessao.clone() else {
        ui.label(texto::voto_sem_aula());
        if ui.button(texto::voto_voltar()).clicked() {
            app.tela = Tela::Mapa;
        }
        return;
    };
    let corpo = TextStyle::Body.resolve(ui.style()).size;
    ui.label(RichText::new(&s.titulo).strong().size(corpo * 1.2));
    ui.label(
        RichText::new(if s.aberta {
            texto::voto_aberta()
        } else if s.gabarito.is_empty() {
            texto::voto_fechada()
        } else {
            texto::voto_confronto()
        })
        .weak(),
    );
    let cedula = app.voto.cedula.clone().filter(|c| c.sessao == s.id);
    let mut enviar = None;
    let mut invalido = false;
    for p in &s.perguntas {
        let q = &p.pergunta;
        ui.add_space(10.0);
        ui.label(RichText::new(&q.texto).strong().size(corpo * 1.15));
        let voto = |k: usize| cedula.as_ref().and_then(|c| c.voto(&q.id, k));
        if p.votacao > 0 {
            if s.aberta {
                ui.label(RichText::new(texto::voto_segunda()).color(ROXO));
            }
            if let Some(r) = voto(0) {
                ui.label(
                    RichText::new(texto::f_literal(texto::voto_primeiro(), &[&rotulo(q, r)]))
                        .weak(),
                );
            }
        }
        // The answer in the open vote; once the votes close, the last one given.
        let meu = voto(p.votacao);
        let ultimo = (0..=p.votacao).rev().find_map(voto);
        let certa = s.gabarito.get(&q.id);
        if q.opcoes.is_empty() {
            ui.horizontal(|ui| {
                let t = app.voto.digitado.entry(q.id.clone()).or_default();
                ui.add_enabled(
                    s.aberta,
                    egui::TextEdit::singleline(t).desired_width(corpo * 8.0),
                );
                if !q.unidade.is_empty() {
                    ui.label(&q.unidade);
                }
                if ui
                    .add_enabled(s.aberta, egui::Button::new(texto::voto_enviar()))
                    .clicked()
                {
                    match t.trim().replace(',', ".").parse::<f64>() {
                        Ok(x) if x.is_finite() => {
                            enviar = Some((q.id.clone(), RespostaPrevisao::Valor(x)));
                        }
                        _ => invalido = true,
                    }
                }
            });
        } else {
            // One large button per option: the one picked is filled.
            let largura = (ui.available_width() * 0.6).clamp(corpo * 14.0, corpo * 30.0);
            let escolha = if s.aberta { meu } else { ultimo };
            for (i, o) in q.opcoes.iter().enumerate() {
                let marcado = escolha == Some(RespostaPrevisao::Escolha(i));
                ui.horizontal(|ui| {
                    let nome = RichText::new(o).size(corpo * 1.15);
                    let botao = if marcado {
                        egui::Button::new(nome.strong().color(Color32::WHITE)).fill(ROXO)
                    } else {
                        egui::Button::new(nome)
                    }
                    .min_size(egui::vec2(largura, corpo * 2.4));
                    if ui.add_enabled(s.aberta || marcado, botao).clicked() && s.aberta && !marcado
                    {
                        enviar = Some((q.id.clone(), RespostaPrevisao::Escolha(i)));
                    }
                    if certa.is_some_and(|g| g.opcao == Some(i)) {
                        ui.colored_label(
                            VERDE,
                            RichText::new(texto::aula_resposta_certa()).strong(),
                        );
                    }
                });
            }
        }
        if let Some(r) = if s.aberta { meu } else { ultimo } {
            ui.label(texto::f_literal(texto::voto_enviado(), &[&rotulo(q, r)]));
        }
        if let Some(g) = certa {
            if g.opcao.is_none() {
                ui.label(texto::f_literal(
                    texto::voto_certa(),
                    &[&numero(q, g.numero)],
                ));
            }
            if let Some(r) = ultimo {
                if g.acertou(r) {
                    ui.colored_label(VERDE, texto::voto_acertou());
                } else {
                    ui.label(texto::voto_nao_bateu());
                }
            }
        }
    }
    if invalido {
        app.voto.aviso = Some(texto::voto_numero_invalido().to_string());
    }
    if let Some((pergunta, r)) = enviar {
        app.votar(&pergunta, r);
    }
    if let Some(a) = &app.voto.aviso {
        ui.colored_label(crate::AVISO, a);
    }
    ui.add_space(10.0);
    ui.label(RichText::new(texto::voto_nao_conta()).weak());
    if ui.button(texto::voto_voltar()).clicked() {
        app.tela = Tela::Mapa;
    }
}
