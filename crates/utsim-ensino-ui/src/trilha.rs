//! The trail of the graded runs of a mission, and the ruler of a numeric prediction.
//!
//! The trail is a small chart with one point per graded run: the main measure with its
//! interval, against the goal. The student sees the way taken, compares the run of now
//! with the ones before, and a click on a point brings its decisions back. The ruler puts
//! the answer of the student beside the right value and the band of accepted answers, so
//! the distance shows.

use egui::{Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use utsim_ensino_core::missao::{Decisoes, Metrica, Missao};
use utsim_ensino_core::nota::fmt_num;
use utsim_ensino_core::progresso::Passo;

use crate::missao::{AMARELO, VERDE, VERMELHO};
use crate::texto;

/// The steps drawn at most (the last ones).
const MAX_PONTOS: usize = 24;

/// Draws the trail. Returns the decisions of the step the student clicked.
pub fn mostrar(ui: &mut Ui, missao: &Missao, mt: &Metrica, trilha: &[Passo]) -> Option<Decisoes> {
    let passos = &trilha[trilha.len().saturating_sub(MAX_PONTOS)..];
    if passos.is_empty() {
        return None;
    }
    ui.label(RichText::new(texto::trilha_ajuda()).weak());
    let largura = ui.available_width().clamp(280.0, 620.0);
    let (resp, p) = ui.allocate_painter(vec2(largura, 132.0), Sense::click());
    let r = resp.rect;
    let area = Rect::from_min_max(
        pos2(r.left() + 44.0, r.top() + 10.0),
        pos2(r.right() - 12.0, r.bottom() - 20.0),
    );
    // The range: every interval and the goal, with some air.
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for s in passos {
        lo = lo.min(s.media - s.meia_largura);
        hi = hi.max(s.media + s.meia_largura);
    }
    if let Some(meta) = mt.meta {
        lo = lo.min(meta);
        hi = hi.max(meta);
    }
    let folga = ((hi - lo) * 0.12)
        .max(hi.abs().max(lo.abs()) * 0.03)
        .max(1e-9);
    let (lo, hi) = (lo - folga, hi + folga);
    let y = |v: f64| area.bottom() - ((v - lo) / (hi - lo)) as f32 * area.height();
    let n = passos.len();
    let x = |i: usize| {
        if n == 1 {
            area.center().x
        } else {
            area.left() + 14.0 + i as f32 * (area.width() - 28.0) / (n - 1) as f32
        }
    };
    let fraco = ui.visuals().weak_text_color();
    let tinta = ui.visuals().text_color();
    let fonte = FontId::proportional(11.0);
    p.rect_filled(area, CornerRadius::same(3), ui.visuals().extreme_bg_color);
    for v in [lo + folga, hi - folga] {
        p.text(
            pos2(area.left() - 5.0, y(v)),
            Align2::RIGHT_CENTER,
            fmt_num(v, mt.casas),
            fonte.clone(),
            fraco,
        );
    }
    if let Some(meta) = mt.meta {
        p.line_segment(
            [pos2(area.left(), y(meta)), pos2(area.right(), y(meta))],
            Stroke::new(1.5, AMARELO),
        );
        p.text(
            pos2(area.right() - 4.0, y(meta) - 2.0),
            Align2::RIGHT_BOTTOM,
            texto::previa_meta(),
            fonte.clone(),
            fraco,
        );
    }
    // The way from one run to the next, under the points.
    for i in 1..n {
        p.line_segment(
            [
                pos2(x(i - 1), y(passos[i - 1].media)),
                pos2(x(i), y(passos[i].media)),
            ],
            Stroke::new(1.0, fraco),
        );
    }
    let cursor = resp.hover_pos();
    let perto = cursor
        .filter(|c| area.expand(8.0).contains(*c))
        .and_then(|c| {
            (0..n)
                .map(|i| (i, (x(i) - c.x).abs()))
                .filter(|q| q.1 < 14.0)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|q| q.0)
        });
    for (i, s) in passos.iter().enumerate() {
        let (cx, cy) = (x(i), y(s.media));
        p.line_segment(
            [
                pos2(cx, y(s.media - s.meia_largura)),
                pos2(cx, y(s.media + s.meia_largura)),
            ],
            Stroke::new(1.5, tinta),
        );
        let ultimo = i + 1 == n;
        let cor = if s.resolvida {
            VERDE
        } else {
            Color32::from_gray(150)
        };
        p.circle(
            pos2(cx, cy),
            if perto == Some(i) { 6.5 } else { 5.0 },
            cor,
            if ultimo {
                Stroke::new(2.0, Color32::WHITE)
            } else {
                Stroke::new(1.0, ui.visuals().extreme_bg_color)
            },
        );
        // The number of the run, when they fit side by side.
        if n <= 12 || i % 2 == 0 || ultimo {
            p.text(
                pos2(cx, area.bottom() + 3.0),
                Align2::CENTER_TOP,
                format!("{}", s.rodada),
                fonte.clone(),
                fraco,
            );
        }
    }
    let i = perto?;
    let s = &passos[i];
    let clicou = resp.clicked();
    let num = |v: f64| {
        format!("{} {}", fmt_num(v, mt.casas), mt.unidade)
            .trim()
            .to_string()
    };
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_ui_at_pointer(|ui| {
            ui.label(
                RichText::new(texto::f(
                    texto::trilha_rodada(),
                    &[&s.rodada, &fmt_num(s.nota, 1)],
                ))
                .strong(),
            );
            ui.label(format!(
                "{}: {} ± {}",
                mt.rotulo,
                num(s.media),
                fmt_num(s.meia_largura, mt.casas)
            ));
            for a in &missao.alavancas {
                if let Some(v) = s.decisoes.get(a.id()) {
                    ui.label(RichText::new(format!("{}: {}", a.rotulo(), a.descrever(*v))).weak());
                }
            }
        });
    clicou.then(|| s.decisoes.clone())
}

/// The ruler of a numeric prediction: the band of accepted answers around the right
/// value, and the answer of the student as a marker, green inside the band and red
/// outside it.
pub fn regua(ui: &mut Ui, resposta: Option<f64>, esperado: f64, faixa: f64, unidade: &str) {
    regua_de(ui, resposta.as_slice(), esperado, faixa, unidade, true);
}

/// The ruler of a numeric prediction with the guesses of a class: one marker each, green
/// inside the band and red outside it, without the label of each.
pub fn regua_da_turma(ui: &mut Ui, palpites: &[f64], esperado: f64, faixa: f64, unidade: &str) {
    regua_de(ui, palpites, esperado, faixa, unidade, false);
}

fn regua_de(
    ui: &mut Ui,
    respostas: &[f64],
    esperado: f64,
    faixa: f64,
    unidade: &str,
    rotulo: bool,
) {
    let casas = if esperado.abs() >= 100.0 { 1 } else { 2 };
    let num = |v: f64| {
        format!("{} {unidade}", fmt_num(v, casas))
            .trim()
            .to_string()
    };
    let mut lo = esperado - faixa;
    let mut hi = esperado + faixa;
    for x in respostas {
        lo = lo.min(*x);
        hi = hi.max(*x);
    }
    let folga = ((hi - lo) * 0.2).max(esperado.abs() * 0.05).max(1e-9);
    let (lo, hi) = (lo - folga, hi + folga);
    // The ruler grows with the letters (class mode, larger letters in the settings).
    let k = (egui::TextStyle::Body.resolve(ui.style()).size / 14.0).max(1.0);
    let largura = ui.available_width().clamp(260.0 * k, 460.0 * k);
    let (resp, p) = ui.allocate_painter(vec2(largura, 58.0 * k), Sense::hover());
    let r = resp.rect;
    let (x0, x1) = (r.left() + 8.0, r.right() - 8.0);
    let x = |v: f64| x0 + ((v - lo) / (hi - lo)) as f32 * (x1 - x0);
    let eixo = r.top() + 28.0 * k;
    let fraco = ui.visuals().weak_text_color();
    let fonte = FontId::proportional(11.0 * k);
    p.rect_filled(
        Rect::from_min_max(
            pos2(x(esperado - faixa), eixo - 7.0 * k),
            pos2(
                x(esperado + faixa).max(x(esperado - faixa) + 2.0),
                eixo + 7.0 * k,
            ),
        ),
        CornerRadius::same(2),
        VERDE.gamma_multiply(0.30),
    );
    p.line_segment(
        [pos2(x0, eixo), pos2(x1, eixo)],
        Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
    );
    p.line_segment(
        [
            pos2(x(esperado), eixo - 9.0 * k),
            pos2(x(esperado), eixo + 9.0 * k),
        ],
        Stroke::new(2.0, ui.visuals().text_color()),
    );
    p.text(
        pos2(x(esperado), eixo + 10.0 * k),
        Align2::CENTER_TOP,
        texto::f(texto::regua_resposta(), &[&num(esperado)]),
        fonte.clone(),
        fraco,
    );
    for v in respostas.iter().copied() {
        let dentro = (v - esperado).abs() <= faixa + 1e-12;
        let cor = if dentro { VERDE } else { VERMELHO };
        let px = x(v);
        p.add(egui::Shape::convex_polygon(
            vec![
                pos2(px - 6.0 * k, eixo - 13.0 * k),
                pos2(px + 6.0 * k, eixo - 13.0 * k),
                pos2(px, eixo - 3.0 * k),
            ],
            cor,
            Stroke::NONE,
        ));
        if !rotulo {
            continue;
        }
        // The label beside the marker, on the side that has room.
        let direita = px < r.center().x;
        p.text(
            pos2(px + if direita { 9.0 } else { -9.0 } * k, eixo - 14.0 * k),
            if direita {
                Align2::LEFT_CENTER
            } else {
                Align2::RIGHT_CENTER
            },
            texto::f(texto::regua_voce(), &[&num(v)]),
            fonte.clone(),
            ui.visuals().text_color(),
        );
    }
}
