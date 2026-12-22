//! A janela "Créditos", igual em todos os apps: o que o app usa de outras pessoas e
//! projetos, com o autor, a licença, o endereço, onde é usado e o texto da licença.
//!
//! São três listas: a do próprio app ([`Credito`], o que ele traz de fora: imagens, dados,
//! modelos), as fontes que vão dentro do executável ([`fontes`], as do egui) e as bibliotecas
//! Rust, de um arquivo gerado por `scripts/creditos.py` a partir das dependências do app.
//!
//! ```no_run
//! # use utsim_ui_tema::creditos::{Credito, Creditos};
//! # fn exemplo(ui: &mut egui::Ui) {
//! // No estado do app (o arquivo vem de `scripts/creditos.sh`):
//! let mut creditos = Creditos::novo("UTSim Exemplo", r#"{"bibliotecas":[],"textos":[]}"#);
//! // No pé da barra lateral, no menu ou nas configurações:
//! creditos.botao(ui);
//! // Uma vez por quadro, com o que o app traz de fora (ou `&[]`):
//! let do_app = [Credito::novo("Mapa de relevo")
//!     .autor("Fulana")
//!     .licenca("CC BY 4.0")
//!     .endereco("https://example.org/mapa")
//!     .uso("O terreno da cena de exemplo.")
//!     .frase("Relevo: Fulana, CC BY 4.0.")];
//! creditos.janela(ui.ctx(), &do_app);
//! # }
//! ```
//!
//! O launcher não mostra esta janela.

use std::sync::Arc;

use egui::{Context, Label, RichText, Ui};
use serde::Deserialize;

use crate::texto::{TEXTOS, tx};

/// Uma coisa de outra pessoa ou projeto que o app usa.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Credito {
    pub nome: String,
    pub versao: String,
    pub autor: String,
    /// A licença como o autor a declara (`MIT OR Apache-2.0`, `CC BY 4.0`).
    pub licenca: String,
    /// A licença seguida, quando a declarada deixa escolher.
    pub usada: String,
    pub endereco: String,
    /// Onde o app usa.
    pub uso: String,
    /// A frase de atribuição que a licença ou o autor exige, tal como exigida.
    pub frase: String,
    /// Os textos da licença.
    pub textos: Vec<Arc<str>>,
    /// O texto é o padrão da licença: o pacote não trouxe o dele.
    pub texto_padrao: bool,
}

impl Credito {
    pub fn novo(nome: impl Into<String>) -> Credito {
        Credito {
            nome: nome.into(),
            ..Credito::default()
        }
    }

    pub fn versao(mut self, v: impl Into<String>) -> Self {
        self.versao = v.into();
        self
    }

    pub fn autor(mut self, v: impl Into<String>) -> Self {
        self.autor = v.into();
        self
    }

    pub fn licenca(mut self, v: impl Into<String>) -> Self {
        self.licenca = v.into();
        self
    }

    pub fn endereco(mut self, v: impl Into<String>) -> Self {
        self.endereco = v.into();
        self
    }

    pub fn uso(mut self, v: impl Into<String>) -> Self {
        self.uso = v.into();
        self
    }

    pub fn frase(mut self, v: impl Into<String>) -> Self {
        self.frase = v.into();
        self
    }

    /// O texto completo de uma licença (pode haver mais de um).
    pub fn texto(mut self, v: impl Into<Arc<str>>) -> Self {
        self.textos.push(v.into());
        self
    }

    /// Nome e versão.
    pub fn titulo(&self) -> String {
        if self.versao.is_empty() {
            self.nome.clone()
        } else {
            format!("{} {}", self.nome, self.versao)
        }
    }

    /// A licença por extenso: a declarada e, se for outra, a seguida.
    pub fn licenca_por_extenso(&self) -> String {
        if self.licenca.is_empty() {
            tx("creditos-sem_licenca").into()
        } else if self.usada.is_empty() || self.usada == self.licenca {
            self.licenca.clone()
        } else {
            TEXTOS.f(
                "creditos-usada_sob",
                &[
                    ("l", self.licenca.as_str().into()),
                    ("u", self.usada.as_str().into()),
                ],
            )
        }
    }

    fn casa(&self, busca: &str) -> bool {
        busca.is_empty()
            || [&self.nome, &self.autor, &self.licenca, &self.uso]
                .iter()
                .any(|t| t.to_lowercase().contains(busca))
    }

    /// As linhas com os dados, na língua de agora: rótulo e valor.
    fn linhas(&self) -> Vec<(&'static str, String)> {
        [
            ("creditos-autor", self.autor.clone()),
            ("creditos-licenca", self.licenca_por_extenso()),
            ("creditos-endereco", self.endereco.clone()),
            ("creditos-uso", self.uso.clone()),
            ("creditos-frase", self.frase.clone()),
        ]
        .into_iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(c, v)| (tx(c), v))
        .collect()
    }

    /// O crédito em texto puro.
    fn por_extenso(&self, saida: &mut String) {
        saida.push_str(&self.titulo());
        saida.push('\n');
        for (r, v) in self.linhas() {
            saida.push_str(&format!("{r}: {v}\n"));
        }
        for t in &self.textos {
            saida.push('\n');
            saida.push_str(t);
            saida.push('\n');
        }
        saida.push('\n');
    }
}

const APACHE: &str = include_str!("../licencas/Apache-2.0.txt");
const OFL: &str = include_str!("../licencas/OFL-1.1.txt");

/// As fontes embutidas no executável (as do egui). As do sistema, que o tema lê do disco de
/// quem usa, não vão dentro do app e não entram.
pub fn fontes() -> Vec<Credito> {
    vec![
        Credito::novo("Ubuntu Light")
            .versao("0.83")
            .autor("Dalton Maag Ltd, Canonical Ltd.")
            .licenca("Ubuntu Font Licence 1.0")
            .endereco("https://design.ubuntu.com/font")
            .uso(tx("creditos-fonte_texto"))
            .frase("Copyright 2011 Canonical Ltd. Licensed under the Ubuntu Font Licence 1.0")
            .texto(include_str!("../licencas/Ubuntu-font-1.0.txt")),
        Credito::novo("Hack Regular")
            .versao("3.003")
            .autor("Source Foundry Authors; Bitstream, Inc.")
            .licenca("MIT, Bitstream Vera License")
            .endereco("https://github.com/source-foundry/Hack")
            .uso(tx("creditos-fonte_mono"))
            .frase("Copyright (c) 2018 Source Foundry Authors / Copyright (c) 2003 by Bitstream, Inc. All Rights Reserved.")
            .texto(include_str!("../licencas/Hack.txt")),
        Credito::novo("Noto Emoji Regular")
            .versao("1.05")
            .autor("Google Inc., Monotype Design Team")
            .licenca("SIL Open Font License 1.1")
            .endereco("https://fonts.google.com/noto/specimen/Noto+Emoji")
            .uso(tx("creditos-fonte_simbolos"))
            .frase("Copyright 2013 Google Inc. All Rights Reserved.")
            .texto(OFL),
        Credito::novo("emoji-icon-font")
            .versao("1.1")
            .autor("John Slegers")
            .licenca("MIT")
            .endereco("https://github.com/jslegers/emoji-icon-font")
            .uso(tx("creditos-fonte_simbolos"))
            .frase("Copyright (c) 2014 John Slegers")
            .texto(include_str!("../licencas/emoji-icon-font.txt")),
    ]
}

/// A biblioteca padrão do Rust, que vai em todo executável e não aparece nas dependências (as
/// tabelas de caracteres dela são do Unicode).
fn rust() -> Credito {
    let mut c = Credito::novo("Rust (std)")
        .autor("The Rust Project contributors")
        .licenca("(MIT OR Apache-2.0) AND Unicode-3.0")
        .endereco("https://github.com/rust-lang/rust")
        .texto(APACHE)
        .texto(include_str!("../licencas/Unicode-3.0.txt"));
    c.usada = "Apache-2.0 AND Unicode-3.0".into();
    c
}

#[derive(Deserialize)]
struct Lista {
    bibliotecas: Vec<Biblioteca>,
    textos: Vec<String>,
}

#[derive(Deserialize)]
struct Biblioteca {
    nome: String,
    versao: String,
    autores: String,
    licenca: String,
    usada: String,
    endereco: String,
    textos: Vec<usize>,
    #[serde(default)]
    texto_padrao: bool,
}

/// Lê a lista gerada por `scripts/creditos.py`. O teste do app a confere com isto.
pub fn ler(json: &str) -> Result<Vec<Credito>, String> {
    let l: Lista = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let textos: Vec<Arc<str>> = l.textos.into_iter().map(Arc::from).collect();
    l.bibliotecas
        .into_iter()
        .map(|b| {
            Ok(Credito {
                textos: b
                    .textos
                    .iter()
                    .map(|i| {
                        textos
                            .get(*i)
                            .cloned()
                            .ok_or_else(|| format!("{}: texto {i}", b.nome))
                    })
                    .collect::<Result<_, String>>()?,
                nome: b.nome,
                versao: b.versao,
                autor: b.autores,
                licenca: b.licenca,
                usada: b.usada,
                endereco: b.endereco,
                texto_padrao: b.texto_padrao,
                ..Credito::default()
            })
        })
        .collect()
}

/// A janela "Créditos" de um app.
pub struct Creditos {
    app: &'static str,
    json: &'static str,
    /// Lidas na primeira vez que a janela abre.
    bibliotecas: Option<Vec<Credito>>,
    aberta: bool,
    busca: String,
}

impl Creditos {
    /// `json`: a lista das bibliotecas do app, `include_str!("../creditos.json")`.
    pub fn novo(app: &'static str, json: &'static str) -> Creditos {
        Creditos {
            app,
            json,
            bibliotecas: None,
            aberta: false,
            busca: String::new(),
        }
    }

    /// O botão "Créditos", que abre a janela (ou a fecha).
    pub fn botao(&mut self, ui: &mut Ui) -> egui::Response {
        let r = ui
            .small_button(tx("creditos-titulo"))
            .on_hover_text(tx("creditos-dica"));
        if r.clicked() {
            self.aberta = !self.aberta;
        }
        r
    }

    pub fn abrir(&mut self) {
        self.aberta = true;
    }

    pub fn fechar(&mut self) {
        self.aberta = false;
    }

    pub fn aberta(&self) -> bool {
        self.aberta
    }

    /// Desenha a janela, se estiver aberta. `do_app`: o que o app traz de fora além das
    /// fontes e das bibliotecas.
    pub fn janela(&mut self, ctx: &Context, do_app: &[Credito]) {
        if !self.aberta {
            return;
        }
        let bibliotecas = self.bibliotecas.get_or_insert_with(|| {
            let mut v = vec![rust()];
            v.extend(ler(self.json).unwrap_or_default());
            v
        });
        let fontes = fontes();
        let tela = ctx.content_rect().size();
        let mut aberta = true;
        egui::Window::new(tx("creditos-titulo"))
            .id(egui::Id::new("utsim_creditos"))
            .open(&mut aberta)
            .collapsible(false)
            .default_size([
                (tela.x - 40.0).clamp(200.0, 720.0),
                (tela.y - 80.0).clamp(160.0, 620.0),
            ])
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                ui.label(TEXTOS.f("creditos-intro", &[("app", self.app.into())]));
                ui.horizontal(|ui| {
                    let r = ui.label(tx("creditos-buscar"));
                    ui.add(egui::TextEdit::singleline(&mut self.busca).desired_width(220.0))
                        .labelled_by(r.id);
                    if ui
                        .button(tx("creditos-copiar"))
                        .on_hover_text(tx("creditos-copiar_dica"))
                        .clicked()
                    {
                        let mut t = format!("{} - {}\n\n", self.app, tx("creditos-titulo"));
                        for c in do_app.iter().chain(&fontes).chain(bibliotecas.iter()) {
                            c.por_extenso(&mut t);
                        }
                        ui.ctx().copy_text(t);
                    }
                });
                ui.separator();
                let busca = self.busca.trim().to_lowercase();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut algum = false;
                        for (titulo, lista, aberto) in [
                            (tx("creditos-do_app").to_string(), do_app, true),
                            (tx("creditos-fontes").to_string(), &fontes[..], true),
                            (
                                TEXTOS.f(
                                    "creditos-bibliotecas",
                                    &[("n", (bibliotecas.len() as i64).into())],
                                ),
                                &bibliotecas[..],
                                false,
                            ),
                        ] {
                            let v: Vec<&Credito> =
                                lista.iter().filter(|c| c.casa(&busca)).collect();
                            if v.is_empty() {
                                continue;
                            }
                            algum = true;
                            ui.add_space(6.0);
                            ui.heading(&titulo);
                            for c in v {
                                credito(ui, c, aberto);
                            }
                        }
                        if !algum {
                            ui.weak(tx("creditos-nada_achado"));
                        }
                    });
            });
        if !aberta || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.aberta = false;
        }
    }
}

/// Um texto que se seleciona e se copia.
fn selecionavel(ui: &mut Ui, t: impl Into<egui::WidgetText>) {
    ui.add(Label::new(t).selectable(true).wrap());
}

/// Um crédito: o nome e a licença na linha; dentro, os dados e o texto da licença.
fn credito(ui: &mut Ui, c: &Credito, aberto: bool) {
    let licenca = if c.licenca.is_empty() {
        tx("creditos-sem_licenca")
    } else {
        &c.licenca
    };
    egui::CollapsingHeader::new(format!("{} ({licenca})", c.titulo()))
        .id_salt(("credito", &c.nome, &c.versao))
        .default_open(aberto)
        .show(ui, |ui| {
            for (rotulo, valor) in c.linhas() {
                selecionavel(ui, format!("{rotulo}: {valor}"));
            }
            if c.endereco.starts_with("http") {
                ui.hyperlink_to(tx("creditos-abrir"), &c.endereco);
            }
            if !c.textos.is_empty() {
                egui::CollapsingHeader::new(tx("creditos-texto"))
                    .id_salt("texto")
                    .show(ui, |ui| {
                        if c.texto_padrao {
                            ui.weak(tx("creditos-texto_padrao"));
                        }
                        for t in &c.textos {
                            selecionavel(ui, RichText::new(&**t).monospace().small());
                            ui.add_space(6.0);
                        }
                    });
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXEMPLO: &str = r#"{"alvo":"x","bibliotecas":[
        {"nome":"alfa","versao":"1.2.3","autores":"Ana","licenca":"MIT OR Apache-2.0",
         "usada":"MIT","endereco":"https://example.org/alfa","textos":[0]},
        {"nome":"beta","versao":"0.1.0","autores":"","licenca":"","usada":"",
         "endereco":"https://crates.io/crates/beta","textos":[],"texto_padrao":true}
    ],"textos":["Copyright Ana"]}"#;

    /// As fontes dos créditos são as que o egui embute, nem mais nem menos: quando ele
    /// trocar uma, este teste falha e a lista se corrige.
    #[test]
    fn as_fontes_sao_as_embutidas() {
        let mut v: Vec<String> = egui::FontDefinitions::default()
            .font_data
            .keys()
            .cloned()
            .collect();
        v.sort();
        assert_eq!(
            v,
            [
                "Hack",
                "NotoEmoji-Regular",
                "Ubuntu-Light",
                "emoji-icon-font"
            ]
        );
        let f = fontes();
        assert_eq!(f.len(), v.len());
        for c in &f {
            assert!(
                c.textos[0].len() > 900,
                "{}: sem o texto da licença",
                c.nome
            );
            assert!(!c.autor.is_empty() && !c.frase.is_empty() && !c.uso.is_empty());
        }
    }

    #[test]
    fn a_lista_gerada() {
        utsim_idiomas::definir_nesta_thread(Some(utsim_idiomas::Idioma::PtBr));
        let v = ler(EXEMPLO).unwrap();
        assert_eq!(v[0].titulo(), "alfa 1.2.3");
        assert_eq!(&*v[0].textos[0], "Copyright Ana");
        assert_eq!(
            v[0].licenca_por_extenso(),
            "MIT OR Apache-2.0 (seguida aqui: MIT)"
        );
        assert_eq!(v[1].licenca_por_extenso(), "não declarada");
        assert!(ler(&EXEMPLO.replace("[0]", "[7]")).is_err());
        let mut t = String::new();
        v[0].por_extenso(&mut t);
        assert!(t.starts_with("alfa 1.2.3\nAutoria: Ana\n") && t.ends_with("Copyright Ana\n\n"));
        utsim_idiomas::definir_nesta_thread(None);
    }

    /// Abre nas cinco línguas, com busca, e Esc fecha.
    #[test]
    fn a_janela_abre_e_fecha() {
        for i in utsim_idiomas::Idioma::TODOS {
            utsim_idiomas::definir_nesta_thread(Some(i));
            let ctx = Context::default();
            let mut c = Creditos::novo("UTSim Teste", EXEMPLO);
            c.abrir();
            let app = [Credito::novo("Mapa").licenca("CC BY 4.0").autor("Bia")];
            let quadro = |c: &mut Creditos, eventos: Vec<egui::Event>| {
                let entrada = egui::RawInput {
                    events: eventos,
                    ..Default::default()
                };
                let mut s = ctx.run_ui(entrada, |ui| c.janela(ui.ctx(), &app));
                s.textures_delta.clear();
            };
            quadro(&mut c, vec![]);
            assert_eq!(c.bibliotecas.as_ref().unwrap().len(), 3);
            c.busca = "nada disto".into();
            quadro(&mut c, vec![]);
            assert!(c.aberta());
            let esc = egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            };
            quadro(&mut c, vec![esc]);
            assert!(!c.aberta());
        }
        utsim_idiomas::definir_nesta_thread(None);
    }
}
