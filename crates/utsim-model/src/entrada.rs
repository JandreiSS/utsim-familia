//! Quem entra primeiro numa esteira quando mais de um ramo espera (junção de esteiras).

use serde::{Deserialize, Serialize};
use utsim_core::EntryRule;

use crate::Model;

/// Regra de entrada de uma junção: escolhe o ramo quando a vaga abre e há mais de um item
/// esperando. Com um ramo só esperando, ele entra na hora, em qualquer regra.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntryOrder {
    /// A ordem das ligações: o primeiro ramo ligado passa sempre na frente.
    #[default]
    #[serde(alias = "Ligacao")]
    Connection,
    /// O item que espera há mais tempo.
    #[serde(alias = "MaisAntigo")]
    Oldest,
    /// Um de cada ramo por vez; o ramo sem item esperando perde a vez.
    #[serde(alias = "Alternada")]
    Alternate,
    /// Estes ramos, nesta ordem, na frente dos outros.
    #[serde(alias = "Prioridade")]
    Priority(Vec<String>),
}

impl EntryOrder {
    pub fn is_connection(&self) -> bool {
        *self == EntryOrder::Connection
    }

    /// Troca o nome de um ramo.
    pub fn rename(&mut self, from: &str, to: &str) {
        if let EntryOrder::Priority(names) = self {
            for n in names.iter_mut().filter(|n| *n == from) {
                *n = to.to_owned();
            }
        }
    }

    /// Tira um ramo da lista.
    pub fn remove(&mut self, name: &str) {
        if let EntryOrder::Priority(names) = self {
            names.retain(|n| n != name);
        }
    }
}

impl Model {
    /// Os objetos ligados na entrada de `name`, na ordem das ligações (a das portas).
    pub fn inputs_of(&self, name: &str) -> Vec<&str> {
        self.connections
            .iter()
            .filter(|(_, to)| to == name)
            .map(|(from, _)| from.as_str())
            .collect()
    }

    /// A regra do motor: os nomes viram portas de entrada. Um nome sem ligação não conta.
    pub(crate) fn entry_rule(&self, name: &str, entry: &EntryOrder) -> EntryRule {
        match entry {
            EntryOrder::Connection => EntryRule::Connection,
            EntryOrder::Oldest => EntryRule::Oldest,
            EntryOrder::Alternate => EntryRule::Alternate,
            EntryOrder::Priority(names) => {
                let inputs = self.inputs_of(name);
                EntryRule::Priority(
                    names
                        .iter()
                        .filter_map(|n| inputs.iter().position(|i| i == n))
                        .collect(),
                )
            }
        }
    }

    /// Ramos com prioridade que não estão ligados na esteira.
    pub(crate) fn entry_warnings(&self, out: &mut Vec<String>) {
        for o in &self.objects {
            let crate::ObjectKind::Conveyor {
                entry: EntryOrder::Priority(names),
                ..
            } = &o.kind
            else {
                continue;
            };
            let inputs = self.inputs_of(&o.name);
            for n in names.iter().filter(|n| !inputs.contains(&n.as_str())) {
                out.push(format!(
                    "{}: '{n}' tem prioridade de entrada, mas não está ligado nela; ligue {n} → {} ou tire-o de entry",
                    o.name, o.name
                ));
            }
        }
    }
}
