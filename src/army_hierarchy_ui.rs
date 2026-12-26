//! Single HOI-style army command tree shared by desktop and touch inspectors.
//! Uses the authoritative CommandState; there are no duplicate UI-owned units.
use crate::command::{ArmyId, CommandState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HierarchyRow {
    Theater(u64),
    Group(u64),
    Army(ArmyId),
}

/// Stable hierarchy for the selected country. Groups belong to theaters,
/// armies belong to groups, and ungrouped armies remain in their theater.
pub fn hierarchy_rows(state: &CommandState, country: &str) -> Vec<HierarchyRow> {
    let mut rows = Vec::new();
    for theater in state.theaters.values().filter(|t| t.country == country) {
        rows.push(HierarchyRow::Theater(theater.id));
        for group in state
            .groups
            .values()
            .filter(|g| g.country == country && g.theater == theater.id)
        {
            rows.push(HierarchyRow::Group(group.id));
            rows.extend(
                state
                    .armies
                    .values()
                    .filter(|a| {
                        a.country == country && a.theater == theater.id && a.group == Some(group.id)
                    })
                    .map(|a| HierarchyRow::Army(a.id)),
            );
        }
        rows.extend(
            state
                .armies
                .values()
                .filter(|a| a.country == country && a.theater == theater.id && a.group.is_none())
                .map(|a| HierarchyRow::Army(a.id)),
        );
    }
    // Older saves or imported malformed hierarchies should not hide armies.
    for army in state.armies.values().filter(|a| a.country == country) {
        if !rows.contains(&HierarchyRow::Army(army.id)) {
            rows.push(HierarchyRow::Army(army.id));
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_country_scoped_theater_group_army_tree() {
        let mut state = CommandState::default();
        let first = state.create_army("GER", "First", &[1, 2]);
        let group = state.create_group("GER", first, "North").unwrap();
        let second = state.create_army("GER", "Second", &[3]);
        state.set_group("GER", second, Some(group)).unwrap();
        let third = state.create_army("GER", "Third", &[4]);
        let foreign = state.create_army("FRA", "French", &[5]);
        let theater = state.armies[&first].theater;
        assert_eq!(
            hierarchy_rows(&state, "GER"),
            vec![
                HierarchyRow::Theater(theater),
                HierarchyRow::Group(group),
                HierarchyRow::Army(first),
                HierarchyRow::Army(second),
                HierarchyRow::Army(third),
            ]
        );
        assert!(!hierarchy_rows(&state, "GER").contains(&HierarchyRow::Army(foreign)));
    }
    #[test]
    fn moving_army_to_group_keeps_theater_and_membership_consistent() {
        let mut state = CommandState::default();
        let lead = state.create_army("GER", "Lead", &[1]);
        let group = state.create_group("GER", lead, "North").unwrap();
        let other = state.create_army("GER", "Other", &[2, 3]);
        let east = state.create_theater("GER", "East");
        state.set_theater("GER", other, east).unwrap();
        state.set_group("GER", other, Some(group)).unwrap();
        assert_eq!(state.armies[&other].theater, state.groups[&group].theater);
        assert_eq!(state.members(other).collect::<Vec<_>>(), vec![2, 3]);
        assert_eq!(
            hierarchy_rows(&state, "GER")
                .iter()
                .filter(|row| **row == HierarchyRow::Army(other))
                .count(),
            1
        );
    }
}
