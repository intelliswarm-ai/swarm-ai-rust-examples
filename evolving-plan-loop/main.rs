use std::sync::{Arc, Mutex};
use swarm_ai::{
    bandit::{BanditApprovalPolicy, Decision},
    llm::ModelAgent,
    mutation::{MutationPlan, PlanAwareMutationGuard, Verdict, POLICY_ACTOR},
    plan::{EvolvingPlan, PlanChannel, PlanEntry, Risk, Status},
    replan::{model_amendments, ReplanContext, ReplannerLoop},
};
use swarm_ai_rust_examples::ollama;

fn approval(plan: &EvolvingPlan, entry: &PlanEntry) -> Decision {
    if plan.drift_decision(5) == Decision::RequiresHuman {
        return Decision::RequiresHuman;
    }
    plan.risk_decision(entry, &[Risk::Low, Risk::Medium])
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (client, model) = ollama()?;
    let mut channel = PlanChannel::default();
    let learned = Arc::new(Mutex::new(BanditApprovalPolicy::default()));
    channel.attach_trainer(
        learned.clone(),
        Some(POLICY_ACTOR.into()),
        PlanEntry::bucket_key,
    );
    let (replan_client, replan_model) = ollama()?;
    channel.set_replanner(Some(
        ReplannerLoop::new(
            |_, _, e| e.status == Status::Rejected,
            move |plan| {
                let context = ReplanContext::from_plan(
                    plan,
                    "Ship the change safely and recover from a rejected deploy.",
                    8,
                );
                model_amendments(
                    &ModelAgent::new(
                        &replan_client,
                        &replan_model,
                        "Review the simulated deployment plan.",
                    ),
                    plan,
                    &context,
                )
            },
        )
        .with_policy(approval),
    ));
    let mut guard = PlanAwareMutationGuard::new(channel, approval, |_| Verdict {
        approved: true,
        decided_by: "alice".into(),
        reason: "operator approved at gate".into(),
    });
    for step in ["stage_build", "run_tests", "promote_canary", "promote_prod"] {
        let mut mutation = MutationPlan::new("deploy", step);
        if step == "promote_prod" {
            mutation.risk = Risk::High;
        }
        let decision = guard.check(&mutation)?;
        if !decision.verdict.approved {
            continue;
        }
        let id = &decision.correlation_id;
        if step == "promote_prod" {
            let agent=ModelAgent::new(&client,&model,"Audit this simulated production promotion. End with one verdict on its own line: PROCEED, HOLD, or ROLLBACK.");
            let report=agent.run("The build, tests and canary passed. Production has elevated latency and a tight error budget. Assess the risk.")?.text;
            let mut entry = guard.channel.plan().by_id(id).unwrap().clone();
            entry
                .metadata
                .insert("auditorVerdict".into(), report.clone().into());
            guard.channel.append(entry)?;
            println!("Auditor: {report}");
            if report
                .lines()
                .rev()
                .find(|s| !s.trim().is_empty())
                .map(str::trim)
                != Some("PROCEED")
            {
                guard
                    .channel
                    .transition(id, Status::Rejected, "alice", &report)?;
                guard.observe(id, false, "operator held deployment")?;
                continue;
            }
        }
        guard.observe(id, true, "simulated step completed")?;
    }
    for entry in guard.channel.plan().entries() {
        println!(
            "{:?} {} {}",
            entry.status, entry.proposed_by, entry.metadata["summary"]
        );
    }
    for (key, state) in learned.lock().unwrap().snapshot().buckets {
        println!("{key} observations={}", state.observations());
    }
    Ok(())
}
