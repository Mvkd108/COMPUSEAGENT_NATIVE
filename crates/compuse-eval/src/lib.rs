mod apps;
mod oracle;
mod runner;
mod sim;

pub use apps::{NotesApp, SettingsApp, SignInApp, TodoApp, WebSite};
pub use oracle::OraclePlanner;
pub use runner::{
    SuiteReport, TaskReport, add_distractors, run_suite, run_suite_dense, run_suite_with_memory,
};
pub use sim::{SimBackend, SimulatedApp, Widget};

use compuse_agent::{Backend, Planner};

pub struct Task {
    pub id: &'static str,
    pub instruction: &'static str,
    pub application: &'static str,
    pub user_approves_confirmations: bool,
    pub build: fn() -> Box<dyn EvalApp>,
}

pub trait EvalApp: Backend {
    fn succeeded(&self) -> bool;
}

pub trait PlannerFactory {
    type Output: Planner;
    fn create(&mut self, task: &Task) -> Self::Output;
}

impl<F, P> PlannerFactory for F
where
    F: FnMut(&Task) -> P,
    P: Planner,
{
    type Output = P;

    fn create(&mut self, task: &Task) -> P {
        self(task)
    }
}

pub fn suite() -> Vec<Task> {
    apps::tasks()
}
