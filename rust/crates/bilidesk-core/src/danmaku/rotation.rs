//! Facade for the split reconnect / URL rotation policies.
//! Kept as a separate module to mirror `Helpers/LiveUrlRotation.cs` and
//! `Helpers/LiveDanmakuReconnectPolicy.cs` for callers that import one concept.

pub use super::reconnect::{
    backoff_for, find_alternate_index, host_of, next_index, same_host, should_give_up,
    should_reset_budget, BACKOFF_MS, MAX_RECONNECT, STABLE_RESET_MS,
};
