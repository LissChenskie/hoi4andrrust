//! Research definitions and country progress for the selected local installation.
//! Version-dependent constants live in ResearchRules, not in research nodes.
//! Exact engine parity requires matching a specific installed HOI4 build.
use crate::game::GameDate;
use crate::pdx::Entry;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Requirement {
    Always(bool),
    HasCountryFlag(String),
    HasTechnology(String),
    And(Vec<Requirement>),
    Or(Vec<Requirement>),
    Not(Box<Requirement>),
    /// An unknown Clausewitz trigger must not silently become "true".
    Unsupported(String),
    Script(Vec<Entry>),
}
impl Requirement {
    pub fn allows(&self, country: &CountryResearch) -> bool {
        self.evaluate(country) == Some(true)
    }
    pub fn evaluate(&self, country: &CountryResearch) -> Option<bool> {
        match self {
            Self::Always(b) => Some(*b),
            Self::HasCountryFlag(v) => Some(country.flags.contains(v)),
            Self::HasTechnology(v) => Some(country.researched.contains(v)),
            Self::And(v) => {
                let results: Vec<_> = v.iter().map(|x| x.evaluate(country)).collect();
                if results.contains(&Some(false)) {
                    Some(false)
                } else if results.contains(&None) {
                    None
                } else {
                    Some(true)
                }
            }
            Self::Or(v) => {
                let results: Vec<_> = v.iter().map(|x| x.evaluate(country)).collect();
                if results.contains(&Some(true)) {
                    Some(true)
                } else if results.contains(&None) {
                    None
                } else {
                    Some(false)
                }
            }
            Self::Not(x) => x.evaluate(country).map(|v| !v),
            Self::Unsupported(_) => None,
            Self::Script(b) => crate::research_script::evaluate(b, country),
        }
    }
}

#[cfg(test)]
mod condition_regressions {
    use super::*;
    #[test]
    fn negating_unknown_conditions_never_unlocks_a_technology() {
        let country = CountryResearch::new(3, &ResearchRules::default());
        let unknown = Requirement::Unsupported("unimplemented predicate".into());
        assert!(!Requirement::Not(Box::new(unknown.clone())).allows(&country));
        assert!(
            !Requirement::Not(Box::new(Requirement::And(vec![
                unknown.clone(),
                Requirement::Always(true)
            ])))
            .allows(&country)
        );
        assert!(Requirement::Or(vec![unknown, Requirement::Always(true)]).allows(&country));
    }
}

/// Declares implemented consumers; retaining a numeric modifier alone is not execution.
pub fn modifier_consumer(key: &str) -> Option<&'static str> {
    if matches!(
        key,
        "political_power_gain" | "political_power_cost" | "political_power_factor"
    ) {
        Some("политическая власть")
    } else if matches!(key, "stability_factor" | "war_support_factor") {
        Some("политика")
    } else if key == "research_speed_factor" {
        Some("исследования")
    } else if matches!(
        key,
        "industrial_capacity_factory"
            | "production_factory_max_efficiency_factor"
            | "production_factory_efficiency_gain_factor"
            | "production_factory_start_efficiency_factor"
    ) {
        Some("производство")
    } else if key == "global_building_slots_factor"
        || key == "consumer_goods_factor"
        || key == "production_speed_buildings_factor"
        || [
            "infrastructure",
            "industrial_complex",
            "arms_factory",
            "dockyard",
            "synthetic_refinery",
            "fuel_silo",
            "rocket_site",
            "nuclear_reactor",
        ]
        .iter()
        .any(|b| key == format!("production_speed_{b}_factor"))
    {
        Some("строительство")
    } else if matches!(
        key,
        "coordination"
            | "reinforce_rate"
            | "supply_consumption_factor"
            | "army_org_factor"
            | "army_attack_factor"
            | "army_defence_factor"
    ) {
        Some("наземные части")
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ResearchKind {
    #[default]
    Standard,
    Doctrine,
    SpecialProject,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TechPosition {
    pub folder: String,
    pub x: f32,
    pub y: f32,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TechPath {
    pub target: String,
    pub research_cost_coeff: f64,
    pub coefficient_known: bool,
    pub ignore_for_layout: bool,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TechnologyEffect {
    Unlock {
        kind: String,
        id: String,
        limit: Vec<Entry>,
    },
    Building {
        id: String,
        level: u32,
    },
    CountryModifier {
        key: String,
        value: f64,
    },
    ScopedModifier {
        scope: String,
        values: BTreeMap<String, f64>,
    },
    Deferred {
        field: String,
        payload: Entry,
    },
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ResearchContext {
    pub tag: String,
    pub original_tag: String,
    pub date: Option<GameDate>,
    pub dlcs: BTreeSet<String>,
    pub dlc_selection_unverified: bool,
    #[serde(default)]
    pub base_game_dlcs: BTreeSet<String>,
    pub global_flags: BTreeSet<String>,
    pub completed_focuses: BTreeSet<String>,
    pub ideas: BTreeSet<String>,
    pub ideology: Option<String>,
    #[serde(default)]
    pub elections_allowed: Option<bool>,
    #[serde(default)]
    pub party_names: BTreeMap<String, (Option<String>, Option<String>)>,
    #[serde(default)]
    pub party_popularities: Option<BTreeMap<String, f64>>,
    pub faction: Option<String>,
    pub at_war: Option<bool>,
    pub is_subject: Option<bool>,
    pub overlord: Option<String>,
    pub rules: BTreeMap<String, String>,
    pub variables: BTreeMap<String, f64>,
    #[serde(default)]
    pub token_variables: BTreeMap<String, String>,
    #[serde(default)]
    pub template_units: Option<BTreeSet<String>>,
}
impl ResearchContext {
    pub fn validate_politics(&self) -> Result<(), String> {
        if self.token_variables.iter().any(|(key, value)| {
            key.is_empty()
                || value.is_empty()
                || key.len() > 4096
                || value.len() > 4096
                || self.variables.contains_key(key)
        }) {
            return Err("Invalid saved token variables".into());
        }
        if let Some(p) = &self.party_popularities {
            if p.values()
                .any(|v| !v.is_finite() || !(0.0..=1.).contains(v))
                || (p.values().sum::<f64>() - 1.).abs() > 1e-7
            {
                return Err("Invalid saved party popularities".into());
            }
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeferredEffect {
    pub source: String,
    pub field: String,
    pub reason: String,
    pub payload: Vec<Entry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Technology {
    pub id: String,
    pub kind: ResearchKind,
    pub source: String,
    pub raw: Vec<Entry>,
    #[serde(default)]
    pub constants: BTreeMap<String, String>,
    pub positions: Vec<TechPosition>,
    pub paths: Vec<TechPath>,
    pub incoming_paths: BTreeSet<String>,
    pub sub_parents: BTreeSet<String>,
    pub dependency_levels: BTreeMap<String, u32>,
    pub sub_technologies: BTreeSet<String>,
    pub effects: Vec<TechnologyEffect>,
    pub on_complete_limit: Vec<Entry>,
    pub on_complete: Vec<Entry>,
    pub unsupported: BTreeSet<String>,
    pub name: String,
    pub description: String,
    pub folder: String,
    pub x: f32,
    pub y: f32,
    pub start_year: u32,
    pub research_cost: f64,
    pub categories: BTreeSet<String>,
    /// Every parent is required. Includes incoming path edges and dependencies.
    pub prerequisites: BTreeSet<String>,
    pub xor: BTreeSet<String>,
    pub allow: Requirement,
    pub allow_branch: Requirement,
    pub ai_weight: f64,
    /// Script payloads that can be interpreted by later game systems.
    pub unlocks: BTreeSet<String>,
    pub modifiers: BTreeMap<String, f64>,
}

impl Technology {
    pub fn sample(id: &str, year: u32, cost: f64) -> Self {
        Self {
            id: id.to_owned(),
            kind: ResearchKind::Standard,
            source: String::new(),
            raw: Vec::new(),
            constants: BTreeMap::new(),
            positions: Vec::new(),
            paths: Vec::new(),
            incoming_paths: BTreeSet::new(),
            sub_parents: BTreeSet::new(),
            dependency_levels: BTreeMap::new(),
            sub_technologies: BTreeSet::new(),
            effects: Vec::new(),
            on_complete: Vec::new(),
            on_complete_limit: Vec::new(),
            unsupported: BTreeSet::new(),
            name: id.replace('_', " "),
            description: String::new(),
            folder: "industry".into(),
            x: 0.0,
            y: 0.0,
            start_year: year,
            research_cost: cost,
            categories: BTreeSet::new(),
            prerequisites: BTreeSet::new(),
            xor: BTreeSet::new(),
            allow: Requirement::Always(true),
            allow_branch: Requirement::Always(true),
            ai_weight: 1.0,
            unlocks: BTreeSet::new(),
            modifiers: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ResearchCatalogue {
    pub technologies: BTreeMap<String, Technology>,
    pub folders: BTreeSet<String>,
    pub folder_nodes: BTreeMap<String, Vec<String>>,
    pub xor_neighbors: BTreeMap<String, BTreeSet<String>>,
    pub folder_order: Vec<String>,
    pub folder_names: BTreeMap<String, String>,
    pub folder_definitions: BTreeMap<String, Vec<Entry>>,
    pub category_tags: BTreeSet<String>,
    pub scripts: crate::research_script::ResearchScripts,
    pub diagnostics: Vec<String>,
    pub fingerprint: String,
    /// Accepted pre-law-index digests, computed only from this same source dataset.
    #[serde(default)]
    pub compatible_fingerprints: BTreeSet<String>,
}

impl ResearchCatalogue {
    pub fn matches_fingerprint(&self, fingerprint: &str) -> bool {
        self.fingerprint == fingerprint || self.compatible_fingerprints.contains(fingerprint)
    }
    pub fn insert(&mut self, tech: Technology) -> Result<(), String> {
        if tech.id.is_empty() || !tech.research_cost.is_finite() || tech.research_cost < 0.0 {
            return Err(format!("Invalid research cost or ID for {}", tech.id));
        }
        if !tech.ai_weight.is_finite() || tech.ai_weight < 0.0 {
            return Err(format!("Invalid AI weight for {}", tech.id));
        }
        if self.technologies.contains_key(&tech.id) {
            return Err(format!("Duplicate technology {}", tech.id));
        }
        if tech.positions.is_empty() {
            self.folders.insert(tech.folder.clone());
        }
        for p in &tech.positions {
            self.folders.insert(p.folder.clone());
        }

        for other in &tech.xor {
            self.xor_neighbors
                .entry(tech.id.clone())
                .or_default()
                .insert(other.clone());
            self.xor_neighbors
                .entry(other.clone())
                .or_default()
                .insert(tech.id.clone());
        }
        self.technologies.insert(tech.id.clone(), tech);
        Ok(())
    }
    pub fn rebuild_indices(&mut self) {
        self.folders.clear();
        self.folder_nodes.clear();
        self.xor_neighbors.clear();
        for tech in self.technologies.values_mut() {
            tech.incoming_paths.clear();
            for parent in &tech.sub_parents {
                if !tech.dependency_levels.contains_key(parent) {
                    tech.prerequisites.remove(parent);
                }
            }
            tech.sub_parents.clear();
        }
        let edges: Vec<_> = self
            .technologies
            .values()
            .flat_map(|t| t.paths.iter().map(|p| (t.id.clone(), p.target.clone())))
            .collect();
        for (parent, child) in edges {
            if let Some(t) = self.technologies.get_mut(&child) {
                t.incoming_paths.insert(parent);
            }
        }
        let subs: Vec<_> = self
            .technologies
            .values()
            .flat_map(|t| {
                t.sub_technologies
                    .iter()
                    .map(|id| (t.id.clone(), id.clone()))
            })
            .collect();
        for (parent, id) in subs {
            if let Some(t) = self.technologies.get_mut(&id) {
                t.sub_parents.insert(parent.clone());
                t.prerequisites.insert(parent);
            }
        }
        for tech in self.technologies.values() {
            for other in &tech.xor {
                self.xor_neighbors
                    .entry(tech.id.clone())
                    .or_default()
                    .insert(other.clone());
                self.xor_neighbors
                    .entry(other.clone())
                    .or_default()
                    .insert(tech.id.clone());
            }
        }
        for tech in self.technologies.values() {
            let folders: BTreeSet<_> = if tech.positions.is_empty() {
                BTreeSet::from([tech.folder.clone()])
            } else {
                tech.positions.iter().map(|p| p.folder.clone()).collect()
            };
            for folder in folders {
                self.folders.insert(folder.clone());
                self.folder_nodes
                    .entry(folder)
                    .or_default()
                    .push(tech.id.clone());
            }
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        for tech in self.technologies.values() {
            for linked in tech
                .prerequisites
                .iter()
                .chain(&tech.xor)
                .chain(&tech.sub_technologies)
            {
                if !self.technologies.contains_key(linked) {
                    return Err(format!(
                        "{} references missing technology {}",
                        tech.id, linked
                    ));
                }
                if linked == &tech.id {
                    return Err(format!("{} references itself", tech.id));
                }
            }
        }
        fn visit(
            id: &str,
            tree: &ResearchCatalogue,
            grey: &mut HashSet<String>,
            black: &mut HashSet<String>,
        ) -> Result<(), String> {
            if black.contains(id) {
                return Ok(());
            }
            if !grey.insert(id.to_owned()) {
                return Err(format!("Technology dependency cycle at {id}"));
            }
            for parent in &tree.technologies[id].prerequisites {
                visit(parent, tree, grey, black)?;
            }
            grey.remove(id);
            black.insert(id.to_owned());
            Ok(())
        }
        let mut grey = HashSet::new();
        let mut black = HashSet::new();
        for id in self.technologies.keys() {
            visit(id, self, &mut grey, &mut black)?;
        }
        Ok(())
    }
    /// All explicit prerequisite branches and at least one alternative path must be visible.
    fn branch_state(&self, id: &str, country: &CountryResearch) -> Option<bool> {
        fn walk(
            id: &str,
            tree: &ResearchCatalogue,
            c: &CountryResearch,
            visiting: &mut HashSet<String>,
            memo: &mut BTreeMap<String, Option<bool>>,
        ) -> Option<bool> {
            if let Some(v) = memo.get(id) {
                return *v;
            }
            if visiting.len() > 512 || !visiting.insert(id.into()) {
                return None;
            }
            let t = tree.technologies.get(id)?;
            let mut unknown = t.allow_branch.evaluate(c).is_none();
            let mut allowed = t.allow_branch.evaluate(c) != Some(false);
            for p in &t.prerequisites {
                match walk(p, tree, c, visiting, memo) {
                    Some(false) => allowed = false,
                    None => unknown = true,
                    _ => {}
                }
            }
            if !t.incoming_paths.is_empty() {
                let mut any = false;
                let mut path_unknown = false;
                for p in &t.incoming_paths {
                    match walk(p, tree, c, visiting, memo) {
                        Some(true) => any = true,
                        None => path_unknown = true,
                        _ => {}
                    }
                }
                if !any {
                    if path_unknown {
                        unknown = true;
                    } else {
                        allowed = false;
                    }
                }
            }
            let result = if !allowed {
                Some(false)
            } else if unknown {
                None
            } else {
                Some(true)
            };
            visiting.remove(id);
            memo.insert(id.into(), result);
            result
        }
        walk(id, self, country, &mut HashSet::new(), &mut BTreeMap::new())
    }
    pub fn visible(&self, id: &str, country: &CountryResearch) -> bool {
        self.technologies.get(id).is_some_and(|t| {
            t.allow.evaluate(country) == Some(true) && self.branch_state(id, country) == Some(true)
        })
    }
    /// A known-false branch is hidden. Unknown conditions remain inspectable and blocked.
    pub fn displayed(&self, id: &str, country: &CountryResearch) -> bool {
        self.technologies.get(id).is_some_and(|t| {
            t.allow.evaluate(country) != Some(false)
                && self.branch_state(id, country) != Some(false)
        })
    }
    pub fn blocking_reason(&self, id: &str, country: &CountryResearch) -> Option<String> {
        let t = self.technologies.get(id)?;
        if t.allow.evaluate(country).is_none() || t.allow_branch.evaluate(country).is_none() {
            return Some(
                "Не удалось вычислить условие из игровых файлов (см. отчёт импорта)".into(),
            );
        }
        self.can_research(id, country).err().map(|v| match v {
            "Already researched" => "Уже изучено".into(),
            "Already being researched" => "Уже исследуется".into(),
            "Technology is unavailable" => "Не выполнены условия технологии или ветки".into(),
            "Prerequisites not researched" => format!(
                "Требуются: {}{}",
                t.prerequisites
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", "),
                if t.incoming_paths.is_empty() {
                    String::new()
                } else {
                    format!(
                        "; один из: {}",
                        t.incoming_paths
                            .iter()
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                }
            ),
            "Mutually exclusive technology selected" => "Выбрана взаимоисключающая ветка".into(),
            other => other.into(),
        })
    }
    pub fn can_research(&self, id: &str, country: &CountryResearch) -> Result<(), &'static str> {
        let Some(tech) = self.technologies.get(id) else {
            return Err("Unknown technology");
        };
        if tech.unsupported.contains("research_cost") || tech.unsupported.contains("start_year") {
            return Err("Не вычислена стоимость или год из исходных данных");
        }
        if tech.kind != ResearchKind::Standard {
            return Err("Это отдельная подсистема: доктрины или специальные проекты");
        }
        if country.researched.contains(id) {
            return Err("Already researched");
        }
        if country
            .slots
            .iter()
            .any(|slot| slot.active.as_ref().is_some_and(|a| a.tech_id == id))
        {
            return Err("Already being researched");
        }
        if !self.visible(id, country) {
            return Err("Technology is unavailable");
        }
        if (!tech.incoming_paths.is_empty()
            && !tech.incoming_paths.iter().any(|id| {
                country.researched.contains(id) && self.branch_state(id, country) == Some(true)
            }))
            || !tech.prerequisites.iter().all(|id| {
                country.researched.contains(id)
                    && country.technology_levels.get(id).copied().unwrap_or(1)
                        >= tech.dependency_levels.get(id).copied().unwrap_or(1)
            })
        {
            return Err("Prerequisites not researched");
        }
        if !tech.incoming_paths.is_empty()
            && !tech
                .incoming_paths
                .iter()
                .filter(|id| {
                    country.researched.contains(*id) && self.branch_state(id, country) == Some(true)
                })
                .filter_map(|id| self.technologies.get(id))
                .flat_map(|t| &t.paths)
                .any(|p| p.target == id && p.coefficient_known)
        {
            return Err("Не вычислен коэффициент исследовательского пути");
        }
        if tech.xor.iter().any(|id| {
            country.researched.contains(id)
                || country
                    .slots
                    .iter()
                    .any(|slot| slot.active.as_ref().is_some_and(|x| &x.tech_id == id))
        }) {
            return Err("Mutually exclusive technology selected");
        }
        if self.xor_neighbors.get(id).is_some_and(|others| {
            others.iter().any(|other| {
                country.researched.contains(other)
                    || country
                        .slots
                        .iter()
                        .any(|s| s.active.as_ref().is_some_and(|a| &a.tech_id == other))
            })
        }) {
            return Err("Mutually exclusive technology selected");
        }
        Ok(())
    }
}

/// Explicit fallback coefficients. Import reports identify any values that were
/// not read from the selected installation; these defaults are not a version claim.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ResearchRules {
    #[serde(default)]
    pub base_research_slots: Option<usize>,
    pub base_tech_cost: f64,
    pub year_ahead_penalty: f64,
    pub max_saved_days: f64,
    pub minimum_speed: f64,
    pub max_slots: usize,
}
impl Default for ResearchRules {
    fn default() -> Self {
        Self {
            base_research_slots: None,
            base_tech_cost: 110.0,
            year_ahead_penalty: 2.0,
            max_saved_days: 30.0,
            minimum_speed: 0.10,
            max_slots: 1024,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchBonus {
    pub name: String,
    #[serde(default)]
    pub categories: BTreeSet<String>,
    #[serde(default)]
    pub technologies: BTreeSet<String>,
    pub category: Option<String>,
    pub technology: Option<String>,
    pub speed: f64,
    pub ahead_reduction_years: f64,
    pub uses: u32,
}
impl ResearchBonus {
    pub fn matches(&self, tech: &Technology) -> bool {
        let categories = self
            .categories
            .iter()
            .chain(self.category.iter())
            .any(|cat| tech.categories.contains(cat));
        let technologies =
            self.technologies.contains(&tech.id) || self.technology.as_ref() == Some(&tech.id);
        self.uses > 0
            && (categories
                || technologies
                || (self.categories.is_empty()
                    && self.technologies.is_empty()
                    && self.category.is_none()
                    && self.technology.is_none()))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveResearch {
    pub tech_id: String,
    pub progress: f64,
    #[serde(default = "default_coefficient")]
    pub cost_coefficient: f64,
    pub locked_bonus: f64,
    pub ahead_reduction: f64,
}
fn default_coefficient() -> f64 {
    1.0
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ResearchSlot {
    pub active: Option<ActiveResearch>,
    pub saved_days: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CountryResearch {
    #[serde(default)]
    pub flags_authoritative: bool,
    #[serde(default)]
    pub ideas_authoritative: bool,
    #[serde(default = "known_slots")]
    pub research_slots_known: bool,
    pub slots: Vec<ResearchSlot>,
    pub context: ResearchContext,
    pub technology_levels: BTreeMap<String, u32>,
    pub parked: BTreeMap<String, ActiveResearch>,
    pub building_levels: BTreeMap<String, u32>,
    pub pending_effects: Vec<DeferredEffect>,
    pub sharing_groups: BTreeSet<String>,
    pub sharing_adjustments: BTreeMap<String, f64>,
    pub source_modifiers: BTreeMap<String, BTreeMap<String, f64>>,
    pub source_category_bonuses: BTreeMap<String, f64>,
    pub revision: u64,
    #[serde(skip)]
    pub effect_depth: u8,

    pub researched: BTreeSet<String>,
    pub flags: BTreeSet<String>,
    pub speed_bonus: f64,
    pub category_bonuses: BTreeMap<String, f64>,
    pub sharing_bonuses: BTreeMap<String, f64>,
    pub available_bonuses: Vec<ResearchBonus>,
    pub completed: Vec<String>,
    pub unlocks: BTreeSet<String>,
    pub applied_modifiers: BTreeMap<String, f64>,
}
fn known_slots() -> bool {
    true
}
impl CountryResearch {
    pub fn new(slot_count: usize, rules: &ResearchRules) -> Self {
        Self {
            flags_authoritative: false,
            research_slots_known: true,
            ideas_authoritative: false,
            context: ResearchContext::default(),
            technology_levels: BTreeMap::new(),
            parked: BTreeMap::new(),
            building_levels: BTreeMap::new(),
            pending_effects: Vec::new(),
            sharing_groups: BTreeSet::new(),
            sharing_adjustments: BTreeMap::new(),
            source_modifiers: BTreeMap::new(),
            source_category_bonuses: BTreeMap::new(),
            revision: 0,
            effect_depth: 0,
            slots: vec![ResearchSlot::default(); slot_count.min(rules.max_slots)],
            researched: BTreeSet::new(),
            flags: BTreeSet::new(),
            speed_bonus: 0.0,
            category_bonuses: BTreeMap::new(),
            sharing_bonuses: BTreeMap::new(),
            available_bonuses: Vec::new(),
            completed: Vec::new(),
            unlocks: BTreeSet::new(),
            applied_modifiers: BTreeMap::new(),
        }
    }
    pub fn resize_slots(
        &mut self,
        count: usize,
        rules: &ResearchRules,
    ) -> Result<(), &'static str> {
        if count > rules.max_slots {
            return Err("Research slot cap exceeded");
        }
        if count < self.slots.len() && self.slots[count..].iter().any(|s| s.active.is_some()) {
            return Err("Cannot remove a busy research slot");
        }
        self.slots.resize_with(count, ResearchSlot::default);
        self.revision += 1;
        Ok(())
    }
    pub fn start(
        &mut self,
        slot: usize,
        id: &str,
        catalogue: &ResearchCatalogue,
        rules: &ResearchRules,
        date: GameDate,
    ) -> Result<(), &'static str> {
        if !self.research_slots_known {
            return Err("Количество исследовательских ячеек не определено из данных");
        }
        if slot >= self.slots.len() {
            return Err("Research slot is unavailable");
        }
        if self.slots[slot].active.is_some() {
            return Err("Research slot is occupied");
        }
        self.context.date = Some(date);
        catalogue.can_research(id, self)?;
        let tech = &catalogue.technologies[id];
        let mut speed = 0.0;
        let mut ahead = 0.0;
        if !self.parked.contains_key(id) {
            let ahead_now = years_ahead(tech, date);
            if let Some(bonus) = self
                .available_bonuses
                .iter_mut()
                .filter(|b| b.matches(tech))
                .max_by(|a, b| {
                    let rate = |x: &ResearchBonus| {
                        (1.0 + x.speed)
                            / (1.0
                                + rules.year_ahead_penalty
                                    * (ahead_now - x.ahead_reduction_years).max(0.0))
                    };
                    rate(a).total_cmp(&rate(b))
                })
            {
                speed = bonus.speed;
                ahead = bonus.ahead_reduction_years;
                bonus.uses -= 1;
            }
        }
        let idle_days = std::mem::take(&mut self.slots[slot].saved_days).min(rules.max_saved_days);
        let mut active = ActiveResearch {
            tech_id: id.to_owned(),
            progress: 0.0,
            cost_coefficient: 1.0,
            locked_bonus: speed,
            ahead_reduction: ahead,
        };
        let coefficient = tech
            .incoming_paths
            .iter()
            .filter(|id| self.researched.contains(*id))
            .filter_map(|parent| catalogue.technologies.get(parent))
            .flat_map(|t| &t.paths)
            .filter(|p| p.target == id && p.coefficient_known)
            .map(|p| p.research_cost_coeff)
            .filter(|c| c.is_finite() && *c >= 0.0)
            .min_by(f64::total_cmp)
            .unwrap_or(1.0);
        active.cost_coefficient = coefficient;
        if let Some(parked) = self.parked.remove(id) {
            active = parked;
        }
        self.revision += 1;
        // Saved days inherit the chosen technology's effective speed and AOT.
        active.progress += idle_days * daily_speed(tech, self, &active, rules, date);
        self.slots[slot].active = Some(active);
        Ok(())
    }
    pub fn switch(
        &mut self,
        slot: usize,
        id: &str,
        catalogue: &ResearchCatalogue,
        rules: &ResearchRules,
        date: GameDate,
    ) -> Result<(), &'static str> {
        let mut next = self.clone();
        next.cancel(slot);
        next.start(slot, id, catalogue, rules, date)?;
        *self = next;
        Ok(())
    }
    pub fn modifier(&self, key: &str) -> f64 {
        self.applied_modifiers.get(key).copied().unwrap_or(0.0)
            + self
                .source_modifiers
                .values()
                .map(|m| m.get(key).copied().unwrap_or(0.0))
                .sum::<f64>()
    }
    /// Cancel an ongoing research without refunding consumed focus bonuses.
    pub fn cancel(&mut self, slot: usize) -> bool {
        if let Some(active) = self.slots.get_mut(slot).and_then(|s| s.active.take()) {
            self.parked.insert(active.tech_id.clone(), active);
            self.revision += 1;
            true
        } else {
            false
        }
    }
    /// Direct award by scripted focus/event (works even for focus-only tech).
    pub fn grant(&mut self, id: &str, catalogue: &ResearchCatalogue) -> bool {
        if !catalogue.technologies.contains_key(id) || !self.researched.insert(id.to_owned()) {
            return false;
        }
        for slot in &mut self.slots {
            if slot.active.as_ref().is_some_and(|a| a.tech_id == id) {
                slot.active = None;
            }
        }
        self.technology_levels.insert(id.to_owned(), 1);
        self.parked.remove(id);
        self.revision += 1;
        self.complete_effects(id, catalogue);
        true
    }
    fn complete_effects(&mut self, id: &str, catalogue: &ResearchCatalogue) {
        self.completed.push(id.to_owned());
        self.apply_passive(id, catalogue);
        let tech = &catalogue.technologies[id];
        if !tech.on_complete.is_empty()
            && crate::research_script::evaluate(&tech.on_complete_limit, self).is_none()
        {
            self.pending_effects.push(DeferredEffect {
                source: id.into(),
                field: "on_research_complete_limit".into(),
                reason: "Не вычислено условие скрипта завершения".into(),
                payload: tech.on_complete_limit.clone(),
            });
        }
        if self.effect_depth < 32
            && crate::research_script::evaluate(&tech.on_complete_limit, self) == Some(true)
        {
            self.effect_depth += 1;
            crate::research_script::apply_effects(
                self,
                &tech.on_complete,
                catalogue,
                &ResearchRules::default(),
                self.context.date.unwrap_or(GameDate::START),
                id,
            );
            self.effect_depth -= 1;
        }
    }
    fn apply_passive(&mut self, id: &str, catalogue: &ResearchCatalogue) {
        let tech = &catalogue.technologies[id];
        self.unlocks.extend(tech.unlocks.iter().cloned());
        for effect in &tech.effects {
            match effect {
                TechnologyEffect::Building { id, level } => {
                    let v = self.building_levels.entry(id.clone()).or_default();
                    *v = (*v).max(*level);
                }
                TechnologyEffect::Unlock { kind, id, limit } => {
                    if kind == "enable_equipment_modules" {
                        self.pending_effects.push(DeferredEffect {
                            source: tech.id.clone(),
                            field: kind.clone(),
                            reason: "Модуль сохранён; игровой цикл конструкторов пока отсутствует"
                                .into(),
                            payload: Vec::new(),
                        });
                    }
                    match crate::research_script::evaluate(limit, self) {
                        Some(true) => {
                            self.unlocks.insert(format!("{kind}:{id}"));
                        }
                        Some(false) => {}
                        None => self.pending_effects.push(DeferredEffect {
                            source: tech.id.clone(),
                            field: kind.clone(),
                            reason: "Неизвестное условие разблокировки".into(),
                            payload: limit.clone(),
                        }),
                    }
                }
                TechnologyEffect::CountryModifier { key, .. }
                    if modifier_consumer(key).is_none() =>
                {
                    self.pending_effects.push(DeferredEffect {
                        source: id.into(),
                        field: key.clone(),
                        reason: "Модификатор хранится, но в игре пока нет его потребителя".into(),
                        payload: tech
                            .raw
                            .iter()
                            .filter(|e| e.key == *key || e.key == "modifier")
                            .cloned()
                            .collect(),
                    });
                }
                TechnologyEffect::Deferred { field, payload } => {
                    self.pending_effects.push(DeferredEffect {
                        source: tech.id.clone(),
                        field: field.clone(),
                        reason: "Подсистема эффекта пока не исполняется".into(),
                        payload: vec![payload.clone()],
                    })
                }
                _ => {}
            }
        }
        for (key, value) in &tech.modifiers {
            *self.applied_modifiers.entry(key.clone()).or_default() += *value;
            // Existing national modifiers and research bonuses are additive;
            // a newly completed technology must not overwrite them.
            if key == "research_speed_factor" {
                self.speed_bonus += *value;
            }
        }
    }
    pub fn revoke(&mut self, id: &str, catalogue: &ResearchCatalogue) -> bool {
        if !self.researched.remove(id) {
            return false;
        }
        self.technology_levels.remove(id);
        self.completed.retain(|v| v != id);
        self.speed_bonus -= self
            .applied_modifiers
            .get("research_speed_factor")
            .copied()
            .unwrap_or(0.0);
        self.applied_modifiers.clear();
        self.unlocks.clear();
        self.building_levels.clear();
        let ids: Vec<_> = self
            .researched
            .iter()
            .filter(|id| catalogue.technologies.contains_key(*id))
            .cloned()
            .collect();
        for id in ids {
            self.apply_passive(&id, catalogue);
        }
        self.revision += 1;
        true
    }
    pub fn tick(&mut self, catalogue: &ResearchCatalogue, rules: &ResearchRules, date: GameDate) {
        self.context.date = Some(date);
        self.revision += 1;
        let day_work: Vec<Option<f64>> = self
            .slots
            .iter()
            .map(|slot| {
                slot.active.as_ref().and_then(|active| {
                    catalogue
                        .technologies
                        .get(&active.tech_id)
                        .map(|tech| daily_speed(tech, self, active, rules, date))
                })
            })
            .collect();
        let mut completed = Vec::new();
        for (slot, speed) in self.slots.iter_mut().zip(day_work) {
            if let (Some(active), Some(speed)) = (slot.active.as_mut(), speed) {
                active.progress += speed;
                if let Some(tech) = catalogue.technologies.get(&active.tech_id) {
                    if active.progress + 1.0e-8
                        >= tech.research_cost * rules.base_tech_cost * active.cost_coefficient
                    {
                        completed.push(active.tech_id.clone());
                        slot.active = None;
                    }
                }
            } else if slot.active.is_none() {
                slot.saved_days = (slot.saved_days + 1.0).min(rules.max_saved_days);
            }
        }
        for tech in completed {
            self.grant(&tech, catalogue);
        }
    }
    /// Estimate by replaying the exact day-step formula and advancing calendar.
    pub fn estimated_days(
        &self,
        slot: usize,
        catalogue: &ResearchCatalogue,
        rules: &ResearchRules,
        date: GameDate,
    ) -> Option<u32> {
        let active = self.slots.get(slot)?.active.as_ref()?;
        let tech = catalogue.technologies.get(&active.tech_id)?;
        let mut progress = active.progress;
        let target = tech.research_cost * rules.base_tech_cost * active.cost_coefficient;
        let mut day = date;
        for days in 1..=15_000u32 {
            progress += daily_speed(tech, self, active, rules, day);
            if progress + 1.0e-8 >= target {
                return Some(days);
            }
            day.advance_one_day();
        }
        None
    }
}

pub fn years_ahead(tech: &Technology, date: GameDate) -> f64 {
    if date.year >= tech.start_year {
        return 0.0;
    }
    let current_year_days = if date.year % 400 == 0 || (date.year % 4 == 0 && date.year % 100 != 0)
    {
        366.0
    } else {
        365.0
    };
    let days_elapsed = match date.month {
        1 => 0,
        2 => 31,
        3 => 59,
        4 => 90,
        5 => 120,
        6 => 151,
        7 => 181,
        8 => 212,
        9 => 243,
        10 => 273,
        11 => 304,
        _ => 334,
    } + u32::from(date.day.saturating_sub(1))
        + if current_year_days == 366.0 && date.month > 2 {
            1
        } else {
            0
        };
    tech.start_year.saturating_sub(date.year) as f64 - days_elapsed as f64 / current_year_days
}

pub fn daily_speed(
    tech: &Technology,
    country: &CountryResearch,
    active: &ActiveResearch,
    rules: &ResearchRules,
    date: GameDate,
) -> f64 {
    let categories = tech
        .categories
        .iter()
        .map(|cat| {
            country.category_bonuses.get(cat).copied().unwrap_or(0.0)
                + country
                    .source_category_bonuses
                    .get(cat)
                    .copied()
                    .unwrap_or(0.0)
        })
        .sum::<f64>();
    let sharing = country
        .sharing_bonuses
        .get(&tech.id)
        .copied()
        .unwrap_or(0.0);
    let source_speed = country
        .source_modifiers
        .values()
        .map(|m| m.get("research_speed_factor").copied().unwrap_or(0.0))
        .sum::<f64>();
    let speed =
        (1.0 + source_speed + country.speed_bonus + categories + sharing + active.locked_bonus)
            .max(rules.minimum_speed);
    let ahead = (years_ahead(tech, date) - active.ahead_reduction).max(0.0);
    speed / (1.0 + rules.year_ahead_penalty * ahead)
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct ResearchWorld {
    pub countries: BTreeMap<String, CountryResearch>,
    pub global_flags: BTreeSet<String>,
    pub day_index: u64,
}
impl ResearchWorld {
    pub fn country(&self, tag: &str) -> Option<&CountryResearch> {
        self.countries.get(tag)
    }
    pub fn country_mut(
        &mut self,
        tag: &str,
        slots: usize,
        rules: &ResearchRules,
    ) -> &mut CountryResearch {
        self.countries
            .entry(tag.to_owned())
            .or_insert_with(|| CountryResearch::new(slots, rules))
    }
    pub fn tick_country(
        &mut self,
        tag: &str,
        catalogue: &ResearchCatalogue,
        rules: &ResearchRules,
        date: GameDate,
    ) {
        if let Some(c) = self.countries.get_mut(tag) {
            c.context.global_flags = self.global_flags.clone();
            let before = c.context.global_flags.clone();
            c.tick(catalogue, rules, date);
            for flag in before.difference(&c.context.global_flags) {
                self.global_flags.remove(flag);
            }
            self.global_flags
                .extend(c.context.global_flags.difference(&before).cloned());
        }
        for c in self.countries.values_mut() {
            c.context.global_flags = self.global_flags.clone();
        }
    }
    /// Deterministic hands-off AI, checked weekly. More complex strategic AI
    /// conditions remain out of scope until imported script conditions exist.
    pub fn ai_choose(
        &mut self,
        tag: &str,
        catalogue: &ResearchCatalogue,
        rules: &ResearchRules,
        date: GameDate,
    ) {
        if let Some(country) = self.countries.get_mut(tag) {
            Self::ai_choose_country(country, catalogue, rules, date);
        }
    }

    /// `ai_choose` for many countries at once. It reads and writes nothing but the
    /// country itself (plus the shared catalogue, rules and date), so countries are
    /// processed on separate threads with exactly the same result as one after
    /// another.
    pub fn ai_choose_many(
        &mut self,
        tags: &[String],
        catalogue: &ResearchCatalogue,
        rules: &ResearchRules,
        date: GameDate,
    ) {
        let mut jobs: Vec<(String, CountryResearch)> = tags
            .iter()
            .filter_map(|t| self.countries.remove(t).map(|c| (t.clone(), c)))
            .collect();
        crate::parallel::for_each_mut(&mut jobs, |(_, country)| {
            Self::ai_choose_country(country, catalogue, rules, date);
        });
        self.countries.extend(jobs);
    }

    fn ai_choose_country(
        country: &mut CountryResearch,
        catalogue: &ResearchCatalogue,
        rules: &ResearchRules,
        date: GameDate,
    ) {
        for index in 0..country.slots.len() {
            if country.slots[index].active.is_some() {
                continue;
            }
            let choice = catalogue
                .technologies
                .values()
                .filter(|tech| {
                    tech.ai_weight > 0.0 && catalogue.can_research(&tech.id, country).is_ok()
                })
                .map(|tech| {
                    let ahead = (years_ahead(tech, date) - 0.0).max(0.0);
                    (tech.ai_weight / (1.0 + ahead * 4.0), tech.id.clone())
                })
                .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| b.1.cmp(&a.1)))
                .map(|(_, id)| id);
            if let Some(id) = choice {
                let _ = country.start(index, &id, catalogue, rules, date);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// Parallel AI research choice must equal the sequential one exactly, for any
    /// thread count: countries are independent.
    #[test]
    fn ai_choose_many_matches_sequential_for_any_thread_count() {
        let mut cat = ResearchCatalogue::default();
        for i in 0..40u32 {
            let mut t = Technology::sample(&format!("t{i}"), 1936 + i % 5, 0.3 + f64::from(i) * 0.01);
            t.ai_weight = 1.0 + f64::from((i * 7) % 11);
            if i >= 8 {
                t.prerequisites.insert(format!("t{}", i - 8));
            }
            cat.insert(t).unwrap();
        }
        cat.validate().unwrap();
        let rules = ResearchRules::default();
        let build = || {
            let mut w = ResearchWorld::default();
            for n in 0..37 {
                let c = w.country_mut(&format!("C{n:02}"), 1 + n % 4, &rules);
                // Different starting positions so the countries really differ.
                for i in 0..(n % 5) {
                    c.researched.insert(format!("t{i}"));
                }
            }
            w
        };
        let tags: Vec<String> = (0..37).map(|n| format!("C{n:02}")).collect();
        let date = GameDate::START;
        let mut sequential = build();
        for tag in &tags {
            sequential.ai_choose(tag, &cat, &rules, date);
        }
        let reference = serde_json::to_string(&sequential.countries).unwrap();
        assert!(
            sequential.countries.values().any(|c| c.slots.iter().any(|s| s.active.is_some())),
            "the test must actually start research"
        );
        for threads in [1, 2, 4, 8] {
            crate::parallel::set_thread_override(Some(threads));
            let mut w = build();
            w.ai_choose_many(&tags, &cat, &rules, date);
            assert_eq!(serde_json::to_string(&w.countries).unwrap(), reference, "{threads} threads");
        }
        crate::parallel::set_thread_override(None);
    }

    use super::*;
    fn tree() -> ResearchCatalogue {
        let mut tree = ResearchCatalogue::default();
        let mut a = Technology::sample("a", 1936, 1.0);
        a.categories.insert("industry".into());
        let mut b = Technology::sample("b", 1937, 1.0);
        b.prerequisites.insert("a".into());
        b.xor.insert("c".into());
        let mut c = Technology::sample("c", 1937, 1.0);
        c.prerequisites.insert("a".into());
        let mut focus = Technology::sample("focus_only", 1936, 1.0);
        focus.allow = Requirement::Always(false);
        for t in [a, b, c, focus] {
            tree.insert(t).unwrap();
        }
        tree.validate().unwrap();
        tree
    }
    #[test]
    fn timing_and_parallel_research() {
        let tree = tree();
        let rules = ResearchRules::default();
        let mut c = CountryResearch::new(2, &rules);
        let mut day = GameDate::START;
        c.start(0, "a", &tree, &rules, day).unwrap();
        assert_eq!(c.estimated_days(0, &tree, &rules, day), Some(110));
        for _ in 0..110 {
            c.tick(&tree, &rules, day);
            day.advance_one_day();
        }
        assert!(c.researched.contains("a"));
        assert!(c.slots[1].saved_days == 30.0);
        assert_eq!(c.slots[0].active.is_none(), true);
    }
    #[test]
    fn bonus_saved_days_and_limited_use_apply_at_start() {
        let tree = tree();
        let rules = ResearchRules::default();
        let mut c = CountryResearch::new(1, &rules);
        c.slots[0].saved_days = 30.0;
        c.available_bonuses.push(ResearchBonus {
            name: "focus".into(),
            categories: BTreeSet::new(),
            technologies: BTreeSet::new(),
            category: Some("industry".into()),
            technology: None,
            speed: 0.5,
            ahead_reduction_years: 0.0,
            uses: 1,
        });
        c.start(0, "a", &tree, &rules, GameDate::START).unwrap();
        assert_eq!(c.slots[0].active.as_ref().unwrap().progress, 45.0);
        assert_eq!(c.available_bonuses[0].uses, 0);
        assert!(c.slots[0].saved_days == 0.0);
    }
    #[test]
    fn technology_dependencies_xor_and_focus_gates() {
        let tree = tree();
        let rules = ResearchRules::default();
        let mut c = CountryResearch::new(2, &rules);
        assert!(c.start(0, "b", &tree, &rules, GameDate::START).is_err());
        assert!(
            c.start(0, "focus_only", &tree, &rules, GameDate::START)
                .is_err()
        );
        assert!(c.grant("focus_only", &tree));
        assert!(c.grant("a", &tree));
        c.start(0, "b", &tree, &rules, GameDate::START).unwrap();
        assert!(c.start(1, "c", &tree, &rules, GameDate::START).is_err());
    }
    #[test]
    fn ahead_penalty_drops_over_calendar_and_ahead_reduction_works() {
        let tech = Technology::sample("t", 1938, 1.0);
        let rules = ResearchRules::default();
        let c = CountryResearch::new(1, &rules);
        let mut active = ActiveResearch {
            tech_id: "t".into(),
            progress: 0.0,
            cost_coefficient: 1.0,
            locked_bonus: 0.0,
            ahead_reduction: 0.0,
        };
        let jan = GameDate::START;
        let dec = GameDate {
            year: 1937,
            month: 12,
            day: 31,
        };
        assert!(
            daily_speed(&tech, &c, &active, &rules, dec)
                > daily_speed(&tech, &c, &active, &rules, jan)
        );
        active.ahead_reduction = 1.0;
        assert!(daily_speed(&tech, &c, &active, &rules, jan) > 0.3);
        assert_eq!(
            daily_speed(
                &tech,
                &c,
                &active,
                &rules,
                GameDate {
                    year: 1938,
                    month: 1,
                    day: 1
                }
            ),
            1.0
        );
    }
    #[test]
    fn branch_ancestors_unsupported_conditions_and_cycle_validation() {
        let mut tree = tree();
        tree.technologies.get_mut("a").unwrap().allow_branch =
            Requirement::HasCountryFlag("program".into());
        let mut c = CountryResearch::new(1, &ResearchRules::default());
        assert!(!tree.visible("b", &c));
        c.flags.insert("program".into());
        assert!(tree.visible("b", &c));
        tree.technologies.get_mut("a").unwrap().allow = Requirement::Unsupported("x".into());
        assert!(!tree.visible("a", &c));
        tree.technologies
            .get_mut("a")
            .unwrap()
            .prerequisites
            .insert("b".into());
        assert!(tree.validate().is_err());
    }
    #[test]
    fn slot_resize_does_not_delete_active_research() {
        let tree = tree();
        let rules = ResearchRules::default();
        let mut c = CountryResearch::new(2, &rules);
        c.start(1, "a", &tree, &rules, GameDate::START).unwrap();
        assert!(c.resize_slots(1, &rules).is_err());
        assert!(c.cancel(1));
        assert!(c.resize_slots(1, &rules).is_ok());
    }
    #[test]
    fn speed_bonuses_are_additive_and_respect_ten_percent_floor() {
        let tree = tree();
        let rules = ResearchRules::default();
        let mut country = CountryResearch::new(1, &rules);
        let tech = &tree.technologies["a"];
        let active = ActiveResearch {
            tech_id: "a".into(),
            progress: 0.0,
            cost_coefficient: 1.0,
            locked_bonus: 0.0,
            ahead_reduction: 0.0,
        };
        country.speed_bonus = 0.5;
        country.category_bonuses.insert("industry".into(), 0.1);
        assert!(
            (daily_speed(tech, &country, &active, &rules, GameDate::START) - 1.6).abs() < 1e-10
        );
        country.speed_bonus = -2.0;
        assert!(
            (daily_speed(tech, &country, &active, &rules, GameDate::START) - 0.1).abs() < 1e-10
        );
    }
    #[test]
    fn speed_changes_affect_ongoing_research_but_used_focus_bonus_does_not() {
        let tree = tree();
        let rules = ResearchRules::default();
        let mut country = CountryResearch::new(1, &rules);
        country.available_bonuses.push(ResearchBonus {
            name: "focus".into(),
            categories: BTreeSet::new(),
            technologies: BTreeSet::new(),
            category: Some("industry".into()),
            technology: None,
            speed: 0.5,
            ahead_reduction_years: 1.0,
            uses: 1,
        });
        country
            .start(0, "a", &tree, &rules, GameDate::START)
            .unwrap();
        let active = country.slots[0].active.as_ref().unwrap().clone();
        let tech = &tree.technologies["a"];
        assert!(
            (daily_speed(tech, &country, &active, &rules, GameDate::START) - 1.5).abs() < 1e-10
        );
        country.speed_bonus = 0.2;
        assert!(
            (daily_speed(tech, &country, &active, &rules, GameDate::START) - 1.7).abs() < 1e-10
        );
        assert_eq!(country.available_bonuses[0].uses, 0);
    }
    #[test]
    fn era_ahead_dynamic_eta_is_recomputed_from_the_day_step() {
        let mut cat = ResearchCatalogue::default();
        cat.insert(Technology::sample("future", 1938, 1.0)).unwrap();
        let rules = ResearchRules::default();
        let mut c = CountryResearch::new(1, &rules);
        c.start(0, "future", &cat, &rules, GameDate::START).unwrap();
        let eta_1936 = c.estimated_days(0, &cat, &rules, GameDate::START).unwrap();
        let eta_later = c
            .estimated_days(
                0,
                &cat,
                &rules,
                GameDate {
                    year: 1937,
                    month: 12,
                    day: 31,
                },
            )
            .unwrap();
        assert!(eta_1936 > eta_later);
        assert!(eta_1936 > 110);
    }
    #[test]
    fn tech_speed_modifier_does_not_replace_manual_country_bonus() {
        let mut cat = tree();
        cat.technologies
            .get_mut("a")
            .unwrap()
            .modifiers
            .insert("research_speed_factor".into(), 0.1);
        let rules = ResearchRules::default();
        let mut c = CountryResearch::new(1, &rules);
        c.speed_bonus = 0.25;
        c.grant("a", &cat);
        assert!((c.speed_bonus - 0.35).abs() < 1e-10);
    }

    #[test]
    fn research_grants_unlocks_and_country_state_isolated() {
        let mut tree = tree();
        tree.technologies
            .get_mut("a")
            .unwrap()
            .unlocks
            .insert("equipment:test".into());
        tree.technologies
            .get_mut("a")
            .unwrap()
            .modifiers
            .insert("research_speed_factor".into(), 0.1);
        let mut world = ResearchWorld::default();
        let rules = ResearchRules::default();
        let a = world.country_mut("AAA", 2, &rules);
        a.grant("a", &tree);
        assert!(a.unlocks.contains("equipment:test"));
        assert_eq!(a.speed_bonus, 0.1);
        assert!(world.country("BBB").is_none());
    }
}

/// One global static registry; country progress lives only in ResearchWorld.
pub type TechnologyRegistry = ResearchCatalogue;

#[cfg(test)]
mod branch_tests {
    use super::*;
    #[test]
    fn learned_hidden_path_does_not_bypass_the_only_open_but_unlearned_path() {
        let mut cat = ResearchCatalogue::default();
        crate::research_data::parse_technology_file("technologies={closed={research_cost=1 allow_branch={always=no} path={leads_to_tech=child}} open={research_cost=1 path={leads_to_tech=child}} child={research_cost=1}}",&mut cat).unwrap();
        let mut c = CountryResearch::new(1, &ResearchRules::default());
        c.grant("closed", &cat);
        assert!(cat.displayed("child", &c));
        assert!(cat.can_research("child", &c).is_err());
        c.grant("open", &cat);
        assert!(cat.can_research("child", &c).is_ok());
    }
    #[test]
    fn known_false_ancestor_branch_is_hidden_but_unknown_ancestor_stays_inspectable() {
        let mut cat = ResearchCatalogue::default();
        crate::research_data::parse_technology_file("technologies={root={research_cost=1 allow_branch={always=no} path={leads_to_tech=child}} child={research_cost=1}}",&mut cat).unwrap();
        let c = CountryResearch::new(1, &ResearchRules::default());
        assert!(!cat.displayed("child", &c));
        cat.technologies.get_mut("root").unwrap().allow_branch =
            Requirement::Unsupported("unknown".into());
        assert!(cat.displayed("child", &c));
        assert!(cat.can_research("child", &c).is_err());
    }
}

#[cfg(test)]
mod unresolved_path_tests {
    use super::*;
    #[test]
    fn unknown_path_cost_blocks_research_instead_of_using_a_fabricated_coefficient() {
        let mut cat = ResearchCatalogue::default();
        crate::research_data::parse_technology_file("technologies={parent={research_cost=1 path={leads_to_tech=child research_cost_coeff=@missing}} child={research_cost=1}}",&mut cat).unwrap();
        let rules = ResearchRules::default();
        let mut c = CountryResearch::new(1, &rules);
        c.grant("parent", &cat);
        assert!(c.start(0, "child", &cat, &rules, GameDate::START).is_err());
        assert!(c.slots[0].active.is_none());
    }
}
