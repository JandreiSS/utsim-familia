//! The drawn statement at the top of a mission: the 3D picture of the process with the cards
//! of the problem pinned to its objects (`utsim_ensino_core::cena`). The values are live:
//! the loads follow the tasks the student drags, the measures show the result after the run.
//!
//! After a run the picture is the stage of the replay (the live scene): the items pile up
//! at the queues and move between the objects, each machine carries a tag with its state
//! (the word, never the colour alone) and the share of the time it was busy so far, and
//! each exit counts what left. A card whose content changes glows for a moment, and a
//! number runs to its new value.

use egui::{
    Align2, Color32, CornerRadius, FontId, Galley, Id, Painter, Pos2, Rect, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Ui, pos2, vec2,
};
use std::collections::BTreeMap;
use std::sync::Arc;
use utsim_core::State;
use utsim_ensino_core::cena::{Carga, Cena, Conteudo, TipoCartao, conteudo};
use utsim_ensino_core::missao::{Decisoes, Objetivo};
use utsim_ensino_core::nota::{Resultado, fmt_num};
use utsim_ensino_core::pacote::MissaoCarregada;

use crate::texto;
use crate::vista2d::{Animacao, cor_estado, peso_estado, trabalha};

/// The colours of the models of a mix, in their order (the same of the products in the
/// picture would be better, but the picture is fixed: the colour is in the chips).
const MODELOS: [Color32; 4] = [
    Color32::from_rgb(26, 107, 217),
    Color32::from_rgb(232, 126, 20),
    Color32::from_rgb(46, 160, 90),
    Color32::from_rgb(140, 82, 200),
];
const ALERTA: Color32 = Color32::from_rgb(214, 48, 49);
const OK: Color32 = Color32::from_rgb(46, 160, 90);
const TINTA: Color32 = Color32::from_rgb(28, 34, 44);
const APAGADO: Color32 = Color32::from_rgb(96, 104, 116);
const PAPEL: Color32 = Color32::from_rgba_premultiplied(250, 251, 252, 245);
const PERGUNTA: Color32 = Color32::from_rgba_premultiplied(255, 249, 219, 245);
const NEUTRO: Color32 = Color32::from_rgb(52, 60, 72);

fn textura(ui: &Ui, chave: &str, png: &[u8]) -> Option<TextureHandle> {
    let id = Id::new(("cena", chave));
    if let Some(t) = ui.ctx().data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(t);
    }
    let img = utsim_ui_tema::familia::imagem_png(png)?;
    let lado = ui.ctx().input(|i| i.max_texture_side);
    if img.size[0] > lado || img.size[1] > lado {
        return None;
    }
    let t = ui
        .ctx()
        .load_texture(format!("cena-{chave}"), img, TextureOptions::LINEAR);
    ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
    Some(t)
}

/// One line of a card: a piece of text, or a coloured chip.
enum Linha {
    Fraca(String),
    Forte(String),
    Chip {
        texto: String,
        cor: Color32,
        alerta: bool,
    },
}

/// A laid-out line of a card, with the colour and the alert of its chip (when it is one).
type LinhaPronta = (Arc<Galley>, Option<(Color32, bool)>);

struct Bloco {
    ancora: Pos2,
    abaixo: bool,
    /// A label on the floor (a machine of a layout): right over its anchor, without a stem.
    rente: bool,
    fundo: Color32,
    borda: Option<Color32>,
    linhas: Vec<LinhaPronta>,
    tamanho: egui::Vec2,
    /// From 1 (the content has just changed) down to 0: the glow around the card.
    brilho: f32,
    /// The lever the card moves, with its value: the card has the minus and the plus.
    alavanca: Option<(String, f64)>,
}

/// The side of a button of a lever card, and the gap around it.
const BOTAO: f32 = 22.0;
const VAO_BOTAO: f32 = 4.0;

/// What the scene shows besides the picture and the cards of the mission.
#[derive(Default)]
pub struct Palco<'a> {
    /// The result of the run, for the cards of the measures.
    pub resultado: Option<&'a Resultado>,
    /// The replay that plays over the picture (see [`viva`]).
    pub viva: Option<&'a Animacao>,
    /// The limit of the height of the picture: the scene pinned at the top of the mission
    /// leaves room for the rest, and is centred.
    pub altura: Option<f32>,
    /// One day of factory (the live sample): its number and the value of each measure of
    /// the mission in it. A measure without a result of a run shows the value of the day.
    pub dia: Option<(u32, &'a [Option<f64>])>,
    /// The cards of the levers have the minus and the plus.
    pub botoes: bool,
    /// The objects the student may click to answer a prediction.
    pub alvos: Option<&'a Alvos>,
    /// What the second hint points at: a ring that pulses on each object, with a tag.
    pub destaque: Option<&'a Destaque>,
    /// The object of the model an automatic hint talks about, shown for a moment.
    pub foco: Option<&'a str>,
}

/// The objects a hint points at on the scene.
pub struct Destaque {
    /// Objects of the model.
    pub objetos: Vec<String>,
    /// What to look at there ("look at the busy time").
    pub rotulo: &'static str,
    /// The tag goes on the object, under its state (a machine), and not on the floor
    /// under it (a queue).
    pub no_alto: bool,
}

/// The colour of a question and of what a hint points at.
const AMBAR: Color32 = Color32::from_rgb(214, 158, 46);

/// A prediction answered on the scene (`utsim_ensino_core::cena::alvos_da_previsao`).
pub struct Alvos {
    /// The id of the prediction.
    pub id: String,
    /// Per option: its index, the anchor of its object and its label.
    pub opcoes: Vec<(usize, String, String)>,
    /// The option the student picked.
    pub escolhida: Option<usize>,
    /// The right option, once a result says it.
    pub certa: Option<usize>,
    /// The predictions are locked: nothing to click.
    pub travada: bool,
    /// The option picked is the one the class voted the most (class mode), not the
    /// answer of one student.
    pub da_turma: bool,
}

/// What came out of drawing the scene.
#[derive(Default)]
pub struct Desenho {
    /// The tags of the live scene are short, without the word of the state: the caller
    /// shows the legend of the colours.
    pub curta: bool,
    /// The levers the student moved on the scene in this frame: the id and the new value.
    pub mudancas: Vec<(String, f64)>,
    /// The option of a prediction the student clicked on the scene: its id and the index.
    pub previsao: Option<(String, usize)>,
}

/// How long a card glows after its content changes, and a number takes to reach its new
/// value, in seconds.
const BRILHO: f64 = 0.9;
const CORRIDA: f32 = 0.45;

/// The glow of the card `id` now: its content (`marca`) is compared with the one of the
/// frame before. A card seen for the first time does not glow.
fn brilho(ui: &Ui, id: Id, marca: u64) -> f32 {
    let agora = ui.input(|i| i.time);
    let mudou = ui.ctx().data_mut(|d| {
        let e = d.get_temp_mut_or_insert_with(id, || (marca, f64::NEG_INFINITY));
        if e.0 != marca {
            *e = (marca, agora);
        }
        e.1
    });
    let b = (1.0 - (agora - mudou) / BRILHO).clamp(0.0, 1.0) as f32;
    if b > 0.0 {
        ui.ctx().request_repaint();
    }
    b
}

/// The content with its number on the way to the new value (the measure after a run, a
/// value that follows the decisions).
fn em_corrida(ui: &Ui, id: Id, c: Conteudo) -> Conteudo {
    let corre = |x: f64| {
        let v = ui.ctx().animate_value_with_time(id, x as f32, CORRIDA) as f64;
        // The end is the number itself, not its 32-bit copy.
        if (v - x).abs() <= x.abs() * 1e-6 + 1e-9 {
            x
        } else {
            v
        }
    };
    match c {
        Conteudo::Metrica {
            rotulo,
            unidade,
            casas,
            objetivo,
            meta,
            valor: Some(x),
            ok,
        } => Conteudo::Metrica {
            rotulo,
            unidade,
            casas,
            objetivo,
            meta,
            valor: Some(corre(x)),
            ok,
        },
        Conteudo::Valor {
            rotulo,
            valor,
            unidade,
            casas,
        } => Conteudo::Valor {
            rotulo,
            valor: corre(valor),
            unidade,
            casas,
        },
        outro => outro,
    }
}

/// Whether the replay can play on the picture of the mission: at least half of the queues
/// and machines that ran are in it. A delivered model with other names, or a mission
/// without a scene, plays on the scheme of boxes instead.
pub fn viva(mc: &MissaoCarregada, d: &Decisoes, replay: &utsim_model::replay::Replay) -> bool {
    let Some(cc) = &mc.cena else {
        return false;
    };
    let (mut total, mut na_imagem) = (0usize, 0usize);
    for b in &replay.blocks {
        if b.kind != "Queue" && !trabalha(&b.kind) {
            continue;
        }
        total += 1;
        if cc
            .ancoras
            .nos
            .contains_key(&Cena::ancora_de_objeto(&mc.missao, &b.name, d))
        {
            na_imagem += 1;
        }
    }
    na_imagem > 0 && 2 * na_imagem >= total
}

/// What the live scene shows at one anchor: the blocks of the replay drawn there (the
/// copies of a machine of a layout are one machine).
struct Lugar {
    kind: String,
    conteudo: usize,
    estado: State,
    ocupacao: Option<f64>,
    servidores: usize,
    entradas: usize,
}

/// One item of the replay: a small crate in the colour of the app, apart from the
/// products painted in the picture.
fn peca(p: &Painter, centro: Pos2, lado: f32) {
    let r = Rect::from_center_size(centro, vec2(lado, lado));
    p.rect(
        r,
        CornerRadius::same(2),
        crate::ROXO,
        Stroke::new(1.0, Color32::WHITE),
        StrokeKind::Inside,
    );
}

/// The font of the tags of the live scene.
fn fonte_etiqueta() -> FontId {
    FontId::proportional(12.5)
}

/// A small tag with white text on `fundo`, centred at `centro`; `barra` (0 to 1) fills a
/// line along its bottom. It takes the nearest place, one or two steps below or above, that
/// covers nothing in `ocupados` (the cards and the tags already placed), and stays where it
/// is when there is none. `largura` is the room it keeps: the widest text the tag can show,
/// so a neighbour does not jump when the state changes the word.
fn etiqueta(
    p: &Painter,
    centro: Pos2,
    t: &str,
    fundo: Color32,
    barra: Option<f32>,
    largura: f32,
    ocupados: &mut Vec<Rect>,
) {
    let g = p.layout_no_wrap(t.to_string(), fonte_etiqueta(), Color32::WHITE);
    let altura = g.size().y + 7.0;
    let base = Rect::from_center_size(centro, vec2(largura.max(g.size().x + 14.0), altura));
    // A free place near the centre, and not one cut by the upper or the lower edge of the
    // scene (the tag of a prediction on a station at the foot of the picture).
    let recorte = p.clip_rect();
    let lugar = [0.0, 1.0, -1.0, 2.0, -2.0, 3.0]
        .iter()
        .map(|k| base.translate(vec2(0.0, k * (altura + 3.0))))
        .find(|r| {
            r.top() >= recorte.top()
                && r.bottom() <= recorte.bottom()
                && !ocupados.iter().any(|o| o.intersects(*r))
        })
        .unwrap_or(base);
    ocupados.push(lugar);
    let r = Rect::from_center_size(lugar.center(), g.size() + vec2(14.0, 7.0));
    p.rect(
        r,
        CornerRadius::same(8),
        fundo,
        Stroke::new(1.0, Color32::from_white_alpha(200)),
        StrokeKind::Outside,
    );
    if let Some(f) = barra {
        let trilho = Rect::from_min_max(
            pos2(r.left() + 6.0, r.bottom() - 3.5),
            pos2(r.right() - 6.0, r.bottom() - 1.5),
        );
        p.rect_filled(trilho, CornerRadius::same(1), Color32::from_black_alpha(70));
        let mut cheio = trilho;
        cheio.set_width(trilho.width() * f.clamp(0.0, 1.0));
        p.rect_filled(cheio, CornerRadius::same(1), Color32::WHITE);
    }
    p.galley(
        r.center() - g.size() / 2.0 - vec2(0.0, 1.0),
        g,
        Color32::WHITE,
    );
}

/// Draws the replay at its instant over the picture: `ponto` gives the place on the screen
/// of an anchor of the picture, `s` is the scale the picture is drawn at and `cartoes` are
/// the cards, which the tags keep clear of. Returns whether the tags are short (machines
/// too close for the word of the state: the tag has the share of busy time in the colour
/// of the state, and the caller shows the words of the colours).
fn pintar_viva(
    p: &Painter,
    a: &Animacao,
    mc: &MissaoCarregada,
    d: &Decisoes,
    ponto: &dyn Fn(&str) -> Option<Pos2>,
    s: f32,
    cartoes: &[Rect],
) -> bool {
    let nomes: Vec<String> = a
        .replay
        .blocks
        .iter()
        .map(|b| Cena::ancora_de_objeto(&mc.missao, &b.name, d))
        .collect();
    // On the floor: the foot of the object, or its only anchor.
    let chao = |no: &str| ponto(&format!("{no}@pe")).or_else(|| ponto(no));
    let mut lugares: BTreeMap<&str, Lugar> = BTreeMap::new();
    for (i, b) in a.replay.blocks.iter().enumerate() {
        if matches!(b.kind.as_str(), "Dispatcher" | "Transporter") || ponto(&nomes[i]).is_none() {
            continue;
        }
        let l = lugares.entry(nomes[i].as_str()).or_insert(Lugar {
            kind: b.kind.clone(),
            conteudo: 0,
            estado: State::Idle,
            ocupacao: None,
            servidores: 0,
            entradas: 0,
        });
        l.conteudo += a.conteudo[i];
        l.entradas += a.entradas[i];
        if peso_estado(a.estados[i]) > peso_estado(l.estado) {
            l.estado = a.estados[i];
        }
        if trabalha(&b.kind) {
            l.kind = b.kind.clone();
            l.servidores = l.servidores.max(a.servidores(i).unwrap_or(1));
            if let Some(o) = a.ocupacao(i) {
                l.ocupacao = Some((l.ocupacao.unwrap_or(0.0) + o).min(1.0));
            }
        }
    }
    let lado = (22.0 * s).clamp(8.0, 12.0);
    let passo = lado + 2.0;
    // Left to right and top to bottom, so each tag keeps its place from frame to frame.
    let mut ordem: Vec<(&str, &Lugar, Pos2)> = lugares
        .iter()
        .filter_map(|(no, l)| Some((*no, l, chao(no)?)))
        .collect();
    ordem.sort_by(|x, y| x.2.x.total_cmp(&y.2.x).then(x.2.y.total_cmp(&y.2.y)));
    let mut ocupados: Vec<Rect> = cartoes.to_vec();
    // The room of a state tag: its widest text.
    let largura_estado = [
        texto::vista_trabalhando(),
        texto::vista_ociosa(),
        texto::vista_bloqueada(),
        texto::vista_parada(),
        texto::vista_setup(),
    ]
    .iter()
    .map(|e| {
        p.layout_no_wrap(
            texto::f(texto::cena_viva_estado(), &[e, &"100"]),
            fonte_etiqueta(),
            Color32::WHITE,
        )
        .size()
        .x
    })
    .fold(0.0, f32::max)
        + 14.0;
    // Machines closer than a tag with the word (the stations of a balanced line): short tags.
    let altos: Vec<Pos2> = ordem
        .iter()
        .filter(|(_, l, _)| trabalha(&l.kind))
        .map(|(no, _, pe)| ponto(no).unwrap_or(*pe))
        .collect();
    let curta = altos.iter().enumerate().any(|(i, x)| {
        altos[i + 1..]
            .iter()
            .any(|y| (x.x - y.x).abs() < largura_estado + 4.0 && (x.y - y.y).abs() < 24.0)
    });
    let largura_estado = if curta {
        p.layout_no_wrap(
            texto::f(texto::cena_viva_ocupacao(), &[&"100"]),
            fonte_etiqueta(),
            Color32::WHITE,
        )
        .size()
        .x + 14.0
    } else {
        largura_estado
    };
    // The light on the floor under each machine, in the colour of its state.
    for (no, l) in &lugares {
        if !trabalha(&l.kind) {
            continue;
        }
        let Some(pe) = chao(no) else { continue };
        let (cor, _) = cor_estado(&l.kind, l.estado, l.conteudo);
        let raio = vec2(78.0 * s, 22.0 * s);
        p.add(egui::epaint::EllipseShape::filled(
            pe,
            raio,
            cor.gamma_multiply(0.30),
        ));
        p.add(egui::epaint::EllipseShape::stroke(
            pe,
            raio,
            Stroke::new(2.5, cor),
        ));
    }
    // The items on their way, in a low arc: the last two of each path (at a high speed
    // many leave within the time of one move, and a line of them says nothing).
    let mut no_caminho: BTreeMap<(usize, usize), u8> = BTreeMap::new();
    let movendo: Vec<(usize, usize, f32)> = a.em_movimento().collect();
    for (de, para, f) in movendo.into_iter().rev() {
        let (Some(pa), Some(pb)) = (chao(&nomes[de]), chao(&nomes[para])) else {
            continue;
        };
        if nomes[de] == nomes[para] {
            continue;
        }
        let vez = no_caminho.entry((de, para)).or_insert(0);
        *vez += 1;
        if *vez > 2 {
            continue;
        }
        let salto = (f * std::f32::consts::PI).sin() * 7.0;
        peca(p, pa + (pb - pa) * f - vec2(0.0, lado / 2.0 + salto), lado);
    }
    for (no, l, pe) in ordem {
        if trabalha(&l.kind) {
            // The items being worked on, side by side at the foot of the machine.
            let n = l.conteudo.min(6);
            for k in 0..n {
                let x = pe.x + (k as f32 - (n as f32 - 1.0) / 2.0) * passo;
                peca(p, pos2(x, pe.y - lado / 2.0), lado);
            }
            let (cor, estado) = cor_estado(&l.kind, l.estado, l.conteudo);
            let t = match l.ocupacao {
                Some(o) if curta => {
                    texto::f(texto::cena_viva_ocupacao(), &[&format!("{:.0}", 100.0 * o)])
                }
                Some(o) => texto::f(
                    texto::cena_viva_estado(),
                    &[&estado, &format!("{:.0}", 100.0 * o)],
                ),
                None => estado.to_string(),
            };
            // Under the anchor of the top, where the stem of a card ends.
            let alto = ponto(no).unwrap_or(pe) + vec2(0.0, 15.0);
            etiqueta(
                p,
                alto,
                &t,
                cor,
                l.ocupacao.map(|o| o as f32),
                largura_estado,
                &mut ocupados,
            );
        } else if l.kind == "Sink" {
            etiqueta(
                p,
                pe + vec2(0.0, 14.0),
                &texto::f(texto::cena_viva_sairam(), &[&l.entradas]),
                NEUTRO,
                None,
                0.0,
                &mut ocupados,
            );
        } else if l.conteudo > 0 {
            // The queue: rows of five from the floor up, and how many.
            let n = l.conteudo;
            for k in 0..n.min(15) {
                let (col, fila) = ((k % 5) as f32, (k / 5) as f32);
                peca(
                    p,
                    pos2(pe.x + (col - 2.0) * passo, pe.y - lado / 2.0 - fila * passo),
                    lado,
                );
            }
            p.text(
                pos2(pe.x + 3.0 * passo, pe.y - lado / 2.0),
                Align2::LEFT_CENTER,
                format!("{n}"),
                FontId::proportional(15.0),
                Color32::WHITE,
            );
        }
    }
    curta
}

fn numero(v: f64, casas: u32) -> String {
    fmt_num(v, casas)
}

fn linhas_de(c: &Conteudo, unidade: &str) -> (Vec<Linha>, Color32, Option<Color32>) {
    let alerta = c.alerta().then_some(ALERTA);
    match c {
        Conteudo::Estacao { n, tarefas, cargas } => {
            let mut v = vec![Linha::Forte(texto::f(texto::cena_estacao(), &[n]))];
            v.push(Linha::Fraca(if tarefas.is_empty() {
                texto::cena_sem_tarefas().to_string()
            } else {
                tarefas.join(" ")
            }));
            for Carga {
                modelo,
                nome,
                valor,
                passa,
            } in cargas
            {
                let t = format!("{} {}", numero(*valor, 0), unidade);
                v.push(Linha::Chip {
                    texto: if nome.is_empty() {
                        texto::f(texto::cena_carga(), &[&t])
                    } else {
                        format!("{nome} {t}")
                    },
                    cor: modelo.map_or(NEUTRO, |k| MODELOS[k % MODELOS.len()]),
                    alerta: *passa,
                });
            }
            (v, PAPEL, alerta)
        }
        Conteudo::Alavanca { rotulo, valor } => (
            vec![Linha::Fraca(rotulo.clone()), Linha::Forte(valor.clone())],
            PAPEL,
            None,
        ),
        Conteudo::Metrica {
            rotulo,
            unidade,
            casas,
            objetivo,
            meta,
            valor,
            ok,
        } => {
            let mut v = vec![Linha::Fraca(rotulo.clone())];
            let meta_txt = meta.map(|m| {
                let n = format!("{} {}", numero(m, *casas), unidade);
                match objetivo {
                    Objetivo::Maior => texto::f(texto::cena_meta_maior(), &[&n.trim()]),
                    Objetivo::Menor => texto::f(texto::cena_meta_menor(), &[&n.trim()]),
                }
            });
            match valor {
                Some(x) => {
                    v.push(Linha::Forte(
                        format!("{} {}", numero(*x, *casas), unidade)
                            .trim()
                            .to_string(),
                    ));
                    if let Some(t) = meta_txt {
                        v.push(Linha::Fraca(t));
                    }
                }
                None => v.push(Linha::Forte(
                    meta_txt.unwrap_or_else(|| texto::cena_simule().to_string()),
                )),
            }
            let borda = match ok {
                Some(true) => Some(OK),
                Some(false) => Some(ALERTA),
                None => None,
            };
            (v, PAPEL, borda)
        }
        Conteudo::Previsao { pergunta } => (
            vec![
                Linha::Fraca(texto::cena_previsao().to_string()),
                Linha::Forte(pergunta.clone()),
            ],
            PERGUNTA,
            Some(Color32::from_rgb(214, 158, 46)),
        ),
        Conteudo::Valor {
            rotulo,
            valor,
            unidade,
            casas,
        } => (
            vec![
                Linha::Fraca(rotulo.clone()),
                Linha::Forte(
                    format!("{} {}", numero(*valor, *casas), unidade)
                        .trim()
                        .to_string(),
                ),
            ],
            PAPEL,
            None,
        ),
        Conteudo::Texto(t) => (vec![Linha::Forte(t.clone())], PAPEL, None),
        Conteudo::Maquina { nome, fixa } => (
            vec![if *fixa {
                Linha::Fraca(nome.clone())
            } else {
                Linha::Forte(nome.clone())
            }],
            PAPEL,
            None,
        ),
    }
}

/// Draws the scene of the mission, when it has one, at the width of `ui`, with what
/// `palco` asks for (the result, the replay, the day of the live sample, the buttons of
/// the levers).
pub fn desenhar(ui: &mut Ui, mc: &MissaoCarregada, d: &Decisoes, palco: &Palco) -> Desenho {
    let mut saida = Desenho::default();
    let Palco {
        resultado,
        viva,
        altura,
        dia,
        botoes,
        alvos,
        destaque,
        foco,
    } = *palco;
    let Some(cc) = &mc.cena else {
        return saida;
    };
    let Some(tex) = textura(ui, &format!("{}:{}", mc.missao.id, cc.cena.imagem), &cc.png) else {
        return saida;
    };
    let missao = &mc.missao;
    // The numbers of the problem that are not on an object: the takt and the mix.
    if let Some(b) = &missao.balanceamento {
        ui.horizontal_wrapped(|ui| {
            chip_ui(
                ui,
                &texto::f(
                    texto::cena_takt(),
                    &[&format!("{} {}", numero(b.takt, 0), cc.cena.unidade)],
                ),
                NEUTRO,
            );
            let total: f64 = b.mix.iter().map(|m| m.parcela).sum();
            for (k, m) in b.mix.iter().enumerate() {
                chip_ui(
                    ui,
                    &texto::f(
                        texto::cena_parcela(),
                        &[&numero(100.0 * m.parcela / total, 0), &m.nome],
                    ),
                    MODELOS[k % MODELOS.len()],
                );
            }
            ui.colored_label(ALERTA, texto::cena_passa_takt());
        });
    }
    let a = &cc.ancoras;
    // At most 80 % of the size of the picture in pixels: a narrow scene is not blown up.
    let mut largura = ui.available_width().min(a.largura as f32 * 0.8);
    if let Some(h) = altura {
        // Not under 480 points wide: the cards keep their size and would pile up.
        largura = largura.min((h * a.largura as f32 / a.altura as f32).max(480.0));
    }
    let s = largura / a.largura as f32;
    // The cards are laid out first, in the coordinates of the picture (0, 0 at its corner);
    // the drawing then grows above and below the picture as far as they go.
    let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(largura, a.altura as f32 * s));
    let medidor = ui.painter().clone();
    let fonte = FontId::proportional(13.5);
    let fonte_forte = FontId::proportional(14.5);
    let largura_max = 260.0;
    let mut blocos: Vec<Bloco> = Vec::new();
    for (k, c) in cc.cena.cartoes.iter().enumerate() {
        let no = utsim_ensino_core::cena::Cena::ancora(missao, c, d);
        let Some(p) = a.nos.get(&no) else { continue };
        let Some(mut ct) = conteudo(missao, c, d, resultado) else {
            continue;
        };
        // A measure with no result of a run shows the day of the live sample, marked as
        // one day: it is not the verdict (no green or red border).
        let mut do_dia = None;
        if let (TipoCartao::Metrica(nome), Conteudo::Metrica { valor, .. }, Some((n, vals))) =
            (&c.tipo, &mut ct, dia)
            && valor.is_none()
            && let Some(Some(x)) = missao
                .metricas
                .iter()
                .position(|m| &m.nome == nome)
                .and_then(|i| vals.get(i))
        {
            *valor = Some(*x);
            do_dia = Some(texto::f(texto::cena_viva_dia(), &[&(n + 1)]));
        }
        let id = Id::new(("cartao", &missao.id, k));
        let marca = egui::util::hash(format!("{ct:?}"));
        let brilho = brilho(ui, id, marca);
        let ct = em_corrida(ui, id.with("valor"), ct);
        let (mut linhas, fundo, borda) = linhas_de(&ct, &cc.cena.unidade);
        if let Some(t) = do_dia {
            linhas.push(Linha::Fraca(t));
        }
        // The lever of the card, for its minus and plus.
        let alavanca = match &c.tipo {
            TipoCartao::Alavanca(a) if botoes => missao.alavanca(a).map(|al| {
                let v = d.get(a).copied().unwrap_or(al.inicial());
                (a.clone(), v)
            }),
            _ => None,
        };
        let mut gs = Vec::new();
        let mut w: f32 = 0.0;
        let mut h: f32 = 0.0;
        for l in linhas {
            let (txt, cor, f, chip) = match l {
                Linha::Fraca(t) => (t, APAGADO, fonte.clone(), None),
                Linha::Forte(t) => (t, TINTA, fonte_forte.clone(), None),
                Linha::Chip { texto, cor, alerta } => (
                    texto,
                    Color32::WHITE,
                    fonte_forte.clone(),
                    Some((cor, alerta)),
                ),
            };
            let g = medidor.layout(txt, f, cor, largura_max);
            let extra = if chip.is_some() { 12.0 } else { 0.0 };
            w = w.max(g.size().x + extra);
            h += g.size().y + if chip.is_some() { 8.0 } else { 2.0 };
            gs.push((g, chip));
        }
        blocos.push(Bloco {
            ancora: r.min + vec2(p[0] as f32 * s, p[1] as f32 * s),
            abaixo: c.abaixo() && !matches!(ct, Conteudo::Maquina { .. }),
            rente: matches!(ct, Conteudo::Maquina { .. }),
            fundo,
            borda,
            linhas: gs,
            tamanho: vec2(
                w + 16.0
                    + if alavanca.is_some() {
                        2.0 * (BOTAO + VAO_BOTAO)
                    } else {
                        0.0
                    },
                (h + 10.0).max(if alavanca.is_some() {
                    BOTAO + 10.0
                } else {
                    0.0
                }),
            ),
            brilho,
            alavanca,
        });
    }
    // Left to right, each card goes over (or under) its anchor and climbs until it does
    // not cover a card already placed.
    let mut ordem: Vec<usize> = (0..blocos.len()).collect();
    ordem.sort_by(|i, j| blocos[*i].ancora.x.total_cmp(&blocos[*j].ancora.x));
    let mut postos: Vec<Rect> = Vec::new();
    let mut lugares = vec![Rect::NOTHING; blocos.len()];
    for i in ordem {
        let b = &blocos[i];
        let x = (b.ancora.x - b.tamanho.x / 2.0).clamp(
            r.left() + 4.0,
            (r.right() - b.tamanho.x - 4.0).max(r.left()),
        );
        let mut y = if b.abaixo {
            b.ancora.y + if b.rente { 2.0 } else { 16.0 }
        } else {
            b.ancora.y - if b.rente { 2.0 } else { 16.0 } - b.tamanho.y
        };
        let mut caixa = Rect::from_min_size(pos2(x, y), b.tamanho);
        for _ in 0..blocos.len() {
            let Some(o) = postos.iter().find(|o| o.expand(3.0).intersects(caixa)) else {
                break;
            };
            y = if b.abaixo {
                o.bottom() + 6.0
            } else {
                o.top() - 6.0 - b.tamanho.y
            };
            caixa = Rect::from_min_size(pos2(x, y), b.tamanho);
        }
        postos.push(caixa);
        lugares[i] = caixa;
    }
    let limites = lugares.iter().fold(r, |acc, c| acc.union(*c)).expand(4.0);
    let folga = if altura.is_some() {
        (ui.available_width() - limites.width()).max(0.0)
    } else {
        0.0
    };
    let (resp, painter) = ui.allocate_painter(limites.size() + vec2(folga, 0.0), Sense::hover());
    let desloca = resp.rect.min - limites.min + vec2(folga / 2.0, 0.0);
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.image(tex.id(), r.translate(desloca), uv, Color32::WHITE);
    // The machines of a layout, each moved from the reference cell to its cell, from the back
    // of the grid to the front (the cells higher in the picture are farther).
    if let Some(ar) = &missao.arranjo {
        let pos = ar.posicoes(&missao.completar(d));
        let ref_ = a.nos.get(&utsim_ensino_core::cena::ancora_celula(0));
        let mut pecas: Vec<(f32, Rect, TextureHandle)> = Vec::new();
        for (id, png) in &cc.maquinas {
            let (Some(cel), Some(r0)) = (pos.get(id), ref_) else {
                continue;
            };
            let Some(pc) = a.nos.get(&utsim_ensino_core::cena::ancora_celula(*cel)) else {
                continue;
            };
            let Some(t) = textura(ui, &format!("{}:{id}", mc.missao.id), png) else {
                continue;
            };
            let delta = vec2((pc[0] - r0[0]) as f32 * s, (pc[1] - r0[1]) as f32 * s);
            pecas.push((pc[1] as f32, r.translate(desloca + delta), t));
        }
        pecas.sort_by(|x, y| x.0.total_cmp(&y.0));
        let recorte = painter.with_clip_rect(r.translate(desloca));
        for (_, rect, t) in pecas {
            recorte.image(t.id(), rect, uv, Color32::WHITE);
        }
    }
    let ponto = |no: &str| {
        a.nos
            .get(no)
            .map(|p| r.min + desloca + vec2(p[0] as f32 * s, p[1] as f32 * s))
    };
    // The prediction answered on the scene: a ring on the floor of each object of the
    // question, and a click on the object picks it.
    if let Some(al) = alvos {
        let ambar = Color32::from_rgb(214, 158, 46);
        let mut ocupados: Vec<Rect> = lugares.iter().map(|c| c.translate(desloca)).collect();
        for (i, no, rotulo) in &al.opcoes {
            let Some(alto) = ponto(no) else { continue };
            let pe = ponto(&format!("{no}@pe")).unwrap_or(alto);
            let raio = vec2(96.0 * s, 28.0 * s);
            let area = Rect::from_min_max(
                pos2(pe.x - raio.x, alto.y.min(pe.y - raio.y)),
                pos2(pe.x + raio.x, pe.y + raio.y),
            );
            let resp = ui.interact(
                area,
                Id::new(("previsao", &missao.id, &al.id, i)),
                if al.travada {
                    Sense::hover()
                } else {
                    Sense::click()
                },
            );
            let (escolhida, certa) = (al.escolhida == Some(*i), al.certa == Some(*i));
            let sobre = resp.hovered() && !al.travada;
            if !al.travada || escolhida || certa {
                let cor = if certa { OK } else { ambar };
                if escolhida || certa || sobre {
                    painter.add(egui::epaint::EllipseShape::filled(
                        pe,
                        raio,
                        cor.gamma_multiply(0.22),
                    ));
                }
                painter.add(egui::epaint::EllipseShape::stroke(
                    pe,
                    raio,
                    Stroke::new(
                        if escolhida || certa || sobre {
                            3.0
                        } else {
                            1.5
                        },
                        cor,
                    ),
                ));
            }
            let abaixo = pe + vec2(0.0, raio.y + 11.0);
            let marca = match (escolhida, certa) {
                (true, true) if al.da_turma => Some((texto::cena_previsao_turma_certa(), OK)),
                (true, true) => Some((texto::cena_previsao_certa(), OK)),
                (false, true) => Some((texto::cena_previsao_resposta(), OK)),
                (true, false) if al.da_turma => Some((texto::cena_previsao_turma(), ambar)),
                (true, false) => Some((texto::cena_previsao_sua(), ambar)),
                (false, false) => None,
            };
            if let Some((t, cor)) = marca {
                etiqueta(&painter, abaixo, t, cor, None, 0.0, &mut ocupados);
            }
            if !al.travada {
                if resp.clicked() {
                    saida.previsao = Some((al.id.clone(), *i));
                }
                resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(rotulo);
            }
        }
    }
    if let Some(anim) = viva {
        let cartoes: Vec<Rect> = lugares.iter().map(|c| c.translate(desloca)).collect();
        saida.curta = pintar_viva(
            &painter.with_clip_rect(r.translate(desloca).expand(24.0)),
            anim,
            mc,
            d,
            &ponto,
            s,
            &cartoes,
        );
    }
    // What a hint points at, and the object of an automatic hint: a ring that pulses on
    // the floor of the object, over the replay and under the cards.
    if destaque.is_some() || foco.is_some() {
        let pulso = 0.5 + 0.5 * (ui.input(|i| i.time) * 5.0).sin() as f32;
        ui.ctx().request_repaint();
        let mut ocupados: Vec<Rect> = lugares.iter().map(|c| c.translate(desloca)).collect();
        let raio = vec2(104.0 * s, 31.0 * s);
        let no_chao = |objeto: &str| {
            let no = Cena::ancora_de_objeto(missao, objeto, d);
            let alto = ponto(&no)?;
            Some(ponto(&format!("{no}@pe")).unwrap_or(alto))
        };
        let no_alto = |objeto: &str| ponto(&Cena::ancora_de_objeto(missao, objeto, d));
        if let Some(dq) = destaque {
            for objeto in &dq.objetos {
                let Some(pe) = no_chao(objeto) else { continue };
                // On a machine the tag sits right under the tag of its state.
                let lugar = match no_alto(objeto).filter(|_| dq.no_alto) {
                    Some(alto) => alto + vec2(0.0, 38.0),
                    None => pe + vec2(0.0, raio.y + 11.0),
                };
                painter.add(egui::epaint::EllipseShape::stroke(
                    pe,
                    raio * (1.0 + 0.06 * pulso),
                    Stroke::new(3.0, AMBAR.gamma_multiply(0.45 + 0.55 * pulso)),
                ));
                etiqueta(&painter, lugar, dq.rotulo, AMBAR, None, 0.0, &mut ocupados);
            }
        }
        if let Some(pe) = foco.and_then(no_chao) {
            painter.add(egui::epaint::EllipseShape::filled(
                pe,
                raio,
                crate::ROXO.gamma_multiply(0.18),
            ));
            painter.add(egui::epaint::EllipseShape::stroke(
                pe,
                raio * (1.0 + 0.08 * pulso),
                Stroke::new(3.5, crate::ROXO.gamma_multiply(0.5 + 0.5 * pulso)),
            ));
        }
    }
    for (b, caixa) in blocos.iter().zip(&lugares) {
        let caixa = &caixa.translate(desloca);
        let ancora = b.ancora + desloca;
        let ponta = if b.abaixo {
            pos2(ancora.x, caixa.top())
        } else {
            pos2(ancora.x, caixa.bottom())
        }
        .clamp(caixa.min, caixa.max);
        if !b.rente {
            painter.line_segment([ponta, ancora], Stroke::new(2.0, Color32::WHITE));
            painter.circle_filled(ancora, 4.0, Color32::WHITE);
        }
        painter.rect(
            *caixa,
            CornerRadius::same(7),
            b.fundo,
            b.borda.map_or(Stroke::NONE, |c| Stroke::new(2.5, c)),
            StrokeKind::Inside,
        );
        if b.brilho > 0.0 {
            painter.rect_stroke(
                caixa.expand(2.0 + 4.0 * (1.0 - b.brilho)),
                CornerRadius::same(9),
                Stroke::new(3.0, crate::ROXO.gamma_multiply(b.brilho)),
                StrokeKind::Outside,
            );
        }
        // (the hint and the automatic hint were drawn above, under the cards)
        // The minus and the plus of a lever, at the right of its card.
        if let Some((id, v)) = &b.alavanca
            && let Some(al) = missao.alavanca(id)
        {
            let escolha = matches!(al, utsim_ensino_core::missao::Alavanca::Escolha { .. });
            for (k, (sentido, sinal)) in [
                (-1, if escolha { "‹" } else { "−" }),
                (1, if escolha { "›" } else { "+" }),
            ]
            .into_iter()
            .enumerate()
            {
                let canto = pos2(
                    caixa.right() - (2 - k) as f32 * (BOTAO + VAO_BOTAO),
                    caixa.center().y - BOTAO / 2.0,
                );
                let r = Rect::from_min_size(canto, vec2(BOTAO, BOTAO));
                let novo = al.vizinho(*v, sentido);
                let resp = ui.interact(
                    r,
                    Id::new(("alavanca", &missao.id, id, sentido)),
                    if novo.is_some() {
                        Sense::click()
                    } else {
                        Sense::hover()
                    },
                );
                let (fundo, tinta) = match (novo.is_some(), resp.hovered()) {
                    (false, _) => (Color32::from_rgb(236, 238, 242), Color32::from_gray(176)),
                    (true, true) => (crate::ROXO, Color32::WHITE),
                    (true, false) => (Color32::from_rgb(222, 226, 233), TINTA),
                };
                painter.rect_filled(r, CornerRadius::same(5), fundo);
                painter.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    sinal,
                    FontId::proportional(17.0),
                    tinta,
                );
                if let (true, Some(x)) = (resp.clicked(), novo) {
                    saida.mudancas.push((id.clone(), x));
                }
            }
        }
        let mut y = caixa.top() + 5.0;
        for (g, chip) in &b.linhas {
            match chip {
                Some((cor, alerta)) => {
                    let fundo = Rect::from_min_size(
                        pos2(caixa.left() + 6.0, y),
                        vec2(g.size().x + 12.0, g.size().y + 4.0),
                    );
                    painter.rect_filled(fundo, CornerRadius::same(5), *cor);
                    if *alerta {
                        painter.rect_stroke(
                            fundo.expand(2.0),
                            CornerRadius::same(6),
                            Stroke::new(2.5, ALERTA),
                            StrokeKind::Outside,
                        );
                    }
                    painter.galley(fundo.min + vec2(6.0, 2.0), g.clone(), Color32::WHITE);
                    y += g.size().y + 8.0;
                }
                None => {
                    painter.galley(pos2(caixa.left() + 8.0, y), g.clone(), TINTA);
                    y += g.size().y + 2.0;
                }
            }
        }
    }
    ui.add_space(4.0);
    saida
}

fn chip_ui(ui: &mut Ui, t: &str, cor: Color32) {
    egui::Frame::new()
        .fill(cor)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(t).color(Color32::WHITE).strong());
        });
}
