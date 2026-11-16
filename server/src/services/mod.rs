//! Services outside the tick loop: identity and match assignment.

// Accounts is wired into AppState in plan-accounts slices 5-6; until then
// only tests exercise it.
#[allow(dead_code)]
pub mod accounts;
pub mod auth;
pub mod matchmaking;
// Wired into AppState in plan-accounts slices 5-6; until then only tests
// exercise it.
#[allow(dead_code)]
pub mod session_tokens;
