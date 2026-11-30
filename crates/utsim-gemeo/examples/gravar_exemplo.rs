//! Grava uma sessão de exemplo do gêmeo sem fábrica e sem rede: um modelo faz o papel da
//! planta (`utsim_gemeo::synthetic`) e é lido pelo mapeamento de um `.gemeo.ron`.
//!
//! ```text
//! cargo run -p utsim-gemeo --example gravar_exemplo -- planta.ron linha.gemeo.ron gravacoes \
//!     [--ate 3600] [--dt 4] [--replicacao 1000] [--inicio-ms 1793001600000]
//! ```
//!
//! Cria `gravacoes/sessao-AAAAMMDD-HHMMSS/` com `sessao.json` e um arquivo de observações.
//! O cabeçalho guarda o texto do `.gemeo.ron` e o hash do modelo que ele aponta, como o
//! `utsim gemeo --gravar` faz. O relógio é o do argumento, não o do computador: a mesma
//! chamada grava sempre os mesmos arquivos.

use std::path::{Path, PathBuf};

use utsim_gemeo::config::Mapping;
use utsim_gemeo::record::{SessionHeader, date_time, day_stamp, write_session};
use utsim_gemeo::{model_hash, synthetic};
use utsim_model::Model;

fn opcao(args: &[String], nome: &str, padrao: f64) -> Result<f64, String> {
    match args.iter().position(|a| a == nome) {
        Some(i) => args
            .get(i + 1)
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| format!("{nome} pede um número")),
        None => Ok(padrao),
    }
}

fn rodar(args: &[String]) -> Result<PathBuf, String> {
    let [planta, config, pasta, ..] = args else {
        return Err(
            "uso: gravar_exemplo <planta.ron> <arquivo.gemeo.ron> <pasta> [--ate T] [--dt D] \
             [--replicacao N] [--inicio-ms MS]"
                .into(),
        );
    };
    let ate = opcao(args, "--ate", 3600.0)?;
    let dt = opcao(args, "--dt", 1.0)?;
    let replicacao = opcao(args, "--replicacao", 1000.0)? as u32;
    let inicio_ms = opcao(args, "--inicio-ms", 1_793_001_600_000.0)? as u64;

    let ler = |c: &Path| std::fs::read_to_string(c).map_err(|e| format!("{}: {e}", c.display()));
    let texto_config = ler(Path::new(config))?;
    let mapeamento = Mapping::parse(&texto_config).map_err(|e| e.to_string())?;
    let caminho_planta = Path::new(planta);
    let fabrica = Model::parse_in(&ler(caminho_planta)?, caminho_planta.parent())
        .map_err(|e| format!("{planta}: {e}"))?;
    let linhas = synthetic::record(&fabrica, &mapeamento, replicacao, ate, dt, inicio_ms)
        .map_err(|e| e.to_string())?;
    // O hash é o do modelo do gêmeo (o que o mapeamento aponta), não o da planta.
    let modelo = mapeamento.model_path(Path::new(config));
    let cabecalho = SessionHeader {
        formato: 1,
        inicio_ms,
        config: texto_config,
        modelo: mapeamento.model.clone(),
        hash_modelo: ler(&modelo).map(|t| model_hash(&t)).unwrap_or_default(),
        anonimizado: true,
        retencao_dias: 30,
    };
    let quando = date_time(inicio_ms);
    let nome = format!(
        "sessao-{}-{}",
        day_stamp(inicio_ms),
        quando[11..].replace(':', "")
    );
    let sessao = write_session(
        Path::new(pasta),
        &nome,
        &cabecalho,
        &day_stamp(inicio_ms),
        &linhas,
    )
    .map_err(|e| e.to_string())?;
    println!("{} linhas em {}", linhas.len(), sessao.display());
    Ok(sessao)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = rodar(&args) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
