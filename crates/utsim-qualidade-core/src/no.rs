//! What the unit folder has about a node of a model: the work stations linked to it, the
//! control-plan lines, the frozen limits, the non-conformities and the open 8Ds.
//!
//! A node reaches the unit through the stations linked to it (the station names the model
//! and the object) and through its measured characteristics in the model. A station is the
//! node's when it points to the node and to this model (or names no model); a control-plan
//! line, when it is of one of its stations or of one of its characteristics; frozen limits,
//! when they name the node (and this model, when they name one) or, without node, one of its
//! characteristics; an NC, when it names the node or one of its stations; an 8D, when it is
//! still open and is of one of its stations or came from one of its NCs.

use std::path::{Path, PathBuf};

use utsim_posto::{Posto, Unidade};

use crate::coleta::{LIMITES, LimitesCongelados};
use crate::nc::{self, NaoConformidade};
use crate::oito_d::{self, OitoD};
use crate::planos::{CONTROLE, LinhaControle};

/// What the unit has about a node.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NoNaUnidade {
    pub no: String,
    /// The stations linked to the node, by name.
    pub postos: Vec<Posto>,
    pub controle: Vec<LinhaControle>,
    pub limites: Vec<LimitesCongelados>,
    /// Newest first ([`nc::ordenar`]), open and closed.
    pub ncs: Vec<NaoConformidade>,
    /// The open 8Ds, oldest first.
    pub oito_d: Vec<OitoD>,
}

impl NoNaUnidade {
    /// The ids of the node's stations.
    pub fn ids(&self) -> Vec<&str> {
        self.postos.iter().map(|p| p.id.as_str()).collect()
    }

    /// The node's open NCs.
    pub fn ncs_abertas(&self) -> impl Iterator<Item = &NaoConformidade> {
        self.ncs.iter().filter(|n| n.aberta())
    }
}

/// A path for comparing: absolute when it exists, with `/`, without the long-path prefix and,
/// on Windows, without case.
fn normalizado(p: &Path) -> String {
    let p = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let t = p.display().to_string().replace('\\', "/");
    let t = t.strip_prefix("//?/").unwrap_or(&t).to_string();
    if cfg!(windows) { t.to_lowercase() } else { t }
}

/// The model a record names (`registro`, relative to the unit or absolute) is the open one
/// (`aberto`). A record without model, or no open model, counts as the same.
pub fn mesmo_modelo(u: &Unidade, registro: Option<&str>, aberto: Option<&Path>) -> bool {
    match (registro.map(str::trim), aberto) {
        (None | Some(""), _) | (_, None) => true,
        (Some(m), Some(a)) => {
            let a: PathBuf = if a.is_absolute() {
                a.to_path_buf()
            } else {
                u.raiz().join(a)
            };
            normalizado(&u.caminho_modelo(m)) == normalizado(&a)
        }
    }
}

/// The station is node `no`'s in the open model.
pub fn posto_do_no(u: &Unidade, p: &Posto, no: &str, aberto: Option<&Path>) -> bool {
    !no.is_empty()
        && p.objeto.as_deref() == Some(no)
        && mesmo_modelo(u, p.modelo.as_deref(), aberto)
}

/// What the open unit `u` has about node `no` of the model at `aberto` (`None`: the model
/// was not saved yet). `caracteristicas`: the node's measured characteristics in the model.
pub fn do_no(
    u: &Unidade,
    aberto: Option<&Path>,
    no: &str,
    caracteristicas: &[String],
) -> NoNaUnidade {
    let mut r = NoNaUnidade {
        no: no.to_string(),
        ..NoNaUnidade::default()
    };
    if no.is_empty() {
        return r;
    }
    r.postos = u
        .postos()
        .into_iter()
        .filter(|p| posto_do_no(u, p, no, aberto))
        .collect();
    let ids: Vec<String> = r.postos.iter().map(|p| p.id.clone()).collect();
    let do_posto = |id: &str| ids.iter().any(|x| x == id);
    let e = u.estado();
    r.controle = e
        .lista::<LinhaControle>(CONTROLE)
        .into_iter()
        .filter(|l| do_posto(&l.posto) || caracteristicas.contains(&l.caracteristica))
        .collect();
    r.limites = e
        .lista::<LimitesCongelados>(LIMITES)
        .into_iter()
        .filter(|l| {
            if l.objeto.is_empty() {
                caracteristicas.contains(&l.caracteristica)
            } else {
                l.objeto == no && mesmo_modelo(u, Some(&l.modelo), aberto)
            }
        })
        .collect();
    r.ncs = e
        .lista::<NaoConformidade>(nc::COLECAO)
        .into_iter()
        .filter(|n| n.objeto == no || do_posto(&n.posto))
        .collect();
    nc::ordenar(&mut r.ncs);
    let das_ncs: Vec<&str> = r.ncs.iter().filter_map(|n| n.oito_d.as_deref()).collect();
    r.oito_d = e
        .lista::<OitoD>(oito_d::COLECAO)
        .into_iter()
        .filter(|d| d.encerrado_em.is_empty())
        .filter(|d| do_posto(&d.posto) || das_ncs.contains(&d.id.as_str()))
        .collect();
    r.oito_d
        .sort_by(|a, b| a.aberto_em.cmp(&b.aberto_em).then(a.id.cmp(&b.id)));
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oito_d::Tarefa;
    use utsim_quality::Limits;

    #[test]
    fn what_the_unit_has_about_a_node() {
        let dir = tempfile::tempdir().unwrap();
        let mut u = Unidade::criar(dir.path(), "Fábrica", "Ana").unwrap();
        let modelo = dir.path().join("modelos").join("linha.ron");
        let torno = u
            .gravar_posto(&Posto {
                nome: "Torno".into(),
                modelo: Some("modelos/linha.ron".into()),
                objeto: Some("Usinagem".into()),
                ..Posto::default()
            })
            .unwrap();
        // Same node in another model: not this node's.
        let outro = u
            .gravar_posto(&Posto {
                nome: "Outro".into(),
                modelo: Some("modelos/outra.ron".into()),
                objeto: Some("Usinagem".into()),
                ..Posto::default()
            })
            .unwrap();
        for (posto, car) in [
            (&torno, "Diâmetro"),
            (&outro, "Furo"),
            (&String::new(), "Rugosidade"),
        ] {
            u.gravar(
                CONTROLE,
                "",
                &LinhaControle {
                    posto: posto.clone(),
                    caracteristica: car.into(),
                    ..LinhaControle::default()
                },
            )
            .unwrap();
        }
        let lim = |car: &str, objeto: &str, modelo: &str| LimitesCongelados {
            id: String::new(),
            caracteristica: car.into(),
            dados: String::new(),
            hash: String::new(),
            congelado_em: String::new(),
            limites: Limits::Fixed {
                center: 0.0,
                lcl: -1.0,
                ucl: 1.0,
            },
            modelo: modelo.into(),
            objeto: objeto.into(),
        };
        for (i, l) in [
            lim("Diâmetro", "Usinagem", "modelos/linha.ron"),
            lim("Diâmetro", "Usinagem", "modelos/outra.ron"),
            lim("Rugosidade", "", ""),
            lim("Furo", "", ""),
        ]
        .iter()
        .enumerate()
        {
            u.gravar(LIMITES, &format!("l{i}"), l).unwrap();
        }
        let nc = |data: &str, posto: &str, objeto: &str, oito_d: Option<&str>| NaoConformidade {
            data: data.into(),
            posto: posto.into(),
            objeto: objeto.into(),
            defeito: "Rebarba".into(),
            oito_d: oito_d.map(str::to_owned),
            ..NaoConformidade::default()
        };
        for n in [
            nc("2026-12-01", &torno, "", None),
            nc("2026-12-03", "", "Usinagem", Some("d2")),
            nc("2026-12-02", &outro, "", None),
        ] {
            u.gravar(nc::COLECAO, "", &n).unwrap();
        }
        for (id, posto, encerrado) in [
            ("d1", torno.as_str(), ""),
            ("d2", "", ""),
            ("d3", torno.as_str(), "2026-12-01"),
        ] {
            u.gravar(
                oito_d::COLECAO,
                id,
                &OitoD {
                    id: id.into(),
                    titulo: id.into(),
                    posto: posto.into(),
                    aberto_em: format!("2026-11-0{}", &id[1..]),
                    contencao: vec![Tarefa::default()],
                    encerrado_em: encerrado.into(),
                    ..OitoD::default()
                },
            )
            .unwrap();
        }
        let r = do_no(&u, Some(&modelo), "Usinagem", &["Rugosidade".to_string()]);
        assert_eq!(r.postos.len(), 1);
        assert_eq!(r.postos[0].nome, "Torno");
        let cars: Vec<&str> = r
            .controle
            .iter()
            .map(|l| l.caracteristica.as_str())
            .collect();
        assert_eq!(cars.len(), 2);
        assert!(cars.contains(&"Diâmetro") && cars.contains(&"Rugosidade"));
        let lims: Vec<(&str, &str)> = r
            .limites
            .iter()
            .map(|l| (l.caracteristica.as_str(), l.modelo.as_str()))
            .collect();
        assert_eq!(lims.len(), 2);
        assert!(lims.contains(&("Diâmetro", "modelos/linha.ron")));
        assert!(lims.contains(&("Rugosidade", "")));
        let datas: Vec<&str> = r.ncs.iter().map(|n| n.data.as_str()).collect();
        assert_eq!(datas, ["2026-12-03", "2026-12-01"]);
        let d: Vec<&str> = r.oito_d.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(d, ["d1", "d2"]);
        // No model open: every station of the node counts.
        assert_eq!(do_no(&u, None, "Usinagem", &[]).postos.len(), 2);
        assert!(do_no(&u, None, "", &[]).postos.is_empty());
    }
}
