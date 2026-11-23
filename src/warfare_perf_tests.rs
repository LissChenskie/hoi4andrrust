//! The hourly-tick shortcuts must pick exactly what the straightforward code picked.
use super::*;
use crate::military_model::tests::{catalogue, division};

/// The selection as it was written before the per-(country, province) memo.
pub(crate) fn naive_candidates(w: &Warfare, world: &World, player: Option<&str>) -> Vec<(String, u64, u32)> {
    w.divisions
        .iter()
        .filter(|(_, d)| {
            Some(d.country.as_str()) != player
                && !w.command.membership.contains_key(&d.id)
                && d.fighting()
                && d.battle.is_none()
                && d.attack_delay == 0
                && matches!(d.order, DivisionOrder::Hold)
        })
        .filter_map(|(id, d)| {
            world
                .geography
                .land_neighbors(d.province)
                .find(|e| {
                    w.edge_allowed(&d.country, d.province, e.to, world)
                        && world
                            .controller_of_province(e.to)
                            .is_some_and(|c| w.at_war(&d.country, c))
                })
                .map(|e| (d.country.clone(), *id, e.to))
        })
        .take(8)
        .collect()
}

fn setup(ids_a: &[(u64, u32)], ids_b: &[(u64, u32)]) -> (Warfare, World) {
    let world = super::tests::world();
    let mut c = catalogue();
    c.rules.pixels_to_km = Some(1.0);
    let mut w = Warfare::new(c);
    for &(id, p) in ids_a {
        w.divisions.insert(id, division(id, "A", p));
    }
    for &(id, p) in ids_b {
        w.divisions.insert(id, division(id, "B", p));
    }
    w.declare_war("A", "B", &world).unwrap();
    (w, world)
}

#[test]
fn ai_candidates_equal_the_unmemoized_selection() {
    // Several divisions share a province, one per side borders the enemy.
    let (mut w, world) = setup(&[(1, 1), (2, 1), (3, 1), (7, 3)], &[(4, 2), (5, 2), (6, 2)]);
    for player in [None, Some("A"), Some("B")] {
        assert_eq!(w.ai_attack_candidates(&world, player), naive_candidates(&w, &world, player));
    }
    // A third country at war with nobody never yields a candidate, as before.
    w.divisions.insert(9, division(9, "C", 2));
    for player in [None, Some("A")] {
        let got = w.ai_attack_candidates(&world, player);
        assert_eq!(got, naive_candidates(&w, &world, player));
        assert!(got.iter().all(|c| c.1 != 9));
    }
    // Busy or delayed divisions are skipped identically.
    w.divisions.get_mut(&2).unwrap().attack_delay = 5;
    w.divisions.get_mut(&5).unwrap().order = DivisionOrder::Hold;
    w.divisions.get_mut(&3).unwrap().destroyed = true;
    for player in [None, Some("A")] {
        assert_eq!(w.ai_attack_candidates(&world, player), naive_candidates(&w, &world, player));
    }
    // No war: nothing to attack, in both.
    w.wars.clear();
    assert_eq!(w.ai_attack_candidates(&world, None), naive_candidates(&w, &world, None));
    assert!(w.ai_attack_candidates(&world, None).is_empty());
}

#[test]
fn ai_candidates_are_capped_at_eight_in_division_order() {
    let a: Vec<(u64, u32)> = (1..=20).map(|i| (i, 1)).collect();
    let (w, world) = setup(&a, &[(100, 2)]);
    let got = w.ai_attack_candidates(&world, None);
    assert_eq!(got, naive_candidates(&w, &world, None));
    assert_eq!(got.len(), 8);
    assert_eq!(got.iter().map(|c| c.1).collect::<Vec<_>>(), (1..=8).collect::<Vec<u64>>());
}
