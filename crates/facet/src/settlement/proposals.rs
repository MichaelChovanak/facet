//! Validating reasoning proposals (filled in with the reasoning layer).

use super::events::*;
use super::sim::*;

impl Sim {
    pub(crate) fn proposal(&mut self, _p: ProposalIn) -> Result<(), String> {
        Err("reasoning is not wired yet".into())
    }
}
