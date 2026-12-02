//! Pictures of the main screens drawn without a window (the campaign map, mission 1.1
//! before and after a run, with the 2D view, and the teacher's matrix). Each screen must
//! paint something; with `UTSIM_CAPTURAS=<pasta>` the PNGs are saved there for review.

use std::sync::Arc;

use egui::{Context, vec2};
use utsim_ensino_core::nota::RespostaPrevisao;
use utsim_ensino_store::perfil::Perfil;
use utsim_ensino_ui::turma::criar_turma;
use utsim_ensino_ui::{App, NaHora, Tela};
use utsim_ui_tema::captura::{Captura, Imagem};

fn salvar(img: &Imagem, nome: &str) {
    if let Some(d) = std::env::var_os("UTSIM_CAPTURAS") {
        let d = std::path::PathBuf::from(d);
        std::fs::create_dir_all(&d).unwrap();
        img.salvar_png(&d.join(format!("{nome}.png"))).unwrap();
    }
}

fn distintas(img: &Imagem) -> usize {
    let mut cores = std::collections::BTreeSet::new();
    for y in (0..img.height).step_by(7) {
        for x in (0..img.width).step_by(7) {
            cores.insert(img.pixel(x, y));
        }
    }
    cores.len()
}

#[test]
fn telas_principais() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::com(
        Perfil::em(&dir.path().join("aluno")),
        Arc::new(NaHora),
        || 0,
    );
    let mut cap = Captura::new(Context::default(), vec2(1180.0, 800.0));

    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "0_identidade");
    assert!(distintas(&img) > 3);

    app.salvar_identidade("Ana Lima", "2027001", "ana");
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "1_campanha");
    assert!(distintas(&img) > 3);

    app.abrir_missao(0);
    cap.size = vec2(1180.0, 1500.0);
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "2_missao_antes");
    {
        let m = app.missao.as_mut().unwrap();
        m.tentativa
            .previsoes
            .insert("gargalo".into(), RespostaPrevisao::Escolha(1));
        m.tentativa.decisoes.insert("furacao".into(), 2.0);
        m.tentativa.justificativas = vec![Some(0)];
        m.simular("2027001".into(), &NaHora, None);
    }
    cap.size = vec2(1180.0, 2300.0);
    let img = cap.imagem(3, |ui| app.draw(ui));
    // Move the animation forward so the 2D view has queues and moving items.
    if let Some(a) = app.missao.as_mut().and_then(|m| m.animacao.as_mut()) {
        a.ir_para(120.0);
        a.pausado = true;
    }
    let img2 = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "3_missao_resultado");
    salvar(&img2, "4_missao_vista2d");
    assert!(distintas(&img2) > 10);
    // The chart alone under the stage: the window as tall as the stage and the chart.
    salvar(&img2, "4_missao_grafico");
    // A lab monitor: the stage pinned with the replay on it, the rest scrolling under it.
    cap.size = vec2(1366.0, 768.0);
    let img3 = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img3, "4_missao_cena_viva_768");
    assert!(distintas(&img3) > 10);
    // The decisions changed after the run: the replay leaves the picture.
    if let Some(m) = app.missao.as_mut() {
        m.tentativa.decisoes.insert("corte".into(), 2.0);
    }
    let img4 = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img4, "4_missao_decisoes_mudadas");
    if let Some(m) = app.missao.as_mut() {
        m.tentativa.decisoes.insert("corte".into(), 1.0);
    }

    // The teacher.
    let turma = dir.path().join("turma");
    let prof = Perfil::em(&dir.path().join("prof"));
    let alunos = utsim_ensino_core::turma::importar_alunos(
        "nome;registro\nAna Lima;2027001\nBeto Souza;2027002",
    )
    .unwrap();
    criar_turma(
        &turma,
        "Simulação",
        "2027-1",
        "notas",
        &prof.chave_professor().unwrap().publica(),
        &alunos,
    )
    .unwrap();
    utsim_ensino_store::pasta::PastaTurma { dir: turma.clone() }
        .gravar_tentativa(
            &alunos[0],
            &Perfil::em(&dir.path().join("aluno"))
                .chave()
                .unwrap()
                .publica(),
            &Perfil::em(&dir.path().join("aluno")).diario()[0],
        )
        .unwrap();
    let mut p = App::com(prof, Arc::new(NaHora), || 0);
    p.salvar_identidade("Professor", "prof", "");
    p.config.professor = true;
    p.tela = Tela::Professor;
    p.professor.abrir(&turma).unwrap();
    let pacote = p.pacote.clone().unwrap();
    p.professor.corrigir(pacote, &NaHora, None);
    cap.size = vec2(1180.0, 1000.0);
    let img = cap.imagem(4, |ui| p.draw(ui));
    salvar(&img, "5_professor");
    assert!(distintas(&img) > 3);
}

/// The live sample (ED3): the levers on the scene, the budget, the day on the cards and
/// the strip of dots after a few days.
#[test]
fn tela_da_amostra_ao_vivo() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::com(Perfil::em(dir.path()), Arc::new(NaHora), || 0);
    app.salvar_identidade("Ana Lima", "2027001", "ana");
    app.abrir_missao(0);
    let mut cap = Captura::new(Context::default(), vec2(1366.0, 768.0));
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "d0_amostra_antes_da_previsao");
    {
        let m = app.missao.as_mut().unwrap();
        m.tentativa
            .previsoes
            .insert("gargalo".into(), RespostaPrevisao::Escolha(1));
        m.previsao_travada = true;
        m.tentativa.decisoes.insert("furacao".into(), 2.0);
    }
    cap.imagem(40, |ui| app.draw(ui));
    for k in 1..5 {
        let m = app.missao.as_mut().unwrap();
        let d = m.previa.decisoes.clone().unwrap();
        utsim_ensino_ui::previa::iniciar(m, d, k, "2027001", &NaHora, &cap.ctx);
        cap.imagem(3, |ui| app.draw(ui));
    }
    if let Some(a) = app.missao.as_mut().and_then(|m| m.animacao.as_mut()) {
        a.ir_para(a.replay.stop_time * 0.3);
        a.pausado = true;
    }
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "d1_amostra_na_cena");
    assert!(distintas(&img) > 10);
    cap.size = vec2(1180.0, 2100.0);
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "d2_amostra_faixa_de_pontos");
    // After the graded run: the mean of the days over the dots.
    {
        let m = app.missao.as_mut().unwrap();
        m.tentativa.justificativas = vec![Some(0)];
        m.simular("2027001".into(), &NaHora, None);
    }
    let img = cap.imagem(4, |ui| app.draw(ui));
    salvar(&img, "d3_amostra_depois_da_nota");
    assert_eq!(app.missao.as_ref().unwrap().previa.dias.len(), 5);
}

/// Predict, observe, explain (ED4): the answer of a prediction on the scene, the bet, the
/// trail of the runs and the ruler of a numeric prediction.
#[test]
fn telas_da_previsao_e_da_trilha() {
    use utsim_ensino_core::nota::Aposta;
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::com(Perfil::em(dir.path()), Arc::new(NaHora), || 0);
    app.salvar_identidade("Ana Lima", "2027001", "ana");
    app.abrir_missao(0);
    let mut cap = Captura::new(Context::default(), vec2(1366.0, 768.0));
    {
        let m = app.missao.as_mut().unwrap();
        m.tentativa
            .previsoes
            .insert("gargalo".into(), RespostaPrevisao::Escolha(1));
        m.tentativa.confianca = Some(2);
    }
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "e0_previsao_na_cena");
    assert!(distintas(&img) > 10);
    // Three graded runs: the initial state, the wrong purchase, the right one.
    for (decisoes, aposta) in [
        (vec![], None),
        (vec![("pintura", 2.0)], Some(Aposta::Melhora)),
        (
            vec![("pintura", 1.0), ("furacao", 2.0)],
            Some(Aposta::Melhora),
        ),
    ] {
        let m = app.missao.as_mut().unwrap();
        for (k, v) in decisoes {
            m.tentativa.decisoes.insert(k.into(), v);
        }
        m.tentativa.aposta = aposta;
        m.tentativa.justificativas = vec![Some(0)];
        m.simular("2027001".into(), &NaHora, None);
        cap.imagem(4, |ui| app.draw(ui));
    }
    cap.size = vec2(1180.0, 2300.0);
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "e1_aposta_e_trilha");
    // Other decisions: the bet is offered before the run.
    app.missao
        .as_mut()
        .unwrap()
        .tentativa
        .decisoes
        .insert("corte".into(), 2.0);
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "e2_aposta_antes_de_simular");
    assert_eq!(
        app.progresso
            .registro("ato1/furadeira")
            .unwrap()
            .trilha
            .len(),
        3
    );

    // A numeric prediction: the ruler of the result.
    let p = app.pacote.clone().unwrap();
    let i = p.indice("ato1/little").unwrap();
    app.abrir_missao(i);
    {
        let m = app.missao.as_mut().unwrap();
        let id = m.missao().missao.previsao[0].id().to_string();
        m.tentativa
            .previsoes
            .insert(id, RespostaPrevisao::Valor(9.0));
        m.simular("2027001".into(), &NaHora, None);
    }
    let img = cap.imagem(4, |ui| app.draw(ui));
    salvar(&img, "e3_regua_da_previsao");
    assert!(app.missao.as_ref().unwrap().resultado.is_some());
}

/// Hints that point (ED5): the list of the mission, the second hint on the scene, an
/// automatic hint shown on its object and the structure of a model before any run.
#[test]
fn telas_das_dicas_que_apontam() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::com(Perfil::em(dir.path()), Arc::new(NaHora), || 0);
    app.salvar_identidade("Ana Lima", "2027001", "ana");
    app.abrir_missao(0);
    let mut cap = Captura::new(Context::default(), vec2(1366.0, 768.0));
    {
        let m = app.missao.as_mut().unwrap();
        m.tentativa
            .previsoes
            .insert("gargalo".into(), RespostaPrevisao::Escolha(1));
        m.previsao_travada = true;
        m.tentativa.dicas = 2;
    }
    cap.imagem(40, |ui| app.draw(ui));
    if let Some(a) = app.missao.as_mut().and_then(|m| m.animacao.as_mut()) {
        a.ir_para(a.replay.stop_time * 0.3);
        a.pausado = true;
    }
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "f0_dica_que_aponta");
    assert!(distintas(&img) > 10);
    {
        let m = app.missao.as_mut().unwrap();
        m.tentativa.decisoes.insert("pintura".into(), 2.0);
        m.simular("2027001".into(), &NaHora, None);
    }
    cap.imagem(4, |ui| app.draw(ui));
    {
        let m = app.missao.as_mut().unwrap();
        m.dica_na_cena = false;
        if let Some(a) = m.animacao.as_mut() {
            utsim_ensino_ui::missao::levar_ao_objeto(a, "furacao");
        }
        m.foco = Some(("furacao".into(), f64::MAX));
    }
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "f1_ver_na_cena");
    cap.size = vec2(1180.0, 1700.0);
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "f2_o_que_aconteceu");

    // The structure of a delivered model, before any run.
    let p = app.pacote.clone().unwrap();
    let i = p.indice("ato7/padaria").unwrap();
    app.abrir_missao(i);
    {
        let mc = p.missao("ato7/padaria").unwrap();
        let texto = ron::ser::to_string_pretty(
            &mc.modelo,
            ron::ser::PrettyConfig::default().struct_names(true),
        )
        .unwrap();
        let m = app.missao.as_mut().unwrap();
        m.estrutura = Some(utsim_ensino_ui::missao::estrutura_do_modelo(mc, &texto));
        m.tentativa.modelo = Some(texto);
    }
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "f3_estrutura_do_modelo");
    assert!(distintas(&img) > 10);
}

/// Medals and mastery (ED6): the medals under the result, on the cards of the map and
/// the bars of the glossary.
#[test]
fn telas_das_medalhas() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::com(Perfil::em(dir.path()), Arc::new(NaHora), || 0);
    app.salvar_identidade("Ana Lima", "2027001", "ana");
    app.abrir_missao(0);
    let mut cap = Captura::new(Context::default(), vec2(1180.0, 2300.0));
    {
        let m = app.missao.as_mut().unwrap();
        m.tentativa
            .previsoes
            .insert("gargalo".into(), RespostaPrevisao::Escolha(1));
        m.tentativa.dicas = 1;
        m.tentativa.decisoes.insert("furacao".into(), 2.0);
        m.tentativa.justificativas = vec![Some(0)];
        m.simular("2027001".into(), &NaHora, None);
    }
    let img = cap.imagem(4, |ui| app.draw(ui));
    salvar(&img, "g0_medalhas_da_missao");
    assert!(distintas(&img) > 10);
    cap.size = vec2(1180.0, 800.0);
    app.tela = Tela::Mapa;
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "g1_mapa_com_medalhas");
    app.tela = Tela::Glossario;
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "g2_glossario_com_dominio");
    assert!(distintas(&img) > 10);
}

/// The class mode (ED7): the five steps of mission 1.1 on a projector, and the map of
/// the teacher with the way in.
#[test]
fn telas_do_modo_aula() {
    use utsim_ensino_core::aula::Passo;
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::com(Perfil::em(dir.path()), Arc::new(NaHora), || 0);
    app.salvar_identidade("Prof. Lima", "prof01", "prof");
    app.config.professor = true;
    let mut cap = Captura::new(Context::default(), vec2(1180.0, 800.0));
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "h0_mapa_do_professor");
    // A projector of 1920 by 1080.
    cap.size = vec2(1920.0, 1080.0);
    assert!(app.abrir_aula(0));
    let img = cap.imagem(4, |ui| app.draw(ui));
    salvar(&img, "h1_aula_situacao");
    assert!(distintas(&img) > 10);

    app.aula.as_mut().unwrap().avancar();
    app.aula
        .as_mut()
        .unwrap()
        .aula
        .votos
        .get_mut("gargalo")
        .unwrap()
        .votacoes[0] = vec![14, 10, 6];
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "h2_aula_previsao_primeira_votacao");
    {
        let v = app
            .aula
            .as_mut()
            .unwrap()
            .aula
            .votos
            .get_mut("gargalo")
            .unwrap();
        v.votar_de_novo();
        v.votacoes[1] = vec![6, 21, 3];
    }
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "h3_aula_previsao_segunda_votacao");

    app.aula.as_mut().unwrap().avancar();
    app.missao
        .as_mut()
        .unwrap()
        .tentativa
        .decisoes
        .insert("furacao".into(), 2.0);
    let img = cap.imagem(6, |ui| app.draw(ui));
    salvar(&img, "h4_aula_decisao");

    app.aula.as_mut().unwrap().avancar();
    let _ = cap.imagem(4, |ui| app.draw(ui));
    if let Some(a) = app.missao.as_mut().and_then(|m| m.animacao.as_mut()) {
        a.ir_para(180.0);
        a.pausado = true;
    }
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "h5_aula_rodada");
    assert!(distintas(&img) > 10);

    app.aula.as_mut().unwrap().avancar();
    assert_eq!(app.aula.as_ref().unwrap().passo(), Passo::Confronto);
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "h6_aula_confronto");
    assert!(distintas(&img) > 10);

    // A projector of 1280 by 720: the votes and the confrontation still fit.
    cap.size = vec2(1280.0, 720.0);
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "h6b_aula_confronto_1280");
    // The same projector before any run: the votes of a class that starts the mission.
    assert!(app.abrir_aula(0));
    app.aula.as_mut().unwrap().avancar();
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
        v.votar_de_novo();
        v.votacoes[1] = vec![6, 21, 3];
    }
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "h3b_aula_previsao_1280");
    cap.size = vec2(1920.0, 1080.0);

    // A number as the prediction: the guesses of the class on the ruler.
    let p = app.pacote.clone().unwrap();
    let celula = p
        .missoes
        .iter()
        .position(|m| m.missao.id == "ato6/celula")
        .unwrap();
    assert!(app.abrir_aula(celula));
    app.aula.as_mut().unwrap().ir(Passo::Previsao);
    {
        let e = app.aula.as_mut().unwrap();
        e.palpites
            .insert("ocupacao".into(), "0,5; 0,7; 0,95; 0,8".into());
        e.aula.votos.get_mut("ocupacao").unwrap().palpites = vec![0.5, 0.7, 0.95, 0.8];
    }
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "h7_aula_palpites");
    app.aula.as_mut().unwrap().ir(Passo::Confronto);
    let img = cap.imagem(5, |ui| app.draw(ui));
    salvar(&img, "h8_aula_confronto_de_um_numero");
    assert!(distintas(&img) > 10);
}

#[test]
fn telas_do_voto_pelo_app() {
    use utsim_ensino_core::aula::{Cedula, Passo};
    use utsim_ensino_store::pasta::PastaTurma;
    let dir = tempfile::tempdir().unwrap();
    let turma_dir = dir.path().join("turma");
    let csv: String = std::iter::once("nome;registro".to_string())
        .chain((0..30).map(|i| format!("Aluno {i:02};ra{i:03}")))
        .collect::<Vec<_>>()
        .join("\n");
    let alunos = utsim_ensino_core::turma::importar_alunos(&csv).unwrap();
    criar_turma(&turma_dir, "PCP", "2027-1", "aula", "", &alunos).unwrap();
    let pasta = PastaTurma {
        dir: turma_dir.clone(),
    };
    // Students `alunos` answer `voto(i)` in the vote that is open.
    let votam = |alunos: std::ops::Range<usize>, voto: &dyn Fn(usize) -> usize| {
        let s = pasta.aula().unwrap().unwrap();
        for i in alunos {
            let registro = format!("ra{i:03}");
            let mut c = pasta
                .cedula(&s.id, &registro)
                .unwrap_or_else(|| Cedula::nova(&s.id, &registro));
            c.votar(
                "gargalo",
                s.perguntas[0].votacao,
                RespostaPrevisao::Escolha(voto(i)),
            );
            pasta.votar(&c).unwrap();
        }
    };
    let primeira = |i: usize| {
        if i < 14 {
            0
        } else if i < 24 {
            1
        } else {
            2
        }
    };
    let segunda = |i: usize| {
        if i < 6 {
            0
        } else if i < 27 {
            1
        } else {
            2
        }
    };

    let mut aluno = App::com(
        Perfil::em(&dir.path().join("aluno")),
        Arc::new(NaHora),
        || 0,
    );
    aluno.salvar_identidade("Ana Souza", "ra000", "ana");
    let c = utsim_ensino_store::arquivos::Convite::ler(&turma_dir.join("convite.utsc")).unwrap();
    aluno.config.turma = Some(utsim_ensino_store::perfil::Vinculo {
        convite: c,
        pasta: Some(turma_dir.clone()),
    });
    let mut cap_aluno = Captura::new(Context::default(), vec2(1180.0, 800.0));

    let mut prof = App::com(Perfil::em(&dir.path().join("prof")), Arc::new(NaHora), || 0);
    prof.salvar_identidade("Prof. Lima", "prof01", "prof");
    prof.config.professor = true;
    prof.config.turmas_professor = vec![turma_dir.clone()];
    let mut cap = Captura::new(Context::default(), vec2(1920.0, 1080.0));
    assert!(prof.abrir_aula(0));
    assert!(prof.votos_pelo_app(&turma_dir));
    prof.aula.as_mut().unwrap().avancar();
    let img = cap.imagem(3, |ui| prof.draw(ui));
    salvar(&img, "i1_aula_votos_pelo_app_sem_votos");

    // The student: the band over the map, then the questions.
    aluno.ler_aula();
    let img = cap_aluno.imagem(3, |ui| aluno.draw(ui));
    salvar(&img, "i2_aluno_faixa_da_aula");
    assert!(distintas(&img) > 10);
    aluno.tela = Tela::Voto;
    let img = cap_aluno.imagem(3, |ui| aluno.draw(ui));
    salvar(&img, "i3_aluno_vota");
    assert!(aluno.votar("gargalo", RespostaPrevisao::Escolha(0)));
    let img = cap_aluno.imagem(3, |ui| aluno.draw(ui));
    salvar(&img, "i4_aluno_votou");

    // The projector with 23 of the 30 votes, then with all of them.
    votam(1..23, &primeira);
    prof.aula
        .as_mut()
        .unwrap()
        .ao_vivo
        .as_mut()
        .unwrap()
        .reler();
    let img = cap.imagem(3, |ui| prof.draw(ui));
    salvar(&img, "i5_aula_23_de_30_votos");
    votam(23..30, &primeira);
    prof.aula
        .as_mut()
        .unwrap()
        .ao_vivo
        .as_mut()
        .unwrap()
        .reler();
    let img = cap.imagem(3, |ui| prof.draw(ui));
    salvar(&img, "i6_aula_30_votos");
    assert_eq!(
        prof.aula.as_ref().unwrap().aula.votos["gargalo"].votacoes,
        vec![vec![14, 10, 6]]
    );

    // The second vote, after the talk in pairs.
    prof.aula
        .as_mut()
        .unwrap()
        .aula
        .votos
        .get_mut("gargalo")
        .unwrap()
        .votar_de_novo();
    let _ = cap.imagem(2, |ui| prof.draw(ui));
    aluno.ler_aula();
    let img = cap_aluno.imagem(3, |ui| aluno.draw(ui));
    salvar(&img, "i7_aluno_segunda_votacao");
    assert!(aluno.votar("gargalo", RespostaPrevisao::Escolha(1)));
    votam(1..30, &segunda);
    prof.aula
        .as_mut()
        .unwrap()
        .ao_vivo
        .as_mut()
        .unwrap()
        .reler();
    let img = cap.imagem(3, |ui| prof.draw(ui));
    salvar(&img, "i8_aula_segunda_votacao_pelo_app");
    // The same on a projector of 1280 by 720.
    cap.size = vec2(1280.0, 720.0);
    let img = cap.imagem(3, |ui| prof.draw(ui));
    salvar(&img, "i8b_aula_segunda_votacao_pelo_app_1280");
    cap.size = vec2(1920.0, 1080.0);

    // The votes closed, then the confrontation on the screen of the student.
    prof.aula.as_mut().unwrap().avancar();
    prof.missao
        .as_mut()
        .unwrap()
        .tentativa
        .decisoes
        .insert("furacao".into(), 2.0);
    let _ = cap.imagem(3, |ui| prof.draw(ui));
    aluno.ler_aula();
    let img = cap_aluno.imagem(3, |ui| aluno.draw(ui));
    salvar(&img, "i9_aluno_votacao_fechada");
    prof.aula.as_mut().unwrap().ir(Passo::Confronto);
    let img = cap.imagem(5, |ui| prof.draw(ui));
    salvar(&img, "i10_aula_confronto_com_votos_do_app");
    aluno.ler_aula();
    let img = cap_aluno.imagem(3, |ui| aluno.draw(ui));
    salvar(&img, "i11_aluno_confronto");
    assert!(distintas(&img) > 10);
}

#[test]
fn telas_do_cronometro() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::com(Perfil::em(dir.path()), Arc::new(NaHora), || 0);
    app.salvar_identidade("Ana Souza", "2027001", "ana");
    let p = app.pacote.clone().unwrap();
    let i = p
        .missoes
        .iter()
        .position(|m| m.missao.id == "ato6/cronometragem")
        .unwrap();
    app.abrir_missao(i);
    let mut cap = Captura::new(Context::default(), vec2(1180.0, 800.0));
    let _ = cap.imagem(3, |ui| app.draw(ui));
    let ciclos = {
        let m = app.missao.as_mut().unwrap();
        m.animacao.as_mut().unwrap().pausado = true;
        m.cronometro.as_ref().unwrap().ciclos.clone()
    };
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "j1_cronometro_antes_de_medir");
    assert!(distintas(&img) > 10);

    // Ten readings with the errors of a hand: a little late at the end, and one reading
    // that ran over the rest of the station.
    let atrasos = [0.3, 0.6, 0.2, 0.8, 0.4, 0.5, 0.1, 0.7, 0.3, 0.4];
    {
        let m = app.missao.as_mut().unwrap();
        let cron = m.cronometro.as_mut().unwrap();
        for (k, c) in ciclos[..10].iter().enumerate() {
            let fim = if k == 6 {
                c.fim + 3.4
            } else {
                c.fim + atrasos[k]
            };
            cron.amostra.marcar(c.inicio + 0.2, fim);
        }
        // The eleventh cycle is being timed.
        let c = ciclos[10];
        cron.aberta = Some(c.inicio + 0.2);
        m.animacao.as_mut().unwrap().ir_para(c.inicio + 13.4);
    }
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "j2_cronometro_medindo");
    assert!(distintas(&img) > 10);

    // The sample against the model.
    {
        let m = app.missao.as_mut().unwrap();
        let cron = m.cronometro.as_mut().unwrap();
        cron.aberta = None;
        cron.conferida = true;
        m.animacao.as_mut().unwrap().ir_para(ciclos[10].fim + 2.0);
    }
    app.palco_solto = true;
    cap.size = vec2(1180.0, 1900.0);
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "j3_cronometro_conferido");
    assert!(distintas(&img) > 10);
    // A narrower window, with the stage fixed.
    app.palco_solto = false;
    cap.size = vec2(1000.0, 760.0);
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "j4_cronometro_janela_menor");
}

#[test]
fn telas_do_cronometro_com_nota() {
    use utsim_ensino_core::cronometro::{Amostra, avaliar};
    use utsim_ensino_core::missao::Previsao;
    let dir = tempfile::tempdir().unwrap();
    let p = utsim_ensino_core::campanha::carregar_campanha().unwrap();
    let i = p
        .missoes
        .iter()
        .position(|m| m.missao.id == "ato6/cronoanalise")
        .unwrap();
    let mc = &p.missoes[i];
    let cfg = mc.missao.cronometro_avaliado().unwrap().clone();
    // A student whose first sixteen cycles, read by a hand, give an accepted sample.
    let atrasos = [0.3, 0.6, 0.2, 0.8, 0.4, 0.5, 0.1, 0.7];
    let lida = |cs: &[utsim_ensino_core::cronometro::Ciclo]| {
        let mut a = Amostra::default();
        for (k, c) in cs[..16].iter().enumerate() {
            a.marcar(c.inicio + 0.2, c.fim + atrasos[k % atrasos.len()]);
        }
        a
    };
    let registro = (1..60)
        .map(|k| format!("20270{k:02}"))
        .find(|r| {
            let cs = utsim_ensino_core::motor::ciclos_avaliados(mc, r).unwrap();
            avaliar(&cfg, Some(&lida(&cs)), &cs).desempenho == 1.0
        })
        .unwrap();
    let mut app = App::com(Perfil::em(dir.path()), Arc::new(NaHora), || 0);
    app.salvar_identidade("Ana Souza", &registro, "ana");
    app.abrir_missao(i);
    let mut cap = Captura::new(Context::default(), vec2(1180.0, 800.0));
    let _ = cap.imagem(3, |ui| app.draw(ui));
    let ciclos = {
        let m = app.missao.as_mut().unwrap();
        m.animacao.as_mut().unwrap().pausado = true;
        m.cronometro.as_ref().unwrap().ciclos.clone()
    };
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "k1_missao_6_5_antes_de_medir");
    assert!(distintas(&img) > 10);

    // The sample timed: only the table, and the questions about it.
    let amostra = lida(&ciclos);
    {
        let m = app.missao.as_mut().unwrap();
        m.cronometro.as_mut().unwrap().amostra = amostra.clone();
        m.animacao.as_mut().unwrap().ir_para(ciclos[15].fim + 2.0);
    }
    app.palco_solto = true;
    cap.size = vec2(1180.0, 1900.0);
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "k2_missao_6_5_amostra_e_perguntas");
    assert!(distintas(&img) > 10);

    // The graded run: the sample accepted, its numbers and the true times.
    {
        let m = app.missao.as_mut().unwrap();
        for q in &mc.missao.previsao {
            if let Previsao::Amostra { id, questao, .. } = q {
                let v = questao.valor(&amostra).unwrap();
                m.tentativa
                    .previsoes
                    .insert(id.clone(), RespostaPrevisao::Valor(v));
                m.previsao_texto
                    .insert(id.clone(), utsim_ensino_core::nota::fmt_num(v, 2));
            }
        }
        m.tentativa.justificativas = vec![Some(0), Some(0)];
        m.simular(registro.clone(), &NaHora, None);
    }
    cap.size = vec2(1180.0, 2700.0);
    let img = cap.imagem(4, |ui| app.draw(ui));
    salvar(&img, "k3_missao_6_5_resultado");
    assert!(
        app.missao
            .as_ref()
            .unwrap()
            .resultado
            .as_ref()
            .unwrap()
            .resolvida
    );

    // A sample read long: not accepted.
    let mut outro = App::com(
        Perfil::em(&dir.path().join("outro")),
        Arc::new(NaHora),
        || 0,
    );
    outro.salvar_identidade("Beto Reis", &registro, "beto");
    outro.abrir_missao(i);
    outro.palco_solto = true;
    let mut cap = Captura::new(Context::default(), vec2(1180.0, 2700.0));
    let _ = cap.imagem(3, |ui| outro.draw(ui));
    {
        let m = outro.missao.as_mut().unwrap();
        m.animacao.as_mut().unwrap().pausado = true;
        let mut a = Amostra::default();
        for c in &ciclos[..12] {
            a.marcar(c.inicio, c.fim + 2.6);
        }
        for q in &mc.missao.previsao {
            if let Previsao::Amostra { id, questao, .. } = q {
                let v = questao.valor(&a).unwrap();
                m.tentativa
                    .previsoes
                    .insert(id.clone(), RespostaPrevisao::Valor(v));
                m.previsao_texto
                    .insert(id.clone(), utsim_ensino_core::nota::fmt_num(v, 2));
            }
        }
        m.cronometro.as_mut().unwrap().amostra = a;
        m.tentativa.justificativas = vec![Some(0), Some(0)];
        m.simular(registro, &NaHora, None);
    }
    let img = cap.imagem(4, |ui| outro.draw(ui));
    salvar(&img, "k4_missao_6_5_amostra_nao_aceita");
    assert!(
        !outro
            .missao
            .as_ref()
            .unwrap()
            .resultado
            .as_ref()
            .unwrap()
            .resolvida
    );
}

#[test]
fn telas_das_paradas() {
    use utsim_ensino_core::paradas::Tipo;
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::com(Perfil::em(dir.path()), Arc::new(NaHora), || 0);
    app.salvar_identidade("Ana Souza", "2027001", "ana");
    let mut cap = Captura::new(Context::default(), vec2(1180.0, 900.0));
    let p = app.pacote.clone().unwrap();
    // A run of a mission, then its animation played over the stop of kind `tipo`.
    let parar = |app: &mut App, cap: &mut Captura, id: &str, tipo: Tipo| {
        let i = p.missoes.iter().position(|m| m.missao.id == id).unwrap();
        app.abrir_missao(i);
        {
            let m = app.missao.as_mut().unwrap();
            let mc = m.missao().clone();
            for q in &mc.missao.previsao {
                let r = match q {
                    utsim_ensino_core::missao::Previsao::Escolha { .. } => {
                        RespostaPrevisao::Escolha(0)
                    }
                    _ => RespostaPrevisao::Valor(1.0),
                };
                m.tentativa.previsoes.insert(q.id().to_string(), r);
            }
            m.simular("2027001".into(), &NaHora, None);
        }
        let _ = cap.imagem(3, |ui| app.draw(ui));
        // The run may have stopped there already; else it plays over the stop.
        let (tp, ja) = {
            let m = app.missao.as_mut().unwrap();
            let e = m.paradas.as_mut().expect("as paradas");
            let i = e
                .lista
                .iter()
                .position(|x| x.tipo == tipo)
                .expect("a parada");
            let ja = e.atual == Some(i);
            if !ja {
                e.atual = None;
            }
            (e.lista[i].t, ja)
        };
        if !ja {
            let a = app.missao.as_mut().unwrap().animacao.as_mut().unwrap();
            a.ir_para((tp - 0.02).max(0.0));
            a.pausado = false;
            let _ = cap.imagem(4, |ui| app.draw(ui));
        }
        assert_eq!(
            app.missao.as_ref().unwrap().animacao.as_ref().unwrap().t,
            tp
        );
    };
    parar(&mut app, &mut cap, "ato1/furadeira", Tipo::Fila);
    let img = cap.imagem(2, |ui| app.draw(ui));
    salvar(&img, "l1_parada_da_fila");
    assert!(distintas(&img) > 10);
    // A wrong answer.
    {
        let e = app.missao.as_mut().unwrap().paradas.as_mut().unwrap();
        let i = e.atual.unwrap();
        let errada = (e.lista[i].certa + 1) % 3;
        e.responder(errada);
    }
    let img = cap.imagem(2, |ui| app.draw(ui));
    salvar(&img, "l2_parada_resposta_errada");

    parar(&mut app, &mut cap, "ato3/pulmao", Tipo::Bloqueio);
    {
        let e = app.missao.as_mut().unwrap().paradas.as_mut().unwrap();
        let i = e.atual.unwrap();
        let certa = e.lista[i].certa;
        e.responder(certa);
    }
    let img = cap.imagem(2, |ui| app.draw(ui));
    salvar(&img, "l3_parada_do_bloqueio_certa");

    parar(&mut app, &mut cap, "ato3/manutencao", Tipo::Quebra);
    let img = cap.imagem(2, |ui| app.draw(ui));
    salvar(&img, "l4_parada_da_quebra");
    assert!(distintas(&img) > 10);
}

#[test]
fn telas_das_pecas() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::com(Perfil::em(dir.path()), Arc::new(NaHora), || 0);
    app.salvar_identidade("Ana Lima", "2027001", "ana");
    let mut cap = Captura::new(Context::default(), vec2(1180.0, 1700.0));
    for (id, nome) in [
        ("ato4/ventilador", "6_balanceamento"),
        ("ato5/oficina", "7_arranjo"),
        ("ato4/mix", "8_mix"),
        ("ato2/urgente", "9_urgente"),
    ] {
        let p = app.pacote.clone().unwrap();
        let i = p.indice(id).unwrap();
        app.abrir_missao(i);
        let img = cap.imagem(3, |ui| app.draw(ui));
        salvar(&img, &format!("{nome}_antes"));
        assert!(distintas(&img) > 10);
        {
            let m = app.missao.as_mut().unwrap();
            let r = m.missao().missao.completar(&m.missao().missao.referencia);
            m.tentativa.decisoes = r;
            let ids: Vec<String> = m
                .missao()
                .missao
                .previsao
                .iter()
                .map(|p| p.id().to_string())
                .collect();
            for id in ids {
                m.tentativa
                    .previsoes
                    .insert(id, RespostaPrevisao::Escolha(0));
            }
            m.simular("2027001".into(), &NaHora, None);
        }
        cap.imagem(3, |ui| app.draw(ui));
        // A third of the way into the replay, so the live scene has queues and work.
        if let Some(a) = app.missao.as_mut().and_then(|m| m.animacao.as_mut()) {
            a.ir_para(a.replay.stop_time * 0.3);
            a.pausado = true;
        }
        let img = cap.imagem(3, |ui| app.draw(ui));
        salvar(&img, &format!("{nome}_resultado"));
        let r = app
            .missao
            .as_ref()
            .unwrap()
            .resultado
            .as_ref()
            .expect("resultado");
        assert!(r.resolvida, "{id}: {r:#?}");
    }
}

#[test]
fn tela_da_modelagem() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::com(Perfil::em(dir.path()), Arc::new(NaHora), || 0);
    app.salvar_identidade("Ana Lima", "2027001", "ana");
    let mut cap = Captura::new(Context::default(), vec2(1180.0, 2000.0));
    let p = app.pacote.clone().unwrap();
    app.abrir_missao(p.indice("ato7/padaria").unwrap());
    {
        let m = app.missao.as_mut().unwrap();
        let caminho = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../ensino/campanha/modelos/padaria_gabarito.ron");
        // A chamber of 4 places instead of 10: the capacity criterion fails.
        let txt = std::fs::read_to_string(caminho)
            .unwrap()
            .replace("capacity: 10,", "capacity: 4,");
        m.tentativa.modelo = Some(txt);
        m.tentativa
            .previsoes
            .insert("gargalo".into(), RespostaPrevisao::Escolha(1));
        m.simular("2027001".into(), &NaHora, None);
    }
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "8_modelagem");
    let r = app
        .missao
        .as_ref()
        .unwrap()
        .resultado
        .as_ref()
        .expect("resultado");
    assert!(!r.resolvida);
    assert!(
        r.criterios
            .iter()
            .any(|c| !c.ok && c.rotulo.contains("câmara")),
        "{:#?}",
        r.criterios
    );
}

#[test]
fn tela_do_caso_final() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::com(Perfil::em(dir.path()), Arc::new(NaHora), || 0);
    app.salvar_identidade("Ana Lima", "2027001", "ana");
    let mut cap = Captura::new(Context::default(), vec2(1180.0, 1500.0));
    let p = app.pacote.clone().unwrap();
    app.abrir_missao(p.indice("ato8/medir").unwrap());
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "9_caso_final");
    assert!(distintas(&img) > 10);
}

#[test]
fn telas_do_pacote_de_qualidade_e_seguranca() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::com(Perfil::em(dir.path()), Arc::new(NaHora), || 0);
    app.salvar_identidade("Ana Lima", "2027001", "ana");
    let pasta = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../ensino/pacotes/qualidade_seguranca");
    app.abrir_pacote(&pasta).unwrap();
    let mut cap = Captura::new(Context::default(), vec2(1180.0, 800.0));
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "a0_pacote_qs");
    assert!(distintas(&img) > 3);
    let p = app.pacote.clone().unwrap();
    cap.size = vec2(1180.0, 2300.0);
    for (i, m) in p.missoes.iter().enumerate() {
        app.abrir_missao(i);
        {
            let e = app.missao.as_mut().unwrap();
            e.tentativa.decisoes = m.missao.completar(&m.missao.referencia);
            e.simular("2027001".into(), &NaHora, None);
        }
        let _ = cap.imagem(3, |ui| app.draw(ui));
        if let Some(a) = app.missao.as_mut().and_then(|m| m.animacao.as_mut()) {
            a.ir_para(120.0);
            a.pausado = true;
        }
        let img = cap.imagem(3, |ui| app.draw(ui));
        let nome = m.missao.id.replace('/', "_");
        salvar(&img, &format!("a{}_{nome}", i + 1));
        assert!(distintas(&img) > 10, "{nome}");
    }
}

#[test]
fn tela_da_prova() {
    use utsim_ensino_core::campanha::{arquivos, carregar_campanha};
    use utsim_ensino_core::prova::{Montagem, Prova, Regra, montar};
    let dir = tempfile::tempdir().unwrap();
    let base = carregar_campanha().unwrap();
    let agora = 1_800_000_000_000;
    let m = Montagem {
        id: "prova1".into(),
        titulo: "Prova 1".into(),
        pacote_base: base.pacote.id.clone(),
        hash_base: base.hash.clone(),
        regras: vec![Regra {
            ato: Some(2),
            conceito: None,
            quantidade: 2,
        }],
        prova: Prova {
            semente: 3,
            inicio: agora - 600_000,
            fim: agora + 7_200_000,
            duracao_min: 50,
            tentativas: 2,
            fuso_min: -180,
        },
    };
    let pm = montar(&arquivos(), &base, &m).unwrap();
    let utse = dir.path().join("prova1.utse");
    utsim_ensino_store::arquivos::gravar_utse(&pm.aluno, &utse).unwrap();
    let mut app = App::com(
        Perfil::em(&dir.path().join("aluno")),
        Arc::new(NaHora),
        || 1_800_000_000_000,
    );
    app.salvar_identidade("Ana Lima", "2027001", "ana");
    app.abrir_pacote(&utse).unwrap();
    let mut cap = Captura::new(Context::default(), vec2(1180.0, 700.0));
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "b0_prova_mapa");
    app.abrir_missao(0);
    {
        let e = app.missao.as_mut().unwrap();
        for pv in &e.missao().missao.previsao.clone() {
            let r = match pv {
                utsim_ensino_core::missao::Previsao::Escolha { .. } => RespostaPrevisao::Escolha(0),
                _ => RespostaPrevisao::Valor(1.0),
            };
            e.tentativa.previsoes.insert(pv.id().to_string(), r);
        }
        e.simular("2027001".into(), &NaHora, None);
    }
    cap.size = vec2(1180.0, 2000.0);
    let _ = cap.imagem(3, |ui| app.draw(ui));
    let img = cap.imagem(3, |ui| app.draw(ui));
    salvar(&img, "b1_prova_missao");
    assert!(distintas(&img) > 10);
}
