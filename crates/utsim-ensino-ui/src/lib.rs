//! The screens of UTSim Ensino in egui, with no backend (`docs/plano_ensino_e_jogo.md`,
//! 5.1): the host gives the `Ui` each frame and an [`Executor`] for the runs, so the same
//! screens can live in the eframe window now and in the Godot bridge later.
//!
//! - [`App`]: navigation, identity, campaign map, glossary, settings;
//! - [`aula`]: the class mode, a mission led by the teacher on the projector;
//! - [`missao`]: the mission screen (statement, prediction, levers, results, hints) and
//!   the sandbox;
//! - [`cronometro`]: the stopwatch on the scene (the student times the cycles);
//! - [`paradas`]: the stops of the animation with a question;
//! - [`vista2d`]: the animated schematic view;
//! - [`turma`]: the student's class tab and the teacher's panel;
//! - [`voto`]: the student's side of a class led by the teacher (the votes by the app);
//! - [`texto`]: the text catalogue.

mod abertura;
pub mod aula;
pub mod cena;
pub mod cronometro;
pub mod editor;
pub mod grafico;
mod mapa;
pub mod missao;
pub mod paradas;
pub mod pecas;
pub mod previa;
pub mod texto;
pub mod trilha;
pub mod turma;
pub mod vista2d;
pub mod voto;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{Color32, RichText, Ui};
use utsim_ensino_core::campanha::carregar_campanha;
use utsim_ensino_core::pacote::{PacoteCarregado, carregar};
use utsim_ensino_core::progresso::Progresso;
use utsim_ensino_core::turma::{Aluno, registro_valido};
use utsim_ensino_store::diario::LerRegistro;
use utsim_ensino_store::perfil::{Config, Perfil};

/// The color of UTSim Ensino in the family (`#8A5CE6`, the launcher icon).
pub const ROXO: Color32 = Color32::from_rgb(0x8A, 0x5C, 0xE6);
/// Warnings that do not stop anything (a need of the package this version does not meet).
pub const AVISO: Color32 = Color32::from_rgb(240, 190, 80);

/// Runs jobs away from the screen (a thread in the eframe app, inline in tests).
pub trait Executor: Send + Sync {
    fn executar(&self, job: Box<dyn FnOnce() + Send>);
}

/// One thread per job.
pub struct Fios;

impl Executor for Fios {
    fn executar(&self, job: Box<dyn FnOnce() + Send>) {
        std::thread::spawn(job);
    }
}

/// Runs the job right away (headless tests).
pub struct NaHora;

impl Executor for NaHora {
    fn executar(&self, job: Box<dyn FnOnce() + Send>) {
        job();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tela {
    /// The opening screen: who is playing and what to do (the first screen of every start).
    Identidade,
    Mapa,
    Missao,
    /// A mission led in class, on the projector (teacher).
    Aula,
    /// The questions of the class the teacher is leading, to vote from this app (student).
    Voto,
    Areia,
    Glossario,
    Turma,
    Professor,
    /// The mission editor of the teacher.
    Editor,
    Ajustes,
}

pub struct App {
    pub perfil: Perfil,
    pub config: Config,
    pub pacote: Option<Arc<PacoteCarregado>>,
    pub erro_pacote: Vec<String>,
    pub progresso: Progresso,
    pub tela: Tela,
    pub missao: Option<missao::EstadoMissao>,
    /// The class led on the projector: its step and the votes (the mission itself is in
    /// `missao`, marked as led in class).
    pub aula: Option<aula::EstadoAula>,
    /// The mission picked in the map to lead in class.
    pub aula_missao: usize,
    /// The class of the teacher the student is following, and the votes sent to it.
    pub voto: voto::EstadoVoto,
    /// The student let the stage of the missions go: it scrolls with the page.
    pub palco_solto: bool,
    /// The height the stage of mission `.0` took in the last frame (see
    /// [`missao::palco_fixo`]).
    pub palco_altura: Option<(usize, f32)>,
    pub areia: Option<missao::EstadoAreia>,
    pub turma: turma::EstadoTurma,
    pub professor: turma::EstadoProfessor,
    pub editor: editor::EstadoEditor,
    pub executor: Arc<dyn Executor>,
    pub relogio: fn() -> i64,
    pub mensagem: Option<String>,
    /// Folder or `.utse` typed in the map to open another package.
    pub caminho_pacote: String,
    /// Packages installed beside the program (`../pacotes` from the executable).
    pub pacotes_instalados: Vec<utsim_ensino_store::arquivos::PacoteEncontrado>,
    /// Folder of the packages installed with the program.
    pub pasta_instalada: Option<PathBuf>,
    /// The UTSim client is installed by the launcher ("Ver em 3D").
    pub cliente_3d: bool,
    /// Apps of the family installed for the analysis of mission data (`estatistica`,
    /// `qualidade`).
    pub apps_analise: Vec<String>,
    nome: String,
    registro: String,
    apelido: String,
    estilo_aplicado: Option<f32>,
}

fn agora_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

impl App {
    pub fn new(perfil: Perfil) -> App {
        let mut app = App::com(perfil, Arc::new(Fios), agora_ms);
        if let Some(i) = &app.config.idioma {
            texto::definir(texto::idioma_de(i));
        }
        app.cliente_3d = utsim_ensino_store::tres_d::cliente().is_some();
        app.apps_analise = utsim_ensino_store::analise::instalados();
        match pasta_de_pacotes() {
            Some(dir) => app.procurar_pacotes(&dir),
            None => app.atualizar_pacotes(),
        }
        app
    }

    /// Lists the packages of `dir` in the map, so the student opens them with one click.
    pub fn procurar_pacotes(&mut self, dir: &Path) {
        self.pasta_instalada = Some(dir.to_path_buf());
        self.atualizar_pacotes();
    }

    /// The packages installed with the program and those the teacher published in the
    /// class folder (`pacotes/`), such as an exam.
    pub fn atualizar_pacotes(&mut self) {
        let mut v = Vec::new();
        if let Some(d) = &self.pasta_instalada {
            v.extend(utsim_ensino_store::arquivos::pacotes_em(d));
        }
        if let Some(d) = self.config.turma.as_ref().and_then(|t| t.pasta.as_ref()) {
            v.extend(utsim_ensino_store::arquivos::pacotes_em(&d.join("pacotes")));
        }
        self.pacotes_instalados = v;
    }

    /// The files of the open package (the built-in campaign or the one opened from disk).
    pub fn arquivos_do_pacote(&self) -> Option<utsim_ensino_core::pacote::Arquivos> {
        arquivos_de(self.config.pacote_aberto.as_deref())
    }

    /// The exam rules of the open package and when the student opened it.
    pub fn prova(&self) -> Option<(utsim_ensino_core::prova::Prova, Option<i64>)> {
        let p = self.pacote.as_ref()?;
        let pr = p.pacote.prova.clone()?;
        let aberta = self.config.provas_abertas.get(&p.pacote.id).copied();
        Some((pr, aberta))
    }

    pub fn com(perfil: Perfil, executor: Arc<dyn Executor>, relogio: fn() -> i64) -> App {
        let config = perfil.config();
        let (pacote, erro_pacote) = match carregar_campanha() {
            Ok(p) => (Some(Arc::new(p)), Vec::new()),
            Err(e) => (None, e),
        };
        let progresso = pacote
            .as_ref()
            .map(|p| perfil.progresso(&p.pacote.id))
            .unwrap_or_default();
        // Every start is on the opening screen (who is playing, and what to do).
        let tela = Tela::Identidade;
        let ident = config.identidade.clone().unwrap_or(Aluno {
            nome: String::new(),
            registro: String::new(),
            apelido: String::new(),
            email: String::new(),
        });
        let caminho_pacote = config
            .pacote_aberto
            .as_ref()
            .map(|c| c.display().to_string())
            .unwrap_or_default();
        let mut app = App {
            perfil,
            pacote,
            erro_pacote,
            progresso,
            tela,
            missao: None,
            aula: None,
            aula_missao: 0,
            voto: voto::EstadoVoto::default(),
            palco_solto: false,
            palco_altura: None,
            areia: None,
            turma: turma::EstadoTurma::default(),
            professor: turma::EstadoProfessor::default(),
            editor: editor::EstadoEditor::default(),
            executor,
            relogio,
            mensagem: None,
            caminho_pacote,
            pacotes_instalados: Vec::new(),
            pasta_instalada: None,
            cliente_3d: false,
            apps_analise: Vec::new(),
            nome: ident.nome,
            registro: ident.registro,
            apelido: ident.apelido,
            estilo_aplicado: None,
            config,
        };
        app.editor.arquivo_preferencias = Some(app.perfil.dir.join("editor_sem_automatico.txt"));
        // The package opened last time comes back; if it is gone, the campaign stays.
        if let Some(c) = app.config.pacote_aberto.clone()
            && let Err(e) = app.abrir_pacote(&c)
        {
            app.config.pacote_aberto = None;
            app.mensagem = Some(texto::f(
                texto::pacote_nao_abriu_voltei(),
                &[&c.display(), &e],
            ));
        }
        app
    }

    /// True while a package other than the built-in campaign is open.
    pub fn pacote_externo(&self) -> bool {
        self.config.pacote_aberto.is_some()
    }

    /// Opens a mission package (folder or `.utse`) in place of the campaign. The progress
    /// is kept per package, so going back to the campaign loses nothing.
    pub fn abrir_pacote(&mut self, caminho: &Path) -> Result<(), String> {
        let arquivos =
            utsim_ensino_store::arquivos::ler_pacote(caminho).map_err(|e| e.to_string())?;
        let p = carregar(&arquivos).map_err(|e| e.join("; "))?;
        let caminho = absoluto(caminho);
        self.caminho_pacote = caminho.display().to_string();
        self.config.pacote_aberto = Some(caminho);
        self.salvar_config();
        self.usar_pacote(p);
        Ok(())
    }

    /// Back to the campaign built into the app.
    pub fn voltar_campanha(&mut self) {
        self.config.pacote_aberto = None;
        self.salvar_config();
        match carregar_campanha() {
            Ok(p) => self.usar_pacote(p),
            Err(e) => {
                self.pacote = None;
                self.erro_pacote = e;
            }
        }
    }

    fn usar_pacote(&mut self, p: PacoteCarregado) {
        self.progresso = self.perfil.progresso(&p.pacote.id);
        self.pacote = Some(Arc::new(p));
        self.erro_pacote.clear();
        self.missao = None;
        self.aula = None;
        self.aula_missao = 0;
        self.areia = None;
        if matches!(self.tela, Tela::Missao | Tela::Areia | Tela::Aula) {
            self.tela = Tela::Mapa;
        }
    }

    /// The student's record ("" before the identity).
    pub fn aluno(&self) -> String {
        self.config
            .identidade
            .as_ref()
            .map(|a| a.registro.clone())
            .unwrap_or_default()
    }

    /// Saves the identity typed in the first screen.
    pub fn salvar_identidade(&mut self, nome: &str, registro: &str, apelido: &str) -> bool {
        let (nome, registro) = (nome.trim(), registro.trim());
        if nome.len() < 2 || !registro_valido(registro) {
            self.mensagem = Some(texto::sem_identidade().into());
            return false;
        }
        self.config.identidade = Some(Aluno {
            nome: nome.into(),
            registro: registro.into(),
            apelido: if apelido.trim().is_empty() {
                registro.into()
            } else {
                apelido.trim().into()
            },
            email: String::new(),
        });
        self.salvar_config();
        self.mensagem = None;
        self.tela = Tela::Mapa;
        true
    }

    pub fn salvar_config(&mut self) {
        if let Err(e) = self.perfil.salvar_config(&self.config) {
            self.mensagem = Some(texto::f(texto::config_nao_salva(), &[&e]));
        }
    }

    /// Opens mission `i` of the campaign.
    pub fn abrir_missao(&mut self, i: usize) {
        if let Some(p) = &self.pacote {
            let tentativas = p
                .missoes
                .get(i)
                .and_then(|m| self.progresso.registro(&m.missao.id))
                .map_or(0, |r| r.tentativas);
            let mut estado = missao::EstadoMissao::new(p.clone(), i, tentativas);
            // The last attempt of the journal brings back the locked predictions, the
            // answers, the hints already opened and the decisions.
            let id = &p.missoes[i].missao.id;
            if let Some(r) = self
                .perfil
                .diario()
                .iter()
                .rev()
                .filter_map(|t| t.registro().ok())
                .find(|r| &r.missao == id && r.pacote == p.pacote.id)
            {
                let anterior = r.tentativa;
                // The sample of the stopwatch of that attempt, where it is graded.
                estado.tentativa.amostra = anterior.amostra.clone();
                estado.tentativa.decisoes = p.missoes[i].missao.completar(&anterior.decisoes);
                estado.tentativa.previsoes = anterior.previsoes;
                estado.tentativa.confianca = anterior.confianca;
                estado.tentativa.dicas = anterior.dicas;
                if anterior.justificativas.len() == estado.tentativa.justificativas.len() {
                    estado.tentativa.justificativas = anterior.justificativas;
                }
            } else if let Some(confirmada) = self.progresso.previsao_confirmada(id) {
                // No graded run yet, but the predictions were confirmed to see the factory
                // run: they come back locked.
                estado.tentativa.previsoes = confirmada.clone();
                estado.tentativa.confianca = self.progresso.registro(id).and_then(|r| r.confianca);
                estado.previsao_travada = true;
                estado.previsao_travada = true;
            } else {
                // No attempt on record (another computer): the predictions stay open.
                estado.previsao_travada = false;
            }
            // The time limit of an exam counts from the first mission opened.
            if let Some(pr) = &p.pacote.prova {
                let agora = (self.relogio)();
                if pr.pode_rodar(agora, None).is_ok()
                    && !self.config.provas_abertas.contains_key(&p.pacote.id)
                {
                    self.config
                        .provas_abertas
                        .insert(p.pacote.id.clone(), agora);
                    self.salvar_config();
                }
            }
            self.missao = Some(estado);
            self.tela = Tela::Missao;
        }
    }

    /// Opens mission `i` in class mode, to lead it on the projector: in steps, with the
    /// votes of the class, and with nothing kept in the progress or in the journal. Not
    /// in an exam, and not a modelling mission (`utsim_ensino_core::aula::serve`).
    pub fn abrir_aula(&mut self, i: usize) -> bool {
        let Some(p) = self.pacote.clone() else {
            return false;
        };
        let Some(mc) = p.missoes.get(i) else {
            return false;
        };
        if p.pacote.prova.is_some() || !utsim_ensino_core::aula::serve(mc) {
            return false;
        }
        let mut estado = missao::EstadoMissao::new(p.clone(), i, 0);
        estado.aula = true;
        estado.previsao_travada = false;
        self.aula = Some(aula::EstadoAula::new(&mc.missao));
        self.missao = Some(estado);
        self.tela = Tela::Aula;
        true
    }

    /// In class mode, starts to take the votes from the apps of the students, by class
    /// folder `pasta` (see [`aula::AoVivo`]). `false` when no class is being led or the
    /// folder is not a class folder.
    pub fn votos_pelo_app(&mut self, pasta: &Path) -> bool {
        let agora = (self.relogio)();
        let (Some(estado), Some(m)) = (self.aula.as_mut(), self.missao.as_ref()) else {
            return false;
        };
        estado.ligar_app(pasta, agora, &m.missao().missao)
    }

    /// Leaves the class mode, back to the map.
    pub fn sair_da_aula(&mut self) {
        self.aula = None;
        self.missao = None;
        self.tela = Tela::Mapa;
    }

    pub fn abrir_areia(&mut self, i: usize) {
        if let Some(p) = &self.pacote {
            self.areia = Some(missao::EstadoAreia::new(p.clone(), i));
            self.tela = Tela::Areia;
        }
    }

    fn aplicar_estilo(&mut self, ctx: &egui::Context) {
        let mut escala = self.config.escala_texto.unwrap_or(1.0).clamp(0.8, 1.6);
        if self.tela == Tela::Aula {
            // On the projector the letters are read from the back of the room.
            escala *= aula::ESCALA;
        }
        if self.estilo_aplicado != Some(escala) {
            utsim_ui_tema::install(ctx);
            utsim_ui_tema::usar_cor_do_app(ctx, abertura::COR);
            ctx.all_styles_mut(|s| {
                for f in s.text_styles.values_mut() {
                    f.size *= escala;
                }
            });
            self.estilo_aplicado = Some(escala);
        }
    }

    /// One frame.
    pub fn draw(&mut self, ui: &mut Ui) {
        self.aplicar_estilo(ui.ctx());
        self.receber();
        let ctx = ui.ctx().clone();
        self.editor.quadro(&ctx);
        if self.tela == Tela::Identidade {
            egui::CentralPanel::default().show(ui, |ui| self.tela_abertura(ui));
            return;
        }
        if self.tela == Tela::Aula {
            // The whole window, without the side bar.
            egui::CentralPanel::default().show(ui, |ui| aula::tela_aula(self, ui));
            return;
        }
        egui::Panel::left("navegacao")
            .default_size(utsim_ui_tema::navegacao::LARGURA)
            .resizable(false)
            .show(ui, |ui| self.barra(ui));
        // A class the teacher is leading now: the student votes from this app.
        self.acompanhar_aula(ui);
        self.faixa_da_aula(ui);
        if let Some(m) = self.mensagem.clone() {
            egui::Panel::bottom("mensagem").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(m).color(Color32::from_rgb(236, 196, 76)));
                    if ui.button(texto::ok()).clicked() {
                        self.mensagem = None;
                    }
                });
            });
        }
        egui::CentralPanel::default().show(ui, |ui| {
            // The stage of a mission stays in sight: only what is under it scrolls.
            let fixo = self.tela == Tela::Missao && missao::palco_fixo(self, ui);
            if fixo {
                let altura = ui.available_height() * 0.42;
                missao::palco(self, ui, Some(altura));
                ui.separator();
            }
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| match self.tela {
                    Tela::Mapa => self.tela_mapa(ui),
                    Tela::Missao => missao::tela_missao(self, ui, fixo),
                    Tela::Areia => missao::tela_areia(self, ui),
                    Tela::Glossario => self.tela_glossario(ui),
                    Tela::Turma => turma::tela_turma(self, ui),
                    Tela::Professor => turma::tela_professor(self, ui),
                    Tela::Editor => editor::tela_editor(self, ui),
                    Tela::Ajustes => self.tela_ajustes(ui),
                    Tela::Voto => voto::tela_voto(self, ui),
                    Tela::Identidade | Tela::Aula => {}
                });
        });
    }

    /// Results of background jobs.
    fn receber(&mut self) {
        if let Some(m) = self.missao.as_mut()
            && let Some(r) = m.receber()
        {
            missao::aplicar_rodada(self, r);
        }
        // A comparison of two different scenarios in the sandbox: the medal of the
        // experiment of that mission.
        if let Some(a) = self.areia.as_mut()
            && a.receber()
            && a.a != a.b
        {
            let pacote = a.pacote.clone();
            let id = pacote.missoes[a.indice].missao.id.clone();
            if pacote.pacote.prova.is_none()
                && pacote.pacote.interacao.medalhas
                && self.progresso.marcar_experimento(&id)
            {
                self.mensagem = Some(texto::f(
                    texto::medalha_nova(),
                    &[&texto::medalha_cientista()],
                ));
                if let Err(e) = self
                    .perfil
                    .salvar_progresso(&pacote.pacote.id, &self.progresso)
                {
                    self.mensagem = Some(texto::f(texto::missao_erro_salvar_progresso(), &[&e]));
                }
            }
        }
        self.professor.receber();
    }

    /// The side bar: the app, who is playing, the stars and the screens in groups (the
    /// teacher's screens only in teacher mode). A mission and the sandbox count as the
    /// campaign.
    fn barra(&mut self, ui: &mut Ui) {
        use utsim_ui_tema::navegacao::{Barra, Grupo, Item};
        let mut professor = vec![Item::novo(Tela::Turma, texto::aba_turma())];
        if self.config.professor {
            professor.push(Item::novo(Tela::Professor, texto::nav_painel_professor()));
            professor.push(Item::novo(Tela::Editor, texto::aba_editor()));
        }
        let grupos = [
            Grupo {
                titulo: Some(texto::nav_aluno()),
                itens: vec![
                    Item::novo(Tela::Identidade, texto::aba_inicio()),
                    Item::novo(Tela::Mapa, texto::aba_campanha()),
                    Item::novo(Tela::Glossario, texto::aba_glossario()),
                ],
            },
            Grupo {
                titulo: Some(texto::nav_professor()),
                itens: professor,
            },
            Grupo {
                titulo: Some(""),
                itens: vec![Item::novo(Tela::Ajustes, texto::aba_ajustes())],
            },
        ];
        let mut linhas = Vec::new();
        if let Some(a) = &self.config.identidade {
            linhas.push(format!("{} ({})", a.nome, a.registro));
        }
        if self
            .pacote
            .as_ref()
            .is_none_or(|p| p.pacote.prova.is_none())
        {
            linhas.push(format!("★ {}", self.progresso.estrelas()));
        }
        let mut atual = match self.tela {
            Tela::Missao | Tela::Areia | Tela::Aula | Tela::Voto => Tela::Mapa,
            t => t,
        };
        let barra = Barra {
            nome: texto::NOME_APP,
            cor: abertura::COR,
            icone: Some(abertura::ICONE),
            linhas: &linhas,
            grupos: &grupos,
        };
        if barra.mostrar(ui, &mut atual) {
            self.tela = atual;
        }
    }

    fn tela_mapa(&mut self, ui: &mut Ui) {
        let Some(p) = self.pacote.clone() else {
            ui.colored_label(
                Color32::from_rgb(255, 112, 104),
                texto::campanha_nao_carregou(),
            );
            for e in &self.erro_pacote {
                ui.label(e);
            }
            self.outros_pacotes(ui);
            return;
        };
        ui.heading(&p.pacote.titulo);
        ui.label(&p.pacote.descricao);
        if !p.faltando.is_empty() {
            ui.colored_label(AVISO, texto::requisitos(&p.faltando));
        }
        let lingua = texto::idioma_de(&p.pacote.idioma);
        if lingua != texto::idioma_atual() {
            ui.label(
                RichText::new(texto::f(texto::pacote_em_outra_lingua(), &[&lingua.nome()])).weak(),
            );
        }
        if let Some((pr, aberta)) = self.prova() {
            ui.colored_label(ROXO, texto_prova(&pr, aberta, (self.relogio)()));
        }
        self.atalhos_de_pacotes(ui);
        // The teacher leads a mission in class, on the projector (any mission, also one
        // still locked in the teacher's own progress).
        let mut em_aula = None;
        if self.config.professor && p.pacote.prova.is_none() {
            let servem: Vec<usize> = (0..p.missoes.len())
                .filter(|i| utsim_ensino_core::aula::serve(&p.missoes[*i]))
                .collect();
            if !servem.contains(&self.aula_missao) {
                self.aula_missao = servem.first().copied().unwrap_or(0);
            }
            let rotulo =
                |i: usize| format!("{} {}", numero_missao(&p, i), p.missoes[i].missao.titulo);
            if !servem.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(texto::aula_mapa());
                    egui::ComboBox::from_id_salt("aula_missao")
                        .selected_text(rotulo(self.aula_missao))
                        .width(260.0)
                        .show_ui(ui, |ui| {
                            for i in &servem {
                                ui.selectable_value(&mut self.aula_missao, *i, rotulo(*i));
                            }
                        });
                    if ui
                        .button(texto::aula_abrir())
                        .on_hover_text(texto::aula_abrir_dica())
                        .clicked()
                    {
                        em_aula = Some(self.aula_missao);
                    }
                });
            }
        }
        // The mastery of the concepts: what the student already holds and what is still
        // to come (not in an exam).
        if p.pacote.prova.is_none() && p.pacote.interacao.medalhas {
            let dominio = utsim_ensino_core::medalhas::dominio(&p, &self.progresso);
            if !dominio.is_empty() {
                egui::CollapsingHeader::new(texto::dominio_titulo()).show(ui, |ui| {
                    ui.label(RichText::new(texto::dominio_texto()).weak());
                    for d in &dominio {
                        mapa::barra_de_dominio(ui, d, true);
                    }
                });
            }
        }
        ui.add_space(8.0);
        let (mut abrir, mut areia) = (None, None);
        match mapa::atos(self, ui) {
            Some(mapa::Clique::Missao(i)) => abrir = Some(i),
            Some(mapa::Clique::Areia(i)) => areia = Some(i),
            None => {}
        }
        ui.add_space(8.0);
        self.outros_pacotes(ui);
        if let Some(i) = abrir {
            self.abrir_missao(i);
        }
        if let Some(i) = areia {
            self.abrir_areia(i);
        }
        if let Some(i) = em_aula {
            self.abrir_aula(i);
        }
    }

    /// One line at the top of the map with the installed packages and the campaign, so a
    /// long campaign does not hide them at the bottom.
    fn atalhos_de_pacotes(&mut self, ui: &mut Ui) {
        if self.pacotes_instalados.is_empty() {
            return;
        }
        let aberto = self.config.pacote_aberto.as_deref().map(absoluto);
        let mut abrir = None;
        let mut campanha = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(texto::pacotes()).weak());
            if ui
                .selectable_label(aberto.is_none(), texto::aba_campanha())
                .clicked()
                && aberto.is_some()
            {
                campanha = true;
            }
            for p in &self.pacotes_instalados {
                let atual = aberto.as_ref() == Some(&absoluto(&p.caminho));
                if ui.selectable_label(atual, &p.titulo).clicked() && !atual {
                    abrir = Some(p.caminho.clone());
                }
            }
        });
        if campanha {
            self.voltar_campanha();
            self.mensagem = None;
        }
        if let Some(c) = abrir {
            match self.abrir_pacote(&c) {
                Ok(()) => self.mensagem = None,
                Err(e) => self.mensagem = Some(texto::f(texto::pacote_nao_abriu(), &[&e])),
            }
        }
    }

    /// Other mission packages: a folder or a `.utse` from the teacher.
    fn outros_pacotes(&mut self, ui: &mut Ui) {
        ui.add_space(14.0);
        ui.separator();
        ui.label(RichText::new(texto::outros_pacotes()).strong());
        let aberto = self.config.pacote_aberto.clone();
        let mut abrir = None;
        for p in &self.pacotes_instalados {
            ui.horizontal(|ui| {
                let atual = aberto
                    .as_deref()
                    .is_some_and(|a| absoluto(a) == absoluto(&p.caminho));
                if ui
                    .add_enabled(!atual, egui::Button::new(&p.titulo))
                    .clicked()
                {
                    abrir = Some(p.caminho.clone());
                }
                if !p.faltando.is_empty() {
                    ui.colored_label(AVISO, "⚠")
                        .on_hover_text(texto::requisitos(&p.faltando));
                }
                ui.add(egui::Label::new(RichText::new(&p.descricao).weak()).truncate());
            });
        }
        if let Some(c) = abrir {
            match self.abrir_pacote(&c) {
                Ok(()) => self.mensagem = None,
                Err(e) => self.mensagem = Some(texto::f(texto::pacote_nao_abriu(), &[&e])),
            }
        }
        ui.label(texto::outros_pacotes_texto());
        ui.horizontal(|ui| {
            abertura::campo_pacote(ui, &mut self.caminho_pacote, 360.0);
            if ui.button(texto::abrir_pacote()).clicked() {
                let c = PathBuf::from(self.caminho_pacote.trim().trim_matches('"'));
                match self.abrir_pacote(&c) {
                    Ok(()) => self.mensagem = None,
                    Err(e) => self.mensagem = Some(texto::f(texto::pacote_nao_abriu(), &[&e])),
                }
            }
            if self.pacote_externo() && ui.button(texto::voltar_campanha()).clicked() {
                self.voltar_campanha();
                self.mensagem = None;
            }
        });
    }

    fn tela_glossario(&mut self, ui: &mut Ui) {
        ui.heading(texto::aba_glossario());
        ui.label(texto::glossario_texto());
        let Some(p) = self.pacote.clone() else { return };
        let dominio = if p.pacote.prova.is_none() && p.pacote.interacao.medalhas {
            utsim_ensino_core::medalhas::dominio(&p, &self.progresso)
        } else {
            Vec::new()
        };
        for t in &p.glossario.termos {
            let usado: Vec<String> = p
                .missoes
                .iter()
                .enumerate()
                .filter(|(_, m)| m.missao.conceitos.contains(&t.id))
                .map(|(i, _)| numero_missao(&p, i))
                .collect();
            ui.add_space(4.0);
            ui.label(RichText::new(&t.nome).strong());
            ui.label(&t.texto);
            if let Some(d) = dominio.iter().find(|d| d.conceito == t.id) {
                mapa::barra_de_dominio(ui, d, false);
            }
            let mut rodape = String::new();
            if !usado.is_empty() {
                rodape.push_str(&texto::f(texto::glossario_missoes(), &[&usado.join(", ")]));
            }
            if let Some(m) = &t.manual {
                rodape.push_str(&texto::f(texto::glossario_manual(), &[m]));
            }
            if !rodape.is_empty() {
                ui.label(RichText::new(rodape).weak());
            }
        }
    }

    fn tela_ajustes(&mut self, ui: &mut Ui) {
        ui.heading(texto::aba_ajustes());
        let mut escala = self.config.escala_texto.unwrap_or(1.0);
        ui.horizontal(|ui| {
            ui.label(texto::tamanho_letra());
            if ui
                .add(egui::Slider::new(&mut escala, 0.8..=1.6).step_by(0.1))
                .changed()
            {
                self.config.escala_texto = Some(escala);
                self.salvar_config();
            }
        });
        ui.horizontal(|ui| {
            ui.label(texto::idioma());
            let mut i = texto::idioma_atual();
            if utsim_idiomas::seletor(ui, "idioma", &mut i) {
                texto::definir(i);
                self.config.idioma = Some(i.codigo().to_string());
                self.salvar_config();
            }
        });
        ui.label(RichText::new(texto::idioma_texto()).weak());
        ui.add_space(8.0);
        let mut prof = self.config.professor;
        if ui.checkbox(&mut prof, texto::modo_professor()).changed() {
            self.config.professor = prof;
            if prof && let Err(e) = self.perfil.chave_professor() {
                self.mensagem = Some(texto::f(texto::chave_professor_falhou(), &[&e]));
            }
            self.salvar_config();
        }
        ui.add_space(8.0);
        ui.label(texto::f(
            texto::pasta_perfil(),
            &[&self.perfil.dir.display()],
        ));
        if ui.button(texto::trocar_aluno()).clicked() {
            self.tela = Tela::Identidade;
        }
        ui.add_space(8.0);
        ui.label(
            RichText::new(texto::f(
                texto::nucleo_versao(),
                &[&utsim_ensino_core::VERSAO_NUCLEO],
            ))
            .weak(),
        );
        if let Some(p) = &self.pacote {
            ui.label(
                RichText::new(texto::f(
                    texto::pacote_versao(),
                    &[&p.pacote.id, &p.pacote.versao, &&p.hash[..12]],
                ))
                .weak(),
            );
        }
    }
}

/// The files of a package opened from disk, or of the campaign when `None`.
pub fn arquivos_de(caminho: Option<&Path>) -> Option<utsim_ensino_core::pacote::Arquivos> {
    match caminho {
        Some(c) => utsim_ensino_store::arquivos::ler_pacote(c).ok(),
        None => Some(utsim_ensino_core::campanha::arquivos()),
    }
}

/// The exam line: window, time limit and runs per mission.
pub fn texto_prova(
    pr: &utsim_ensino_core::prova::Prova,
    aberta: Option<i64>,
    agora: i64,
) -> String {
    use utsim_ensino_core::prova::data_hora;
    let mut t = texto::f(
        texto::prova_linha(),
        &[
            &data_hora(pr.inicio, pr.fuso_min),
            &data_hora(pr.fim, pr.fuso_min),
            &pr.tentativas,
        ],
    );
    if pr.duracao_min > 0 {
        t.push_str(&texto::f(texto::prova_tempo(), &[&pr.duracao_min]));
    }
    match pr.pode_rodar(agora, aberta) {
        Ok(()) => t.push_str(&texto::f(
            texto::prova_restam(),
            &[&((pr.restante(agora, aberta) + 59_999) / 60_000)],
        )),
        Err(e) => t.push_str(&texto::f(texto::prova_nao_da(), &[&e])),
    }
    t.push_str(texto::prova_sem_dicas());
    t
}

/// `pacotes` beside the program folder: the launcher installs `bin/utsim-ensino` and
/// `pacotes/` side by side.
fn pasta_de_pacotes() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.parent()?.join("pacotes");
    dir.is_dir().then_some(dir)
}

/// The full path without the `\\?\` prefix that `canonicalize` gives on Windows, so the
/// field shows a path the student recognizes.
fn absoluto(caminho: &Path) -> PathBuf {
    match std::fs::canonicalize(caminho) {
        Ok(c) => {
            let t = c.to_string_lossy();
            match t.strip_prefix(r"\\?\") {
                Some(r) if !r.starts_with("UNC") => PathBuf::from(r),
                _ => c,
            }
        }
        Err(_) => caminho.to_path_buf(),
    }
}

/// `1.2`: act and position of mission `i` inside the act.
pub fn numero_missao(p: &PacoteCarregado, i: usize) -> String {
    let ato = p.missoes[i].ato;
    let pos = p.missoes[..=i].iter().filter(|m| m.ato == ato).count();
    format!("{ato}.{pos}")
}
