//! Operations and the state they build. Pure: no file access.

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What an operation does to one record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Acao {
    /// Writes the whole record (creates or replaces it).
    Gravar(Value),
    /// Removes the record.
    Remover,
}

/// One change, written once and never edited.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Operacao {
    /// Random id (hex), also the tie-breaker of the order.
    pub id: String,
    pub autor: String,
    /// Milliseconds since 1970 on the author's computer.
    pub instante_ms: i64,
    /// Counter of the author's operations in this session (orders two operations of the
    /// same millisecond).
    pub seq: u64,
    /// Collection (`postos`, `perigos`...) and record id.
    pub colecao: String,
    pub registro: String,
    pub acao: Acao,
}

impl Operacao {
    /// The fixed order of replay.
    pub fn chave(&self) -> (i64, &str, u64, &str) {
        (self.instante_ms, &self.autor, self.seq, &self.id)
    }
}

/// Every record, by collection and id, with the key of the operation that wrote it last.
#[derive(Clone, Debug, Default)]
pub struct Estado {
    colecoes: BTreeMap<String, BTreeMap<String, (Value, String)>>,
    /// Ids of the operations applied.
    pub aplicadas: usize,
    /// The version of each collection ([`Estado::versao`]).
    versoes: BTreeMap<String, u64>,
}

/// Two states are equal when they hold the same records (the versions do not count).
impl PartialEq for Estado {
    fn eq(&self, other: &Self) -> bool {
        self.colecoes == other.colecoes && self.aplicadas == other.aplicadas
    }
}

/// The source of collection versions: one counter for the whole process, so a version is
/// never given twice, not even by a state replayed from scratch.
static PROXIMA_VERSAO: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Estado {
    /// Replays `ops` in the fixed order (the input order does not matter).
    pub fn reproduzir<'a>(ops: impl IntoIterator<Item = &'a Operacao>) -> Estado {
        let mut v: Vec<&Operacao> = ops.into_iter().collect();
        v.sort_by(|a, b| a.chave().cmp(&b.chave()));
        v.dedup_by(|a, b| a.id == b.id);
        let mut e = Estado::default();
        for op in v {
            e.aplicar(op);
        }
        e
    }

    /// Applies one operation on top (it must come after every one applied so far).
    pub(crate) fn aplicar(&mut self, op: &Operacao) {
        let n = PROXIMA_VERSAO.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.versoes.insert(op.colecao.clone(), n);
        let col = self.colecoes.entry(op.colecao.clone()).or_default();
        match &op.acao {
            Acao::Gravar(v) => {
                col.insert(op.registro.clone(), (v.clone(), op.autor.clone()));
            }
            Acao::Remover => {
                col.remove(&op.registro);
            }
        }
        self.aplicadas += 1;
    }

    /// Raw records of a collection, by id.
    pub fn brutos(&self, colecao: &str) -> impl Iterator<Item = (&String, &Value)> {
        self.colecoes
            .get(colecao)
            .into_iter()
            .flat_map(|c| c.iter().map(|(k, (v, _))| (k, v)))
    }

    /// Records of a collection read as `T`, in id order. Records that do not read (a newer
    /// version of the app wrote them) are skipped. Read straight from the stored value, without
    /// copying it first (the screens read their lists on every frame).
    pub fn lista<T: DeserializeOwned>(&self, colecao: &str) -> Vec<T> {
        self.brutos(colecao)
            .filter_map(|(_, v)| T::deserialize(v).ok())
            .collect()
    }

    pub fn um<T: DeserializeOwned>(&self, colecao: &str, id: &str) -> Option<T> {
        let v = self.colecoes.get(colecao)?.get(id)?;
        T::deserialize(&v.0).ok()
    }

    /// The raw value of a record, if it exists.
    pub fn valor(&self, colecao: &str, id: &str) -> Option<&Value> {
        Some(&self.colecoes.get(colecao)?.get(id)?.0)
    }

    /// Who wrote the record last.
    pub fn autor(&self, colecao: &str, id: &str) -> Option<&str> {
        Some(self.colecoes.get(colecao)?.get(id)?.1.as_str())
    }

    pub fn conta(&self, colecao: &str) -> usize {
        self.colecoes.get(colecao).map_or(0, BTreeMap::len)
    }

    /// The version of a collection: it changes whenever an operation on the collection is
    /// applied (a write, a removal, an undo, another person's operation read from the folder)
    /// and never comes back to an earlier value, so a screen can keep what it computed from
    /// the collection until the version changes. 0 for a collection never written.
    pub fn versao(&self, colecao: &str) -> u64 {
        self.versoes.get(colecao).copied().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(id: &str, autor: &str, t: i64, reg: &str, acao: Acao) -> Operacao {
        Operacao {
            id: id.into(),
            autor: autor.into(),
            instante_ms: t,
            seq: 0,
            colecao: "postos".into(),
            registro: reg.into(),
            acao,
        }
    }

    #[test]
    fn a_collection_version_changes_with_its_operations_only() {
        let mut e = Estado::default();
        assert_eq!(e.versao("postos"), 0);
        e.aplicar(&op(
            "a",
            "ana",
            1,
            "p1",
            Acao::Gravar(serde_json::json!({"nome": "A"})),
        ));
        let v1 = e.versao("postos");
        assert!(v1 > 0);
        let mut outra = op("b", "ana", 2, "x", Acao::Gravar(serde_json::json!(1)));
        outra.colecao = "outra".into();
        e.aplicar(&outra);
        assert_eq!(e.versao("postos"), v1);
        e.aplicar(&op("c", "ana", 3, "p1", Acao::Remover));
        assert!(e.versao("postos") > v1);
        // Replayed from scratch: the same records, but new versions.
        let ops = [
            op(
                "a",
                "ana",
                1,
                "p1",
                Acao::Gravar(serde_json::json!({"nome": "A"})),
            ),
            op("c", "ana", 3, "p1", Acao::Remover),
        ];
        let r = Estado::reproduzir(ops.iter());
        assert!(r.versao("postos") > e.versao("postos"));
    }

    #[test]
    fn order_of_arrival_does_not_matter() {
        let a = op(
            "a",
            "ana",
            10,
            "p1",
            Acao::Gravar(serde_json::json!({"nome": "A"})),
        );
        let b = op(
            "b",
            "bia",
            20,
            "p1",
            Acao::Gravar(serde_json::json!({"nome": "B"})),
        );
        let c = op(
            "c",
            "ana",
            30,
            "p2",
            Acao::Gravar(serde_json::json!({"nome": "C"})),
        );
        let d = op("d", "bia", 40, "p2", Acao::Remover);
        let x = Estado::reproduzir([&a, &b, &c, &d]);
        let y = Estado::reproduzir([&d, &c, &b, &a, &b]);
        assert_eq!(x.colecoes, y.colecoes);
        assert_eq!(x.conta("postos"), 1);
        assert_eq!(x.autor("postos", "p1"), Some("bia"));
    }
}
