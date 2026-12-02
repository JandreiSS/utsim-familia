//! The stopwatch on the scene (ED8): while the observation of the station plays on the
//! picture of the mission, the student marks the start and the end of each cycle (a
//! button, or the space bar). The readings fill a table; under it, the mean, the standard
//! deviation and the cycles that should be timed. "Check against the model" sets each
//! reading beside the true cycle: the reading error of the student and the sampling error
//! of a small sample, apart.
//!
//! The observation is one replication of the initial state (`motor::observacao`), run in
//! the background when the mission opens; it is the replay of the scene of the mission,
//! with the usual controls. The sample and the cycles are `utsim_ensino_core::cronometro`.
//!
//! In a mission that grades the sample (`vale_nota`), the sample goes in the attempt of
//! each graded run. Its numbers are the answers of the mission, so the screen shows only
//! the table until the run; after it, the numbers and the true times of that sample. A
//! different sample opens the questions again.
//!
//! Not in an exam and not in class mode.

use egui::{Align2, Color32, FontId, Key, RichText, Sense, Stroke, TextStyle, Ui, pos2, vec2};
use utsim_ensino_core::cronometro::{Amostra, Ciclo, Conferencia, ciclos, conferir};
use utsim_ensino_core::missao::Missao;
use utsim_ensino_core::motor::{modelo_da_tentativa, observacao};
use utsim_ensino_core::nota::fmt_num;
use utsim_model::replay::Replay;

use crate::grafico::cor_da_serie;
use crate::missao::{AMARELO, EstadoMissao, Trabalho, VERDE, VERMELHO, secao};
use crate::vista2d::Animacao;
use crate::{ROXO, texto};

/// The fill of the button while a cycle is being timed.
const PARAR: Color32 = Color32::from_rgb(0xB8, 0x3A, 0x30);
/// The rows of the table in sight (the others scroll).
const LINHAS: f32 = 8.0;

/// The observation as it comes from the background: the recording and the model that ran.
type Observacao = Result<(Replay, Option<utsim_model::Model>), String>;

/// What a click on the stopwatch did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marca {
    /// The start of a cycle.
    Inicio,
    /// The end of the cycle: one more reading.
    Leitura,
    /// Nothing (the sample is full, or the end would come before the start).
    Nada,
}

/// The stopwatch of the open mission.
#[derive(Default)]
pub struct EstadoCronometro {
    /// The readings of the student.
    pub amostra: Amostra,
    /// The start of the cycle being timed.
    pub aberta: Option<f64>,
    /// The true cycles of the observation.
    pub ciclos: Vec<Ciclo>,
    /// The student asked for the sample against the model.
    pub conferida: bool,
    /// The observation on its way.
    pub trabalho: Option<Trabalho<Observacao>>,
    pub erro: Option<String>,
    /// The observation is the replay of the scene.
    pub pronto: bool,
    /// The sample of the last graded run, in a mission that grades it.
    pub avaliada: Option<Amostra>,
    /// What happened copying the sample or taking it to another app.
    pub aviso: Option<String>,
}

impl EstadoCronometro {
    /// A click at instant `t` of the observation: the start of a cycle or, with one being
    /// timed, its end.
    pub fn marcar(&mut self, t: f64) -> Marca {
        match self.aberta {
            None => {
                self.aberta = Some(t);
                Marca::Inicio
            }
            Some(inicio) => {
                if self.amostra.marcar(inicio, t) {
                    self.aberta = None;
                    Marca::Leitura
                } else {
                    Marca::Nada
                }
            }
        }
    }

    /// Drops the cycle being timed.
    pub fn descartar(&mut self) {
        self.aberta = None;
    }

    pub fn apagar_ultima(&mut self) {
        self.amostra.leituras.pop();
    }

    pub fn limpar(&mut self) {
        self.amostra.leituras.clear();
        self.aberta = None;
        self.conferida = false;
        self.aviso = None;
    }

    /// Whether the sample on the screen is the one of the last graded run (its numbers
    /// and its true times are no secret any more).
    pub fn ja_avaliada(&self) -> bool {
        self.avaliada.as_ref() == Some(&self.amostra)
    }

    /// The sample against the true cycles.
    pub fn conferencia(&self) -> Conferencia {
        conferir(&self.amostra, &self.ciclos)
    }
}

/// Whether the open mission has the stopwatch: the mission says so, and it is neither an
/// exam nor a class.
pub fn tem(m: &EstadoMissao) -> bool {
    m.missao().missao.cronometro.is_some() && m.pacote.pacote.prova.is_none() && !m.aula
}

/// Whether the replay on the scene is the observation of the stopwatch (a graded run
/// does not put its own in its place: the student may be in the middle of a cycle).
pub fn observando(m: &EstadoMissao) -> bool {
    m.animacao.is_some() && m.cronometro.as_ref().is_some_and(|c| c.pronto)
}

/// Every frame of a mission with a stopwatch: runs the observation once, in the
/// background, and puts it on the scene when it arrives.
pub fn quadro(
    m: &mut EstadoMissao,
    aluno: &str,
    executor: &dyn crate::Executor,
    ctx: &egui::Context,
) {
    if !tem(m) {
        return;
    }
    if m.cronometro.is_none() {
        let pacote = m.pacote.clone();
        let (i, aluno) = (m.indice, aluno.to_string());
        // The sample of the last attempt of the journal comes back with the mission.
        let guardada = m.tentativa.amostra.clone();
        m.cronometro = Some(EstadoCronometro {
            amostra: guardada.clone().unwrap_or_default(),
            avaliada: guardada,
            trabalho: Some(Trabalho::iniciar(executor, Some(ctx.clone()), move |_| {
                let mc = &pacote.missoes[i];
                let rep = observacao(mc, &aluno).map_err(|e| e.to_string())?;
                let modelo = modelo_da_tentativa(mc, &aluno, &mc.missao.decisoes_iniciais()).ok();
                Ok((rep, modelo))
            })),
            ..Default::default()
        });
    }
    let Some(c) = m.cronometro.as_mut() else {
        return;
    };
    let Some(r) = c.trabalho.as_ref().and_then(|t| t.rx.try_recv().ok()) else {
        return;
    };
    c.trabalho = None;
    match r {
        Err(e) => c.erro = Some(e),
        Ok((rep, modelo)) => {
            let mc = &m.pacote.missoes[m.indice];
            let objeto = mc
                .missao
                .cronometro
                .as_ref()
                .map(|x| x.objeto.clone())
                .unwrap_or_default();
            c.ciclos = ciclos(&rep, &objeto);
            c.pronto = true;
            let unidade = mc
                .missao
                .animacao
                .unidade
                .clone()
                .unwrap_or_else(|| "min".into());
            let mut anim = Animacao::new(rep, &unidade);
            if let Some(mo) = &modelo {
                anim = anim.com_modelo(mo);
            }
            // The observation starts at its first instant: the first cycle is there to time.
            anim.ir_para(0.0);
            m.cena_viva = crate::cena::viva(mc, &m.tentativa.decisoes, &anim.replay);
            m.decisoes_rodada = m.tentativa.decisoes.clone();
            m.animacao = Some(anim);
        }
    }
}

fn corpo(ui: &Ui) -> f32 {
    TextStyle::Body.resolve(ui.style()).size
}

/// The button of the stopwatch and its display, under the scene of the mission: the
/// student marks without taking the eyes off the station.
pub fn controle_na_cena(ui: &mut Ui, m: &mut EstadoMissao) {
    let minimo = m.missao().missao.cronometro_avaliado().map(|c| c.minimo);
    let EstadoMissao {
        cronometro,
        animacao,
        ..
    } = m;
    if let (Some(c), Some(a)) = (cronometro.as_mut(), animacao.as_ref())
        && c.pronto
    {
        controle(ui, c, a, minimo);
    }
}

/// The button (the space bar does the same), the time of the cycle being timed and how
/// many readings there are (with the `minimo` of a mission that grades the sample).
fn controle(ui: &mut Ui, c: &mut EstadoCronometro, a: &Animacao, minimo: Option<usize>) {
    let t = a.t;
    let acabou = a.t >= a.replay.stop_time;
    // A cycle being timed ends with the observation, or when the student goes back in it.
    if c.aberta.is_some_and(|i| t < i) || (acabou && c.aberta.is_some()) {
        c.descartar();
    }
    let letra = corpo(ui);
    // The space bar marks too: the press itself, not the repeats of a key held down.
    let espaco = !ui.ctx().egui_wants_keyboard_input()
        && ui.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key {
                        key: Key::Space,
                        pressed: true,
                        repeat: false,
                        ..
                    }
                )
            })
        });
    ui.horizontal(|ui| {
        let aberta = c.aberta.is_some();
        let rotulo = if aberta {
            texto::cron_marcar_fim()
        } else {
            texto::cron_marcar_inicio()
        };
        let botao = ui
            .add_enabled(
                !acabou,
                egui::Button::new(
                    RichText::new(rotulo)
                        .size(letra * 1.2)
                        .strong()
                        .color(Color32::WHITE),
                )
                .fill(if aberta { PARAR } else { ROXO })
                .min_size(vec2(letra * 13.0, letra * 2.4)),
            )
            .on_hover_text(texto::cron_espaco());
        if !acabou && (botao.clicked() || (espaco && !botao.has_focus())) {
            c.marcar(t);
        }
        let decorrido = c.aberta.map_or(0.0, |i| t - i);
        ui.label(
            RichText::new(format!("{} {}", fmt_num(decorrido, 1), a.unidade))
                .monospace()
                .size(letra * 1.8)
                .color(if c.aberta.is_some() {
                    ui.visuals().strong_text_color()
                } else {
                    ui.visuals().weak_text_color()
                }),
        );
        if c.aberta.is_some() && ui.button(texto::cron_descartar()).clicked() {
            c.descartar();
        }
        let n = c.amostra.n().to_string();
        let leituras = match minimo {
            Some(k) => texto::f_literal(texto::cron_leituras_de(), &[&n, &k.to_string()]),
            None => texto::f_literal(texto::cron_leituras(), &[&n]),
        };
        ui.label(RichText::new(leituras).weak());
    });
    if acabou {
        ui.colored_label(AMARELO, texto::cron_acabou());
    }
}

/// The table of readings and the sample against the model, with the button of the
/// stopwatch when it is not under the scene (`com_controle`). `analise` is the folder
/// where the sample is written for UTSim Estatística, when that app is installed.
pub fn painel(
    ui: &mut Ui,
    m: &mut EstadoMissao,
    missao: &Missao,
    com_controle: bool,
    analise: Option<&std::path::Path>,
) {
    let Some(cfg) = &missao.cronometro else {
        return;
    };
    let EstadoMissao {
        cronometro,
        animacao,
        ..
    } = m;
    let Some(c) = cronometro.as_mut() else {
        return;
    };
    secao(ui, texto::cron_titulo());
    if let Some(e) = &c.erro {
        ui.colored_label(VERMELHO, e);
        return;
    }
    let Some(a) = animacao.as_ref().filter(|_| c.pronto) else {
        ui.label(RichText::new(texto::cron_preparando()).weak());
        return;
    };
    let unidade = a.unidade.clone();
    let num = |x: f64, casas: u32| {
        format!("{} {unidade}", fmt_num(x, casas))
            .trim()
            .to_string()
    };
    ui.label(RichText::new(texto::f_literal(texto::cron_como(), &[&cfg.objeto])).weak());
    if com_controle {
        controle(ui, c, a, cfg.vale_nota.then_some(cfg.minimo));
    }

    let n = c.amostra.n();
    if n == 0 {
        ui.label(RichText::new(texto::cron_sem_leituras()).weak());
        return;
    }
    // Where the sample is graded, its numbers are the answers of the mission: they show,
    // with the true times, only for the sample of the last graded run.
    let avaliada = c.ja_avaliada();
    let com_numeros = !cfg.vale_nota || avaliada;
    let conferida = if cfg.vale_nota { avaliada } else { c.conferida };
    let conf = conferida.then(|| c.conferencia());
    tabela(ui, &c.amostra, conf.as_ref(), &unidade);

    if com_numeros {
        // What the sample says by itself.
        let media = c.amostra.media().unwrap_or(0.0);
        match c.amostra.desvio() {
            Some(s) => ui.label(texto::f_literal(
                texto::cron_resumo(),
                &[&n.to_string(), &num(media, 2), &num(s, 2)],
            )),
            None => ui.label(texto::f_literal(
                texto::cron_resumo_uma(),
                &[&n.to_string(), &num(media, 2)],
            )),
        };
        let pct = fmt_num(100.0 * cfg.erro, 0);
        if let Some(precisa) = c.amostra.ciclos_necessarios(cfg.erro) {
            ui.horizontal_wrapped(|ui| {
                ui.label(texto::f_literal(
                    texto::cron_necessarios(),
                    &[&pct, &precisa.to_string()],
                ));
                let faltam = precisa.saturating_sub(n as u64);
                if faltam == 0 {
                    ui.colored_label(VERDE, texto::cron_suficiente());
                } else {
                    ui.colored_label(
                        AMARELO,
                        texto::f_literal(texto::cron_faltam(), &[&faltam.to_string()]),
                    );
                }
            });
        }
    } else {
        ui.label(RichText::new(texto::cron_calcule()).weak());
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button(texto::cron_apagar_ultima()).clicked() {
            c.apagar_ultima();
            c.aviso = None;
        }
        if ui.button(texto::cron_limpar()).clicked() {
            c.limpar();
        }
        // The times, for a spreadsheet or a calculator.
        if ui
            .button(texto::cron_copiar())
            .on_hover_text(texto::cron_copiar_dica())
            .clicked()
        {
            let tempos: Vec<String> = c.amostra.tempos().iter().map(|x| fmt_num(*x, 2)).collect();
            ui.ctx().copy_text(tempos.join("; "));
            c.aviso = Some(texto::f_literal(
                texto::cron_copiados(),
                &[&tempos.len().to_string()],
            ));
        }
        if let Some(dir) = analise
            && ui
                .button(texto::missao_analisar_estatistica())
                .on_hover_text(texto::cron_analisar_dica())
                .clicked()
        {
            c.aviso = Some(
                match utsim_ensino_store::analise::analisar_amostra(
                    "estatistica",
                    dir,
                    &missao.id,
                    &c.amostra.csv(),
                ) {
                    Ok(arquivo) => texto::f(texto::cron_gravada(), &[&arquivo.display()]),
                    Err(e) => texto::f(texto::missao_erro_gravar(), &[&e]),
                },
            );
        }
        if !cfg.vale_nota
            && !c.conferida
            && ui
                .add_enabled(
                    n >= cfg.minimo,
                    egui::Button::new(RichText::new(texto::cron_conferir()).strong()),
                )
                .on_hover_text(texto::f_literal(
                    texto::cron_conferir_dica(),
                    &[&cfg.minimo.to_string()],
                ))
                .on_disabled_hover_text(texto::f_literal(
                    texto::cron_conferir_dica(),
                    &[&cfg.minimo.to_string()],
                ))
                .clicked()
        {
            c.conferida = true;
        }
    });
    if let Some(aviso) = &c.aviso {
        ui.label(RichText::new(aviso).weak());
    }
    let Some(conf) = conf else {
        return;
    };
    if c.amostra.n() == 0 {
        return;
    }
    conferencia(ui, &c.amostra, &conf, &c.ciclos, cfg.erro, &unidade);
}

/// The sample in the result of a graded run: accepted or not and why, the mean against
/// the true time of the station, and the reading error.
pub fn resultado(
    ui: &mut Ui,
    a: &utsim_ensino_core::cronometro::ResultadoAmostra,
    unidade: &str,
    resolvida: bool,
) {
    let num = |x: f64| format!("{} {unidade}", fmt_num(x, 2)).trim().to_string();
    let pct = |x: f64| fmt_num(100.0 * x.abs(), 1);
    let alvo = fmt_num(100.0 * a.alvo, 0);
    ui.label(RichText::new(texto::cron_res_titulo()).strong());
    match a.erro_da_media {
        _ if a.n < a.minimo => {
            ui.colored_label(
                VERMELHO,
                texto::f_literal(
                    texto::cron_res_poucas(),
                    &[&a.n.to_string(), &a.minimo.to_string()],
                ),
            );
        }
        Some(e) if a.aceita => {
            ui.colored_label(
                VERDE,
                texto::f_literal(
                    texto::cron_res_aceita(),
                    &[&a.n.to_string(), &pct(e), &alvo],
                ),
            );
        }
        Some(e) => {
            ui.colored_label(
                VERMELHO,
                texto::f_literal(texto::cron_res_fora(), &[&pct(e), &alvo]),
            );
        }
        None => {}
    }
    if let (Some(media), Some(verdadeira)) = (a.media, a.media_verdadeira)
        && a.n >= a.minimo
    {
        ui.label(texto::f_literal(
            texto::cron_res_verdadeiro(),
            &[&num(media), &num(verdadeira)],
        ));
    }
    if a.aceita
        && let Some(k) = a.necessarios.filter(|k| *k > a.n as u64)
    {
        ui.colored_label(
            AMARELO,
            texto::f_literal(texto::cron_res_curta(), &[&a.n.to_string(), &k.to_string()]),
        );
    }
    if let (Some(erro), Some(vies), Some(verdadeira)) =
        (a.erro_de_leitura, a.vies, a.media_verdadeira)
    {
        ui.label(texto::f_literal(texto::cron_erro_leitura(), &[&num(erro)]));
        if vies.abs() > 0.01 * verdadeira.abs() {
            let modelo = if vies > 0.0 {
                texto::cron_le_longo()
            } else {
                texto::cron_le_curto()
            };
            ui.label(texto::f_literal(modelo, &[&num(vies.abs())]));
        }
    }
    if a.sem_ciclo > 0 {
        ui.colored_label(
            AMARELO,
            texto::f_literal(texto::cron_sem_ciclo(), &[&a.sem_ciclo.to_string()]),
        );
    }
    if a.repetidas > 0 {
        ui.colored_label(
            AMARELO,
            texto::f_literal(texto::cron_repetidas(), &[&a.repetidas.to_string()]),
        );
    }
    if !resolvida {
        ui.label(RichText::new(texto::cron_res_de_novo()).weak());
    }
}

/// The readings, the newest at the foot (the older ones scroll under the header); once
/// checked, the true time of the cycle and the error of each.
fn tabela(ui: &mut Ui, amostra: &Amostra, conf: Option<&Conferencia>, unidade: &str) {
    let letra = corpo(ui);
    // The header is a table of its own, with the columns of the same width.
    let coluna = letra * 6.2;
    let grade = |id: &'static str| {
        egui::Grid::new(id)
            .spacing(vec2(12.0, 4.0))
            .min_col_width(coluna)
            .max_col_width(coluna)
    };
    grade("cron_cabecalho").show(ui, |ui| {
        let fraco = |t: &str| RichText::new(t).weak();
        ui.label(fraco(texto::cron_col_leitura()));
        ui.label(fraco(texto::cron_col_inicio()));
        ui.label(fraco(texto::cron_col_fim()));
        ui.label(fraco(&format!("{} ({unidade})", texto::cron_col_tempo())));
        if conf.is_some() {
            ui.label(fraco(texto::cron_col_verdadeiro()));
            ui.label(fraco(texto::cron_col_erro()));
        }
        ui.end_row();
    });
    egui::ScrollArea::vertical()
        .id_salt("cron_leituras")
        .max_height(letra * 1.7 * LINHAS)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            grade("cron_tabela").striped(true).show(ui, |ui| {
                for (i, l) in amostra.leituras.iter().enumerate() {
                    ui.label((i + 1).to_string());
                    ui.label(fmt_num(l.inicio, 1));
                    ui.label(fmt_num(l.fim, 1));
                    ui.label(RichText::new(fmt_num(l.tempo(), 1)).strong());
                    if let Some(lc) = conf.and_then(|c| c.leituras.get(i)) {
                        match (lc.ciclo, lc.erro) {
                            (Some(ciclo), Some(e)) => {
                                ui.label(fmt_num(ciclo.tempo(), 1));
                                let sinal = if e >= 0.0 { "+" } else { "−" };
                                ui.label(format!("{sinal}{}", fmt_num(e.abs(), 1)));
                            }
                            _ => {
                                ui.colored_label(AMARELO, texto::cron_parado());
                                ui.label("");
                            }
                        }
                    }
                    ui.end_row();
                }
            });
        });
}

/// The sample against the model: the two rows of dots, the true time of the station, how
/// far the mean of the student is from it and how much of that is reading error.
fn conferencia(
    ui: &mut Ui,
    amostra: &Amostra,
    conf: &Conferencia,
    ciclos: &[Ciclo],
    alvo: f64,
    unidade: &str,
) {
    let num = |x: f64, casas: u32| {
        format!("{} {unidade}", fmt_num(x, casas))
            .trim()
            .to_string()
    };
    ui.add_space(4.0);
    ui.label(RichText::new(texto::cron_conferencia()).strong());
    let (Some(verdadeira), Some(media)) = (conf.media_verdadeira, amostra.media()) else {
        return;
    };
    pontos(ui, amostra, ciclos, verdadeira, media, unidade);
    ui.label(texto::f_literal(
        texto::cron_verdadeiro(),
        &[
            &num(verdadeira, 2),
            &num(conf.desvio_verdadeiro.unwrap_or(0.0), 2),
            &conf.ciclos.to_string(),
        ],
    ));
    if let Some(e) = conf.erro_da_media(amostra) {
        let pct = fmt_num(100.0 * e.abs(), 1);
        let alvo_pct = fmt_num(100.0 * alvo, 0);
        if e.abs() <= alvo {
            ui.colored_label(
                VERDE,
                texto::f_literal(
                    texto::cron_media_dentro(),
                    &[&num(media, 2), &pct, &alvo_pct],
                ),
            );
        } else {
            ui.colored_label(
                AMARELO,
                texto::f_literal(texto::cron_media_fora(), &[&num(media, 2), &pct, &alvo_pct]),
            );
        }
    }
    if let (Some(erro), Some(vies)) = (conf.erro_de_leitura, conf.vies) {
        ui.label(texto::f_literal(
            texto::cron_erro_leitura(),
            &[&num(erro, 2)],
        ));
        // A bias worth telling: above one hundredth of the cycle.
        if vies.abs() > 0.01 * verdadeira.abs() {
            let modelo = if vies > 0.0 {
                texto::cron_le_longo()
            } else {
                texto::cron_le_curto()
            };
            ui.label(texto::f_literal(modelo, &[&num(vies.abs(), 2)]));
        }
    }
    if let Some(medidos) = conf.media_dos_medidos {
        ui.label(texto::f_literal(texto::cron_medidos(), &[&num(medidos, 2)]));
    }
    if conf.sem_ciclo > 0 {
        ui.colored_label(
            AMARELO,
            texto::f_literal(texto::cron_sem_ciclo(), &[&conf.sem_ciclo.to_string()]),
        );
    }
    if conf.repetidas > 0 {
        ui.colored_label(
            AMARELO,
            texto::f_literal(texto::cron_repetidas(), &[&conf.repetidas.to_string()]),
        );
    }
    ui.label(RichText::new(texto::cron_duas_fontes()).weak());
}

/// Two rows of dots on one axis of time: every true cycle of the observation and, under
/// them, the readings of the student, each row with the mark of its mean.
fn pontos(
    ui: &mut Ui,
    amostra: &Amostra,
    ciclos: &[Ciclo],
    verdadeira: f64,
    media: f64,
    unidade: &str,
) {
    let letra = corpo(ui);
    let lidos = amostra.tempos();
    let reais: Vec<f64> = ciclos.iter().map(Ciclo::tempo).collect();
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for x in lidos.iter().chain(&reais) {
        lo = lo.min(*x);
        hi = hi.max(*x);
    }
    if !(lo.is_finite() && hi.is_finite()) {
        return;
    }
    let folga = ((hi - lo) * 0.08).max(1e-6);
    let (lo, hi) = (lo - folga, hi + folga);
    let rotulos = [texto::cron_linha_posto(), texto::cron_linha_voce()];
    let fonte = FontId::proportional(letra * 0.85);
    let margem = rotulos
        .iter()
        .map(|r| {
            ui.painter()
                .layout_no_wrap(r.to_string(), fonte.clone(), Color32::WHITE)
                .size()
                .x
        })
        .fold(0.0f32, f32::max)
        + 12.0;
    let largura = ui.available_width().clamp(280.0, 760.0);
    let linha = (letra * 1.7).round();
    let (resp, p) = ui.allocate_painter(vec2(largura, linha * 2.0 + letra * 1.5), Sense::hover());
    let r = resp.rect;
    let (x0, x1) = (r.left() + margem, r.right() - 10.0);
    let x = |v: f64| x0 + ((v - lo) / (hi - lo)) as f32 * (x1 - x0);
    let fraco = ui.visuals().weak_text_color();
    let cores = [fraco, cor_da_serie(ui, 0)];
    let base = r.top() + linha * 2.0;
    p.line_segment(
        [pos2(x0, base), pos2(x1, base)],
        Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
    );
    for (k, (valores, m)) in [(&reais, verdadeira), (&lidos, media)]
        .into_iter()
        .enumerate()
    {
        let y = r.top() + linha * (k as f32 + 0.5);
        p.text(
            pos2(r.left(), y),
            Align2::LEFT_CENTER,
            rotulos[k],
            fonte.clone(),
            ui.visuals().text_color(),
        );
        for v in valores {
            p.circle_filled(pos2(x(*v), y), 4.0, cores[k].gamma_multiply(0.75));
        }
        // The mean of the row: a tick across it.
        p.line_segment(
            [pos2(x(m), y - linha * 0.42), pos2(x(m), y + linha * 0.42)],
            Stroke::new(2.0, ui.visuals().strong_text_color()),
        );
    }
    // The ends of the axis and the true mean, in numbers.
    for (v, alinhado) in [(lo, Align2::LEFT_TOP), (hi, Align2::RIGHT_TOP)] {
        p.text(
            pos2(x(v), base + 3.0),
            alinhado,
            fmt_num(v, 1),
            fonte.clone(),
            fraco,
        );
    }
    p.text(
        pos2(x(verdadeira), base + 3.0),
        Align2::CENTER_TOP,
        format!("{} {unidade}", fmt_num(verdadeira, 1)),
        fonte,
        ui.visuals().text_color(),
    );
    resp.on_hover_text(texto::cron_pontos_dica());
}
