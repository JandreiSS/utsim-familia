//! The class mode with the votes of the apps (ED7, step 2), by the class folder: the
//! teacher's app writes the class, thirty students write their ballots and the teacher's
//! app counts them.

use utsim_ensino_core::aula::{Aula, Cedula, Sessao};
use utsim_ensino_core::campanha::carregar_campanha;
use utsim_ensino_core::nota::RespostaPrevisao;
use utsim_ensino_core::pacote::Registro;
use utsim_ensino_core::turma::{PacotePublicado, Turma, importar_alunos};
use utsim_ensino_store::pasta::PastaTurma;

fn turma(dir: &std::path::Path, alunos: usize) -> PastaTurma {
    let csv: String = std::iter::once("nome;registro".to_string())
        .chain((0..alunos).map(|i| format!("Aluno {i:02};ra{i:03}")))
        .collect::<Vec<_>>()
        .join("\n");
    let t = Turma {
        id: "pcp-2027-1".into(),
        formato: 1,
        nome: "PCP".into(),
        periodo: "2027-1".into(),
        finalidade: "aula".into(),
        chave_professor: String::new(),
        pacotes: vec![PacotePublicado {
            arquivo: "campanha".into(),
            prazo: None,
        }],
        registro: Registro::Melhor,
        desafios: Vec::new(),
        equipes: Vec::new(),
    };
    PastaTurma::criar(dir, &t, &importar_alunos(&csv).unwrap()).unwrap()
}

#[test]
fn trinta_alunos_votam_pela_pasta() {
    let p = carregar_campanha().unwrap();
    let mc = p.missao("ato1/furadeira").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let pasta = turma(dir.path(), 30);
    // No class yet.
    assert!(pasta.aula().unwrap().is_none());
    assert!(pasta.cedulas("s1").is_empty());

    let mut aula = Aula::nova(&mc.missao);
    let sessao = |aula: &Aula, aberta: bool| {
        Sessao::montar(
            "s1",
            1_000,
            "campanha",
            "1.1 A furadeira",
            &mc.missao,
            aula,
            aberta,
            None,
        )
    };
    let arquivo = pasta.abrir_aula(&sessao(&aula, true)).unwrap();
    assert_eq!(arquivo, dir.path().join("aula").join("sessao.json"));
    assert!(dir.path().join("aula").join("votos").is_dir());

    // Each student reads the class and writes the ballot: 14, 10 and 6.
    let lida = pasta.aula().unwrap().unwrap();
    assert_eq!(lida, sessao(&aula, true));
    for i in 0..30 {
        let mut c = Cedula::nova(&lida.id, &format!("ra{i:03}"));
        let o = if i < 14 {
            0
        } else if i < 24 {
            1
        } else {
            2
        };
        c.votar(
            "gargalo",
            lida.perguntas[0].votacao,
            RespostaPrevisao::Escolha(o),
        );
        let f = pasta.votar(&c).unwrap();
        assert_eq!(
            f.file_name().unwrap().to_string_lossy(),
            format!("ra{i:03}.json")
        );
    }
    let cs = pasta.cedulas("s1");
    assert_eq!(cs.len(), 30);
    assert!(aula.receber(&mc.missao, "s1", &cs));
    assert_eq!(aula.votos["gargalo"].votacoes, vec![vec![14, 10, 6]]);

    // A student changes the vote while it is open: the file is the same one.
    let mut c = pasta.cedula("s1", "ra000").unwrap();
    c.votar("gargalo", 0, RespostaPrevisao::Escolha(1));
    pasta.votar(&c).unwrap();
    assert_eq!(pasta.cedulas("s1").len(), 30);
    assert!(aula.receber(&mc.missao, "s1", &pasta.cedulas("s1")));
    assert_eq!(aula.votos["gargalo"].votacoes, vec![vec![13, 11, 6]]);

    // What is left out: a record that is not a file name, a file under the name of
    // another student, a file half written, and the ballots of another class.
    assert!(pasta.votar(&Cedula::nova("s1", "../fora")).is_err());
    let votos = dir.path().join("aula").join("votos");
    std::fs::write(votos.join("ra777.json"), serde_json::to_string(&c).unwrap()).unwrap();
    std::fs::write(votos.join("ra778.json"), "{\"formato\":1,\"sess").unwrap();
    std::fs::write(votos.join("notas.txt"), "x").unwrap();
    assert_eq!(pasta.cedulas("s1").len(), 30);
    assert!(pasta.cedulas("s2").is_empty());
    assert!(pasta.cedula("s2", "ra000").is_none());
    assert!(pasta.cedula("s1", "../fora").is_none());

    // A class file half synced is an error, not "no class": the student's app keeps what
    // it had.
    std::fs::write(&arquivo, "{\"formato\":1,").unwrap();
    assert!(pasta.aula().is_err());

    // The end of the class: only the class that is there is closed.
    pasta.abrir_aula(&sessao(&aula, false)).unwrap();
    pasta.fechar_aula("outra").unwrap();
    assert!(pasta.aula().unwrap().is_some());
    pasta.fechar_aula("s1").unwrap();
    assert!(pasta.aula().unwrap().is_none());
    // Closing twice is fine, and the ballots stay until the next class.
    pasta.fechar_aula("s1").unwrap();
    assert_eq!(pasta.cedulas("s1").len(), 30);
    // The correction of the class does not see the votes.
    let (entregas, avisos) = pasta.entregas();
    assert!(entregas.is_empty() && avisos.is_empty());
}
