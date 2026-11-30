//! The live sample of a mission, "the factory live": once the predictions are confirmed,
//! every change of a decision runs one whole replication of the attempt in the background
//! and plays it on the scene, with its chart. It is a sample, and the screen says so: the
//! grade still comes from all the replications, with the interval. "Another replication"
//! runs the next one, and each is a dot on a strip beside the goal: the dots spread, and
//! the student sees where the "±" of the result comes from. They are the very replications
//! the graded run uses, so its mean is the mean of those dots.
//!
//! In the code one such replication is a "day" (`dia`), the name of the idea; the screen
//! says "replication", because the run of a mission may be two weeks of factory.
//!
//! A mission has the sample when `Pacote::previa` says so (never in an exam, nor where the
//! runs are counted).

use std::time::Duration;

use egui::{Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use utsim_ensino_core::missao::{Decisoes, Metrica, Objetivo};
use utsim_ensino_core::motor::{Dia, dia, modelo_da_tentativa};
use utsim_ensino_core::nota::{Intervalo, fmt_num, portao};
use utsim_ensino_core::pacote::MissaoCarregada;
use utsim_ensino_core::serie::Series;

use crate::grafico::Grafico;
use crate::missao::{EstadoMissao, Trabalho};
use crate::texto;
use crate::vista2d::Animacao;

/// How long the decisions stay still before a day runs, in seconds: a lever on its way
/// from 1 to 3 does not run the day of 2.
pub const ESPERA: f64 = 0.35;

/// The strips drawn at most (one per measure with a goal).
const MAX_FAIXAS: usize = 3;

/// A day that ran: the replication, the model it ran on (for the machines of each
/// station) and the series of the same day in the initial state.
pub struct DiaPronto {
    pub dia: Dia,
    pub modelo: Option<utsim_model::Model>,
    pub antes: Option<Series>,
}

/// A day that is running: the job, its decisions and the number of the day.
pub type DiaRodando = (Trabalho<Result<DiaPronto, String>>, Decisoes, u32);

/// The live sample of the open mission.
#[derive(Default)]
pub struct Previa {
    /// The decisions of the days seen.
    pub decisoes: Option<Decisoes>,
    /// The days seen with those decisions: the day and the value of each measure in it.
    pub dias: Vec<(u32, Vec<Option<f64>>)>,
    /// The day playing on the scene (`None` after a graded run, which plays its own).
    pub na_cena: Option<u32>,
    /// The day running now, with its decisions.
    pub trabalho: Option<DiaRodando>,
    /// Decisions not seen yet, and when they showed up.
    pub mudou: Option<(Decisoes, f64)>,
    pub erro: Option<String>,
}

impl Previa {
    /// The day on the scene with the value of each measure, when it is of `d`.
    pub fn dia_de(&self, d: &Decisoes) -> Option<(u32, &[Option<f64>])> {
        if self.decisoes.as_ref() != Some(d) {
            return None;
        }
        let k = self.na_cena?;
        self.dias
            .iter()
            .find(|x| x.0 == k)
            .map(|x| (k, x.1.as_slice()))
    }
}

/// One frame of the live sample: takes a day that finished and starts the first day of
/// decisions not seen yet, once they are still. Nothing runs before the predictions are
/// confirmed, with a graded run going on, or with decisions the mission does not accept.
pub fn quadro(
    m: &mut EstadoMissao,
    ligada: bool,
    aluno: &str,
    executor: &dyn crate::Executor,
    ctx: &egui::Context,
) {
    if !ligada {
        return;
    }
    let pacote = m.pacote.clone();
    let mc = &pacote.missoes[m.indice];
    if let Some((t, _, _)) = &m.previa.trabalho {
        match t.rx.try_recv() {
            Ok(r) => {
                if let Some((_, d, k)) = m.previa.trabalho.take() {
                    match r {
                        Ok(p) => aplicar(m, mc, d, k, p),
                        Err(e) => m.previa.erro = Some(e),
                    }
                }
            }
            Err(_) => ctx.request_repaint_after(Duration::from_millis(100)),
        }
    }
    if m.trabalho.is_some() || !pode(m) {
        return;
    }
    let d = mc.missao.completar(&m.tentativa.decisoes);
    if portao(&mc.missao, &d).is_some()
        || m.previa.decisoes.as_ref() == Some(&d)
        || m.previa.trabalho.as_ref().is_some_and(|x| x.1 == d)
    {
        m.previa.mudou = None;
        return;
    }
    let agora = ctx.input(|i| i.time);
    match &m.previa.mudou {
        Some((x, t0)) if *x == d => {
            let falta = ESPERA - (agora - t0);
            if falta <= 0.0 {
                m.previa.mudou = None;
                iniciar(m, d, 0, aluno, executor, ctx);
            } else {
                ctx.request_repaint_after(Duration::from_secs_f64(falta + 0.01));
            }
        }
        _ => {
            m.previa.mudou = Some((d, agora));
            ctx.request_repaint_after(Duration::from_secs_f64(ESPERA + 0.01));
        }
    }
}

/// Whether the student may see the factory run: the predictions come first.
pub fn pode(m: &EstadoMissao) -> bool {
    m.missao().missao.previsao.is_empty() || m.previsao_travada
}

/// Starts day `k` of decisions `d`.
pub fn iniciar(
    m: &mut EstadoMissao,
    d: Decisoes,
    k: u32,
    aluno: &str,
    executor: &dyn crate::Executor,
    ctx: &egui::Context,
) {
    let pacote = m.pacote.clone();
    let i = m.indice;
    let (dd, al) = (d.clone(), aluno.to_string());
    m.previa.erro = None;
    let t = Trabalho::iniciar(executor, Some(ctx.clone()), move |_| {
        let mc = &pacote.missoes[i];
        let pronto = dia(mc, &al, &dd, k).map_err(|e| e.to_string())?;
        // The same day in the initial state, to compare in the chart.
        let iniciais = mc.missao.decisoes_iniciais();
        let antes = (dd != mc.missao.completar(&iniciais))
            .then(|| dia(mc, &al, &iniciais, k).ok())
            .flatten()
            .map(|x| Series::de(&x.replay));
        Ok(DiaPronto {
            modelo: modelo_da_tentativa(mc, &al, &dd).ok(),
            dia: pronto,
            antes,
        })
    });
    m.previa.trabalho = Some((t, d, k));
}

/// Puts a day that ran on the scene and on the chart, when its decisions are still the
/// ones on the screen.
fn aplicar(m: &mut EstadoMissao, mc: &MissaoCarregada, d: Decisoes, k: u32, p: DiaPronto) {
    if mc.missao.completar(&m.tentativa.decisoes) != d {
        return;
    }
    let unidade = mc
        .missao
        .animacao
        .unidade
        .clone()
        .unwrap_or_else(|| "min".into());
    let valores = p.dia.valores(&mc.missao);
    let mut anim = Animacao::new(p.dia.replay, &unidade);
    if let Some(mo) = &p.modelo {
        anim = anim.com_modelo(mo);
    }
    // The whole run, at the first speed that shows it in under a minute.
    let fim = anim.replay.stop_time;
    let velocidades = anim.velocidades();
    anim.velocidade = velocidades
        .iter()
        .copied()
        .find(|v| fim / v <= 45.0)
        .or(velocidades.last().copied())
        .unwrap_or(5.0);
    m.cena_viva = crate::cena::viva(mc, &m.tentativa.decisoes, &anim.replay);
    m.decisoes_rodada = m.tentativa.decisoes.clone();
    let mut g = Grafico::new(&Series::de(&anim.replay), p.antes.as_ref());
    if let Some(antes) = m.grafico.as_ref().filter(|a| a.tem_base) {
        g.comparar = antes.comparar && g.tem_base;
    }
    m.grafico = Some(g);
    m.animacao = Some(anim);
    if m.previa.decisoes.as_ref() != Some(&d) {
        m.previa.decisoes = Some(d);
        m.previa.dias.clear();
    }
    if !m.previa.dias.iter().any(|x| x.0 == k) {
        m.previa.dias.push((k, valores));
    }
    m.previa.na_cena = Some(k);
}

/// The part of the mission screen of the live sample: what it is, the day on the scene,
/// "another day", and the strips of dots.
pub fn secao(
    ui: &mut Ui,
    m: &mut EstadoMissao,
    aluno: &str,
    executor: &dyn crate::Executor,
    oficial: Option<&utsim_ensino_core::nota::Resultado>,
) {
    let pacote = m.pacote.clone();
    let mc = &pacote.missoes[m.indice];
    let missao = &mc.missao;
    let n = missao.rodadas.replicacoes.max(1);
    if !pode(m) {
        ui.label(RichText::new(texto::previa_confirme()).weak());
        return;
    }
    if n > 1 {
        ui.label(RichText::new(texto::f(texto::previa_texto(), &[&n])).weak());
    } else {
        // One replication: the day is the very run of the grade.
        ui.label(RichText::new(texto::previa_texto_um()).weak());
    }
    let d = missao.completar(&m.tentativa.decisoes);
    let atual = m.previa.decisoes.as_ref() == Some(&d);
    let rodando = m.previa.trabalho.is_some();
    let proximo = m.previa.dias.iter().map(|x| x.0 + 1).max().unwrap_or(0);
    let mut outro = false;
    ui.horizontal(|ui| {
        if let Some(k) = m.previa.na_cena.filter(|_| atual) {
            ui.label(RichText::new(texto::f(texto::previa_dia(), &[&(k + 1), &n])).strong());
        }
        if n == 1 {
            // Nothing else to run.
        } else if proximo >= n && atual {
            ui.label(RichText::new(texto::f(texto::previa_todos(), &[&n])).weak());
        } else {
            let pode_outro = atual && !rodando && m.trabalho.is_none();
            outro = ui
                .add_enabled(pode_outro, egui::Button::new(texto::previa_outro_dia()))
                .clicked();
        }
        if rodando {
            ui.spinner();
            ui.label(RichText::new(texto::previa_rodando()).weak());
        }
    });
    if let Some(e) = &m.previa.erro {
        ui.colored_label(crate::missao::VERMELHO, e);
    }
    if atual && !m.previa.dias.is_empty() {
        let mut faixas = 0;
        for (j, mt) in missao.metricas.iter().enumerate() {
            if mt.meta.is_none() || faixas == MAX_FAIXAS {
                continue;
            }
            let pontos: Vec<(u32, f64)> = m
                .previa
                .dias
                .iter()
                .filter_map(|(k, v)| v.get(j).copied().flatten().map(|x| (*k, x)))
                .collect();
            if pontos.is_empty() {
                continue;
            }
            let media = oficial
                .and_then(|r| r.metricas.iter().find(|x| x.nome == mt.nome))
                .map(|x| x.aluno);
            faixa(ui, mt, &pontos, m.previa.na_cena, media, n);
            faixas += 1;
        }
        if faixas > 0 {
            ui.label(RichText::new(texto::previa_pontos()).weak());
        }
        // A factory where nothing varies: every day is the same, and the screen says it.
        if m.previa.dias.len() >= 2 && m.previa.dias.windows(2).all(|w| w[0].1 == w[1].1) {
            ui.label(RichText::new(texto::previa_iguais()).weak());
        }
    }
    if outro {
        iniciar(m, d, proximo, aluno, executor, ui.ctx());
    }
}

/// One strip: the axis of a measure with its goal, a dot per day seen (the day on the
/// scene with a white ring) and, after a graded run of the same decisions, the mean of all
/// the days with its interval.
fn faixa(
    ui: &mut Ui,
    mt: &Metrica,
    pontos: &[(u32, f64)],
    na_cena: Option<u32>,
    media: Option<Intervalo>,
    n: u32,
) {
    let Some(meta) = mt.meta else { return };
    let num = |v: f64| {
        format!("{} {}", fmt_num(v, mt.casas), mt.unidade)
            .trim()
            .to_string()
    };
    let meta_txt = match mt.objetivo {
        Objetivo::Maior => texto::f(texto::cena_meta_maior(), &[&num(meta)]),
        Objetivo::Menor => texto::f(texto::cena_meta_menor(), &[&num(meta)]),
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(&mt.rotulo);
        ui.label(RichText::new(meta_txt).weak());
    });
    let largura = ui.available_width().clamp(260.0, 560.0);
    let (resp, p) = ui.allocate_painter(vec2(largura, 58.0), Sense::hover());
    let r = resp.rect;
    // The range: the dots, the goal and the interval, with some air at both ends.
    let mut lo = pontos.iter().map(|x| x.1).fold(meta, f64::min);
    let mut hi = pontos.iter().map(|x| x.1).fold(meta, f64::max);
    if let Some(i) = media {
        lo = lo.min(i.media - i.meia_largura);
        hi = hi.max(i.media + i.meia_largura);
    }
    let folga = ((hi - lo) * 0.15)
        .max(hi.abs().max(lo.abs()) * 0.03)
        .max(1e-9);
    let (lo, hi) = (lo - folga, hi + folga);
    let eixo = r.bottom() - 16.0;
    let (x0, x1) = (r.left() + 10.0, r.right() - 10.0);
    let x = |v: f64| x0 + ((v - lo) / (hi - lo)) as f32 * (x1 - x0);
    let fraco = ui.visuals().weak_text_color();
    let fonte = FontId::proportional(11.0);
    // The side of the goal that counts as reached, lightly marked.
    let bom = match mt.objetivo {
        Objetivo::Menor => Rect::from_min_max(pos2(x0, r.top() + 14.0), pos2(x(meta), eixo)),
        Objetivo::Maior => Rect::from_min_max(pos2(x(meta), r.top() + 14.0), pos2(x1, eixo)),
    };
    p.rect_filled(
        bom,
        CornerRadius::same(2),
        crate::missao::VERDE.gamma_multiply(0.10),
    );
    p.line_segment(
        [pos2(x0, eixo), pos2(x1, eixo)],
        Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
    );
    p.line_segment(
        [pos2(x(meta), r.top() + 14.0), pos2(x(meta), eixo + 3.0)],
        Stroke::new(1.5, crate::missao::AMARELO),
    );
    p.text(
        pos2(x(meta), eixo + 3.0),
        Align2::CENTER_TOP,
        texto::previa_meta(),
        fonte.clone(),
        fraco,
    );
    for (v, ancora) in [(lo, Align2::LEFT_TOP), (hi, Align2::RIGHT_TOP)] {
        p.text(
            pos2(x(v), eixo + 3.0),
            ancora,
            fmt_num(v, mt.casas),
            fonte.clone(),
            fraco,
        );
    }
    // The dots: side by side on the axis, one on top of the other when they would touch.
    let mut ordem: Vec<&(u32, f64)> = pontos.iter().collect();
    ordem.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut postos: Vec<(f32, u32)> = Vec::new();
    let mut perto: Option<(f32, u32, f64)> = None;
    let cursor = resp.hover_pos();
    for (k, v) in ordem {
        let px = x(*v);
        let nivel = (0..8)
            .find(|l| !postos.iter().any(|q| q.1 == *l && (q.0 - px).abs() < 10.0))
            .unwrap_or(0);
        postos.push((px, nivel));
        let centro = pos2(px, eixo - 7.0 - nivel as f32 * 10.0);
        let no_palco = na_cena == Some(*k);
        p.circle(
            centro,
            if no_palco { 5.0 } else { 4.5 },
            crate::ROXO,
            if no_palco {
                Stroke::new(2.0, Color32::WHITE)
            } else {
                Stroke::new(1.0, ui.visuals().extreme_bg_color)
            },
        );
        if let Some(c) = cursor {
            let dist = (c - centro).length();
            if dist < 10.0 && perto.is_none_or(|q| dist < q.0) {
                perto = Some((dist, *k, *v));
            }
        }
    }
    // The mean of all the days, with its interval, over the dots.
    if let Some(i) = media {
        let y = r.top() + 8.0;
        let tinta = ui.visuals().text_color();
        let (a, b) = (x(i.media - i.meia_largura), x(i.media + i.meia_largura));
        p.line_segment([pos2(a, y), pos2(b, y)], Stroke::new(2.0, tinta));
        for xx in [a, b] {
            p.line_segment(
                [pos2(xx, y - 3.0), pos2(xx, y + 3.0)],
                Stroke::new(2.0, tinta),
            );
        }
        p.circle_filled(pos2(x(i.media), y), 3.5, tinta);
        let rotulo = texto::f(texto::previa_media(), &[&n]);
        let direita = b + 8.0 + 150.0 < r.right();
        p.text(
            if direita {
                pos2(b + 8.0, y)
            } else {
                pos2(a - 8.0, y)
            },
            if direita {
                Align2::LEFT_CENTER
            } else {
                Align2::RIGHT_CENTER
            },
            rotulo,
            fonte,
            fraco,
        );
    }
    if let Some((_, k, v)) = perto {
        resp.on_hover_text_at_pointer(texto::f(texto::previa_ponto(), &[&(k + 1), &num(v)]));
    }
}
