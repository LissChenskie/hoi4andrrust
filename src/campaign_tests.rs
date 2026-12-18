//! Authored engine/regression fixtures, not original-game parity experiments.
use crate::{
    campaign::*,
    civil_war::{Share, SplitPlan},
    military_model::{
        CountryArmy, EquipmentDefinition, StatBlock,
        tests::{catalogue, template},
    },
    pdx::parse_pdx,
    research::{ResearchCatalogue, ResearchRules},
    session::GameSession,
};
use std::collections::{BTreeMap, BTreeSet};
fn fixture() -> GameSession {
    let mut w = crate::warfare::tests::world();
    w.states.get_mut(&2).unwrap().owner = Some("A".into());
    w.countries.get_mut("B").unwrap().state_ids.clear();
    w.countries.get_mut("A").unwrap().state_ids.insert(2);
    w.set_province_controller(2, Some("A"));
    w.set_province_controller(3, Some("A"));
    let mut s = GameSession::new(w);
    let mut db = catalogue();
    db.units
        .get_mut("infantry")
        .unwrap()
        .need
        .insert("rifles".into(), 100.);
    db.units
        .get_mut("infantry")
        .unwrap()
        .stats
        .insert("training_time".into(), 1.);
    for (id, arch) in [
        ("rifle", "rifles"),
        ("fighter", "fighter_equipment"),
        ("ship", "destroyer"),
    ] {
        db.equipment.insert(
            id.into(),
            EquipmentDefinition {
                id: id.into(),
                archetype: arch.into(),
                year: 1936,
                active: true,
                buildable: true,
                modular: false,
                cost: 1.,
                source: "authored".into(),
                stats: StatBlock::from([("soft_attack".into(), 1.), ("air_range".into(), 1000.)]),
            },
        );
    }
    s.military = crate::warfare::Warfare::new(db);
    s.military.ai_enabled = false;
    s.military.countries.insert(
        "A".into(),
        CountryArmy {
            templates: BTreeMap::from([("test".into(), template())]).into(),
            manpower_pool: 10001,
            army_xp: 1000.,
            ..Default::default()
        },
    );
    s.military
        .spawn_history("A", "test", 1, "loyal", 1., 1., 0., &s.world)
        .unwrap();
    s.military
        .spawn_history("A", "test", 2, "rebel", 1., 1., 0., &s.world)
        .unwrap();
    s.production
        .country_mut("A")
        .model_stockpile
        .insert("rifle".into(), 101);
    let c = s.research.country_mut("A", 2, &Default::default());
    c.context.tag = "A".into();
    c.context.original_tag = "A".into();
    c.context.variables.insert("paranoia".into(), 0.);
    s.campaign.countries.insert(
        "A".into(),
        CountryPolitics {
            power: Some(100.),
            stability: Some(0.5),
            war_support: Some(0.5),
        },
    );
    s
}
fn run(s: &mut GameSession, b: &str) -> Result<(), String> {
    s.campaign_effects(
        &Context::country("A"),
        &parse_pdx(b).unwrap(),
        "fixture",
        &Default::default(),
        &Default::default(),
    )
}
fn snap(s: &GameSession) -> serde_json::Value {
    serde_json::to_value(s).unwrap()
}
fn plan() -> SplitPlan {
    SplitPlan {
        parent: "A".into(),
        rebel: "D01".into(),
        original_tag: "A".into(),
        ideology: "democratic".into(),
        states: BTreeSet::from([2]),
        divisions: BTreeSet::from([2]),
        commanders: BTreeSet::new(),
        wings: BTreeSet::new(),
        fleets: BTreeSet::new(),
        admirals: BTreeSet::new(),
        production_lines: BTreeSet::new(),
        loyal_capital: 1,
        rebel_capital: 2,
        resources: Share {
            numerator: 1,
            denominator: 3,
        },
        population: Share {
            numerator: 1,
            denominator: 3,
        },
        inherit_flags: false,
        inherit_variables: false,
        inherit_focuses: false,
    }
}
fn add_event(cat: &mut ResearchCatalogue, id: &str, raw: &str) {
    cat.scripts.sources.insert(
        format!("event:{id}:immediate"),
        crate::research_script::ScriptSource {
            kind: "event".into(),
            id: format!("{id}:immediate"),
            source: "authored/events.txt".into(),
            conditions: vec![],
            effects: vec![],
            raw: parse_pdx(raw).unwrap(),
        },
    );
}
#[test]
fn campaign_unsupported_and_invalid_rewards_never_partially_commit() {
    for b in [
        "add_manpower=1 unknown_effect=yes",
        "if={limit={NOT={tag=FROM}} add_manpower=999}",
        "add_manpower=1 if={limit={always=no} unknown_effect=yes}",
        "add_manpower=1 divide_variable={var=paranoia value=0}",
        "add_manpower=-10002",
        "add_stability=NaN",
        "add_equipment_to_stockpile={type=missing amount=1}",
        "if={limit={NOT={unknown_trigger=yes}} add_manpower=999}",
    ] {
        let mut s = fixture();
        let before = snap(&s);
        assert!(run(&mut s, b).is_err(), "{b}");
        assert_eq!(snap(&s), before);
    }
}
/// The shipped 1.15.4 focus files spell branches both `if` and `IF` (about a
/// quarter of them in uppercase); both must behave identically.
#[test]
fn uppercase_branch_keywords_behave_exactly_like_lowercase() {
    for (upper, lower) in [
        (
            "IF={limit={always=no} set_country_flag=wrong} ELSE_IF={limit={always=yes} set_country_flag=right} ELSE={set_country_flag=never}",
            "if={limit={always=no} set_country_flag=wrong} else_if={limit={always=yes} set_country_flag=right} else={set_country_flag=never}",
        ),
        (
            "If={limit={always=no} set_country_flag=wrong} Else={set_country_flag=fallback}",
            "if={limit={always=no} set_country_flag=wrong} else={set_country_flag=fallback}",
        ),
    ] {
        let mut a = fixture();
        let mut b = fixture();
        let before = snap(&a);
        run(&mut a, upper).unwrap();
        run(&mut b, lower).unwrap();
        assert_ne!(snap(&a), before, "the branch effect must really run: {upper}");
        assert_eq!(snap(&a), snap(&b), "{upper}");
    }
}

/// State iterators must distinguish owner from controller; country iterators
/// must exclude the scope country for `*_other_country`.
#[test]
fn scope_iterators_select_by_owner_controller_and_other_country() {
    let mut s = fixture();
    // State 1 stays owned by A but is occupied by B.
    s.world.set_province_controller(1, Some("B"));
    s.military.countries.entry("B".into()).or_default();
    let flagged = |s: &GameSession, flag: &str| -> Vec<u32> {
        s.campaign
            .state_flags
            .iter()
            .filter(|(_, f)| f.contains(flag))
            .map(|(id, _)| *id)
            .collect()
    };
    run(
        &mut s,
        "every_owned_state={set_state_flag=owned} every_controlled_state={set_state_flag=controlled} \
         every_owned_controlled_state={set_state_flag=both} every_state={set_state_flag=all}",
    )
    .unwrap();
    assert_eq!(flagged(&s, "owned"), [1, 2]);
    assert_eq!(flagged(&s, "controlled"), [2]);
    assert_eq!(flagged(&s, "both"), [2]);
    assert_eq!(flagged(&s, "all"), [1, 2]);

    // `random_*` picks exactly one candidate and honours `limit`.
    run(
        &mut s,
        "random_owned_controlled_state={limit={always=yes} set_state_flag=picked} random_state={limit={always=no} set_state_flag=never}",
    )
    .unwrap();
    assert_eq!(flagged(&s, "picked"), [2]);
    assert!(flagged(&s, "never").is_empty());

    let flags = |s: &GameSession, tag: &str| s.military.countries[tag].modifiers.flags.clone();
    run(&mut s, "every_other_country={set_country_flag=other}").unwrap();
    assert!(flags(&s, "B").contains("other") && !flags(&s, "A").contains("other"));
    run(&mut s, "every_country={set_country_flag=everyone}").unwrap();
    assert!(flags(&s, "A").contains("everyone") && flags(&s, "B").contains("everyone"));
}

/// The effect changes the same slot count construction uses as its limit, only
/// in state scope, is atomic with the rest of the script, and survives a save.
#[test]
fn extra_shared_building_slots_change_the_construction_limit_atomically() {
    let mut s = fixture();
    s.base_shared_slots.insert(2, 4);
    s.refresh_research_building_slots();
    let before = s.world.states[&2].shared_building_slots;
    assert_eq!(before, 4);
    run(&mut s, "2={add_extra_state_shared_building_slots=3} 2={add_extra_state_shared_building_slots=2}").unwrap();
    assert_eq!(s.world.states[&2].shared_building_slots, before + 5);
    // Country scope is an error and a failing script leaves nothing behind.
    let snapshot = snap(&s);
    assert!(run(&mut s, "2={add_extra_state_shared_building_slots=1} add_extra_state_shared_building_slots=1").is_err());
    assert_eq!(snap(&s), snapshot);
    // Going below zero is rejected, never wrapped.
    assert!(run(&mut s, "2={add_extra_state_shared_building_slots=-100}").is_err());
    let json = serde_json::to_string(&s).unwrap();
    let mut back: GameSession = serde_json::from_str(&json).unwrap();
    assert_eq!(back.world.states[&2].shared_building_slots, before + 5);
    // A later recomputation (research, occupation) must keep the extra slots.
    back.refresh_research_building_slots();
    assert_eq!(back.world.states[&2].shared_building_slots, before + 5);
}

#[test]
fn army_experience_adds_clamps_to_the_pool_cap_and_is_atomic() {
    let mut s = fixture();
    s.military.countries.get_mut("A").unwrap().army_xp = 100.;
    run(&mut s, "army_experience=50 army_experience=25").unwrap();
    assert_eq!(s.military.countries["A"].army_xp, 175.);
    run(&mut s, "army_experience=100000").unwrap();
    assert_eq!(s.military.countries["A"].army_xp, crate::warfare::ARMY_XP_CAP);
    run(&mut s, "army_experience=-100000").unwrap();
    assert_eq!(s.military.countries["A"].army_xp, 0.);
    s.military.countries.get_mut("A").unwrap().army_xp = 40.;
    let before = snap(&s);
    assert!(run(&mut s, "army_experience=10 army_experience=nonsense").is_err());
    assert_eq!(snap(&s), before, "a failing script must not leak partial experience");
}

/// The idea has a real effect while the timer runs and is gone afterwards; a
/// failing application (unknown consumer) leaves neither idea nor timer.
#[test]
fn timed_idea_applies_now_and_is_removed_exactly_when_due() {
    let mut cat = ResearchCatalogue::default();
    cat.scripts.ideas.insert(
        "boost".into(),
        parse_pdx("modifier={army_attack_factor=0.5}").unwrap(),
    );
    cat.scripts.ideas.insert(
        "inert".into(),
        parse_pdx("modifier={not_implemented=1}").unwrap(),
    );
    let mut s = fixture();
    let base = s.military.divisions[&1].derived.stats.soft_attack;
    let apply = |s: &mut GameSession, script: &str| {
        s.campaign_effects(
            &Context::country("A"),
            &parse_pdx(script).unwrap(),
            "fixture",
            &cat,
            &Default::default(),
        )
    };
    let before = snap(&s);
    assert!(apply(&mut s, "add_timed_idea={idea=inert days=2}").is_err());
    assert_eq!(snap(&s), before, "failed timed idea must leave no timer");
    assert!(apply(&mut s, "add_timed_idea={idea=boost days=0}").is_err());
    assert!(apply(&mut s, "add_timed_idea={idea=boost days=1.5}").is_err());

    apply(&mut s, "add_timed_idea={idea=boost days=2}").unwrap();
    let boosted = s.military.divisions[&1].derived.stats.soft_attack;
    assert!((boosted - base * 1.5).abs() < 1e-9);
    let (br, pr, rr) = (
        crate::construction::BuildingRules::default(),
        crate::production::ProductionRules::default(),
        ResearchRules::default(),
    );
    for _ in 0..47 {
        s.advance_one_hour(&br, &pr, &cat, &rr);
    }
    assert!(
        (s.military.divisions[&1].derived.stats.soft_attack - boosted).abs() < 1e-9,
        "still active just before the deadline"
    );
    for _ in 0..3 {
        s.advance_one_hour(&br, &pr, &cat, &rr);
    }
    assert!(
        (s.military.divisions[&1].derived.stats.soft_attack - base).abs() < 1e-9,
        "removed once the timer ran out"
    );
}

#[test]
fn add_popularity_through_script_keeps_total_and_rejects_uninitialised_countries() {
    let mut s = fixture();
    assert!(run(&mut s, "add_popularity={ideology=fascism popularity=0.1}").is_err());
    s.research.country_mut("A", 0, &Default::default());
    run(
        &mut s,
        "set_popularities={democratic=50 fascism=30 neutrality=20} \
         add_popularity={ideology=fascism popularity=0.1} \
         add_popularity={ideology=communism popularity=0.05}",
    )
    .unwrap();
    let p = s.research.countries["A"].context.party_popularities.clone().unwrap();
    assert!((p.values().sum::<f64>() - 1.).abs() < 1e-9, "{p:?}");
    assert!((p["communism"] - 0.05).abs() < 1e-9);
    assert!(p["fascism"] > 0.4 - 1e-9 - 0.05 && p["fascism"] < 0.4);
    let before = snap(&s);
    assert!(run(&mut s, "add_popularity={ideology=fascism popularity=0.1} add_popularity={ideology=nonsense popularity=0.1}").is_err());
    assert_eq!(snap(&s), before);
}

/// `consumer_goods_factor` from an idea changes the real number of consumer
/// goods factories, and the stored value follows the idea's removal.
#[test]
fn consumer_goods_factor_idea_changes_construction_capacity() {
    let mut cat = ResearchCatalogue::default();
    cat.scripts.ideas.insert(
        "austerity".into(),
        parse_pdx("modifier={consumer_goods_factor=-0.5}").unwrap(),
    );
    let mut s = fixture();
    let economy = &mut s.world.states.get_mut(&2).unwrap().economy;
    economy.civilian_factories = 12;
    economy.military_factories = 8;
    s.construction.entry("A".into()).or_default().policy.consumer_goods_fraction = 0.5;
    let goods = |s: &GameSession| {
        crate::construction::country_capacity(&s.world, "A", s.construction["A"].policy)
            .unwrap()
            .consumer_goods
    };
    let before = goods(&s);
    assert!(before > 0);
    let apply = |s: &mut GameSession, script: &str| {
        s.campaign_effects(
            &Context::country("A"),
            &parse_pdx(script).unwrap(),
            "fixture",
            &cat,
            &Default::default(),
        )
        .unwrap()
    };
    apply(&mut s, "add_ideas=austerity");
    assert_eq!(goods(&s), before / 2, "factor -50% halves the goods factories (floored)");
    apply(&mut s, "remove_ideas=austerity");
    assert_eq!(goods(&s), before);
    // Saves written before this field existed still load.
    let mut json = serde_json::to_value(&s).unwrap();
    json["construction"]["A"]["policy"]
        .as_object_mut()
        .unwrap()
        .remove("consumer_goods_factor");
    let _: GameSession = serde_json::from_value(json).unwrap();
}

/// Stability / war support modifiers shift the value that triggers (and the
/// political power income) read, clamped like the base value.
#[test]
fn stability_and_war_support_modifiers_shift_effective_values() {
    let mut cat = ResearchCatalogue::default();
    cat.scripts.ideas.insert(
        "calm".into(),
        parse_pdx("modifier={stability_factor=0.2 war_support_factor=-0.3}").unwrap(),
    );
    let mut s = fixture();
    {
        let p = s.campaign.countries.get_mut("A").unwrap();
        p.stability = Some(0.5);
        p.war_support = Some(0.5);
    }
    let flags = |s: &GameSession| s.military.countries["A"].modifiers.flags.clone();
    let script = "if={limit={stability>0.6} set_country_flag=stable} \
                  if={limit={war_support<0.3} set_country_flag=tired}";
    let apply = |s: &mut GameSession, script: &str| {
        s.campaign_effects(
            &Context::country("A"),
            &parse_pdx(script).unwrap(),
            "fixture",
            &cat,
            &Default::default(),
        )
        .unwrap()
    };
    apply(&mut s, script);
    assert!(!flags(&s).contains("stable") && !flags(&s).contains("tired"));
    // The idea is staged in the same script: conditions after it see it.
    apply(&mut s, &format!("add_ideas=calm {script}"));
    assert!(flags(&s).contains("stable") && flags(&s).contains("tired"));
    assert_eq!(s.campaign.countries["A"].stability, Some(0.5), "base value untouched");
}

/// `available` gates player selection only; add_ideas applies the idea anyway.
#[test]
fn idea_available_field_does_not_block_script_added_ideas() {
    let mut cat = ResearchCatalogue::default();
    cat.scripts.ideas.insert(
        "gated".into(),
        parse_pdx("available={always=no} modifier={army_attack_factor=0.5}").unwrap(),
    );
    let mut s = fixture();
    let base = s.military.divisions[&1].derived.stats.soft_attack;
    s.campaign_effects(
        &Context::country("A"),
        &parse_pdx("add_ideas=gated").unwrap(),
        "fixture",
        &cat,
        &Default::default(),
    )
    .unwrap();
    assert!((s.military.divisions[&1].derived.stats.soft_attack - base * 1.5).abs() < 1e-9);
}

/// An idea with a `cancel` block disappears once the condition holds; an idea
/// whose condition cannot be evaluated is reported, not silently kept forever.
#[test]
fn idea_cancel_condition_removes_the_idea_daily_and_reports_unevaluable_ones() {
    let mut cat = ResearchCatalogue::default();
    cat.scripts.ideas.insert(
        "temp".into(),
        parse_pdx("cancel={has_global_flag=peace_signed} modifier={army_attack_factor=0.5}").unwrap(),
    );
    cat.scripts.ideas.insert(
        "broken".into(),
        parse_pdx("cancel={no_such_trigger=yes} modifier={army_attack_factor=0.1}").unwrap(),
    );
    let mut s = fixture();
    let base = s.military.divisions[&1].derived.stats.soft_attack;
    s.campaign_effects(
        &Context::country("A"),
        &parse_pdx("add_ideas=temp add_ideas=broken").unwrap(),
        "fixture",
        &cat,
        &Default::default(),
    )
    .unwrap();
    let attack = |s: &GameSession| s.military.divisions[&1].derived.stats.soft_attack;
    assert!((attack(&s) - base * 1.6).abs() < 1e-9);
    let (br, pr, rr) = (
        crate::construction::BuildingRules::default(),
        crate::production::ProductionRules::default(),
        ResearchRules::default(),
    );
    for _ in 0..48 {
        s.advance_one_hour(&br, &pr, &cat, &rr);
    }
    assert!((attack(&s) - base * 1.6).abs() < 1e-9, "condition false: idea stays");
    assert!(s.campaign.idea_cancel_errors.contains_key("A:broken"));
    assert!(!s.campaign.idea_cancel_errors.contains_key("A:temp"));
    s.campaign_effects(
        &Context::country("A"),
        &parse_pdx("set_global_flag=peace_signed").unwrap(),
        "fixture",
        &cat,
        &Default::default(),
    )
    .unwrap();
    for _ in 0..25 {
        s.advance_one_hour(&br, &pr, &cat, &rr);
    }
    assert!((attack(&s) - base * 1.1).abs() < 1e-9, "temp removed, broken kept");
}

/// Cores and claims: both effect scopes, visibility inside the same script,
/// core iterators, ownership triggers, atomic rollback, and save compatibility.
#[test]
fn cores_and_claims_effects_iterators_and_triggers_work_atomically() {
    let mut s = fixture();
    let cores = |s: &GameSession, id: u32| s.world.states[&id].cores.clone();
    let claims = |s: &GameSession, id: u32| s.world.states[&id].claims.clone();
    let flagged = |s: &GameSession, flag: &str| -> Vec<u32> {
        s.campaign
            .state_flags
            .iter()
            .filter(|(_, f)| f.contains(flag))
            .map(|(id, _)| *id)
            .collect()
    };
    // State scope, scope keywords as tags, and staged changes seen by triggers.
    run(
        &mut s,
        "1={add_core_of=ROOT add_core_of=BBB add_claim_by=CCC \
            if={limit={is_core_of=BBB is_claimed_by=CCC} set_state_flag=seen_staged}} \
         add_state_core=2 add_state_claim=1",
    )
    .unwrap();
    assert_eq!(cores(&s, 1).iter().map(String::as_str).collect::<Vec<_>>(), ["A", "BBB"]);
    assert_eq!(cores(&s, 2).iter().map(String::as_str).collect::<Vec<_>>(), ["A"]);
    assert_eq!(claims(&s, 1).iter().map(String::as_str).collect::<Vec<_>>(), ["A", "CCC"]);
    assert_eq!(flagged(&s, "seen_staged"), [1]);

    // Iterators and ownership triggers.
    run(
        &mut s,
        "every_core_state={set_state_flag=core} \
         every_owned_state={if={limit={is_owned_by=ROOT is_owned_and_controlled_by=A} set_state_flag=mine}} \
         if={limit={owns_state=2 NOT={owns_state=999999}} set_country_flag=owns_two}",
    )
    .unwrap();
    assert_eq!(flagged(&s, "core"), [1, 2]);
    assert_eq!(flagged(&s, "mine"), [1, 2]);
    assert!(s.military.countries["A"].modifiers.flags.contains("owns_two"));

    // Removal in both scopes.
    run(&mut s, "remove_state_core=2 remove_state_claim=1 1={remove_core_of=BBB remove_claim_by=CCC}")
        .unwrap();
    assert_eq!(cores(&s, 1).iter().map(String::as_str).collect::<Vec<_>>(), ["A"]);
    assert!(cores(&s, 2).is_empty() && claims(&s, 1).is_empty());

    // A failing script leaves nothing behind; bad arguments are rejected.
    let before = snap(&s);
    assert!(run(&mut s, "1={add_core_of=ZZZ} add_state_core=999999").is_err());
    assert!(run(&mut s, "1={add_core_of=lowercase}").is_err());
    assert!(run(&mut s, "add_core_of=BBB").is_err(), "state scope required");
    assert_eq!(snap(&s), before);

    // Round trip, and saves written before these fields existed still load.
    let json = serde_json::to_value(&s).unwrap();
    let back: GameSession = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(cores(&back, 1), cores(&s, 1));
    let mut old = json;
    for st in old["world"]["states"].as_object_mut().unwrap().values_mut() {
        let obj = st.as_object_mut().unwrap();
        obj.remove("cores");
        obj.remove("claims");
    }
    let loaded: GameSession = serde_json::from_value(old).unwrap();
    assert!(loaded.world.states[&1].cores.is_empty());
}

#[test]
fn focus_reward_storage_predicates_and_faction_effects_match_hoi4() {
    let mut s = fixture();
    let mut cat = ResearchCatalogue::default();
    cat.scripts.opinion_values.insert("good".into(), 25.);
    cat.scripts.wargoal_types.insert("annex_everything".into());
    let apply = |s: &mut GameSession, b: &str| {
        s.campaign_effects(
            &Context::country("A"),
            &parse_pdx(b).unwrap(),
            "fixture",
            &cat,
            &Default::default(),
        )
    };
    let flag = |s: &GameSession, f: &str| s.military.countries["A"].modifiers.flags.contains(f);

    apply(
        &mut s,
        "set_cosmetic_tag=HUN_KINGDOM set_rule={can_create_factions=yes} \
         add_ai_strategy={type=send_volunteers_desire id=B value=200} \
         navy_experience=40 air_experience=30",
    )
    .unwrap();
    assert_eq!(s.campaign.cosmetic_tags["A"], "HUN_KINGDOM");
    assert_eq!(s.campaign.country_rules["A"]["can_create_factions"], "yes");
    assert_eq!(s.campaign.ai_strategies["A"]["send_volunteers_desire:B"], 200.);
    assert_eq!(s.campaign.navy_xp["A"], 40.);
    assert_eq!(s.campaign.air_xp["A"], 30.);

    apply(
        &mut s,
        "if={limit={has_cosmetic_tag=HUN_KINGDOM} set_country_flag=tagged} \
         if={limit={has_rule={rule=can_create_factions value=yes}} set_country_flag=rule} \
         if={limit={has_variable=paranoia} set_country_flag=var} \
         if={limit={exists=B NOT={exists=ZZZ} is_ai=yes} set_country_flag=present}",
    )
    .unwrap();
    for f in ["tagged", "rule", "var", "present"] {
        assert!(flag(&s, f), "missing {f}");
    }

    apply(
        &mut s,
        "add_opinion_modifier={target=B modifier=good} \
         if={limit={has_opinion={target=B value>10}} set_country_flag=likes}",
    )
    .unwrap();
    assert!(s.campaign.opinions["A"]["B"].contains("good"));
    assert!(flag(&s, "likes"));

    apply(
        &mut s,
        "create_wargoal={type=annex_everything target=B expire=0} \
         if={limit={has_wargoal_against=B} set_country_flag=justified}",
    )
    .unwrap();
    assert!(s.campaign.wargoals["A"]["B"].contains("annex_everything"));
    assert!(flag(&s, "justified"));

    apply(
        &mut s,
        "1={add_resource={type=tungsten amount=8} add_resource={type=tungsten amount=-3}}",
    )
    .unwrap();
    assert_eq!(s.world.resources_by_state[&1]["tungsten"], 5);

    // Wars and the any_* condition iterator.
    s.military.wars.insert(("A".into(), "B".into()));
    apply(
        &mut s,
        "if={limit={has_war_with=B} set_country_flag=war} \
         if={limit={any_other_country={tag=B}} set_country_flag=any}",
    )
    .unwrap();
    assert!(flag(&s, "war"));
    assert!(flag(&s, "any"));

    // Factions are created, joined and left in effect order.
    s.world.countries.insert(
        "BBB".into(),
        crate::world::Country {
            tag: "BBB".into(),
            state_ids: BTreeSet::new(),
        },
    );
    apply(
        &mut s,
        "create_faction=AXIS set_faction_name=ALLIES BBB={add_to_faction=A}",
    )
    .unwrap();
    assert_eq!(s.peace.factions["ALLIES"].leader, "A");
    assert!(s.peace.factions["ALLIES"].members.contains("BBB"));
    apply(&mut s, "BBB={remove_from_faction=A}").unwrap();
    assert!(!s.peace.factions["ALLIES"].members.contains("BBB"));

    // Unsupported targets and unknown modifiers stay explicit errors.
    let before = snap(&s);
    assert!(apply(&mut s, "add_opinion_modifier={target=B modifier=missing}").is_err());
    assert!(apply(&mut s, "create_wargoal={type=missing target=B}").is_err());
    assert_eq!(snap(&s), before);
}

/// Display-only effects change nothing and their inner effects never execute.
#[test]
fn tooltip_only_effects_change_nothing_and_do_not_run_inner_effects() {
    let mut a = fixture();
    let mut b = fixture();
    run(
        &mut a,
        "add_manpower=1 custom_effect_tooltip=SOME_KEY show_ideas_tooltip=some_idea unlock_decision_tooltip=some_decision effect_tooltip={unknown_effect=yes add_manpower=999}",
    )
    .unwrap();
    run(&mut b, "add_manpower=1").unwrap();
    assert_eq!(snap(&a), snap(&b));
}

#[test]
fn campaign_reward_changes_real_industry_inventory_and_country_flags() {
    let mut s = fixture();
    run(&mut s,"2={add_building_construction={type=arms_factory level=1 instant_build=yes} owner={add_manpower=7 PREV={set_state_flag=industrial}}} add_equipment_to_stockpile={type=rifle amount=11} set_variable={var=paranoia value=20} add_political_power=-5").unwrap();
    assert_eq!(s.world.country_economy("A").unwrap().military_factories, 1);
    assert_eq!(s.military.countries["A"].manpower_pool, 10008);
    assert_eq!(
        s.production.country("A").unwrap().model_stockpile["rifle"],
        112
    );
    assert!(s.campaign.state_flags[&2].contains("industrial"));
    assert_eq!(s.campaign.countries["A"].power, Some(95.));
}
#[test]
fn campaign_macros_are_bounded_parameterized_and_cannot_inject_source() {
    let mut s = fixture();
    let mut cat = ResearchCatalogue::default();
    cat.scripts
        .effects
        .insert("reward".into(), parse_pdx("add_manpower=$N$").unwrap());
    s.campaign_effects(
        &Context::country("A"),
        &parse_pdx("reward={N=7}").unwrap(),
        "fixture",
        &cat,
        &Default::default(),
    )
    .unwrap();
    assert_eq!(s.military.countries["A"].manpower_pool, 10008);
    let before = snap(&s);
    assert!(
        s.campaign_effects(
            &Context::country("A"),
            &parse_pdx("reward={N=\"1 } add_manpower=999\"}").unwrap(),
            "fixture",
            &cat,
            &Default::default()
        )
        .is_err()
    );
    assert_eq!(snap(&s), before);
    cat.scripts.effects.insert(
        "loop_effect".into(),
        parse_pdx("add_manpower=1 loop_effect=yes").unwrap(),
    );
    assert!(
        s.campaign_effects(
            &Context::country("A"),
            &parse_pdx("loop_effect=yes").unwrap(),
            "fixture",
            &cat,
            &Default::default()
        )
        .is_err()
    );
    assert_eq!(snap(&s), before);
}
#[test]
fn campaign_seeded_randomness_and_iterators_replay() {
    let mut a = fixture();
    let mut b = fixture();
    let script = "every_owned_state={limit={always=yes} add_building_construction={type=arms_factory level=1 instant_build=yes}} random_list={1={add_manpower=1} 2={add_manpower=2}} random_owned_state={set_state_flag=selected}";
    for _ in 0..20 {
        run(&mut a, script).unwrap();
        run(&mut b, script).unwrap();
    }
    assert_eq!(snap(&a), snap(&b));
    assert_eq!(a.world.country_economy("A").unwrap().military_factories, 40);
}
#[test]
fn campaign_failed_scheduled_action_is_quarantined() {
    let mut s = fixture();
    s.campaign
        .schedule(
            1,
            Context::country("A"),
            "bad".into(),
            Payload::Effects(
                parse_pdx("add_manpower=1 divide_variable={var=paranoia value=0}").unwrap(),
            ),
        )
        .unwrap();
    for h in 1..5 {
        s.clock.elapsed_hours = h;
        s.tick_campaign(&Default::default(), &Default::default());
    }
    assert_eq!(s.military.countries["A"].manpower_pool, 10001);
    assert!(s.campaign.queue[&1].blocked.is_some());
}
#[test]
fn campaign_event_choice_is_applied_once_and_delays_use_real_time() {
    let mut s = fixture();
    let mut cat = ResearchCatalogue::default();
    add_event(
        &mut cat,
        "test.1",
        "id=test.1 is_triggered_only=yes fire_only_once=yes immediate={add_to_variable={var=paranoia value=5}} option={name=accept add_manpower=10}",
    );
    s.campaign_effects(
        &Context::country("A"),
        &parse_pdx("country_event={id=test.1 hours=3}").unwrap(),
        "fixture",
        &cat,
        &Default::default(),
    )
    .unwrap();
    for _ in 0..2 {
        s.advance_one_hour(
            &Default::default(),
            &Default::default(),
            &cat,
            &Default::default(),
        );
    }
    assert!(s.campaign.pending.is_empty());
    s.advance_one_hour(
        &Default::default(),
        &Default::default(),
        &cat,
        &Default::default(),
    );
    assert_eq!(s.campaign.pending.len(), 1);
    let id = *s.campaign.pending.keys().next().unwrap();
    s.choose_campaign_event(id, 0, &cat, &Default::default())
        .unwrap();
    assert!(
        s.choose_campaign_event(id, 0, &cat, &Default::default())
            .is_err()
    );
    assert_eq!(
        s.research.country("A").unwrap().context.variables["paranoia"],
        5.
    );
}
#[test]
fn news_event_uses_the_same_delayed_event_pipeline() {
    let mut s = fixture();
    let mut cat = ResearchCatalogue::default();
    add_event(
        &mut cat,
        "news.1",
        "id=news.1 is_triggered_only=yes immediate={add_to_variable={var=news_seen value=3}} option={name=ok add_manpower=7}",
    );
    s.campaign_effects(
        &Context::country("A"),
        &parse_pdx("news_event={id=news.1 days=1}").unwrap(),
        "fixture",
        &cat,
        &Default::default(),
    )
    .unwrap();
    for _ in 0..23 {
        s.advance_one_hour(
            &Default::default(),
            &Default::default(),
            &cat,
            &Default::default(),
        );
    }
    assert!(s.campaign.pending.is_empty());
    s.advance_one_hour(
        &Default::default(),
        &Default::default(),
        &cat,
        &Default::default(),
    );
    assert_eq!(s.campaign.pending.len(), 1);
    assert_eq!(
        s.research.country("A").unwrap().context.variables["news_seen"],
        3.
    );
    let id = *s.campaign.pending.keys().next().unwrap();
    s.choose_campaign_event(id, 0, &cat, &Default::default())
        .unwrap();
}
#[test]
fn campaign_event_recursion_has_a_per_hour_budget() {
    let mut s = fixture();
    let mut cat = ResearchCatalogue::default();
    add_event(
        &mut cat,
        "loop.1",
        "id=loop.1 hidden=yes immediate={country_event={id=loop.1}}",
    );
    s.campaign_effects(
        &Context::country("A"),
        &parse_pdx("country_event={id=loop.1}").unwrap(),
        "fixture",
        &cat,
        &Default::default(),
    )
    .unwrap();
    s.clock.elapsed_hours = 1;
    s.tick_campaign(&cat, &Default::default());
    assert_eq!(s.campaign.next_id, 66);
    assert_eq!(s.campaign.queue.len(), 1);
    s.tick_campaign(&cat, &Default::default());
    assert_eq!(s.campaign.next_id, 66);
}
#[test]
fn campaign_transitive_unsupported_event_blocks_whole_reward() {
    let mut s = fixture();
    let mut cat = ResearchCatalogue::default();
    add_event(
        &mut cat,
        "bad.1",
        "id=bad.1 hidden=yes immediate={unimplemented_purge=yes}",
    );
    let before = snap(&s);
    assert!(
        s.campaign_effects(
            &Context::country("A"),
            &parse_pdx("add_manpower=1 country_event={id=bad.1}").unwrap(),
            "fixture",
            &cat,
            &Default::default()
        )
        .is_err()
    );
    assert_eq!(snap(&s), before);
}
#[test]
fn campaign_clearing_flags_reaches_military_state() {
    let mut s = fixture();
    s.military
        .countries
        .get_mut("A")
        .unwrap()
        .modifiers
        .flags
        .insert("history".into());
    run(&mut s, "clr_country_flag=history set_country_flag=runtime").unwrap();
    assert!(
        !s.military.countries["A"]
            .modifiers
            .flags
            .contains("history")
    );
    assert!(
        s.military.countries["A"]
            .modifiers
            .flags
            .contains("runtime")
    );
    run(&mut s, "clr_country_flag=runtime").unwrap();
    assert!(
        !s.military.countries["A"]
            .modifiers
            .flags
            .contains("runtime")
    );
}
#[test]
fn campaign_spirit_changes_actual_attack_and_unknown_consumer_aborts() {
    let mut s = fixture();
    let mut cat = ResearchCatalogue::default();
    cat.scripts.ideas.insert(
        "spirit".into(),
        parse_pdx("modifier={army_attack_factor=0.5}").unwrap(),
    );
    let before = s.military.divisions[&1].derived.stats.soft_attack;
    s.campaign_effects(
        &Context::country("A"),
        &parse_pdx("add_ideas=spirit").unwrap(),
        "fixture",
        &cat,
        &Default::default(),
    )
    .unwrap();
    assert!((s.military.divisions[&1].derived.stats.soft_attack - before * 1.5).abs() < 1e-9);
    cat.scripts.ideas.insert(
        "inert".into(),
        parse_pdx("modifier={not_implemented=1}").unwrap(),
    );
    let before = snap(&s);
    assert!(
        s.campaign_effects(
            &Context::country("A"),
            &parse_pdx("add_manpower=1 add_ideas=inert").unwrap(),
            "fixture",
            &cat,
            &Default::default()
        )
        .is_err()
    );
    assert_eq!(snap(&s), before);
}
#[test]
fn civil_war_conserves_resources_and_rejects_duplicate_and_invalid_splits() {
    for n in 0..=7 {
        let mut s = fixture();
        let mut p = plan();
        p.resources = Share {
            numerator: n,
            denominator: 7,
        };
        s.military.logistics.countries.insert(
            "A".into(),
            crate::logistics::CountryLogistics {
                fuel: 1000.,
                fuel_capacity: 2000.,
                fuel_capacity_base: Some(2000.),
                convoys: 101,
                ..Default::default()
            },
        );
        s.start_civil_war(&p, &Default::default(), &Default::default())
            .unwrap();
        assert_eq!(
            s.production
                .by_country
                .values()
                .map(|p| p.model_stockpile["rifle"])
                .sum::<u64>(),
            101
        );
        assert_eq!(
            s.military
                .countries
                .values()
                .map(|a| a.manpower_pool)
                .sum::<u64>(),
            10001
        );
        assert_eq!(
            s.military
                .logistics
                .countries
                .values()
                .map(|a| a.convoys)
                .sum::<u64>(),
            101
        );
        assert!(
            (s.military
                .logistics
                .countries
                .values()
                .map(|a| a.fuel)
                .sum::<f64>()
                - 1000.)
                .abs()
                < 1e-9
        );
        assert_eq!(s.military.divisions[&2].country, "D01");
        s.military.validate_references(&s.world).unwrap();
        let before = snap(&s);
        assert!(
            s.start_civil_war(&p, &Default::default(), &Default::default())
                .is_err()
        );
        assert_eq!(snap(&s), before);
    }
    let mut s = fixture();
    let mut p = plan();
    p.divisions.clear();
    let before = snap(&s);
    assert!(
        s.start_civil_war(&p, &Default::default(), &Default::default())
            .is_err()
    );
    assert_eq!(snap(&s), before);
}
#[test]
fn civil_war_either_victor_preserves_stock_and_colliding_production_ids() {
    for winner in ["A", "D01"] {
        let mut s = fixture();
        s.start_civil_war(&plan(), &Default::default(), &Default::default())
            .unwrap();
        for tag in ["A", "D01"] {
            let p = s.production.country_mut(tag);
            p.create_model(
                "rifle",
                crate::production::Equipment::InfantryKit,
                1,
                &Default::default(),
            );
            p.lines[0].partial_ic = 0.25;
        }
        let before = snap(&s);
        assert!(
            s.settle_civil_war("D01", winner, &Default::default(), &Default::default())
                .is_err()
        );
        assert_eq!(snap(&s), before);
        for p in [1, 2, 3] {
            s.world.set_province_controller(p, Some(winner));
        }
        s.settle_civil_war("D01", winner, &Default::default(), &Default::default())
            .unwrap();
        let p = s.production.country(winner).unwrap();
        assert_eq!(p.model_stockpile["rifle"], 101);
        assert_eq!(p.lines.len(), 2);
        assert_ne!(p.lines[0].id, p.lines[1].id);
        assert_eq!(p.lines.iter().map(|l| l.partial_ic).sum::<f64>(), 0.5);
        assert!(s.military.divisions.values().all(|d| d.country == winner));
        s.military.validate_references(&s.world).unwrap();
        assert!(
            s.settle_civil_war("D01", winner, &Default::default(), &Default::default())
                .is_err()
        );
    }
}
#[test]
fn civil_war_queued_transition_survives_save_load_and_replay() {
    let mut s = fixture();
    let cat = ResearchCatalogue::default();
    s.schedule_civil_war(plan(), 3).unwrap();
    for _ in 0..2 {
        s.advance_one_hour(
            &Default::default(),
            &Default::default(),
            &cat,
            &Default::default(),
        );
    }
    let path = std::env::temp_dir().join(format!("hoi-civil-{}.json", std::process::id()));
    s.save_game(&path, &cat).unwrap();
    let mut restored = fixture();
    restored.restore_game(&path, &cat).unwrap();
    for g in [&mut s, &mut restored] {
        for _ in 0..96 {
            g.advance_one_hour(
                &Default::default(),
                &Default::default(),
                &cat,
                &Default::default(),
            );
        }
    }
    assert!(restored.world.countries.contains_key("D01"));
    assert_eq!(
        serde_json::to_value(&s.campaign).unwrap(),
        serde_json::to_value(&restored.campaign).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&s.production).unwrap(),
        serde_json::to_value(&restored.production).unwrap()
    );
    std::fs::remove_file(path).unwrap();
}
#[test]
fn rename_during_recruitment_keeps_reserved_equipment_and_reference() {
    let mut s = fixture();
    let id = s
        .military
        .queue_recruitment("A", "test", 1, &s.world, &mut s.production)
        .unwrap();
    let mut t = template();
    t.name = "renamed".into();
    s.military.save_template("A", Some("test"), t).unwrap();
    assert_eq!(s.military.recruitment[&id].template.name, "renamed");
    for h in 1..=24 {
        s.military
            .tick_hour(&mut s.world, s.clock.date, 12, h, Some("A"));
    }
    assert!(!s.military.countries["A"].templates.contains_key("test"));
    assert!(
        s.military
            .divisions
            .values()
            .all(|d| d.template == "renamed")
    );
}
#[test]
fn mixed_equipment_replenishment_cannot_destroy_existing_infantry() {
    let mut s = fixture();
    let db = std::sync::Arc::make_mut(&mut s.military.catalogue);
    db.units
        .get_mut("tank")
        .unwrap()
        .need
        .insert("tank_equipment".into(), 50.);
    let mut eq = db.equipment["rifle"].clone();
    eq.id = "tank_eq".into();
    eq.archetype = "tank_equipment".into();
    db.equipment.insert(eq.id.clone(), eq);
    let mut t = template();
    t.line.push(crate::military_model::BattalionSlot {
        unit: "tank".into(),
        column: 1,
        row: 0,
    });
    let before = s.military.divisions[&1].hp;
    s.military.save_template("A", Some("test"), t).unwrap();
    for _ in 0..24 {
        s.military.replenish(&mut s.production);
    }
    assert!(s.military.divisions[&1].hp >= before);
    assert!(s.military.divisions[&1].fighting());
}
#[test]
fn equipment_speed_modifier_reaches_preview_and_actual_inventory() {
    let mut db = catalogue();
    let u = db.units.get_mut("tank").unwrap();
    u.need.insert("tank_equipment".into(), 50.);
    u.equipment_speed_multiplier = true;
    u.stats.insert("maximum_speed".into(), 0.);
    db.equipment.insert(
        "model".into(),
        EquipmentDefinition {
            id: "model".into(),
            archetype: "tank_equipment".into(),
            year: 1936,
            active: true,
            buildable: true,
            modular: false,
            cost: 1.,
            source: "authored".into(),
            stats: StatBlock::from([("maximum_speed".into(), 12.)]),
        },
    );
    let mut t = template();
    t.line[0].unit = "tank".into();
    let mut m = crate::military_model::MilitaryModifiers::default();
    m.equipment.insert(
        "tank_equipment".into(),
        StatBlock::from([("maximum_speed".into(), 0.5)]),
    );
    assert_eq!(db.aggregate(&t, &m, None).unwrap().stats.speed, 18.);
    assert_eq!(
        db.aggregate(&t, &m, Some(&BTreeMap::from([("model".into(), 50)])))
            .unwrap()
            .stats
            .speed,
        18.
    );
}

#[test]
fn civil_war_transfers_real_air_navy_training_and_construction_without_cloning() {
    let mut s = fixture();
    let mut p = plan();
    s.military.air.wings.insert(
        1,
        crate::air_warfare::AirWing {
            id: 1,
            name: "wing".into(),
            country: "A".into(),
            model: "fighter".into(),
            base: 2,
            planes: 37,
            target_planes: 50,
            mission: crate::air_warfare::AirMission::Standby,
            region: None,
            sorties: 0,
            losses: 0,
        },
    );
    s.military.air.next_id = 1;
    p.wings.insert(1);
    s.military.naval.task_forces.insert(
        1,
        crate::naval_warfare::NavalTaskForce {
            id: 1,
            country: "A".into(),
            name: "fleet".into(),
            base: 2,
            mission: crate::naval_warfare::NavalMission::Hold,
            regions: BTreeSet::new(),
            ships: vec![crate::naval_warfare::NavalShip {
                name: "ship".into(),
                model: "ship".into(),
                definition: "ship".into(),
                variant: None,
                strength: 0.75,
            }],
        },
    );
    s.military.naval.next_id = 1;
    p.fleets.insert(1);
    let job = s
        .military
        .queue_recruitment("A", "test", 2, &s.world, &mut s.production)
        .unwrap();
    s.military.recruitment.get_mut(&job).unwrap().training_hours = 5.;
    s.construction_queues.entry(2).or_default().push_back(
        crate::construction::ConstructionProject {
            builder: None,
            building: crate::construction::BuildingType::MilitaryFactory,
            progress: 17.,
            cost: 100.,
        },
    );
    s.construction
        .get_mut("A")
        .unwrap()
        .policy
        .consumer_goods_fraction = 0.2;
    let men =
        s.military.countries["A"].manpower_pool + u64::from(s.military.recruitment[&job].manpower);
    s.start_civil_war(&p, &Default::default(), &Default::default())
        .unwrap();
    assert_eq!(s.military.air.wings[&1].country, "D01");
    assert_eq!(s.military.air.wings[&1].planes, 37);
    assert_eq!(s.military.naval.task_forces[&1].country, "D01");
    assert_eq!(s.military.naval.task_forces[&1].ships[0].strength, 0.75);
    assert_eq!(s.military.recruitment[&job].country, "D01");
    assert_eq!(s.military.recruitment[&job].training_hours, 5.);
    assert_eq!(
        s.military
            .countries
            .values()
            .map(|a| a.manpower_pool)
            .sum::<u64>()
            + u64::from(s.military.recruitment[&job].manpower),
        men
    );
    assert_eq!(
        s.production
            .by_country
            .values()
            .map(|p| p.model_stockpile["rifle"])
            .sum::<u64>()
            + u64::from(s.military.recruitment[&job].equipment["rifle"]),
        101
    );
    assert_eq!(s.construction_queues[&2][0].builder.as_deref(), Some("D01"));
    assert_eq!(s.construction_queues[&2][0].progress, 17.);
    assert_eq!(s.construction["D01"].policy.consumer_goods_fraction, 0.2);
}

#[test]
fn political_setters_government_and_popularity_affect_real_conditions_atomically() {
    let mut s = fixture();
    let cat = ResearchCatalogue::default();
    let rules = ResearchRules::default();
    s.campaign.countries.get_mut("A").unwrap().power = None;
    let b=parse_pdx("set_political_power=75 set_stability=0.8 set_war_support=0.6 set_popularities={democratic=30 neutrality=70} set_politics={ruling_party=democratic elections_allowed=no name=party_short long_name=party_long}").unwrap();
    s.campaign_effects(&Context::country("A"), &b, "authored", &cat, &rules)
        .unwrap();
    assert_eq!(s.campaign.countries["A"].power, Some(75.));
    assert!(s.campaign_conditions(&Context::country("A"),&parse_pdx("has_government=democratic has_elections=no has_stability>0.7 has_war_support>0.5 has_political_power>50 democratic>0.2").unwrap(),&cat,&rules).unwrap());
    assert_eq!(
        s.research.countries["A"].context.party_names["democratic"]
            .0
            .as_deref(),
        Some("party_short")
    );
    let before = snap(&s);
    assert!(
        s.campaign_effects(
            &Context::country("A"),
            &parse_pdx("add_political_power=3 set_popularities={democratic=12 neutrality=70}")
                .unwrap(),
            "authored",
            &cat,
            &rules
        )
        .is_err()
    );
    assert_eq!(snap(&s), before);
    // No fake election scheduler: unsupported timer changes still block.
    assert!(
        s.campaign_effects(
            &Context::country("A"),
            &parse_pdx("set_politics={last_election=1936.1.1 election_frequency=48}").unwrap(),
            "authored",
            &cat,
            &rules
        )
        .is_err()
    );
}

fn dynamic_cat() -> ResearchCatalogue {
    let mut cat = ResearchCatalogue::default();
    cat.scripts.defines.extend([
        (
            "NDefines.NPolitics.BASE_POLITICAL_POWER_INCREASE".into(),
            2.,
        ),
        ("NDefines.NCountry.POLITICAL_POWER_LOWER_CAP".into(), -500.),
        ("NDefines.NCountry.POLITICAL_POWER_UPPER_CAP".into(), 2000.),
    ]);
    cat.scripts.dynamic_modifiers.insert("authored".into(),parse_pdx("enable={has_country_flag=enabled} remove_trigger={has_country_flag=remove} political_power_gain=var:ROOT.bonus?0 research_speed_factor=0.2 army_attack_factor=0.1").unwrap());
    cat
}
fn dynamic_run(s: &mut GameSession, cat: &ResearchCatalogue, txt: &str) -> Result<(), String> {
    s.campaign_effects(
        &Context::country("A"),
        &parse_pdx(txt).unwrap(),
        "authored/dynamic",
        cat,
        &Default::default(),
    )
}
#[test]
fn dynamic_country_modifier_updates_actual_consumers_and_enable_remove_conditions() {
    let mut s = fixture();
    let cat = dynamic_cat();
    dynamic_run(
        &mut s,
        &cat,
        "set_variable={var=bonus value=0.5} add_dynamic_modifier={modifier=authored days=2}",
    )
    .unwrap();
    assert_eq!(
        s.research.countries["A"].modifier("research_speed_factor"),
        0.
    );
    assert!(
        s.campaign_conditions(
            &Context::country("A"),
            &parse_pdx("has_dynamic_modifier=authored").unwrap(),
            &cat,
            &Default::default()
        )
        .unwrap()
    );
    dynamic_run(&mut s, &cat, "set_country_flag=enabled").unwrap();
    s.tick_dynamic_modifiers(&cat, &Default::default());
    assert_eq!(
        s.research.countries["A"].modifier("research_speed_factor"),
        0.2
    );
    assert!(
        (s.military.countries["A"]
            .modifiers
            .value("army_attack_factor")
            - 0.1)
            .abs()
            < 1e-9
    );
    assert_eq!(s.political_income("A", &cat).unwrap().net, 2.5);
    dynamic_run(&mut s, &cat, "set_variable={var=bonus value=1.5}").unwrap();
    s.clock.elapsed_hours += 24;
    s.tick_dynamic_modifiers(&cat, &Default::default());
    assert_eq!(s.political_income("A", &cat).unwrap().net, 3.5);
    dynamic_run(&mut s, &cat, "set_country_flag=remove").unwrap();
    s.tick_dynamic_modifiers(&cat, &Default::default());
    assert!(!s.campaign.dynamic_modifiers["A"].contains_key("authored"));
    assert_eq!(
        s.research.countries["A"].modifier("research_speed_factor"),
        0.
    );
}
#[test]
fn timed_dynamic_modifier_renews_without_stacking_and_survives_save_then_expires() {
    let mut s = fixture();
    let cat = dynamic_cat();
    dynamic_run(
        &mut s,
        &cat,
        "set_country_flag=enabled add_dynamic_modifier={modifier=authored days=2}",
    )
    .unwrap();
    assert_eq!(
        s.campaign.dynamic_modifiers["A"]["authored"].expires,
        Some(48)
    );
    s.clock.elapsed_hours = 24;
    dynamic_run(
        &mut s,
        &cat,
        "add_dynamic_modifier={modifier=authored days=2}",
    )
    .unwrap();
    assert_eq!(
        s.campaign.dynamic_modifiers["A"]["authored"].expires,
        Some(72)
    );
    assert_eq!(
        s.research.countries["A"].modifier("research_speed_factor"),
        0.2
    );
    let db = s.military.catalogue.clone();
    let bytes = serde_json::to_vec(&s).unwrap();
    s = serde_json::from_slice(&bytes).unwrap();
    s.military.catalogue = db;
    s.clock.elapsed_hours = 48;
    s.tick_dynamic_modifiers(&cat, &Default::default());
    assert_eq!(
        s.research.countries["A"].modifier("research_speed_factor"),
        0.2
    );
    s.clock.elapsed_hours = 72;
    s.tick_dynamic_modifiers(&cat, &Default::default());
    assert_eq!(
        s.research.countries["A"].modifier("research_speed_factor"),
        0.
    );
    assert_eq!(
        s.military.countries["A"]
            .modifiers
            .value("army_attack_factor"),
        0.
    );
}
#[test]
fn unsupported_dynamic_consumers_targeted_scope_and_bad_duration_are_atomic() {
    let mut s = fixture();
    let mut cat = dynamic_cat();
    cat.scripts
        .dynamic_modifiers
        .insert("bad".into(), parse_pdx("unknown_modifier=1").unwrap());
    for script in [
        "add_political_power=3 add_dynamic_modifier={modifier=bad}",
        "add_political_power=3 add_dynamic_modifier={modifier=authored scope=B}",
        "add_political_power=3 add_dynamic_modifier={modifier=authored days=-1}",
    ] {
        let before = snap(&s);
        assert!(dynamic_run(&mut s, &cat, script).is_err());
        assert_eq!(snap(&s), before);
    }
}
#[test]
fn failed_dynamic_refresh_removes_stale_bonuses_and_blocks_unverified_pp_income() {
    let mut s = fixture();
    let mut cat = dynamic_cat();
    dynamic_run(
        &mut s,
        &cat,
        "set_country_flag=enabled add_dynamic_modifier={modifier=authored}",
    )
    .unwrap();
    cat.scripts.dynamic_modifiers.insert(
        "authored".into(),
        parse_pdx("political_power_gain=unknown_variable").unwrap(),
    );
    s.tick_dynamic_modifiers(&cat, &Default::default());
    assert!(
        s.campaign.dynamic_modifiers["A"]["authored"]
            .blocked
            .is_some()
    );
    assert_eq!(
        s.research.countries["A"].modifier("research_speed_factor"),
        0.
    );
    assert!(s.political_income("A", &cat).is_err());
    dynamic_run(&mut s, &cat, "remove_dynamic_modifier={modifier=authored}").unwrap();
    assert_eq!(s.political_income("A", &cat).unwrap().net, 2.);
}

#[test]
fn active_dynamic_modifiers_require_explicit_split_inheritance_instead_of_leaking() {
    let mut s = fixture();
    let cat = dynamic_cat();
    dynamic_run(
        &mut s,
        &cat,
        "set_country_flag=enabled add_dynamic_modifier={modifier=authored}",
    )
    .unwrap();
    let before = snap(&s);
    assert!(
        s.start_civil_war(&plan(), &Default::default(), &Default::default())
            .unwrap_err()
            .contains("inheritance")
    );
    assert_eq!(snap(&s), before);
}

#[test]
fn dynamic_expiry_is_hourly_even_when_modifier_was_added_between_midnights() {
    let mut s = fixture();
    let cat = dynamic_cat();
    s.clock.elapsed_hours = 7;
    dynamic_run(
        &mut s,
        &cat,
        "set_country_flag=enabled add_dynamic_modifier={modifier=authored days=1}",
    )
    .unwrap();
    s.clock.elapsed_hours = 30;
    s.tick_campaign(&cat, &Default::default());
    assert_eq!(
        s.research.countries["A"].modifier("research_speed_factor"),
        0.2
    );
    s.clock.elapsed_hours = 31;
    s.tick_campaign(&cat, &Default::default());
    assert_eq!(
        s.research.countries["A"].modifier("research_speed_factor"),
        0.
    );
    assert_eq!(
        s.military.countries["A"]
            .modifiers
            .value("army_attack_factor"),
        0.
    );
}

#[test]
fn independent_historical_dynamic_effect_replays_once_after_military_initialization() {
    let mut s = fixture();
    let cat = dynamic_cat();
    dynamic_run(&mut s, &cat, "set_country_flag=enabled").unwrap();
    let job = crate::research::DeferredEffect {
        source: "history/A.txt".into(),
        field: "add_dynamic_modifier".into(),
        reason: "Research-only consumer".into(),
        payload: parse_pdx("add_dynamic_modifier={modifier=authored days=2}").unwrap(),
    };
    s.research
        .countries
        .get_mut("A")
        .unwrap()
        .pending_effects
        .push(job);
    assert!(s.political_income("A", &cat).is_err());
    s.initialize_campaign_dynamic_history(&cat, &Default::default());
    assert!(s.research.countries["A"].pending_effects.is_empty());
    assert_eq!(
        s.research.countries["A"].modifier("research_speed_factor"),
        0.2
    );
    s.clock.elapsed_hours = 10;
    s.initialize_campaign_dynamic_history(&cat, &Default::default());
    assert_eq!(
        s.campaign.dynamic_modifiers["A"]["authored"].expires,
        Some(48)
    );
}

fn hook_catalogue(raw: &str) -> ResearchCatalogue {
    let mut cat = ResearchCatalogue::default();
    for e in parse_pdx(raw).unwrap() {
        cat.scripts
            .on_actions
            .entry(e.key.clone())
            .or_default()
            .push(crate::research_script::ScriptSource {
                kind: "on_action".into(),
                id: e.key.clone(),
                source: "authored civil-war hooks".into(),
                conditions: vec![],
                effects: vec![],
                raw: e.block().unwrap().to_vec(),
            });
    }
    cat
}
#[test]
fn typed_civil_war_calls_both_governments_and_before_after_annex_at_real_boundaries() {
    let mut s = fixture();
    s.research
        .country_mut("A", 0, &Default::default())
        .context
        .ideology = Some("neutrality".into());
    let cat = hook_catalogue(
        "on_government_change={effect={set_country_flag=government_called}} on_ruling_party_change_immediate={effect={if={limit={check_variable={old_ideology_token=token:neutrality}} set_country_flag=old_parent_ideology}}} on_civil_war_end_before_annexation={effect={set_country_flag=before_annex FROM={add_equipment_to_stockpile={type=rifle amount=7}}}} on_annex={effect={if={limit={FROM={tag=D01}} set_country_flag=annexed_from_identity}}} on_civil_war_end={effect={set_country_flag=civil_end}}",
    );
    s.start_civil_war(&plan(), &cat, &Default::default())
        .unwrap();
    for t in ["A", "D01"] {
        assert!(
            s.research
                .country(t)
                .unwrap()
                .flags
                .contains("government_called")
        );
        assert!(
            s.research
                .country(t)
                .unwrap()
                .flags
                .contains("old_parent_ideology")
        );
    }
    for p in [1, 2, 3] {
        s.world.set_province_controller(p, Some("A"));
    }
    s.settle_civil_war("D01", "A", &cat, &Default::default())
        .unwrap();
    assert_eq!(
        s.production.country("A").unwrap().model_stockpile["rifle"],
        108
    );
    for k in ["before_annex", "annexed_from_identity", "civil_end"] {
        assert!(s.research.country("A").unwrap().flags.contains(k));
    }
    assert!(s.campaign.queue.values().all(|a| a.blocked.is_none()));
}
#[test]
fn failed_pre_annex_callback_or_staged_overflow_cannot_reward_or_destroy_loser() {
    for overflow in [false, true] {
        let mut s = fixture();
        let base = ResearchCatalogue::default();
        s.start_civil_war(&plan(), &base, &Default::default())
            .unwrap();
        for p in [1, 2, 3] {
            s.world.set_province_controller(p, Some("A"));
        }
        if overflow {
            s.military.countries.get_mut("A").unwrap().manpower_pool = u64::MAX - 1;
            s.military.countries.get_mut("D01").unwrap().manpower_pool = 1;
        }
        let cat = hook_catalogue(if overflow {
            "on_civil_war_end_before_annexation={effect={add_political_power=9 add_manpower=1}} on_annex={effect={set_country_flag=post}}"
        } else {
            "on_civil_war_end_before_annexation={effect={add_political_power=9 divide_variable={var=zero value=0}}} on_annex={effect={set_country_flag=post}}"
        });
        let before = snap(&s);
        assert!(
            s.settle_civil_war("D01", "A", &cat, &Default::default())
                .is_err()
        );
        assert_eq!(before, snap(&s));
    }
}
#[test]
fn post_annex_callback_failure_is_saved_and_not_repeated() {
    let mut s = fixture();
    let cat = hook_catalogue(
        "on_annex={effect={add_political_power=17 divide_variable={var=zero value=0}}} on_civil_war_end={effect={set_country_flag=after}}",
    );
    s.start_civil_war(&plan(), &cat, &Default::default())
        .unwrap();
    for p in [1, 2, 3] {
        s.world.set_province_controller(p, Some("A"));
    }
    s.settle_civil_war("D01", "A", &cat, &Default::default())
        .unwrap();
    assert!(s.campaign.inactive.contains("D01"));
    let power = s.campaign.countries["A"].power;
    assert_eq!(
        s.campaign
            .queue
            .values()
            .filter(|a| a.blocked.is_some())
            .count(),
        1
    );
    let bytes = serde_json::to_vec(&s).unwrap();
    s = serde_json::from_slice(&bytes).unwrap();
    s.flush_simulation_hooks(&cat, &Default::default());
    assert_eq!(s.campaign.countries["A"].power, power);
    assert!(!s.research.country("A").unwrap().flags.contains("after"));
    s.campaign
        .validate(&s.world, s.clock.elapsed_hours)
        .unwrap();
}

#[test]
fn has_government_is_false_when_ruling_ideology_unknown() {
    let s = fixture();
    let cat = ResearchCatalogue::default();
    // Country "A" in the fixture has no ruling ideology; the predicate must
    // evaluate to false instead of failing the whole script.
    let v = s
        .campaign_conditions(
            &Context::country("A"),
            &parse_pdx("has_government=fascism").unwrap(),
            &cat,
            &Default::default(),
        )
        .unwrap();
    assert!(!v);
}

#[test]
fn has_game_rule_compares_loaded_option_and_degrades_to_false() {
    let mut s = fixture();
    let cat = ResearchCatalogue::default();
    s.research
        .country_mut("A", 0, &Default::default())
        .context
        .rules
        .insert("test_rule".into(), "DEFAULT".into());
    let eval = |src: &str| {
        s.campaign_conditions(
            &Context::country("A"),
            &parse_pdx(src).unwrap(),
            &cat,
            &Default::default(),
        )
    };
    assert!(eval("has_game_rule={rule=test_rule option=DEFAULT}").unwrap());
    assert!(!eval("has_game_rule={rule=test_rule option=HISTORICAL}").unwrap());
    assert!(!eval("has_game_rule={rule=missing_rule option=DEFAULT}").unwrap());
}

#[test]
fn tag_and_is_subject_predicates_resolve() {
    let s = fixture();
    let cat = ResearchCatalogue::default();
    let eval = |src: &str| {
        s.campaign_conditions(
            &Context::country("A"),
            &parse_pdx(src).unwrap(),
            &cat,
            &Default::default(),
        )
    };
    assert!(eval("TAG = A").unwrap());
    assert!(!eval("TAG = B").unwrap());
    // Country "A" in the fixture is not a subject.
    assert!(eval("is_subject = no").unwrap());
    assert!(!eval("is_subject = yes").unwrap());
}

#[test]
fn character_roster_predicates_degrade_to_false() {
    let s = fixture();
    let cat = ResearchCatalogue::default();
    let eval = |src: &str| {
        s.campaign_conditions(
            &Context::country("A"),
            &parse_pdx(src).unwrap(),
            &cat,
            &Default::default(),
        )
    };
    // The character roster is not imported, so these predicates degrade to
    // false instead of failing the whole script evaluation.
    assert!(!eval("has_character = A_someone").unwrap());
    assert!(!eval("has_country_leader_with_trait = A_someone").unwrap());
    assert!(!eval("is_country_leader = yes").unwrap());
    assert!(eval("is_country_leader = no").unwrap());
    assert!(
        !eval("has_country_leader = { ruling_only = yes character = A_someone }")
            .unwrap()
    );
}

#[test]
fn check_variable_with_unknown_scoped_variable_is_false() {
    let s = fixture();
    let cat = ResearchCatalogue::default();
    let v = s
        .campaign_conditions(
            &Context::country("A"),
            &parse_pdx("check_variable = { ETH.host_nation = ENG }").unwrap(),
            &cat,
            &Default::default(),
        )
        .unwrap();
    assert!(!v);
}

#[test]
fn event_target_scope_is_saved_and_resolved() {
    let mut s = fixture();
    let cat = ResearchCatalogue::default();
    s.campaign_effects(
        &Context::country("A"),
        &parse_pdx("save_event_target_as=tgt").unwrap(),
        "fixture",
        &cat,
        &Default::default(),
    )
    .unwrap();
    assert!(
        s.campaign.event_targets.contains_key("tgt"),
        "event target must be saved"
    );
    // `tag = event_target:tgt` resolves to the saved Country("A") scope.
    s.campaign_effects(
        &Context::country("A"),
        &parse_pdx("if={limit={tag=event_target:tgt} set_global_flag=G3}").unwrap(),
        "fixture",
        &cat,
        &Default::default(),
    )
    .unwrap();
    assert!(s.research.global_flags.contains(&"G3".to_string()));
    // A saved scope block runs its effects in the saved scope.
    s.campaign_effects(
        &Context::country("A"),
        &parse_pdx("event_target:tgt = { set_global_flag=G2 }").unwrap(),
        "fixture",
        &cat,
        &Default::default(),
    )
    .unwrap();
    assert!(s.research.global_flags.contains(&"G2".to_string()));
}

#[test]
fn transfer_state_moves_owner_and_control() {
    let mut s = fixture();
    let cat = ResearchCatalogue::default();
    s.campaign_effects(
        &Context::country("B"),
        &parse_pdx("transfer_state = 2").unwrap(),
        "fixture",
        &cat,
        &Default::default(),
    )
    .unwrap();
    assert_eq!(
        s.world.states.get(&2).unwrap().owner.as_deref(),
        Some("B")
    );
}
