//! The mission screen (statement, measures, prediction, levers with the budget,
//! justification, hints, run, results with intervals and the 2D view) and the sandbox.
//!
//! The drawn statement is the stage of the mission ([`palco`]): pinned at the top while
//! the rest scrolls, and after a run the replay plays on it (`crate::cena`).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, channel};

use egui::{Color32, RichText, Ui};
use utsim_ensino_core::missao::{Alavanca, Decisoes, Previsao};
use utsim_ensino_core::motor::{
    Cenario, avaliar, modelo_da_tentativa, replay, rodar, simular, valor_metrica,
};
use utsim_ensino_core::nota::{
    Aposta, Direcao, Intervalo, RespostaPrevisao, Resultado, Situacao, Tentativa, corrigir,
    dinheiro, fmt_num,
};
use utsim_ensino_core::pacote::{MissaoCarregada, PacoteCarregado};
use utsim_ensino_core::serie::Series;
use utsim_model::analysis::{is_significant, paired_difference};
use utsim_model::replay::Replay;

use crate::grafico::Grafico;
use crate::vista2d::Animacao;
use crate::{App, Tela, numero_missao, texto};
use utsim_ui_tema::arquivos as seletor;

pub(crate) const VERDE: Color32 = Color32::from_rgb(110, 214, 120);
pub(crate) const AMARELO: Color32 = Color32::from_rgb(236, 196, 76);
pub(crate) const VERMELHO: Color32 = Color32::from_rgb(255, 112, 104);

/// A job running away from the screen.
pub struct Trabalho<T> {
    pub rx: Receiver<T>,
    pub progresso: Arc<AtomicU32>,
    pub cancelar: Arc<AtomicBool>,
}

impl<T: Send + 'static> Trabalho<T> {
    pub fn iniciar(
        executor: &dyn crate::Executor,
        ctx: Option<egui::Context>,
        job: impl FnOnce(&(dyn Fn(f32) -> bool + Sync)) -> T + Send + 'static,
    ) -> Trabalho<T> {
        let (tx, rx) = channel();
        let progresso = Arc::new(AtomicU32::new(0));
        let cancelar = Arc::new(AtomicBool::new(false));
        let (p, c) = (progresso.clone(), cancelar.clone());
        executor.executar(Box::new(move || {
            let cb = |f: f32| {
                p.store((f.clamp(0.0, 1.0) * 1000.0) as u32, Ordering::Relaxed);
                !c.load(Ordering::Relaxed)
            };
            let r = job(&cb);
            let _ = tx.send(r);
            if let Some(ctx) = ctx {
                ctx.request_repaint();
            }
        }));
        Trabalho {
            rx,
            progresso,
            cancelar,
        }
    }

    pub fn fracao(&self) -> f32 {
        self.progresso.load(Ordering::Relaxed) as f32 / 1000.0
    }
}

/// The criteria of structure of a delivered model (the label, whether it is met and what
/// was found), or why the file is not a model.
pub type Estrutura = Result<Vec<(String, bool, String)>, String>;

/// What a run of the attempt brings back: the attempt as it ran, its grade, the recording
/// of one replication and, when the decisions are not the initial ones, the series of the
/// same replication in the initial state (the "before" of the chart).
pub type Rodou = (Tentativa, Resultado, Replay, Option<Series>);

/// What a run of the mission brings back.
pub enum Rodada {
    Medicoes(Result<Vec<String>, String>),
    Resultado(Box<Result<Rodou, String>>),
}

pub struct EstadoMissao {
    pub pacote: Arc<PacoteCarregado>,
    pub indice: usize,
    pub tentativa: Tentativa,
    /// Text typed in the number predictions.
    pub previsao_texto: BTreeMap<String, String>,
    /// Predictions locked after the first run of the mission.
    pub previsao_travada: bool,
    /// Runs done in this mission (all sessions).
    pub rodadas: u32,
    pub medicoes: Option<Vec<String>>,
    pub trabalho: Option<Trabalho<Rodada>>,
    pub resultado: Option<Resultado>,
    pub animacao: Option<Animacao>,
    /// The queue over time of the run, tied to the playback.
    pub grafico: Option<Grafico>,
    /// The live sample: one day of factory as the decisions change.
    pub previa: crate::previa::Previa,
    /// The decisions of the graded run whose result is on the screen.
    pub decisoes_oficial: Option<Decisoes>,
    /// The second hint, once open, points at its indicator on the scene.
    pub dica_na_cena: bool,
    /// The object of an automatic hint shown on the scene, and until when (seconds of the
    /// screen).
    pub foco: Option<(String, f64)>,
    /// The structure of the delivered model, checked when its file is read, before any
    /// run: each criterion, whether it is met and what was found.
    pub estrutura: Option<Estrutura>,
    /// The replay plays on the picture of the statement (`crate::cena::viva`), not on the
    /// scheme of boxes.
    pub cena_viva: bool,
    /// The decisions of the run the replay shows: the live scene stops when the student
    /// changes them, because the picture would show a factory that is no longer the one
    /// on the screen.
    pub decisoes_rodada: Decisoes,
    pub erro: Option<String>,
    /// The task or machine picked by a click on the board or the grid.
    pub selecionada: Option<String>,
    /// The `.ron` file of a modelling mission.
    pub caminho_modelo: String,
    /// What happened reading or writing that file.
    pub aviso_modelo: Option<String>,
    /// Where the data of the mission are written (CSV or the Seis Sigma project).
    pub pasta_dados: String,
    pub aviso_dados: Option<String>,
    /// The data sets of the student (whose id comes first), made once: a simulation set
    /// runs the model.
    pub dados_gerados: Option<(String, Vec<utsim_ensino_core::dados::Conjunto>)>,
    /// A run has just arrived: the screen scrolls to its result once.
    pub rolar_resultado: bool,
    /// The mission is led in class (`crate::aula`): its runs show on the screen and are
    /// kept nowhere (no progress, no journal, no medal), and the stage has no way back
    /// and no list of the mission.
    pub aula: bool,
    /// The levers cannot be moved on the scene (the steps of a class before the decision
    /// and after it).
    pub cena_trancada: bool,
    /// The stopwatch of a mission that has one (`crate::cronometro`): the sample the
    /// student times over the observation playing on the scene.
    pub cronometro: Option<crate::cronometro::EstadoCronometro>,
    /// The stops with a question of the replication on the scene (`crate::paradas`).
    pub paradas: Option<crate::paradas::EstadoParadas>,
}

impl EstadoMissao {
    pub fn new(pacote: Arc<PacoteCarregado>, indice: usize, rodadas: u32) -> EstadoMissao {
        let m = &pacote.missoes[indice].missao;
        let tentativa = Tentativa {
            decisoes: m.decisoes_iniciais(),
            justificativas: vec![None; m.justificativa.len()],
            ..Default::default()
        };
        EstadoMissao {
            indice,
            tentativa,
            previsao_texto: BTreeMap::new(),
            previsao_travada: rodadas > 0,
            rodadas,
            medicoes: None,
            trabalho: None,
            resultado: None,
            animacao: None,
            grafico: None,
            previa: Default::default(),
            decisoes_oficial: None,
            dica_na_cena: true,
            foco: None,
            estrutura: None,
            cena_viva: false,
            decisoes_rodada: Decisoes::new(),
            erro: None,
            selecionada: None,
            caminho_modelo: String::new(),
            aviso_modelo: None,
            pasta_dados: String::new(),
            aviso_dados: None,
            dados_gerados: None,
            rolar_resultado: false,
            aula: false,
            cena_trancada: false,
            cronometro: None,
            paradas: None,
            pacote,
        }
    }

    pub fn missao(&self) -> &MissaoCarregada {
        &self.pacote.missoes[self.indice]
    }

    pub fn receber(&mut self) -> Option<Rodada> {
        let r = self.trabalho.as_ref()?.rx.try_recv().ok()?;
        self.trabalho = None;
        Some(r)
    }

    /// Whether every prediction has an answer.
    pub fn previsoes_completas(&self) -> bool {
        self.missao()
            .missao
            .previsao
            .iter()
            .all(|p| self.tentativa.previsoes.contains_key(p.id()))
    }

    /// Starts the run of the attempt.
    pub fn simular(
        &mut self,
        aluno: String,
        executor: &dyn crate::Executor,
        ctx: Option<egui::Context>,
    ) {
        if self.trabalho.is_some() {
            return;
        }
        let mut t = self.tentativa.clone();
        t.rodada = self.rodadas + 1;
        t.aluno = aluno.clone();
        // Where the sample of the stopwatch is graded, it goes in the attempt.
        t.amostra = self
            .cronometro
            .as_ref()
            .filter(|_| self.missao().missao.cronometro_avaliado().is_some())
            .map(|c| c.amostra.clone());
        let pacote = self.pacote.clone();
        let i = self.indice;
        self.erro = None;
        self.trabalho = Some(Trabalho::iniciar(executor, ctx, move |prog| {
            let m = &pacote.missoes[i];
            let r = (|| {
                if m.missao.modelagem.is_some() {
                    let res = utsim_ensino_core::modelagem::corrigir_modelagem(
                        m,
                        &pacote.pacote.pesos,
                        &t,
                    )
                    .map_err(|e| e.to_string())?;
                    // The animation shows the delivered model when it loads.
                    let entregue = t
                        .modelo
                        .as_deref()
                        .and_then(|txt| utsim_model::Model::parse(txt).ok())
                        .unwrap_or_else(|| m.modelo.clone());
                    let mut mo = entregue;
                    mo.run.stop_time = m
                        .missao
                        .animacao
                        .duracao
                        .unwrap_or(480.0)
                        .min(mo.run.stop_time);
                    mo.run.warmup = 0.0;
                    let rep = mo.replay(0).map_err(|e| e.to_string())?;
                    return Ok((t, res, rep, None));
                }
                let sim = simular(m, &aluno, &t.decisoes, prog).map_err(|e| e.to_string())?;
                let res = corrigir(&m.missao, &pacote.pacote.pesos, &sim, &t)
                    .map_err(|e| e.to_string())?;
                // With a stopwatch, the recording is the observation the student times.
                let rep = if m.missao.cronometro.is_some() {
                    utsim_ensino_core::motor::observacao(m, &aluno)
                } else {
                    replay(m, &aluno, &t.decisoes)
                }
                .map_err(|e| e.to_string())?;
                // The same replication in the initial state, to compare in the chart.
                let iniciais = m.missao.decisoes_iniciais();
                let antes = (m.missao.completar(&t.decisoes) != m.missao.completar(&iniciais))
                    .then(|| replay(m, &aluno, &iniciais).ok())
                    .flatten()
                    .map(|r| Series::de(&r));
                Ok((t, res, rep, antes))
            })();
            Rodada::Resultado(Box::new(r))
        }));
    }

    /// Runs the initial state and shows the mission's measures.
    pub fn medir(
        &mut self,
        aluno: String,
        executor: &dyn crate::Executor,
        ctx: Option<egui::Context>,
    ) {
        if self.trabalho.is_some() {
            return;
        }
        let pacote = self.pacote.clone();
        let i = self.indice;
        self.trabalho = Some(Trabalho::iniciar(executor, ctx, move |prog| {
            let m = &pacote.missoes[i];
            let r = rodar(m, &aluno, &[m.missao.decisoes_iniciais()], prog)
                .map_err(|e| e.to_string())
                .and_then(|c| {
                    m.missao
                        .medicoes
                        .iter()
                        .map(|md| {
                            let v = Intervalo::de(
                                &avaliar(&m.missao, &md.valor, &c[0]).map_err(|e| e.to_string())?,
                            );
                            Ok(format!(
                                "{}: {} ± {} {}",
                                md.rotulo,
                                fmt_num(v.media, md.casas),
                                fmt_num(v.meia_largura, md.casas),
                                md.unidade
                            ))
                        })
                        .collect()
                });
            Rodada::Medicoes(r)
        }));
    }
}

/// Applies a finished job: progress, signed journal, results.
pub fn aplicar_rodada(app: &mut App, r: Rodada) {
    let Some(m) = app.missao.as_mut() else { return };
    match r {
        Rodada::Medicoes(Ok(v)) => m.medicoes = Some(v),
        Rodada::Medicoes(Err(e)) => m.erro = Some(e),
        Rodada::Resultado(b) => match *b {
            Err(e) => m.erro = Some(e),
            Ok((t, res, rep, antes)) => {
                let aula = m.aula;
                if !aula {
                    m.rodadas += 1;
                    m.previsao_travada = true;
                }
                let id = m.missao().missao.id.clone();
                let unidade = m
                    .missao()
                    .missao
                    .animacao
                    .unidade
                    .clone()
                    .unwrap_or_else(|| "min".into());
                // The model that ran tells how many machines each station has.
                let rodou = match &t.modelo {
                    Some(txt) => utsim_model::Model::parse(txt).ok(),
                    None => modelo_da_tentativa(m.missao(), &t.aluno, &t.decisoes).ok(),
                };
                let mut g = Grafico::new(&Series::de(&rep), antes.as_ref());
                if let Some(anterior) = m.grafico.as_ref().filter(|a| a.tem_base) {
                    g.comparar = anterior.comparar && g.tem_base;
                }
                m.grafico = Some(g);
                m.decisoes_rodada = t.decisoes.clone();
                // The sample this run graded: its numbers and its true times may show.
                if let Some(c) = m.cronometro.as_mut() {
                    c.avaliada = t.amostra.clone();
                }
                // The observation of a stopwatch stays on the scene where it is: the
                // student may be in the middle of a cycle.
                if !crate::cronometro::observando(m) {
                    let mut anim = Animacao::new(rep, &unidade);
                    if let Some(mo) = &rodou {
                        anim = anim.com_modelo(mo);
                    }
                    m.cena_viva = crate::cena::viva(m.missao(), &t.decisoes, &anim.replay);
                    m.animacao = Some(anim);
                }
                // The graded run plays on the scene: the live sample has nothing to run
                // for these decisions, and keeps the days already seen with them.
                let rodadas = m.missao().missao.completar(&t.decisoes);
                if m.previa.decisoes.as_ref() != Some(&rodadas) {
                    m.previa.decisoes = Some(rodadas.clone());
                    m.previa.dias.clear();
                }
                m.previa.na_cena = None;
                m.previa.mudou = None;
                m.decisoes_oficial = Some(rodadas);
                if aula {
                    // Led in class: the result is on the screen, and nothing is kept.
                    m.resultado = Some(res);
                    return;
                }
                app.progresso.registrar(&id, &res, t.dicas);
                // The trail of the graded runs, with the bet of this one (not in an exam,
                // which shows no result).
                if m.pacote.pacote.prova.is_none() {
                    app.progresso.registrar_passo(&id, &t, &res);
                }
                m.tentativa.aposta = None;
                m.resultado = Some(res.clone());
                m.rolar_resultado = true;
                let pacote = m.pacote.clone();
                if let Err(e) = app
                    .perfil
                    .salvar_progresso(&pacote.pacote.id, &app.progresso)
                {
                    app.mensagem = Some(texto::f(texto::missao_erro_salvar_progresso(), &[&e]));
                }
                // A solved mission records the practice in the company program.
                if res.resolvida
                    && pacote.pacote.prova.is_none()
                    && let Some(prog) = app.config.programa_seis_sigma.clone()
                {
                    let r = utsim_ensino_store::seis_sigma::identidade_local().and_then(|me| {
                        utsim_ensino_store::seis_sigma::registrar_competencias(
                            &prog,
                            &me,
                            &utsim_lss_store::SystemClock,
                            &pacote,
                            &app.progresso,
                            Some(&id),
                        )
                    });
                    match r {
                        Ok(x) if !x.erros.is_empty() => {
                            app.mensagem = Some(texto::f(
                                texto::missao_competencias_erros(),
                                &[&x.erros.join("; ")],
                            ))
                        }
                        Ok(_) => {}
                        Err(e) => {
                            app.mensagem = Some(texto::f(
                                texto::missao_competencias_nao_registradas(),
                                &[&e],
                            ))
                        }
                    }
                }
                match app
                    .perfil
                    .registrar(&pacote, &id, &t, Some(res.nota), (app.relogio)())
                {
                    Ok((_, Some(aviso))) => app.mensagem = Some(aviso),
                    Ok(_) => {}
                    Err(e) => {
                        app.mensagem =
                            Some(texto::f(texto::missao_tentativa_nao_registrada(), &[&e]))
                    }
                }
            }
        },
    }
}

fn situacao_texto(s: Situacao) -> (&'static str, Color32) {
    match s {
        Situacao::Atingida => (texto::missao_meta_atingida(), VERDE),
        Situacao::DentroDaTolerancia => (texto::missao_dentro_tolerancia(), AMARELO),
        Situacao::NaoAtingida => (texto::missao_meta_nao_atingida(), VERMELHO),
        Situacao::SemMeta => (texto::missao_sem_meta(), Color32::GRAY),
    }
}

/// The title of a part of the mission (prediction, decisions...), a step above the body.
pub(crate) fn secao(ui: &mut Ui, titulo: &str) {
    ui.add_space(6.0);
    // A step above the body, also when the letters are larger (settings, class mode).
    let corpo = egui::TextStyle::Body.resolve(ui.style()).size;
    ui.label(RichText::new(titulo).size((corpo * 1.2).max(17.0)).strong());
}

/// The label of a slider in a column of fixed width, so the sliders line up.
fn rotulo_alinhado(ui: &mut Ui, rotulo: &str) {
    let r = ui.label(rotulo);
    ui.add_space((300.0 - r.rect.width()).max(6.0));
    ui.spacing_mut().slider_width = 220.0;
}

/// Draws one lever; returns whether it changed.
fn alavanca(ui: &mut Ui, a: &Alavanca, v: &mut f64, id: &str) -> bool {
    let antes = *v;
    match a {
        Alavanca::Quantidade {
            de, ate, rotulo, ..
        } => {
            let mut n = v.round() as i64;
            ui.horizontal(|ui| {
                rotulo_alinhado(ui, rotulo);
                ui.add(egui::Slider::new(&mut n, *de..=*ate));
                if let Alavanca::Quantidade { custo_unitario, .. } = a
                    && *custo_unitario > 0.0
                {
                    ui.label(
                        RichText::new(texto::f(
                            texto::missao_cada_unidade(),
                            &[&dinheiro(*custo_unitario)],
                        ))
                        .weak(),
                    );
                }
            });
            *v = n as f64;
        }
        Alavanca::Valor {
            de,
            ate,
            passo,
            rotulo,
            unidade,
            ..
        } => {
            ui.horizontal(|ui| {
                rotulo_alinhado(ui, rotulo);
                ui.add(
                    egui::Slider::new(v, *de..=*ate)
                        .step_by(*passo)
                        .suffix(format!(" {unidade}")),
                );
            });
        }
        Alavanca::Escolha { opcoes, rotulo, .. } => {
            ui.label(rotulo);
            let mut sel = v.round().max(0.0) as usize;
            let rotulos: Vec<String> = opcoes
                .iter()
                .map(|o| {
                    if o.custo > 0.0 {
                        format!("{} ({})", o.rotulo, dinheiro(o.custo))
                    } else {
                        o.rotulo.clone()
                    }
                })
                .collect();
            em_linha_ou_coluna(ui, &rotulos, |ui| {
                for (i, r) in rotulos.iter().enumerate() {
                    ui.push_id((id, i), |ui| ui.radio_value(&mut sel, i, r));
                }
            });
            *v = sel as f64;
        }
    }
    (antes - *v).abs() > 1e-12
}

/// Whether the stage is pinned at the top of the mission: it has a scene, the student did
/// not let it go, and the window is tall enough for the scene and the rest (a scene with
/// many cards, as tall as the window, scrolls with the page).
pub fn palco_fixo(app: &App, ui: &Ui) -> bool {
    let Some(m) = app.missao.as_ref() else {
        return false;
    };
    let altura = ui.available_height();
    m.missao().cena.is_some()
        && !app.palco_solto
        && altura >= 600.0
        && app
            .palco_altura
            .filter(|(i, _)| *i == m.indice)
            .is_none_or(|(_, h)| h <= 0.70 * altura)
}

/// The stage of the mission: the way back, the drawn statement and, after a run, the
/// replay playing on it with its controls. `altura` limits the picture when the stage is
/// pinned (the rest of the mission scrolls under it).
pub fn palco(app: &mut App, ui: &mut Ui, altura: Option<f32>) {
    let Some(m) = app.missao.as_mut() else {
        return;
    };
    let pacote = m.pacote.clone();
    let mc = &pacote.missoes[m.indice];
    let previa = pacote.pacote.previa(&mc.missao);
    let aluno = app
        .config
        .identidade
        .as_ref()
        .map(|a| a.registro.clone())
        .unwrap_or_default();
    crate::previa::quadro(m, previa, &aluno, app.executor.as_ref(), ui.ctx());
    crate::cronometro::quadro(m, &aluno, app.executor.as_ref(), ui.ctx());
    let topo = ui.cursor().top();
    let solto = app.palco_solto;
    let (mut voltar, mut trocar) = (false, false);
    let em_prova = pacote.pacote.prova.is_some();
    // With the live sample, the result on the screen is the one of the decisions on it (a
    // graded run of them, or else the day on the scene); without it, the last result
    // stays, as before.
    let completas = mc.missao.completar(&m.tentativa.decisoes);
    let do_oficial = !previa || m.decisoes_oficial.as_ref() == Some(&completas);
    // The list of the mission goes on the row of the header when the row has room.
    let em_aula = m.aula;
    let lista_na_linha = mc.cena.is_some() && ui.available_width() >= 1000.0 && !em_aula;
    // The teacher may lead this mission in class, on the projector.
    let pode_aula =
        app.config.professor && !em_prova && !em_aula && utsim_ensino_core::aula::serve(mc);
    let mut abrir_aula = false;
    // In class the row has only the budget, from the step of the decision on: no row
    // without one, or before the class decides anything.
    let com_orcamento = mc.cena.is_some()
        && mc.missao.orcamento.is_some()
        && (!em_aula || !m.cena_trancada || m.resultado.is_some());
    if !em_aula || com_orcamento {
        ui.horizontal(|ui| {
            if !em_aula {
                voltar = ui.button(texto::missao_campanha()).clicked();
                ui.label(
                    RichText::new(texto::f_literal(
                        texto::missao_numero(),
                        &[&numero_missao(&m.pacote, m.indice)],
                    ))
                    .weak(),
                );
            }
            // The budget, always in sight with the scene: a bar, the cost and the limit.
            if mc.cena.is_some()
                && let Some(orc) = mc.missao.orcamento
            {
                let custo = mc.missao.custo(&m.tentativa.decisoes);
                let cor = if custo > orc + 1e-9 { VERMELHO } else { VERDE };
                let frase = texto::f(
                    texto::missao_custo_orcamento(),
                    &[&dinheiro(custo), &dinheiro(orc)],
                );
                ui.add_space(10.0);
                let (r, p) = ui.allocate_painter(egui::vec2(120.0, 10.0), egui::Sense::hover());
                p.rect_filled(
                    r.rect,
                    egui::CornerRadius::same(4),
                    ui.visuals().widgets.noninteractive.bg_stroke.color,
                );
                let mut cheio = r.rect;
                cheio.set_width(r.rect.width() * (custo / orc.max(1e-9)).clamp(0.0, 1.0) as f32);
                p.rect_filled(cheio, egui::CornerRadius::same(4), cor);
                r.on_hover_text(&frase);
                ui.colored_label(cor, format!("{} / {}", dinheiro(custo), dinheiro(orc)))
                    .on_hover_text(frase);
            }
            if lista_na_linha {
                ui.add_space(10.0);
                lista_da_missao(ui, m, &mc.missao, em_prova, do_oficial);
            }
            // Pinned, the student may let the scene scroll with the page; let go, pin it back.
            if !em_aula && (pode_aula || (mc.cena.is_some() && (altura.is_some() || solto))) {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if mc.cena.is_some() && (altura.is_some() || solto) {
                        let rotulo = if solto {
                            texto::missao_cena_fixar()
                        } else {
                            texto::missao_cena_soltar()
                        };
                        trocar = ui.small_button(rotulo).clicked();
                    }
                    if pode_aula {
                        abrir_aula = ui
                            .small_button(texto::aula_modo())
                            .on_hover_text(texto::aula_abrir_dica())
                            .clicked();
                    }
                });
            }
        });
    }
    if mc.cena.is_some() && !lista_na_linha && !em_aula {
        ui.horizontal_wrapped(|ui| lista_da_missao(ui, m, &mc.missao, em_prova, do_oficial));
    }
    // The replay is of the decisions of its run: other decisions, no live scene.
    let viva = m.cena_viva && m.animacao.is_some();
    let atual = viva && m.tentativa.decisoes == m.decisoes_rodada;
    // What the second hint points at, once the student opened it, and the object of an
    // automatic hint, for a moment.
    let agora = ui.input(|i| i.time);
    if m.foco.as_ref().is_some_and(|f| f.1 < agora) {
        m.foco = None;
    }
    let na_cena = pacote.pacote.interacao.dicas_na_cena && !em_prova;
    let destaque = (na_cena && m.dica_na_cena && m.tentativa.dicas >= 2)
        .then(|| alvo_na_cena(mc, &m.tentativa.decisoes))
        .flatten()
        .map(|a| crate::cena::Destaque {
            objetos: a.objetos,
            no_alto: a.indicador == utsim_ensino_core::missao::Indicador::Ocupacao,
            rotulo: match a.indicador {
                utsim_ensino_core::missao::Indicador::Ocupacao => texto::dica_olhe_ocupacao(),
                utsim_ensino_core::missao::Indicador::Fila => texto::dica_olhe_fila(),
            },
        });
    let alvos = mc
        .cena
        .as_ref()
        .and_then(|cc| {
            utsim_ensino_core::cena::alvos_da_previsao(&mc.missao, |no| {
                cc.ancoras.nos.contains_key(no)
            })
        })
        .map(|(id, opcoes)| {
            let rotulos: Vec<String> = mc
                .missao
                .previsao
                .iter()
                .find_map(|p| match p {
                    Previsao::Escolha { id: x, opcoes, .. } if *x == id => {
                        Some(opcoes.iter().map(|o| o.rotulo.clone()).collect())
                    }
                    _ => None,
                })
                .unwrap_or_default();
            crate::cena::Alvos {
                escolhida: match m.tentativa.previsoes.get(&id) {
                    Some(RespostaPrevisao::Escolha(i)) => Some(*i),
                    _ => None,
                },
                // The right one shows with the result (never in an exam).
                certa: m
                    .resultado
                    .as_ref()
                    .filter(|_| pacote.pacote.prova.is_none())
                    .and_then(|r| r.previsoes.iter().find(|p| p.id == id))
                    .map(|p| p.esperado_numero as usize),
                // In class the votes are counted, not clicked.
                travada: m.previsao_travada || em_aula,
                da_turma: em_aula,
                opcoes: opcoes
                    .into_iter()
                    .map(|(i, no)| {
                        let rotulo = rotulos.get(i).cloned().unwrap_or_default();
                        (i, no, rotulo)
                    })
                    .collect(),
                id,
            }
        });
    let desenho = crate::cena::desenhar(
        ui,
        mc,
        &m.tentativa.decisoes,
        &crate::cena::Palco {
            resultado: m.resultado.as_ref().filter(|_| do_oficial),
            viva: m.animacao.as_ref().filter(|_| atual),
            altura,
            dia: m
                .previa
                .dia_de(&completas)
                .filter(|_| previa && !do_oficial),
            botoes: !m.cena_trancada,
            alvos: alvos.as_ref(),
            destaque: destaque.as_ref(),
            foco: m.foco.as_ref().filter(|_| na_cena).map(|f| f.0.as_str()),
        },
    );
    let curta = desenho.curta;
    for (id, v) in desenho.mudancas {
        m.tentativa.decisoes.insert(id, v);
    }
    if let Some((id, i)) = desenho.previsao {
        m.tentativa
            .previsoes
            .insert(id, RespostaPrevisao::Escolha(i));
    }
    let paradas_ativas = crate::paradas::ativas(m);
    // The card of a stop does not count in the height of the stage: a pinned stage stays
    // pinned while it is there.
    let mut fora_da_medida = 0.0;
    if atual && let Some(a) = m.animacao.as_mut() {
        crate::grafico::linha_do_tempo(ui, a);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(texto::missao_sua_fabrica()).strong())
                .on_hover_text(texto::cena_viva_legenda());
            a.controles(ui);
            // What the percentage of the tags is: on the row when it fits, and always on
            // the hover of the title.
            let legenda = RichText::new(texto::cena_viva_legenda()).weak();
            let largura = egui::WidgetText::from(legenda.clone())
                .into_galley(ui, None, f32::INFINITY, egui::TextStyle::Body)
                .size()
                .x;
            if largura + 12.0 <= ui.max_rect().right() - ui.cursor().left() {
                ui.label(legenda);
            }
        });
        if curta {
            // Tags without the word of the state: the colours are told here.
            Animacao::legenda(ui);
        }
        // A stop with a question, under the scene it asks about; its machine is lit.
        if paradas_ativas {
            let antes = ui.cursor().top();
            if let Some(objeto) = crate::paradas::quadro(ui, &mut m.paradas, a) {
                m.foco = Some((objeto, agora + 0.5));
            }
            fora_da_medida = ui.cursor().top() - antes;
        }
        // The stopwatch is marked here, under the station the student is watching.
        if crate::cronometro::tem(m) {
            crate::cronometro::controle_na_cena(ui, m);
        }
    } else if viva && !(previa && crate::previa::pode(m)) {
        // With the live sample the day of the new decisions is already on its way.
        ui.label(RichText::new(texto::cena_viva_mudou()).color(AMARELO));
    }
    let indice = m.indice;
    app.palco_altura = Some((indice, ui.cursor().top() - topo - fora_da_medida));
    if trocar {
        app.palco_solto = !solto;
    }
    if voltar {
        app.tela = Tela::Mapa;
    }
    if abrir_aula {
        app.abrir_aula(indice);
    }
}

/// What the second hint points at, with only the objects that are in the picture of the
/// mission (the doctors of the other shifts of a clinic are levers too, and are not
/// drawn). `None` without a scene, or with none of them in it.
pub fn alvo_na_cena(
    mc: &MissaoCarregada,
    d: &Decisoes,
) -> Option<utsim_ensino_core::missao::AlvoDica> {
    let cc = mc.cena.as_ref()?;
    let mut alvo = mc.alvo_da_dica()?;
    alvo.objetos.retain(|o| {
        cc.ancoras
            .nos
            .contains_key(&utsim_ensino_core::cena::Cena::ancora_de_objeto(
                &mc.missao, o, d,
            ))
    });
    (!alvo.objetos.is_empty()).then_some(alvo)
}

/// The list of the mission: what is done and what is missing, in one glance. A mark is
/// green when the item is done, red when it is not met (over the budget, goal not reached
/// in the graded run of these decisions) and empty while it waits.
fn lista_da_missao(
    ui: &mut Ui,
    m: &EstadoMissao,
    missao: &utsim_ensino_core::missao::Missao,
    prova: bool,
    oficial: bool,
) {
    let mut itens: Vec<(&str, Option<bool>)> = Vec::new();
    if !missao.previsao.is_empty() {
        itens.push((
            texto::missao_previsao(),
            m.previsoes_completas().then_some(true),
        ));
    }
    if let Some(orc) = missao.orcamento {
        itens.push((
            texto::lista_orcamento(),
            Some(missao.custo(&m.tentativa.decisoes) <= orc + 1e-9),
        ));
    }
    if !prova && missao.metricas.iter().any(|x| x.meta.is_some()) {
        itens.push((
            texto::missao_meta(),
            m.resultado
                .as_ref()
                .filter(|_| oficial)
                .map(|r| r.resolvida),
        ));
    }
    if !missao.justificativa.is_empty() {
        let feitas = m.tentativa.justificativas.len() >= missao.justificativa.len()
            && m.tentativa.justificativas.iter().all(Option::is_some);
        itens.push((texto::missao_justificativa(), feitas.then_some(true)));
    }
    for (rotulo, estado) in itens {
        let (r, p) = ui.allocate_painter(egui::vec2(14.0, 14.0), egui::Sense::hover());
        let caixa = r.rect.shrink(1.0);
        let escuro = Color32::from_rgb(24, 28, 34);
        match estado {
            Some(true) => {
                p.rect_filled(caixa, egui::CornerRadius::same(3), VERDE);
                p.add(egui::Shape::line(
                    vec![
                        caixa.left_center() + egui::vec2(2.5, 0.5),
                        caixa.center_bottom() + egui::vec2(-1.0, -3.0),
                        caixa.right_top() + egui::vec2(-2.5, 3.0),
                    ],
                    egui::Stroke::new(2.0, escuro),
                ));
            }
            Some(false) => {
                p.rect_filled(caixa, egui::CornerRadius::same(3), VERMELHO);
                let c = caixa.shrink(3.0);
                for (a, b) in [
                    (c.left_top(), c.right_bottom()),
                    (c.right_top(), c.left_bottom()),
                ] {
                    p.line_segment([a, b], egui::Stroke::new(2.0, escuro));
                }
            }
            None => {
                p.rect_stroke(
                    caixa,
                    egui::CornerRadius::same(3),
                    egui::Stroke::new(1.5, ui.visuals().weak_text_color()),
                    egui::StrokeKind::Inside,
                );
            }
        }
        let cor = if estado == Some(true) {
            ui.visuals().text_color()
        } else {
            ui.visuals().weak_text_color()
        };
        ui.label(RichText::new(rotulo).color(cor));
        ui.add_space(6.0);
    }
}

/// Takes the playback to where an automatic hint shows: the instant the queue that feeds
/// `objeto` is the longest (or, without such a queue, the instant the object itself holds
/// the most), and stops there.
pub fn levar_ao_objeto(a: &mut Animacao, objeto: &str) {
    use utsim_ensino_core::serie::{instante_do_maximo, soma};
    let base = |n: &str| n.split("__").next().unwrap_or(n).to_string();
    let alvos: Vec<usize> = (0..a.replay.blocks.len())
        .filter(|i| base(&a.replay.blocks[*i].name) == objeto)
        .collect();
    let filas: Vec<usize> = a
        .replay
        .connections
        .iter()
        .filter(|(de, para)| alvos.contains(para) && a.replay.blocks[*de].kind == "Queue")
        .map(|c| c.0)
        .collect();
    let escolhidos = if filas.is_empty() { alvos } else { filas };
    if escolhidos.is_empty() {
        return;
    }
    let series = Series::de(&a.replay);
    let partes: Vec<&[(f64, u32)]> = escolhidos
        .iter()
        .map(|i| series.blocos[*i].pontos.as_slice())
        .collect();
    a.ir_para(instante_do_maximo(&soma(&partes)));
    a.pausado = true;
}

/// The criteria of structure of a modelling mission against the model in `texto`: what
/// can be told without running it.
pub fn estrutura_do_modelo(mc: &MissaoCarregada, texto: &str) -> Estrutura {
    let modelo = utsim_model::Model::parse(texto).map_err(|e| e.to_string())?;
    let Some(md) = &mc.missao.modelagem else {
        return Ok(Vec::new());
    };
    Ok(md
        .criterios
        .iter()
        .filter_map(|c| {
            utsim_ensino_core::modelagem::estrutura(c, &modelo)
                .map(|(ok, detalhe)| (c.rotulo().to_string(), ok, detalhe))
        })
        .collect())
}

/// The decisions of the mission: the levers with the cost against the budget, and the
/// pieces (line balancing, layout), each with the constraint it breaks.
pub(crate) fn decisoes(
    ui: &mut Ui,
    m: &mut EstadoMissao,
    missao: &utsim_ensino_core::missao::Missao,
) {
    if !missao.alavancas.is_empty() {
        secao(ui, texto::missao_decisoes());
        for a in &missao.alavancas {
            let v = m
                .tentativa
                .decisoes
                .entry(a.id().to_string())
                .or_insert(a.inicial());
            alavanca(ui, a, v, a.id());
        }
        let custo = missao.custo(&m.tentativa.decisoes);
        match missao.orcamento {
            Some(o) => {
                let cor = if custo > o + 1e-9 { VERMELHO } else { VERDE };
                ui.colored_label(
                    cor,
                    texto::f(
                        texto::missao_custo_orcamento(),
                        &[&dinheiro(custo), &dinheiro(o)],
                    ),
                );
            }
            None => {
                ui.label(texto::f(texto::missao_custo(), &[&dinheiro(custo)]));
            }
        }
        if let Some(motivo) = utsim_ensino_core::nota::portao(missao, &m.tentativa.decisoes) {
            ui.colored_label(VERMELHO, texto::f(texto::missao_restricao(), &[&motivo]));
        }
        ui.add_space(6.0);
    }

    if let Some(b) = missao.balanceamento.as_ref().filter(|b| b.editavel) {
        secao(ui, texto::missao_balanceamento());
        crate::pecas::quadro_balanceamento(ui, b, &mut m.tentativa.decisoes, &mut m.selecionada);
    }
    if let Some(a) = &missao.arranjo {
        secao(ui, texto::missao_arranjo());
        crate::pecas::grade_arranjo(ui, a, &mut m.tentativa.decisoes, &mut m.selecionada);
    }
    if missao.tem_pecas()
        && let Some(motivo) = utsim_ensino_core::nota::portao(missao, &m.tentativa.decisoes)
    {
        ui.colored_label(VERMELHO, texto::f(texto::missao_restricao(), &[&motivo]));
    }
    if missao.tem_pecas() {
        ui.add_space(6.0);
    }
}

/// The mission under its stage. `fixo`: the stage is already drawn, pinned above this.
pub fn tela_missao(app: &mut App, ui: &mut Ui, fixo: bool) {
    if !fixo {
        palco(app, ui, None);
        if app.tela != Tela::Missao {
            return;
        }
    }
    let aluno = app.aluno();
    let nome_aluno = app
        .config
        .identidade
        .as_ref()
        .map(|a| a.nome.clone())
        .unwrap_or_default();
    let ctx = ui.ctx().clone();
    let executor = app.executor.clone();
    let agora = (app.relogio)();
    let prova = app.prova();
    // Whether the mission after this one is open (asked before borrowing the mission).
    let proxima = app.missao.as_ref().is_some_and(|m| {
        m.indice + 1 < m.pacote.missoes.len() && app.progresso.liberada(&m.pacote, m.indice + 1)
    });
    let mut seguir: Option<bool> = None;
    // The medals of this mission: each with whether the student has it, and the next one
    // to go for (read before the mission is borrowed).
    let (medalhas, convite) = app
        .missao
        .as_ref()
        .filter(|m| m.pacote.pacote.prova.is_none() && m.pacote.pacote.interacao.medalhas)
        .map(|m| {
            let mc = m.missao();
            let reg = app.progresso.registro(&mc.missao.id);
            let lista: Vec<(utsim_ensino_core::medalhas::Medalha, bool)> =
                utsim_ensino_core::medalhas::possiveis(mc)
                    .into_iter()
                    .map(|x| (x, reg.is_some_and(|r| r.medalhas.contains(&x))))
                    .collect();
            let convite = reg.filter(|r| r.resolvida).and_then(|_| {
                utsim_ensino_core::medalhas::ainda_possiveis(mc, &app.progresso)
                    .first()
                    .copied()
            });
            (lista, convite)
        })
        .unwrap_or_default();
    // The trail of the graded runs of this mission (read before the mission is borrowed).
    let trilha: Vec<utsim_ensino_core::progresso::Passo> = app
        .missao
        .as_ref()
        .and_then(|m| app.progresso.registro(&m.missao().missao.id))
        .map(|r| r.trilha.clone())
        .unwrap_or_default();
    let Some(m) = app.missao.as_mut() else {
        app.tela = Tela::Mapa;
        return;
    };
    let mc = m.missao().clone();
    let missao = &mc.missao;
    let tem_previa = m.pacote.pacote.previa(missao);
    // The predictions the student confirms in this frame, kept in the progress after it.
    let mut confirmar_previsao = false;
    let mut confirmada = None;
    // The measure of the bets and of the trail: the first with a goal, or the first.
    let principal = missao
        .metricas
        .iter()
        .find(|x| x.meta.is_some())
        .or(missao.metricas.first())
        .filter(|_| missao.modelagem.is_none())
        .cloned();
    texto::markdown(ui, &mc.texto);
    if !missao.conceitos.is_empty() {
        let nomes: Vec<String> = missao
            .conceitos
            .iter()
            .filter_map(|c| {
                m.pacote
                    .glossario
                    .termos
                    .iter()
                    .find(|t| &t.id == c)
                    .map(|t| t.nome.clone())
            })
            .collect();
        ui.label(RichText::new(texto::f(texto::missao_conceitos(), &[&nomes.join(", ")])).weak());
    }
    ui.separator();

    // The stopwatch: the student times the cycles of the station playing on the scene.
    if crate::cronometro::tem(m) {
        // Its button is under the scene while the observation plays there.
        let na_cena =
            m.cena_viva && m.animacao.is_some() && m.tentativa.decisoes == m.decisoes_rodada;
        // The sample goes to UTSim Estatística when that app is installed.
        let dados = app.perfil.dir.join("dados");
        let analise = app
            .apps_analise
            .iter()
            .any(|a| a == "estatistica")
            .then_some(dados.as_path());
        crate::cronometro::painel(ui, m, missao, !na_cena, analise);
        ui.add_space(6.0);
    }

    if !missao.medicoes.is_empty() {
        secao(ui, texto::missao_medicoes());
        match &m.medicoes {
            Some(v) => {
                for l in v {
                    ui.label(l);
                }
            }
            None => {
                if ui
                    .add_enabled(m.trabalho.is_none(), egui::Button::new(texto::medir()))
                    .clicked()
                {
                    m.medir(aluno.clone(), executor.as_ref(), Some(ctx.clone()));
                }
            }
        }
        ui.add_space(6.0);
    }

    if !missao.dados.is_empty() {
        secao(ui, texto::missao_dados_titulo());
        ui.label(RichText::new(texto::missao_dados_texto()).weak());
        if m.dados_gerados.as_ref().is_none_or(|(a, _)| *a != aluno) {
            let v = missao
                .dados
                .iter()
                .map(|cj| cj.gerar_com(&missao.id, &aluno, &mc.modelo))
                .collect();
            m.dados_gerados = Some((aluno.clone(), v));
        }
        let gerados = m
            .dados_gerados
            .as_ref()
            .map_or(&[][..], |(_, v)| v.as_slice());
        for (cj, c) in missao.dados.iter().zip(gerados) {
            ui.collapsing(
                texto::f(texto::missao_dados_linhas(), &[&cj.nome, &c.linhas.len()]),
                |ui| {
                    egui::Grid::new(("dados", &cj.id))
                        .striped(true)
                        .show(ui, |ui| {
                            for h in &c.cabecalho {
                                ui.label(RichText::new(h).strong());
                            }
                            ui.end_row();
                            for l in c.linhas.iter().take(12) {
                                for v in l {
                                    ui.label(v);
                                }
                                ui.end_row();
                            }
                        });
                    if c.linhas.len() > 12 {
                        ui.label(
                            RichText::new(texto::f(
                                texto::missao_mais_linhas(),
                                &[&(c.linhas.len() - 12)],
                            ))
                            .weak(),
                        );
                    }
                    ui.label(RichText::new(texto::missao_ferramentas()).strong());
                    for l in utsim_ensino_core::questoes::ferramenta(cj, c) {
                        ui.label(l);
                    }
                },
            );
        }
        ui.horizontal(|ui| {
            ui.label(texto::missao_pasta());
            crate::abertura::campo(
                ui,
                &mut m.pasta_dados,
                seletor::Tipo::Pasta,
                texto::sel_pasta(),
                &[],
                360.0,
            );
            if ui.button(texto::missao_gravar_csv()).clicked() {
                let pasta = std::path::PathBuf::from(m.pasta_dados.trim());
                let r = std::fs::create_dir_all(&pasta)
                    .map_err(|e| e.to_string())
                    .and_then(|_| {
                        for cj in &missao.dados {
                            let c = cj.gerar_com(&missao.id, &aluno, &mc.modelo);
                            std::fs::write(pasta.join(format!("{}.csv", cj.id)), c.csv())
                                .map_err(|e| e.to_string())?;
                        }
                        Ok(missao.dados.len())
                    });
                m.aviso_dados = Some(match r {
                    Ok(n) => texto::f(texto::missao_arquivos_gravados(), &[&n, &pasta.display()]),
                    Err(e) => texto::f(texto::missao_erro_gravar(), &[&e]),
                });
            }
            if ui.button(texto::missao_levar_seis_sigma()).clicked() {
                let pasta = std::path::PathBuf::from(m.pasta_dados.trim());
                m.aviso_dados = Some(
                    match utsim_ensino_store::seis_sigma::exportar(&pasta, &mc, &aluno, &nome_aluno)
                    {
                        Ok(p) => texto::f(texto::missao_projeto_criado(), &[&p.display()]),
                        Err(e) => texto::f(texto::missao_erro_projeto(), &[&e]),
                    },
                );
            }
        });
        // The apps of the family named by the mission, when installed.
        let apps: Vec<&String> = missao
            .analisar_em
            .iter()
            .filter(|a| app.apps_analise.contains(a))
            .collect();
        if !apps.is_empty() {
            ui.horizontal(|ui| {
                for produto in apps {
                    let rotulo = match produto.as_str() {
                        "estatistica" => texto::missao_analisar_estatistica(),
                        _ => texto::missao_analisar_qualidade(),
                    };
                    if ui
                        .button(rotulo)
                        .on_hover_text(texto::missao_analisar_dica())
                        .clicked()
                    {
                        let dir = app.perfil.dir.join("dados");
                        m.aviso_dados = Some(
                            match utsim_ensino_store::analise::analisar(produto, &dir, &mc, &aluno)
                            {
                                Ok(arqs) => texto::f(
                                    texto::missao_dados_abertos(),
                                    &[
                                        &arqs.len(),
                                        &arqs
                                            .first()
                                            .and_then(|p| p.parent())
                                            .map(|p| p.display().to_string())
                                            .unwrap_or_default(),
                                    ],
                                ),
                                Err(e) => texto::f(texto::missao_erro_gravar(), &[&e]),
                            },
                        );
                    }
                }
            });
        }
        if let Some(a) = &m.aviso_dados {
            ui.label(a);
        }
        ui.add_space(6.0);
    }

    if !missao.previsao.is_empty() {
        // Questions about the sample the student timed are no predictions: they are
        // answered from the table, and a sample other than the graded one opens them
        // again (the answers the result showed are those of the old sample).
        let so_amostra = missao
            .previsao
            .iter()
            .all(|p| matches!(p, Previsao::Amostra { .. }));
        let amostra_nova = missao.cronometro_avaliado().is_some()
            && m.cronometro.as_ref().is_some_and(|c| !c.ja_avaliada());
        if so_amostra {
            secao(ui, texto::cron_perguntas());
            ui.label(RichText::new(texto::cron_perguntas_texto()).weak());
        } else {
            secao(ui, texto::missao_previsao());
            ui.label(RichText::new(texto::prever_antes()).weak());
        }
        let travada = m.previsao_travada;
        confirmar_previsao = tem_previa && !travada;
        for p in &missao.previsao {
            ui.label(p.pergunta());
            let aberta = !travada || (matches!(p, Previsao::Amostra { .. }) && amostra_nova);
            ui.add_enabled_ui(aberta, |ui| match p {
                Previsao::Escolha { id, opcoes, .. } => {
                    let atual = match m.tentativa.previsoes.get(id) {
                        Some(RespostaPrevisao::Escolha(i)) => Some(*i),
                        _ => None,
                    };
                    let rotulos: Vec<&str> = opcoes.iter().map(|o| o.rotulo.as_str()).collect();
                    em_linha_ou_coluna(ui, &rotulos, |ui| {
                        for (i, o) in opcoes.iter().enumerate() {
                            if ui.radio(atual == Some(i), &o.rotulo).clicked() {
                                m.tentativa
                                    .previsoes
                                    .insert(id.clone(), RespostaPrevisao::Escolha(i));
                            }
                        }
                    });
                }
                Previsao::Dados {
                    id,
                    conjunto,
                    questao,
                    unidade,
                    ..
                } if questao.e_escolha() => {
                    let opcoes = missao
                        .conjunto(conjunto)
                        .map(|c| questao.opcoes(c))
                        .unwrap_or_default();
                    let atual = match m.tentativa.previsoes.get(id) {
                        Some(RespostaPrevisao::Escolha(i)) => Some(*i),
                        _ => None,
                    };
                    ui.horizontal_wrapped(|ui| {
                        for (i, o) in opcoes.iter().enumerate() {
                            if ui.radio(atual == Some(i), o).clicked() {
                                m.tentativa
                                    .previsoes
                                    .insert(id.clone(), RespostaPrevisao::Escolha(i));
                            }
                        }
                        let _ = unidade;
                    });
                }
                Previsao::Valor { id, unidade, .. }
                | Previsao::Calculo { id, unidade, .. }
                | Previsao::Amostra { id, unidade, .. }
                | Previsao::Dados { id, unidade, .. } => {
                    ui.horizontal(|ui| {
                        let txt = m.previsao_texto.entry(id.clone()).or_default();
                        if ui.text_edit_singleline(txt).changed() {
                            match txt.trim().replace(',', ".").parse::<f64>() {
                                Ok(x) if x.is_finite() => {
                                    m.tentativa
                                        .previsoes
                                        .insert(id.clone(), RespostaPrevisao::Valor(x));
                                }
                                _ => {
                                    m.tentativa.previsoes.remove(id);
                                }
                            }
                        }
                        ui.label(unidade);
                    });
                }
            });
        }
        if prova.is_none() && m.pacote.pacote.interacao.apostas && !so_amostra {
            // How sure: no points, locked with the predictions.
            ui.horizontal_wrapped(|ui| {
                ui.label(texto::confianca_pergunta())
                    .on_hover_text(texto::confianca_dica());
                ui.add_enabled_ui(!travada, |ui| {
                    for (nivel, rotulo) in [
                        (1u8, texto::confianca_1()),
                        (2, texto::confianca_2()),
                        (3, texto::confianca_3()),
                    ] {
                        let marcada = m.tentativa.confianca == Some(nivel);
                        if ui.selectable_label(marcada, rotulo).clicked() {
                            m.tentativa.confianca = (!marcada).then_some(nivel);
                        }
                    }
                });
            });
        }
        ui.add_space(6.0);
    }

    if confirmar_previsao {
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    m.previsoes_completas(),
                    egui::Button::new(texto::previa_confirmar()),
                )
                .on_hover_text(texto::previa_confirmar_dica())
                .clicked()
            {
                m.previsao_travada = true;
                confirmada = Some((m.tentativa.previsoes.clone(), m.tentativa.confianca));
            }
            ui.label(RichText::new(texto::previa_confirme()).weak());
        });
        ui.add_space(6.0);
    }

    decisoes(ui, m, missao);

    if tem_previa {
        secao(ui, texto::previa_titulo());
        let oficial = m.resultado.clone().filter(|_| {
            m.decisoes_oficial.as_ref() == Some(&missao.completar(&m.tentativa.decisoes))
        });
        crate::previa::secao(ui, m, &aluno, executor.as_ref(), oficial.as_ref());
        ui.add_space(6.0);
    }

    if missao.modelagem.is_some() {
        secao(ui, texto::missao_seu_modelo());
        ui.label(RichText::new(texto::missao_modelo_texto()).weak());
        ui.horizontal(|ui| {
            ui.label(texto::missao_arquivo_ron());
            crate::abertura::campo(
                ui,
                &mut m.caminho_modelo,
                seletor::Tipo::Salvar,
                texto::sel_gravar_modelo(),
                &[seletor::RON],
                360.0,
            );
            if ui.button(texto::missao_gravar_modelo_inicial()).clicked() {
                let r = ron::ser::to_string_pretty(
                    &mc.modelo,
                    ron::ser::PrettyConfig::default().struct_names(true),
                )
                .map_err(|e| e.to_string())
                .and_then(|t| {
                    std::fs::write(m.caminho_modelo.trim(), t).map_err(|e| e.to_string())
                });
                m.aviso_modelo = Some(match r {
                    Ok(()) => texto::f(
                        texto::missao_modelo_inicial_gravado(),
                        &[&m.caminho_modelo.trim()],
                    ),
                    Err(e) => texto::f(texto::missao_erro_gravar(), &[&e]),
                });
            }
            if ui.button(texto::missao_ler_modelo()).clicked() {
                match std::fs::read_to_string(m.caminho_modelo.trim()) {
                    Ok(t) => {
                        m.aviso_modelo =
                            Some(texto::f(texto::missao_modelo_lido(), &[&t.lines().count()]));
                        m.estrutura = Some(estrutura_do_modelo(&mc, &t));
                        m.tentativa.modelo = Some(t);
                    }
                    Err(e) => m.aviso_modelo = Some(texto::f(texto::missao_erro_ler(), &[&e])),
                }
            }
        });
        if let Some(a) = &m.aviso_modelo {
            ui.label(a);
        } else if m.tentativa.modelo.is_none() {
            ui.label(RichText::new(texto::missao_nenhum_modelo()).weak());
        }
        // The structure, right when the file is read: what the model has and what it
        // lacks shows before a run is spent (not in an exam).
        if prova.is_none() {
            match &m.estrutura {
                Some(Ok(v)) if !v.is_empty() => {
                    ui.label(RichText::new(texto::modelo_estrutura()).strong());
                    for (rotulo, ok, detalhe) in v {
                        let (marca, cor) = if *ok {
                            (texto::missao_criterio_ok(), VERDE)
                        } else {
                            (texto::missao_criterio_falta(), VERMELHO)
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(cor, format!("{marca}: {rotulo}"));
                            ui.label(RichText::new(detalhe).weak());
                        });
                    }
                }
                Some(Err(e)) => {
                    ui.colored_label(VERMELHO, e);
                }
                _ => {}
            }
        }
        ui.add_space(6.0);
    }

    if !missao.justificativa.is_empty() {
        secao(ui, texto::missao_justificativa());
        for (qi, q) in missao.justificativa.iter().enumerate() {
            ui.label(&q.pergunta);
            em_linha_ou_coluna(ui, &q.opcoes, |ui| {
                for (i, o) in q.opcoes.iter().enumerate() {
                    let sel = m.tentativa.justificativas.get(qi).copied().flatten() == Some(i);
                    if ui.radio(sel, o).clicked() {
                        if m.tentativa.justificativas.len() <= qi {
                            m.tentativa.justificativas.resize(qi + 1, None);
                        }
                        m.tentativa.justificativas[qi] = Some(i);
                    }
                }
            });
        }
        ui.add_space(6.0);
    }

    if !missao.dicas.is_empty() && prova.is_none() {
        // The second hint has something to point at on the scene.
        let aponta = m.pacote.pacote.interacao.dicas_na_cena
            && alvo_na_cena(&mc, &m.tentativa.decisoes).is_some();
        ui.collapsing(texto::missao_dicas(), |ui| {
            let pesos = &m.pacote.pacote.pesos;
            for (i, d) in missao.dicas.iter().enumerate() {
                let nivel = i as u8 + 1;
                if m.tentativa.dicas >= nivel {
                    ui.label(format!("{nivel}. {d}"));
                    if nivel == 2 && aponta {
                        ui.checkbox(&mut m.dica_na_cena, texto::dica_na_cena());
                    }
                } else {
                    let desc = pesos.dicas[i];
                    let rot = if desc > 0.0 {
                        texto::f(texto::missao_ver_dica_desconto(), &[&nivel, &desc])
                    } else {
                        texto::f(texto::missao_ver_dica(), &[&nivel])
                    };
                    if ui.button(rot).clicked() {
                        m.tentativa.dicas = nivel;
                    }
                    break;
                }
            }
        });
    }

    ui.separator();
    // An exam: inside the window and the time, and up to the runs allowed.
    let bloqueio = prova.as_ref().and_then(|(pr, aberta)| {
        pr.pode_rodar(agora, *aberta).err().or_else(|| {
            (m.rodadas >= pr.tentativas)
                .then(|| texto::f(texto::missao_rodadas_usadas(), &[&pr.tentativas]))
        })
    });
    if let Some((pr, aberta)) = &prova {
        ui.colored_label(AMARELO, crate::texto_prova(pr, *aberta, agora));
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(20));
    }
    if let Some(b) = &bloqueio {
        ui.colored_label(VERMELHO, texto::f(texto::missao_simular_bloqueado(), &[b]));
    }
    // The bet on the direction: from the second graded run on, with other decisions than
    // those of the last one. No points; it keeps the student predicting in every run.
    if prova.is_none()
        && m.pacote.pacote.interacao.apostas
        && let (Some(mt), Some(ultimo)) = (&principal, trilha.last())
        && missao.completar(&ultimo.decisoes) != missao.completar(&m.tentativa.decisoes)
    {
        ui.horizontal_wrapped(|ui| {
            ui.label(texto::f(texto::aposta_pergunta(), &[&mt.rotulo]))
                .on_hover_text(texto::aposta_dica());
            for (a, rotulo) in [
                (Aposta::Melhora, texto::aposta_melhora()),
                (Aposta::Igual, texto::aposta_igual()),
                (Aposta::Piora, texto::aposta_piora()),
            ] {
                let marcada = m.tentativa.aposta == Some(a);
                if ui.selectable_label(marcada, rotulo).clicked() {
                    m.tentativa.aposta = (!marcada).then_some(a);
                }
            }
        });
    } else {
        m.tentativa.aposta = None;
    }
    // A sample to grade needs the readings the mission asks for.
    let falta_amostra = missao.cronometro_avaliado().and_then(|c| {
        let n = m.cronometro.as_ref().map_or(0, |x| x.amostra.n());
        (crate::cronometro::tem(m) && n < c.minimo).then_some(c.minimo)
    });
    ui.horizontal(|ui| {
        let pode = m.trabalho.is_none()
            && m.previsoes_completas()
            && bloqueio.is_none()
            && falta_amostra.is_none();
        if ui
            .add_enabled(
                pode,
                egui::Button::new(
                    RichText::new(texto::simular())
                        .size(16.0)
                        .strong()
                        .color(Color32::WHITE),
                )
                .fill(crate::ROXO)
                .min_size(egui::vec2(120.0, 32.0)),
            )
            .clicked()
        {
            m.simular(aluno.clone(), executor.as_ref(), Some(ctx.clone()));
        }
        if let Some(minimo) = falta_amostra {
            ui.label(
                RichText::new(texto::f_literal(
                    texto::cron_falta_amostra(),
                    &[&minimo.to_string()],
                ))
                .weak(),
            );
        } else if !m.previsoes_completas() {
            ui.label(RichText::new(texto::missao_responda_previsoes()).weak());
        }
        if let Some((pr, _)) = &prova {
            ui.label(texto::f(
                texto::missao_rodadas_de(),
                &[&m.rodadas, &pr.tentativas],
            ));
        } else if let Some(o) = missao.rodadas.orcamento {
            ui.label(texto::f(
                texto::missao_rodadas_sem_desconto(),
                &[&m.rodadas, &o],
            ));
        } else {
            ui.label(texto::f(texto::missao_rodadas_feitas(), &[&m.rodadas]));
        }
        if let Some(t) = &m.trabalho {
            ui.add(
                egui::ProgressBar::new(t.fracao())
                    .desired_width(160.0)
                    .show_percentage(),
            );
            if ui.button(texto::cancelar()).clicked() {
                t.cancelar.store(true, Ordering::Relaxed);
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
    });
    if let Some(e) = &m.erro {
        ui.colored_label(VERMELHO, e);
    }
    if let Some(r) = m.resultado.clone() {
        ui.separator();
        if std::mem::take(&mut m.rolar_resultado) {
            ui.scroll_to_cursor(Some(egui::Align::TOP));
        }
        // An automatic hint about an object of the scene can be shown there.
        let decisoes = m.tentativa.decisoes.clone();
        let mostra = m.pacote.pacote.interacao.dicas_na_cena;
        let na_cena = |objeto: &str| {
            mostra
                && mc.cena.as_ref().is_some_and(|cc| {
                    cc.ancoras
                        .nos
                        .contains_key(&utsim_ensino_core::cena::Cena::ancora_de_objeto(
                            missao, objeto, &decisoes,
                        ))
                })
        };
        let ver = resultado(
            ui,
            &r,
            missao,
            prova.is_some(),
            &m.tentativa.previsoes,
            &trilha,
            &na_cena,
        );
        if let Some(objeto) = ver {
            if let Some(a) = m.animacao.as_mut() {
                levar_ao_objeto(a, &objeto);
            }
            m.foco = Some((objeto, ui.input(|i| i.time) + 6.0));
        }
        // The medals of the mission, and the next one to go for.
        if prova.is_none() {
            crate::mapa::medalhas_da_missao(ui, &medalhas, convite);
        }
        // Solved: the next step right under the grade, not after the animation.
        if prova.is_none() && r.resolvida {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if proxima
                    && ui
                        .add(
                            egui::Button::new(
                                RichText::new(texto::missao_proxima())
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(crate::ROXO),
                        )
                        .clicked()
                {
                    seguir = Some(true);
                }
                if ui.button(texto::missao_caixa_areia()).clicked() {
                    seguir = Some(false);
                }
            });
        }
    }
    if prova.is_none()
        && trilha.len() >= 2
        && let Some(mt) = &principal
    {
        ui.separator();
        secao(ui, texto::trilha_titulo());
        if let Some(d) = crate::trilha::mostrar(ui, missao, mt, &trilha) {
            m.tentativa.decisoes = missao.completar(&d);
        }
    }
    if let (Some(g), Some(a)) = (m.grafico.as_mut(), m.animacao.as_mut()) {
        ui.separator();
        secao(ui, texto::grafico_titulo());
        g.mostrar(ui, a);
    }
    if let Some(a) = m.animacao.as_mut() {
        ui.separator();
        if m.cena_viva {
            // The replay plays on the stage; the scheme stays one click away (and open
            // when the stage scrolls with the page, out of sight after a run).
            egui::CollapsingHeader::new(texto::missao_esquema())
                .default_open(!fixo)
                .show(ui, |ui| a.esquema(ui));
        } else {
            secao(ui, texto::missao_sua_fabrica());
            a.mostrar(ui);
        }
    }
    if app.cliente_3d && m.animacao.is_some() {
        ui.horizontal(|ui| {
            if ui.button(texto::missao_ver_3d()).clicked() {
                let dir = app.perfil.dir.join("3d");
                // The client opens in its own window; only a failure is said here.
                m.erro = utsim_ensino_store::tres_d::abrir_em_3d(
                    &dir,
                    &mc,
                    &aluno,
                    &m.tentativa.decisoes,
                )
                .err()
                .map(|e| texto::f(texto::missao_erro_3d(), &[&e]));
            }
            // Out of an exam: the model goes on in the full simulator.
            if prova.is_none()
                && ui
                    .button(texto::missao_levar_utsim())
                    .on_hover_text(texto::missao_levar_utsim_dica())
                    .clicked()
            {
                let dir = app.perfil.dir.join("modelos");
                match utsim_ensino_store::tres_d::levar_para_utsim(
                    &dir,
                    &mc,
                    &aluno,
                    &m.tentativa.decisoes,
                ) {
                    Ok(p) => {
                        app.mensagem =
                            Some(texto::f(texto::missao_levado_utsim(), &[&p.display()]));
                    }
                    Err(e) => m.erro = Some(texto::f(texto::missao_erro_3d(), &[&e])),
                }
            }
        });
    }
    // The 3D error is told by the start of its text, in the language now.
    let prefixo_3d = texto::f(texto::missao_erro_3d(), &[&""]);
    if let Some(e) = m
        .erro
        .as_ref()
        .filter(|e| e.starts_with(prefixo_3d.as_str()))
    {
        ui.colored_label(VERMELHO, e);
    }
    if let Some((previsoes, confianca)) = confirmada {
        app.progresso
            .confirmar_previsao(&missao.id, &previsoes, confianca);
        let id_pacote = app
            .missao
            .as_ref()
            .map(|m| m.pacote.pacote.id.clone())
            .unwrap_or_default();
        if let Err(e) = app.perfil.salvar_progresso(&id_pacote, &app.progresso) {
            app.mensagem = Some(texto::f(texto::missao_erro_salvar_progresso(), &[&e]));
        }
    }
    let Some(i) = app.missao.as_ref().map(|m| m.indice) else {
        return;
    };
    match seguir {
        Some(true) => app.abrir_missao(i + 1),
        Some(false) => app.abrir_areia(i),
        None => {}
    }
}

fn resultado(
    ui: &mut Ui,
    r: &Resultado,
    missao: &utsim_ensino_core::missao::Missao,
    prova: bool,
    previsoes: &BTreeMap<String, RespostaPrevisao>,
    trilha: &[utsim_ensino_core::progresso::Passo],
    na_cena: &dyn Fn(&str) -> bool,
) -> Option<String> {
    if prova {
        // No grade in an exam: the indicators only (the goals are in the statement).
        ui.label(RichText::new(texto::missao_resultado_rodada()).strong());
        ui.label(RichText::new(texto::missao_nota_professor()).weak());
        tabela_metricas(ui, r, false);
        return None;
    }
    let estrelas = format!(
        "{}{}",
        "★".repeat(r.estrelas as usize),
        "☆".repeat(3 - r.estrelas.min(3) as usize)
    );
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(texto::f(texto::missao_nota(), &[&fmt_num(r.nota, 1)]))
                .size(22.0)
                .strong(),
        );
        ui.label(RichText::new(estrelas).size(22.0));
        if r.resolvida {
            ui.colored_label(VERDE, texto::missao_resolvida());
        } else {
            ui.colored_label(VERMELHO, texto::missao_nao_resolvida());
        }
        if r.selo {
            ui.colored_label(AMARELO, texto::missao_selo());
        }
    });
    if let Some(p) = &r.portao {
        ui.colored_label(VERMELHO, texto::f(texto::missao_restricao_violada(), &[p]));
    }
    match utsim_ensino_core::nota::mais_longe(r) {
        Some(utsim_ensino_core::nota::MaisLonge::Metrica { rotulo, falta }) => {
            ui.colored_label(
                VERMELHO,
                texto::f_literal(
                    texto::missao_mais_longe(),
                    &[rotulo.as_str(), falta.as_str()],
                ),
            );
        }
        Some(utsim_ensino_core::nota::MaisLonge::Criterio { rotulo }) => {
            ui.colored_label(
                VERMELHO,
                texto::f_literal(texto::missao_criterio_primeiro(), &[rotulo.as_str()]),
            );
        }
        None => {}
    }
    tabela_metricas(ui, r, true);
    if let Some(a) = &r.amostra {
        let unidade = missao.animacao.unidade.clone().unwrap_or_default();
        crate::cronometro::resultado(ui, a, &unidade, r.resolvida);
    }
    ui.label(texto::f(
        texto::missao_pontos(),
        &[
            &fmt_num(r.pontos_desempenho, 1),
            &fmt_num(r.pontos_previsao, 1),
            &fmt_num(r.pontos_justificativa, 1),
            &fmt_num(r.pontos_possiveis, 0),
            &fmt_num(r.desconto_dicas, 0),
            &fmt_num(r.desconto_rodadas, 0),
        ],
    ));
    // The bet of this run, and the count of the bets of the mission.
    if let Some(passo) = trilha.last()
        && let (Some(a), Some(d)) = (passo.aposta, passo.direcao)
    {
        let aposta = match a {
            Aposta::Melhora => texto::aposta_melhora(),
            Aposta::Igual => texto::aposta_igual(),
            Aposta::Piora => texto::aposta_piora(),
        };
        let direcao = match d {
            Direcao::Melhorou => texto::direcao_melhorou(),
            Direcao::Igual => texto::direcao_igual(),
            Direcao::Piorou => texto::direcao_piorou(),
        };
        if a.certa(d) {
            ui.colored_label(
                VERDE,
                texto::f(texto::aposta_resultado_certa(), &[&aposta, &direcao]),
            );
        } else {
            ui.colored_label(
                VERMELHO,
                texto::f(texto::aposta_resultado_errada(), &[&aposta, &direcao]),
            );
        }
    }
    let (certas, feitas) = trilha
        .iter()
        .fold((0, 0), |(c, f), p| match (p.aposta, p.direcao) {
            (Some(a), Some(d)) => (c + u32::from(a.certa(d)), f + 1),
            _ => (c, f),
        });
    if feitas >= 2 {
        ui.label(texto::f(texto::aposta_placar(), &[&certas, &feitas]));
    }
    resto_do_resultado(ui, r, missao, previsoes, na_cena)
}

/// The indicators of a run, with the situation against the goal when `situacao`.
pub(crate) fn tabela_metricas(ui: &mut Ui, r: &Resultado, situacao: bool) {
    if !r.metricas.is_empty() {
        egui::Grid::new("metricas").striped(true).show(ui, |ui| {
            ui.label(RichText::new(texto::missao_indicador()).strong());
            ui.label(RichText::new(texto::missao_estado_inicial()).strong());
            ui.label(RichText::new(texto::missao_sua_tentativa()).strong());
            ui.label(RichText::new(texto::missao_meta()).strong());
            if situacao {
                ui.label(RichText::new(texto::missao_situacao()).strong());
            }
            ui.end_row();
            for m in &r.metricas {
                let f = |i: &Intervalo| {
                    format!(
                        "{} ± {} {}",
                        fmt_num(i.media, m.casas),
                        fmt_num(i.meia_largura, m.casas),
                        m.unidade
                    )
                };
                ui.label(&m.rotulo);
                ui.label(f(&m.base));
                ui.label(f(&m.aluno));
                let sinal = match m.objetivo {
                    utsim_ensino_core::missao::Objetivo::Menor => "≤",
                    utsim_ensino_core::missao::Objetivo::Maior => "≥",
                };
                ui.label(m.meta.map_or_else(
                    || "-".into(),
                    |v| format!("{sinal} {}", fmt_num(v, m.casas)),
                ));
                if situacao {
                    let (t, c) = situacao_texto(m.situacao);
                    ui.colored_label(c, t);
                }
                ui.end_row();
            }
        });
    }
}

fn resto_do_resultado(
    ui: &mut Ui,
    r: &Resultado,
    missao: &utsim_ensino_core::missao::Missao,
    previsoes: &BTreeMap<String, RespostaPrevisao>,
    na_cena: &dyn Fn(&str) -> bool,
) -> Option<String> {
    for (p, q) in r.previsoes.iter().zip(&missao.previsao) {
        if p.certa {
            ui.colored_label(
                VERDE,
                texto::f(
                    texto::missao_previsao_certa(),
                    &[&q.pergunta(), &p.esperado],
                ),
            );
        } else {
            ui.colored_label(
                VERMELHO,
                texto::f(
                    texto::missao_previsao_errada(),
                    &[&q.pergunta(), &p.esperado],
                ),
            );
        }
        // A number: the answer beside the right value and the band of accepted answers.
        // (No ruler for a question about a sample that was not there.)
        if let Some(RespostaPrevisao::Valor(x)) = previsoes.get(q.id())
            && p.esperado_numero.is_finite()
        {
            let unidade = match q {
                Previsao::Valor { unidade, .. }
                | Previsao::Calculo { unidade, .. }
                | Previsao::Amostra { unidade, .. }
                | Previsao::Dados { unidade, .. } => unidade.as_str(),
                Previsao::Escolha { .. } => "",
            };
            crate::trilha::regua(ui, Some(*x), p.esperado_numero, p.faixa, unidade);
        }
    }
    if !missao.justificativa.is_empty() {
        ui.label(texto::f(
            texto::missao_justificativa_certas(),
            &[&r.justificativas_certas, &missao.justificativa.len()],
        ));
    }
    if !r.criterios.is_empty() {
        ui.label(RichText::new(texto::missao_criterios()).strong());
        for k in &r.criterios {
            let (marca, cor) = if k.ok {
                (texto::missao_criterio_ok(), VERDE)
            } else {
                (texto::missao_criterio_falta(), VERMELHO)
            };
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(cor, format!("{marca}: {}", k.rotulo));
                ui.label(RichText::new(&k.detalhe).weak());
            });
        }
    }
    o_que_aconteceu(ui, r, na_cena)
}

/// What happened in the run, each line with a way to see it on the scene when it is about
/// an object of the picture: the object lights up, and the playback goes to the instant
/// its queue is the longest. Answers the object to show.
pub(crate) fn o_que_aconteceu(
    ui: &mut Ui,
    r: &Resultado,
    na_cena: &dyn Fn(&str) -> bool,
) -> Option<String> {
    let mut ver = None;
    if !r.dicas_automaticas.is_empty() {
        ui.label(RichText::new(texto::missao_o_que_aconteceu()).strong());
        for (i, d) in r.dicas_automaticas.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("• {d}"));
                if let Some(Some(objeto)) = r.dicas_objetos.get(i)
                    && na_cena(objeto)
                    && ui.small_button(texto::aconteceu_ver()).clicked()
                {
                    ver = Some(objeto.clone());
                }
            });
        }
    }
    ver
}

/// The sandbox: two scenarios side by side, paired difference with interval.
pub struct EstadoAreia {
    pub pacote: Arc<PacoteCarregado>,
    pub indice: usize,
    pub a: Decisoes,
    pub b: Decisoes,
    pub trabalho: Option<Trabalho<Result<Vec<Cenario>, String>>>,
    pub resultado: Option<Vec<Cenario>>,
    pub erro: Option<String>,
    pub caminho_ron: String,
}

impl EstadoAreia {
    pub fn new(pacote: Arc<PacoteCarregado>, indice: usize) -> EstadoAreia {
        let m = &pacote.missoes[indice].missao;
        EstadoAreia {
            a: m.decisoes_iniciais(),
            b: m.decisoes_iniciais(),
            indice,
            trabalho: None,
            resultado: None,
            erro: None,
            caminho_ron: String::new(),
            pacote,
        }
    }

    /// Takes the comparison that finished. Returns whether one arrived with a result.
    pub fn receber(&mut self) -> bool {
        let Some(r) = self.trabalho.as_ref().and_then(|t| t.rx.try_recv().ok()) else {
            return false;
        };
        self.trabalho = None;
        match r {
            Ok(v) => {
                self.resultado = Some(v);
                true
            }
            Err(e) => {
                self.erro = Some(e);
                false
            }
        }
    }

    pub fn comparar(
        &mut self,
        aluno: String,
        executor: &dyn crate::Executor,
        ctx: Option<egui::Context>,
    ) {
        let pacote = self.pacote.clone();
        let i = self.indice;
        let lista = vec![self.a.clone(), self.b.clone()];
        self.erro = None;
        self.trabalho = Some(Trabalho::iniciar(executor, ctx, move |prog| {
            rodar(&pacote.missoes[i], &aluno, &lista, prog).map_err(|e| e.to_string())
        }));
    }
}

pub fn tela_areia(app: &mut App, ui: &mut Ui) {
    let aluno = app.aluno();
    let ctx = ui.ctx().clone();
    let executor = app.executor.clone();
    let Some(s) = app.areia.as_mut() else {
        app.tela = Tela::Mapa;
        return;
    };
    let mc = s.pacote.missoes[s.indice].clone();
    let missao = &mc.missao;
    if ui.button(texto::missao_campanha()).clicked() {
        app.tela = Tela::Mapa;
        return;
    }
    ui.heading(texto::f(texto::missao_areia_titulo(), &[&missao.titulo]));
    ui.label(texto::areia_texto());
    ui.columns(2, |cols| {
        for (k, (nome, d)) in [
            (texto::missao_cenario_a(), &mut s.a),
            (texto::missao_cenario_b(), &mut s.b),
        ]
        .into_iter()
        .enumerate()
        {
            let ui = &mut cols[k];
            ui.label(RichText::new(nome).strong());
            for a in &missao.alavancas {
                let v = d.entry(a.id().to_string()).or_insert(a.inicial());
                alavanca(ui, a, v, &format!("{nome}{}", a.id()));
            }
            ui.label(texto::f(
                texto::missao_custo_curto(),
                &[&dinheiro(missao.custo(d))],
            ));
        }
    });
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                s.trabalho.is_none(),
                egui::Button::new(texto::missao_comparar()),
            )
            .clicked()
        {
            s.comparar(aluno.clone(), executor.as_ref(), Some(ctx.clone()));
        }
        if let Some(t) = &s.trabalho {
            ui.add(egui::ProgressBar::new(t.fracao()).desired_width(160.0));
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
    });
    if let Some(e) = &s.erro {
        ui.colored_label(VERMELHO, e);
    }
    if let Some(v) = &s.resultado {
        egui::Grid::new("areia").striped(true).show(ui, |ui| {
            for h in [
                texto::missao_indicador(),
                texto::missao_coluna_a(),
                texto::missao_coluna_b(),
                texto::missao_diferenca_pareada(),
                "",
            ] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for m in &missao.metricas {
                let (Ok(xa), Ok(xb)) = (
                    valor_metrica(missao, m, &v[0]),
                    valor_metrica(missao, m, &v[1]),
                ) else {
                    continue;
                };
                let (ia, ib) = (Intervalo::de(&xa), Intervalo::de(&xb));
                let d = paired_difference(&xb, &xa);
                let hw = if d.half_width.is_nan() {
                    0.0
                } else {
                    d.half_width
                };
                ui.label(&m.rotulo);
                ui.label(format!(
                    "{} ± {}",
                    fmt_num(ia.media, m.casas),
                    fmt_num(ia.meia_largura, m.casas)
                ));
                ui.label(format!(
                    "{} ± {}",
                    fmt_num(ib.media, m.casas),
                    fmt_num(ib.meia_largura, m.casas)
                ));
                ui.label(format!(
                    "{} ± {}",
                    fmt_num(d.mean, m.casas),
                    fmt_num(hw, m.casas)
                ));
                ui.label(if is_significant(&d) {
                    texto::missao_diferenca_significativa()
                } else {
                    texto::missao_empate()
                });
                ui.end_row();
            }
        });
    }
    ui.separator();
    ui.label(texto::missao_levar_cenario());
    ui.horizontal(|ui| {
        crate::abertura::campo(
            ui,
            &mut s.caminho_ron,
            seletor::Tipo::Salvar,
            texto::sel_gravar_modelo(),
            &[seletor::RON],
            360.0,
        );
        if ui.button(texto::missao_gravar_ron()).clicked() {
            let r = modelo_da_tentativa(&mc, &aluno, &s.a)
                .map_err(|e| e.to_string())
                .and_then(|m| {
                    ron::ser::to_string_pretty(
                        &m,
                        ron::ser::PrettyConfig::default().struct_names(true),
                    )
                    .map_err(|e| e.to_string())
                })
                .and_then(|t| std::fs::write(s.caminho_ron.trim(), t).map_err(|e| e.to_string()));
            app.mensagem = Some(match r {
                Ok(()) => texto::f(texto::missao_modelo_gravado(), &[&s.caminho_ron.trim()]),
                Err(e) => texto::f(texto::missao_erro_gravar(), &[&e]),
            });
        }
    });
}

/// Options side by side when they are short, one under the other when long: a long label at
/// the end of a row would wrap into a column one word wide.
fn em_linha_ou_coluna<S: AsRef<str>>(ui: &mut Ui, rotulos: &[S], conteudo: impl FnOnce(&mut Ui)) {
    let total: usize = rotulos.iter().map(|r| r.as_ref().chars().count() + 6).sum();
    // About 7 points a character in the body font.
    if total as f32 * 7.0 <= ui.available_width() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            conteudo(ui)
        });
    } else {
        ui.vertical(conteudo);
    }
}
