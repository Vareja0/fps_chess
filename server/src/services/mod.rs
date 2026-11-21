//! Services outside the tick loop: identity and match assignment.

pub mod accounts;
pub mod auth;
// match history: wired in slice 3/4 (#31)
#[allow(dead_code)]
pub mod history;
pub mod matchmaking;
pub mod progress;
pub mod session_tokens;
