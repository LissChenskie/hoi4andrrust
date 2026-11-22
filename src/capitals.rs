//! Capital lookup for the map renderer. The city-marker loop asks "is this province a
//! capital?" once per visible city every frame; scanning all countries for each city made
//! that O(cities x countries). The set is rebuilt once per frame from the live logistics
//! data (a few hundred entries), so it cannot show a stale capital.

/// Sorted, deduplicated capital provinces.
pub fn capital_provinces(capitals: impl Iterator<Item = Option<u32>>) -> Vec<u32> {
    let mut v: Vec<u32> = capitals.flatten().collect();
    v.sort_unstable();
    v.dedup();
    v
}

pub fn is_capital(sorted: &[u32], province: u32) -> bool {
    sorted.binary_search(&province).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_a_linear_scan_for_every_province() {
        let caps = [Some(9), None, Some(3), Some(9), Some(40), None];
        let set = capital_provinces(caps.into_iter());
        assert_eq!(set, vec![3, 9, 40]);
        for p in 0..60 {
            assert_eq!(is_capital(&set, p), caps.contains(&Some(p)), "province {p}");
        }
        assert!(!is_capital(&capital_provinces(std::iter::empty()), 1));
    }
}
