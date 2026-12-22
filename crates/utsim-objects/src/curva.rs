//! Geometria das linhas desenhadas por nós: a quina de um nó do meio é arredondada por um
//! arco tangente aos dois trechos, com a altura em linha reta de nó a nó. É a mesma conta
//! das esteiras, dos caminhos no piso (`utsim_nav::path3d`, que a reexporta e explica as
//! regras) e das vias da rede ([`crate::network::EdgeDef::via`]).

use serde::{Deserialize, Serialize};

/// Ponto em planta `[x, y]` (m).
type Pt = [f64; 2];

/// Ponto 3D `[x, y, z]` (m), `z` para cima.
pub type P3 = [f64; 3];

/// Maior ângulo de um passo do arco amostrado (rad).
pub const ARC_STEP: f64 = std::f64::consts::PI / 90.0;

/// Um nó do trajeto.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PathNode {
    /// Posição (m). Numa esteira é relativa à posição do objeto; num corredor e numa via
    /// da rede, absoluta.
    pub at: P3,
    /// Raio da curva neste nó (m); ausente ou zero: quina viva. Só vale nos nós do meio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
}

impl PathNode {
    pub fn new(at: P3) -> Self {
        PathNode { at, radius: None }
    }

    pub fn curved(at: P3, radius: f64) -> Self {
        PathNode {
            at,
            radius: Some(radius),
        }
    }
}

/// Arco de concordância num nó do meio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fillet {
    /// Raio usado (m), depois de reduzido para caber.
    pub radius: f64,
    /// Quanto o arco gira (rad, sempre ≥ 0).
    pub angle: f64,
    /// Pontos de tangência no trecho que chega e no que sai (em planta).
    pub start: Pt,
    pub end: Pt,
    /// Centro do arco (em planta).
    pub center: Pt,
}

fn plan_dist(a: P3, b: P3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// Distância 3D.
pub fn dist3(a: P3, b: P3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Comprimento de uma polilinha 3D.
pub fn length3(points: &[P3]) -> f64 {
    points.windows(2).map(|w| dist3(w[0], w[1])).sum()
}

fn unit(a: P3, b: P3) -> Option<Pt> {
    let d = plan_dist(a, b);
    (d > 1e-9).then(|| [(b[0] - a[0]) / d, (b[1] - a[1]) / d])
}

/// Arco do nó `i` (do meio), se ele tem raio e o trajeto vira ali.
pub fn fillet(nodes: &[PathNode], i: usize) -> Option<Fillet> {
    if i == 0 || i + 1 >= nodes.len() {
        return None;
    }
    let r = nodes[i].radius.filter(|r| r.is_finite() && *r > 0.0)?;
    let (a, b, c) = (nodes[i - 1].at, nodes[i].at, nodes[i + 1].at);
    let u = unit(a, b)?;
    let v = unit(b, c)?;
    let cos = (u[0] * v[0] + u[1] * v[1]).clamp(-1.0, 1.0);
    let angle = cos.acos();
    // Straight on (nothing to round) or a U-turn (no arc fits).
    if angle < 1e-6 || angle > std::f64::consts::PI - 1e-6 {
        return None;
    }
    let half = (angle / 2.0).tan();
    let room = (plan_dist(a, b) / 2.0).min(plan_dist(b, c) / 2.0);
    let t = (r * half).min(room);
    let radius = t / half;
    let start = [b[0] - u[0] * t, b[1] - u[1] * t];
    let end = [b[0] + v[0] * t, b[1] + v[1] * t];
    let left = u[0] * v[1] - u[1] * v[0] > 0.0;
    let n = if left { [-u[1], u[0]] } else { [u[1], -u[0]] };
    let center = [start[0] + n[0] * radius, start[1] + n[1] * radius];
    Some(Fillet {
        radius,
        angle,
        start,
        end,
        center,
    })
}

/// Altura no ponto `p` (em planta) do trecho reto `a`–`b`, pela distância em planta.
fn z_on(a: P3, b: P3, p: Pt) -> f64 {
    let total = plan_dist(a, b);
    if total <= 1e-12 {
        return b[2];
    }
    let s = ((p[0] - a[0]).powi(2) + (p[1] - a[1]).powi(2)).sqrt() / total;
    a[2] + (b[2] - a[2]) * s.clamp(0.0, 1.0)
}

/// A linha real do trajeto: os nós com as curvas amostradas, em 3D.
pub fn sample(nodes: &[PathNode]) -> Vec<P3> {
    let mut out: Vec<P3> = Vec::with_capacity(nodes.len());
    for (i, n) in nodes.iter().enumerate() {
        match fillet(nodes, i) {
            None => out.push(n.at),
            Some(f) => {
                let (a, b, c) = (nodes[i - 1].at, n.at, nodes[i + 1].at);
                let z0 = z_on(a, b, f.start);
                let z1 = z_on(c, b, f.end);
                let a0 = (f.start[1] - f.center[1]).atan2(f.start[0] - f.center[0]);
                let a1 = (f.end[1] - f.center[1]).atan2(f.end[0] - f.center[0]);
                let mut sweep = a1 - a0;
                // The short way round (the arc never turns more than the corner).
                while sweep > std::f64::consts::PI {
                    sweep -= std::f64::consts::TAU;
                }
                while sweep < -std::f64::consts::PI {
                    sweep += std::f64::consts::TAU;
                }
                let steps = ((sweep.abs() / ARC_STEP).ceil() as usize).max(1);
                for k in 0..=steps {
                    let s = k as f64 / steps as f64;
                    let ang = a0 + sweep * s;
                    out.push([
                        f.center[0] + f.radius * ang.cos(),
                        f.center[1] + f.radius * ang.sin(),
                        z0 + (z1 - z0) * s,
                    ]);
                }
            }
        }
    }
    out.dedup_by(|a, b| dist3(*a, *b) < 1e-12);
    out
}
