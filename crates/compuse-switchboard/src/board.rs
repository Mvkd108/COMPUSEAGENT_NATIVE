use std::collections::HashMap;

use serde::Serialize;

use crate::event::{Agent, SessionState, Signal, Source};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SessionView {
    pub agent: Agent,
    pub session: String,
    pub state: SessionState,
    pub reason: String,
    pub cwd: Option<String>,
    pub source: Source,
    pub since_ms: u64,
    pub updated_ms: u64,
}

#[derive(Debug, Default)]
pub struct Switchboard {
    sessions: HashMap<String, SessionView>,
    hook_authority_ms: u64,
}

impl Switchboard {
    pub fn new(hook_authority_ms: u64) -> Self {
        Self {
            sessions: HashMap::new(),
            hook_authority_ms,
        }
    }

    pub fn apply(&mut self, signal: Signal) {
        let key = signal.key();
        if let Some(current) = self.sessions.get(&key) {
            if signal.at_ms < current.updated_ms {
                return;
            }
            if signal.source == Source::Screen
                && current.source == Source::Hook
                && signal.at_ms - current.updated_ms < self.hook_authority_ms
            {
                return;
            }
        }
        if signal.state == SessionState::Ended {
            self.sessions.remove(&key);
            return;
        }
        let since_ms = match self.sessions.get(&key) {
            Some(current) if current.state == signal.state => current.since_ms,
            Some(current)
                if current.state.needs_attention() && signal.state == SessionState::NeedsInput =>
            {
                current.since_ms
            }
            _ => signal.at_ms,
        };
        self.sessions.insert(
            key,
            SessionView {
                agent: signal.agent,
                session: signal.session,
                state: signal.state,
                reason: signal.reason,
                cwd: signal.cwd,
                source: signal.source,
                since_ms,
                updated_ms: signal.at_ms,
            },
        );
    }

    pub fn sessions(&self) -> impl Iterator<Item = &SessionView> {
        self.sessions.values()
    }

    pub fn queue(&self) -> Vec<&SessionView> {
        let mut waiting: Vec<&SessionView> = self
            .sessions
            .values()
            .filter(|view| view.state.needs_attention())
            .collect();
        waiting.sort_by(|a, b| {
            (a.state, a.since_ms, &a.session).cmp(&(b.state, b.since_ms, &b.session))
        });
        waiting
    }

    pub fn next(&self) -> Option<&SessionView> {
        self.queue().into_iter().next()
    }

    pub fn forget_older_than(&mut self, cutoff_ms: u64) {
        self.sessions.retain(|_, view| view.updated_ms >= cutoff_ms);
    }
}
