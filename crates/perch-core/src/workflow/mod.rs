//! User workflows: a trigger followed by an ordered list of steps.

pub mod model;
pub mod run;
pub mod script;
pub mod store;

pub use model::{Argument, Flow, Interpreter, Script, Step, Trigger, Workflow};
