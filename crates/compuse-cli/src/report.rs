use compuse_agent::{PlanTrace, RunReport};
use serde_json::{Value, json};

fn milliseconds(duration: std::time::Duration) -> f64 {
    (duration.as_secs_f64() * 100_000.0).round() / 100.0
}

pub fn run_json(planner: &str, report: &RunReport, wall: std::time::Duration) -> Value {
    let result = &report.result;
    let steps: Vec<Value> = report
        .steps
        .iter()
        .map(|step| {
            json!({
                "step": step.index,
                "source": if step.from_memory { "memory" } else { "model" },
                "plan": match step.plan {
                    PlanTrace::Accepted(status) => format!("{status:?}").to_lowercase(),
                    PlanTrace::Rejected(rejection) => format!("rejected: {rejection}"),
                },
                "actions": step.actions.iter().map(|action| json!({
                    "kind": action.kind,
                    "risk": action.risk.as_str(),
                    "outcome": action.outcome.as_str(),
                })).collect::<Vec<_>>(),
                "observe_ms": milliseconds(step.timings.observe),
                "plan_ms": milliseconds(step.timings.plan),
                "act_ms": milliseconds(step.timings.act),
                "verify_ms": milliseconds(step.timings.verify),
                "request_bytes": step.request_bytes,
                "observed_elements": step.observed_elements,
                "tokens": step.tokens.map(|usage| json!({
                    "input": usage.input,
                    "output": usage.output,
                    "cache_read": usage.cache_read,
                    "cache_creation": usage.cache_creation,
                })),
            })
        })
        .collect();
    json!({
        "planner": planner,
        "correlation_id": result.correlation_id().to_string(),
        "outcome": result.outcome().token(),
        "refusal": result.refusal().map(|refusal| refusal.code()),
        "failure": result.failure().map(|failure| failure.code()),
        "evidence": result.evidence().iter().map(|item| item.code()).collect::<Vec<_>>(),
        "wall_ms": milliseconds(wall),
        "planner_calls": report.planner_calls,
        "steps": steps,
    })
}

pub fn run_summary(value: &Value) -> String {
    let mut text = format!(
        "outcome: {}{}\nwall: {} ms\n",
        value["outcome"].as_str().unwrap_or("?"),
        value["refusal"]
            .as_str()
            .or(value["failure"].as_str())
            .map(|code| format!(" ({code})"))
            .unwrap_or_default(),
        value["wall_ms"]
    );
    for step in value["steps"].as_array().into_iter().flatten() {
        let actions: Vec<String> = step["actions"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|action| {
                format!(
                    "{} [{}] {}",
                    action["kind"].as_str().unwrap_or(""),
                    action["risk"].as_str().unwrap_or(""),
                    action["outcome"].as_str().unwrap_or("")
                )
            })
            .collect();
        text.push_str(&format!(
            "step {}: {} from {} | plan {} ms, act {} ms, verify {} ms, {} bytes{}{}\n",
            step["step"],
            step["plan"].as_str().unwrap_or(""),
            step["source"].as_str().unwrap_or(""),
            step["plan_ms"],
            step["act_ms"],
            step["verify_ms"],
            step["request_bytes"],
            if actions.is_empty() {
                String::new()
            } else {
                format!(" | {}", actions.join("; "))
            },
            step["tokens"]
                .as_object()
                .map(|tokens| format!(
                    " | tokens in {} out {} cached {}",
                    tokens["input"], tokens["output"], tokens["cache_read"]
                ))
                .unwrap_or_default(),
        ));
    }
    text
}
