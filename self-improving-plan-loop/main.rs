use rand::{rngs::StdRng, Rng, SeedableRng};
use std::sync::{Arc, Mutex};
use swarm_ai::{
    bandit::{BanditApprovalPolicy, BanditPromotionGate, BanditState, Decision},
    mutation::{MutationOp, MutationPlan, PlanAwareMutationGuard, Verdict, POLICY_ACTOR},
    plan::{PlanChannel, PlanEntry, Risk, Status},
};

fn bucket(entry: &PlanEntry) -> String {
    format!(
        "{}:{}",
        entry.bucket_key(),
        entry.payload["ops"][0]["type"].as_str().unwrap_or_default()
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "output/self-improving-plan-loop/bandit.json".into());
    let policy = Arc::new(Mutex::new(BanditApprovalPolicy::new(0)));
    policy.lock().unwrap().restore(BanditState::load(&path)?);
    let mut channel = PlanChannel::default();
    channel.attach_trainer(policy.clone(), Some(POLICY_ACTOR.into()), bucket);
    let mut seed = PlanEntry::proposed("seed", "operator", "approve simulation")?;
    seed.risk = Risk::Medium;
    channel.append(seed)?;
    channel.transition("seed", Status::Approved, "alice", "initial approval")?;
    let gate = BanditPromotionGate::new(20, 0.12)?;
    let mut rng = StdRng::seed_from_u64(42);
    let mut probes = StdRng::seed_from_u64(43);
    let mut guard = PlanAwareMutationGuard::new(
        channel,
        |plan, entry| {
            if plan.risk_decision(entry, &[Risk::Low, Risk::Medium]) == Decision::RequiresHuman
                || plan.drift_decision(usize::MAX) == Decision::RequiresHuman
            {
                return Decision::RequiresHuman;
            }
            gate.decide(
                &mut policy.lock().unwrap(),
                &bucket(entry),
                &mut probes,
                || Decision::AutoApprove,
            )
        },
        |_| Verdict {
            approved: true,
            decided_by: "alice".into(),
            reason: "simulation approval".into(),
        },
    );
    for run in 0..120 {
        let (operation, rate) = if run % 2 == 0 {
            ("rotate_logs", 0.95)
        } else {
            ("wipe_cache", 0.10)
        };
        let mut mutation = MutationPlan::new("deploy", format!("Simulate {operation}"));
        mutation.risk = Risk::Low;
        mutation.ops.push(MutationOp {
            operation_type: operation.into(),
            target: "simulation".into(),
            details: Default::default(),
        });
        let decision = guard.check(&mutation)?;
        if decision.verdict.approved {
            guard.observe(
                &decision.correlation_id,
                rng.random_bool(rate),
                "simulated result",
            )?;
        }
        let entry = guard
            .channel
            .plan()
            .by_id(&decision.correlation_id)
            .unwrap();
        let key = bucket(entry);
        let actor = decision.verdict.decided_by;
        let status = entry.status;
        let policy = policy.lock().unwrap();
        let learned = policy.bucket(&key).unwrap();
        println!(
            "run-{run} {operation} {actor} {status:?} observations={} mean={:.3} ready={}",
            learned.observations(),
            learned.mean_auto(),
            gate.is_ready(&policy, &key)
        );
    }
    policy.lock().unwrap().snapshot().save(path)?;
    Ok(())
}
