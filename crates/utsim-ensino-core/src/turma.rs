//! The class: manifest, student list (CSV), the student-by-mission matrix and the most
//! common mistakes. Files and signatures live in `utsim-ensino-store`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::missao::Missao;
use crate::nota::{Resultado, Tentativa, direcao, fmt_num, principal};
use crate::pacote::Registro;

/// Class format read by this version.
pub const FORMATO_TURMA: u32 = 1;

fn um() -> u32 {
    1
}

/// The class manifest (`turma.ron`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Turma {
    pub id: String,
    #[serde(default = "um")]
    pub formato: u32,
    pub nome: String,
    #[serde(default)]
    pub periodo: String,
    /// Why personal data is kept (LGPD), recorded when the class is created.
    #[serde(default)]
    pub finalidade: String,
    /// The teacher's public key (ed25519, hex).
    #[serde(default)]
    pub chave_professor: String,
    /// Published packages with their deadlines.
    #[serde(default)]
    pub pacotes: Vec<PacotePublicado>,
    #[serde(default)]
    pub registro: Registro,
    /// Challenges of the class (scoreboard by nickname).
    #[serde(default)]
    pub desafios: Vec<crate::desafio::Desafio>,
    /// Teams for the team missions.
    #[serde(default)]
    pub equipes: Vec<crate::desafio::Equipe>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PacotePublicado {
    /// File name inside `pacotes/` (`campanha.utse`), or `campanha` for the built-in one.
    pub arquivo: String,
    #[serde(default)]
    pub prazo: Option<String>,
}

/// A student of the class.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Aluno {
    pub nome: String,
    /// Academic record: the student's id in the class and the folder name.
    pub registro: String,
    /// Shown on the leaderboard, never the name.
    #[serde(default)]
    pub apelido: String,
    /// E-mail, optional: ties the student to a person of a Lean Six Sigma program of
    /// UTSim LSS, so the teacher can record the class's practice there.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub email: String,
}

/// Reads the student list: a header with `nome`, `registro` and optionally `apelido` and
/// `email`, separated by `;` or `,`.
pub fn importar_alunos(csv: &str) -> Result<Vec<Aluno>, Vec<String>> {
    let mut linhas = csv.lines().filter(|l| !l.trim().is_empty());
    let Some(cab) = linhas.next() else {
        return Err(vec!["arquivo vazio".into()]);
    };
    let sep = if cab.contains(';') { ';' } else { ',' };
    let campos: Vec<String> = cab
        .trim_start_matches('\u{feff}')
        .split(sep)
        .map(|c| c.trim().trim_matches('"').to_lowercase())
        .collect();
    let col = |n: &str| campos.iter().position(|c| c == n);
    let (Some(cn), Some(cr)) = (col("nome"), col("registro")) else {
        return Err(vec![
            "o cabeçalho precisa das colunas nome e registro".into(),
        ]);
    };
    let ca = col("apelido");
    let ce = col("email").or_else(|| col("e-mail"));
    let mut out: Vec<Aluno> = Vec::new();
    let mut erros = Vec::new();
    for (i, l) in linhas.enumerate() {
        let v: Vec<&str> = l.split(sep).map(|c| c.trim().trim_matches('"')).collect();
        let pega = |c: usize| v.get(c).map_or("", |s| s).to_string();
        let a = Aluno {
            nome: pega(cn),
            registro: pega(cr),
            apelido: ca.map(pega).unwrap_or_default(),
            email: ce.map(pega).unwrap_or_default(),
        };
        if a.nome.is_empty() || a.registro.is_empty() {
            erros.push(format!("linha {}: nome ou registro vazio", i + 2));
        } else if !registro_valido(&a.registro) {
            erros.push(format!(
                "linha {}: registro '{}' com caracteres não permitidos",
                i + 2,
                a.registro
            ));
        } else if !a.email.is_empty() && !email_valido(&a.email) {
            erros.push(format!("linha {}: e-mail '{}' inválido", i + 2, a.email));
        } else if out.iter().any(|x| x.registro == a.registro) {
            erros.push(format!(
                "linha {}: registro '{}' repetido",
                i + 2,
                a.registro
            ));
        } else {
            out.push(a);
        }
    }
    if erros.is_empty() {
        Ok(out)
    } else {
        Err(erros)
    }
}

/// A record names a folder: letters, digits, `-` and `_` only.
pub fn registro_valido(r: &str) -> bool {
    !r.is_empty()
        && r.len() <= 40
        && r.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A plain check of an e-mail: one `@` with text on both sides and a dot in the domain.
pub fn email_valido(e: &str) -> bool {
    let e = e.trim();
    match e.split_once('@') {
        Some((u, d)) => {
            !u.is_empty()
                && !d.contains('@')
                && d.contains('.')
                && !d.starts_with('.')
                && !d.ends_with('.')
                && !e.contains(char::is_whitespace)
        }
        None => false,
    }
}

/// The form of an e-mail used to compare two of them: trimmed and in lower case.
pub fn email_chave(e: &str) -> String {
    e.trim().to_lowercase()
}

/// The student list as CSV (`;`), the format [`importar_alunos`] reads.
pub fn alunos_csv(alunos: &[Aluno]) -> String {
    let mut s = String::from("nome;registro;apelido;email\n");
    for a in alunos {
        s.push_str(&format!(
            "{};{};{};{}\n",
            a.nome, a.registro, a.apelido, a.email
        ));
    }
    s
}

/// One cell of the matrix: a student in a mission.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Celula {
    pub nota: f64,
    pub estrelas: u8,
    pub tentativas: u32,
    pub dicas: u8,
    pub resolvida: bool,
    /// The bets on the direction of the main measure, from one graded run to the next:
    /// how many were right, and how many were made.
    #[serde(default)]
    pub apostas_certas: u32,
    #[serde(default)]
    pub apostas: u32,
    /// How sure the student was of the predictions in the first run (1 to 3), and whether
    /// every prediction was right: a wrong one held with certainty deserves a talk.
    #[serde(default)]
    pub confianca: Option<u8>,
    #[serde(default)]
    pub previsao_certa: Option<bool>,
    /// The sample of the stopwatch in the attempt that counts, in a mission that grades
    /// it: its readings and how far its mean is from the true time (a fraction, with its
    /// sign; `None` without readings).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amostra: Option<(usize, Option<f64>)>,
}

impl Celula {
    /// The cell from the graded attempts of a mission, in order.
    pub fn de(resultados: &[(Tentativa, Resultado)], registro: Registro) -> Option<Celula> {
        let ultimo = resultados.last()?;
        let melhor = resultados
            .iter()
            .max_by(|a, b| a.1.nota.total_cmp(&b.1.nota))
            .expect("not empty");
        let conta = match registro {
            Registro::Melhor => melhor,
            Registro::Ultima => ultimo,
        };
        // The bets on the direction, from each graded run to the next.
        let (mut apostas, mut apostas_certas) = (0, 0);
        for par in resultados.windows(2) {
            let (Some(antes), Some(depois), Some(aposta)) =
                (principal(&par[0].1), principal(&par[1].1), par[1].0.aposta)
            else {
                continue;
            };
            apostas += 1;
            if aposta.certa(direcao(&antes.amostras, &depois.amostras, depois.objetivo)) {
                apostas_certas += 1;
            }
        }
        // The predictions lock in the first run: its confidence and its answers.
        let primeiro = &resultados[0];
        Some(Celula {
            nota: conta.1.nota,
            estrelas: conta.1.estrelas,
            tentativas: resultados.len() as u32,
            dicas: resultados.iter().map(|r| r.0.dicas).max().unwrap_or(0),
            resolvida: resultados.iter().any(|r| r.1.resolvida),
            apostas_certas,
            apostas,
            confianca: primeiro.0.confianca,
            previsao_certa: (!primeiro.1.previsoes.is_empty())
                .then(|| primeiro.1.previsoes.iter().all(|p| p.certa)),
            amostra: conta.1.amostra.as_ref().map(|a| (a.n, a.erro_da_media)),
        })
    }
}

/// A row of the matrix.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LinhaMatriz {
    pub aluno: Aluno,
    pub celulas: Vec<Option<Celula>>,
    /// Problems found in the delivery (broken chain, bad signature).
    pub avisos: Vec<String>,
}

impl LinhaMatriz {
    /// Mean grade over every mission (missing ones count as zero).
    pub fn media(&self) -> f64 {
        if self.celulas.is_empty() {
            return 0.0;
        }
        self.celulas
            .iter()
            .map(|c| c.as_ref().map_or(0.0, |c| c.nota))
            .sum::<f64>()
            / self.celulas.len() as f64
    }
}

/// Student by mission.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Matriz {
    pub missoes: Vec<String>,
    pub titulos: Vec<String>,
    pub linhas: Vec<LinhaMatriz>,
}

impl Matriz {
    /// Header and rows (grades with the decimal comma), for CSV and spreadsheets.
    pub fn tabela(&self) -> (Vec<String>, Vec<Vec<String>>) {
        let mut cab = vec!["registro".to_string(), "nome".into(), "apelido".into()];
        cab.extend(self.missoes.iter().cloned());
        cab.push("media".into());
        cab.push("avisos".into());
        let rows = self
            .linhas
            .iter()
            .map(|l| {
                let mut r = vec![
                    l.aluno.registro.clone(),
                    l.aluno.nome.clone(),
                    l.aluno.apelido.clone(),
                ];
                r.extend(
                    l.celulas
                        .iter()
                        .map(|c| c.as_ref().map_or_else(String::new, |c| fmt_num(c.nota, 1))),
                );
                r.push(fmt_num(l.media(), 1));
                r.push(l.avisos.join(" | "));
                r
            })
            .collect();
        (cab, rows)
    }

    /// The matrix as CSV with `;` (opens in spreadsheets set to Portuguese).
    pub fn csv(&self) -> String {
        let (cab, rows) = self.tabela();
        let esc = |s: &str| {
            if s.contains(';') || s.contains('"') || s.contains('\n') {
                format!("\"{}\"", s.replace('"', "\"\""))
            } else {
                s.to_string()
            }
        };
        let mut out = String::new();
        out.push_str(&cab.iter().map(|c| esc(c)).collect::<Vec<_>>().join(";"));
        out.push('\n');
        for r in rows {
            out.push_str(&r.iter().map(|c| esc(c)).collect::<Vec<_>>().join(";"));
            out.push('\n');
        }
        out
    }
}

/// A frequent mistake in a mission.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ErroComum {
    pub texto: String,
    /// Fraction of the students considered (0 to 1).
    pub fracao: f64,
}

/// The most frequent decisions among students who did not solve the mission (their last
/// attempt), and the predictions most often wrong among everyone.
pub fn erros_comuns(missao: &Missao, por_aluno: &[Vec<(Tentativa, Resultado)>]) -> Vec<ErroComum> {
    let mut out = Vec::new();
    let nao: Vec<&(Tentativa, Resultado)> = por_aluno
        .iter()
        .filter(|v| !v.iter().any(|r| r.1.resolvida))
        .filter_map(|v| v.last())
        .collect();
    if !nao.is_empty() {
        for a in &missao.alavancas {
            let mut conta: BTreeMap<String, usize> = BTreeMap::new();
            for (t, _) in &nao {
                let v = t.decisoes.get(a.id()).copied().unwrap_or(a.inicial());
                *conta.entry(a.descrever(v)).or_default() += 1;
            }
            if let Some((valor, n)) = conta.into_iter().max_by_key(|(_, n)| *n) {
                let f = n as f64 / nao.len() as f64;
                out.push(ErroComum {
                    texto: format!(
                        "{} % dos que não resolveram deixaram \"{}\" em {}",
                        (f * 100.0).round(),
                        a.rotulo(),
                        valor
                    ),
                    fracao: f,
                });
            }
        }
    }
    let todos: Vec<&(Tentativa, Resultado)> = por_aluno.iter().filter_map(|v| v.first()).collect();
    if !todos.is_empty() {
        for (i, p) in missao.previsao.iter().enumerate() {
            let erradas = todos
                .iter()
                .filter(|(_, r)| r.previsoes.get(i).is_some_and(|x| !x.certa))
                .count();
            if erradas > 0 {
                let f = erradas as f64 / todos.len() as f64;
                out.push(ErroComum {
                    texto: format!(
                        "{} % erraram a previsão \"{}\" na primeira tentativa",
                        (f * 100.0).round(),
                        p.pergunta()
                    ),
                    fracao: f,
                });
            }
        }
    }
    out.sort_by(|a, b| b.fracao.total_cmp(&a.fracao));
    out
}

#[cfg(test)]
mod testes_email {
    use super::*;

    #[test]
    fn lista_com_email_opcional() {
        let a =
            importar_alunos("nome;registro;email\nAna;ra1; Ana@Fabrica.com \nBia;ra2;\n").unwrap();
        assert_eq!(a[0].email, "Ana@Fabrica.com");
        assert_eq!(email_chave(&a[0].email), "ana@fabrica.com");
        assert!(a[1].email.is_empty());
        assert_eq!(importar_alunos(&alunos_csv(&a)).unwrap(), a);
        let e = importar_alunos("nome,registro,e-mail\nAna,ra1,ana-sem-arroba\n").unwrap_err();
        assert!(e[0].contains("e-mail"), "{e:?}");
        let antiga = importar_alunos("nome;registro;apelido\nAna;ra1;A\n").unwrap();
        assert!(antiga[0].email.is_empty());
    }
}
