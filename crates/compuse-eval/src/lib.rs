mod apps;
mod oracle;
mod runner;
mod sim;
mod workplace;

pub use apps::{NotesApp, SettingsApp, SignInApp, TodoApp, WebSite};
pub use oracle::{FaultyOraclePlanner, OraclePlanner};
pub use runner::{
    SuiteOptions, SuiteReport, TaskReport, run_suite, run_suite_with_memory, run_suite_with_options,
};
pub use sim::{SimBackend, SimulatedApp, Widget};
pub use workplace::{CheckoutApp, MailApp, SheetApp};

use compuse_agent::{Backend, Planner};

pub struct Task {
    pub id: &'static str,
    pub instruction: &'static str,
    pub application: &'static str,
    pub user_approves_confirmations: bool,
    pub goal: Option<&'static str>,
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
    let mut tasks = apps::tasks();
    tasks.extend(workplace::tasks());
    tasks
}
