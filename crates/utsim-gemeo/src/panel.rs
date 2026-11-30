//! The report of a running twin, as its local panel serves it (`/api/gemeo`) and as
//! `utsim gemeo reproduzir --json` writes it: the closed windows, what the model expects
//! of each KPI and the alerts. Only the fields an app reads are kept; the others are
//! skipped, and a field that is missing takes its default.
//!
//! Getting the JSON is not done here (this crate opens no connection): an app reads a
//! saved file, or asks the panel of this machine with
//! `utsim_quality::gemeo::fetch_local`, which refuses any host but `127.0.0.1`. The twin
//! is the only one that talks to the plant, and it only reads.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::shadow::WindowKpis;

/// What the model expects of one KPI in a window.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Expected {
    /// `ok`, `aviso` or `desvio`.
    pub nivel: String,
    pub simulado_media: f64,
    pub simulado_dp: f64,
    /// Simulated windows behind the mean and the standard deviation.
    pub n_simulado: usize,
}

/// An alert of the twin: the plant and the model drifted apart.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alert {
    pub janela: usize,
    /// Twin time at the end of the window.
    pub t: f64,
    pub kpi: String,
    pub objeto: String,
    /// `aviso` or `desvio`.
    pub nivel: String,
    /// `BH`, `CUSUM` or `EWMA`.
    pub teste: String,
    /// `acima` or `abaixo` of the model.
    pub sentido: String,
    pub real: f64,
    pub simulado_media: f64,
    pub simulado_dp: f64,
    pub p: f64,
    pub z: f64,
    pub mensagem: String,
}

/// The report of a twin.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
    pub modelo: String,
    pub modo: String,
    /// Twin time reached.
    pub tempo: f64,
    /// Length of the windows.
    pub janela: f64,
    /// The closed windows, in order.
    pub janelas: Vec<WindowKpis>,
    pub kpis: BTreeMap<String, Expected>,
    pub alertas: Vec<Alert>,
    pub recebidas: u64,
    pub nao_mapeadas: u64,
    pub replicacoes_simuladas: u32,
}

impl Report {
    /// Reads the JSON of the panel. [`Error::Panel`] when it is not JSON or has neither
    /// `janelas` nor `kpis` (another page answered).
    pub fn parse(json: &str) -> Result<Report, Error> {
        let v: serde_json::Value =
            serde_json::from_str(json).map_err(|e| Error::Panel(e.to_string()))?;
        if v.get("janelas").is_none() && v.get("kpis").is_none() {
            return Err(Error::Panel("faltam janelas e kpis".into()));
        }
        let mut r: Report = serde_json::from_value(v).map_err(|e| Error::Panel(e.to_string()))?;
        r.janelas.sort_by_key(|w| w.index);
        Ok(r)
    }

    /// The windows after window index `last` (all of them for `None`): what is new since
    /// the previous reading.
    pub fn windows_after(&self, last: Option<usize>) -> &[WindowKpis] {
        let from = match last {
            Some(i) => self.janelas.partition_point(|w| w.index <= i),
            None => 0,
        };
        &self.janelas[from..]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"{"modelo":"linha","modo":"sombra","tempo":1000.0,"janela":200.0,
        "janelas":[
            {"index":1,"start":600.0,"end":800.0,"values":{"maquina.vazao":211.0}},
            {"index":0,"start":400.0,"end":600.0,"values":{"maquina.vazao":198.0,"fila.wip":0.9}}],
        "kpis":{"maquina.vazao":{"nivel":"desvio","n_janelas":2,"ultimo_real":211.0,
            "simulado_media":200.1,"simulado_dp":14.2,"n_simulado":1960,"cusum_alta":0.0,
            "cusum_baixa":0.0,"ewma":0.1,"z":[-0.1,0.7]}},
        "alertas":[{"janela":1,"t":800.0,"kpi":"maquina.vazao","objeto":"maquina",
            "nivel":"desvio","teste":"CUSUM","sentido":"acima","real":211.0,
            "simulado_media":200.1,"simulado_dp":14.2,"p":0.4,"z":0.7,"mensagem":"acima"}],
        "limites":{"m":4},"testes":8,"objetos":{},"regras":[],"recebidas":5000,
        "nao_mapeadas":3,"tags_nao_mapeados":{},"replicacoes_simuladas":20,
        "janelas_por_replicacao":98}"#;

    #[test]
    fn reads_the_report_and_gives_the_new_windows() {
        let r = Report::parse(JSON).unwrap();
        assert_eq!(
            (r.modelo.as_str(), r.janela, r.tempo),
            ("linha", 200.0, 1000.0)
        );
        assert_eq!(r.janelas[0].index, 0, "em ordem");
        assert_eq!(r.janelas[1].values["maquina.vazao"], 211.0);
        let e = &r.kpis["maquina.vazao"];
        assert_eq!((e.simulado_media, e.n_simulado), (200.1, 1960));
        assert_eq!(e.nivel, "desvio");
        assert_eq!(r.alertas[0].teste, "CUSUM");
        assert_eq!((r.recebidas, r.nao_mapeadas), (5000, 3));
        assert_eq!(r.windows_after(None).len(), 2);
        assert_eq!(r.windows_after(Some(0))[0].index, 1);
        assert!(r.windows_after(Some(1)).is_empty());
        // A report with only the windows, and what is not a report.
        let small = Report::parse(r#"{"janelas":[]}"#).unwrap();
        assert!(small.kpis.is_empty());
        assert!(matches!(Report::parse(r#"{"x":1}"#), Err(Error::Panel(_))));
        assert!(matches!(Report::parse("<html>"), Err(Error::Panel(_))));
    }
}
