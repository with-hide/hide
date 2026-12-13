//! A workflow: the blueprint of a piece of work, its nodes, their order,
//! who works and checks each one and where the operator looks, apart from
//! any run of it (ADR 0067). A mission is one run of a blueprint its
//! Conductor writes as it goes (`missions`).
//!
//! The module owns the blueprint and every rule a plan is judged by: the
//! checks that read the plan alone, and the replan checks that read a short
//! summary of the run it replaces (`RunSummary`: which nodes started or are
//! done, the lines the run added, whose wait ran out). It knows no runtime,
//! no other mission and no device; the checks that do (paths another mission
//! is changing, wait targets, the size budget, profiles, a node's machine)
//! are the mission's. A replan answers the new blueprint and what changed
//! (`Changes`); what a change resets in the run is the mission's to do.

mod blueprint;
mod paths;
mod plan;

pub use blueprint::{Blueprint, NodePlan};
pub(crate) use paths::{shared_code_paths, waits_whole_on};
pub(crate) use plan::{
    NodeRun, PlanContext, Planned, RunSummary, node_repository, plan, planned_repos,
};
