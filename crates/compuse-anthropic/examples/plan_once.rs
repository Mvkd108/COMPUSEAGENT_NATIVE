use std::time::Instant;

use compuse_agent::{
    Capabilities, Capability, ElementHandle, ElementStates, ObservationBudget, Planner, Policy,
    RawElement, RawSnapshot, Role, Snapshot, SnapshotId, build_request, parse_plan,
};
use compuse_anthropic::{AnthropicConfig, AnthropicPlanner};

fn element(id: u8, role: Role, name: &str, capabilities: &[Capability]) -> RawElement {
    RawElement {
        handle: ElementHandle::new(vec![id]),
        depth: u16::from(id > 1),
        role,
        name: name.to_owned(),
        value: (role == Role::Edit).then(String::new),
        is_password: false,
        states: ElementStates::default(),
        capabilities: Capabilities::of(capabilities),
        bounds: Default::default(),
        automation_id: None,
    }
}

fn main() {
    let config = match AnthropicConfig::from_env() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(2);
        }
    };
    let raw = RawSnapshot {
        application: "notes.exe".to_owned(),
        elements: vec![
            element(1, Role::Window, "Notes", &[]),
            element(
                2,
                Role::Edit,
                "Search notes",
                &[Capability::SetValue, Capability::Focus],
            ),
            element(3, Role::Button, "Search", &[Capability::Invoke]),
            element(4, Role::Text, "No search yet", &[]),
        ],
    };
    let snapshot = Snapshot::build(SnapshotId(1), raw, ObservationBudget::default());
    let request = build_request("Search my notes for \"rust\"", &[], &snapshot);
    let policy = Policy::new(["notes.exe"]);
    let mut planner = AnthropicPlanner::new(config);
    eprintln!(
        "model={} request_bytes={}",
        planner.config().model,
        request.byte_len()
    );
    for attempt in 1..=2 {
        let clock = Instant::now();
        let result = planner.plan(&request);
        let elapsed = clock.elapsed();
        match result {
            Ok(reply) => {
                let valid = parse_plan(&reply.text, &snapshot, &policy);
                println!(
                    "attempt {attempt}: {:.0} ms, usage {:?}",
                    elapsed.as_secs_f64() * 1000.0,
                    reply.usage
                );
                println!("reply: {}", reply.text);
                println!(
                    "engine validation: {}",
                    match valid {
                        Ok(plan) => format!(
                            "accepted, {:?} with {} action(s)",
                            plan.status,
                            plan.actions.len()
                        ),
                        Err(rejection) => format!("rejected: {rejection}"),
                    }
                );
            }
            Err(error) => println!(
                "attempt {attempt}: {:.0} ms, error: {error}",
                elapsed.as_secs_f64() * 1000.0
            ),
        }
    }
}
