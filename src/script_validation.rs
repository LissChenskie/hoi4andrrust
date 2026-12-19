//! Shared structural effect checks for runtime and the local compatibility audit.
//! Structural acceptance is not runtime or native-game behavioral verification.
use crate::{
    pdx::{self, Entry, Value},
    research::ResearchCatalogue,
};
use std::collections::{BTreeMap, BTreeSet};
const STEPS: usize = 10000;
/// Scope iterators the executor implements. Validator, executor and the
/// compatibility report all use this one list so they cannot disagree.
/// Core iterators read `State::cores`, loaded from the state history files.
pub const SCOPE_ITERATORS: &[&str] = &[
    "every_country",
    "random_country",
    "every_other_country",
    "random_other_country",
    "every_owned_state",
    "random_owned_state",
    "every_controlled_state",
    "random_controlled_state",
    "every_owned_controlled_state",
    "random_owned_controlled_state",
    "every_core_state",
    "random_core_state",
    "every_state",
    "random_state",
    "any_country",
    "any_other_country",
    "any_owned_state",
    "any_controlled_state",
    "any_owned_controlled_state",
    "any_core_state",
    "any_state",
    "any_allied_country",
    "any_enemy_country",
    "any_neighbor_country",
    "any_subject_country",
];

/// Idea IDs named by `add_ideas` / `remove_ideas` / `swap_ideas`.
pub fn idea_ids(e: &Entry) -> Result<Vec<&str>, String> {
    if e.key == "swap_ideas" {
        fields(e, &["add_idea", "remove_idea"])?;
        body(e)?.iter().map(atom).collect()
    } else if let Some(a) = e.atom() {
        Ok(vec![a])
    } else {
        Ok(body(e)?.iter().map(|e| e.key.as_str()).collect())
    }
}

/// An idea can be applied only if every part of its definition has a consumer
/// in the simulation; otherwise the effect would silently do nothing.
/// Shared by the executor and the validator so reports match runtime.
pub fn check_idea(cat: &ResearchCatalogue, id: &str) -> Result<(), String> {
    let raw = cat.scripts.ideas.get(id).ok_or("Unknown idea")?;
    for f in raw {
        if f.key == "modifier" {
            for v in body(f)? {
                if crate::research::modifier_consumer(&v.key).is_none()
                    || v.atom()
                        .and_then(|v| v.parse::<f64>().ok())
                        .is_none_or(|v| !v.is_finite())
                {
                    return Err(format!("Missing modifier consumer {}", v.key));
                }
            }
        } else if ![
            "research_bonus",
            "picture",
            "name",
            "desc",
            "allowed",
            // `available` only gates when a player may pick the idea (advisors,
            // companies, laws); script effects such as add_ideas bypass it.
            // Assumption, unverified against the original engine.
            "available",
            // Evaluated daily by GameSession::tick_idea_cancels, which removes the idea
            // once the condition holds.
            "cancel",
            "visible",
            "cost",
            "removal_cost",
            "allowed_civil_war",
        ]
        .contains(&f.key.as_str())
        {
            return Err(format!("Unsupported idea semantics {}", f.key));
        }
    }
    Ok(())
}

pub fn is_scope_iterator(key: &str) -> bool {
    SCOPE_ITERATORS.contains(&key)
}

pub fn body(e: &Entry) -> Result<&[Entry], String> {
    e.block().ok_or_else(|| format!("{} needs a block", e.key))
}
pub fn atom(e: &Entry) -> Result<&str, String> {
    e.atom().ok_or_else(|| format!("{} needs an atom", e.key))
}
pub fn field<'a>(b: &'a [Entry], k: &str) -> Result<&'a str, String> {
    pdx::atom(b, k).ok_or_else(|| format!("Missing {k}"))
}
pub fn fields(e: &Entry, allowed: &[&str]) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for f in body(e)? {
        if !allowed.contains(&f.key.as_str()) || !seen.insert(&f.key) || f.operator != "=" {
            return Err(format!("Unsupported/duplicate field {}", f.key));
        }
    }
    Ok(())
}
pub fn instantiate(raw: &[Entry], call: &Entry) -> Result<Vec<Entry>, String> {
    let mut args = BTreeMap::new();
    if let Some(b) = call.block() {
        for e in b {
            if e.operator != "=" || args.insert(e.key.clone(), atom(e)?.to_string()).is_some() {
                return Err("Invalid script parameters".into());
            }
        }
    } else if call.atom() != Some("yes") {
        return Err("Expected scripted effect=yes or parameter block".into());
    }
    fn sub(s: &str, a: &BTreeMap<String, String>) -> Result<String, String> {
        let mut r = s;
        let mut o = String::new();
        while let Some(i) = r.find('$') {
            o.push_str(&r[..i]);
            r = &r[i + 1..];
            let j = r.find('$').ok_or("Unclosed parameter")?;
            o.push_str(a.get(&r[..j]).ok_or("Missing script parameter")?);
            r = &r[j + 1..];
            if o.len() > 65536 {
                return Err("Parameter expansion limit".into());
            }
        }
        o.push_str(r);
        Ok(o)
    }
    fn walk(b: &[Entry], a: &BTreeMap<String, String>, d: usize) -> Result<Vec<Entry>, String> {
        if d > 64 {
            return Err("Parameter nesting limit".into());
        }
        b.iter()
            .map(|e| {
                let mut x = e.clone();
                x.key = sub(&e.key, a)?;
                x.value = match &e.value {
                    Some(Value::Atom(s)) => Some(Value::Atom(sub(s, a)?)),
                    Some(Value::Block(b)) => Some(Value::Block(walk(b, a, d + 1)?)),
                    None => None,
                };
                Ok(x)
            })
            .collect()
    }
    walk(raw, &args, 0)
}
pub fn event(cat: &ResearchCatalogue, id: &str) -> Result<(String, Vec<Entry>), String> {
    cat.scripts
        .sources
        .values()
        .find(|s| s.kind == "event" && pdx::atom(&s.raw, "id") == Some(id))
        .map(|s| (s.source.clone(), s.raw.clone()))
        .ok_or_else(|| format!("Unknown event {id}"))
}
pub fn check_event(raw: &[Entry]) -> Result<(), String> {
    for e in raw {
        if ![
            "id",
            "title",
            "desc",
            "picture",
            "is_triggered_only",
            "fire_only_once",
            "hidden",
            "trigger",
            "immediate",
            "option",
        ]
        .contains(&e.key.as_str())
        {
            return Err(format!("Unsupported event semantics {}", e.key));
        }
    }
    if pdx::atom(raw, "hidden") == Some("yes") && raw.iter().any(|e| e.key == "option") {
        return Err("Hidden event automatic choices unsupported".into());
    }
    Ok(())
}
/// Flatten possible on-action effects for structural checks only. Random
/// entries become event references here; runtime still performs the real draw.
pub fn on_action_dependencies(raw: &[Entry]) -> Result<Vec<Entry>, String> {
    let mut result = Vec::new();
    for e in raw {
        if e.operator != "=" {
            return Err("Invalid on-action operator".into());
        }
        match e.key.as_str() {
            "effect" => result.extend_from_slice(body(e)?),
            "random_events" => {
                for entry in body(e)? {
                    let weight = entry
                        .key
                        .parse::<u64>()
                        .map_err(|_| "Invalid random event weight")?;
                    if entry.operator != "=" {
                        return Err("Invalid random event operator".into());
                    }
                    let id = atom(entry)?;
                    if weight == 0 || id == "0" {
                        continue;
                    }
                    result.push(Entry {
                        key: "country_event".into(),
                        operator: "=".into(),
                        span: entry.span.clone(),
                        value: Some(pdx::Value::Block(vec![Entry {
                            key: "id".into(),
                            operator: "=".into(),
                            span: entry.span.clone(),
                            value: Some(pdx::Value::Atom(id.into())),
                        }])),
                    });
                }
            }
            key => return Err(format!("Unsupported on-action field {key}")),
        }
    }
    Ok(result)
}
/// Country-scoped dynamic modifiers with real registered consumers only.
pub fn dynamic_definition<'a>(cat: &'a ResearchCatalogue, id: &str) -> Result<&'a [Entry], String> {
    let raw = cat
        .scripts
        .dynamic_modifiers
        .get(id)
        .ok_or_else(|| format!("Missing dynamic modifier {id}"))?;
    for e in raw {
        if e.operator != "=" {
            return Err(format!("Invalid dynamic modifier operator {}", e.key));
        }
        match e.key.as_str() {
            "icon" | "custom_modifier_tooltip" => {
                atom(e)?;
            }
            "enable" | "remove_trigger" => {
                body(e)?;
            }
            key if crate::research::modifier_consumer(key).is_some() => {
                atom(e)?;
            }
            key => return Err(format!("Unsupported dynamic modifier field/consumer {key}")),
        }
    }
    Ok(raw)
}
/// Checks every effect branch, including events reached indirectly. Successful
/// structural coverage still requires runtime conditions/data to be validated.
pub fn preflight(b: &[Entry], cat: &ResearchCatalogue) -> Result<(), String> {
    fn walk(
        b: &[Entry],
        cat: &ResearchCatalogue,
        seen: &mut BTreeSet<String>,
        budget: &mut usize,
        d: usize,
    ) -> Result<(), String> {
        if d > 64 {
            return Err("Script nesting limit".into());
        }
        for e in b {
            *budget = budget.checked_sub(1).ok_or("Script preflight budget")?;
            if e.operator != "=" {
                return Err("Effect operator must be =".into());
            }
            let r = (|| -> Result<(), String> {
                match e.key.as_str() {
                    k if k == "if" || k == "else_if" || is_scope_iterator(k) => {
                        let x: Vec<_> = body(e)?
                            .iter()
                            .filter(|f| f.key != "limit")
                            .cloned()
                            .collect();
                        walk(&x, cat, seen, budget, d + 1)
                    }
                    "else" | "hidden_effect" | "ROOT" | "THIS" | "FROM" | "PREV" | "owner"
                    | "controller" => walk(body(e)?, cat, seen, budget, d + 1),
                    "random_list" => {
                        for branch in body(e)? {
                            let n = branch.key.parse::<f64>().map_err(|_| "Invalid weight")?;
                            if !n.is_finite() || n <= 0. {
                                return Err("Invalid weight".into());
                            }
                            walk(body(branch)?, cat, seen, budget, d + 1)?
                        }
                        Ok(())
                    }
                    "country_event" | "news_event" => {
                        fields(e, &["id", "days", "hours"])?;
                        let id = field(body(e)?, "id")?;
                        if seen.insert(format!("event:{id}")) {
                            let (_, raw) = event(cat, id)?;
                            check_event(&raw)?;
                            walk(
                                pdx::block(&raw, "immediate").unwrap_or(&[]),
                                cat,
                                seen,
                                budget,
                                d + 1,
                            )?;
                            for o in raw.iter().filter(|e| e.key == "option") {
                                let x: Vec<_> = body(o)?
                                    .iter()
                                    .filter(|e| {
                                        !["name", "trigger", "available", "ai_chance"]
                                            .contains(&e.key.as_str())
                                    })
                                    .cloned()
                                    .collect();
                                walk(&x, cat, seen, budget, d + 1)?
                            }
                        }
                        Ok(())
                    }
                    "activate_mission" => {
                        let id = atom(e)?;
                        let record = crate::decision_data::definition(cat, id)?;
                        if pdx::atom(&record.raw, "days_mission_timeout").is_none() {
                            return Err(format!("{id} is not a mission"));
                        }
                        if seen.insert(format!("decision:{id}")) {
                            for key in crate::decision_data::EFFECTS {
                                walk(
                                    pdx::block(&record.raw, key).unwrap_or(&[]),
                                    cat,
                                    seen,
                                    budget,
                                    d + 1,
                                )?;
                            }
                        }
                        Ok(())
                    }
                    "remove_mission" | "remove_decision" => {
                        let id = atom(e)?;
                        if !cat.scripts.decisions.contains_key(id) {
                            return Err(format!("Missing decision {id}"));
                        }
                        Ok(())
                    }
                    "add_days_remove" | "add_days_mission_timeout" => fields(
                        e,
                        &[
                            if e.key == "add_days_remove" {
                                "decision"
                            } else {
                                "mission"
                            },
                            "days",
                        ],
                    ),
                    // Display-only effects: they change no game state and, for
                    // `effect_tooltip`, the effects inside are never executed.
                    "custom_effect_tooltip"
                    | "show_ideas_tooltip"
                    | "unlock_decision_tooltip"
                    | "effect_tooltip" => Ok(()),
                    "show_mio_tooltip"
                    | "show_unit_leaders_tooltip"
                    | "unlock_decision_category_tooltip"
                    | "event_option_tooltip" => {
                        atom(e)?;
                        Ok(())
                    }
                    "save_event_target_as" => {
                        let name = atom(e)?;
                        if name.is_empty()
                            || !name
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
                        {
                            return Err("Invalid event target name".into());
                        }
                        Ok(())
                    }
                    "transfer_state" => {
                        let id = atom(e)?;
                        let n = id.parse::<f64>().map_err(|_| "Invalid state".to_string())?;
                        if !n.is_finite() || n.fract() != 0.0 || n < 1.0 {
                            return Err("Invalid state".into());
                        }
                        Ok(())
                    }
                    "mark_focus_tree_layout_dirty" => {
                        if atom(e)? != "yes" {
                            return Err("Layout invalidation requires yes".into());
                        }
                        Ok(())
                    }
                    "add_dynamic_modifier" => {
                        fields(e, &["modifier", "days"])?;
                        dynamic_definition(cat, field(body(e)?, "modifier")?)?;
                        Ok(())
                    }
                    "remove_dynamic_modifier" => {
                        fields(e, &["modifier"])?;
                        field(body(e)?, "modifier")?;
                        Ok(())
                    }
                    "complete_national_focus" => {
                        let id = if let Some(id) = e.atom() {
                            id
                        } else {
                            fields(e, &["focus", "use_side_message", "originator_name"])?;
                            field(body(e)?, "focus")?
                        };
                        if let Some(value) =
                            e.block().and_then(|b| pdx::atom(b, "use_side_message"))
                        {
                            if !["yes", "no"].contains(&value) {
                                return Err("use_side_message requires bool".into());
                            }
                        }
                        let src = cat
                            .scripts
                            .sources
                            .get(&format!("focus:{id}"))
                            .ok_or_else(|| format!("Missing focus {id}"))?;
                        if src
                            .raw
                            .iter()
                            .any(|e| e.key.starts_with("completion_reward_joint_"))
                        {
                            return Err("Joint focus completion requires joint mechanics".into());
                        }
                        if seen.insert(format!("focus:{id}")) {
                            walk(&src.effects, cat, seen, budget, d + 1)?;
                        }
                        Ok(())
                    }
                    "unlock_national_focus" => {
                        let id = atom(e)?;
                        if !cat.scripts.sources.contains_key(&format!("focus:{id}")) {
                            return Err(format!("Missing focus {id}"));
                        }
                        Ok(())
                    }
                    "uncomplete_national_focus" => {
                        let id = if let Some(id) = e.atom() {
                            id
                        } else {
                            fields(e, &["focus", "uncomplete_children", "refund_political_power"])?;
                            let b = body(e)?;
                            for key in ["uncomplete_children", "refund_political_power"] {
                                if let Some(v) = pdx::atom(b, key) {
                                    if !["yes", "no"].contains(&v) {
                                        return Err(format!("{key} requires bool"));
                                    }
                                }
                            }
                            field(b, "focus")?
                        };
                        if !cat.scripts.sources.contains_key(&format!("focus:{id}")) {
                            return Err(format!("Missing focus {id}"));
                        }
                        Ok(())
                    }
                    "set_politics" => {
                        fields(
                            e,
                            &["ruling_party", "elections_allowed", "name", "long_name"],
                        )?;
                        if pdx::atom(body(e)?, "ruling_party").is_some() {
                            for hook in [
                                "on_ruling_party_change_immediate",
                                "on_government_change",
                                "on_ruling_party_change",
                            ] {
                                if seen.insert(format!("hook:{hook}")) {
                                    for source in
                                        cat.scripts.on_actions.get(hook).into_iter().flatten()
                                    {
                                        walk(
                                            &on_action_dependencies(&source.raw)?,
                                            cat,
                                            seen,
                                            budget,
                                            d + 1,
                                        )?;
                                    }
                                }
                            }
                        }
                        Ok(())
                    }
                    "set_popularities" => {
                        body(e)?;
                        Ok(())
                    }
                    "load_focus_tree" => {
                        let id = if let Some(id) = e.atom() {
                            id
                        } else {
                            fields(e, &["tree", "keep_completed", "copy_completed_from"])?;
                            field(body(e)?, "tree")?
                        };
                        if !cat.scripts.focus_trees.contains_key(id) {
                            return Err(format!("Missing focus tree {id}"));
                        }
                        Ok(())
                    }
                    "add_manpower"
                    | "add_political_power"
                    | "add_stability"
                    | "add_war_support"
                    | "set_political_power"
                    | "set_stability"
                    | "set_war_support"
                    | "add_extra_state_shared_building_slots"
                    | "add_core_of"
                    | "remove_core_of"
                    | "add_claim_by"
                    | "remove_claim_by"
                    | "add_state_core"
                    | "remove_state_core"
                    | "add_state_claim"
                    | "remove_state_claim"
                    | "army_experience"
                    | "navy_experience"
                    | "air_experience"
                    | "set_cosmetic_tag"
                    | "clr_cosmetic_tag"
                    | "set_faction_name"
                    | "add_to_faction"
                    | "remove_from_faction"
                    | "set_faction_leader"
                    | "set_state_flag"
                    | "clr_state_flag"
                    | "retire_character"
                    | "set_country_flag"
                    | "clr_country_flag"
                    | "set_global_flag"
                    | "clr_global_flag" => {
                        atom(e)?;
                        Ok(())
                    }
                    "create_faction" => {
                        if let Some(name) = e.atom() {
                            if name.trim().is_empty() {
                                return Err("Empty faction name".into());
                            }
                        } else {
                            fields(e, &["name"])?;
                            field(body(e)?, "name")?;
                        }
                        Ok(())
                    }
                    "set_rule" => {
                        let b = body(e)?;
                        if b.is_empty() {
                            return Err("set_rule requires at least one rule".into());
                        }
                        for r in b {
                            atom(r)?;
                        }
                        Ok(())
                    }
                    "add_ai_strategy" => {
                        fields(e, &["type", "id", "value"])?;
                        field(body(e)?, "type")?;
                        field(body(e)?, "value")?;
                        Ok(())
                    }
                    "add_opinion_modifier" | "remove_opinion_modifier" => {
                        fields(e, &["target", "modifier"])?;
                        let b = body(e)?;
                        field(b, "target")?;
                        let modifier = field(b, "modifier")?;
                        if !cat.scripts.opinion_values.contains_key(modifier) {
                            return Err(format!("Unknown opinion modifier {modifier}"));
                        }
                        Ok(())
                    }
                    "create_wargoal" => {
                        fields(e, &["type", "target", "generator", "expire"])?;
                        let b = body(e)?;
                        let kind = field(b, "type")?;
                        if !cat.scripts.wargoal_types.is_empty()
                            && !cat.scripts.wargoal_types.contains(kind)
                        {
                            return Err(format!("Unknown wargoal type {kind}"));
                        }
                        field(b, "target")?;
                        if let Some(expire) = pdx::atom(b, "expire") {
                            let n = expire.parse::<f64>().map_err(|_| "Invalid expiry")?;
                            if !n.is_finite() || n < 0. {
                                return Err("Invalid expiry".into());
                            }
                        }
                        Ok(())
                    }
                    "add_resource" => {
                        fields(e, &["type", "amount"])?;
                        field(body(e)?, "type")?;
                        field(body(e)?, "amount")?;
                        Ok(())
                    }
                    "set_variable"
                    | "add_to_variable"
                    | "subtract_from_variable"
                    | "multiply_variable"
                    | "divide_variable" => fields(e, &["var", "value"]),
                    "add_equipment_to_stockpile" => fields(e, &["type", "amount"]),
                    "add_building_construction" => {
                        fields(e, &["type", "level", "instant_build"])?;
                        if pdx::atom(body(e)?, "instant_build") != Some("yes") {
                            return Err("Only instant_build=yes supported".into());
                        }
                        Ok(())
                    }
                    "add_ideas" | "remove_ideas" | "swap_ideas" => {
                        for id in idea_ids(e)? {
                            check_idea(cat, id)?;
                        }
                        Ok(())
                    }
                    "add_timed_idea" => {
                        fields(e, &["idea", "days"])?;
                        check_idea(cat, field(body(e)?, "idea")?)
                    }
                    "add_popularity" => fields(e, &["ideology", "popularity"]),
                    "set_technology" | "add_tech_bonus" | "add_research_slot"
                    | "set_research_slots" => Ok(()),
                    "set_demilitarized_zone" => {
                        match atom(e)? {
                            "yes" | "no" => {}
                            _ => return Err("set_demilitarized_zone requires yes/no".into()),
                        }
                        Ok(())
                    }
                    "set_capital" => {
                        let b = body(e)?;
                        field(b, "state")?;
                        Ok(())
                    }
                    // Civil war creation is not simulated yet; accept the
                    // effect so containing scripts preflight.
                    "start_civil_war" => Ok(()),
                    "add_named_threat" => {
                        let b = body(e)?;
                        let threat = field(b, "threat")?;
                        let v = threat.parse::<f64>().map_err(|_| "Invalid threat value".to_string())?;
                        if !v.is_finite() {
                            return Err("Invalid threat value".into());
                        }
                        let _ = field(b, "name")?;
                        Ok(())
                    }
                    k if cat.scripts.effects.contains_key(k) => {
                        if seen.insert(format!("effect:{k}:{:?}", e.value)) {
                            walk(
                                &instantiate(&cat.scripts.effects[k], e)?,
                                cat,
                                seen,
                                budget,
                                d + 1,
                            )?
                        }
                        Ok(())
                    }
                    k if k.parse::<u32>().is_ok()
                        || (k.len() == 3
                            && k.bytes()
                                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())) =>
                    {
                        walk(body(e)?, cat, seen, budget, d + 1)
                    }
                    k if k.starts_with("event_target:") && e.block().is_some() => {
                        walk(body(e)?, cat, seen, budget, d + 1)
                    }
                    _ => Err(format!("Unsupported effect {}", e.key)),
                }
            })();
            r.map_err(|r| format!("{}:{} {}: {r}", e.span.line, e.span.column, e.key))?;
        }
        Ok(())
    }
    let mut budget = STEPS;
    walk(b, cat, &mut BTreeSet::new(), &mut budget, 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn different_script_arguments_cannot_hide_unsupported_nested_effects() {
        let mut cat = ResearchCatalogue::default();
        cat.scripts.effects.insert(
            "dispatch".into(),
            pdx::parse_pdx("$COMMAND$=$VALUE$").unwrap(),
        );
        let b=pdx::parse_pdx("if={limit={always=yes} dispatch={COMMAND=set_country_flag VALUE=ok} dispatch={COMMAND=not_supported VALUE=yes}}").unwrap();
        assert!(
            preflight(&b, &cat)
                .unwrap_err()
                .contains("Unsupported effect not_supported")
        );
    }
}
