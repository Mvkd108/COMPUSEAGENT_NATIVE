mod element;
mod engine;
mod escalate;
mod keys;
mod memory;
mod observation;
pub mod perception;
mod plan;
mod policy;
mod reflex;
mod request;
mod schema;
mod tools;
mod trace;

pub use element::{
    Bounds, Capabilities, Capability, ElementHandle, ElementStates, RawElement, RawSnapshot, Role,
};
pub use engine::{
    Backend, BackendError, ConfirmationRequest, Confirmer, Engine, Planner, PlannerError,
    RunLimits, RunReport,
};
pub use escalate::{EscalatingPlanner, EscalationPolicy, EscalationStats};
pub use keys::{Key, KeyChord, KeyChordError, Modifiers};
pub use memory::{Recipe, RecipeBook, RecipeStep, StoredAction, TargetSignature, normalize_task};
pub use observation::{Element, ElementRef, ObservationBudget, Snapshot, SnapshotId};
pub use plan::{
    Command, Direction, PlanRejection, PlanStatus, ValidatedAction, ValidatedPlan,
    is_credential_field, is_payment_card_field, parse_plan, site_of,
};
pub use policy::{Policy, Risk, derive_risk};
pub use reflex::{SpeculativeMatch, SpeculativeVoiceMatcher, match_reflex};
pub use request::{
    COMPACT_SHORTLIST_ELEMENTS, PLANNER_CONTRACT, PLANNER_CONTRACT_WITH_TOOLS, PlannerReply,
    PlannerRequest, TokenUsage, build_request, build_request_with_shortlist,
    build_request_with_tools,
};
pub use schema::plan_schema;
pub use tools::{MAX_TOOL_RESULT_CHARS, MAX_TOOLS_IN_CATALOG, ToolCheck, ToolHost, ToolSpec};
pub use trace::{ActionOutcome, ActionTrace, HistoryEntry, PlanTrace, StepTimings, StepTrace};
