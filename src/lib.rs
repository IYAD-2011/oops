//! oops: an undo button for dangerous shell commands.
//!
//! `oops rm` and `oops mv` behave like their classic counterparts, but every
//! operation is recorded so `oops` can take it back.

pub mod commands;
pub mod json;
pub mod log;
pub mod store;
