use crate::policy::Risk;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolSpec {
    pub name: String,
    pub summary: String,
    pub arguments: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolCheck {
    Allowed,
    NeedsConfirmation { risk: Risk, reason: String },
    Refused(String),
}

pub trait ToolHost {
    fn catalog(&self) -> Vec<ToolSpec>;
    fn check(&self, name: &str, arguments: &str) -> ToolCheck;
    fn call(&mut self, name: &str, arguments: &str, confirmed: bool) -> Result<String, String>;
}

pub const MAX_TOOLS_IN_CATALOG: usize = 32;
pub const MAX_TOOL_RESULT_CHARS: usize = 2000;
