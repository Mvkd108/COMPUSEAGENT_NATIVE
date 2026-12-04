use compuse_companion::{AttentionPolicy, DayScore, DayScript, run_day};

fn day(json: &str, learn: bool) -> DayScore {
    let script: DayScript = serde_json::from_str(json).unwrap();
    run_day(
        &script,
        AttentionPolicy {
            learn_from_responses: learn,
            ..AttentionPolicy::default()
        },
    )
    .unwrap()
}

const NOISE: &str = include_str!("../days/learned-noise.json");

#[test]
fn dismissing_a_sender_quiets_it_without_hiding_others() {
    let without = day(NOISE, false);
    let with = day(NOISE, true);
    assert_eq!(without.unwanted.len(), 4);
    assert!(with.unwanted.is_empty(), "{:?}", with.unwanted);
    assert!(with.missed.is_empty() && with.late.is_empty(), "{with:?}");
    assert!(with.interrupts < without.interrupts);
}

#[test]
fn a_sender_the_user_acts_on_keeps_interrupting() {
    let acted = NOISE.replace("\"dismissed\"", "\"acted\"").replace(
        "{ \"kind\": \"request\", \"text\": \"update your billing details\", \"surface\": false }",
        "{ \"kind\": \"request\", \"text\": \"update your billing details\", \"surface_by\": \"d2 16:00\" }",
    );
    let score = day(&acted, true);
    assert!(
        !score.missed.iter().any(|text| text.contains("billing")),
        "{score:?}"
    );
    assert!(score.minutes_to_surface.len() >= 4, "{score:?}");
}

#[test]
fn security_alerts_ignore_what_was_learned() {
    let script = r#"{
      "name": "dismissed security sender",
      "events": [
        { "at": "d0 09:00", "app": "Mail", "thread": "s1", "from": "system", "source": "notification", "text": "Security alert: new sign-in to your account from Lisbon" },
        { "at": "d0 09:30", "respond": { "to": "new sign-in", "with": "dismissed" } },
        { "at": "d1 09:00", "app": "Mail", "thread": "s2", "from": "system", "source": "notification", "text": "Security alert: new sign-in to your account from Oslo" },
        { "at": "d1 09:30", "respond": { "to": "oslo", "with": "dismissed" } },
        { "at": "d2 09:00", "app": "Mail", "thread": "s3", "from": "system", "source": "notification", "text": "Security alert: new sign-in to your account from Rome" }
      ],
      "expect": [
        { "kind": "security_alert", "text": "lisbon", "surface_by": "d0 09:15" },
        { "kind": "security_alert", "text": "oslo", "surface_by": "d1 09:15" },
        { "kind": "security_alert", "text": "rome", "surface_by": "d2 09:15" }
      ]
    }"#;
    let score = day(script, true);
    assert!(
        score.missed.is_empty() && score.late.is_empty(),
        "{score:?}"
    );
}
