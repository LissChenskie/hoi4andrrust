//! Minimal usable peace-conference interface. No Paradox art is bundled.
//! One state can be selected and demanded; conflict bidding, multi-round
//! scoring, country AI and source-verified prices remain future stages.
use crate::peace::{ConferencePhase, PeaceSystem};
use std::collections::BTreeSet;

#[derive(Debug, Default)]
pub struct PeaceView {
    pub selected_state: Option<u32>,
    pub selected_states: BTreeSet<u32>,
    pub selected_recipient: usize,
    pub scroll: usize,
    pub notice: String,
    pub last_conference: Option<u64>,
}
pub fn active(system: &PeaceSystem, player: Option<&str>) -> bool {
    let Some(tag) = player else {
        return false;
    };
    system.conferences.values().any(|c| {
        c.phase == ConferencePhase::Demands && (c.winners.contains(tag) || c.losers.contains(tag))
    })
}
