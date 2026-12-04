//! Quality engineering on top of the simulation (stage QS3 of
//! `docs/plano_qualidade_e_seguranca.md`): indicators of the quality blocks of a model
//! ([`simulado`]) and their self-contained HTML report ([`relatorio`]). Base of the
//! UTSim Qualidade app. What the app records in the unit folder and the simulator reads
//! back (non-conformities [`nc`], open actions [`acoes`], the control-plan measurements
//! [`coleta`], the instruments [`instrumentos`] and what a node has in the unit [`no`])
//! lives here too, so both read the same records with the same rules.

pub mod acoes;
pub mod amostragem;
pub mod cep;
pub mod coleta;
pub mod custos;
pub mod datas;
pub mod estudo;
pub mod instrumentos;
pub mod nc;
pub mod no;
pub mod oito_d;
pub mod planos;
pub mod relatorio;
pub mod seis_sigma;
pub mod simulado;
pub mod texto;

pub use simulado::{Indicadores, Medicao, RelatorioQualidade, Replicacao, rodar};
