//! The measuring instruments UTSim Qualidade registers in the unit folder (collection
//! [`COLECAO`]): the last calibration and its interval, how long an MSA study is valid, and
//! the MSA studies of the Ferramentas that name the instrument (by its code, without case or
//! surrounding spaces). Per instrument, the next calibration, the latest MSA with its verdict
//! and until when it is valid. The texts of the screen stay in the app.

use serde::{Deserialize, Serialize};
use utsim_estudo::calculo::calcular;
use utsim_estudo::{Estudo, Ferramenta};
use utsim_ferramentas::relatorios::Tone;

use crate::datas::{dias_de_data, somar_dias};

/// Collection of the instruments.
pub const COLECAO: &str = "instrumentos";

/// Days before a due date when the warning starts.
pub const AVISO_DIAS: i64 = 30;

fn ano() -> u32 {
    365
}

/// A measuring instrument.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Instrumento {
    #[serde(default)]
    pub id: String,
    /// The code (or name) the MSA studies use.
    pub codigo: String,
    #[serde(default)]
    pub descricao: String,
    /// The work station where it is (id in the unit), if any.
    #[serde(default)]
    pub posto: String,
    /// The last calibration (`AAAA-MM-DD`).
    #[serde(default)]
    pub calibrado_em: String,
    /// Every how many days to calibrate.
    #[serde(default = "ano")]
    pub intervalo_calibracao: u32,
    /// For how many days an MSA study is valid.
    #[serde(default = "ano")]
    pub validade_msa: u32,
}

impl Default for Instrumento {
    fn default() -> Self {
        Instrumento {
            id: String::new(),
            codigo: String::new(),
            descricao: String::new(),
            posto: String::new(),
            calibrado_em: String::new(),
            intervalo_calibracao: ano(),
            validade_msa: ano(),
        }
    }
}

/// An MSA study of an instrument.
#[derive(Clone, Debug, PartialEq)]
pub struct Msa {
    /// The study's id in the Ferramentas.
    pub estudo: String,
    /// The id of the MSA application in the study.
    pub aplicacao: String,
    pub titulo: String,
    pub ferramenta: Ferramenta,
    pub instrumento: String,
    /// `AAAA-MM-DD`.
    pub data: String,
    /// The study's verdict: `Ok` passed, `Warn` conditional, `Danger` failed.
    pub veredito: Option<Tone>,
}

/// The code as a key: trimmed and without case.
pub fn chave(codigo: &str) -> String {
    codigo.trim().to_lowercase()
}

/// The MSA studies that name an instrument, among all the unit's studies (with the
/// verdict, computed).
pub fn msas_dos_estudos(estudos: &[Estudo]) -> Vec<Msa> {
    let mut v = Vec::new();
    for e in estudos {
        for a in e.aplicacoes.iter().filter(|a| a.ferramenta.e_msa()) {
            let p = &a.parametros;
            if p.instrumento.trim().is_empty() {
                continue;
            }
            v.push(Msa {
                estudo: e.id.clone(),
                aplicacao: a.id.clone(),
                titulo: if a.titulo.trim().is_empty() {
                    e.titulo.clone()
                } else {
                    format!("{}: {}", e.titulo, a.titulo)
                },
                ferramenta: a.ferramenta,
                instrumento: p.instrumento.trim().to_string(),
                data: p.data_msa.trim().to_string(),
                veredito: calcular(a, &e.assunto.problema).veredito(),
            });
        }
    }
    v
}

/// How far a due date is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prazo {
    /// Overdue for so many days.
    Vencido(i64),
    VenceHoje,
    /// Due in so many days.
    Vence(i64),
    SemData,
}

impl Prazo {
    /// How `vencimento` (`AAAA-MM-DD`) stands on `hoje`.
    pub fn de(vencimento: &str, hoje: &str) -> Prazo {
        match (dias_de_data(vencimento.trim()), dias_de_data(hoje)) {
            (Some(v), Some(h)) if v < h => Prazo::Vencido(h - v),
            (Some(v), Some(h)) if v == h => Prazo::VenceHoje,
            (Some(v), Some(h)) => Prazo::Vence(v - h),
            _ => Prazo::SemData,
        }
    }

    pub fn vencido(self) -> bool {
        matches!(self, Prazo::Vencido(_))
    }

    /// Due today or in the next [`AVISO_DIAS`] days.
    pub fn a_vencer(self) -> bool {
        matches!(self, Prazo::VenceHoje) || matches!(self, Prazo::Vence(n) if n <= AVISO_DIAS)
    }
}

/// An instrument on the screen: the register (if any) and its latest MSA study.
#[derive(Clone, Debug, PartialEq)]
pub struct Linha {
    pub instrumento: Instrumento,
    /// It is in the register (otherwise it only appeared in an MSA study).
    pub cadastrado: bool,
    pub ultimo_msa: Option<Msa>,
    /// Next calibration (`AAAA-MM-DD`, empty without a calibration recorded).
    pub calibrar_ate: String,
    /// Until when the latest MSA is valid (empty without an MSA with date).
    pub msa_ate: String,
}

impl Linha {
    pub fn calibracao(&self, hoje: &str) -> Prazo {
        Prazo::de(&self.calibrar_ate, hoje)
    }

    pub fn msa(&self, hoje: &str) -> Prazo {
        Prazo::de(&self.msa_ate, hoje)
    }

    /// The latest MSA failed the instrument.
    pub fn reprovado(&self) -> bool {
        self.ultimo_msa
            .as_ref()
            .is_some_and(|m| m.veredito == Some(Tone::Danger))
    }

    /// Asks for action: calibration or MSA overdue, or the MSA failed.
    pub fn alerta(&self, hoje: &str) -> bool {
        self.calibracao(hoje).vencido() || self.msa(hoje).vencido() || self.reprovado()
    }

    /// Due in the next days (without being overdue).
    pub fn a_vencer(&self, hoje: &str) -> bool {
        !self.alerta(hoje) && (self.calibracao(hoje).a_vencer() || self.msa(hoje).a_vencer())
    }
}

/// The instruments of the register and the ones that only appear in MSA studies, by code,
/// each with its latest MSA (the one of the most recent date).
pub fn linhas(cadastro: &[Instrumento], msas: &[Msa]) -> Vec<Linha> {
    let mut v: Vec<Linha> = cadastro
        .iter()
        .map(|i| Linha {
            instrumento: i.clone(),
            cadastrado: true,
            ultimo_msa: None,
            calibrar_ate: String::new(),
            msa_ate: String::new(),
        })
        .collect();
    for m in msas {
        if !v
            .iter()
            .any(|l| chave(&l.instrumento.codigo) == chave(&m.instrumento))
        {
            v.push(Linha {
                instrumento: Instrumento {
                    codigo: m.instrumento.clone(),
                    ..Instrumento::default()
                },
                cadastrado: false,
                ultimo_msa: None,
                calibrar_ate: String::new(),
                msa_ate: String::new(),
            });
        }
    }
    for l in &mut v {
        let k = chave(&l.instrumento.codigo);
        l.ultimo_msa = msas
            .iter()
            .filter(|m| chave(&m.instrumento) == k)
            .max_by(|a, b| a.data.cmp(&b.data))
            .cloned();
        l.calibrar_ate = somar_dias(
            &l.instrumento.calibrado_em,
            l.instrumento.intervalo_calibracao,
        );
        l.msa_ate = l
            .ultimo_msa
            .as_ref()
            .map(|m| somar_dias(&m.data, l.instrumento.validade_msa))
            .unwrap_or_default();
    }
    v.sort_by_key(|l| chave(&l.instrumento.codigo));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msa(instrumento: &str, data: &str, veredito: Option<Tone>) -> Msa {
        Msa {
            estudo: "e".into(),
            aplicacao: "a".into(),
            titulo: "MSA".into(),
            ferramenta: Ferramenta::Msa,
            instrumento: instrumento.into(),
            data: data.into(),
            veredito,
        }
    }

    #[test]
    fn register_and_msa_studies_by_code() {
        let cadastro = [Instrumento {
            codigo: "MIC-01".into(),
            calibrado_em: "2026-01-10".into(),
            intervalo_calibracao: 330,
            validade_msa: 180,
            ..Instrumento::default()
        }];
        let msas = [
            msa(" mic-01 ", "2026-06-01", Some(Tone::Ok)),
            msa("MIC-01", "2026-09-01", Some(Tone::Danger)),
            msa("PAQ-02", "2026-11-01", None),
        ];
        let v = linhas(&cadastro, &msas);
        assert_eq!(v.len(), 2);
        let m = &v[0];
        assert!(m.cadastrado);
        assert_eq!(m.calibrar_ate, "2026-12-06");
        assert_eq!(m.ultimo_msa.as_ref().unwrap().data, "2026-09-01");
        assert_eq!(m.msa_ate, "2027-02-28");
        assert!(m.reprovado() && m.alerta("2026-12-04"));
        assert_eq!(m.calibracao("2026-12-04"), Prazo::Vence(2));
        let p = &v[1];
        assert!(!p.cadastrado);
        assert_eq!(p.instrumento.codigo, "PAQ-02");
        assert_eq!(p.calibrar_ate, "");
        assert_eq!(p.msa("2026-12-04"), Prazo::Vence(332));
        assert!(!p.a_vencer("2026-12-04"));
        assert!(Prazo::de("2026-12-01", "2026-12-04").vencido());
        assert!(Prazo::de("2027-01-03", "2026-12-04").a_vencer());
    }
}
