//! Running a mission: the variant of the student over the base model, then the decisions
//! of each scenario, all with the same seeds (common random numbers).

use std::collections::BTreeMap;

use utsim_model::experiment::{Scenario, apply_patches, run_scenarios};
use utsim_model::replay::Replay;
use utsim_model::{Model, ModelError};

use crate::missao::{Decisoes, Missao, Termo};
use crate::pacote::MissaoCarregada;
use crate::variante;

/// One scenario run: its decisions, their cost and every metric per replication.
#[derive(Clone, Debug, PartialEq)]
pub struct Cenario {
    pub decisoes: Decisoes,
    pub custo: f64,
    pub metricas: BTreeMap<String, Vec<f64>>,
}

/// The three scenarios a grade compares.
#[derive(Clone, Debug, PartialEq)]
pub struct Simulacao {
    /// The initial state.
    pub base: Cenario,
    /// The student's attempt.
    pub aluno: Cenario,
    /// The reference solution.
    pub referencia: Cenario,
    /// The mission's model, which the simulation data sets run on.
    pub modelo: Model,
    /// The true cycles of the observation of the student, in a mission that grades the
    /// sample timed with the stopwatch (empty in the others).
    pub ciclos: Vec<crate::cronometro::Ciclo>,
}

#[derive(Debug, thiserror::Error)]
pub enum ErroMotor {
    #[error("execução cancelada")]
    Cancelada,
    #[error("{0}")]
    Modelo(String),
    #[error("a métrica '{0}' não saiu da simulação")]
    MetricaAusente(String),
}

impl From<ModelError> for ErroMotor {
    fn from(e: ModelError) -> Self {
        match e {
            ModelError::Cancelled => ErroMotor::Cancelada,
            e => ErroMotor::Modelo(e.to_string()),
        }
    }
}

/// The base model of `aluno`: the variant applied and the mission's replications.
pub fn modelo_base(m: &MissaoCarregada, aluno: &str) -> Result<Model, ErroMotor> {
    let mut modelo = apply_patches(&m.modelo, &variante::ajustes(&m.missao, aluno))?;
    modelo.run.replications = m.missao.rodadas.replicacoes;
    Ok(modelo)
}

/// The model of an attempt (variant and decisions applied), e.g. to take it to UTSim.
pub fn modelo_da_tentativa(
    m: &MissaoCarregada,
    aluno: &str,
    decisoes: &Decisoes,
) -> Result<Model, ErroMotor> {
    let base = modelo_base(m, aluno)?;
    Ok(apply_patches(&base, &ajustes(m, decisoes))?)
}

/// The model keys of `decisoes`: the levers and the compiled pieces.
pub fn ajustes(m: &MissaoCarregada, decisoes: &Decisoes) -> BTreeMap<String, String> {
    let objetos: Vec<String> = m.modelo.objects.iter().map(|o| o.name.clone()).collect();
    m.missao.ajustes_completos(decisoes, &objetos)
}

/// Runs each set of decisions. `progresso(fração)` is called as replications finish;
/// returning `false` cancels.
pub fn rodar(
    m: &MissaoCarregada,
    aluno: &str,
    lista: &[Decisoes],
    progresso: &(dyn Fn(f32) -> bool + Sync),
) -> Result<Vec<Cenario>, ErroMotor> {
    let base = modelo_base(m, aluno)?;
    let scenarios: Vec<Scenario> = lista
        .iter()
        .enumerate()
        .map(|(i, d)| Scenario {
            name: format!("c{i}"),
            set: ajustes(m, d),
        })
        .collect();
    let total = (lista.len() as f32 * base.run.replications.max(1) as f32).max(1.0);
    let reps = base.run.replications;
    let res = run_scenarios(&base, &scenarios, &[], &|sc, done| {
        progresso((sc as f32 * reps as f32 + done as f32) / total)
    })?;
    Ok(res
        .into_iter()
        .zip(lista)
        .map(|(r, d)| {
            let d = m.missao.completar(d);
            Cenario {
                custo: m.missao.custo(&d),
                decisoes: d,
                metricas: r.per_replication,
            }
        })
        .collect())
}

/// The initial state, the attempt and the reference of `aluno`.
pub fn simular(
    m: &MissaoCarregada,
    aluno: &str,
    decisoes: &Decisoes,
    progresso: &(dyn Fn(f32) -> bool + Sync),
) -> Result<Simulacao, ErroMotor> {
    let lista = [
        m.missao.decisoes_iniciais(),
        m.missao.completar(decisoes),
        m.missao.completar(&m.missao.referencia),
    ];
    let mut v = rodar(m, aluno, &lista, progresso)?;
    let referencia = v.pop().expect("3");
    let aluno_cenario = v.pop().expect("2");
    let base = v.pop().expect("1");
    Ok(Simulacao {
        base,
        aluno: aluno_cenario,
        referencia,
        modelo: m.modelo.clone(),
        ciclos: ciclos_avaliados(m, aluno)?,
    })
}

/// The true cycles of the observation of `aluno`, in a mission that grades the sample of
/// the stopwatch (empty in the others, which do not need them for the grade).
pub fn ciclos_avaliados(
    m: &MissaoCarregada,
    aluno: &str,
) -> Result<Vec<crate::cronometro::Ciclo>, ErroMotor> {
    match m.missao.cronometro_avaliado() {
        Some(c) => Ok(crate::cronometro::ciclos(&observacao(m, aluno)?, &c.objeto)),
        None => Ok(Vec::new()),
    }
}

/// One replication of the attempt with its trace, for the 2D view.
pub fn replay(m: &MissaoCarregada, aluno: &str, decisoes: &Decisoes) -> Result<Replay, ErroMotor> {
    let mut modelo = modelo_da_tentativa(m, aluno, decisoes)?;
    let duracao = m
        .missao
        .animacao
        .duracao
        .unwrap_or(480.0)
        .min(modelo.run.stop_time);
    modelo.run.stop_time = duracao;
    modelo.run.warmup = 0.0;
    Ok(modelo.replay(0)?)
}

/// The observation of a mission with a stopwatch: replication 0 of the initial state of
/// `aluno`, with its trace, for as long as the stopwatch says (else as [`replay`]). The
/// true cycles the student times are in it (`crate::cronometro::ciclos`).
pub fn observacao(m: &MissaoCarregada, aluno: &str) -> Result<Replay, ErroMotor> {
    let mut modelo = modelo_da_tentativa(m, aluno, &m.missao.decisoes_iniciais())?;
    let duracao = m
        .missao
        .cronometro
        .as_ref()
        .and_then(|c| c.duracao)
        .or(m.missao.animacao.duracao)
        .unwrap_or(480.0)
        .min(modelo.run.stop_time);
    modelo.run.stop_time = duracao;
    modelo.run.warmup = 0.0;
    Ok(modelo.replay(0)?)
}

/// One day of factory: one whole replication of the attempt (the duration and the
/// warm-up of the mission), with its trace and its metrics. It is one of the replications
/// the grade uses: the metrics are those of [`rodar`] at the same index.
#[derive(Clone, Debug)]
pub struct Dia {
    /// The index of the replication (0 for the first day).
    pub dia: u32,
    pub replay: Replay,
    /// The scenario with this replication alone.
    pub cenario: Cenario,
}

impl Dia {
    /// The value of each measure of the mission in this day, in their order (`None` for
    /// one that the model did not give).
    pub fn valores(&self, missao: &Missao) -> Vec<Option<f64>> {
        missao
            .metricas
            .iter()
            .map(|mt| {
                valor_metrica(missao, mt, &self.cenario)
                    .ok()
                    .and_then(|v| v.first().copied())
                    .filter(|x| x.is_finite())
            })
            .collect()
    }
}

/// Runs day `dia` of the attempt of `aluno` (the live sample of the mission).
pub fn dia(
    m: &MissaoCarregada,
    aluno: &str,
    decisoes: &Decisoes,
    dia: u32,
) -> Result<Dia, ErroMotor> {
    let modelo = modelo_da_tentativa(m, aluno, decisoes)?;
    let replay = modelo.replay(dia)?;
    let d = m.missao.completar(decisoes);
    let metricas = replay
        .report
        .metrics()
        .into_iter()
        .map(|(k, v)| (k, vec![v]))
        .collect();
    Ok(Dia {
        dia,
        cenario: Cenario {
            custo: m.missao.custo(&d),
            decisoes: d,
            metricas,
        },
        replay,
    })
}

/// The value of measure `m` per replication: the sum of its terms, divided by the sum of
/// its `divisor` when it has one (a cost per piece, a rate).
pub fn valor_metrica(
    missao: &Missao,
    m: &crate::missao::Metrica,
    cenario: &Cenario,
) -> Result<Vec<f64>, ErroMotor> {
    let v = avaliar(missao, &m.valor, cenario)?;
    if m.divisor.is_empty() {
        return Ok(v);
    }
    let d = avaliar(missao, &m.divisor, cenario)?;
    Ok(v.iter()
        .zip(d)
        .map(|(a, b)| {
            if b.abs() > 1e-12 {
                a / b
            } else {
                f64::INFINITY
            }
        })
        .collect())
}

/// `termos` per replication of `cenario`.
pub fn avaliar(
    missao: &Missao,
    termos: &[Termo],
    cenario: &Cenario,
) -> Result<Vec<f64>, ErroMotor> {
    let n = cenario
        .metricas
        .values()
        .next()
        .map_or(missao.rodadas.replicacoes as usize, Vec::len);
    let mut out = vec![0.0; n];
    for t in termos {
        let col: Vec<f64> = match t.chave.as_str() {
            "const" => vec![1.0; n],
            "custo" => vec![cenario.custo; n],
            k if crate::pecas::e_termo(k) => {
                let v = crate::pecas::termo(missao, k, &cenario.decisoes)
                    .ok_or_else(|| ErroMotor::MetricaAusente(k.into()))?;
                vec![v; n]
            }
            k if k.starts_with("decisao.") => {
                let id = &k["decisao.".len()..];
                let a = missao
                    .alavanca(id)
                    .ok_or_else(|| ErroMotor::MetricaAusente(k.into()))?;
                let v = cenario.decisoes.get(id).copied().unwrap_or(a.inicial());
                vec![a.numero(v); n]
            }
            k => cenario
                .metricas
                .get(k)
                .cloned()
                .ok_or_else(|| ErroMotor::MetricaAusente(k.into()))?,
        };
        for (o, x) in out.iter_mut().zip(col) {
            *o += t.fator * x;
        }
    }
    Ok(out)
}
