//! Stops with a question (ED9) on the scene of a mission: while a replication plays, the
//! animation stops by itself at the notable instants of its trace
//! (`utsim_ensino_core::paradas`) and a card under the scene asks what is happening there,
//! with three answers. The machine the question is about is lit on the scene. The answer
//! says right or wrong and what is happening; "Continue" plays on.
//!
//! The stops happen only while the animation plays: a jump on the time line, "From the
//! start" or a click that takes the playback to an object goes over them. A stop answered
//! (or skipped) does not stop again in the same replication.
//!
//! Nothing is graded or kept. Not in an exam, in class mode or over the observation of a
//! stopwatch, and the package may turn them off (`interacao.paradas`).

use egui::{Color32, RichText, Ui};
use utsim_ensino_core::dicas::nome_visivel;
use utsim_ensino_core::paradas::{Causa, Parada, Tipo, paradas};
use utsim_model::replay::Replay;

use crate::missao::{EstadoMissao, VERDE, VERMELHO};
use crate::vista2d::Animacao;
use crate::{ROXO, texto};

/// A frame of play moves the playback by at most this much of the screen time (0,1 s) ×
/// the speed: the window where a stop is looked for.
const PASSO_MAXIMO: f64 = 0.11;

/// What tells one replication from another.
type Chave = (u32, u64, usize, usize);

fn chave(r: &Replay) -> Chave {
    (
        r.replication,
        r.stop_time.to_bits(),
        r.records.len(),
        r.blocks.len(),
    )
}

/// The stops of the replication on the scene and what the student did with them.
#[derive(Default)]
pub struct EstadoParadas {
    chave: Option<Chave>,
    pub lista: Vec<Parada>,
    /// The answer given to each stop (`None`: not answered).
    pub respostas: Vec<Option<usize>>,
    /// The stops already shown (answered or skipped): they do not stop again.
    pub vistas: Vec<bool>,
    /// The stop on the screen.
    pub atual: Option<usize>,
    /// The student asked for no more stops in this replication.
    pub desligadas: bool,
    /// The instant of the playback in the last frame.
    ultimo: Option<f64>,
}

impl EstadoParadas {
    /// Keeps the stops of the replication of `a` (worked out again when it changes).
    pub fn acompanhar(&mut self, a: &Animacao) {
        let k = chave(&a.replay);
        if self.chave != Some(k) {
            self.lista = paradas(&a.replay);
            self.respostas = vec![None; self.lista.len()];
            self.vistas = vec![false; self.lista.len()];
            self.atual = None;
            self.desligadas = false;
            self.ultimo = None;
            self.chave = Some(k);
        }
    }

    /// Stops the playback of `a` at the next stop it went over while playing. Answers
    /// whether it stopped. Only the last step of play counts: a jump (the time line,
    /// "From the start", a click that takes the playback to an object) and a step of play
    /// may come in the same frame, and the stops of the jump are not stopped at.
    pub fn verificar(&mut self, a: &mut Animacao) -> bool {
        let antes = self.ultimo.replace(a.t);
        let Some(antes) = antes else {
            return false;
        };
        if self.desligadas || self.atual.is_some() || a.pausado {
            return false;
        }
        // The window of the last step (a jump back and a step of play may also come in
        // one frame).
        let mut de = a.t - PASSO_MAXIMO * a.velocidade;
        if antes < a.t {
            de = de.max(antes);
        }
        let proxima = (0..self.lista.len())
            .find(|i| !self.vistas[*i] && self.lista[*i].t > de && self.lista[*i].t <= a.t);
        let Some(i) = proxima else {
            return false;
        };
        a.ir_para(self.lista[i].t);
        a.pausado = true;
        self.ultimo = Some(a.t);
        self.atual = Some(i);
        self.vistas[i] = true;
        true
    }

    /// The answer `opcao` to the stop on the screen.
    pub fn responder(&mut self, opcao: usize) {
        if let Some(i) = self.atual
            && self.respostas[i].is_none()
        {
            self.respostas[i] = Some(opcao);
        }
    }

    /// Plays on from the stop on the screen.
    pub fn continuar(&mut self, a: &mut Animacao) {
        self.atual = None;
        a.pausado = false;
    }

    /// The machine to light on the scene while a stop is on the screen.
    pub fn foco(&self) -> Option<String> {
        let p = &self.lista[self.atual?];
        Some(
            p.maquina
                .split("__")
                .next()
                .unwrap_or(&p.maquina)
                .to_string(),
        )
    }
}

/// Whether the animation of the open mission stops with questions.
pub fn ativas(m: &EstadoMissao) -> bool {
    m.pacote.pacote.paradas() && !m.aula && !crate::cronometro::observando(m)
}

/// An answer in words.
pub fn causa(c: &Causa) -> String {
    let n = |x: &str| nome_visivel(x);
    match c {
        Causa::NaoDaConta { maquina } => {
            texto::f_literal(texto::par_nao_da_conta(), &[&n(maquina)])
        }
        Causa::Quebrada { maquina } => texto::f_literal(texto::par_quebrada(), &[&n(maquina)]),
        Causa::Bloqueada { maquina, depois } => {
            texto::f_literal(texto::par_bloqueada(), &[&n(maquina), &n(depois)])
        }
        Causa::SemPeca { maquina } => texto::f_literal(texto::par_sem_peca(), &[&n(maquina)]),
        Causa::Setup { maquina } => texto::f_literal(texto::par_setup(), &[&n(maquina)]),
        Causa::SemOperador { maquina } => {
            texto::f_literal(texto::par_sem_operador(), &[&n(maquina)])
        }
    }
}

/// The question of a stop in words.
pub fn pergunta(p: &Parada) -> String {
    let n = |x: &str| nome_visivel(x);
    match p.tipo {
        Tipo::Fila => texto::f_literal(texto::par_q_fila(), &[&n(&p.maquina)]),
        Tipo::Bloqueio => texto::f_literal(texto::par_q_bloqueio(), &[&n(&p.maquina)]),
        Tipo::Quebra => texto::f_literal(texto::par_q_quebra(), &[&n(&p.maquina)]),
    }
}

/// Every frame under the scene: follows the replication, stops the playback at a stop and
/// draws its card. Answers the machine to light on the scene.
pub fn quadro(ui: &mut Ui, estado: &mut Option<EstadoParadas>, a: &mut Animacao) -> Option<String> {
    let e = estado.get_or_insert_with(EstadoParadas::default);
    e.acompanhar(a);
    e.verificar(a);
    let i = e.atual?;
    // The student played on without answering: the card goes, and the stop counts as seen.
    if !a.pausado {
        e.atual = None;
        return None;
    }
    let p = e.lista[i].clone();
    let resposta = e.respostas[i];
    let corpo = egui::TextStyle::Body.resolve(ui.style()).size;
    egui::Frame::group(ui.style())
        .stroke(egui::Stroke::new(1.5, ROXO))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(texto::par_titulo()).color(ROXO).strong());
            ui.label(RichText::new(pergunta(&p)).strong().size(corpo * 1.1));
            for (k, o) in p.opcoes.iter().enumerate() {
                let txt = causa(o);
                match resposta {
                    None => {
                        if ui.add(egui::Button::new(txt).wrap()).clicked() {
                            e.responder(k);
                        }
                    }
                    Some(r) => {
                        let marca = if k == p.certa {
                            RichText::new(format!("✔ {txt}")).color(VERDE).strong()
                        } else if k == r {
                            RichText::new(format!("✘ {txt}")).color(VERMELHO)
                        } else {
                            RichText::new(format!("   {txt}")).weak()
                        };
                        ui.label(marca);
                    }
                }
            }
            if let Some(r) = resposta {
                if r == p.certa {
                    ui.colored_label(VERDE, texto::par_certo());
                } else {
                    ui.colored_label(Color32::from_rgb(236, 196, 76), texto::par_errado());
                }
                ui.label(RichText::new(texto::par_olhe()).weak());
            }
            ui.horizontal_wrapped(|ui| {
                let rotulo = if resposta.is_some() {
                    texto::par_continuar()
                } else {
                    texto::par_pular()
                };
                if ui.button(rotulo).clicked() {
                    e.continuar(a);
                }
                if ui.button(texto::par_desligar()).clicked() {
                    e.desligadas = true;
                    e.continuar(a);
                }
            });
        });
    e.foco()
}
