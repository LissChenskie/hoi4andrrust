//! Command hierarchy controls operate on the same Warfare membership index
//! used by the map and the hourly planner.
use crate::command::ArmyId;
use crate::army_ui::ArmyView;
use crate::warfare::Warfare;
pub fn selected_army(view: &ArmyView, w: &Warfare) -> Option<ArmyId> {
    if !view.selected.is_empty() {
        let armies: std::collections::BTreeSet<_> = view
            .selected
            .iter()
            .filter_map(|id| w.command.membership.get(id).copied())
            .collect();
        if armies.len() == 1 {
            armies.first().copied()
        } else {
            None
        }
    } else {
        view.selected_army
    }
}
