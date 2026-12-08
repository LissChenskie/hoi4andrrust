//! Frame time budget and research-context cache. See `GameSession::advance_frame_budgeted`
//! and `refresh_research_contexts`.
use super::*;
use crate::game::GameState;
use std::time::Duration;

fn rules() -> (
    BuildingRules,
    ProductionRules,
    ResearchCatalogue,
    ResearchRules,
) {
    Default::default()
}

/// Two armies at war with real combat, so hours change a lot of state.
fn war_session() -> GameSession {
    let mut s = GameSession::new(crate::warfare::tests::world());
    let mut c = crate::military_model::tests::catalogue();
    c.rules.pixels_to_km = Some(1.0);
    s.military = crate::warfare::Warfare::new(c);
    s.military.ai_enabled = false;
    for (id, tag, p) in [(1, "A", 1), (2, "B", 2)] {
        let d = crate::military_model::tests::division(id, tag, p);
        s.military.divisions.insert(id, d);
    }
    s.military.declare_war("A", "B", &s.world).unwrap();
    let id = s.military.attack("A", &[1], 2, &s.world).unwrap();
    s.military.battles.get_mut(&id).unwrap().trace_enabled = true;
    s.clock.paused = false;
    s
}

fn state_json(s: &GameSession) -> serde_json::Value {
    let mut s = serde_json::to_value(s).unwrap();
    // The unspent fraction of an hour is clock bookkeeping, not world state.
    s["clock"]["accumulator"] = 0.into();
    s
}

const UNBOUNDED: Duration = Duration::from_secs(3600);

#[test]
fn a_zero_budget_still_runs_one_hour_and_queues_the_rest() {
    let (br, pr, cat, rr) = rules();
    let mut s = war_session();
    s.clock.set_speed(5);
    // 384 h/s * 1/16 s = one day due this frame.
    let r = s.advance_frame_budgeted(1.0 / 16.0, Duration::ZERO, &br, &pr, &cat, &rr);
    assert_eq!(r.hours, 1, "progress is guaranteed even with no budget");
    assert_eq!(s.clock.elapsed_hours, 1);
    assert!(
        (s.clock.backlog_hours() - 23.0).abs() < 1e-3,
        "23 h wait in the queue, got {}",
        s.clock.backlog_hours()
    );
}

#[test]
fn budgeted_frames_replay_exactly_like_one_unbounded_frame() {
    let (br, pr, cat, rr) = rules();
    let (mut a, mut b) = (war_session(), war_session());
    a.clock.set_speed(5);
    b.clock.set_speed(5);
    let ra = a.advance_frame_budgeted(1.0 / 16.0, UNBOUNDED, &br, &pr, &cat, &rr);
    assert_eq!(ra, SimulationAdvance { hours: 24, days: 1 });
    // One hour per frame, tiny frame deltas afterwards: the queue drains in order.
    let mut days = b
        .advance_frame_budgeted(1.0 / 16.0, Duration::ZERO, &br, &pr, &cat, &rr)
        .days;
    let mut frames = 1;
    while b.clock.elapsed_hours < 24 {
        let r = b.advance_frame_budgeted(1e-6, Duration::ZERO, &br, &pr, &cat, &rr);
        assert_eq!(r.hours, 1);
        days += r.days;
        frames += 1;
        assert!(frames <= 24, "the queue must not stall");
    }
    assert_eq!(
        (frames, days),
        (24, 1),
        "exactly one midnight, crossed once"
    );
    assert_eq!(a.clock.date, b.clock.date);
    assert_eq!(a.clock.hour, b.clock.hour);
    assert_eq!(a.military.simulated_hours, b.military.simulated_hours);
    assert_eq!(a.military.rng.state, b.military.rng.state);
    assert_eq!(
        state_json(&a),
        state_json(&b),
        "world state must be identical"
    );
}

#[test]
fn no_hour_is_lost_or_run_twice_under_any_budget_pattern() {
    let (br, pr, cat, rr) = rules();
    let dts = [0.31_f32, 0.07, 0.5, 0.013, 0.9, 0.22, 0.4, 0.05, 0.6, 0.11];
    // Reference: every due hour is taken at once.
    let mut reference = GameState::default();
    reference.paused = false;
    reference.set_speed(5);
    let mut ref_hours = 0u64;
    for dt in dts {
        ref_hours += u64::from(reference.accumulate_hours(dt));
    }
    let mut s = war_session();
    s.clock.set_speed(5);
    let mut done = 0u64;
    for (i, dt) in dts.into_iter().enumerate() {
        let budget = if i % 2 == 0 {
            Duration::ZERO
        } else {
            UNBOUNDED
        };
        done += u64::from(
            s.advance_frame_budgeted(dt, budget, &br, &pr, &cat, &rr)
                .hours,
        );
    }
    assert_eq!(done, s.clock.elapsed_hours, "processed == calendar");
    // Conservation: hours run + hours still queued is what the reference ran + queued.
    let lhs = done as f64 + s.clock.backlog_hours();
    let rhs = ref_hours as f64 + reference.backlog_hours();
    assert!(
        (lhs - rhs).abs() < 1e-6,
        "lost or duplicated time: {lhs} vs {rhs}"
    );
    // Drain the queue, then compare with hours run straight through.
    while s.clock.backlog_hours() >= 1.0 {
        s.advance_frame_budgeted(1e-9, UNBOUNDED, &br, &pr, &cat, &rr);
    }
    let mut straight = war_session();
    straight.clock.set_speed(5);
    for _ in 0..s.clock.elapsed_hours {
        straight.advance_one_hour(&br, &pr, &cat, &rr);
    }
    assert_eq!(state_json(&s), state_json(&straight));
}

#[test]
fn midnight_is_crossed_once_at_the_24th_hour_even_one_hour_per_frame() {
    let (br, pr, cat, rr) = rules();
    let mut s = war_session();
    s.clock.set_speed(5);
    // One frame schedules exactly one hour at the selected rate.
    let dt = (1.0 / s.clock.hours_per_second()) as f32;
    let start = s.clock.date;
    let mut days = 0;
    for h in 1..=48u32 {
        days += s
            .advance_frame_budgeted(dt, Duration::ZERO, &br, &pr, &cat, &rr)
            .days;
        assert_eq!(days, h / 24, "after hour {h}");
        assert_eq!(u32::from(s.clock.hour), h % 24);
    }
    assert_ne!(s.clock.date, start);
}

#[test]
fn backlog_never_grows_past_its_cap() {
    let (br, pr, cat, rr) = rules();
    let mut s = war_session();
    s.clock.set_speed(5);
    for _ in 0..200 {
        s.advance_frame_budgeted(1.0, Duration::ZERO, &br, &pr, &cat, &rr);
        assert!(s.clock.backlog_hours() <= GameState::MAX_BACKLOG_HOURS + 1e-9);
    }
}

fn context_session() -> GameSession {
    let mut s = war_session();
    for tag in ["A", "B"] {
        s.research.country_mut(tag, 0, &Default::default());
        s.military.countries.entry(tag.into()).or_default();
    }
    s
}

fn unit_template(name: &str, unit: &str) -> crate::military_model::DivisionTemplate {
    crate::military_model::DivisionTemplate {
        name: name.into(),
        line: vec![crate::military_model::BattalionSlot {
            unit: unit.into(),
            column: 0,
            row: 0,
        }],
        ..Default::default()
    }
}

#[test]
fn unchanged_templates_are_not_rebuilt_on_later_frames() {
    let mut s = context_session();
    s.refresh_research_contexts();
    let rev = s.research.countries["A"].revision;
    // Plant a marker: a rebuild would overwrite it, a skipped rebuild keeps it.
    s.research
        .countries
        .get_mut("A")
        .unwrap()
        .context
        .template_units = Some(["marker".to_string()].into());
    for _ in 0..5 {
        s.refresh_research_contexts();
    }
    let a = &s.research.countries["A"];
    assert_eq!(a.revision, rev);
    assert!(
        a.context
            .template_units
            .as_ref()
            .unwrap()
            .contains("marker")
    );
}

#[test]
fn a_template_edit_shows_up_at_once_even_while_paused() {
    let (br, pr, cat, rr) = rules();
    let mut s = context_session();
    s.clock.paused = true;
    s.advance_frame(0.5, &br, &pr, &cat, &rr);
    let before = s.research.countries["A"].revision;
    s.military
        .countries
        .get_mut("A")
        .unwrap()
        .templates
        .insert("marines".into(), unit_template("marines", "marine"));
    s.advance_frame(0.5, &br, &pr, &cat, &rr);
    let a = &s.research.countries["A"];
    assert!(
        a.context
            .template_units
            .as_ref()
            .unwrap()
            .contains("marine")
    );
    assert!(a.revision > before, "scripts must be re-evaluated");
    s.military
        .countries
        .get_mut("A")
        .unwrap()
        .templates
        .remove("marines");
    s.advance_frame(0.5, &br, &pr, &cat, &rr);
    let units = s.research.countries["A"]
        .context
        .template_units
        .clone()
        .unwrap();
    assert!(!units.contains("marine"));
}

#[test]
fn war_state_and_date_still_refresh_every_call() {
    let mut s = context_session();
    s.refresh_research_contexts();
    assert_eq!(s.research.countries["A"].context.at_war, Some(true));
    s.military.wars.clear();
    s.refresh_research_contexts();
    assert_eq!(s.research.countries["A"].context.at_war, Some(false));
    s.clock.date.advance_one_day();
    s.refresh_research_contexts();
    assert_eq!(s.research.countries["A"].context.date, Some(s.clock.date));
}

#[test]
fn replacing_the_whole_army_table_cannot_reuse_a_stale_cache() {
    let mut s = context_session();
    s.military
        .countries
        .get_mut("A")
        .unwrap()
        .templates
        .insert("x".into(), unit_template("x", "armor"));
    s.refresh_research_contexts();
    // A fresh Warfare (new game / loaded save) with different templates.
    let mut fresh = crate::warfare::Warfare::new(crate::military_model::tests::catalogue());
    let mut army = crate::military_model::CountryArmy::default();
    army.templates
        .insert("y".into(), unit_template("y", "cavalry"));
    fresh.countries.insert("A".into(), army);
    s.military = fresh;
    s.refresh_research_contexts();
    let units = s.research.countries["A"]
        .context
        .template_units
        .clone()
        .unwrap();
    assert_eq!(units, ["cavalry".to_string()].into());
}

#[test]
fn template_revision_tracks_writes_clones_and_saves() {
    use crate::military_model::TemplateMap;
    let mut a = TemplateMap::default();
    let b = TemplateMap::default();
    assert_ne!(
        a.revision(),
        b.revision(),
        "separate tables never share a revision"
    );
    let r0 = a.revision();
    let _ = a.get("none");
    assert_eq!(a.revision(), r0, "reads do not change it");
    a.insert("t".into(), unit_template("t", "infantry"));
    let r1 = a.revision();
    assert_ne!(r1, r0);
    assert_eq!(
        a.clone().revision(),
        r1,
        "a copy has the same content and revision"
    );
    let json = serde_json::to_string(&a).unwrap();
    let loaded: TemplateMap = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded, a);
    assert_ne!(
        loaded.revision(),
        r1,
        "a loaded table must not match a cached revision"
    );
}

#[test]
fn failed_decision_initialization_is_retried_once_a_day_not_every_hour() {
    let (_, _, cat, rr) = rules();
    let mut s = context_session();
    s.player_country = Some("A".into());
    s.decisions_init_failed.insert("A".into(), (10, "boom".into()));
    s.clock.elapsed_hours = 11;
    s.initialize_decisions(&cat, &rr);
    assert!(
        !s.campaign.decisions.initialized.contains("A"),
        "within 24 h of the failure the country is skipped"
    );
    s.clock.elapsed_hours = 10 + 24;
    s.initialize_decisions(&cat, &rr);
    assert!(s.campaign.decisions.initialized.contains("A"), "retried after a day");
    assert!(!s.decisions_init_failed.contains_key("A"), "a success clears the failure");
}
