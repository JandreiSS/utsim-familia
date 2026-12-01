//! The chart of a run, "the queue over time": how many items waited in each queue and how
//! many were in the whole system along the replication, tied to the playback. The part
//! already played is drawn strong and the rest faint, a vertical line marks the instant
//! shown, and a drag on the chart takes the playback (and the live scene) to another
//! instant. With "compare", the initial state is drawn beside the attempt, on the same
//! scale: a queue that grew without end next to one that stays low.
//!
//! The numbers come from `utsim_ensino_core::serie` (the same as the report of the
//! replication); under the chart, a table gives the mean and the maximum of each series.

use egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui,
    pos2, vec2,
};
use utsim_ensino_core::nota::fmt_num;
use utsim_ensino_core::serie::{Pontos, Series, maximo, media, soma, valor_em};

use crate::texto;
use crate::vista2d::Animacao;

/// The colours of the queues, in a fixed order: one hue each, apart from its neighbours
/// also for who does not tell red from green, on the dark and on the light background.
const CORES_ESCURO: [Color32; 4] = [
    Color32::from_rgb(0x39, 0x87, 0xe5),
    Color32::from_rgb(0xd9, 0x59, 0x26),
    Color32::from_rgb(0x19, 0x9e, 0x70),
    Color32::from_rgb(0xc9, 0x85, 0x00),
];
const CORES_CLARO: [Color32; 4] = [
    Color32::from_rgb(0x2a, 0x78, 0xd6),
    Color32::from_rgb(0xeb, 0x68, 0x34),
    Color32::from_rgb(0x1b, 0xaf, 0x7a),
    Color32::from_rgb(0xed, 0xa1, 0x00),
];
/// The queues drawn at most: more lines than colours would not be told apart.
pub const MAX_FILAS: usize = CORES_ESCURO.len();

/// The colour of series `k` (in the fixed order) on the background of `ui`.
pub(crate) fn cor_da_serie(ui: &Ui, k: usize) -> Color32 {
    if ui.visuals().dark_mode {
        CORES_ESCURO[k % MAX_FILAS]
    } else {
        CORES_CLARO[k % MAX_FILAS]
    }
}

const ALTURA: f32 = 190.0;
/// Room for the numbers of the vertical axis and of the horizontal one.
const MARGEM_ESQ: f32 = 30.0;
const MARGEM_BAIXO: f32 = 18.0;

/// One line of the chart.
pub struct Linha {
    pub nome: String,
    /// The colour of a queue; `None` for the whole system, in the colour of the text.
    pub cor: Option<usize>,
    pub pontos: Pontos,
    /// The same series in the initial state.
    pub base: Option<Pontos>,
}

pub struct Grafico {
    pub fim: f64,
    /// The whole system first, then the queues in the order of the model.
    pub linhas: Vec<Linha>,
    /// Queues left out, when the model has more than [`MAX_FILAS`].
    pub fora: usize,
    pub tem_base: bool,
    /// The initial state is drawn beside the attempt.
    pub comparar: bool,
    /// Where the attempt was drawn in the last frame (the drag is read against it).
    pub area: Option<Rect>,
}

/// The queues of a replication by station: the copies of one object (`<nome>__<rota>`, in a
/// layout) add up.
fn filas(s: &Series) -> Vec<(String, Pontos)> {
    /// A station and the series of its queues.
    type Grupo<'a> = (String, Vec<&'a [(f64, u32)]>);
    let mut grupos: Vec<Grupo> = Vec::new();
    for b in s.blocos.iter().filter(|b| b.kind == "Queue") {
        let nome = b.nome.split("__").next().unwrap_or(&b.nome).to_string();
        match grupos.iter_mut().find(|g| g.0 == nome) {
            Some(g) => g.1.push(b.pontos.as_slice()),
            None => grupos.push((nome, vec![b.pontos.as_slice()])),
        }
    }
    grupos
        .into_iter()
        .map(|(nome, partes)| (nome, soma(&partes)))
        .collect()
}

impl Grafico {
    /// The chart of the attempt, with the initial state to compare when there is one.
    pub fn new(series: &Series, base: Option<&Series>) -> Grafico {
        let fim = series.fim;
        let da_base = base.map(filas).unwrap_or_default();
        let mut todas: Vec<(String, Pontos, Option<Pontos>)> = filas(series)
            .into_iter()
            .map(|(nome, p)| {
                let b = da_base.iter().find(|x| x.0 == nome).map(|x| x.1.clone());
                (nome, p, b)
            })
            .collect();
        // More queues than colours: the largest stay (in either state, so a queue that the
        // attempt emptied is still there to compare), in the order of the model.
        let fora = todas.len().saturating_sub(MAX_FILAS);
        if fora > 0 {
            let peso = |x: &(String, Pontos, Option<Pontos>)| {
                media(&x.1, fim).max(x.2.as_ref().map_or(0.0, |b| media(b, fim)))
            };
            let mut ordem: Vec<usize> = (0..todas.len()).collect();
            ordem.sort_by(|a, b| peso(&todas[*b]).total_cmp(&peso(&todas[*a])));
            let mut ficam = ordem[..MAX_FILAS].to_vec();
            ficam.sort_unstable();
            let mut i = 0;
            todas.retain(|_| {
                i += 1;
                ficam.contains(&(i - 1))
            });
        }
        let mut linhas = vec![Linha {
            nome: texto::grafico_no_sistema().to_string(),
            cor: None,
            pontos: series.no_sistema.clone(),
            base: base.map(|b| b.no_sistema.clone()),
        }];
        linhas.extend(
            todas
                .into_iter()
                .enumerate()
                .map(|(k, (nome, pontos, base))| Linha {
                    nome: utsim_ensino_core::dicas::nome_visivel(&nome),
                    cor: Some(k),
                    pontos,
                    base,
                }),
        );
        Grafico {
            fim,
            linhas,
            fora,
            tem_base: base.is_some(),
            comparar: base.is_some(),
            area: None,
        }
    }

    fn cor(ui: &Ui, l: &Linha) -> Color32 {
        match l.cor {
            None => ui.visuals().text_color(),
            Some(k) if ui.visuals().dark_mode => CORES_ESCURO[k % MAX_FILAS],
            Some(k) => CORES_CLARO[k % MAX_FILAS],
        }
    }

    /// The legend, the chart and the table. A drag on the chart moves `anim`.
    pub fn mostrar(&mut self, ui: &mut Ui, anim: &mut Animacao) {
        ui.label(RichText::new(texto::grafico_ajuda()).weak());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for l in &self.linhas {
                let (r, p) = ui.allocate_painter(vec2(16.0, 12.0), Sense::hover());
                p.line_segment(
                    [r.rect.left_center(), r.rect.right_center()],
                    Stroke::new(2.0, Self::cor(ui, l)),
                );
                ui.label(&l.nome);
                ui.add_space(8.0);
            }
            if self.fora > 0 {
                ui.label(RichText::new(texto::f(texto::grafico_maiores(), &[&MAX_FILAS])).weak());
            }
        });
        if self.tem_base {
            ui.checkbox(&mut self.comparar, texto::grafico_comparar());
        }
        let dois = self.comparar && self.tem_base;
        let teto = self
            .linhas
            .iter()
            .map(|l| {
                let b = l.base.as_ref().filter(|_| dois).map_or(0, |b| maximo(b));
                maximo(&l.pontos).max(b)
            })
            .max()
            .unwrap_or(0)
            .max(1);
        let passo_y = passo_bonito(teto as f64, 4.0).max(1.0);
        let teto = (teto as f64 / passo_y).ceil() * passo_y;

        let titulo = if dois { 18.0 } else { 0.0 };
        let largura = ui.available_width().max(320.0);
        let (resp, painter) =
            ui.allocate_painter(vec2(largura, ALTURA + titulo), Sense::click_and_drag());
        let tudo = resp.rect;
        let vao = 18.0;
        let (rect_base, rect_tent) = if dois {
            let w = (tudo.width() - vao) / 2.0;
            let a = Rect::from_min_size(tudo.min, vec2(w, tudo.height()));
            (Some(a), a.translate(vec2(w + vao, 0.0)))
        } else {
            (None, tudo)
        };
        let plot = |r: Rect| {
            Rect::from_min_max(
                pos2(r.left() + MARGEM_ESQ, r.top() + titulo + 6.0),
                pos2(r.right() - 8.0, r.bottom() - MARGEM_BAIXO),
            )
        };
        let area_tent = plot(rect_tent);
        let area_base = rect_base.map(plot);
        self.area = Some(area_tent);

        // The pointer: over which of the two, and at which instant.
        let instante = |p: Pos2| -> Option<(bool, f64)> {
            let em = |a: Rect| {
                a.expand2(vec2(6.0, 4.0))
                    .contains(p)
                    .then(|| ((p.x - a.left()) / a.width()).clamp(0.0, 1.0) as f64 * self.fim)
            };
            em(area_tent)
                .map(|t| (false, t))
                .or_else(|| area_base.and_then(em).map(|t| (true, t)))
        };
        if let Some((_, t)) = resp.interact_pointer_pos().and_then(instante) {
            anim.ir_para(t);
            anim.pausado = true;
        }
        let sobre = resp.hover_pos().and_then(instante);

        let fraco = ui.visuals().weak_text_color();
        let grade = ui.visuals().widgets.noninteractive.bg_stroke.color;
        let fonte = FontId::proportional(11.0);
        let unidade = anim.unidade.clone();
        let passo_x = passo_bonito(self.fim, 5.0);
        let desenhar = |a: Rect, da_base: bool, nome: Option<&str>| {
            if let Some(n) = nome {
                painter.text(
                    pos2(a.left(), a.top() - 8.0),
                    Align2::LEFT_BOTTOM,
                    n,
                    FontId::proportional(13.0),
                    fraco,
                );
            }
            painter.rect_filled(a, CornerRadius::same(3), ui.visuals().extreme_bg_color);
            // The grid: thin, solid, behind everything.
            let mut v = 0.0;
            while v <= teto + 1e-9 {
                let y = a.bottom() - (v / teto) as f32 * a.height();
                painter.line_segment(
                    [pos2(a.left(), y), pos2(a.right(), y)],
                    Stroke::new(1.0, grade),
                );
                painter.text(
                    pos2(a.left() - 5.0, y),
                    Align2::RIGHT_CENTER,
                    format!("{v:.0}"),
                    fonte.clone(),
                    fraco,
                );
                v += passo_y;
            }
            let mut t = 0.0;
            while t <= self.fim + 1e-9 {
                let x = a.left() + (t / self.fim) as f32 * a.width();
                // The unit goes with the last number that fits.
                let ultimo = t + passo_x > self.fim + 1e-9;
                let rotulo = if ultimo {
                    format!("{t:.0} {unidade}")
                } else {
                    format!("{t:.0}")
                };
                let ancora = if ultimo && x > a.right() - 24.0 {
                    Align2::RIGHT_TOP
                } else {
                    Align2::CENTER_TOP
                };
                painter.text(
                    pos2(x, a.bottom() + 3.0),
                    ancora,
                    rotulo,
                    fonte.clone(),
                    fraco,
                );
                t += passo_x;
            }
            let x_agora = a.left() + (anim.t / self.fim).clamp(0.0, 1.0) as f32 * a.width();
            let passado = painter.with_clip_rect(Rect::from_min_max(
                a.min - vec2(0.0, 2.0),
                pos2(x_agora, a.bottom() + 1.0),
            ));
            let recorte = painter.with_clip_rect(a.expand(1.0));
            // The whole system last, over the queues.
            for l in self.linhas.iter().rev() {
                let Some(p) = (if da_base {
                    l.base.as_ref()
                } else {
                    Some(&l.pontos)
                }) else {
                    continue;
                };
                let cor = Self::cor(ui, l);
                let pts = caminho(p, self.fim, a, teto as f32);
                recorte.add(Shape::line(
                    pts.clone(),
                    Stroke::new(2.0, cor.gamma_multiply(0.35)),
                ));
                passado.add(Shape::line(pts, Stroke::new(2.0, cor)));
            }
            // The instant shown: a line with a small handle on top.
            let tinta = ui.visuals().strong_text_color();
            painter.line_segment(
                [pos2(x_agora, a.top() - 2.0), pos2(x_agora, a.bottom())],
                Stroke::new(1.0, tinta),
            );
            painter.add(Shape::convex_polygon(
                vec![
                    pos2(x_agora - 5.0, a.top() - 7.0),
                    pos2(x_agora + 5.0, a.top() - 7.0),
                    pos2(x_agora, a.top() - 1.0),
                ],
                tinta,
                Stroke::NONE,
            ));
        };
        if let Some(a) = area_base {
            desenhar(a, true, Some(texto::missao_estado_inicial()));
            desenhar(area_tent, false, Some(texto::missao_sua_tentativa()));
        } else {
            desenhar(area_tent, false, None);
        }

        // Hover: a hairline at the pointer and every series at that instant.
        if let Some((na_base, t)) = sobre {
            let a = if na_base {
                area_base.unwrap_or(area_tent)
            } else {
                area_tent
            };
            let x = a.left() + (t / self.fim) as f32 * a.width();
            if !resp.dragged() {
                painter.line_segment(
                    [pos2(x, a.top()), pos2(x, a.bottom())],
                    Stroke::new(1.0, fraco),
                );
            }
            let linhas: Vec<(Color32, u32, &str)> = self
                .linhas
                .iter()
                .filter_map(|l| {
                    let p = if na_base { l.base.as_ref()? } else { &l.pontos };
                    Some((Self::cor(ui, l), valor_em(p, t), l.nome.as_str()))
                })
                .collect();
            let cabecalho = texto::f(
                texto::grafico_instante(),
                &[&fmt_num(t, casas_do_tempo(self.fim)), &unidade],
            );
            let estado = dois.then(|| {
                if na_base {
                    texto::missao_estado_inicial()
                } else {
                    texto::missao_sua_tentativa()
                }
            });
            resp.clone().on_hover_ui_at_pointer(|ui| {
                ui.label(RichText::new(cabecalho).strong());
                if let Some(e) = estado {
                    ui.label(RichText::new(e).weak());
                }
                for (cor, v, nome) in linhas {
                    ui.horizontal(|ui| {
                        let (r, p) = ui.allocate_painter(vec2(14.0, 12.0), Sense::hover());
                        p.line_segment(
                            [r.rect.left_center(), r.rect.right_center()],
                            Stroke::new(2.0, cor),
                        );
                        ui.label(RichText::new(format!("{v}")).strong());
                        ui.label(nome);
                    });
                }
            });
        }
        resp.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);

        self.tabela(ui);
    }

    /// The numbers of the chart for who reads a table: the mean over time and the maximum
    /// of each series, in the initial state and in the attempt.
    fn tabela(&self, ui: &mut Ui) {
        ui.add_space(4.0);
        egui::Grid::new("grafico_numeros")
            .striped(true)
            .show(ui, |ui| {
                let mut cabecalho = vec![texto::grafico_serie()];
                if self.tem_base {
                    cabecalho.push(texto::grafico_media_inicial());
                }
                cabecalho.push(texto::grafico_media_tentativa());
                if self.tem_base {
                    cabecalho.push(texto::grafico_maximo_inicial());
                }
                cabecalho.push(texto::grafico_maximo_tentativa());
                for h in cabecalho {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for l in &self.linhas {
                    ui.label(&l.nome);
                    if self.tem_base {
                        ui.label(
                            l.base
                                .as_ref()
                                .map_or("-".into(), |b| fmt_num(media(b, self.fim), 1)),
                        );
                    }
                    ui.label(fmt_num(media(&l.pontos, self.fim), 1));
                    if self.tem_base {
                        ui.label(
                            l.base
                                .as_ref()
                                .map_or("-".into(), |b| format!("{}", maximo(b))),
                        );
                    }
                    ui.label(format!("{}", maximo(&l.pontos)));
                    ui.end_row();
                }
            });
    }
}

/// Decimal places of an instant, by the length of the run.
fn casas_do_tempo(fim: f64) -> u32 {
    if fim >= 100.0 { 0 } else { 1 }
}

/// A round step (1, 2 or 5 times a power of ten) that divides `max` into about `partes`.
pub fn passo_bonito(max: f64, partes: f64) -> f64 {
    let bruto = (max / partes).max(1e-9);
    let potencia = 10f64.powf(bruto.log10().floor());
    for m in [1.0, 2.0, 5.0, 10.0] {
        if m * potencia >= bruto - 1e-12 {
            return m * potencia;
        }
    }
    10.0 * potencia
}

/// The step function as a line on the screen. With more points than the chart has columns
/// of pixels, each column keeps its first, lowest, highest and last value: the line looks
/// the same and costs the width of the chart.
pub fn caminho(p: &[(f64, u32)], fim: f64, a: Rect, teto: f32) -> Vec<Pos2> {
    let x = |t: f64| a.left() + (t / fim).clamp(0.0, 1.0) as f32 * a.width();
    let y = |n: u32| a.bottom() - n as f32 / teto * a.height();
    let mut v = Vec::new();
    if p.len() as f32 <= 3.0 * a.width() {
        for (i, (t, n)) in p.iter().enumerate() {
            if i > 0 {
                v.push(pos2(x(*t), y(p[i - 1].1)));
            }
            v.push(pos2(x(*t), y(*n)));
        }
        if let Some(u) = p.last() {
            v.push(pos2(a.right(), y(u.1)));
        }
        return v;
    }
    let colunas = a.width().ceil().max(1.0) as usize;
    let (mut i, mut atual) = (0, 0u32);
    for c in 0..colunas {
        let ate = fim * (c + 1) as f64 / colunas as f64;
        let xc = a.left() + (c as f32 + 0.5) * a.width() / colunas as f32;
        let primeiro = atual;
        let (mut menor, mut maior) = (atual, atual);
        while i < p.len() && p[i].0 < ate {
            atual = p[i].1;
            menor = menor.min(atual);
            maior = maior.max(atual);
            i += 1;
        }
        for n in [primeiro, menor, maior, atual] {
            v.push(pos2(xc, y(n)));
        }
    }
    v
}

/// The line of the run under the scene: how far the playback is, and a click or a drag
/// takes it to another instant.
pub fn linha_do_tempo(ui: &mut Ui, anim: &mut Animacao) {
    let (resp, p): (_, Painter) =
        ui.allocate_painter(vec2(ui.available_width(), 14.0), Sense::click_and_drag());
    let trilho = Rect::from_min_max(
        pos2(resp.rect.left() + 6.0, resp.rect.center().y - 2.0),
        pos2(resp.rect.right() - 6.0, resp.rect.center().y + 2.0),
    );
    let fim = anim.replay.stop_time.max(1e-9);
    if let Some(pos) = resp.interact_pointer_pos() {
        let f = ((pos.x - trilho.left()) / trilho.width()).clamp(0.0, 1.0) as f64;
        anim.ir_para(f * fim);
        anim.pausado = true;
    }
    let x = trilho.left() + (anim.t / fim).clamp(0.0, 1.0) as f32 * trilho.width();
    p.rect_filled(
        trilho,
        CornerRadius::same(2),
        ui.visuals().widgets.noninteractive.bg_stroke.color,
    );
    p.rect_filled(
        Rect::from_min_max(trilho.min, pos2(x, trilho.bottom())),
        CornerRadius::same(2),
        crate::ROXO,
    );
    p.circle(
        pos2(x, trilho.center().y),
        5.5,
        crate::ROXO,
        Stroke::new(1.5, Color32::WHITE),
    );
    resp.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passos_redondos() {
        assert_eq!(passo_bonito(480.0, 5.0), 100.0);
        assert_eq!(passo_bonito(7200.0, 5.0), 2000.0);
        assert_eq!(passo_bonito(7.0, 4.0), 2.0);
        assert_eq!(passo_bonito(23.0, 4.0), 10.0);
        assert_eq!(passo_bonito(3.0, 4.0), 1.0);
    }

    #[test]
    fn caminho_em_degraus_e_por_coluna() {
        let a = Rect::from_min_size(pos2(10.0, 0.0), vec2(100.0, 50.0));
        let p: Pontos = vec![(0.0, 0), (5.0, 2), (8.0, 1)];
        let v = caminho(&p, 10.0, a, 2.0);
        // Flat, up at 5, flat, down at 8, flat to the end.
        assert_eq!(
            v,
            vec![
                pos2(10.0, 50.0),
                pos2(60.0, 50.0),
                pos2(60.0, 0.0),
                pos2(90.0, 0.0),
                pos2(90.0, 25.0),
                pos2(110.0, 25.0),
            ]
        );
        // Many more points than pixels: four per column, and the extremes are kept.
        let denso: Pontos = (0..5000)
            .map(|i| (i as f64 / 500.0, (i % 7) as u32))
            .collect();
        let v = caminho(&denso, 10.0, a, 6.0);
        assert_eq!(v.len(), 400);
        assert!(v.iter().any(|q| (q.y - 0.0).abs() < 1e-3));
        assert!(v.iter().any(|q| (q.y - 50.0).abs() < 1e-3));
    }
}
