use rand::{rngs::StdRng, Rng, SeedableRng};
use swarm_ai::bandit::{BanditApprovalPolicy, BanditPromotionGate, BanditState, Decision};

fn main() -> std::io::Result<()> {
    let mut outcomes = StdRng::seed_from_u64(42);
    let mut probes = StdRng::seed_from_u64(43);
    let mut policy = BanditApprovalPolicy::new(0);
    let gate = BanditPromotionGate::default();
    let keys = ["tool:deploy:LOW", "tool:deploy:HIGH"];
    for iteration in 1..=600 {
        let index = iteration % 2;
        let success = outcomes.random_bool([0.9, 0.1][index]);
        policy.record_outcome(keys[index], if success { 1.0 } else { -1.0 });
        if iteration % 50 == 0 {
            for key in keys {
                let ready = gate.is_ready(&policy, key);
                let state = *policy.bucket(key).unwrap();
                let approved = (0..100)
                    .filter(|_| {
                        gate.decide(&mut policy, key, &mut probes, || Decision::RequiresHuman)
                            == Decision::AutoApprove
                    })
                    .count();
                println!("{iteration} {key} observations={} mean={:.3} half_width={:.3} ready={ready} approved={approved}/100", state.observations(),state.mean_auto(),state.half_width());
            }
        }
        if iteration == 300 {
            let snapshot = policy.snapshot();
            policy = BanditApprovalPolicy::new(0);
            policy.restore(snapshot);
        }
    }
    let path = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "output/bandit-learning/state.json".into());
    let snapshot = policy.snapshot();
    snapshot.save(&path)?;
    let mut restored = BanditApprovalPolicy::new(0);
    restored.restore(BanditState::load(&path)?);
    assert_eq!(restored.snapshot(), snapshot);
    Ok(())
}
