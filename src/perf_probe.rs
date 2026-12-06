//! Headless simulation timing. Ignored by default: run with
//! `cargo test --release perf_probe -- --ignored --nocapture`.
//! Synthetic worlds only: no divisions, no map graph and no rendering, so the
//! numbers are a lower bound for the real game, not a measurement of it.
use crate::construction::BuildingRules;
use crate::production::ProductionRules;
use crate::research::{ResearchCatalogue, ResearchRules};
use crate::session::GameSession;
use crate::state::StateEconomy;
use crate::world::World;
use std::collections::HashMap;
use std::time::Instant;

fn session(countries: u32, states_per_country: u32) -> GameSession {
    let mut province_to_state = HashMap::new();
    let mut state_owner = HashMap::new();
    let mut economy = HashMap::new();
    let mut population = HashMap::new();
    let mut id = 1u32;
    for c in 0..countries {
        for _ in 0..states_per_country {
            province_to_state.insert(id * 10 + 1, id);
            state_owner.insert(id, format!("C{c:02}"));
            economy.insert(
                id,
                StateEconomy {
                    civilian_factories: 6,
                    military_factories: 2,
                    ..Default::default()
                },
            );
            population.insert(id, 100);
            id += 1;
        }
    }
    let world = World::from_map_data(
        &province_to_state,
        &state_owner,
        &HashMap::new(),
        &economy,
        &population,
    );
    let mut s = GameSession::new(world);
    s.clock.paused = false;
    s
}

#[test]
#[ignore]
fn perf_probe_simulation_scaling() {
    let (cat, rr) = (ResearchCatalogue::default(), ResearchRules::default());
    let (br, pr) = (BuildingRules::default(), ProductionRules::default());
    for (countries, states) in [(10, 5), (40, 8), (80, 10)] {
        let mut s = session(countries, states);
        let start = Instant::now();
        let hours = 24 * 30;
        for _ in 0..hours {
            s.advance_one_hour(&br, &pr, &cat, &rr);
        }
        let total = start.elapsed().as_secs_f64() * 1000.0;
        println!(
            "{countries:>3} countries / {:>4} states: {:.3} ms per game hour, {:.2} ms per game day",
            countries * states,
            total / f64::from(hours),
            total / 30.0
        );
    }
}

/// Where a game hour and a game day go, per simulation phase (synthetic world).
/// Phase timers record only the calling thread; work done on `parallel` workers is
/// inside the phase of the caller.
#[test]
#[ignore]
fn perf_probe_phase_breakdown() {
    let (cat, rr) = (ResearchCatalogue::default(), ResearchRules::default());
    let (br, pr) = (BuildingRules::default(), ProductionRules::default());
    let mut s = session(80, 10);
    crate::frame_profiler::set_phases_enabled(true);
    let days = 20;
    let start = Instant::now();
    for _ in 0..24 * days {
        s.advance_one_hour(&br, &pr, &cat, &rr);
    }
    let total = start.elapsed().as_secs_f64() * 1000.0;
    crate::frame_profiler::set_phases_enabled(false);
    println!("80 countries / 800 states: {:.3} ms per game hour avg", total / f64::from(24 * days));
    for (name, ms, calls) in crate::frame_profiler::take_phase_totals() {
        println!(
            "  {name:<30} total {ms:9.2} ms  calls {calls:5}  per call {:8.4} ms",
            ms / f64::from(calls)
        );
    }
}

#[test]
#[ignore]
fn perf_probe_country_economy_cost() {
    for (countries, states) in [(10, 5), (40, 8), (80, 10)] {
        let s = session(countries, states);
        let tags: Vec<String> = s.world.countries.keys().cloned().collect();
        let start = Instant::now();
        let rounds = 200;
        for _ in 0..rounds {
            for t in &tags {
                std::hint::black_box(s.world.country_economy(t));
            }
        }
        let per_pass = start.elapsed().as_secs_f64() * 1000.0 / f64::from(rounds);
        println!(
            "{countries:>3} countries / {:>4} states: all-country economy pass = {per_pass:.3} ms",
            countries * states
        );
    }
}

/// Real-data check of the state relations parser: every shipped state history
/// file must parse, and 1936 cores must be plausible. Needs HOI4_DATA.
#[test]
#[ignore]
fn real_state_history_cores_parse_at_the_1936_bookmark() {
    let root = std::env::var("HOI4_DATA").expect("set HOI4_DATA");
    let dir = std::path::Path::new(&root).join("history/states");
    let (mut files, mut states, mut errors) = (0, 0, Vec::new());
    let mut per_tag = std::collections::BTreeMap::<String, u32>::new();
    let mut claims_total = 0;
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let source = std::fs::read_to_string(entry.path()).unwrap();
        files += 1;
        match crate::state::parse_state_relations(&source, (1936, 1, 1)) {
            Ok(map) => {
                for (cores, claims) in map.values() {
                    states += 1;
                    claims_total += claims.len();
                    for tag in cores {
                        *per_tag.entry(tag.clone()).or_default() += 1;
                    }
                }
            }
            Err(e) => errors.push(format!("{}: {e}", entry.path().display())),
        }
    }
    let mut top: Vec<_> = per_tag.iter().collect();
    top.sort_by(|a, b| b.1.cmp(a.1));
    println!(
        "{files} files, {states} states with cores/claims, {claims_total} claims, {} parse errors",
        errors.len()
    );
    println!("most cores at 1936: {:?}", &top[..top.len().min(8)]);
    assert!(errors.is_empty(), "{errors:?}");
}

/// War simulation with divisions on a large province grid. Dev-profile numbers
/// on synthetic terrain: a lower bound, not the real map.
#[test]
#[ignore]
fn perf_probe_war_with_many_divisions() {
    use crate::game::GameDate;
    use crate::map_graph::MapGraph;
    use crate::warfare::Warfare;
    let (w, h) = (120u32, 80u32);
    let mut rgba = Vec::new();
    let mut csv = String::new();
    for id in 1..=w * h {
        let (r, g) = ((id % 256) as u8, (id / 256) as u8);
        rgba.extend([r, g, 7, 255]);
        csv.push_str(&format!("{id};{r};{g};7;land;false;plains;1\n"));
    }
    let graph = MapGraph::from_rgba(w, h, &rgba, &csv, false).unwrap();
    for divisions_per_side in [100usize, 500, 2000] {
        let mut membership = HashMap::new();
        let mut owners = HashMap::new();
        for id in 1..=w * h {
            let state = (id - 1) / 4 + 1;
            membership.insert(id, state);
            let x = (id - 1) % w;
            owners.insert(state, if x < w / 2 { "A" } else { "B" }.to_owned());
        }
        let mut world = World::from_map_data(
            &membership,
            &owners,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
        );
        world.geography = graph.clone();
        let mut catalogue = crate::military_model::tests::catalogue();
        catalogue.rules.pixels_to_km = Some(1.0);
        catalogue.rules.minimum_hours = 1;
        let mut war = Warfare::new(catalogue);
        let mut next = 1u64;
        for side in ["A", "B"] {
            let mut placed = 0;
            'fill: for dx in 0..25u32 {
                for y in 0..h {
                    let x = if side == "A" { w / 2 - 1 - dx } else { w / 2 + dx };
                    let mut d = crate::military_model::tests::division(next, side, y * w + x + 1);
                    d.derived.stats.speed = 4.0;
                    war.divisions.insert(next, d);
                    next += 1;
                    placed += 1;
                    if placed >= divisions_per_side {
                        break 'fill;
                    }
                }
            }
        }
        war.declare_war("A", "B", &world).unwrap();
        let hours = 72u64;
        crate::frame_profiler::set_phases_enabled(true);
        let mut worst = 0f64;
        let start = Instant::now();
        for hour in 0..hours {
            if hour % 24 == 0 {
                // Every border row attacks the enemy province next to it.
                for y in 0..h {
                    let target = y * w + w / 2 + 1;
                    if let Err(e) = war.attack("A", &[u64::from(y) + 1], target, &world) {
                        if y == 0 && hour == 0 {
                            println!("first attack order rejected: {e}");
                        }
                    }
                }
            }
            let t = Instant::now();
            war.tick_hour(&mut world, GameDate::START, (hour % 24) as u8, hour, None);
            worst = worst.max(t.elapsed().as_secs_f64() * 1000.0);
        }
        let total = start.elapsed().as_secs_f64() * 1000.0;
        println!(
            "{:>5} divisions total, {} provinces: {:.2} ms per game hour (worst {:.2} ms), {} battles at end",
            war.divisions.len(),
            w * h,
            total / hours as f64,
            worst,
            war.battles.len()
        );
        crate::frame_profiler::set_phases_enabled(false);
        // Old vs new AI candidate search on the final state, alternated in one process.
        let (mut t_old, mut t_new) = (0f64, 0f64);
        for _ in 0..30 {
            let t = Instant::now();
            std::hint::black_box(crate::warfare::warfare_perf_tests::naive_candidates(&war, &world, None));
            t_old += t.elapsed().as_secs_f64() * 1000.0;
            let t = Instant::now();
            std::hint::black_box(war.ai_attack_candidates(&world, None));
            t_new += t.elapsed().as_secs_f64() * 1000.0;
        }
        println!("      ai candidates: original {:.3} ms, now {:.3} ms per call", t_old / 30.0, t_new / 30.0);
        for (name, ms, calls) in crate::frame_profiler::take_phase_totals().into_iter().take(12) {
            println!("      {name:<24} {:8.3} ms/hour", ms / f64::from(calls));
        }
    }
}

/// Daily cost with the REAL scripts (decisions, events, on_actions, focuses)
/// but a synthetic world of one state per real country. Needs HOI4_DATA.
#[test]
#[ignore]
fn perf_probe_real_scripts_daily_cost() {
    use hoi4_mobile::research_import::ResearchDataset;
    let root = std::env::var("HOI4_DATA").expect("set HOI4_DATA");
    let root = std::path::Path::new(&root);
    let data = ResearchDataset::load(root, true).unwrap();
    let (cat, rules) = (&data.registry, data.rules);
    let tags: Vec<String> = data.histories.keys().cloned().collect();
    let mut province_to_state = HashMap::new();
    let mut owners = HashMap::new();
    let mut economy = HashMap::new();
    for (i, tag) in tags.iter().enumerate() {
        let id = i as u32 + 1;
        province_to_state.insert(id * 10 + 1, id);
        owners.insert(id, tag.clone());
        economy.insert(id, StateEconomy { civilian_factories: 6, military_factories: 2, ..Default::default() });
    }
    let world = World::from_map_data(
        &province_to_state,
        &owners,
        &HashMap::new(),
        &economy,
        &HashMap::new(),
    );
    let mut s = GameSession::new(world);
    s.clock.date = crate::game::GameDate::START;
    s.clock.paused = false;
    s.player_country = tags.iter().find(|t| t.as_str() == "GER").cloned();
    s.initialize_research_dataset(&data, root);
    s.initialize_campaign_dynamic_history(cat, &rules);
    let (br, pr) = (BuildingRules::default(), ProductionRules::default());
    crate::frame_profiler::set_phases_enabled(true);
    let started = Instant::now();
    let mut days: Vec<(f64, String)> = Vec::new();
    let max_days: usize = std::env::var("PROBE_DAYS").ok().and_then(|v| v.parse().ok()).unwrap_or(120);
    for day in 0..max_days {
        let t = Instant::now();
        for _ in 0..24 {
            s.advance_one_hour(&br, &pr, cat, &rules);
        }
        days.push((t.elapsed().as_secs_f64() * 1000.0, format!("{:?}", s.clock.date)));
        if started.elapsed().as_secs() > 150 {
            println!("stopped after {} days (time budget)", day + 1);
            break;
        }
    }
    let total: f64 = days.iter().map(|d| d.0).sum();
    let mut slow = days.clone();
    slow.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("{} countries, {} days, {:.0} ms total, {:.1} ms average per day", tags.len(), days.len(), total, total / days.len() as f64);
    println!("phases:");
    for (name, ms, calls) in crate::frame_profiler::take_phase_totals() {
        println!("   {name:<28} {ms:9.1} ms  ({calls} calls)");
    }
    report_all();
    {
        let errors = &s.campaign.decisions.allowed_errors;
        let total: usize = errors.values().map(|m| m.len()).sum();
        let mut histogram = std::collections::BTreeMap::<String, usize>::new();
        for m in errors.values() {
            for e in m.values() {
                *histogram.entry(e.chars().take(70).collect()).or_default() += 1;
            }
        }
        let mut top: Vec<_> = histogram.into_iter().collect();
        top.sort_by(|a, b| b.1.cmp(&a.1));
        let allowed_true: usize = s.campaign.decisions.allowed.values().map(|m| m.values().filter(|v| **v).count()).sum();
        println!("allowed_errors entries: {total}, allowed=true entries: {allowed_true}, countries with errors: {}", errors.len());
        for (e, n) in top.iter().take(10) {
            println!("   {n:6} {e}");
        }
    }
    for (ms, date) in slow.iter().take(8) {
        println!("   slowest: {ms:9.1} ms  ending {date}");
    }
}

thread_local! {
    static MARKS: std::cell::RefCell<(Option<Instant>, std::collections::BTreeMap<&'static str, f64>)> =
        std::cell::RefCell::new((None, Default::default()));
    static COUNTS: std::cell::RefCell<std::collections::BTreeMap<&'static str, u64>> = Default::default();
}
pub fn mark(name: &'static str) {
    MARKS.with(|m| {
        let mut m = m.borrow_mut();
        let now = Instant::now();
        if let Some(prev) = m.0 {
            *m.1.entry(name).or_default() += now.duration_since(prev).as_secs_f64() * 1000.0;
        }
        m.0 = Some(now);
    });
}
pub fn count(name: &'static str) {
    COUNTS.with(|c| *c.borrow_mut().entry(name).or_default() += 1);
}
pub fn report_all() {
    MARKS.with(|m| {
        for (k, t) in m.borrow().1.iter() {
            println!("      {k:<26} {:.0} ms", t);
        }
    });
    COUNTS.with(|c| {
        for (k, v) in c.borrow().iter() {
            println!("      count {k}: {v}");
        }
    });
}

/// Measure the real per-country logistics solve at 1 vs N threads. Forces a
/// rebuild every hour so the cost of `rebuild()` is isolated from hourly upkeep.
#[test]
#[ignore]
fn perf_probe_logistics_rebuild() {
    use crate::logistics::{CountryLogistics, LogisticsState, RailSegment};
    use crate::map_graph::MapGraph;
    use crate::warfare::Warfare;
    let (width, height) = (100u32, 60u32);
    let mut rgba = Vec::new();
    let mut csv = String::new();
    for id in 1..=width * height {
        let (r, g) = ((id % 256) as u8, (id / 256) as u8);
        rgba.extend([r, g, 7, 255]);
        csv.push_str(&format!("{id};{r};{g};7;land;false;plains;1\n"));
    }
    let graph = MapGraph::from_rgba(width, height, &rgba, &csv, false).unwrap();
    let mut membership = HashMap::new();
    let mut owners = HashMap::new();
    for id in 1..=width * height {
        let state = (id - 1) / 4 + 1;
        membership.insert(id, state);
        owners.insert(state, format!("C{}", state % 84));
    }
    let mut world = World::from_map_data(&membership, &owners, &HashMap::new(), &HashMap::new(), &HashMap::new());
    world.geography = graph;
    let catalogue = crate::military_model::tests::catalogue();
    let mut war = Warfare::new(catalogue);
    let mut next = 1u64;
    for (province, tag) in owners.iter().take(1500) {
        let mut d = crate::military_model::tests::division(next, tag, *province);
        d.derived.stats.supply = 24.;
        d.derived.stats.fuel = 24.;
        war.divisions.insert(next, d);
        next += 1;
    }
    let mut logistics = LogisticsState::default();
    logistics.enabled = true;
    logistics.rules.network_interval = 1;
    let mut capitals = HashMap::new();
    for (province, state) in membership.iter() {
        if let Some(tag) = owners.get(state) {
            capitals.entry(tag.clone()).or_insert(*province);
        }
    }
    for province in 1..=width * height {
        war.conditions.entry(province).or_default().supply_node = true;
    }
    for tag in owners.values() {
        logistics.countries.entry(tag.clone()).or_insert_with(|| CountryLogistics {
            capital: capitals.get(tag).copied(),
            convoys: 50,
            ..Default::default()
        });
    }
    for id in 1..width * height {
        if id % width != 0 {
            logistics.rails.push(RailSegment { from: id, to: id + 1, level: 5 });
        }
    }
    for threads in [1, 2, 4, 8] {
        hoi4_mobile::parallel::set_thread_override(Some(threads));
        let start = Instant::now();
        let rounds = 6u64;
        for hour in 0..rounds {
            logistics.network_key = None;
            logistics.tick(&mut war, &world, hour);
        }
        println!("{threads} threads: {:.2} ms per forced rebuild ({} countries, {} divisions)",
            start.elapsed().as_secs_f64() * 1000.0 / rounds as f64,
            logistics.countries.len(), war.divisions.len());
    }
    // Incremental cost: a war moves a handful of provinces each hour, so only
    // the countries that can see them are re-solved.
    logistics.rules.network_interval = 1000;
    logistics.tick(&mut war, &world, 100);
    let start = Instant::now();
    let rounds = 12u64;
    let mut province = 1000u32;
    for hour in 1..=rounds {
        for _ in 0..20 {
            province = province % (width * height - 1) + 1;
            let state = membership[&province];
            let tag = format!("C{}", (state + 7) % 84);
            world.set_province_controller(province, Some(&tag));
        }
        logistics.tick(&mut war, &world, 100 + hour);
    }
    println!(
        "incremental: {:.2} ms per hour with 20 control changes ({} countries, {} divisions)",
        start.elapsed().as_secs_f64() * 1000.0 / rounds as f64,
        logistics.countries.len(),
        war.divisions.len()
    );
    hoi4_mobile::parallel::set_thread_override(None);
}

/// The whole simulation, run with 1 thread and with 4, must end in an identical
/// state (research and campaign). Real scripts; needs HOI4_DATA. 9 days include
/// the weekly parallel AI research pass.
#[test]
#[ignore]
fn real_scripts_threading_is_bit_identical() {
    use hoi4_mobile::research_import::ResearchDataset;
    let root = std::env::var("HOI4_DATA").expect("set HOI4_DATA");
    let root = std::path::Path::new(&root);
    let data = ResearchDataset::load(root, true).unwrap();
    let (cat, rules) = (&data.registry, data.rules);
    let tags: Vec<String> = data.histories.keys().cloned().collect();
    let run = |threads: usize| {
        hoi4_mobile::parallel::set_thread_override(Some(threads));
        let mut province_to_state = HashMap::new();
        let mut owners = HashMap::new();
        let mut economy = HashMap::new();
        for (i, tag) in tags.iter().enumerate() {
            let id = i as u32 + 1;
            province_to_state.insert(id * 10 + 1, id);
            owners.insert(id, tag.clone());
            economy.insert(id, StateEconomy { civilian_factories: 6, military_factories: 2, ..Default::default() });
        }
        let world = World::from_map_data(&province_to_state, &owners, &HashMap::new(), &economy, &HashMap::new());
        let mut s = GameSession::new(world);
        s.clock.date = crate::game::GameDate::START;
        s.clock.paused = false;
        s.player_country = tags.iter().find(|t| t.as_str() == "GER").cloned();
        s.initialize_research_dataset(&data, root);
        s.initialize_campaign_dynamic_history(cat, &rules);
        let (br, pr) = (BuildingRules::default(), ProductionRules::default());
        let started = Instant::now();
        for _ in 0..9 * 24 {
            s.advance_one_hour(&br, &pr, cat, &rules);
        }
        let research = serde_json::to_string(&s.research).unwrap();
        let campaign = serde_json::to_string(&s.campaign).unwrap();
        let started_research: usize = s
            .research
            .countries
            .values()
            .map(|c| c.slots.iter().filter(|x| x.active.is_some()).count())
            .sum();
        println!("{threads} threads: {:.1} s, {started_research} research slots busy, research {} bytes, campaign {} bytes", started.elapsed().as_secs_f64(), research.len(), campaign.len());
        (research, campaign)
    };
    let one = run(1);
    let four = run(4);
    hoi4_mobile::parallel::set_thread_override(None);
    assert!(one.0 == four.0, "research state differs between 1 and 4 threads");
    assert!(one.1 == four.1, "campaign state differs between 1 and 4 threads");
}

/// The war simulation (command bonuses are computed on several threads) must end
/// in the same state for any thread count. 960 divisions so the parallel path
/// (threshold 256) is really used.
#[test]
fn war_results_do_not_depend_on_thread_count() {
    use crate::game::GameDate;
    use crate::map_graph::MapGraph;
    use crate::warfare::Warfare;
    let (w, h) = (60u32, 40u32);
    let mut rgba = Vec::new();
    let mut csv = String::new();
    for id in 1..=w * h {
        let (r, g) = ((id % 256) as u8, (id / 256) as u8);
        rgba.extend([r, g, 7, 255]);
        csv.push_str(&format!("{id};{r};{g};7;land;false;plains;1\n"));
    }
    let graph = MapGraph::from_rgba(w, h, &rgba, &csv, false).unwrap();
    let run = |threads: usize| {
        hoi4_mobile::parallel::set_thread_override(Some(threads));
        let mut membership = HashMap::new();
        let mut owners = HashMap::new();
        for id in 1..=w * h {
            let state = (id - 1) / 4 + 1;
            membership.insert(id, state);
            let x = (id - 1) % w;
            owners.insert(state, if x < w / 2 { "A" } else { "B" }.to_owned());
        }
        let mut world = World::from_map_data(&membership, &owners, &HashMap::new(), &HashMap::new(), &HashMap::new());
        world.geography = graph.clone();
        let mut catalogue = crate::military_model::tests::catalogue();
        catalogue.rules.pixels_to_km = Some(1.0);
        catalogue.rules.minimum_hours = 1;
        let mut war = Warfare::new(catalogue);
        let mut next = 1u64;
        for side in ["A", "B"] {
            for dx in 0..12u32 {
                for y in 0..h {
                    let x = if side == "A" { w / 2 - 1 - dx } else { w / 2 + dx };
                    let mut d = crate::military_model::tests::division(next, side, y * w + x + 1);
                    d.derived.stats.speed = 4.0;
                    war.divisions.insert(next, d);
                    next += 1;
                }
            }
        }
        war.declare_war("A", "B", &world).unwrap();
        for hour in 0..48u64 {
            if hour % 24 == 0 {
                for y in 0..h {
                    let _ = war.attack("A", &[u64::from(y) + 1], y * w + w / 2 + 1, &world);
                }
            }
            war.tick_hour(&mut world, GameDate::START, (hour % 24) as u8, hour, None);
        }
        assert!(war.divisions.len() > hoi4_mobile::parallel::MIN_PARALLEL_ITEMS, "must exceed the parallel threshold");
        assert!(!war.battles.is_empty(), "the test must contain real fighting");
        serde_json::to_string(&war).unwrap()
    };
    let (one, four, eight) = (run(1), run(4), run(8));
    hoi4_mobile::parallel::set_thread_override(None);
    assert!(one == four, "1 vs 4 threads differ");
    assert!(one == eight, "1 vs 8 threads differ");
}

/// Real equipment relations and the retention they give. Needs HOI4_DATA.
#[test]
#[ignore]
fn real_equipment_relations_and_retention() {
    let root = std::env::var("HOI4_DATA").expect("set HOI4_DATA");
    let db = crate::military_data::load(std::path::Path::new(&root));
    let rules = crate::production::ProductionRules::default();
    println!(
        "{} equipment definitions, {} with parent/family, {} with a family",
        db.equipment.len(),
        db.equipment_relations.len(),
        db.equipment_relations.values().filter(|l| l.family.is_some()).count()
    );
    for (a, b) in [
        ("infantry_equipment_0", "infantry_equipment_1"),
        ("infantry_equipment_1", "infantry_equipment_2"),
        ("infantry_equipment_0", "infantry_equipment_2"),
        ("infantry_equipment_1", "artillery_equipment_1"),
        ("heavy_tank_equipment_1", "heavy_tank_equipment_2"),
        ("heavy_tank_equipment_2", "heavy_tank_equipment_3"),
    ] {
        println!(
            "   {a} -> {b}: {:?}",
            crate::production::model_retention(&rules, &db, a, b)
        );
    }
}
