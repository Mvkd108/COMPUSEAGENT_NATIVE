use compuse_agent::{
    EscalatingPlanner, EscalationPolicy, Planner, PlannerError, PlannerReply, PlannerRequest,
};

struct StubPlanner {
    replies: Vec<Result<PlannerReply, PlannerError>>,
    index: usize,
}

impl StubPlanner {
    fn new(replies: Vec<Result<PlannerReply, PlannerError>>) -> Self {
        Self { replies, index: 0 }
    }
}

impl Planner for StubPlanner {
    fn plan(&mut self, _: &PlannerRequest) -> Result<PlannerReply, PlannerError> {
        let reply = self.replies[self.index].clone();
        self.index += 1;
        reply
    }
}

fn request(history: &str) -> PlannerRequest {
    PlannerRequest {
        system: "",
        text: format!("task: \"t\"\nhistory:\n{history}\nobservation:\nsnapshot s1"),
        image_data_url: None,
    }
}

#[test]
fn cheap_planner_handles_normal_steps_without_calling_frontier() {
    let cheap = StubPlanner::new(vec![Ok(PlannerReply::text(
        r#"{"snapshot":"s1","status":"done","actions":[]}"#,
    ))]);
    let frontier = StubPlanner::new(vec![]);
    let mut planner = EscalatingPlanner::new(cheap, frontier, EscalationPolicy::default());
    let reply = planner.plan(&request("- ok")).unwrap();
    assert!(reply.text.contains("done"));
    let stats = planner.stats();
    assert_eq!(stats.cheap_calls, 1);
    assert_eq!(stats.frontier_calls, 0);
    assert_eq!(stats.escalations, 0);
}

#[test]
fn escalates_to_frontier_on_cheap_give_up_error_or_history_failure() {
    let cheap = StubPlanner::new(vec![
        Ok(PlannerReply::text(
            r#"{"snapshot":"s1","status":"give_up","actions":[]}"#,
        )),
        Err(PlannerError::Timeout),
    ]);
    let frontier = StubPlanner::new(vec![
        Ok(PlannerReply::text(
            r#"{"snapshot":"s1","status":"continue","actions":[]}"#,
        )),
        Ok(PlannerReply::text(
            r#"{"snapshot":"s1","status":"continue","actions":[]}"#,
        )),
        Ok(PlannerReply::text(
            r#"{"snapshot":"s1","status":"done","actions":[]}"#,
        )),
    ]);
    let mut planner = EscalatingPlanner::new(cheap, frontier, EscalationPolicy::default());

    let r1 = planner.plan(&request("- ok")).unwrap();
    assert!(r1.text.contains("continue"));

    let r2 = planner.plan(&request("- ok")).unwrap();
    assert!(r2.text.contains("continue"));

    let r3 = planner.plan(&request("- action rejected")).unwrap();
    assert!(r3.text.contains("done"));

    let stats = planner.stats();
    assert_eq!(stats.cheap_calls, 2);
    assert_eq!(stats.frontier_calls, 3);
    assert_eq!(stats.escalations, 3);
}

#[test]
fn routes_vision_requests_directly_to_frontier_model() {
    let cheap = StubPlanner::new(vec![]);
    let frontier = StubPlanner::new(vec![Ok(PlannerReply::text(
        r#"{"snapshot":"s1","status":"done","actions":[]}"#,
    ))]);
    let mut planner = EscalatingPlanner::new(cheap, frontier, EscalationPolicy::default());
    let mut req = request("- ok");
    req.image_data_url = Some("data:image/png;base64,AA==".to_owned());
    let reply = planner.plan(&req).unwrap();
    assert!(reply.text.contains("done"));
    let stats = planner.stats();
    assert_eq!(stats.cheap_calls, 0);
    assert_eq!(stats.frontier_calls, 1);
    assert_eq!(stats.escalations, 1);
}
