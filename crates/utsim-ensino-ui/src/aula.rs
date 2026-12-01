//! The class mode (ED7): a mission led by the teacher on the projector.
//!
//! The whole window, with large letters and no side bar: the scene of the mission at the
//! top and, under it, one step at a time, which the teacher moves forward (also with Page
//! Down, the key of a slide clicker): the situation, the prediction of the class, the
//! decision, the run and the confrontation. In the prediction the teacher types the raised
//! hands of each option; after the students talk in pairs the class may vote once more.
//! After the run, the votes are drawn against the right answer.
//!
//! The mission itself is the same state of the mission screen (`crate::missao`), marked as
//! led in class: its runs are kept nowhere. The steps and the votes are
//! `utsim_ensino_core::aula`.
//!
//! The students may vote from their own apps instead ([`AoVivo`]): this screen writes what
//! is being asked to the class folder and reads the folder again every few seconds, so the
//! counts fill by themselves. The side of the student is `crate::voto`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use egui::{
    Align2, Color32, CornerRadius, FontId, Key, Rect, RichText, Sense, Stroke, TextStyle, Ui, pos2,
    vec2,
};
use utsim_ensino_core::aula::{
    Aula, Passo, Pergunta, Sessao, Votos, ler_palpites, passos, perguntas, votantes,
};
use utsim_ensino_core::missao::Missao;
use utsim_ensino_core::nota::fmt_num;
use utsim_ensino_store::pasta::{PastaTurma, slug};

use crate::grafico::cor_da_serie;
use crate::missao::{AMARELO, VERDE, VERMELHO};
use crate::{App, ROXO, numero_missao, texto};

/// How much larger the letters are in class mode.
pub const ESCALA: f32 = 1.35;
/// The hands of one option at most.
const MAX_MAOS: u32 = 999;
/// The time zone of the date of the kept votes (Brasília), as in the exams.
const FUSO_MIN: i32 = -180;
/// How often the class folder is read again for the votes of the apps, in seconds.
const INTERVALO: f64 = 2.0;

/// The votes of the class coming from the apps of the students, by the class folder. While
/// it lives, `aula/sessao.json` of the folder tells the apps what is being asked; when it
/// goes (the teacher turns it off, leaves the class or closes the app), the file goes too.
pub struct AoVivo {
    /// The class folder.
    pub pasta: PathBuf,
    /// What tells this class from the one before in the same folder.
    pub id: String,
    /// When it was opened (ms).
    pub inicio: i64,
    /// What the apps of the students read now (written again only when it changes).
    pub publicada: Option<Sessao>,
    /// The students in the list of the class (0 without a list).
    pub esperados: usize,
    /// The students who sent some vote in this class.
    pub votaram: usize,
    /// Why the folder could not be written.
    pub erro: Option<String>,
    /// When the folder was read last, in seconds of the screen.
    lida: Option<f64>,
}

impl AoVivo {
    /// Opens the votes of mission `missao` in class folder `pasta`.
    pub fn abrir(pasta: &Path, agora: i64, missao: &Missao) -> Result<AoVivo, String> {
        let p = PastaTurma::abrir(pasta).map_err(|e| e.to_string())?;
        Ok(AoVivo {
            pasta: pasta.to_path_buf(),
            id: format!("{agora}-{}", slug(&missao.id)),
            inicio: agora,
            publicada: None,
            esperados: p.alunos().map_or(0, |a| a.len()),
            votaram: 0,
            erro: None,
            lida: None,
        })
    }

    /// Reads the folder again in the next frame, without waiting.
    pub fn reler(&mut self) {
        self.lida = None;
    }
}

impl Drop for AoVivo {
    fn drop(&mut self) {
        let _ = PastaTurma {
            dir: self.pasta.clone(),
        }
        .fechar_aula(&self.id);
    }
}

/// The class being led: where it is and what it voted.
pub struct EstadoAula {
    /// The steps of this mission, in order.
    pub passos: Vec<Passo>,
    /// The step on the screen.
    pub atual: usize,
    pub aula: Aula,
    /// The guesses of each number, as typed.
    pub palpites: BTreeMap<String, String>,
    /// What happened when the votes were kept.
    pub aviso: Option<String>,
    /// The votes on the screen are already kept in the file.
    pub guardada: bool,
    /// The votes come from the apps of the students, by the class folder.
    pub ao_vivo: Option<AoVivo>,
    /// Why the votes of the apps could not be opened.
    pub erro_ao_vivo: Option<String>,
}

impl EstadoAula {
    pub fn new(missao: &Missao) -> EstadoAula {
        EstadoAula {
            passos: passos(missao),
            atual: 0,
            aula: Aula::nova(missao),
            palpites: BTreeMap::new(),
            aviso: None,
            guardada: false,
            ao_vivo: None,
            erro_ao_vivo: None,
        }
    }

    /// Starts to take the votes from the apps of the students, by class folder `pasta`
    /// (in place of the hands typed by the teacher).
    pub fn ligar_app(&mut self, pasta: &Path, agora: i64, missao: &Missao) -> bool {
        match AoVivo::abrir(pasta, agora, missao) {
            Ok(v) => {
                self.ao_vivo = Some(v);
                self.erro_ao_vivo = None;
                true
            }
            Err(e) => {
                self.ao_vivo = None;
                self.erro_ao_vivo = Some(texto::f(texto::aula_app_erro(), &[&e]));
                false
            }
        }
    }

    /// Back to the hands typed by the teacher. The votes already counted stay.
    pub fn desligar_app(&mut self) {
        self.ao_vivo = None;
        self.erro_ao_vivo = None;
    }

    /// Tells the apps of the students where the class is (when it changed) and, in the
    /// prediction step, counts their votes (every few seconds; `agora` in seconds of the
    /// screen). Answers whether some count changed.
    pub fn sincronizar(
        &mut self,
        agora: f64,
        pacote: &str,
        titulo: &str,
        missao: &Missao,
        resultado: Option<&utsim_ensino_core::nota::Resultado>,
    ) -> bool {
        let passo = self.passo();
        let Some(v) = self.ao_vivo.as_mut() else {
            return false;
        };
        let hora = v.lida.is_none_or(|t| agora - t >= INTERVALO);
        let pasta = PastaTurma {
            dir: v.pasta.clone(),
        };
        let s = Sessao::montar(
            &v.id,
            v.inicio,
            pacote,
            titulo,
            missao,
            &self.aula,
            passo == Passo::Previsao,
            resultado.filter(|_| passo == Passo::Confronto),
        );
        // A change goes out at once; after a failure, again at each reading.
        if v.publicada.as_ref() != Some(&s) && (v.erro.is_none() || hora) {
            match pasta.abrir_aula(&s) {
                Ok(_) => {
                    v.publicada = Some(s);
                    v.erro = None;
                }
                Err(e) => v.erro = Some(texto::f(texto::aula_app_erro(), &[&e])),
            }
        }
        let mut mudou = false;
        if hora {
            // The votes are counted only while they are open: a vote that arrives after
            // the class moved on does not change a prediction already confronted.
            if passo == Passo::Previsao {
                let cedulas = pasta.cedulas(&v.id);
                v.votaram = votantes(&v.id, &cedulas);
                mudou = self.aula.receber(missao, &v.id, &cedulas);
            }
            v.lida = Some(agora);
        }
        if mudou {
            self.guardada = false;
            self.aviso = None;
        }
        mudou
    }

    pub fn passo(&self) -> Passo {
        self.passos[self.atual.min(self.passos.len() - 1)]
    }

    /// One step forward; `false` at the last one.
    pub fn avancar(&mut self) -> bool {
        if self.atual + 1 < self.passos.len() {
            self.atual += 1;
            true
        } else {
            false
        }
    }

    /// One step back; `false` at the first one.
    pub fn voltar(&mut self) -> bool {
        if self.atual > 0 {
            self.atual -= 1;
            true
        } else {
            false
        }
    }

    /// To step `p`, when the mission has it.
    pub fn ir(&mut self, p: Passo) -> bool {
        match self.passos.iter().position(|x| *x == p) {
            Some(i) => {
                self.atual = i;
                true
            }
            None => false,
        }
    }
}

fn nome_do_passo(p: Passo) -> &'static str {
    match p {
        Passo::Situacao => texto::aula_passo_situacao(),
        Passo::Previsao => texto::aula_passo_previsao(),
        Passo::Decisao => texto::aula_passo_decisao(),
        Passo::Rodada => texto::aula_passo_rodada(),
        Passo::Confronto => texto::aula_passo_confronto(),
    }
}

/// The share of the height of the window the scene takes in each step.
fn altura_da_cena(p: Passo) -> f32 {
    match p {
        Passo::Situacao => 0.50,
        Passo::Previsao => 0.36,
        Passo::Decisao => 0.48,
        Passo::Rodada => 0.56,
        Passo::Confronto => 0.36,
    }
}

fn corpo(ui: &Ui) -> f32 {
    TextStyle::Body.resolve(ui.style()).size
}

/// The title of a question or of a part of a step.
fn titulo(ui: &mut Ui, t: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(t).size(corpo(ui) * 1.25).strong());
}

/// The class screen.
pub fn tela_aula(app: &mut App, ui: &mut Ui) {
    let (Some(estado), Some(m)) = (app.aula.as_mut(), app.missao.as_mut()) else {
        app.sair_da_aula();
        return;
    };
    let pacote = m.pacote.clone();
    let mc = &pacote.missoes[m.indice];
    let missao = &mc.missao;
    let aluno = app
        .config
        .identidade
        .as_ref()
        .map(|a| a.registro.clone())
        .unwrap_or_default();
    let executor = app.executor.clone();
    let ctx = ui.ctx().clone();
    let relogio = app.relogio;
    // The class folders of the teacher, for the votes of the apps of the students.
    let pastas: Vec<PathBuf> = if estado.passos.contains(&Passo::Previsao) {
        app.config.turmas_professor.clone()
    } else {
        Vec::new()
    };
    let (mut ligar, mut desligar) = (None, false);

    // The header: the way out, the mission, and the step with its two buttons.
    let mut sair = false;
    let (mut frente, mut tras) =
        ui.input(|i| (i.key_pressed(Key::PageDown), i.key_pressed(Key::PageUp)));
    if !ctx.egui_wants_keyboard_input() {
        frente |= ui.input(|i| i.key_pressed(Key::ArrowRight));
        tras |= ui.input(|i| i.key_pressed(Key::ArrowLeft));
    }
    ui.horizontal(|ui| {
        sair = ui.button(texto::aula_sair()).clicked();
        ui.label(RichText::new(texto::aula_modo()).color(ROXO).strong());
        ui.label(
            RichText::new(format!(
                "{} {}",
                numero_missao(&pacote, m.indice),
                missao.titulo
            ))
            .strong(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let ultimo = estado.atual + 1 >= estado.passos.len();
            if ui
                .add_enabled(
                    !ultimo,
                    egui::Button::new(
                        RichText::new(texto::aula_proximo())
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(ROXO),
                )
                .on_hover_text(texto::aula_teclas())
                .clicked()
            {
                frente = true;
            }
            if ui
                .add_enabled(estado.atual > 0, egui::Button::new(texto::aula_anterior()))
                .clicked()
            {
                tras = true;
            }
            // The votes of the apps of the students, by a class folder of the teacher.
            if estado.ao_vivo.is_some() {
                if ui
                    .selectable_label(true, texto::aula_app_ligado())
                    .on_hover_text(texto::aula_app_ligado_dica())
                    .clicked()
                {
                    desligar = true;
                }
            } else if let [unica] = pastas.as_slice() {
                if ui
                    .selectable_label(false, texto::aula_app())
                    .on_hover_text(texto::aula_app_dica())
                    .clicked()
                {
                    ligar = Some(unica.clone());
                }
            } else if !pastas.is_empty() {
                ui.menu_button(texto::aula_app(), |ui| {
                    for p in &pastas {
                        let nome = p.file_name().map_or_else(
                            || p.display().to_string(),
                            |n| n.to_string_lossy().into(),
                        );
                        if ui
                            .button(nome)
                            .on_hover_text(p.display().to_string())
                            .clicked()
                        {
                            ligar = Some(p.clone());
                            ui.close();
                        }
                    }
                })
                .response
                .on_hover_text(texto::aula_app_dica());
            }
        });
    });
    if desligar {
        estado.desligar_app();
    } else if let Some(p) = ligar {
        estado.ligar_app(&p, relogio(), missao);
    }
    let erro_app = estado
        .erro_ao_vivo
        .clone()
        .or_else(|| estado.ao_vivo.as_ref().and_then(|v| v.erro.clone()));
    if let Some(e) = erro_app {
        ui.colored_label(crate::AVISO, e);
    }
    let mut ir = None;
    ui.horizontal_wrapped(|ui| {
        for (i, p) in estado.passos.iter().enumerate() {
            let rotulo = format!("{} {}", i + 1, nome_do_passo(*p));
            let t = if i == estado.atual {
                RichText::new(rotulo).strong()
            } else {
                RichText::new(rotulo).weak()
            };
            if ui.selectable_label(i == estado.atual, t).clicked() {
                ir = Some(i);
            }
        }
    });
    if let Some(i) = ir {
        estado.atual = i;
    } else if frente {
        estado.avancar();
    } else if tras {
        estado.voltar();
    }
    ui.separator();
    if sair {
        app.sair_da_aula();
        return;
    }

    // The mission follows the step: the votes are open only in the prediction, the levers
    // only in the decision, and the prediction of the class is the one of the attempt.
    let passo = estado.passo();
    m.previsao_travada = passo > Passo::Previsao;
    m.cena_trancada = passo != Passo::Decisao;
    // With the votes of the apps, the folder tells the students where the class is and
    // brings their votes.
    if estado.ao_vivo.is_some() {
        let titulo = format!("{} {}", numero_missao(&pacote, m.indice), missao.titulo);
        estado.sincronizar(
            ui.input(|i| i.time),
            &pacote.pacote.id,
            &titulo,
            missao,
            m.resultado.as_ref(),
        );
        if passo == Passo::Previsao {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(INTERVALO));
        }
    }
    m.tentativa.previsoes = estado.aula.previsao_da_turma(missao);
    // From the run on, the decision of the class is run once (again when it changed).
    if passo >= Passo::Rodada
        && m.trabalho.is_none()
        && m.erro.is_none()
        && m.decisoes_oficial.as_ref() != Some(&missao.completar(&m.tentativa.decisoes))
    {
        m.simular(aluno.clone(), executor.as_ref(), Some(ctx.clone()));
    }

    // A low window (a projector of 720 lines) keeps more room for the votes.
    let baixa = ui.available_height() < 700.0;
    let parte = match passo {
        Passo::Previsao | Passo::Confronto if baixa => 0.32,
        p => altura_da_cena(p),
    };
    let altura = ui.available_height() * parte;
    crate::missao::palco(app, ui, Some(altura));
    let (Some(estado), Some(m)) = (app.aula.as_mut(), app.missao.as_mut()) else {
        return;
    };
    ui.separator();
    let mut outra_decisao = false;
    let mut guardar = false;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| match passo {
            Passo::Situacao => {
                texto::markdown(ui, &mc.texto);
            }
            Passo::Previsao => {
                // What to do, until the first hands are typed (the room is for the votes).
                // With the votes of the apps: how many students the class has (0 without
                // a list), and the counts are not typed.
                let pelo_app = estado.ao_vivo.as_ref().map(|v| v.esperados);
                if !estado.aula.tem_votos() {
                    ui.label(
                        RichText::new(if pelo_app.is_some() {
                            texto::aula_app_votem()
                        } else {
                            texto::aula_prevejam()
                        })
                        .weak(),
                    );
                }
                for p in perguntas(missao) {
                    titulo(ui, &p.texto);
                    let v = estado
                        .aula
                        .votos
                        .entry(p.id.clone())
                        .or_insert_with(|| Votos::nova(p.opcoes.len()));
                    let mudou = if p.opcoes.is_empty() {
                        let mudou = palpites(
                            ui,
                            &p,
                            v,
                            estado.palpites.entry(p.id.clone()).or_default(),
                            pelo_app.is_none(),
                        );
                        if let Some(esperados) = pelo_app {
                            ui.label(recebidos(v.palpites.len(), esperados));
                        }
                        mudou
                    } else {
                        let mut mudou = votacao(ui, &p, v, None, pelo_app.is_none());
                        ui.horizontal_wrapped(|ui| {
                            if v.votacoes.len() < 2 {
                                if ui
                                    .add_enabled(
                                        v.total(0) > 0,
                                        egui::Button::new(texto::aula_votar_de_novo()),
                                    )
                                    .on_hover_text(texto::aula_votar_de_novo_dica())
                                    .clicked()
                                {
                                    mudou |= v.votar_de_novo();
                                }
                            } else if ui.button(texto::aula_apagar_segunda()).clicked() {
                                v.apagar_segunda();
                                mudou = true;
                            }
                            match pelo_app {
                                Some(esperados) => {
                                    let n = v.total(v.votacoes.len().saturating_sub(1));
                                    ui.label(recebidos(n as usize, esperados));
                                }
                                None => {
                                    ui.label(RichText::new(maos(v)).weak());
                                }
                            }
                        });
                        if v.empate() {
                            ui.colored_label(AMARELO, texto::aula_empate());
                        }
                        mudou
                    };
                    if mudou {
                        estado.guardada = false;
                        estado.aviso = None;
                    }
                }
            }
            Passo::Decisao => {
                ui.label(RichText::new(texto::aula_decidam()).weak());
                crate::missao::decisoes(ui, m, missao);
                if pacote.pacote.previa(missao) {
                    crate::missao::secao(ui, texto::previa_titulo());
                    let oficial = m.resultado.clone().filter(|_| {
                        m.decisoes_oficial.as_ref()
                            == Some(&missao.completar(&m.tentativa.decisoes))
                    });
                    crate::previa::secao(ui, m, &aluno, executor.as_ref(), oficial.as_ref());
                }
            }
            Passo::Rodada => {
                if rodando(ui, m) {
                    return;
                }
                if let (Some(g), Some(a)) = (m.grafico.as_mut(), m.animacao.as_mut()) {
                    crate::missao::secao(ui, texto::grafico_titulo());
                    g.mostrar(ui, a);
                }
                if !m.cena_viva
                    && let Some(a) = m.animacao.as_mut()
                {
                    crate::missao::secao(ui, texto::missao_sua_fabrica());
                    a.mostrar(ui);
                }
            }
            Passo::Confronto => {
                if rodando(ui, m) {
                    return;
                }
                let Some(r) = m.resultado.clone() else {
                    return;
                };
                for p in perguntas(missao) {
                    let Some(certa) = r.previsoes.iter().find(|x| x.id == p.id) else {
                        continue;
                    };
                    titulo(ui, &p.texto);
                    let v = estado
                        .aula
                        .votos
                        .entry(p.id.clone())
                        .or_insert_with(|| Votos::nova(p.opcoes.len()));
                    if p.opcoes.is_empty() {
                        crate::trilha::regua_da_turma(
                            ui,
                            &v.palpites,
                            certa.esperado_numero,
                            certa.faixa,
                            &p.unidade,
                        );
                        let (dentro, total) = v.dentro(certa.esperado_numero, certa.faixa);
                        if total > 0 {
                            ui.label(texto::f(texto::aula_palpites_dentro(), &[&dentro, &total]));
                        }
                    } else {
                        let i = certa.esperado_numero as usize;
                        votacao(ui, &p, v, Some(i), false);
                        acertos(ui, v, i);
                    }
                }
                // What the decision of the class gave.
                titulo(ui, texto::aula_resultado());
                if r.resolvida {
                    ui.colored_label(VERDE, texto::aula_meta_atingida());
                } else {
                    ui.colored_label(VERMELHO, texto::aula_meta_nao_atingida());
                }
                if let Some(p) = &r.portao {
                    ui.colored_label(VERMELHO, texto::f(texto::missao_restricao_violada(), &[p]));
                }
                crate::missao::tabela_metricas(ui, &r, true);
                let decisoes = m.tentativa.decisoes.clone();
                let mostra = pacote.pacote.interacao.dicas_na_cena;
                let na_cena = |objeto: &str| {
                    mostra
                        && mc.cena.as_ref().is_some_and(|cc| {
                            cc.ancoras.nos.contains_key(
                                &utsim_ensino_core::cena::Cena::ancora_de_objeto(
                                    missao, objeto, &decisoes,
                                ),
                            )
                        })
                };
                if let Some(objeto) = crate::missao::o_que_aconteceu(ui, &r, &na_cena) {
                    if let Some(a) = m.animacao.as_mut() {
                        crate::missao::levar_ao_objeto(a, &objeto);
                    }
                    m.foco = Some((objeto, ui.input(|i| i.time) + 6.0));
                }
                // The questions of the justification, to talk about (the answer is the
                // teacher's to lead).
                if !missao.justificativa.is_empty() {
                    titulo(ui, texto::aula_para_discutir());
                    for q in &missao.justificativa {
                        ui.label(RichText::new(&q.pergunta).strong());
                        for o in &q.opcoes {
                            ui.label(format!("  • {o}"));
                        }
                    }
                }
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if estado.passos.contains(&Passo::Decisao)
                        && ui.button(texto::aula_outra_decisao()).clicked()
                    {
                        outra_decisao = true;
                    }
                    if estado.aula.tem_votos()
                        && ui
                            .add_enabled(
                                !estado.guardada,
                                egui::Button::new(texto::aula_guardar_votos()),
                            )
                            .on_hover_text(texto::aula_guardar_votos_dica())
                            .clicked()
                    {
                        guardar = true;
                    }
                });
                if let Some(a) = &estado.aviso {
                    ui.label(a);
                }
                ui.label(RichText::new(texto::aula_nada_gravado()).weak());
            }
        });
    if outra_decisao {
        estado.ir(Passo::Decisao);
    }
    if guardar {
        let quando = utsim_ensino_core::prova::data_hora((app.relogio)(), FUSO_MIN);
        let linhas = estado
            .aula
            .ata(&quando, &pacote.pacote.id, missao, m.resultado.as_ref());
        match app.perfil.guardar_ata(&linhas) {
            Ok(arquivo) => {
                estado.guardada = true;
                estado.aviso = Some(texto::f(
                    texto::aula_votos_guardados(),
                    &[&arquivo.display()],
                ));
            }
            Err(e) => estado.aviso = Some(texto::f(texto::aula_votos_erro(), &[&e])),
        }
    }
}

/// While the run of the class is on its way (or failed): the bar, or the error with a way
/// to try again. `true` when there is nothing else to show yet.
fn rodando(ui: &mut Ui, m: &mut crate::missao::EstadoMissao) -> bool {
    if let Some(t) = &m.trabalho {
        ui.label(texto::aula_rodando());
        ui.add(
            egui::ProgressBar::new(t.fracao())
                .desired_width(320.0)
                .show_percentage(),
        );
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
        return true;
    }
    if let Some(e) = m.erro.clone() {
        ui.colored_label(VERMELHO, e);
        if ui.button(texto::aula_rodar_de_novo()).clicked() {
            m.erro = None;
        }
        return true;
    }
    m.resultado.is_none()
}

/// The votes that came from the apps in the open vote and, with the list of the class,
/// how many are still to come.
fn recebidos(n: usize, esperados: usize) -> String {
    if esperados == 0 {
        texto::f(texto::aula_app_recebidos_sem_lista(), &[&n])
    } else {
        texto::f(
            texto::aula_app_recebidos(),
            &[&n, &esperados, &esperados.saturating_sub(n)],
        )
    }
}

/// The hands counted in each vote, in one line.
fn maos(v: &Votos) -> String {
    (0..v.votacoes.len())
        .map(|k| texto::f(texto::aula_maos(), &[&(k + 1), &v.total(k)]))
        .collect::<Vec<_>>()
        .join("  ")
}

/// How many got it right in each vote, and what the talk in pairs changed.
fn acertos(ui: &mut Ui, v: &Votos, certa: usize) {
    for k in 0..v.votacoes.len() {
        let (certos, total) = v.acertos(k, certa);
        if total == 0 {
            continue;
        }
        let pct = (100.0 * f64::from(certos) / f64::from(total)).round() as i64;
        ui.label(texto::f(
            texto::aula_acertos(),
            &[&(k + 1), &certos, &total, &pct],
        ));
    }
    if let Some(g) = v.ganho(certa) {
        let pontos = g.abs().round() as i64;
        if g > 0.5 {
            ui.colored_label(VERDE, texto::f(texto::aula_ganho(), &[&pontos]));
        } else if g < -0.5 {
            ui.colored_label(AMARELO, texto::f(texto::aula_perda(), &[&pontos]));
        } else {
            ui.label(texto::aula_sem_mudanca());
        }
    }
}

/// The guesses of a number: the field (when the teacher types them, `editar`), how many
/// were read and the one in the middle.
fn palpites(ui: &mut Ui, p: &Pergunta, v: &mut Votos, digitado: &mut String, editar: bool) -> bool {
    let mut mudou = false;
    if editar {
        ui.horizontal_wrapped(|ui| {
            ui.label(texto::aula_palpites());
            if ui
                .add(
                    egui::TextEdit::singleline(digitado)
                        .desired_width(corpo(ui) * 18.0)
                        .hint_text("12; 15; 20"),
                )
                .changed()
            {
                v.palpites = ler_palpites(digitado);
                mudou = true;
            }
            if !p.unidade.is_empty() {
                ui.label(&p.unidade);
            }
        });
    }
    if let Some(meio) = v.mediana() {
        ui.label(
            RichText::new(texto::f(
                texto::aula_palpite_do_meio(),
                &[&v.palpites.len(), &fmt_num(meio, 2)],
            ))
            .weak(),
        );
    }
    mudou
}

/// The votes of one question: one row per option, with the hands of each vote (typed in
/// the last one when `editar`) and a bar per vote, in the share of that vote. With
/// `certa`, the right option is named. Answers whether a count changed.
fn votacao(ui: &mut Ui, p: &Pergunta, v: &mut Votos, certa: Option<usize>, editar: bool) -> bool {
    let n = v.votacoes.len();
    let mut mudou = false;
    // The votes are what the class reads from the back of the room: a step above the body.
    ui.scope(|ui| {
        for fonte in ui.style_mut().text_styles.values_mut() {
            fonte.size *= 1.15;
        }
        mudou = grade_de_votos(ui, p, v, certa, editar, n);
    });
    mudou
}

fn grade_de_votos(
    ui: &mut Ui,
    p: &Pergunta,
    v: &mut Votos,
    certa: Option<usize>,
    editar: bool,
    n: usize,
) -> bool {
    let letra = corpo(ui);
    let barra = (letra * 0.8).round();
    let vao = 2.0;
    let largura = (ui.available_width() * 0.5).clamp(220.0, 900.0);
    let mut mudou = false;
    egui::Grid::new(("votos", &p.id))
        .spacing(vec2(22.0, 12.0))
        .show(ui, |ui| {
            // The legend: one colour per vote, in the order of the votes.
            ui.label("");
            for k in 0..n {
                ui.horizontal(|ui| {
                    let (r, pintor) = ui.allocate_painter(vec2(barra, barra), Sense::hover());
                    pintor.rect_filled(r.rect, CornerRadius::same(3), cor_da_serie(ui, k));
                    ui.label(RichText::new(texto::f(texto::aula_votacao_n(), &[&(k + 1)])).weak());
                });
            }
            ui.label("");
            ui.end_row();
            for (i, o) in p.opcoes.iter().enumerate() {
                let e_certa = certa == Some(i);
                ui.horizontal(|ui| {
                    let t = RichText::new(o);
                    ui.label(if e_certa { t.strong() } else { t });
                    if e_certa {
                        ui.colored_label(
                            VERDE,
                            RichText::new(texto::aula_resposta_certa()).strong(),
                        );
                    }
                });
                for k in 0..n {
                    if editar && k + 1 == n {
                        ui.horizontal(|ui| {
                            let x = &mut v.votacoes[k][i];
                            if ui.button("−").clicked() && *x > 0 {
                                *x -= 1;
                                mudou = true;
                            }
                            if ui
                                .add(egui::DragValue::new(x).range(0..=MAX_MAOS).speed(0.2))
                                .changed()
                            {
                                mudou = true;
                            }
                            if ui.button("+").clicked() && *x < MAX_MAOS {
                                *x += 1;
                                mudou = true;
                            }
                        });
                    } else {
                        ui.label(v.votacoes[k][i].to_string());
                    }
                }
                let altura = n as f32 * barra + (n as f32 - 1.0) * vao;
                let (resp, pintor) =
                    ui.allocate_painter(vec2(largura, altura.max(letra)), Sense::hover());
                let r = resp.rect;
                let cheia = (r.width() - letra * 3.4).max(40.0);
                let topo = r.center().y - altura / 2.0;
                pintor.line_segment(
                    [pos2(r.left(), r.top()), pos2(r.left(), r.bottom())],
                    Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
                );
                let mut linhas = Vec::new();
                for k in 0..n {
                    let f = v.fracao(k, i) as f32;
                    let votos = v.votacoes[k][i];
                    let y = topo + k as f32 * (barra + vao);
                    let w = if votos > 0 { (f * cheia).max(2.0) } else { 0.0 };
                    let ret = Rect::from_min_size(pos2(r.left() + 1.0, y), vec2(w, barra));
                    pintor.rect_filled(
                        ret,
                        CornerRadius {
                            nw: 0,
                            sw: 0,
                            ne: 4,
                            se: 4,
                        },
                        cor_da_serie(ui, k),
                    );
                    let pct = (100.0 * f).round() as i64;
                    if v.total(k) > 0 {
                        pintor.text(
                            pos2(ret.right() + 6.0, ret.center().y),
                            Align2::LEFT_CENTER,
                            format!("{pct} %"),
                            FontId::proportional(letra * 0.78),
                            ui.visuals().text_color(),
                        );
                    }
                    linhas.push(texto::f(
                        texto::aula_votos_linha(),
                        &[&(k + 1), &votos, &pct],
                    ));
                }
                resp.on_hover_text(format!("{o}\n{}", linhas.join("\n")));
                ui.end_row();
            }
        });
    mudou
}
