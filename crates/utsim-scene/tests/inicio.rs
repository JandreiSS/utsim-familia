//! The scene of the start of a trace (`Scene::build_head`): a playback opens with it
//! before the whole trace is indexed, and the scene of the whole takes its place later.
//! For the time the start covers, both draw the same frames, and the fixed parts (the
//! layout, the rack sizes) are the same from the first frame.

use std::path::Path;

use utsim_model::Model;
use utsim_scene::compose::{Scene, SceneOptions, head, head_end};

fn example(name: &str) -> Model {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    Model::load(path.join(name)).unwrap()
}

#[test]
fn the_start_of_a_trace_draws_as_the_whole_until_it_ends() {
    for name in [
        "armazem.ron",
        "linha_com_esteiras.ron",
        "agvs.ron",
        "cd_recebimento_expedicao.ron",
        "celula_com_operadores.ron",
    ] {
        let model = example(name);
        let replay = model.replay(0).unwrap();
        let opts = SceneOptions {
            model: Some(&model),
            ..SceneOptions::default()
        };
        let whole = Scene::build(&replay, &opts);
        for part in [3, 2] {
            let n = replay.records.len() / part;
            let start = head(&replay, n);
            let early = Scene::build_head(&start, &replay, &opts);
            assert_eq!(
                early.static_scene(),
                whole.static_scene(),
                "{name}: the fixed parts"
            );
            assert_eq!(early.end, whole.end, "{name}: the length");
            let until = early.head_until(&replay, n);
            assert!(until <= head_end(&replay, n), "{name}");
            assert!(until.is_finite() && until > 0.0, "{name}");
            // Up to a little before the first record left out: what happens next (the end
            // of a move, of a state) may already shape the frame just before it.
            let last = until * 0.8;
            let steps = 200;
            let mut differ = Vec::new();
            for k in 0..=steps {
                let t = last * k as f64 / steps as f64;
                let (a, b) = (early.frame(t), whole.frame(t));
                if a != b {
                    if differ.is_empty() {
                        for (pa, pb) in a.poses.iter().zip(&b.poses) {
                            if pa != pb {
                                eprintln!(
                                    "{name} t={t}: {pa:?}
  vs {pb:?}"
                                );
                                break;
                            }
                        }
                        if a.poses.len() != b.poses.len() {
                            eprintln!("{name} t={t}: {} vs {} poses", a.poses.len(), b.poses.len());
                        }
                    }
                    differ.push(t);
                }
            }
            assert!(
                differ.is_empty(),
                "{name} (1/{part} of {} records, until {until:.1}): differ at {differ:?}",
                replay.records.len()
            );
        }
    }
}

#[test]
fn the_whole_trace_is_its_own_start() {
    let model = example("armazem.ron");
    let replay = model.replay(0).unwrap();
    let start = head(&replay, usize::MAX);
    assert_eq!(start.records.len(), replay.records.len());
    assert_eq!(head_end(&replay, replay.records.len()), f64::INFINITY);
    assert_eq!(head_end(&replay, 0), replay.records[0].t);
}
