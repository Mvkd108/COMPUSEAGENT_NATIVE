use compuse_switchboard::{
    Agent, EventError, SessionState, Signal, Source, Spool, Switchboard, classify_screen,
    from_claude_hook, from_codex_notify,
};

fn claude(session: &str, event: &str, extra: &str, at: u64) -> Signal {
    let json = format!(
        r#"{{"session_id":"{session}","cwd":"/work/{session}","hook_event_name":"{event}"{extra}}}"#
    );
    from_claude_hook(&json, at).unwrap().unwrap()
}

#[test]
fn claude_hooks_map_to_states_without_keeping_payloads() {
    let approval = claude(
        "a1",
        "Notification",
        r#","notification_type":"permission_prompt","message":"Claude needs your permission to use Bash""#,
        1,
    );
    assert_eq!(approval.state, SessionState::NeedsApproval);
    assert_eq!(approval.reason, "Claude needs your permission to use Bash");
    assert_eq!(approval.cwd.as_deref(), Some("/work/a1"));

    let request = claude(
        "a1",
        "PermissionRequest",
        r#","tool_name":"Bash","tool_input":{"command":"rm -rf build"}"#,
        2,
    );
    assert_eq!(request.reason, "wants permission to use Bash");
    assert!(!serde_json::to_string(&request).unwrap().contains("rm -rf"));

    let stop = claude(
        "a1",
        "Stop",
        r#","last_assistant_message":"secret plan""#,
        3,
    );
    assert_eq!(
        (stop.state, stop.reason.as_str()),
        (SessionState::Finished, "finished its turn")
    );
    assert!(
        !serde_json::to_string(&stop)
            .unwrap()
            .contains("secret plan")
    );

    let input = claude(
        "a1",
        "Notification",
        r#","notification_type":"idle_prompt""#,
        4,
    );
    assert_eq!(input.state, SessionState::NeedsInput);
    assert_eq!(
        claude("a1", "UserPromptSubmit", r#","prompt":"x""#, 5).state,
        SessionState::Running
    );
    assert_eq!(
        claude("a1", "SessionEnd", r#","reason":"other""#, 6).state,
        SessionState::Ended
    );
}

#[test]
fn unknown_or_malformed_events_are_ignored_or_refused() {
    assert_eq!(
        from_claude_hook(r#"{"session_id":"a","hook_event_name":"FileChanged"}"#, 1),
        Ok(None)
    );
    assert_eq!(
        from_claude_hook(
            r#"{"session_id":"a","hook_event_name":"Notification","notification_type":"auth_success"}"#,
            1
        ),
        Ok(None)
    );
    assert_eq!(from_claude_hook("[1]", 1), Err(EventError::NotJson));
    assert_eq!(
        from_claude_hook(r#"{"hook_event_name":"Stop"}"#, 1),
        Err(EventError::MissingSession)
    );
    assert_eq!(
        from_claude_hook(
            r#"{"session_id":"../../etc/passwd","hook_event_name":"Stop"}"#,
            1
        ),
        Err(EventError::InvalidSession)
    );
}

#[test]
fn notification_text_is_redacted_and_bounded() {
    let token = format!("ghp_{}", "Zq3k8Lm2Np7Rt5Vx9Bc4Df6Gh1Jk0Wy");
    let long = "word ".repeat(100);
    let signal = claude(
        "a2",
        "Notification",
        &format!(r#","notification_type":"agent_needs_input","message":"use {token} {long}""#),
        1,
    );
    assert!(!signal.reason.contains(&token));
    assert!(signal.reason.starts_with("use [redacted] word"));
    assert_eq!(signal.reason.chars().count(), 160);
}

#[test]
fn codex_turns_finish_sessions() {
    let signal = from_codex_notify(
        r#"{"type":"agent-turn-complete","thread-id":"t-9","turn-id":"1","cwd":"/w","input-messages":["x"],"last-assistant-message":"y"}"#,
        7,
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        (signal.agent, signal.state, signal.session.as_str()),
        (Agent::Codex, SessionState::Finished, "t-9")
    );
}

#[test]
fn the_queue_puts_approvals_first_then_oldest() {
    let mut board = Switchboard::new(5_000);
    board.apply(claude("done", "Stop", "", 10));
    board.apply(claude(
        "ask-late",
        "Notification",
        r#","notification_type":"permission_prompt""#,
        30,
    ));
    board.apply(claude(
        "ask-early",
        "Notification",
        r#","notification_type":"permission_prompt""#,
        20,
    ));
    board.apply(claude("busy", "PreToolUse", "", 40));
    board.apply(claude(
        "question",
        "Notification",
        r#","notification_type":"agent_needs_input""#,
        5,
    ));
    let order: Vec<&str> = board
        .queue()
        .iter()
        .map(|view| view.session.as_str())
        .collect();
    assert_eq!(order, ["ask-early", "ask-late", "question", "done"]);
    assert_eq!(board.next().unwrap().session, "ask-early");

    board.apply(claude("ask-early", "PreToolUse", "", 50));
    board.apply(claude("done", "SessionEnd", "", 60));
    let order: Vec<&str> = board
        .queue()
        .iter()
        .map(|view| view.session.as_str())
        .collect();
    assert_eq!(order, ["ask-late", "question"]);
}

#[test]
fn waiting_time_survives_idle_reminders_and_stale_events_are_dropped() {
    let mut board = Switchboard::new(5_000);
    board.apply(claude("s", "Stop", "", 100));
    board.apply(claude(
        "s",
        "Notification",
        r#","notification_type":"idle_prompt""#,
        160,
    ));
    let view = board.next().unwrap();
    assert_eq!((view.state, view.since_ms), (SessionState::NeedsInput, 100));
    board.apply(claude("s", "PreToolUse", "", 150));
    assert_eq!(board.next().unwrap().state, SessionState::NeedsInput);
}

#[test]
fn hooks_outrank_screen_guesses_for_a_while() {
    let mut board = Switchboard::new(5_000);
    board.apply(claude("s", "PreToolUse", "", 1_000));
    let guess = Signal {
        agent: Agent::ClaudeCode,
        session: "s".to_owned(),
        source: Source::Screen,
        state: SessionState::Failed,
        reason: "error: x".to_owned(),
        cwd: None,
        at_ms: 2_000,
    };
    board.apply(guess.clone());
    assert!(board.queue().is_empty());
    board.apply(Signal {
        at_ms: 7_000,
        ..guess
    });
    assert_eq!(board.next().unwrap().state, SessionState::Failed);
}

#[test]
fn screen_text_gives_a_cautious_guess() {
    let approval = "Edit file src/main.rs\n\nDo you want to make this edit?\n❯ 1. Yes\n  2. No\n";
    assert_eq!(
        classify_screen(approval).unwrap().0,
        SessionState::NeedsApproval
    );
    assert_eq!(
        classify_screen("Overwrite config? [y/N] (y/n)").unwrap().0,
        SessionState::NeedsApproval
    );
    assert_eq!(
        classify_screen("Which branch should I use?").unwrap().0,
        SessionState::NeedsInput
    );
    let failed = "Compiling\nerror[E0308]: mismatched types\n$";
    assert_eq!(classify_screen(failed).unwrap().0, SessionState::Failed);
    assert_eq!(
        classify_screen("Compiling compuse v0.1.0\nFinished dev"),
        None
    );
    let token = format!("ghp_{}", "Zq3k8Lm2Np7Rt5Vx9Bc4Df6Gh1Jk0Wy");
    let (_, reason) = classify_screen(&format!("Use {token} to push?")).unwrap();
    assert!(!reason.contains(&token));
}

#[test]
fn the_spool_keeps_the_latest_state_per_session_privately() {
    let directory = std::env::temp_dir().join(format!("compuse-spool-{}", std::process::id()));
    let spool = Spool::new(&directory);
    spool
        .record(&claude(
            "a",
            "Notification",
            r#","notification_type":"permission_prompt""#,
            10,
        ))
        .unwrap();
    spool.record(&claude("a", "Stop", "", 30)).unwrap();
    spool.record(&claude("a", "PreToolUse", "", 20)).unwrap();
    spool.record(&claude("b", "Stop", "", 15)).unwrap();
    let mut board = Switchboard::new(5_000);
    assert_eq!(spool.load(&mut board).unwrap(), 2);
    let states: Vec<(String, SessionState)> = board
        .queue()
        .iter()
        .map(|view| (view.session.clone(), view.state))
        .collect();
    assert_eq!(
        states,
        [
            ("b".to_owned(), SessionState::Finished),
            ("a".to_owned(), SessionState::Finished)
        ]
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file = std::fs::metadata(directory.join("claude_code-a.json")).unwrap();
        assert_eq!(file.permissions().mode() & 0o777, 0o600);
        assert_eq!(
            std::fs::metadata(&directory).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
    spool.record(&claude("b", "SessionEnd", "", 40)).unwrap();
    assert_eq!(spool.prune(25).unwrap(), 0);
    let mut board = Switchboard::new(5_000);
    assert_eq!(spool.load(&mut board).unwrap(), 1);
    assert_eq!(spool.prune(31).unwrap(), 1);
    assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 0);
    let _ = std::fs::remove_dir(&directory);
}
