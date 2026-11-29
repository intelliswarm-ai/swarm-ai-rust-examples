use rand::{rngs::StdRng, Rng, SeedableRng};
use std::sync::{Arc, Mutex};
use swarm_ai::{
    bandit::{BanditApprovalPolicy, BanditPromotionGate, BanditState, Decision},
    plan::{PlanChannel, PlanEntry, Risk, Status},
};

fn bucket(entry: &PlanEntry) -> String {
    format!(
        "{}:{}",
        entry.bucket_key(),
        entry.payload.as_str().unwrap_or_default()
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "output/self-improving-plan-loop/bandit.json".into());
    let policy = Arc::new(Mutex::new(BanditApprovalPolicy::new(0)));
    policy.lock().unwrap().restore(BanditState::load(&path)?);
    let mut channel = PlanChannel::default();
    channel.attach_trainer(policy.clone(), Some("PLAN_POLICY".into()), bucket);
    let mut seed = PlanEntry::proposed("seed", "operator", "approve simulation")?;
    seed.risk = Risk::Medium;
    channel.append(seed)?;
    channel.transition("seed", Status::Approved, "alice", "initial approval")?;
    let gate = BanditPromotionGate::new(20, 0.12)?;
    let mut rng = StdRng::seed_from_u64(42);
    let mut probes = StdRng::seed_from_u64(43);
    for run in 0..120 {
        let (operation, rate) = if run % 2 == 0 {
            ("rotate_logs", 0.95)
        } else {
            ("wipe_cache", 0.10)
        };
        let id = format!("run-{run}");
        let mut entry = PlanEntry::proposed(&id, "tool:deploy", operation)?;
        entry.risk = Risk::Low;
        let key = bucket(&entry);
        let plan = channel.plan();
        let auto = plan.risk_decision(&entry, &[Risk::Low, Risk::Medium]) == Decision::AutoApprove
            && plan.drift_decision(usize::MAX) == Decision::AutoApprove
            && gate.decide(&mut policy.lock().unwrap(), &key, &mut probes, || {
                Decision::AutoApprove
            }) == Decision::AutoApprove;
        let actor = if auto { "PLAN_POLICY" } else { "alice" };
        channel.append(entry)?;
        channel.transition(&id, Status::Approved, actor, "simulation approval")?;
        let status = if rng.random_bool(rate) {
            Status::Executed
        } else {
            Status::Rejected
        };
        channel.transition(&id, status, "simulator", "observed outcome")?;
        let policy = policy.lock().unwrap();
        let learned = policy.bucket(&key).unwrap();
        println!(
            "{id} {operation} {actor} {status:?} observations={} mean={:.3} ready={}",
            learned.observations(),
            learned.mean_auto(),
            gate.is_ready(&policy, &key)
        );
    }
    policy.lock().unwrap().snapshot().save(path)?;
    Ok(())
}
