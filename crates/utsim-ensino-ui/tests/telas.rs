//! The screens drawn without a window (egui's headless context): identity, map, mission
//! 1.1 solved through the screen state, the 2D view coherent with the report, sandbox,
//! class and the teacher's batch grading.

use std::sync::Arc;

use egui::{Context, RawInput};
use utsim_core::State;
use utsim_ensino_core::nota::RespostaPrevisao;
use utsim_ensino_store::perfil::Perfil;
use utsim_ensino_ui::turma::criar_turma;
use utsim_ensino_ui::{App, NaHora, Tela};

fn frames(app: &mut App, ctx: &Context, n: usize) {
    for _ in 0..n {
        let mut out = ctx.run_ui(RawInput::default(), |ui| app.draw(ui));
        out.textures_delta.clear();
    }
}

fn app_em(dir: &std::path::Path) -> App {
    App::com(Perfil::em(dir), Arc::new(NaHora), || 1_800_000_000_000)
}

#[test]
fn aluno_resolve_a_missao_1_1() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = app_em(dir.path());
    assert!(app.erro_pacote.is_empty(), "{:?}", app.erro_pacote);
    assert_eq!(app.tela, Tela::Identidade);
    frames(&mut app, &ctx, 2);
    assert!(!app.salvar_identidade("A", "x y", ""));
    assert!(app.salvar_identidade("Ana Lima", "2027001", ""));
    assert_eq!(app.tela, Tela::Mapa);
    frames(&mut app, &ctx, 2);

    app.abrir_missao(0);
    assert_eq!(app.tela, Tela::Missao);
    frames(&mut app, &ctx, 2);
    {
        let m = app.missao.as_mut().unwrap();
        assert!(!m.previsoes_completas());
        m.tentativa
            .previsoes
            .insert("gargalo".into(), RespostaPrevisao::Escolha(1));
        m.tentativa.decisoes.insert("furacao".into(), 2.0);
        m.tentativa.justificativas = vec![Some(0)];
        m.simular("2027001".into(), &NaHora, None);
    }
    frames(&mut app, &ctx, 3);
    let m = app.missao.as_ref().unwrap();
    let r = m.resultado.as_ref().expect("resultado");
    assert!(r.resolvida, "{r:#?}");
    assert_eq!(r.estrelas, 3);
    assert!(m.previsao_travada);
    assert!(app.progresso.resolvida("ato1/furadeira"));
    // Progress and the signed journal are on disk.
    assert!(
        Perfil::em(dir.path())
            .progresso("campanha")
            .resolvida("ato1/furadeira")
    );
    assert_eq!(Perfil::em(dir.path()).diario().len(), 1);

    // The 2D view: states and queue contents coherent with the replay's own report.
    let mut a =
        utsim_ensino_ui::vista2d::Animacao::new(m.animacao.as_ref().unwrap().replay.clone(), "min");
    a.ir_para(a.replay.stop_time);
    let rep = &a.replay.report;
    for (i, b) in a.replay.blocks.iter().enumerate() {
        if let Some(br) = rep.block(&b.name) {
            assert_eq!(a.conteudo[i], br.content_now, "{}", b.name);
        }
    }
    let furacao = a
        .replay
        .blocks
        .iter()
        .position(|b| b.name == "furacao")
        .unwrap();
    assert!(matches!(
        a.estados[furacao],
        State::Idle | State::Processing
    ));

    // Reopening the mission brings back the locked prediction and the decisions.
    app.abrir_missao(0);
    {
        let m = app.missao.as_ref().unwrap();
        assert!(m.previsao_travada);
        assert!(m.previsoes_completas());
        assert_eq!(m.tentativa.decisoes["furacao"], 2.0);
    }

    // The next mission is unlocked; the sandbox runs.
    app.abrir_areia(0);
    {
        let s = app.areia.as_mut().unwrap();
        s.b.insert("furacao".into(), 2.0);
        s.comparar("2027001".into(), &NaHora, None);
    }
    frames(&mut app, &ctx, 3);
    assert_eq!(
        app.areia
            .as_ref()
            .unwrap()
            .resultado
            .as_ref()
            .unwrap()
            .len(),
        2
    );

    for t in [Tela::Glossario, Tela::Turma, Tela::Ajustes, Tela::Mapa] {
        app.tela = t;
        frames(&mut app, &ctx, 2);
    }
}

/// The live scene (ED1): after a run of mission 1.1 the replay plays on the drawn statement,
/// with the numbers of the report of that replication, and stops when the decisions change.
#[test]
fn cena_viva_toca_sobre_o_enunciado() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = app_em(dir.path());
    app.salvar_identidade("Ana Lima", "2027001", "");
    app.abrir_missao(0);
    frames(&mut app, &ctx, 2);
    {
        let m = app.missao.as_mut().unwrap();
        assert!(m.animacao.is_none() && !m.cena_viva);
        m.tentativa
            .previsoes
            .insert("gargalo".into(), RespostaPrevisao::Escolha(1));
        m.tentativa.decisoes.insert("furacao".into(), 2.0);
        m.tentativa.justificativas = vec![Some(0)];
        m.simular("2027001".into(), &NaHora, None);
    }
    frames(&mut app, &ctx, 3);
    let m = app.missao.as_mut().unwrap();
    assert!(m.cena_viva, "a missão 1.1 tem cena e todos os objetos nela");
    assert_eq!(m.decisoes_rodada, m.tentativa.decisoes);
    let a = m.animacao.as_mut().unwrap();
    let bloco = |a: &utsim_ensino_ui::vista2d::Animacao, nome: &str| {
        a.replay.blocks.iter().position(|b| b.name == nome).unwrap()
    };
    let (corte, furacao, saida, fila) = (
        bloco(a, "corte"),
        bloco(a, "furacao"),
        bloco(a, "saida"),
        bloco(a, "fila_corte"),
    );
    // The model that ran: two machines at the drilling, one at the cut.
    assert_eq!(a.servidores(furacao), Some(2));
    assert_eq!(a.servidores(corte), Some(1));
    assert_eq!(a.servidores(fila), None);
    assert_eq!(a.ocupacao(fila), None);
    // At the end, the share of busy time is the utilisation of the report of the run (with
    // the blocked time), and the exit counted what the report says it received.
    a.ir_para(a.replay.stop_time);
    for i in [corte, furacao] {
        let nome = a.replay.blocks[i].name.clone();
        let u = a.replay.report.block(&nome).unwrap().utilization().unwrap();
        let o = a.ocupacao(i).unwrap();
        assert!(
            (o - u.incl_blocked).abs() < 0.01,
            "{nome}: ocupação {o}, relatório {}",
            u.incl_blocked
        );
    }
    assert_eq!(
        a.entradas[saida] as u64,
        a.replay.report.block("saida").unwrap().input
    );
    // Halfway, less left than at the end, and going back replays from the start.
    let no_fim = a.entradas[saida];
    a.ir_para(a.replay.stop_time / 2.0);
    assert!(a.entradas[saida] < no_fim && a.entradas[saida] > 0);
    assert!(a.em_movimento().all(|(_, _, f)| (0.0..=1.0).contains(&f)));
    a.pausado = true;
    frames(&mut app, &ctx, 2);

    // Other decisions: the picture would show a factory that is not the one on the screen.
    let m = app.missao.as_mut().unwrap();
    m.tentativa.decisoes.insert("furacao".into(), 1.0);
    assert_ne!(m.decisoes_rodada, m.tentativa.decisoes);
    frames(&mut app, &ctx, 2);
    assert_eq!(app.tela, Tela::Missao);

    // A short window: the stage scrolls with the page, and nothing breaks.
    let baixa = RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1000.0, 480.0),
        )),
        ..Default::default()
    };
    let mut out = ctx.run_ui(baixa, |ui| app.draw(ui));
    out.textures_delta.clear();
}

/// The chart of a run (ED2): the queue over time, with the initial state beside the
/// attempt, and a drag on the chart takes the playback to that instant.
#[test]
fn grafico_da_fila_leva_a_animacao() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = app_em(dir.path());
    app.salvar_identidade("Ana Lima", "2027001", "");
    app.abrir_missao(0);
    frames(&mut app, &ctx, 2);
    {
        let m = app.missao.as_mut().unwrap();
        assert!(m.grafico.is_none());
        m.tentativa
            .previsoes
            .insert("gargalo".into(), RespostaPrevisao::Escolha(1));
        m.tentativa.decisoes.insert("furacao".into(), 2.0);
        m.tentativa.justificativas = vec![Some(0)];
        m.simular("2027001".into(), &NaHora, None);
    }
    frames(&mut app, &ctx, 3);
    let m = app.missao.as_mut().unwrap();
    let fim = m.animacao.as_ref().unwrap().replay.stop_time;
    let g = m.grafico.as_ref().expect("gráfico da rodada");
    assert_eq!(g.fim, fim);
    // The whole system and the three queues of the line, each with its "before".
    assert_eq!(g.linhas.len(), 4);
    assert!(g.linhas[0].cor.is_none());
    assert_eq!(
        g.linhas[1..].iter().map(|l| l.cor).collect::<Vec<_>>(),
        vec![Some(0), Some(1), Some(2)]
    );
    assert!(g.tem_base && g.comparar && g.fora == 0);
    assert!(g.linhas.iter().all(|l| l.base.is_some()));
    use utsim_ensino_core::serie::media;
    let furacao = g
        .linhas
        .iter()
        .find(|l| l.nome.to_lowercase().contains("fura"))
        .expect("a fila da furação");
    assert!(
        media(&furacao.pontos, fim) < media(furacao.base.as_ref().unwrap(), fim),
        "a segunda máquina esvazia a fila do gargalo"
    );
    m.animacao.as_mut().unwrap().pausado = true;
    frames(&mut app, &ctx, 2);

    // A press at three quarters of the chart of the attempt: the playback goes there.
    let area = app
        .missao
        .as_ref()
        .unwrap()
        .grafico
        .as_ref()
        .unwrap()
        .area
        .unwrap();
    let alvo = egui::pos2(area.left() + 0.75 * area.width(), area.center().y);
    let apertar = RawInput {
        events: vec![
            egui::Event::PointerMoved(alvo),
            egui::Event::PointerButton {
                pos: alvo,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
        ..Default::default()
    };
    let mut out = ctx.run_ui(apertar, |ui| app.draw(ui));
    out.textures_delta.clear();
    frames(&mut app, &ctx, 2);
    let soltar = RawInput {
        events: vec![egui::Event::PointerButton {
            pos: alvo,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
        ..Default::default()
    };
    let mut out = ctx.run_ui(soltar, |ui| app.draw(ui));
    out.textures_delta.clear();
    let a = app.missao.as_ref().unwrap().animacao.as_ref().unwrap();
    assert!(
        (a.t - 0.75 * fim).abs() < 0.02 * fim,
        "t = {} de {fim}",
        a.t
    );
    assert!(a.pausado);

    // The same decisions as the initial state: nothing to compare with.
    app.abrir_missao(0);
    {
        let m = app.missao.as_mut().unwrap();
        m.tentativa.decisoes = m.missao().missao.decisoes_iniciais();
        m.simular("2027001".into(), &NaHora, None);
    }
    frames(&mut app, &ctx, 3);
    let g = app.missao.as_ref().unwrap().grafico.as_ref().unwrap();
    assert!(!g.tem_base && !g.comparar);
    assert!(g.linhas.iter().all(|l| l.base.is_none()));
}

/// The live sample (ED3): once the predictions are confirmed, each change of a decision
/// runs one day of factory and plays it on the scene, without a grade; "another day" adds
/// a dot; the graded run keeps the days seen; nothing runs over the budget.
#[test]
fn amostra_ao_vivo_um_dia_de_fabrica() {
    use utsim_ensino_ui::previa;
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = app_em(dir.path());
    app.salvar_identidade("Ana Lima", "2027001", "");
    app.abrir_missao(0);
    // The predictions come first: nothing runs before they are confirmed.
    frames(&mut app, &ctx, 40);
    {
        let m = app.missao.as_mut().unwrap();
        assert!(!previa::pode(m));
        assert!(m.animacao.is_none() && m.previa.dias.is_empty());
        m.tentativa
            .previsoes
            .insert("gargalo".into(), RespostaPrevisao::Escolha(1));
        m.previsao_travada = true;
    }
    // Confirmed: the factory as it is runs by itself, after the short wait.
    frames(&mut app, &ctx, 2);
    assert!(app.missao.as_ref().unwrap().previa.dias.is_empty());
    frames(&mut app, &ctx, 40);
    {
        let m = app.missao.as_mut().unwrap();
        let iniciais = m.missao().missao.decisoes_iniciais();
        assert_eq!(m.previa.decisoes.as_ref(), Some(&iniciais));
        assert_eq!(m.previa.dias.len(), 1);
        assert_eq!(m.previa.na_cena, Some(0));
        assert!(m.animacao.is_some() && m.cena_viva);
        // A whole day: the run of the mission, not the short recording of a graded run.
        let fim = m.animacao.as_ref().unwrap().replay.stop_time;
        assert_eq!(fim, m.missao().modelo.run.stop_time);
        // No grade, no attempt.
        assert!(m.resultado.is_none() && m.rodadas == 0);
        // The initial state has nothing to compare with.
        assert!(!m.grafico.as_ref().unwrap().tem_base);
        m.tentativa.decisoes.insert("furacao".into(), 2.0);
    }
    assert!(app.progresso.registro("ato1/furadeira").is_none());
    assert!(Perfil::em(dir.path()).diario().is_empty());

    // A change of decision: the day of the new factory.
    frames(&mut app, &ctx, 40);
    let um_dia = {
        let m = app.missao.as_mut().unwrap();
        assert_eq!(m.previa.decisoes.as_ref().unwrap()["furacao"], 2.0);
        assert_eq!(m.previa.dias.len(), 1, "os dias da decisão anterior saem");
        assert!(m.grafico.as_ref().unwrap().tem_base);
        let v = m.previa.dias[0].1[0].expect("a permanência do dia");
        // Another day: another dot, another value.
        let d = m.previa.decisoes.clone().unwrap();
        previa::iniciar(m, d, 1, "2027001", &NaHora, &ctx);
        v
    };
    frames(&mut app, &ctx, 3);
    {
        let m = app.missao.as_mut().unwrap();
        assert_eq!(m.previa.dias.len(), 2);
        assert_eq!(m.previa.na_cena, Some(1));
        let outro = m.previa.dias[1].1[0].unwrap();
        assert!((outro - um_dia).abs() > 1e-6, "dois dias iguais: {outro}");
        // Over the budget: nothing runs, the days stay.
        m.tentativa.decisoes.insert("corte".into(), 2.0);
    }
    frames(&mut app, &ctx, 40);
    {
        let m = app.missao.as_mut().unwrap();
        assert_eq!(m.previa.decisoes.as_ref().unwrap()["corte"], 1.0);
        assert_eq!(m.previa.dias.len(), 2);
        m.tentativa.decisoes.insert("corte".into(), 1.0);
        m.tentativa.justificativas = vec![Some(0)];
        m.simular("2027001".into(), &NaHora, None);
    }
    // The graded run: the grade is the one of before, and the days seen stay as dots.
    frames(&mut app, &ctx, 40);
    let m = app.missao.as_ref().unwrap();
    let r = m.resultado.as_ref().expect("resultado");
    assert!(r.resolvida && r.estrelas == 3 && r.nota == 100.0, "{r:#?}");
    assert_eq!(m.previa.dias.len(), 2);
    assert_eq!(m.previa.na_cena, None);
    assert_eq!(m.decisoes_oficial, m.previa.decisoes);
    // The mean of the grade is around the days seen.
    let media = r.metricas[0].aluno.media;
    assert!(
        (media - um_dia).abs() < 10.0,
        "média {media}, um dia {um_dia}"
    );

    // The confirmed predictions come back locked, also before any graded run.
    let dir2 = tempfile::tempdir().unwrap();
    let mut outro = app_em(dir2.path());
    outro.salvar_identidade("Beto Souza", "2027002", "");
    let previsoes =
        std::collections::BTreeMap::from([("gargalo".to_string(), RespostaPrevisao::Escolha(2))]);
    outro
        .progresso
        .confirmar_previsao("ato1/furadeira", &previsoes, Some(1));
    outro.abrir_missao(0);
    let m = outro.missao.as_ref().unwrap();
    assert!(m.previsao_travada && m.rodadas == 0);
    assert_eq!(m.tentativa.previsoes, previsoes);
    assert_eq!(m.tentativa.confianca, Some(1));
    frames(&mut outro, &ctx, 2);
}

/// Predict, observe, explain in every run (ED4): the confidence and the bet go with the
/// attempt to the signed journal, the trail keeps each graded run with its direction, and
/// the screen draws the trail, the bet and the answer on the scene.
#[test]
fn aposta_confianca_e_trilha() {
    use utsim_ensino_core::nota::{Aposta, Direcao};
    use utsim_ensino_store::diario::LerRegistro;
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = app_em(dir.path());
    app.salvar_identidade("Ana Lima", "2027001", "");
    app.abrir_missao(0);
    frames(&mut app, &ctx, 2);
    {
        let m = app.missao.as_mut().unwrap();
        m.tentativa
            .previsoes
            .insert("gargalo".into(), RespostaPrevisao::Escolha(0));
        m.tentativa.confianca = Some(3);
        m.simular("2027001".into(), &NaHora, None);
    }
    frames(&mut app, &ctx, 4);
    assert_eq!(
        app.progresso
            .registro("ato1/furadeira")
            .unwrap()
            .trilha
            .len(),
        1
    );
    {
        let m = app.missao.as_mut().unwrap();
        m.tentativa.decisoes.insert("furacao".into(), 2.0);
        m.tentativa.aposta = Some(Aposta::Melhora);
        m.simular("2027001".into(), &NaHora, None);
    }
    frames(&mut app, &ctx, 4);
    let reg = app.progresso.registro("ato1/furadeira").unwrap().clone();
    assert_eq!(reg.trilha.len(), 2);
    assert_eq!(reg.trilha[1].aposta, Some(Aposta::Melhora));
    assert_eq!(reg.trilha[1].direcao, Some(Direcao::Melhorou));
    assert_eq!(reg.apostas(), (1, 1));
    assert_eq!(reg.tentativas, 2);
    // The bet is of one run: the next starts without it.
    assert_eq!(app.missao.as_ref().unwrap().tentativa.aposta, None);
    // The journal carries both, signed with the attempt.
    let diario = Perfil::em(dir.path()).diario();
    assert_eq!(diario.len(), 2);
    let t = &diario[1].registro().unwrap().tentativa;
    assert_eq!((t.aposta, t.confianca), (Some(Aposta::Melhora), Some(3)));
    // The trail is on disk, and comes back with the mission.
    let gravado = Perfil::em(dir.path()).progresso("campanha");
    assert_eq!(
        gravado.registro("ato1/furadeira").unwrap().trilha,
        reg.trilha
    );
    app.abrir_missao(0);
    assert_eq!(app.missao.as_ref().unwrap().tentativa.confianca, Some(3));
    // Other decisions than the last run: the bet is offered, and the screen draws it.
    {
        let m = app.missao.as_mut().unwrap();
        m.tentativa.decisoes.insert("furacao".into(), 1.0);
        m.tentativa.aposta = Some(Aposta::Piora);
    }
    frames(&mut app, &ctx, 3);
    assert_eq!(
        app.missao.as_ref().unwrap().tentativa.aposta,
        Some(Aposta::Piora)
    );
    // Back to the decisions of the last run: nothing to bet on.
    app.missao
        .as_mut()
        .unwrap()
        .tentativa
        .decisoes
        .insert("furacao".into(), 2.0);
    frames(&mut app, &ctx, 3);
    assert_eq!(app.missao.as_ref().unwrap().tentativa.aposta, None);
}

/// Hints that point (ED5): the second hint lights its indicator on the scene, an automatic
/// hint takes the playback to the instant that shows it, and the structure of a delivered
/// model is checked when its file is read.
#[test]
fn dicas_que_apontam_e_estrutura_do_modelo() {
    use utsim_ensino_core::serie::{Series, instante_do_maximo};
    use utsim_ensino_ui::missao::{estrutura_do_modelo, levar_ao_objeto};
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = app_em(dir.path());
    app.salvar_identidade("Ana Lima", "2027001", "");
    app.abrir_missao(0);
    {
        let m = app.missao.as_mut().unwrap();
        assert!(m.dica_na_cena && m.foco.is_none());
        // The second hint is open: the scene draws what it points at.
        m.tentativa.dicas = 2;
        m.tentativa
            .previsoes
            .insert("gargalo".into(), RespostaPrevisao::Escolha(1));
        m.simular("2027001".into(), &NaHora, None);
    }
    frames(&mut app, &ctx, 4);
    let m = app.missao.as_mut().unwrap();
    let r = m.resultado.clone().expect("resultado");
    assert_eq!(r.dicas_objetos.len(), r.dicas_automaticas.len());
    // "Show on the scene" of the busiest machine: the playback goes to the instant its
    // queue is the longest, and stops there.
    let a = m.animacao.as_mut().unwrap();
    a.ir_para(0.0);
    levar_ao_objeto(a, "furacao");
    let s = Series::de(&a.replay);
    let esperado = instante_do_maximo(&s.bloco("fila_furacao").unwrap().pontos);
    assert!(esperado > 0.0);
    assert!(
        (a.t - esperado).abs() < 1e-9,
        "t = {}, esperado {esperado}",
        a.t
    );
    assert!(a.pausado);
    // An object that the run does not have changes nothing.
    levar_ao_objeto(a, "nao_existe");
    assert!((a.t - esperado).abs() < 1e-9);
    // The object in focus for a moment, then no more.
    m.foco = Some(("furacao".into(), f64::MAX));
    frames(&mut app, &ctx, 2);
    assert!(app.missao.as_ref().unwrap().foco.is_some());
    app.missao.as_mut().unwrap().foco = Some(("furacao".into(), -1.0));
    frames(&mut app, &ctx, 2);
    assert!(app.missao.as_ref().unwrap().foco.is_none());

    // A modelling mission: the reference model has the whole structure, the model the
    // student starts from lacks some of it, and a file that is not a model says why.
    let p = app.pacote.clone().unwrap();
    let mc = p.missao("ato7/padaria").unwrap();
    let ron_de = |mo: &utsim_model::Model| {
        ron::ser::to_string_pretty(mo, ron::ser::PrettyConfig::default().struct_names(true))
            .unwrap()
    };
    let gabarito = estrutura_do_modelo(mc, &ron_de(mc.gabarito.as_ref().unwrap())).unwrap();
    assert!(!gabarito.is_empty());
    assert!(gabarito.iter().all(|c| c.1), "{gabarito:?}");
    let inicial = estrutura_do_modelo(mc, &ron_de(&mc.modelo)).unwrap();
    assert_eq!(inicial.len(), gabarito.len());
    assert!(inicial.iter().any(|c| !c.1), "{inicial:?}");
    assert!(estrutura_do_modelo(mc, "isto não é um modelo").is_err());
    // On the screen, right after the file is read.
    let i = p.indice("ato7/padaria").unwrap();
    app.abrir_missao(i);
    {
        let m = app.missao.as_mut().unwrap();
        m.estrutura = Some(Ok(inicial));
    }
    frames(&mut app, &ctx, 2);
    assert_eq!(app.tela, Tela::Missao);
}

/// Medals and mastery (ED6): a clean first run earns its medals, the experiment of the
/// sandbox earns another, and the map and the glossary draw them.
#[test]
fn medalhas_e_dominio_na_tela() {
    use utsim_ensino_core::medalhas::{Medalha, dominio};
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = app_em(dir.path());
    app.salvar_identidade("Ana Lima", "2027001", "");
    app.abrir_missao(0);
    {
        let m = app.missao.as_mut().unwrap();
        m.tentativa
            .previsoes
            .insert("gargalo".into(), RespostaPrevisao::Escolha(1));
        m.tentativa.decisoes.insert("furacao".into(), 2.0);
        m.tentativa.justificativas = vec![Some(0)];
        m.simular("2027001".into(), &NaHora, None);
    }
    frames(&mut app, &ctx, 4);
    assert_eq!(
        app.progresso.registro("ato1/furadeira").unwrap().medalhas,
        vec![Medalha::DePrimeira, Medalha::Enxuta, Medalha::SemDicas]
    );
    // The same scenario twice is not an experiment; two different ones are.
    app.abrir_areia(0);
    app.areia
        .as_mut()
        .unwrap()
        .comparar("2027001".into(), &NaHora, None);
    frames(&mut app, &ctx, 3);
    assert!(
        !app.progresso
            .registro("ato1/furadeira")
            .unwrap()
            .medalhas
            .contains(&Medalha::Cientista)
    );
    {
        let s = app.areia.as_mut().unwrap();
        s.b.insert("furacao".into(), 2.0);
        s.comparar("2027001".into(), &NaHora, None);
    }
    frames(&mut app, &ctx, 3);
    assert!(
        app.progresso
            .registro("ato1/furadeira")
            .unwrap()
            .medalhas
            .contains(&Medalha::Cientista)
    );
    assert!(app.mensagem.is_some(), "a medalha nova é dita na barra");
    // On disk.
    assert_eq!(
        Perfil::em(dir.path())
            .progresso("campanha")
            .registro("ato1/furadeira")
            .unwrap()
            .medalhas
            .len(),
        4
    );
    // The mastery: the three concepts of the mission, one mission each.
    let p = app.pacote.clone().unwrap();
    let feitos: u32 = dominio(&p, &app.progresso).iter().map(|d| d.feitas).sum();
    assert_eq!(feitos, 3);
    for t in [Tela::Mapa, Tela::Glossario] {
        app.tela = t;
        frames(&mut app, &ctx, 2);
    }
    app.abrir_missao(0);
    frames(&mut app, &ctx, 2);
}

/// The class mode (ED7): mission 1.1 led from the situation to the confrontation, with
/// the votes of the class before and after the talk in pairs, and nothing kept in the
/// progress or in the journal of the teacher.
#[test]
fn modo_aula_do_comeco_ao_fim() {
    use utsim_ensino_core::aula::Passo;
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = app_em(dir.path());
    app.salvar_identidade("Prof. Lima", "prof01", "");
    app.config.professor = true;
    // The map of the teacher offers the class mode.
    frames(&mut app, &ctx, 2);
    assert!(app.abrir_aula(0));
    assert_eq!(app.tela, Tela::Aula);
    frames(&mut app, &ctx, 2);
    assert_eq!(
        app.aula.as_ref().unwrap().passos,
        vec![
            Passo::Situacao,
            Passo::Previsao,
            Passo::Decisao,
            Passo::Rodada,
            Passo::Confronto
        ]
    );
    {
        let m = app.missao.as_ref().unwrap();
        assert!(m.aula && m.cena_trancada && !m.previsao_travada);
        assert!(m.resultado.is_none() && m.trabalho.is_none());
    }

    // The prediction: the hands of each option, the talk in pairs and the hands again.
    assert!(app.aula.as_mut().unwrap().avancar());
    {
        let v = app
            .aula
            .as_mut()
            .unwrap()
            .aula
            .votos
            .get_mut("gargalo")
            .unwrap();
        v.votacoes[0] = vec![14, 10, 6];
        assert!(v.votar_de_novo());
        v.votacoes[1] = vec![6, 21, 3];
    }
    frames(&mut app, &ctx, 2);
    {
        let m = app.missao.as_ref().unwrap();
        // The votes are still open, and the most voted option is the prediction of the
        // class.
        assert!(!m.previsao_travada);
        assert_eq!(
            m.tentativa.previsoes.get("gargalo"),
            Some(&RespostaPrevisao::Escolha(1))
        );
        assert!(m.resultado.is_none());
    }

    // The decision: the levers open, the votes closed, and still no graded run.
    assert!(app.aula.as_mut().unwrap().avancar());
    app.missao
        .as_mut()
        .unwrap()
        .tentativa
        .decisoes
        .insert("furacao".into(), 2.0);
    frames(&mut app, &ctx, 3);
    {
        let m = app.missao.as_ref().unwrap();
        assert!(m.previsao_travada && !m.cena_trancada);
        assert!(m.resultado.is_none());
    }

    // The run starts on its own when the step comes.
    assert!(app.aula.as_mut().unwrap().avancar());
    frames(&mut app, &ctx, 4);
    {
        let m = app.missao.as_ref().unwrap();
        let r = m.resultado.as_ref().expect("a rodada da turma");
        assert!(r.resolvida);
        assert!(r.previsoes[0].certa);
        assert!(m.animacao.is_some() && m.grafico.is_some());
        assert!(m.cena_trancada);
        // Nothing is kept: no run counted, no progress, no journal.
        assert_eq!(m.rodadas, 0);
    }
    assert!(app.progresso.registro("ato1/furadeira").is_none());
    assert!(app.perfil.diario().is_empty());
    assert!(!dir.path().join("progresso").join("campanha.json").exists());

    // The confrontation, and the votes kept in the table of the profile (twice: the
    // second class goes under the first).
    assert!(app.aula.as_mut().unwrap().avancar());
    assert_eq!(app.aula.as_ref().unwrap().passo(), Passo::Confronto);
    assert!(!app.aula.as_mut().unwrap().avancar());
    frames(&mut app, &ctx, 3);
    let linhas = {
        let m = app.missao.as_ref().unwrap();
        app.aula.as_ref().unwrap().aula.ata(
            "2027-03-01 08:00",
            "campanha",
            &m.missao().missao,
            m.resultado.as_ref(),
        )
    };
    let arquivo = app.perfil.guardar_ata(&linhas).unwrap();
    app.perfil.guardar_ata(&linhas).unwrap();
    let tabela = std::fs::read_to_string(&arquivo).unwrap();
    assert!(tabela.starts_with('\u{feff}'));
    assert_eq!(tabela.lines().count(), 7);
    assert!(tabela.contains(";gargalo;Furação;1;10;21"));

    // Another decision: back to the decision step, and the run is done again.
    assert!(app.aula.as_mut().unwrap().ir(Passo::Decisao));
    {
        let d = &mut app.missao.as_mut().unwrap().tentativa.decisoes;
        d.insert("furacao".into(), 1.0);
        d.insert("pintura".into(), 2.0);
    }
    frames(&mut app, &ctx, 3);
    assert!(app.aula.as_mut().unwrap().ir(Passo::Confronto));
    frames(&mut app, &ctx, 4);
    assert!(
        !app.missao
            .as_ref()
            .unwrap()
            .resultado
            .as_ref()
            .unwrap()
            .resolvida
    );
    assert!(app.perfil.diario().is_empty());

    // Out of the class mode, the mission of the teacher is as it was: never run.
    app.sair_da_aula();
    assert_eq!(app.tela, Tela::Mapa);
    assert!(app.missao.is_none() && app.aula.is_none());
    frames(&mut app, &ctx, 2);
    app.abrir_missao(0);
    frames(&mut app, &ctx, 2);
    {
        let m = app.missao.as_ref().unwrap();
        assert!(!m.aula && m.rodadas == 0 && m.resultado.is_none());
    }
    // A modelling mission is not led in class.
    let p = app.pacote.clone().unwrap();
    let padaria = p
        .missoes
        .iter()
        .position(|m| m.missao.id == "ato7/padaria")
        .unwrap();
    assert!(!app.abrir_aula(padaria));
    assert_eq!(app.tela, Tela::Missao);
    // A mission whose prediction is a number: the guesses of the class, the one in the
    // middle as its prediction.
    let celula = p
        .missoes
        .iter()
        .position(|m| m.missao.id == "ato6/celula")
        .unwrap();
    assert!(app.abrir_aula(celula));
    app.aula.as_mut().unwrap().ir(Passo::Previsao);
    app.aula
        .as_mut()
        .unwrap()
        .aula
        .votos
        .get_mut("ocupacao")
        .unwrap()
        .palpites = vec![0.5, 0.7, 0.95];
    frames(&mut app, &ctx, 2);
    assert_eq!(
        app.missao
            .as_ref()
            .unwrap()
            .tentativa
            .previsoes
            .get("ocupacao"),
        Some(&RespostaPrevisao::Valor(0.7))
    );
    app.aula.as_mut().unwrap().ir(Passo::Confronto);
    frames(&mut app, &ctx, 4);
    assert!(app.missao.as_ref().unwrap().resultado.is_some());
}

/// A class folder with `n` students in the list (`ra000`, `ra001`…), and the app of the
/// first of them, who joined the class by the folder.
fn turma_com_aluno(dir: &std::path::Path, n: usize) -> (std::path::PathBuf, App) {
    let turma_dir = dir.join("turma");
    let csv: String = std::iter::once("nome;registro".to_string())
        .chain((0..n).map(|i| format!("Aluno {i:02};ra{i:03}")))
        .collect::<Vec<_>>()
        .join("\n");
    let alunos = utsim_ensino_core::turma::importar_alunos(&csv).unwrap();
    criar_turma(&turma_dir, "PCP", "2027-1", "aula", "", &alunos).unwrap();
    let mut aluno = app_em(&dir.join("aluno"));
    aluno.salvar_identidade("Aluno 00", "ra000", "");
    let c = utsim_ensino_store::arquivos::Convite::ler(&turma_dir.join("convite.utsc")).unwrap();
    aluno.config.turma = Some(utsim_ensino_store::perfil::Vinculo {
        convite: c,
        pasta: Some(turma_dir.clone()),
    });
    aluno.salvar_config();
    (turma_dir, aluno)
}

/// The other students of the class (`ra001` on) vote straight in the folder: student `i`
/// answers `voto(i)` to `pergunta`, in the vote that is open.
fn outros_votam(
    turma_dir: &std::path::Path,
    alunos: std::ops::Range<usize>,
    pergunta: &str,
    voto: impl Fn(usize) -> RespostaPrevisao,
) {
    use utsim_ensino_core::aula::Cedula;
    let pasta = utsim_ensino_store::pasta::PastaTurma {
        dir: turma_dir.to_path_buf(),
    };
    let s = pasta.aula().unwrap().expect("a aula aberta");
    let votacao = s
        .perguntas
        .iter()
        .find(|p| p.pergunta.id == pergunta)
        .unwrap()
        .votacao;
    for i in alunos {
        let registro = format!("ra{i:03}");
        let mut c = pasta
            .cedula(&s.id, &registro)
            .unwrap_or_else(|| Cedula::nova(&s.id, &registro));
        assert!(c.votar(pergunta, votacao, voto(i)));
        pasta.votar(&c).unwrap();
    }
}

#[test]
fn alunos_votam_pelo_app_no_modo_aula() {
    use utsim_ensino_core::aula::Passo;
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let ctx_aluno = Context::default();
    let (turma_dir, mut aluno) = turma_com_aluno(dir.path(), 30);
    let sessao = turma_dir.join("aula").join("sessao.json");
    // No class yet: no band, and no vote goes anywhere.
    frames(&mut aluno, &ctx_aluno, 2);
    assert!(aluno.voto.sessao.is_none());
    assert!(!aluno.votar("gargalo", RespostaPrevisao::Escolha(0)));

    // The teacher leads mission 1.1 in class and turns on the votes of the apps.
    let mut prof = app_em(&dir.path().join("prof"));
    prof.salvar_identidade("Prof. Lima", "prof01", "");
    prof.config.professor = true;
    prof.config.turmas_professor = vec![turma_dir.clone()];
    // Out of class mode there is nothing to turn on.
    assert!(!prof.votos_pelo_app(&turma_dir));
    assert!(prof.abrir_aula(0));
    // A folder that is not a class folder: the screen says why, and the hands stay typed.
    assert!(!prof.votos_pelo_app(&dir.path().join("nada")));
    assert!(prof.aula.as_ref().unwrap().erro_ao_vivo.is_some());
    frames(&mut prof, &ctx, 2);
    assert!(!sessao.exists());
    assert!(prof.votos_pelo_app(&turma_dir));
    frames(&mut prof, &ctx, 2);
    {
        let e = prof.aula.as_ref().unwrap();
        let v = e.ao_vivo.as_ref().unwrap();
        assert!(e.erro_ao_vivo.is_none() && v.erro.is_none());
        assert_eq!(v.esperados, 30);
        assert!(!v.publicada.as_ref().unwrap().aberta);
    }
    assert!(sessao.exists());

    // The student sees the class, but the votes open only in the prediction step.
    aluno.ler_aula();
    frames(&mut aluno, &ctx_aluno, 2);
    {
        let s = aluno.voto.sessao.as_ref().expect("a aula do professor");
        assert!(!s.aberta);
        assert_eq!(s.missao, "ato1/furadeira");
        assert_eq!(s.perguntas[0].pergunta.opcoes.len(), 3);
    }
    assert!(!aluno.votar("gargalo", RespostaPrevisao::Escolha(0)));
    aluno.tela = Tela::Voto;
    frames(&mut aluno, &ctx_aluno, 2);

    // The prediction step: the student votes, and so do the other 29 (14, 10 and 6).
    assert!(prof.aula.as_mut().unwrap().avancar());
    frames(&mut prof, &ctx, 2);
    aluno.ler_aula();
    assert!(aluno.voto.sessao.as_ref().unwrap().aberta);
    // What does not fit the question is not a vote.
    assert!(!aluno.votar("gargalo", RespostaPrevisao::Escolha(7)));
    assert!(!aluno.votar("gargalo", RespostaPrevisao::Valor(1.0)));
    assert!(!aluno.votar("nada", RespostaPrevisao::Escolha(0)));
    assert!(aluno.votar("gargalo", RespostaPrevisao::Escolha(2)));
    // The student changes the vote while it is open.
    assert!(aluno.votar("gargalo", RespostaPrevisao::Escolha(0)));
    frames(&mut aluno, &ctx_aluno, 2);
    assert!(
        turma_dir
            .join("aula")
            .join("votos")
            .join("ra000.json")
            .exists()
    );
    let primeira = |i: usize| {
        RespostaPrevisao::Escolha(if i < 14 {
            0
        } else if i < 24 {
            1
        } else {
            2
        })
    };
    outros_votam(&turma_dir, 1..23, "gargalo", primeira);
    prof.aula
        .as_mut()
        .unwrap()
        .ao_vivo
        .as_mut()
        .unwrap()
        .reler();
    frames(&mut prof, &ctx, 2);
    {
        // 23 of 30 so far.
        let e = prof.aula.as_ref().unwrap();
        assert_eq!(e.aula.votos["gargalo"].votacoes, vec![vec![14, 9, 0]]);
        assert_eq!(e.ao_vivo.as_ref().unwrap().votaram, 23);
    }
    outros_votam(&turma_dir, 23..30, "gargalo", primeira);
    prof.aula
        .as_mut()
        .unwrap()
        .ao_vivo
        .as_mut()
        .unwrap()
        .reler();
    frames(&mut prof, &ctx, 2);
    {
        let e = prof.aula.as_ref().unwrap();
        assert_eq!(e.aula.votos["gargalo"].votacoes, vec![vec![14, 10, 6]]);
        assert_eq!(e.ao_vivo.as_ref().unwrap().votaram, 30);
        // The most voted option is the prediction of the class, as with the hands.
        assert_eq!(
            prof.missao
                .as_ref()
                .unwrap()
                .tentativa
                .previsoes
                .get("gargalo"),
            Some(&RespostaPrevisao::Escolha(0))
        );
    }

    // The vote after the talk in pairs: the first count stays, the apps vote once more.
    assert!(
        prof.aula
            .as_mut()
            .unwrap()
            .aula
            .votos
            .get_mut("gargalo")
            .unwrap()
            .votar_de_novo()
    );
    frames(&mut prof, &ctx, 2);
    aluno.ler_aula();
    assert_eq!(aluno.voto.sessao.as_ref().unwrap().perguntas[0].votacao, 1);
    frames(&mut aluno, &ctx_aluno, 2);
    assert!(aluno.votar("gargalo", RespostaPrevisao::Escolha(1)));
    {
        let c = aluno.voto.cedula.as_ref().unwrap();
        assert_eq!(c.voto("gargalo", 0), Some(RespostaPrevisao::Escolha(0)));
        assert_eq!(c.voto("gargalo", 1), Some(RespostaPrevisao::Escolha(1)));
    }
    outros_votam(&turma_dir, 1..30, "gargalo", |i| {
        RespostaPrevisao::Escolha(if i < 6 {
            0
        } else if i < 27 {
            1
        } else {
            2
        })
    });
    prof.aula
        .as_mut()
        .unwrap()
        .ao_vivo
        .as_mut()
        .unwrap()
        .reler();
    frames(&mut prof, &ctx, 2);
    assert_eq!(
        prof.aula.as_ref().unwrap().aula.votos["gargalo"].votacoes,
        vec![vec![14, 10, 6], vec![5, 22, 3]]
    );
    frames(&mut aluno, &ctx_aluno, 2);

    // The decision: the votes close. A vote that reaches the folder late is not counted.
    assert!(prof.aula.as_mut().unwrap().avancar());
    prof.missao
        .as_mut()
        .unwrap()
        .tentativa
        .decisoes
        .insert("furacao".into(), 2.0);
    frames(&mut prof, &ctx, 3);
    aluno.ler_aula();
    assert!(!aluno.voto.sessao.as_ref().unwrap().aberta);
    assert!(!aluno.votar("gargalo", RespostaPrevisao::Escolha(2)));
    outros_votam(&turma_dir, 1..30, "gargalo", |_| {
        RespostaPrevisao::Escolha(2)
    });
    prof.aula
        .as_mut()
        .unwrap()
        .ao_vivo
        .as_mut()
        .unwrap()
        .reler();
    frames(&mut prof, &ctx, 2);
    assert_eq!(
        prof.aula.as_ref().unwrap().aula.votos["gargalo"].votacoes[1],
        vec![5, 22, 3]
    );
    frames(&mut aluno, &ctx_aluno, 2);

    // The run and the confrontation: the class file brings the right answer, and the
    // student sees it beside the own vote.
    assert!(prof.aula.as_mut().unwrap().avancar());
    frames(&mut prof, &ctx, 4);
    aluno.ler_aula();
    assert!(aluno.voto.sessao.as_ref().unwrap().gabarito.is_empty());
    assert!(prof.aula.as_mut().unwrap().avancar());
    assert_eq!(prof.aula.as_ref().unwrap().passo(), Passo::Confronto);
    frames(&mut prof, &ctx, 3);
    aluno.ler_aula();
    {
        let s = aluno.voto.sessao.as_ref().unwrap();
        let g = &s.gabarito["gargalo"];
        assert_eq!(g.opcao, Some(1));
        let c = aluno.voto.cedula.as_ref().unwrap();
        assert!(g.acertou(c.voto("gargalo", 1).unwrap()));
    }
    frames(&mut aluno, &ctx_aluno, 2);
    // Nothing of the class goes to the progress or to the journal, of either of them.
    assert!(aluno.perfil.diario().is_empty() && prof.perfil.diario().is_empty());
    assert!(aluno.progresso.registro("ato1/furadeira").is_none());
    assert!(!turma_dir.join("entregas").join("ra000").exists());

    // The student closes and opens the app in the middle of the class: the votes sent
    // are still there.
    let mut de_novo = app_em(&dir.path().join("aluno"));
    de_novo.tela = Tela::Mapa;
    de_novo.ler_aula();
    assert_eq!(
        de_novo
            .voto
            .cedula
            .as_ref()
            .and_then(|c| c.voto("gargalo", 1)),
        Some(RespostaPrevisao::Escolha(1))
    );

    // Back to typed hands: the class file goes, the counts stay.
    prof.aula.as_mut().unwrap().desligar_app();
    frames(&mut prof, &ctx, 2);
    assert!(!sessao.exists());
    assert_eq!(
        prof.aula.as_ref().unwrap().aula.votos["gargalo"].votacoes,
        vec![vec![14, 10, 6], vec![5, 22, 3]]
    );
    aluno.ler_aula();
    assert!(aluno.voto.sessao.is_none() && aluno.voto.cedula.is_none());
    frames(&mut aluno, &ctx_aluno, 2);
    assert_eq!(aluno.tela, Tela::Voto);

    // Leaving the class mode with the votes on also ends the class in the folder.
    assert!(prof.votos_pelo_app(&turma_dir));
    frames(&mut prof, &ctx, 2);
    assert!(sessao.exists());
    prof.sair_da_aula();
    assert!(!sessao.exists());

    // A number as the prediction: each app sends a guess, and the one in the middle is
    // the prediction of the class.
    let p = prof.pacote.clone().unwrap();
    let celula = p
        .missoes
        .iter()
        .position(|m| m.missao.id == "ato6/celula")
        .unwrap();
    assert!(prof.abrir_aula(celula));
    assert!(prof.votos_pelo_app(&turma_dir));
    prof.aula.as_mut().unwrap().ir(Passo::Previsao);
    frames(&mut prof, &ctx, 2);
    aluno.ler_aula();
    assert!(!aluno.votar("ocupacao", RespostaPrevisao::Escolha(0)));
    assert!(aluno.votar("ocupacao", RespostaPrevisao::Valor(0.7)));
    frames(&mut aluno, &ctx_aluno, 2);
    outros_votam(&turma_dir, 1..30, "ocupacao", |i| {
        RespostaPrevisao::Valor(0.40 + 0.02 * i as f64)
    });
    prof.aula
        .as_mut()
        .unwrap()
        .ao_vivo
        .as_mut()
        .unwrap()
        .reler();
    frames(&mut prof, &ctx, 2);
    {
        let v = &prof.aula.as_ref().unwrap().aula.votos["ocupacao"];
        assert_eq!(v.palpites.len(), 30);
        assert_eq!(
            prof.missao
                .as_ref()
                .unwrap()
                .tentativa
                .previsoes
                .get("ocupacao"),
            Some(&RespostaPrevisao::Valor(v.mediana().unwrap()))
        );
    }
    prof.aula.as_mut().unwrap().ir(Passo::Confronto);
    frames(&mut prof, &ctx, 4);
    aluno.ler_aula();
    assert!(
        aluno.voto.sessao.as_ref().unwrap().gabarito["ocupacao"]
            .opcao
            .is_none()
    );
    frames(&mut aluno, &ctx_aluno, 2);

    // A class the teacher left open (the app was closed in the middle) is over for the
    // student after some hours.
    let mut tarde = App::com(
        Perfil::em(&dir.path().join("aluno")),
        Arc::new(NaHora),
        || 1_800_000_000_000 + utsim_ensino_core::aula::VALIDADE_MS,
    );
    tarde.tela = Tela::Mapa;
    tarde.ler_aula();
    assert!(tarde.voto.sessao.is_none());
    // The app of the teacher closes with the class on: the class file goes with it.
    drop(prof);
    assert!(!sessao.exists());
}

/// One frame with the space bar going down or up. A press without the key going up
/// first is the repeat of a key held down (egui marks it so).
fn barra_de_espaco(app: &mut App, ctx: &Context, apertada: bool) {
    let entrada = RawInput {
        events: vec![egui::Event::Key {
            key: egui::Key::Space,
            physical_key: None,
            pressed: apertada,
            repeat: false,
            modifiers: Default::default(),
        }],
        ..Default::default()
    };
    let mut out = ctx.run_ui(entrada, |ui| app.draw(ui));
    out.textures_delta.clear();
}

#[test]
fn cronometro_na_cena_da_missao_6_4() {
    use utsim_ensino_core::missao::Previsao;
    use utsim_ensino_ui::cronometro::Marca;
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = app_em(dir.path());
    app.salvar_identidade("Ana Lima", "2027001", "");
    let p = app.pacote.clone().unwrap();
    let i = p
        .missoes
        .iter()
        .position(|m| m.missao.id == "ato6/cronometragem")
        .unwrap();
    app.abrir_missao(i);
    frames(&mut app, &ctx, 3);
    // The observation of the station is on the scene before any run, from its start.
    let ciclos = {
        let m = app.missao.as_mut().unwrap();
        let c = m.cronometro.as_ref().expect("o cronômetro da missão");
        assert!(c.pronto && c.erro.is_none() && c.trabalho.is_none());
        assert!(c.ciclos.len() >= 55);
        assert!(m.cena_viva && m.resultado.is_none());
        let a = m.animacao.as_mut().unwrap();
        assert_eq!(a.replay.stop_time, 1800.0);
        assert!(a.t < 1.0);
        // The student pauses to read the screen: the test moves the time by itself.
        a.pausado = true;
        c.ciclos.clone()
    };

    // A student who marks the start and the end of eight cycles at the right instants.
    for c in &ciclos[..8] {
        let m = app.missao.as_mut().unwrap();
        m.animacao.as_mut().unwrap().ir_para(c.inicio);
        let cron = m.cronometro.as_mut().unwrap();
        assert_eq!(cron.marcar(c.inicio), Marca::Inicio);
        // An end that is not after the start is no reading.
        assert_eq!(cron.marcar(c.inicio), Marca::Nada);
        assert_eq!(cron.marcar(c.fim), Marca::Leitura);
        frames(&mut app, &ctx, 1);
    }
    {
        let cron = app.missao.as_ref().unwrap().cronometro.as_ref().unwrap();
        assert_eq!(cron.amostra.n(), 8);
        assert!(cron.aberta.is_none() && !cron.conferida);
        let conf = cron.conferencia();
        assert!(conf.erro_de_leitura.unwrap() < 1e-9);
        // The mean of the sample is the time of the model within the 5 % of the mission.
        assert!(conf.erro_da_media(&cron.amostra).unwrap().abs() < 0.05);
        assert!((conf.media_verdadeira.unwrap() - 25.5).abs() < 0.5);
    }
    // The sample against the model, on the screen.
    app.missao
        .as_mut()
        .unwrap()
        .cronometro
        .as_mut()
        .unwrap()
        .conferida = true;
    frames(&mut app, &ctx, 2);

    // The space bar marks: the ninth cycle, by the keyboard. A key held down marks once.
    let nono = ciclos[8];
    app.missao
        .as_mut()
        .unwrap()
        .animacao
        .as_mut()
        .unwrap()
        .ir_para(nono.inicio);
    barra_de_espaco(&mut app, &ctx, true);
    barra_de_espaco(&mut app, &ctx, true);
    barra_de_espaco(&mut app, &ctx, false);
    {
        let m = app.missao.as_mut().unwrap();
        let aberta = m
            .cronometro
            .as_ref()
            .unwrap()
            .aberta
            .expect("um ciclo aberto");
        assert!((aberta - nono.inicio).abs() < 0.5);
        m.animacao.as_mut().unwrap().ir_para(nono.fim);
    }
    barra_de_espaco(&mut app, &ctx, true);
    barra_de_espaco(&mut app, &ctx, false);
    {
        let cron = app.missao.as_ref().unwrap().cronometro.as_ref().unwrap();
        assert!(cron.aberta.is_none());
        assert_eq!(cron.amostra.n(), 9);
        assert!((cron.amostra.leituras[8].tempo() - nono.tempo()).abs() < 0.5);
    }

    // The graded run of the mission (its three calculations): the observation stays on
    // the scene where it was, and the sample is still there.
    let antes = app.missao.as_ref().unwrap().animacao.as_ref().unwrap().t;
    {
        let m = app.missao.as_mut().unwrap();
        for q in &p.missoes[i].missao.previsao {
            if let Previsao::Calculo { id, calculo, .. } = q {
                m.tentativa
                    .previsoes
                    .insert(id.clone(), RespostaPrevisao::Valor(calculo.valor()));
            }
        }
        m.tentativa.justificativas = vec![Some(0), Some(0)];
        m.simular("2027001".into(), &NaHora, None);
    }
    frames(&mut app, &ctx, 3);
    {
        let m = app.missao.as_ref().unwrap();
        assert!(m.resultado.as_ref().expect("resultado").resolvida);
        let a = m.animacao.as_ref().unwrap();
        assert_eq!(a.replay.stop_time, 1800.0);
        assert_eq!(a.t, antes);
        assert!(m.grafico.is_some());
        assert_eq!(m.cronometro.as_ref().unwrap().amostra.n(), 9);
    }
    // The sample is practice: it is not in the attempt of the journal.
    assert_eq!(app.perfil.diario().len(), 1);
    let gravado: String = std::fs::read_dir(dir.path().join("diario"))
        .unwrap()
        .map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap())
        .collect();
    assert!(gravado.contains("ato6/cronometragem"));
    assert!(!gravado.contains("leituras") && !gravado.contains("cronometro\""));

    // A cycle being timed is dropped when the student goes back in the observation.
    {
        let m = app.missao.as_mut().unwrap();
        m.animacao.as_mut().unwrap().ir_para(600.0);
        m.cronometro.as_mut().unwrap().marcar(600.0);
        m.animacao.as_mut().unwrap().ir_para(300.0);
    }
    frames(&mut app, &ctx, 1);
    assert!(
        app.missao
            .as_ref()
            .unwrap()
            .cronometro
            .as_ref()
            .unwrap()
            .aberta
            .is_none()
    );
    // And at the end of the observation.
    {
        let m = app.missao.as_mut().unwrap();
        m.animacao.as_mut().unwrap().ir_para(1700.0);
        m.cronometro.as_mut().unwrap().marcar(1700.0);
        m.animacao.as_mut().unwrap().ir_para(1800.0);
    }
    frames(&mut app, &ctx, 1);
    {
        let cron = app.missao.as_mut().unwrap().cronometro.as_mut().unwrap();
        assert!(cron.aberta.is_none());
        cron.apagar_ultima();
        assert_eq!(cron.amostra.n(), 8);
        cron.limpar();
        assert!(cron.amostra.n() == 0 && !cron.conferida);
    }
    frames(&mut app, &ctx, 2);

    // A mission without a stopwatch has none, and neither has this one led in class.
    app.abrir_missao(0);
    frames(&mut app, &ctx, 2);
    assert!(app.missao.as_ref().unwrap().cronometro.is_none());
    app.config.professor = true;
    assert!(app.abrir_aula(i));
    frames(&mut app, &ctx, 3);
    assert!(app.missao.as_ref().unwrap().cronometro.is_none());
}

/// Mission 6.5 open for a student whose station gives an accepted sample to whoever marks
/// the right instants (most do, as the 95 % of the recipe promises): the app, the index of
/// the mission and the record of the student.
fn missao_6_5(dir: &std::path::Path) -> (App, usize, String) {
    use utsim_ensino_core::cronometro::{Amostra, avaliar};
    let p = utsim_ensino_core::campanha::carregar_campanha().unwrap();
    let i = p
        .missoes
        .iter()
        .position(|m| m.missao.id == "ato6/cronoanalise")
        .unwrap();
    let mc = &p.missoes[i];
    let cfg = mc.missao.cronometro_avaliado().unwrap();
    let registro = (1..40)
        .map(|k| format!("20270{k:02}"))
        .find(|r| {
            let cs = utsim_ensino_core::motor::ciclos_avaliados(mc, r).unwrap();
            let mut a = Amostra::default();
            for c in &cs[..amostra_certa(&cs, cfg.minimo, cfg.erro)] {
                a.marcar(c.inicio, c.fim);
            }
            avaliar(cfg, Some(&a), &cs).desempenho == 1.0
        })
        .unwrap();
    let mut app = App::com(Perfil::em(dir), Arc::new(NaHora), || 1_800_000_000_000);
    app.salvar_identidade("Ana Lima", &registro, "");
    app.abrir_missao(i);
    (app, i, registro)
}

/// How many of the first cycles make a sample of the size its own numbers ask for.
fn amostra_certa(cs: &[utsim_ensino_core::cronometro::Ciclo], minimo: usize, erro: f64) -> usize {
    let mut n = minimo;
    loop {
        let mut a = utsim_ensino_core::cronometro::Amostra::default();
        for c in &cs[..n] {
            a.marcar(c.inicio, c.fim);
        }
        match a.ciclos_necessarios(erro) {
            Some(k) if (k as usize) > n && (k as usize) <= cs.len() => n = k as usize,
            _ => return n,
        }
    }
}

/// The student answers the questions of mission 6.5 from the sample on the stopwatch,
/// with the right justifications.
fn responder_pela_amostra(app: &mut App) {
    use utsim_ensino_core::missao::Previsao;
    let m = app.missao.as_mut().unwrap();
    let a = m.cronometro.as_ref().unwrap().amostra.clone();
    let mc = m.missao().clone();
    for q in &mc.missao.previsao {
        if let Previsao::Amostra { id, questao, .. } = q {
            m.tentativa.previsoes.insert(
                id.clone(),
                RespostaPrevisao::Valor(questao.valor(&a).unwrap()),
            );
        }
    }
    m.tentativa.justificativas = vec![Some(0), Some(0)];
}

#[test]
fn amostra_do_cronometro_vale_nota_na_missao_6_5() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let (mut app, i, registro) = missao_6_5(&dir.path().join("aluno"));
    frames(&mut app, &ctx, 3);
    let (ciclos, minimo, erro) = {
        let m = app.missao.as_mut().unwrap();
        let cfg = m.missao().missao.cronometro_avaliado().unwrap().clone();
        let c = m.cronometro.as_ref().expect("o cronômetro da missão");
        assert!(c.pronto && c.avaliada.is_none());
        m.animacao.as_mut().unwrap().pausado = true;
        (c.ciclos.clone(), cfg.minimo, cfg.erro)
    };
    assert!(ciclos.len() >= 60);

    // The student times the cycles the sample itself asks for, at the right instants.
    let n = amostra_certa(&ciclos, minimo, erro);
    for c in &ciclos[..n] {
        let m = app.missao.as_mut().unwrap();
        m.animacao.as_mut().unwrap().ir_para(c.fim);
        let cron = m.cronometro.as_mut().unwrap();
        cron.marcar(c.inicio);
        cron.marcar(c.fim);
    }
    frames(&mut app, &ctx, 2);
    // The answers come from the sample, and the run takes the sample with it.
    responder_pela_amostra(&mut app);
    app.missao
        .as_mut()
        .unwrap()
        .simular(registro.clone(), &NaHora, None);
    frames(&mut app, &ctx, 3);
    {
        let m = app.missao.as_ref().unwrap();
        let r = m.resultado.as_ref().expect("resultado");
        let ra = r.amostra.as_ref().expect("a amostra na nota");
        assert!(ra.aceita && ra.n == n, "{ra:?}");
        assert!(r.previsoes.iter().all(|p| p.certa), "{:?}", r.previsoes);
        assert!(r.resolvida);
        assert_eq!((r.estrelas, r.nota), (3, 100.0));
        let cron = m.cronometro.as_ref().unwrap();
        assert!(cron.ja_avaliada());
        assert!(m.previsao_travada);
        // The observation stayed on the scene.
        assert_eq!(m.animacao.as_ref().unwrap().replay.stop_time, 2400.0);
    }
    assert!(
        app.progresso
            .registro("ato6/cronoanalise")
            .is_some_and(|r| r.resolvida)
    );
    // The sample is in the signed attempt of the journal.
    let gravado: String = std::fs::read_dir(dir.path().join("aluno").join("diario"))
        .unwrap()
        .map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap())
        .collect();
    assert!(gravado.contains("leituras"));

    // One more reading: the sample is another, and its numbers are hidden again (the
    // questions open for it).
    {
        let m = app.missao.as_mut().unwrap();
        let c = ciclos[n];
        let cron = m.cronometro.as_mut().unwrap();
        cron.marcar(c.inicio);
        cron.marcar(c.fim);
        assert!(!cron.ja_avaliada());
    }
    frames(&mut app, &ctx, 2);

    // The mission opened again brings the sample of the attempt back.
    app.abrir_missao(i);
    frames(&mut app, &ctx, 3);
    {
        let cron = app.missao.as_ref().unwrap().cronometro.as_ref().unwrap();
        assert_eq!(cron.amostra.n(), n);
        assert!(cron.ja_avaliada());
    }

    // The teacher grades the delivery: the same result from the signed sample, and the
    // sample in the cell of the matrix.
    let p = app.pacote.clone().unwrap();
    let entrega = app.perfil.entrega().unwrap();
    let correcao = utsim_ensino_store::correcao::corrigir_turma(
        &p,
        utsim_ensino_core::pacote::Registro::Melhor,
        &[],
        &[entrega],
        &|_, _| {},
        &std::sync::atomic::AtomicBool::new(false),
    );
    let linha = correcao
        .matriz
        .linhas
        .iter()
        .find(|l| l.aluno.registro == registro)
        .expect("o aluno na matriz");
    let cel = linha.celulas[i].as_ref().expect("a missão 6.5 na matriz");
    assert!(cel.resolvida && cel.nota == 100.0);
    let (lidas, desvio) = cel.amostra.expect("a amostra na célula");
    assert_eq!(lidas, n);
    assert!(desvio.unwrap().abs() <= erro);

    // Another student marks every end 3 s late: the answers are right for that sample,
    // the sample is not accepted, and the mission is not solved.
    let (mut outro, _, registro) = missao_6_5(&dir.path().join("outro"));
    frames(&mut outro, &ctx, 3);
    {
        let m = outro.missao.as_mut().unwrap();
        m.animacao.as_mut().unwrap().pausado = true;
        let cron = m.cronometro.as_mut().unwrap();
        for c in ciclos[..n].iter() {
            cron.marcar(c.inicio);
            cron.marcar(c.fim + 3.0);
        }
    }
    responder_pela_amostra(&mut outro);
    outro
        .missao
        .as_mut()
        .unwrap()
        .simular(registro, &NaHora, None);
    frames(&mut outro, &ctx, 3);
    {
        let r = outro.missao.as_ref().unwrap().resultado.as_ref().unwrap();
        let ra = r.amostra.as_ref().unwrap();
        assert!(!ra.aceita && ra.vies.unwrap() > 2.9, "{ra:?}");
        assert!(r.previsoes.iter().all(|p| p.certa));
        assert!(!r.resolvida);
    }
    // The teacher cannot lead this mission in class.
    outro.config.professor = true;
    assert!(!outro.abrir_aula(i));
}

/// Mission `id` open and run with its reference decisions; the animation of the run on
/// the scene, paused at the start.
fn missao_rodada(app: &mut App, ctx: &Context, id: &str) -> usize {
    let p = app.pacote.clone().unwrap();
    let i = p.missoes.iter().position(|m| m.missao.id == id).unwrap();
    app.abrir_missao(i);
    {
        let m = app.missao.as_mut().unwrap();
        let mc = m.missao().clone();
        m.tentativa.decisoes = mc.missao.completar(&mc.missao.referencia);
        // The answers do not matter here: any answer to each prediction.
        for q in &mc.missao.previsao {
            let r = match q {
                utsim_ensino_core::missao::Previsao::Escolha { .. } => RespostaPrevisao::Escolha(0),
                _ => RespostaPrevisao::Valor(1.0),
            };
            m.tentativa.previsoes.insert(q.id().to_string(), r);
        }
        m.simular("2027001".into(), &NaHora, None);
    }
    frames(app, ctx, 3);
    let m = app.missao.as_mut().unwrap();
    assert!(m.resultado.is_some() && m.cena_viva, "{id}");
    m.animacao.as_mut().unwrap().pausado = true;
    i
}

/// Plays the animation from just before instant `t` for a few frames.
fn tocar_ate(app: &mut App, ctx: &Context, t: f64) {
    {
        let a = app.missao.as_mut().unwrap().animacao.as_mut().unwrap();
        a.ir_para((t - 0.02).max(0.0));
        a.pausado = false;
    }
    // The jump is seen in one frame; the play crosses the instant in the next ones.
    frames(app, ctx, 4);
}

#[test]
fn paradas_com_pergunta_na_cena() {
    use utsim_ensino_core::paradas::{Causa, Tipo};
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = app_em(dir.path());
    app.salvar_identidade("Ana Lima", "2027001", "");
    missao_rodada(&mut app, &ctx, "ato1/furadeira");
    frames(&mut app, &ctx, 2);
    // The stops of the replication on the scene: the queue in front of the drill.
    let lista = {
        let e = app
            .missao
            .as_ref()
            .unwrap()
            .paradas
            .as_ref()
            .expect("as paradas");
        assert!(e.atual.is_none());
        e.lista.clone()
    };
    let fila = lista
        .iter()
        .position(|p| p.tipo == Tipo::Fila)
        .expect("a fila");
    let tp = lista[fila].t;
    // A jump over the stop does not stop: it is no play.
    {
        let a = app.missao.as_mut().unwrap().animacao.as_mut().unwrap();
        a.ir_para(tp + 5.0);
    }
    frames(&mut app, &ctx, 2);
    assert!(
        app.missao
            .as_ref()
            .unwrap()
            .paradas
            .as_ref()
            .unwrap()
            .atual
            .is_none()
    );

    // Playing over it stops there, with the card and the machine lit on the scene.
    tocar_ate(&mut app, &ctx, tp);
    {
        let m = app.missao.as_ref().unwrap();
        let e = m.paradas.as_ref().unwrap();
        assert_eq!(e.atual, Some(fila));
        let a = m.animacao.as_ref().unwrap();
        assert!(a.pausado);
        assert!((a.t - tp).abs() < 1e-9);
        assert_eq!(
            m.foco.as_ref().map(|f| f.0.as_str()),
            Some(lista[fila].maquina.as_str())
        );
    }
    // A wrong answer, then on.
    let errada = (lista[fila].certa + 1) % 3;
    app.missao
        .as_mut()
        .unwrap()
        .paradas
        .as_mut()
        .unwrap()
        .responder(errada);
    frames(&mut app, &ctx, 2);
    {
        let m = app.missao.as_mut().unwrap();
        let e = m.paradas.as_mut().unwrap();
        assert_eq!(e.respostas[fila], Some(errada));
        // A second answer does not change the first.
        e.responder(lista[fila].certa);
        assert_eq!(e.respostas[fila], Some(errada));
        e.continuar(m.animacao.as_mut().unwrap());
    }
    frames(&mut app, &ctx, 2);
    assert!(
        !app.missao
            .as_ref()
            .unwrap()
            .animacao
            .as_ref()
            .unwrap()
            .pausado
    );
    // A stop seen does not stop again.
    tocar_ate(&mut app, &ctx, tp);
    assert!(
        app.missao
            .as_ref()
            .unwrap()
            .paradas
            .as_ref()
            .unwrap()
            .atual
            .is_none()
    );

    // Nothing is kept: the journal has the graded run only, with no answer of a stop.
    let gravado: String = std::fs::read_dir(dir.path().join("diario"))
        .unwrap()
        .map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap())
        .collect();
    assert!(!gravado.contains("paradas") && !gravado.contains("NaoDaConta"));

    // Mission 3.2: the lathe blocked by the full buffer, answered right.
    missao_rodada(&mut app, &ctx, "ato3/pulmao");
    frames(&mut app, &ctx, 2);
    let lista = app
        .missao
        .as_ref()
        .unwrap()
        .paradas
        .as_ref()
        .unwrap()
        .lista
        .clone();
    let b = lista
        .iter()
        .position(|p| p.tipo == Tipo::Bloqueio)
        .expect("o bloqueio");
    // The run plays from the start of the work, and the lathe blocks early: the animation
    // may have stopped there by itself already.
    if app.missao.as_ref().unwrap().paradas.as_ref().unwrap().atual != Some(b) {
        tocar_ate(&mut app, &ctx, lista[b].t);
    }
    {
        let m = app.missao.as_mut().unwrap();
        let e = m.paradas.as_mut().unwrap();
        assert_eq!(e.atual, Some(b));
        assert!((m.animacao.as_ref().unwrap().t - lista[b].t).abs() < 1e-9);
        assert!(matches!(
            lista[b].opcoes[lista[b].certa],
            Causa::Bloqueada { .. }
        ));
        e.responder(lista[b].certa);
    }
    frames(&mut app, &ctx, 2);
    // "No more stops": the rest of the replication plays through.
    {
        let m = app.missao.as_mut().unwrap();
        let e = m.paradas.as_mut().unwrap();
        e.desligadas = true;
        e.continuar(m.animacao.as_mut().unwrap());
    }
    if let Some(depois) = lista.get(b + 1) {
        tocar_ate(&mut app, &ctx, depois.t);
        assert!(
            app.missao
                .as_ref()
                .unwrap()
                .paradas
                .as_ref()
                .unwrap()
                .atual
                .is_none()
        );
    }

    // Playing on without an answer closes the card, and the stop counts as seen.
    missao_rodada(&mut app, &ctx, "ato1/furadeira");
    frames(&mut app, &ctx, 2);
    tocar_ate(&mut app, &ctx, tp);
    assert!(
        app.missao
            .as_ref()
            .unwrap()
            .paradas
            .as_ref()
            .unwrap()
            .atual
            .is_some()
    );
    app.missao
        .as_mut()
        .unwrap()
        .animacao
        .as_mut()
        .unwrap()
        .pausado = false;
    frames(&mut app, &ctx, 2);
    {
        let e = app.missao.as_ref().unwrap().paradas.as_ref().unwrap();
        assert!(e.atual.is_none() && e.vistas[fila] && e.respostas[fila].is_none());
    }

    // Not in class mode, and the package turns them off.
    app.config.professor = true;
    assert!(app.abrir_aula(0));
    frames(&mut app, &ctx, 2);
    assert!(!utsim_ensino_ui::paradas::ativas(
        app.missao.as_ref().unwrap()
    ));
    app.sair_da_aula();
    let mut p = (*app.pacote.clone().unwrap()).clone();
    p.pacote.interacao.paradas = false;
    let m = utsim_ensino_ui::missao::EstadoMissao::new(Arc::new(p), 0, 0);
    assert!(!utsim_ensino_ui::paradas::ativas(&m));
}

#[test]
fn professor_cria_turma_e_corrige() {
    let dir = tempfile::tempdir().unwrap();
    let turma_dir = dir.path().join("turma");
    let ctx = Context::default();

    // A student plays and saves to the class folder.
    let mut aluno = app_em(&dir.path().join("aluno"));
    let prof_perfil = Perfil::em(&dir.path().join("prof"));
    let alunos =
        utsim_ensino_core::turma::importar_alunos("nome;registro\nAna;2027001\nBeto;2027002")
            .unwrap();
    criar_turma(
        &turma_dir,
        "Simulação",
        "2027-1",
        "notas da disciplina",
        &prof_perfil.chave_professor().unwrap().publica(),
        &alunos,
    )
    .unwrap();
    assert!(turma_dir.join("convite.utsc").exists());
    assert!(turma_dir.join("pacotes").join("campanha.utse").exists());
    aluno.salvar_identidade("Ana", "2027001", "ana");
    aluno.turma.convite = turma_dir.join("convite.utsc").display().to_string();
    aluno.turma.pasta = turma_dir.display().to_string();
    aluno.tela = Tela::Turma;
    frames(&mut aluno, &ctx, 1);
    // Join through the same path the button uses.
    let c = utsim_ensino_store::arquivos::Convite::ler(&turma_dir.join("convite.utsc")).unwrap();
    aluno.config.turma = Some(utsim_ensino_store::perfil::Vinculo {
        convite: c,
        pasta: Some(turma_dir.clone()),
    });
    aluno.salvar_config();
    aluno.abrir_missao(0);
    {
        let m = aluno.missao.as_mut().unwrap();
        m.tentativa
            .previsoes
            .insert("gargalo".into(), RespostaPrevisao::Escolha(0));
        m.tentativa.decisoes.insert("corte".into(), 2.0);
        m.simular("2027001".into(), &NaHora, None);
    }
    frames(&mut aluno, &ctx, 2);
    assert!(
        turma_dir
            .join("entregas")
            .join("2027001")
            .join("aluno.json")
            .exists()
    );

    // The teacher grades.
    let mut prof = App::com(prof_perfil, Arc::new(NaHora), || 0);
    prof.salvar_identidade("Professor", "prof", "");
    prof.config.professor = true;
    prof.tela = Tela::Professor;
    prof.professor.abrir(&turma_dir).unwrap();
    let pacote = prof.pacote.clone().unwrap();
    prof.professor.corrigir(pacote, &NaHora, None);
    frames(&mut prof, &ctx, 3);
    let c = prof.professor.correcao.as_ref().expect("correção");
    assert_eq!(c.matriz.linhas.len(), 2);
    let ana = c
        .matriz
        .linhas
        .iter()
        .find(|l| l.aluno.registro == "2027001")
        .unwrap();
    let cel = ana.celulas[0].as_ref().unwrap();
    assert!(!cel.resolvida);
    assert_eq!(cel.tentativas, 1);
    let beto = c
        .matriz
        .linhas
        .iter()
        .find(|l| l.aluno.registro == "2027002")
        .unwrap();
    assert!(beto.celulas.iter().all(Option::is_none));
}

#[test]
fn construtor_de_casos_na_tela_do_professor() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut prof = App::com(Perfil::em(&dir.path().join("prof")), Arc::new(NaHora), || 0);
    prof.salvar_identidade("Professor", "prof", "");
    prof.config.professor = true;
    prof.tela = Tela::Professor;
    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    prof.professor.caso_modelo = raiz.join("examples/mm1.ron").display().to_string();
    prof.professor.caso_titulo = "Fila clássica".into();
    let pasta = dir.path().join("caso");
    prof.professor.caso_pasta = pasta.display().to_string();
    prof.professor.criar_caso(&NaHora, None);
    frames(&mut prof, &ctx, 2);
    let r = prof.professor.caso_relatorio.clone().expect("relatório");
    assert!(r.contains("conferidor"), "{r}");
    assert!(pasta.join("pacote.ron").exists());
    prof.professor.conferir_caso(&NaHora, None);
    frames(&mut prof, &ctx, 2);
    assert!(
        prof.professor
            .caso_relatorio
            .as_ref()
            .unwrap()
            .contains("Fila clássica")
    );
}

/// A copy of the campaign under another id, as a teacher's package.
fn pacote_do_professor() -> utsim_ensino_core::pacote::Arquivos {
    let mut a = utsim_ensino_core::campanha::arquivos();
    let p = String::from_utf8(a["pacote.ron"].clone()).unwrap();
    let p = p.replacen(r#"id: "campanha""#, r#"id: "pacote_teste""#, 1);
    a.insert("pacote.ron".into(), p.into_bytes());
    a
}

#[test]
fn abre_outro_pacote_e_volta_a_campanha() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = app_em(dir.path());
    assert!(app.salvar_identidade("Ana Lima", "2027001", ""));
    assert!(!app.pacote_externo());

    // A .utse that does not exist: the campaign stays.
    let falta = dir.path().join("falta.utse");
    assert!(app.abrir_pacote(&falta).is_err());
    assert_eq!(app.pacote.as_ref().unwrap().pacote.id, "campanha");

    // A folder.
    let pasta = dir.path().join("pacote");
    for (k, v) in pacote_do_professor() {
        let f = pasta.join(&k);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, v).unwrap();
    }
    app.abrir_missao(0);
    app.abrir_pacote(&pasta).unwrap();
    assert!(app.pacote_externo());
    assert_eq!(app.pacote.as_ref().unwrap().pacote.id, "pacote_teste");
    assert_eq!(app.tela, Tela::Mapa);
    assert!(app.missao.is_none());
    frames(&mut app, &ctx, 2);

    // The package comes back when the app opens again.
    let mut de_novo = app_em(dir.path());
    assert!(de_novo.pacote_externo());
    assert_eq!(de_novo.pacote.as_ref().unwrap().pacote.id, "pacote_teste");
    de_novo.voltar_campanha();
    assert_eq!(de_novo.pacote.as_ref().unwrap().pacote.id, "campanha");
    let campanha = app_em(dir.path());
    assert!(!campanha.pacote_externo());

    // A .utse.
    let utse = dir.path().join("pacote.utse");
    utsim_ensino_store::arquivos::gravar_utse(&pacote_do_professor(), &utse).unwrap();
    let mut app = app_em(dir.path());
    app.abrir_pacote(&utse).unwrap();
    assert_eq!(app.pacote.as_ref().unwrap().pacote.id, "pacote_teste");

    // A package that is gone: back to the campaign with a message.
    std::fs::remove_file(&utse).unwrap();
    let app = app_em(dir.path());
    assert!(!app.pacote_externo());
    assert_eq!(app.pacote.as_ref().unwrap().pacote.id, "campanha");
    assert!(app.mensagem.as_deref().unwrap().contains("não abriu"));
}

#[test]
fn lista_os_pacotes_instalados() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = app_em(dir.path());
    assert!(app.salvar_identidade("Ana Lima", "2027001", ""));
    // As the launcher installs it: bin/utsim-ensino and pacotes/ side by side.
    let pacotes = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ensino/pacotes");
    app.procurar_pacotes(&pacotes);
    let qs = app
        .pacotes_instalados
        .iter()
        .find(|p| p.id == "qualidade_seguranca")
        .expect("pacote de qualidade e segurança")
        .clone();
    frames(&mut app, &ctx, 2);
    app.abrir_pacote(&qs.caminho).unwrap();
    assert_eq!(
        app.pacote.as_ref().unwrap().pacote.id,
        "qualidade_seguranca"
    );
    frames(&mut app, &ctx, 2);
    // A folder with nothing readable lists nothing.
    app.procurar_pacotes(dir.path());
    assert!(app.pacotes_instalados.is_empty());
}

#[test]
fn prova_de_ponta_a_ponta() {
    use utsim_ensino_core::missao::Previsao;
    use utsim_ensino_core::prova::data_hora;
    let dir = tempfile::tempdir().unwrap();
    let turma_dir = dir.path().join("turma");
    let ctx = Context::default();
    let agora = 1_800_000_000_000;
    let prof_perfil = Perfil::em(&dir.path().join("prof"));
    let alunos =
        utsim_ensino_core::turma::importar_alunos("nome;registro\nAna;2027001\nBeto;2027002")
            .unwrap();
    criar_turma(
        &turma_dir,
        "Simulação",
        "2027-1",
        "notas",
        &prof_perfil.chave_professor().unwrap().publica(),
        &alunos,
    )
    .unwrap();

    // The teacher draws two missions of act 1, two runs each, and publishes.
    let mut prof = App::com(prof_perfil, Arc::new(NaHora), || 1_800_000_000_000);
    prof.salvar_identidade("Professor", "prof", "");
    prof.config.professor = true;
    prof.tela = Tela::Professor;
    prof.professor.abrir(&turma_dir).unwrap();
    {
        let p = &mut prof.professor.prova;
        p.id = "p1".into();
        p.inicio = data_hora(agora - 3_600_000, -180);
        p.fim = data_hora(agora + 3_600_000, -180);
        p.duracao_min = 60;
        p.tentativas = 2;
        p.semente = "5".into();
        p.por_ato.insert(1, 2);
    }
    let base = prof.pacote.clone().unwrap();
    let m = prof.professor.prova.montagem(&base, agora).unwrap();
    utsim_ensino_store::prova::publicar_prova(
        &utsim_ensino_store::pasta::PastaTurma {
            dir: turma_dir.clone(),
        },
        &prof.perfil,
        &prof.arquivos_do_pacote().unwrap(),
        &base,
        &m,
    )
    .unwrap();
    frames(&mut prof, &ctx, 2);

    // The student sees the exam in the class folder and opens it.
    let mut aluno = app_em(&dir.path().join("aluno"));
    aluno.salvar_identidade("Ana", "2027001", "ana");
    let c = utsim_ensino_store::arquivos::Convite::ler(&turma_dir.join("convite.utsc")).unwrap();
    aluno.config.turma = Some(utsim_ensino_store::perfil::Vinculo {
        convite: c,
        pasta: Some(turma_dir.clone()),
    });
    aluno.salvar_config();
    aluno.atualizar_pacotes();
    let p1 = aluno
        .pacotes_instalados
        .iter()
        .find(|p| p.id == "p1")
        .expect("prova na pasta da turma")
        .clone();
    aluno.abrir_pacote(&p1.caminho).unwrap();
    let pk = aluno.pacote.clone().unwrap();
    assert_eq!(pk.missoes.len(), 2);
    assert!(pk.missoes.iter().all(|m| m.missao.referencia.is_empty()));
    frames(&mut aluno, &ctx, 2);
    // Every mission of the exam is open, and the time counts from the first one opened.
    aluno.abrir_missao(1);
    assert_eq!(aluno.config.provas_abertas.get("p1"), Some(&agora));
    for _ in 0..2 {
        let m = aluno.missao.as_mut().unwrap();
        for pv in &m.missao().missao.previsao.clone() {
            let r = match pv {
                Previsao::Escolha { .. } => RespostaPrevisao::Escolha(0),
                _ => RespostaPrevisao::Valor(1.0),
            };
            m.tentativa.previsoes.insert(pv.id().to_string(), r);
        }
        m.simular("2027001".into(), &NaHora, None);
        frames(&mut aluno, &ctx, 2);
    }
    assert_eq!(aluno.missao.as_ref().unwrap().rodadas, 2);
    // A third run (a forged button) is ignored by the teacher.
    aluno
        .missao
        .as_mut()
        .unwrap()
        .simular("2027001".into(), &NaHora, None);
    frames(&mut aluno, &ctx, 2);
    let (pr, aberta) = aluno.prova().unwrap();
    assert!(pr.pode_rodar(agora, aberta).is_ok());
    assert!(pr.pode_rodar(agora + 61 * 60_000, aberta).is_err());

    // The teacher grades with the exam rebuilt from the seed.
    let pp = utsim_ensino_store::prova::pacote_da_prova(
        &prof.arquivos_do_pacote().unwrap(),
        &base,
        &utsim_ensino_store::prova::provas_salvas(&prof.perfil)[0],
    )
    .unwrap();
    assert_eq!(pp.hash, pk.hash, "o professor reconstrói o mesmo pacote");
    prof.professor.corrigir(Arc::new(pp), &NaHora, None);
    frames(&mut prof, &ctx, 3);
    let c = prof.professor.correcao.as_ref().expect("correção");
    assert_eq!(
        c.matriz.missoes,
        pk.missoes
            .iter()
            .map(|m| m.missao.id.clone())
            .collect::<Vec<_>>()
    );
    let ana = c
        .matriz
        .linhas
        .iter()
        .find(|l| l.aluno.registro == "2027001")
        .unwrap();
    assert!(
        ana.avisos.iter().any(|a| a.contains("além das 2")),
        "{:?}",
        ana.avisos
    );
    assert_eq!(ana.celulas[1].as_ref().unwrap().tentativas, 2);
    assert!(ana.celulas[0].is_none());
}

#[test]
fn desafio_e_equipes() {
    use utsim_ensino_core::desafio::{Desafio, comparar_equipes, ler_equipes};
    let dir = tempfile::tempdir().unwrap();
    let turma_dir = dir.path().join("turma");
    let ctx = Context::default();
    let prof_perfil = Perfil::em(&dir.path().join("prof"));
    let alunos = utsim_ensino_core::turma::importar_alunos(
        "nome;registro;apelido\nAna;2027001;raposa\nBeto;2027002;coruja\nCaio;2027003;lontra",
    )
    .unwrap();
    criar_turma(
        &turma_dir,
        "Simulação",
        "2027-1",
        "notas",
        &prof_perfil.chave_professor().unwrap().publica(),
        &alunos,
    )
    .unwrap();
    let c = utsim_ensino_store::arquivos::Convite::ler(&turma_dir.join("convite.utsc")).unwrap();
    // Ana and Beto find the reference of 1.1, Caio keeps the start.
    let mut caio_app = None;
    for (reg, nome, boa) in [
        ("2027001", "Ana", true),
        ("2027002", "Beto", true),
        ("2027003", "Caio", false),
    ] {
        let mut a = app_em(&dir.path().join(reg));
        a.salvar_identidade(nome, reg, "");
        a.config.turma = Some(utsim_ensino_store::perfil::Vinculo {
            convite: c.clone(),
            pasta: Some(turma_dir.clone()),
        });
        a.salvar_config();
        a.abrir_missao(0);
        let m = a.missao.as_mut().unwrap();
        let mc = m.missao().missao.clone();
        if boa {
            m.tentativa.decisoes = mc.completar(&mc.referencia);
        }
        m.tentativa
            .previsoes
            .insert("gargalo".into(), RespostaPrevisao::Escolha(1));
        m.simular(reg.into(), &NaHora, None);
        frames(&mut a, &ctx, 1);
        if reg == "2027003" {
            caio_app = Some(a);
        }
    }

    let mut prof = App::com(prof_perfil, Arc::new(NaHora), || 0);
    prof.salvar_identidade("Professor", "prof", "");
    prof.config.professor = true;
    prof.tela = Tela::Professor;
    prof.professor.abrir(&turma_dir).unwrap();
    let pacote = prof.pacote.clone().unwrap();
    prof.professor.corrigir(pacote.clone(), &NaHora, None);
    frames(&mut prof, &ctx, 3);
    let c = prof.professor.correcao.clone().unwrap();
    let missao = pacote.missoes[0].missao.id.clone();
    let linhas = utsim_ensino_store::desafio::placar_do_desafio(
        &c,
        &alunos,
        &Desafio {
            missao: missao.clone(),
            fim: None,
        },
        utsim_ensino_core::pacote::Registro::Melhor,
    );
    let v: Vec<(usize, bool, &str)> = linhas
        .iter()
        .map(|l| (l.posicao, l.empate, l.apelido.as_str()))
        .collect();
    assert_eq!(v[2], (3, false, "lontra"), "{linhas:#?}");
    assert_eq!(
        (v[0].0, v[0].1, v[1].0, v[1].1),
        (1, true, 1, true),
        "{linhas:#?}"
    );
    // A deadline before every attempt leaves the scoreboard empty.
    let antes = utsim_ensino_store::desafio::placar_do_desafio(
        &c,
        &alunos,
        &Desafio {
            missao: missao.clone(),
            fim: Some(0),
        },
        utsim_ensino_core::pacote::Registro::Melhor,
    );
    assert!(antes.is_empty());
    utsim_ensino_store::desafio::gravar_placar(
        &utsim_ensino_store::pasta::PastaTurma {
            dir: turma_dir.clone(),
        },
        &missao,
        &linhas,
    )
    .unwrap();
    let csv = &utsim_ensino_store::desafio::placares(&turma_dir)[0].1;
    assert!(csv.contains("raposa") && !csv.contains("Ana") && !csv.contains("2027001"));

    // Teams: Ana's solution against Caio's.
    let eqs = ler_equipes("Azul: 2027001\nVerde: 2027003").unwrap();
    let (sol, sem) = utsim_ensino_store::desafio::solucoes_das_equipes(
        &c,
        &eqs,
        &missao,
        utsim_ensino_core::pacote::Registro::Melhor,
    );
    assert!(sem.is_empty());
    let k = comparar_equipes(&pacote.missoes[0], &sol, &|_| true).unwrap();
    assert_eq!(k.posicoes, [1, 2], "{k:#?}");
    prof.professor.desafio.placar = Some(linhas);
    prof.professor.desafio.comparacao = Some(k);
    frames(&mut prof, &ctx, 2);

    // The student sees the scoreboard in the class tab.
    let mut caio = caio_app.unwrap();
    caio.tela = Tela::Turma;
    frames(&mut caio, &ctx, 2);

    // Pictures for review with `UTSIM_CAPTURAS=<pasta>`.
    if let Some(d) = std::env::var_os("UTSIM_CAPTURAS") {
        let d = std::path::PathBuf::from(d);
        std::fs::create_dir_all(&d).unwrap();
        let mut cap =
            utsim_ui_tema::captura::Captura::new(Context::default(), egui::vec2(1180.0, 2400.0));
        let img = cap.imagem(4, |ui| prof.draw(ui));
        img.salvar_png(&d.join("c0_desafio_professor.png")).unwrap();
        cap.size = egui::vec2(1180.0, 900.0);
        let img = cap.imagem(4, |ui| caio.draw(ui));
        img.salvar_png(&d.join("c1_placar_aluno.png")).unwrap();
    }
}

/// EN11: the 3D client hosts the same `App` with the thread executor (`App::new`, as the
/// bridge's `UtsimEnsino` does); a mission run there gets the same grade as in the window
/// tests, run inline.
#[test]
fn mesma_nota_nos_dois_hospedeiros() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let jogar = |app: &mut App| {
        app.salvar_identidade("Ana Lima", "2027001", "");
        app.abrir_missao(0);
        let m = app.missao.as_mut().unwrap();
        let mc = m.missao().missao.clone();
        m.tentativa.decisoes = mc.completar(&mc.referencia);
        m.tentativa
            .previsoes
            .insert("gargalo".into(), RespostaPrevisao::Escolha(1));
        m.tentativa.justificativas = vec![Some(0)];
    };
    let mut janela = app_em(&dir.path().join("janela"));
    jogar(&mut janela);
    janela
        .missao
        .as_mut()
        .unwrap()
        .simular("2027001".into(), &NaHora, None);
    frames(&mut janela, &ctx, 2);
    let nota_janela = janela
        .missao
        .as_ref()
        .unwrap()
        .resultado
        .as_ref()
        .unwrap()
        .nota;

    let mut ponte = App::new(Perfil::em(&dir.path().join("ponte")));
    jogar(&mut ponte);
    let ex = ponte.executor.clone();
    ponte
        .missao
        .as_mut()
        .unwrap()
        .simular("2027001".into(), ex.as_ref(), None);
    let inicio = std::time::Instant::now();
    while ponte.missao.as_ref().unwrap().resultado.is_none() {
        assert!(inicio.elapsed().as_secs() < 120, "a rodada não terminou");
        std::thread::sleep(std::time::Duration::from_millis(50));
        frames(&mut ponte, &ctx, 1);
    }
    let nota_ponte = ponte
        .missao
        .as_ref()
        .unwrap()
        .resultado
        .as_ref()
        .unwrap()
        .nota;
    assert_eq!(nota_janela, nota_ponte);
}

#[test]
fn pacote_com_requisito_ausente_abre_com_aviso() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = app_em(dir.path());
    assert!(app.salvar_identidade("Ana Lima", "2027001", ""));
    let mut a = pacote_do_professor();
    let p = String::from_utf8(a["pacote.ron"].clone()).unwrap();
    let p = p.replacen(
        r#"requer: ["nucleo >= 0.1"]"#,
        r#"requer: ["nucleo >= 0.1", "linha:mineracao"]"#,
        1,
    );
    a.insert("pacote.ron".into(), p.into_bytes());
    let raiz = dir.path().join("pacotes");
    let pasta = raiz.join("novo");
    for (k, v) in a {
        let f = pasta.join(&k);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, v).unwrap();
    }
    // The list shows the warning before it opens, and it opens all the same.
    app.procurar_pacotes(&raiz);
    let achado = app.pacotes_instalados[0].clone();
    assert_eq!(achado.faltando.len(), 1);
    assert_eq!(achado.faltando[0].requisito, "linha:mineracao");
    frames(&mut app, &ctx, 2);
    app.abrir_pacote(&pasta).unwrap();
    assert_eq!(app.pacote.as_ref().unwrap().faltando.len(), 1);
    frames(&mut app, &ctx, 2);
    app.abrir_missao(0);
    frames(&mut app, &ctx, 2);
}

#[test]
fn pacote_de_estatistica_e_qualidade_com_o_botao_de_analise() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = app_em(dir.path());
    assert!(app.salvar_identidade("Ana Lima", "2027001", ""));
    let pacotes = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ensino/pacotes");
    app.procurar_pacotes(&pacotes);
    let eq = app
        .pacotes_instalados
        .iter()
        .find(|p| p.id == "estatistica_qualidade")
        .expect("pacote de estatística e qualidade")
        .clone();
    assert!(eq.faltando.is_empty());
    app.abrir_pacote(&eq.caminho).unwrap();
    // The apps as if the launcher had installed them: the buttons are drawn.
    app.apps_analise = vec!["estatistica".into(), "qualidade".into()];
    for i in 0..6 {
        app.abrir_missao(i);
        frames(&mut app, &ctx, 2);
    }
}

#[test]
fn editor_de_missoes_do_professor() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut prof = App::com(Perfil::em(&dir.path().join("prof")), Arc::new(NaHora), || 0);
    prof.salvar_identidade("Professor", "prof", "");
    prof.config.professor = true;
    prof.tela = Tela::Editor;
    frames(&mut prof, &ctx, 1);
    let pasta = dir.path().join("Meu pacote");
    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let e = &mut prof.editor;
    e.pasta = pasta.display().to_string();
    e.abrir_pasta();
    assert!(e.erros.is_empty(), "{:?}", e.erros);
    e.modelo = raiz
        .join("examples/tutorial_02_linha.ron")
        .display()
        .to_string();
    e.titulo_novo = "Linha do tutorial".into();
    e.nova_missao();
    let ed = e.edicao.as_mut().expect("rascunho");
    assert_eq!(ed.base.id, "prof/linha_do_tutorial");
    for a in ed.alavancas.iter_mut() {
        a.usar = a.alavanca.id() != "corte_capacidade";
        if let utsim_ensino_core::missao::Alavanca::Quantidade { ate, .. } = &mut a.alavanca {
            *ate -= 1;
        }
    }
    ed.base.orcamento = Some(10000.0);
    frames(&mut prof, &ctx, 2);
    // Stage B: measurements, one prediction of each editable kind, a justification, a
    // hint and a concept are drawn (and taken out again before the calibration).
    {
        use utsim_ensino_core::missao::{
            Calculo, Medicao, OpcaoPrevisao, Pergunta, Previsao, Resposta, Termo, Tolerancia,
        };
        let termo = |c: &str| Termo {
            chave: c.into(),
            fator: 1.0,
        };
        let ed = prof.editor.edicao.as_mut().unwrap();
        ed.base.medicoes.push(Medicao {
            rotulo: "Custo".into(),
            valor: vec![termo("custo")],
            unidade: "R$".into(),
            casas: 0,
        });
        ed.base.previsao = vec![
            Previsao::Escolha {
                id: "p1".into(),
                pergunta: "Qual?".into(),
                opcoes: vec![
                    OpcaoPrevisao {
                        rotulo: "A".into(),
                        valor: vec![termo("custo")],
                    },
                    OpcaoPrevisao {
                        rotulo: "B".into(),
                        valor: vec![termo("custo"), termo("custo")],
                    },
                ],
                resposta: Resposta::Maior,
            },
            Previsao::Valor {
                id: "p2".into(),
                pergunta: "Quanto?".into(),
                valor: vec![termo("custo")],
                unidade: "R$".into(),
                tolerancia: Tolerancia::Relativa(0.05),
            },
            Previsao::Calculo {
                id: "p3".into(),
                pergunta: "Quantas?".into(),
                calculo: Calculo::TempoNormal {
                    tempos: vec![1.0, 1.2],
                    ritmo: 1.1,
                },
                unidade: "min".into(),
                tolerancia: Tolerancia::Absoluta(0.1),
            },
        ];
        ed.base.justificativa = vec![Pergunta {
            pergunta: "Por quê?".into(),
            opcoes: vec!["Porque sim".into(), "Porque não".into()],
            certa: 1,
        }];
        ed.base.dicas = vec!["Pense no gargalo".into()];
        ed.base.conceitos = vec!["gargalo".into(), "conceito_fora_do_glossario".into()];
        prof.editor.previa = true;
        frames(&mut prof, &ctx, 3);
        assert!(prof.editor.glossario.is_some());
        assert!(!prof.editor.chaves.is_empty());
        let ed = prof.editor.edicao.as_mut().unwrap();
        ed.base.medicoes.clear();
        ed.base.previsao.clear();
        ed.base.justificativa.clear();
        ed.base.dicas.clear();
        ed.base.conceitos.clear();
        prof.editor.previa = false;
        frames(&mut prof, &ctx, 2);
    }
    // Stage C: one data set of each kind with a question about it, the samples open, a
    // check of a question and of the data, then everything taken out again.
    {
        use utsim_ensino_core::editor_dados::TipoGerador;
        use utsim_ensino_core::missao::Previsao;
        use utsim_ensino_core::questoes::QuestaoDados;
        let ed = prof.editor.edicao.as_mut().unwrap();
        for t in TipoGerador::TODOS {
            let id = ed.novo_conjunto(t);
            ed.nova_pergunta_de_dados(&id);
        }
        // A capability question with limits, and a factor effect.
        let id = ed.base.dados[0].id.clone();
        ed.nova_pergunta_de_dados(&id);
        if let Some(Previsao::Dados { questao, .. }) = ed.base.previsao.last_mut() {
            *questao = QuestaoDados::Ppk {
                lie: Some(40.0),
                lse: Some(80.0),
            };
        }
        // The subgroups need a pattern for the first question to have an answer.
        for d in &mut ed.base.dados {
            if let utsim_ensino_core::dados::Gerador::Subgrupos { padrao, .. } = &mut d.gerador {
                *padrao = Some(utsim_ensino_core::dados::Padrao::Deslocamento {
                    inicio: 22,
                    tamanho: 3.0,
                });
            }
        }
        ed.base.analisar_em = vec!["estatistica".into(), "qualidade".into()];
        assert!(
            ed.erros_dos_dados().is_empty(),
            "{:?}",
            ed.erros_dos_dados()
        );
        let n = TipoGerador::TODOS.len();
        prof.editor.caches.abrir_amostras = true;
        frames(&mut prof, &ctx, 3);
        assert_eq!(prof.editor.caches.amostras.len(), n);
        assert!(prof.editor.caches.amostras.values().all(|a| a.1.is_some()));
        let ed = prof.editor.edicao.as_ref().unwrap();
        let chave = format!("{}{:?}", ed.base.id, ed.base.dados[0]);
        assert_eq!(prof.editor.caches.amostras[&0].0, chave);
        let conferida = ed.amostra_da_pergunta(0);
        assert!(conferida.is_some());
        prof.editor
            .caches
            .conferencias
            .insert(0, ("x".into(), conferida));
        prof.editor.caches.avisos = Some(("x".into(), vec!["aviso".into()]));
        frames(&mut prof, &ctx, 2);
        let ed = prof.editor.edicao.as_mut().unwrap();
        ed.base.dados.clear();
        ed.base.previsao.clear();
        ed.base.analisar_em.clear();
        prof.editor.caches = Default::default();
        frames(&mut prof, &ctx, 2);
    }
    // Stage E: the balancing and the layout drawn with a new task, a new flow and the
    // warnings of the pieces, then back to the levers as they were.
    {
        use utsim_ensino_core::editor_pecas::TipoDecisao;
        let antes = prof.editor.edicao.clone().unwrap();
        for t in [TipoDecisao::Balanceamento, TipoDecisao::Arranjo] {
            let ed = prof.editor.edicao.as_mut().unwrap();
            ed.trocar_tipo_decisao(t);
            assert_eq!(ed.tipo_decisao(), t);
            ed.nova_tarefa();
            ed.novo_fluxo();
            prof.editor.pecas = Some(("x".into(), vec!["aviso".into()]));
            frames(&mut prof, &ctx, 2);
        }
        prof.editor.edicao = Some(antes);
        prof.editor.pecas = None;
        frames(&mut prof, &ctx, 1);
    }
    prof.editor.calibrar(&NaHora, None);
    frames(&mut prof, &ctx, 2);
    let c = prof.editor.calibragem.clone().expect("calibragem");
    assert_eq!(c.conferencia.melhor.get("furacao_capacidade"), Some(&2.0));
    prof.editor.aplicar();
    prof.editor.gravar_missao();
    assert!(prof.editor.erros.is_empty(), "{:?}", prof.editor.erros);
    frames(&mut prof, &ctx, 2);
    // On disk, a package the student's app opens.
    assert!(pasta.join("pacote.ron").is_file());
    let a = utsim_ensino_store::arquivos::ler_pacote(&pasta).unwrap();
    let p = utsim_ensino_core::pacote::carregar(&a).unwrap();
    assert_eq!(p.missoes.len(), 1);
    assert_eq!(
        p.missoes[0].missao.referencia.get("furacao_capacidade"),
        Some(&2.0)
    );
    // Opened again from the folder, the mission is listed and opens.
    let mut outro = App::com(
        Perfil::em(&dir.path().join("prof2")),
        Arc::new(NaHora),
        || 0,
    );
    outro.config.professor = true;
    outro.tela = Tela::Editor;
    outro.editor.pasta = pasta.display().to_string();
    outro.editor.abrir_pasta();
    let (_, pp, _) = outro.editor.pacote.as_ref().unwrap();
    let lista = pp.missoes();
    assert_eq!(lista.len(), 1);
    assert!(pp.abrir(&lista[0].caminho).is_ok());
    frames(&mut outro, &ctx, 2);
}

#[test]
fn editor_comeca_sem_pasta_e_salva_depois() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut prof = App::com(Perfil::em(&dir.path().join("prof")), Arc::new(NaHora), || 0);
    prof.salvar_identidade("Professor", "prof", "");
    prof.config.professor = true;
    prof.tela = Tela::Editor;
    frames(&mut prof, &ctx, 1);
    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let e = &mut prof.editor;
    // A blank package in memory: nothing to save yet.
    assert!(e.pacote.is_some() && !e.tem_pasta());
    assert!(!e.nao_salvo());
    e.modelo = raiz
        .join("examples/tutorial_02_linha.ron")
        .display()
        .to_string();
    e.titulo_novo = "Linha".into();
    e.nova_missao();
    e.gravar_missao();
    assert!(e.erros.is_empty(), "{:?}", e.erros);
    assert!(e.nao_salvo());
    // Opening another folder asks first.
    e.pasta = dir.path().join("outra").display().to_string();
    e.pedir_abrir();
    assert!(e.guarda.perguntando());
    e.guarda.cancelar();
    // Save: no folder yet, so "Save as" opens; an occupied folder is refused.
    e.salvar();
    assert!(e.salvar_como.is_some());
    std::fs::create_dir_all(dir.path().join("ocupada")).unwrap();
    std::fs::write(dir.path().join("ocupada/x.txt"), "x").unwrap();
    assert!(!e.salvar_em(&dir.path().join("ocupada")));
    let pasta = dir.path().join("Meu pacote");
    assert!(e.salvar_em(&pasta));
    assert!(pasta.join("pacote.ron").is_file());
    assert!(e.tem_pasta() && !e.nao_salvo());
    // Automatic saving off: a change waits for Save.
    e.definir_automatico(false);
    e.marcar_mudanca();
    assert!(e.nao_salvo());
    e.salvar();
    assert!(!e.nao_salvo());
    // The choice is kept for this folder: another package, then this one again.
    e.pasta = dir.path().join("Outro").display().to_string();
    e.abrir_pasta();
    assert!(!e.sem_automatico);
    e.pasta = pasta.display().to_string();
    e.abrir_pasta();
    assert!(e.sem_automatico);
    frames(&mut prof, &ctx, 2);
}
