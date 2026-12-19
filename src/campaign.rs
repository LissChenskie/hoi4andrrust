//! Bounded campaign interpreter. Mutations use a journal; unknown effects and
//! failed conditions cannot commit half a reward. No vanilla country data lives here.
use crate::{
    combat_rules::{CombatRandom, SeededRandom},
    pdx::{self, Entry},
    research::{CountryResearch, ResearchCatalogue, ResearchRules},
    session::GameSession,
};
pub use hoi4_mobile::script_validation::preflight;
use hoi4_mobile::script_validation::{atom, body, check_event, event, field, fields, instantiate};
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    cell::OnceCell,
    collections::{BTreeMap, BTreeSet},
    ops::{Deref, DerefMut},
};

#[path = "decisions.rs"]
pub mod decisions;
#[path = "on_actions.rs"]
pub mod on_actions;
const STEPS: usize = 10000;
const QUEUE: usize = 4096;

/// HOI4 continent identifiers (`continent.txt` order: europe, north_america,
/// south_america, oceania, africa, asia; index 0 is unknown).
fn continent_id(name: &str) -> Result<u32, String> {
    match name {
        "europe" => Ok(1),
        "north_america" => Ok(2),
        "south_america" => Ok(3),
        "oceania" => Ok(4),
        "africa" => Ok(5),
        "asia" => Ok(6),
        n => n
            .parse::<u32>()
            .map_err(|_| format!("Unknown continent {n}")),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scope {
    Global,
    Country(String),
    State(u32),
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Context {
    pub scope: Scope,
    pub root: Scope,
    pub from: Option<Scope>,
    pub previous: Vec<Scope>,
    #[serde(default)]
    pub tokens: BTreeMap<String, String>,
}
impl Context {
    pub fn country(tag: &str) -> Self {
        let s = Scope::Country(tag.into());
        Self {
            scope: s.clone(),
            root: s,
            from: None,
            previous: vec![],
            tokens: BTreeMap::new(),
        }
    }
    fn enter(&self, s: Scope) -> Self {
        let mut n = self.clone();
        n.previous.push(self.scope.clone());
        n.scope = s;
        n
    }
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CountryPolitics {
    pub power: Option<f64>,
    pub stability: Option<f64>,
    pub war_support: Option<f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Payload {
    Effects(Vec<Entry>),
    Event {
        id: String,
        raw: Vec<Entry>,
    },
    CivilWar(crate::civil_war::SplitPlan),
    OnAction {
        #[serde(default)]
        hook: String,
        raw: Vec<Entry>,
    },
    HookBatch {
        calls: Vec<on_actions::HookCall>,
    },
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scheduled {
    pub id: u64,
    pub due: u64,
    pub context: Context,
    pub source: String,
    pub payload: Payload,
    pub blocked: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingEvent {
    pub id: u64,
    pub event: String,
    pub context: Context,
    pub source: String,
    pub options: Vec<Vec<Entry>>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DynamicModifier {
    pub begun: u64,
    pub expires: Option<u64>,
    pub source: String,
    #[serde(default)]
    pub blocked: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CampaignState {
    pub decisions: decisions::DecisionRuntime,
    pub on_actions: on_actions::OnActionRuntime,
    #[serde(default)]
    pub focuses: crate::focus::FocusCampaign,
    #[serde(default)]
    pub politics: crate::politics::PoliticalRuntime,
    #[serde(default)]
    pub dynamic_modifiers: BTreeMap<String, BTreeMap<String, DynamicModifier>>,
    /// Permanent extra shared building slots per state from
    /// `add_extra_state_shared_building_slots`. A separate layer because the
    /// total is recomputed from the base value after every commit.
    #[serde(default)]
    pub extra_shared_slots: BTreeMap<u32, u16>,
    /// `TAG:idea` -> why its `cancel` condition could not be evaluated. Shown
    /// instead of silently leaving an idea that can never be cancelled.
    #[serde(default)]
    pub idea_cancel_errors: BTreeMap<String, String>,
    pub countries: BTreeMap<String, CountryPolitics>,
    pub state_flags: BTreeMap<u32, BTreeSet<String>>,
    /// State ids that are demilitarized zones, from
    /// `set_demilitarized_zone = yes`. Backs the `is_demilitarized_zone`
    /// trigger under state scope.
    #[serde(default)]
    pub demilitarized_zones: BTreeSet<u32>,
    pub queue: BTreeMap<u64, Scheduled>,
    pub pending: BTreeMap<u64, PendingEvent>,
    pub once: BTreeMap<String, BTreeSet<String>>,
    pub inactive: BTreeSet<String>,
    pub civil_wars: BTreeMap<String, (String, Option<String>)>,
    pub next_id: u64,
    pub last_hour: Option<u64>,
    pub rng: SeededRandom,
    /// HOI4 game rule backing `is_historical_focus_on`. Historical AI only
    /// considers focuses whose `historical_ai` trigger is true.
    #[serde(default = "default_true")]
    pub historical_focus_on: bool,
    /// `country -> target -> wargoal types` created by `create_wargoal`.
    #[serde(default)]
    pub wargoals: BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
    /// `country -> "type:id" -> value` from `add_ai_strategy`.
    #[serde(default)]
    pub ai_strategies: BTreeMap<String, BTreeMap<String, f64>>,
    /// `country -> cosmetic tag` from `set_cosmetic_tag`.
    #[serde(default)]
    pub cosmetic_tags: BTreeMap<String, String>,
    /// `event_target:<name>` -> saved scope from `save_event_target_as`.
    #[serde(default)]
    pub event_targets: BTreeMap<String, Scope>,
    /// `country -> rule -> value` from `set_rule`, backing `has_rule`.
    #[serde(default)]
    pub country_rules: BTreeMap<String, BTreeMap<String, String>>,
    /// `country -> target -> applied opinion modifier IDs`.
    #[serde(default)]
    pub opinions: BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
    /// `country -> name -> value` from `add_named_threat`.
    #[serde(default)]
    pub threats: BTreeMap<String, BTreeMap<String, f64>>,
    /// Navy and air experience pools (`navy_experience` / `air_experience`).
    #[serde(default)]
    pub navy_xp: BTreeMap<String, f64>,
    #[serde(default)]
    pub air_xp: BTreeMap<String, f64>,
}
fn default_true() -> bool {
    true
}
impl Default for CampaignState {
    fn default() -> Self {
        Self {
            decisions: Default::default(),
            on_actions: Default::default(),
            focuses: Default::default(),
            politics: Default::default(),
            extra_shared_slots: BTreeMap::new(),
            idea_cancel_errors: BTreeMap::new(),
            dynamic_modifiers: Default::default(),
            countries: BTreeMap::new(),
            state_flags: BTreeMap::new(),
            demilitarized_zones: BTreeSet::new(),
            queue: BTreeMap::new(),
            pending: BTreeMap::new(),
            once: BTreeMap::new(),
            inactive: BTreeSet::new(),
            civil_wars: BTreeMap::new(),
            next_id: 1,
            last_hour: None,
            rng: SeededRandom::new(19360101),
            historical_focus_on: true,
            wargoals: BTreeMap::new(),
            ai_strategies: BTreeMap::new(),
            cosmetic_tags: BTreeMap::new(),
            event_targets: BTreeMap::new(),
            country_rules: BTreeMap::new(),
            threats: BTreeMap::new(),
            opinions: BTreeMap::new(),
            navy_xp: BTreeMap::new(),
            air_xp: BTreeMap::new(),
        }
    }
}
impl CampaignState {
    pub fn schedule(
        &mut self,
        due: u64,
        context: Context,
        source: String,
        payload: Payload,
    ) -> Result<u64, String> {
        if self.queue.len() + self.pending.len() >= QUEUE {
            return Err("Campaign queue capacity exceeded".into());
        }
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or("Campaign ID exhausted")?;
        self.queue.insert(
            id,
            Scheduled {
                id,
                due,
                context,
                source,
                payload,
                blocked: None,
            },
        );
        Ok(id)
    }
    pub fn validate(&self, w: &crate::world::World, hour: u64) -> Result<(), String> {
        self.decisions.validate(w, hour)?;
        self.on_actions.validate(w, hour)?;
        let scope = |s: &Scope| match s {
            Scope::Global => true,
            Scope::Country(t) => w.countries.contains_key(t),
            Scope::State(i) => w.states.contains_key(i),
        };
        let ctx = |c: &Context| {
            scope(&c.scope)
                && scope(&c.root)
                && c.from.as_ref().is_none_or(scope)
                && c.previous.len() <= 64
                && c.previous.iter().all(scope)
                && c.tokens.len() <= 128
                && c.tokens.iter().all(|(k, v)| {
                    !k.is_empty() && !v.is_empty() && k.len() <= 4096 && v.len() <= 4096
                })
        };
        if self.next_id == 0
            || self.queue.len() + self.pending.len() > QUEUE
            || self.last_hour.is_some_and(|h| h > hour)
        {
            return Err("Invalid campaign counters".into());
        }
        for (id, a) in &self.queue {
            if *id == 0 || *id != a.id || *id >= self.next_id || !ctx(&a.context) {
                return Err("Invalid scheduled script".into());
            }
            if let Payload::HookBatch { calls } = &a.payload {
                if calls.len() > 256
                    || calls
                        .iter()
                        .any(|call| call.hook.is_empty() || !ctx(&call.context))
                {
                    return Err("Invalid saved transition hook batch".into());
                }
            }
        }
        for (id, a) in &self.pending {
            if *id == 0
                || *id != a.id
                || *id >= self.next_id
                || self.queue.contains_key(id)
                || !ctx(&a.context)
            {
                return Err("Invalid pending event".into());
            }
        }
        if self
            .politics
            .last_day
            .iter()
            .any(|(tag, day)| !w.countries.contains_key(tag) || *day > hour / 24)
            || self.politics.income.iter().any(|(tag, i)| {
                !w.countries.contains_key(tag)
                    || [
                        i.base,
                        i.flat,
                        i.factor,
                        i.cost,
                        i.net,
                        i.stability_factor,
                        i.focus_gain,
                        i.focus_factor,
                        i.focus_cost,
                    ]
                    .iter()
                    .any(|n| !n.is_finite())
            })
        {
            return Err("Invalid political income ledger".into());
        }
        if self
            .dynamic_modifiers
            .values()
            .map(|m| m.len())
            .sum::<usize>()
            > 4096
            || self.dynamic_modifiers.iter().any(|(tag, items)| {
                !w.countries.contains_key(tag)
                    || items.iter().any(|(id, m)| {
                        id.is_empty() || m.begun > hour || m.expires.is_some_and(|e| e < m.begun)
                    })
            })
        {
            return Err("Invalid dynamic modifier state".into());
        }
        for (tag, c) in &self.countries {
            if !w.countries.contains_key(tag)
                || [c.power, c.stability, c.war_support]
                    .into_iter()
                    .flatten()
                    .any(|v| !v.is_finite())
                || [c.stability, c.war_support]
                    .into_iter()
                    .flatten()
                    .any(|v| !(0.0..=1.).contains(&v))
            {
                return Err("Invalid political state".into());
            }
        }
        for (tag, f) in &self.focuses.active {
            if !w.countries.contains_key(tag)
                || f.id.is_empty()
                || f.tree.is_empty()
                || !f.progress.is_finite()
                || f.progress < 0.
                || !f.required.is_finite()
                || f.required <= 0.
                || f.progress >= f.required
                || f.begun > hour
            {
                return Err("Invalid active national focus".into());
            }
        }
        if self
            .focuses
            .selected
            .iter()
            .any(|(tag, id)| !w.countries.contains_key(tag) || id.is_empty())
            || self
                .focuses
                .layouts
                .keys()
                .any(|t| !w.countries.contains_key(t))
            || self
                .focuses
                .bypassed
                .keys()
                .any(|t| !w.countries.contains_key(t))
        {
            return Err("Invalid focus country/tree references".into());
        }
        if self.focuses.positions.iter().any(|(tag, nodes)| {
            !w.countries.contains_key(tag)
                || nodes
                    .values()
                    .any(|(x, y)| !x.is_finite() || !y.is_finite())
        }) {
            return Err("Invalid focus layout coordinates".into());
        }
        if self.state_flags.keys().any(|id| !w.states.contains_key(id)) {
            return Err("Invalid state flag".into());
        }
        Ok(())
    }
}
fn integral(old: u64, n: f64) -> Result<u64, String> {
    if !n.is_finite() || n.fract() != 0. || n.abs() >= u64::MAX as f64 {
        return Err("Invalid integral resource amount".into());
    }
    if n < 0. {
        old.checked_sub((-n) as u64)
    } else {
        old.checked_add(n as u64)
    }
    .ok_or_else(|| "Resource overflow/underflow".into())
}
/// A faction change staged by campaign effects and applied against `PeaceSystem`
/// once the journal is committed.
enum FactionOp {
    Create { name: String, leader: String },
    Join { member: String, target: String },
    Leave { member: String },
    SetLeader { actor: String, leader: String },
    Rename { actor: String, name: String },
}
struct Journal<'a> {
    s: &'a GameSession,
    cat: &'a ResearchCatalogue,
    rules: &'a ResearchRules,
    state: Cow<'a, CampaignState>,
    research: BTreeMap<String, CountryResearch>,
    stock: BTreeMap<String, crate::production::CountryProduction>,
    men: BTreeMap<String, u64>,
    /// Staged army experience pools, committed with `men`.
    xp: BTreeMap<String, f64>,
    economy: BTreeMap<u32, crate::state::StateEconomy>,
    /// Staged (cores, claims) per touched state, committed with `economy`.
    relations: BTreeMap<u32, (BTreeSet<String>, BTreeSet<String>)>,
    /// Staged strategic-resource deposits per state, committed to `world`.
    resources: BTreeMap<u32, BTreeMap<String, u32>>,
    /// Staged state owner changes from `transfer_state`.
    transfers: BTreeMap<u32, Option<String>>,
    /// Staged faction operations from focus/decision effects, applied in order.
    factions: Vec<FactionOp>,
    retired: BTreeSet<String>,
    globals: BTreeSet<String>,
    budget: usize,
    completing: BTreeSet<(String, String)>,
    decision_timers: BTreeMap<(String, String), (bool, Option<u64>)>,
    deferred_hooks: std::collections::VecDeque<on_actions::HookCall>,
    hook_depth: usize,
}

/// Read accesses to a country's research must not stage a clone: the campaign
/// interpreter evaluates predicates far more often than it changes research.
/// Staging is deferred until the first mutable access through `DerefMut`, so a
/// read-only transaction can be discarded without an expensive global commit.
struct ResearchGuard<'j, 'a> {
    journal: &'j mut Journal<'a>,
    tag: String,
    fallback: OnceCell<CountryResearch>,
}
impl<'j, 'a> ResearchGuard<'j, 'a> {
    fn eval_context(&self) -> crate::research_script::EvalContext<'_> {
        crate::research_script::EvalContext {
            date: Some(self.journal.s.clock.date),
            global_flags: Some(&self.journal.globals),
            at_war: Some(
                self.journal
                    .s
                    .military
                    .wars
                    .iter()
                    .any(|(a, b)| a == &self.tag || b == &self.tag),
            ),
        }
    }
}
impl Deref for ResearchGuard<'_, '_> {
    type Target = CountryResearch;
    fn deref(&self) -> &Self::Target {
        self.journal
            .research
            .get(&self.tag)
            .or_else(|| self.journal.s.research.country(&self.tag))
            .unwrap_or_else(|| {
                self.fallback.get_or_init(|| {
                    let mut c = CountryResearch::new(0, self.journal.rules);
                    c.context.tag = self.tag.clone();
                    c.context.original_tag = self.tag.clone();
                    c
                })
            })
    }
}
impl DerefMut for ResearchGuard<'_, '_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        let tag = self.tag.clone();
        let fallback = self.fallback.take();
        let journal = &mut *self.journal;
        let Journal {
            s,
            rules,
            research,
            globals,
            ..
        } = journal;
        research.entry(tag.clone()).or_insert_with(|| {
            let mut c = fallback.or_else(|| s.research.country(&tag).cloned()).unwrap_or_else(|| {
                let mut c = CountryResearch::new(0, rules);
                c.context.tag = tag.clone();
                c.context.original_tag = tag.clone();
                c
            });
            c.context.date = Some(s.clock.date);
            c.context.global_flags = globals.clone();
            c.context.at_war = Some(
                s.military
                    .wars
                    .iter()
                    .any(|(a, b)| a == &tag || b == &tag),
            );
            c
        })
    }
}

impl<'a> Journal<'a> {
    fn new(s: &'a GameSession, cat: &'a ResearchCatalogue, rules: &'a ResearchRules) -> Self {
        Self {
            s,
            cat,
            rules,
            state: Cow::Borrowed(&s.campaign),
            research: BTreeMap::new(),
            stock: BTreeMap::new(),
            men: BTreeMap::new(),
            xp: BTreeMap::new(),
            economy: BTreeMap::new(),
            relations: BTreeMap::new(),
            resources: BTreeMap::new(),
            transfers: BTreeMap::new(),
            factions: Vec::new(),
            retired: BTreeSet::new(),
            globals: s.research.global_flags.clone(),
            budget: STEPS,
            completing: BTreeSet::new(),
            decision_timers: BTreeMap::new(),
            deferred_hooks: Default::default(),
            hook_depth: 0,
        }
    }
    fn step(&mut self, d: usize) -> Result<(), String> {
        if d + self.hook_depth > 64 {
            return Err("Script recursion limit".into());
        }
        self.budget = self
            .budget
            .checked_sub(1)
            .ok_or("Script execution budget")?;
        Ok(())
    }
    fn tag(&self, c: &Context) -> Result<String, String> {
        match &c.scope {
            Scope::Country(t)
                if self.s.world.countries.contains_key(t) && !self.state.inactive.contains(t) =>
            {
                Ok(t.clone())
            }
            _ => Err("Existing active country scope required".into()),
        }
    }
    fn state_cores(&self, id: u32) -> Option<&BTreeSet<String>> {
        self.relations
            .get(&id)
            .map(|r| &r.0)
            .or_else(|| self.s.world.states.get(&id).map(|s| &s.cores))
    }
    fn state_claims(&self, id: u32) -> Option<&BTreeSet<String>> {
        self.relations
            .get(&id)
            .map(|r| &r.1)
            .or_else(|| self.s.world.states.get(&id).map(|s| &s.claims))
    }
    fn relations_mut(
        &mut self,
        id: u32,
    ) -> Result<&mut (BTreeSet<String>, BTreeSet<String>), String> {
        if !self.relations.contains_key(&id) {
            let s = self.s.world.states.get(&id).ok_or("State missing")?;
            self.relations.insert(id, (s.cores.clone(), s.claims.clone()));
        }
        Ok(self.relations.get_mut(&id).expect("inserted above"))
    }
    /// Staged new owner for a state transferred with `transfer_state`.
    fn state_transfer(&mut self, id: u32) -> Result<&mut Option<String>, String> {
        if !self.transfers.contains_key(&id) {
            if !self.s.world.states.contains_key(&id) {
                return Err(format!("Unknown state {id}"));
            }
            self.transfers.insert(id, None);
        }
        Ok(self.transfers.get_mut(&id).expect("inserted above"))
    }
    /// A country argument: a scope keyword (ROOT, THIS, FROM, PREV, owner,
    /// controller) or a tag. Tags need not exist on the map: cores and claims
    /// of countries that are not in play yet are legitimate.
    fn country_arg(&self, raw: &str, c: &Context) -> Result<String, String> {
        if raw.starts_with("event_target:")
            || ["ROOT", "THIS", "FROM", "PREV", "owner", "controller"].contains(&raw)
        {
            return match self.scope(raw, c)? {
                Scope::Country(t) => Ok(t),
                _ => Err(format!("Country required for {raw}")),
            };
        }
        if (1..=8).contains(&raw.len())
            && raw
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        {
            Ok(raw.to_owned())
        } else {
            Err(format!("Invalid country {raw}"))
        }
    }
    /// A state ID argument of a country-scope effect.
    fn state_arg(&mut self, raw: &str, c: &Context) -> Result<u32, String> {
        let n = self.num(raw, c)?;
        if !n.is_finite() || n.fract() != 0. || n < 1. || n > f64::from(u32::MAX) {
            return Err(format!("Invalid state {raw}"));
        }
        let id = n as u32;
        self.s
            .world
            .states
            .contains_key(&id)
            .then_some(id)
            .ok_or_else(|| format!("Unknown state {id}"))
    }
    /// Summed modifier of a country, seeing changes staged by this script.
    fn modifier_of(&self, t: &str, key: &str) -> f64 {
        self.research
            .get(t)
            .or_else(|| self.s.research.country(t))
            .map_or(0., |r| r.modifier(key))
    }
    /// Capital state of a country, resolved from its capital province.
    fn capital_state(&self, t: &str) -> Option<u32> {
        let province = self.s.military.logistics.countries.get(t)?.capital?;
        self.s.world.state_for_province(province).map(|s| s.id)
    }
    /// A state is coastal when any of its provinces is a coastal land province.
    fn state_is_coastal(&self, id: u32) -> bool {
        self.s.world.states.get(&id).is_some_and(|s| {
            s.province_ids.iter().any(|p| {
                self.s
                    .world
                    .geography
                    .provinces
                    .get(p)
                    .is_some_and(|g| g.definition.coastal)
            })
        })
    }
    /// HOI4 major-power check driven by the `MAJOR_*` defines: the top
    /// `MIN_MAJOR_COUNTRIES` factory holders plus anyone above the top-N
    /// average scaled by `ADDITIONAL_MAJOR_COUNTRIES_IC_RATIO`, once they clear
    /// `MAJOR_MIN_FACTORIES`.
    fn is_major(&self, t: &str) -> bool {
        let factories = |tag: &str| {
            self.s.world.country_economy(tag).map_or(0., |e| {
                f64::from(e.civilian_factories + e.military_factories + e.dockyards)
            })
        };
        let defs = &self.s.military.catalogue.literal_defines;
        let min = defs
            .get("NDefines.NCountry.MAJOR_MIN_FACTORIES")
            .copied()
            .unwrap_or(35.);
        let min_count = defs
            .get("NDefines.NCountry.MIN_MAJOR_COUNTRIES")
            .copied()
            .unwrap_or(7.)
            .max(1.);
        let ratio = defs
            .get("NDefines.NCountry.ADDITIONAL_MAJOR_COUNTRIES_IC_RATIO")
            .copied()
            .unwrap_or(0.7);
        let own = factories(t);
        if own < min {
            return false;
        }
        let mut counts: Vec<f64> = self
            .s
            .world
            .countries
            .keys()
            .filter(|tag| !self.state.inactive.contains(*tag))
            .map(|tag| factories(tag))
            .collect();
        counts.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
        let n = (min_count as usize).min(counts.len());
        if n == 0 {
            return false;
        }
        let top_avg = counts[..n].iter().sum::<f64>() / n as f64;
        own >= counts[n - 1] || own >= top_avg * ratio
    }
    /// Two countries are neighbours when their controlled territory shares a
    /// physical land border.
    fn countries_neighbor(&self, a: &str, b: &str) -> bool {
        if a == b {
            return false;
        }
        let world = &self.s.world;
        for s in world.states.values() {
            if world.state_controller(s.id) != Some(a) {
                continue;
            }
            for &p in &s.province_ids {
                if world
                    .geography
                    .land_neighbors(p)
                    .any(|e| world.controller_of_province(e.to) == Some(b))
                {
                    return true;
                }
            }
        }
        false
    }
    /// Read-only view of a country in the same environment `research` gives
    fn research(&mut self, t: &str) -> ResearchGuard<'_, 'a> {
        ResearchGuard {
            journal: self,
            tag: t.to_owned(),
            fallback: OnceCell::new(),
        }
    }
    fn num(&mut self, a: &str, c: &Context) -> Result<f64, String> {
        if let Ok(n) = a.parse::<f64>() {
            return if n.is_finite() {
                Ok(n)
            } else {
                Err("Non-finite value".into())
            };
        }
        if let Some((kind, id)) = a.split_once('@') {
            if ["days_mission_timeout", "days_decision_timeout"].contains(&kind) {
                let t = self.tag(c)?;
                let timer = self
                    .decision_timers
                    .get(&(t.clone(), id.into()))
                    .copied()
                    .or_else(|| {
                        self.state
                            .decisions
                            .active
                            .get(&t)
                            .and_then(|m| m.get(id))
                            .map(|j| (j.mission, j.deadline))
                    })
                    .ok_or("Decision timer not active")?;
                if timer.0 != (kind == "days_mission_timeout") {
                    return Err("Decision timer type mismatch".into());
                }
                return Ok(timer.1.map_or(-1., |h| {
                    h.saturating_sub(self.s.clock.elapsed_hours) as f64 / 24.
                }));
            }
        }
        let raw = a.strip_prefix("var:").unwrap_or(a);
        let (name, fallback) = match raw.split_once('?') {
            Some((key, n)) => (
                key,
                Some(
                    n.parse::<f64>()
                        .ok()
                        .filter(|n| n.is_finite())
                        .ok_or("Invalid variable fallback")?,
                ),
            ),
            None => (raw, None),
        };
        let (t, key) = if let Some((scope, key)) = name.split_once('.') {
            let Scope::Country(t) = self.scope(scope, c)? else {
                return Err("Numeric variable requires country".into());
            };
            (t, key)
        } else {
            (self.tag(c)?, name)
        };
        self.research(&t)
            .context
            .variables
            .get(key)
            .copied()
            .or(fallback)
            .filter(|n| n.is_finite())
            .ok_or_else(|| format!("Unknown expression {a}"))
    }
    fn scope(&self, k: &str, c: &Context) -> Result<Scope, String> {
        let x = match k {
            "THIS" => Some(c.scope.clone()),
            "ROOT" => Some(c.root.clone()),
            "FROM" => c.from.clone(),
            "PREV" => c.previous.last().cloned(),
            "capital_scope" | "CAPITAL" if matches!(c.scope, Scope::Country(_)) => {
                let Scope::Country(t) = &c.scope else {
                    unreachable!()
                };
                self.capital_state(t).map(Scope::State)
            }
            "owner" | "controller" => {
                if let Scope::State(id) = c.scope {
                    if k == "owner" {
                        self.s.world.states.get(&id).and_then(|s| s.owner.clone())
                    } else {
                        self.s.world.state_controller(id).map(str::to_owned)
                    }
                    .map(Scope::Country)
                } else {
                    None
                }
            }
            k if k.starts_with("event_target:") => self
                .state
                .event_targets
                .get(&k["event_target:".len()..])
                .cloned(),
            k if self.s.world.countries.contains_key(k) => Some(Scope::Country(k.into())),
            k => k
                .parse()
                .ok()
                .filter(|i| self.s.world.states.contains_key(i))
                .map(Scope::State),
        };
        x.filter(|s| !matches!(s, Scope::Global))
            .ok_or_else(|| format!("Unknown scope {k}"))
    }
    fn refresh_dynamic(&mut self, t: &str) -> Result<(), String> {
        let active = self
            .state
            .dynamic_modifiers
            .get(t)
            .cloned()
            .unwrap_or_default();
        let ctx = Context::country(t);
        // Read existing dynamic modifiers without cloning the country research
        // state up front; most days recompute identical values.
        let existing: BTreeMap<String, BTreeMap<String, f64>> = self
            .research
            .get(t)
            .or_else(|| self.s.research.country(t))
            .map(|c| {
                c.source_modifiers
                    .iter()
                    .filter(|(k, _)| k.starts_with("dynamic:"))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let mut desired = BTreeMap::<String, BTreeMap<String, f64>>::new();
        let mut removals: Vec<String> = Vec::new();
        let mut cleared: Vec<String> = Vec::new();
        for (id, job) in active {
            self.step(0)?;
            let cat = self.cat;
            if job.expires.is_some_and(|h| h <= self.s.clock.elapsed_hours) {
                removals.push(id);
                continue;
            }
            let raw = hoi4_mobile::script_validation::dynamic_definition(cat, &id)?;
            if let Some(b) = pdx::block(raw, "remove_trigger") {
                if self.conditions(b, &ctx, 0)? {
                    removals.push(id);
                    continue;
                }
            }
            let enabled = match pdx::block(raw, "enable") {
                Some(b) => self.conditions(b, &ctx, 0)?,
                None => true,
            };
            if enabled {
                let mut values = BTreeMap::new();
                for e in raw
                    .iter()
                    .filter(|e| crate::research::modifier_consumer(&e.key).is_some())
                {
                    let n = self.num(atom(e)?, &ctx)?;
                    let value = values.entry(e.key.clone()).or_insert(0.);
                    *value += n;
                    if !value.is_finite() {
                        return Err("Dynamic modifier overflow".into());
                    }
                }
                desired.insert(format!("dynamic:{id}"), values);
            }
            // Only report a stale block for clearing; writing it unconditionally
            // would clone the whole campaign state for every country each day.
            if job.blocked.is_some() {
                cleared.push(id);
            }
        }
        if !removals.is_empty() {
            let m = self
                .state
                .to_mut()
                .dynamic_modifiers
                .get_mut(t)
                .unwrap();
            for id in &removals {
                m.remove(id);
            }
        }
        if !cleared.is_empty() {
            let m = self
                .state
                .to_mut()
                .dynamic_modifiers
                .get_mut(t)
                .unwrap();
            for id in &cleared {
                if let Some(job) = m.get_mut(id) {
                    job.blocked = None;
                }
            }
        }
        if desired != existing {
            let modifiers = &mut self.research(t).source_modifiers;
            modifiers.retain(|k, _| !k.starts_with("dynamic:"));
            modifiers.extend(desired);
        }
        Ok(())
    }
    fn conditions(&mut self, b: &[Entry], c: &Context, d: usize) -> Result<bool, String> {
        let mut ok = true;
        let mut i = 0;
        while let Some(e) = b.get(i) {
            i += 1;
            if e.key.eq_ignore_ascii_case("if") {
                let mut branches = vec![(false, body(e)?)];
                while let Some(e) = b.get(i).filter(|e| {
                    e.key.eq_ignore_ascii_case("else_if") || e.key.eq_ignore_ascii_case("else")
                }) {
                    branches.push((e.key.eq_ignore_ascii_case("else"), body(e)?));
                    i += 1;
                }
                for (otherwise, branch) in branches {
                    if otherwise
                        || self.conditions(
                            pdx::keyword_block(branch, "limit")
                                .ok_or("Trigger if limit missing")?,
                            c,
                            d + 1,
                        )?
                    {
                        let selected: Vec<_> = branch
                            .iter()
                            .filter(|e| !e.key.eq_ignore_ascii_case("limit"))
                            .cloned()
                            .collect();
                        ok &= self.conditions(&selected, c, d + 1)?;
                        break;
                    }
                }
                continue;
            }
            self.step(d)?;
            let v = match e.key.as_str() {
                "AND" | "and" => self.conditions(body(e)?, c, d + 1)?,
                "OR" | "NOT" | "NOR" | "NAND" => {
                    let mut v = Vec::new();
                    for e in body(e)? {
                        v.push(self.conditions(std::slice::from_ref(e), c, d + 1)?)
                    }
                    match e.key.as_str() {
                        "OR" => v.iter().any(|v| *v),
                        "NAND" => !v.iter().all(|v| *v),
                        _ => !v.iter().any(|v| *v),
                    }
                }
                "always" => match atom(e)? {
                    "yes" => true,
                    "no" => false,
                    _ => return Err("Invalid always predicate".into()),
                },
                "hidden_trigger" | "custom_trigger_tooltip" => {
                    let b: Vec<_> = body(e)?
                        .iter()
                        .filter(|e| e.key != "tooltip")
                        .cloned()
                        .collect();
                    self.conditions(&b, c, d + 1)?
                }
                "check_variable" => self.check_variable(e, c)?,
                "has_government" => {
                    let t = self.tag(c)?;
                    let ideology = self
                        .research(&t)
                        .context
                        .ideology
                        .clone();
                    // Without a ruling ideology the government cannot match;
                    // degrade to false instead of failing the whole script.
                    match ideology {
                        Some(ideology) => ideology == self.token_name(atom(e)?, c)?,
                        None => false,
                    }
                }
                "has_decision" | "has_active_mission" => {
                    let t = self.tag(c)?;
                    let id = atom(e)?;
                    self.state
                        .decisions
                        .active
                        .get(&t)
                        .and_then(|m| m.get(id))
                        .is_some_and(|job| job.mission == (e.key == "has_active_mission"))
                }
                "has_dynamic_modifier" => {
                    let t = self.tag(c)?;
                    let id = if let Some(id) = e.atom() {
                        id
                    } else {
                        fields(e, &["modifier"])?;
                        field(body(e)?, "modifier")?
                    };
                    self.state
                        .dynamic_modifiers
                        .get(&t)
                        .and_then(|m| m.get(id))
                        .is_some_and(|m| m.expires.is_none_or(|h| h > self.s.clock.elapsed_hours))
                }
                "has_focus_tree" => {
                    let t = self.tag(c)?;
                    match self.state.focuses.selected.get(&t) {
                        Some(id) => id.as_str() == atom(e)?,
                        // Without a selected tree for the country the
                        // predicate is simply false.
                        None => false,
                    }
                }
                "focus_progress" => {
                    let mut seen = BTreeSet::new();
                    if body(e)?.iter().any(|e| {
                        !["focus", "progress"].contains(&e.key.as_str())
                            || !seen.insert(&e.key)
                            || (e.key == "focus" && e.operator != "=")
                    }) {
                        return Err("Invalid/duplicate focus_progress field".into());
                    }
                    let t = self.tag(c)?;
                    let raw = body(e)?;
                    let id = field(raw, "focus")?;
                    let test = raw
                        .iter()
                        .find(|e| e.key == "progress")
                        .ok_or("Progress comparator missing")?;
                    let progress = if self.research(&t).context.completed_focuses.contains(id) {
                        1.
                    } else {
                        self.state
                            .focuses
                            .active
                            .get(&t)
                            .filter(|a| a.id == id)
                            .map_or(0., |a| a.progress / a.required)
                    };
                    let target = self.num(atom(test)?, c)?;
                    match test.operator.as_str() {
                        ">" => progress > target,
                        "<" => progress < target,
                        ">=" => progress >= target,
                        "<=" => progress <= target,
                        "=" | "==" => progress == target,
                        "!=" => progress != target,
                        _ => return Err("Invalid focus progress comparison".into()),
                    }
                }
                "has_completed_focus" => {
                    let t = self.tag(c)?;
                    self.research(&t)
                        .context
                        .completed_focuses
                        .contains(atom(e)?)
                        || self
                            .state
                            .focuses
                            .bypassed
                            .get(&t)
                            .is_some_and(|b| b.contains(atom(e).unwrap()))
                }
                "has_capitulated" => {
                    let t = self.tag(c)?;
                    let yes = self.s.peace.capitulated.contains(&t);
                    match atom(e)? {
                        "yes" => yes,
                        "no" => !yes,
                        _ => return Err("Invalid has_capitulated".into()),
                    }
                }
                "exists" | "country_exists" => {
                    let t = self.country_arg(atom(e)?, c)?;
                    self.s.world.countries.contains_key(&t) && !self.state.inactive.contains(&t)
                }
                "has_war_with" => {
                    let a = self.tag(c)?;
                    let b = self.country_arg(atom(e)?, c)?;
                    self.s.military.at_war(&a, &b)
                }
                "is_faction_leader" => {
                    let t = self.tag(c)?;
                    let yes = self
                        .s
                        .peace
                        .faction_of(&t)
                        .is_some_and(|f| f.leader == t);
                    match atom(e)? {
                        "yes" => yes,
                        "no" => !yes,
                        _ => return Err("Invalid is_faction_leader".into()),
                    }
                }
                "is_in_faction_with" => {
                    let t = self.tag(c)?;
                    let other = self.country_arg(atom(e)?, c)?;
                    let mine = self.s.peace.faction_of(&t).map(|f| f.name.clone());
                    mine.is_some() && mine == self.s.peace.faction_of(&other).map(|f| f.name.clone())
                }
                "is_subject_of" => {
                    let t = self.tag(c)?;
                    let other = match e.atom() {
                        Some(v) => self.country_arg(v, c)?,
                        None => {
                            fields(e, &["target", "type"])?;
                            self.country_arg(field(body(e)?, "target")?, c)?
                        }
                    };
                    self.s.peace.subjects.get(&t) == Some(&other)
                }
                "is_subject" => {
                    let t = self.tag(c)?;
                    let yes = self.s.peace.subjects.get(&t).is_some();
                    match atom(e)? {
                        "yes" => yes,
                        "no" => !yes,
                        _ => return Err("Invalid is_subject".into()),
                    }
                }
                "TAG" => {
                    let t = self.tag(c)?;
                    let other = self.country_arg(atom(e)?, c)?;
                    t == other
                }
                // Character-roster predicates. The importer currently keeps
                // character definitions as commander data only, so these
                // predicates cannot be answered truthfully; they degrade to
                // false (the same policy as has_government/has_game_rule for
                // missing data) instead of failing the whole script.
                "has_country_leader" | "has_country_leader_with_trait" | "has_character" => {
                    false
                }
                "is_country_leader" => {
                    match atom(e)? {
                        "yes" => false,
                        "no" => true,
                        _ => return Err("Invalid is_country_leader".into()),
                    }
                }
                "num_subjects" => {
                    let t = self.tag(c)?;
                    let n = self
                        .s
                        .peace
                        .subjects
                        .values()
                        .filter(|overlord| *overlord == &t)
                        .count() as f64;
                    let target = self.num(atom(e)?, c)?;
                    match e.operator.as_str() {
                        ">" => n > target,
                        ">=" => n >= target,
                        "<" => n < target,
                        "<=" => n <= target,
                        "=" | "==" => n == target,
                        "!=" => n != target,
                        _ => return Err("Invalid num_subjects comparison".into()),
                    }
                }
                "is_major" => {
                    let t = self.tag(c)?;
                    let yes = self.is_major(&t);
                    match atom(e)? {
                        "yes" => yes,
                        "no" => !yes,
                        _ => return Err("Invalid is_major".into()),
                    }
                }
                "is_historical_focus_on" => {
                    let yes = self.state.historical_focus_on;
                    match atom(e)? {
                        "yes" => yes,
                        "no" => !yes,
                        _ => return Err("Invalid is_historical_focus_on".into()),
                    }
                }
                "is_ai" => {
                    let t = self.tag(c)?;
                    let yes = self.s.player_country.as_deref() != Some(t.as_str());
                    match atom(e)? {
                        "yes" => yes,
                        "no" => !yes,
                        _ => return Err("Invalid is_ai".into()),
                    }
                }
                "has_variable" => {
                    let t = self.tag(c)?;
                    let name = atom(e)?;
                    let ctx = &self.research(&t).context;
                    ctx.variables.contains_key(name) || ctx.token_variables.contains_key(name)
                }
                "has_rule" => {
                    let t = self.tag(c)?;
                    let (rule, value) = match e.atom() {
                        Some(rule) => (rule.to_owned(), "yes".to_owned()),
                        None => {
                            let raw = body(e)?;
                            (field(raw, "rule")?.to_owned(), field(raw, "value")?.to_owned())
                        }
                    };
                    self.state
                        .country_rules
                        .get(&t)
                        .and_then(|r| r.get(&rule))
                        .is_some_and(|v| v == &value)
                }
                "has_cosmetic_tag" => {
                    let t = self.tag(c)?;
                    self.state.cosmetic_tags.get(&t).map(String::as_str) == Some(atom(e)?)
                }
                // `has_character` / `has_country_leader*` need the country-leader
                // and character roster. The importer currently keeps character
                // definitions as commander data only, with no political role or
                // country ownership, so these stay explicit unsupported
                // predicates instead of returning a misleading `false`.
                "has_opinion" => {
                    let t = self.tag(c)?;
                    let raw = body(e)?;
                    let other = self.country_arg(field(raw, "target")?, c)?;
                    let current: f64 = self
                        .state
                        .opinions
                        .get(&t)
                        .and_then(|m| m.get(&other))
                        .map(|ids| {
                            ids.iter()
                                .filter_map(|id| self.cat.scripts.opinion_values.get(id))
                                .sum()
                        })
                        .unwrap_or(0.);
                    let test = raw
                        .iter()
                        .find(|e| e.key == "value")
                        .ok_or("Opinion comparator missing")?;
                    let target = self.num(atom(test)?, c)?;
                    match test.operator.as_str() {
                        ">" => current > target,
                        ">=" => current >= target,
                        "<" => current < target,
                        "<=" => current <= target,
                        "=" | "==" => current == target,
                        "!=" => current != target,
                        _ => return Err("Invalid opinion comparison".into()),
                    }
                }
                "has_wargoal_against" => {
                    let t = self.tag(c)?;
                    let other = self.country_arg(atom(e)?, c)?;
                    self.state
                        .wargoals
                        .get(&t)
                        .and_then(|m| m.get(&other))
                        .is_some_and(|types| !types.is_empty())
                }
                "is_neighbor_of" => {
                    let t = self.tag(c)?;
                    let other = self.country_arg(atom(e)?, c)?;
                    self.countries_neighbor(&t, &other)
                }
                "is_coastal" => {
                    let Scope::State(id) = c.scope else {
                        return Err("State required".into());
                    };
                    let yes = self.state_is_coastal(id);
                    match atom(e)? {
                        "yes" => yes,
                        "no" => !yes,
                        _ => return Err("Invalid is_coastal".into()),
                    }
                }
                "is_capital" => {
                    let Scope::State(id) = c.scope else {
                        return Err("State required".into());
                    };
                    let state_capital = self
                        .s
                        .world
                        .states
                        .get(&id)
                        .and_then(|s| s.owner.clone())
                        .is_some_and(|t| self.capital_state(&t) == Some(id));
                    match atom(e)? {
                        "yes" => state_capital,
                        "no" => !state_capital,
                        t => self.capital_state(t) == Some(id),
                    }
                }
                "is_on_continent" => {
                    let Scope::State(id) = c.scope else {
                        return Err("State required".into());
                    };
                    let want = continent_id(atom(e)?)?;
                    let Some(state) = self.s.world.states.get(&id) else {
                        return Ok(false);
                    };
                    let actual = state
                        .province_ids
                        .iter()
                        .find_map(|p| {
                            self.s
                                .world
                                .geography
                                .provinces
                                .get(p)
                                .map(|g| g.definition.continent)
                        });
                    actual == Some(want)
                }
                "state" => {
                    let Scope::State(current) = c.scope else {
                        return Err("State required".into());
                    };
                    let raw = atom(e)?;
                    let target = if raw == "CAPITAL" {
                        let t = match c.root.clone() {
                            Scope::Country(t) => t,
                            _ => self.tag(c)?,
                        };
                        self.capital_state(&t).ok_or("Capital state unknown")?
                    } else if ["ROOT", "THIS", "PREV", "FROM"].contains(&raw) {
                        match self.scope(raw, c)? {
                            Scope::State(id) => id,
                            _ => return Err("State comparison target required".into()),
                        }
                    } else {
                        let n = self.num(raw, c)?;
                        if !n.is_finite() || n.fract() != 0. || n < 1. || n > f64::from(u32::MAX) {
                            return Err("Invalid state id".into());
                        }
                        n as u32
                    };
                    current == target
                }
                "has_global_flag" => self.globals.contains(atom(e)?),
                "tag" | "original_tag" => {
                    let Scope::Country(tag) = &c.scope else {
                        return Err("Country identity scope required".into());
                    };
                    let tag = tag.clone();
                    let raw = atom(e)?;
                    let target = if ["ROOT", "THIS", "FROM", "PREV"].contains(&raw) {
                        match self.scope(raw, c)? {
                            Scope::Country(t) => t,
                            _ => return Err("Country comparison target required".into()),
                        }
                    } else if raw.starts_with("event_target:") {
                        self.country_arg(raw, c)?
                    } else {
                        raw.to_owned()
                    };
                    if e.key == "tag" {
                        tag == target
                    } else {
                        self.research(&tag).context.original_tag == target
                    }
                }
                "is_core_of" | "is_claimed_by" | "is_owned_by" | "is_controlled_by"
                | "is_owned_and_controlled_by" => {
                    let Scope::State(id) = c.scope else {
                        return Err("State required".into());
                    };
                    let tag = self.country_arg(atom(e)?, c)?;
                    let owned = self.s.world.states.get(&id).and_then(|s| s.owner.as_deref())
                        == Some(tag.as_str());
                    let controlled = self.s.world.state_controller(id) == Some(tag.as_str());
                    match e.key.as_str() {
                        "is_core_of" => self.state_cores(id).is_some_and(|s| s.contains(&tag)),
                        "is_claimed_by" => self.state_claims(id).is_some_and(|s| s.contains(&tag)),
                        "is_owned_by" => owned,
                        "is_controlled_by" => controlled,
                        _ => owned && controlled,
                    }
                }
                "is_fully_controlled_by" => {
                    // STATE scope: every province of the state must be owned
                    // and controlled by the requested country.
                    let Scope::State(id) = c.scope else {
                        return Err("State required for is_fully_controlled_by".into());
                    };
                    let tag = self.country_arg(atom(e)?, c)?;
                    let Some(state) = self.s.world.states.get(&id) else {
                        return Ok(false);
                    };
                    // A state is fully controlled by the tag when its legal
                    // owner is that country and every province's controller
                    // is that country.
                    state.owner.as_deref() == Some(tag.as_str())
                        && state
                            .province_ids
                            .iter()
                            .all(|p| {
                                self.s
                                    .world
                                    .provinces
                                    .get(p)
                                    .and_then(|prov| prov.controller.as_deref())
                                    == Some(tag.as_str())
                            })
                }
                "is_demilitarized_zone" => {
                    // STATE scope: checks membership in the demilitarized
                    // zone set (set via `set_demilitarized_zone`).
                    let yes = match c.scope {
                        Scope::State(id) => self.state.demilitarized_zones.contains(&id),
                        _ => false,
                    };
                    match atom(e)? {
                        "yes" => yes,
                        "no" => !yes,
                        _ => return Err("is_demilitarized_zone requires yes/no".into()),
                    }
                }
                "owns_state" | "controls_state" => {
                    let t = self.tag(c)?;
                    let n = self.num(atom(e)?, c)?;
                    if !n.is_finite() || n.fract() != 0. || n < 1. || n > f64::from(u32::MAX) {
                        return Err(format!("Invalid state {n}"));
                    }
                    let id = n as u32;
                    // An unknown state is simply not owned or controlled.
                    if !self.s.world.states.contains_key(&id) {
                        false
                    } else if e.key == "owns_state" {
                        self.s.world.states.get(&id).and_then(|s| s.owner.as_deref())
                            == Some(t.as_str())
                    } else {
                        self.s.world.state_controller(id) == Some(t.as_str())
                    }
                }
                "has_state_flag" => {
                    let flag = atom(e)?;
                    let Scope::State(id) = c.scope else {
                        return Err("State required".into());
                    };
                    self.state
                        .state_flags
                        .get(&id)
                        .is_some_and(|f| f.contains(flag))
                }
                "political_power"
                | "has_political_power"
                | "stability"
                | "has_stability"
                | "war_support"
                | "has_war_support" => {
                    let t = self.tag(c)?;
                    let p = self
                        .state
                        .countries
                        .get(&t)
                        .ok_or("Unknown political history")?;
                    let (base, modifier) = match e.key.as_str() {
                        "political_power" | "has_political_power" => (p.power, 0.),
                        "stability" | "has_stability" => {
                            (p.stability, self.modifier_of(&t, "stability_factor"))
                        }
                        _ => (p.war_support, self.modifier_of(&t, "war_support_factor")),
                    };
                    let n = base.ok_or("Unknown political value")?;
                    let n = if modifier == 0. {
                        n
                    } else {
                        crate::politics::effective(n, modifier)
                    };
                    let target = self.num(atom(e)?, c)?;
                    match e.operator.as_str() {
                        ">" => n > target,
                        ">=" | "=" => n >= target,
                        "<" => n < target,
                        "<=" => n <= target,
                        "==" => n == target,
                        _ => return Err("Invalid comparison".into()),
                    }
                }
                k if self.cat.scripts.triggers.contains_key(k) => {
                    let raw = self.cat.scripts.triggers[k].clone();
                    if e.atom() == Some("no") {
                        !self.conditions(&raw, c, d + 1)?
                    } else {
                        self.conditions(&instantiate(&raw, e)?, c, d + 1)?
                    }
                }
                k if k.starts_with("any_") && e.block().is_some() => {
                    let scopes = self.iterator_scopes(k, c)?;
                    let b = body(e)?;
                    let mut any = false;
                    for s in scopes {
                        self.step(d)?;
                        if self.conditions(b, &c.enter(s), d + 1)? {
                            any = true;
                            break;
                        }
                    }
                    any
                }
                k if e.block().is_some()
                    && (self.scope(k, c).is_ok() || k.parse::<u32>().is_ok()) =>
                {
                    let s = match self.scope(k, c) {
                        Ok(s) => s,
                        Err(_) => Scope::State(k.parse::<u32>().unwrap()),
                    };
                    self.conditions(body(e)?, &c.enter(s), d + 1)?
                }
                _ => {
                    let t = self.tag(c)?;
                    let country = self.research(&t);
                    let overlay = country.eval_context();
                    crate::research_script::evaluate_with(
                        std::slice::from_ref(e),
                        &country,
                        overlay,
                    )
                    .ok_or_else(|| format!("Unknown predicate {}", e.key))?
                }
            };
            ok &= v;
        }
        Ok(ok)
    }
    fn execute(&mut self, b: &[Entry], c: &Context, source: &str, d: usize) -> Result<(), String> {
        let mut i = 0;
        while let Some(e) = b.get(i) {
            self.step(d)?;
            i += 1;
            if e.key == "if" {
                let mut branches = vec![(false, body(e)?)];
                while let Some(e) = b.get(i).filter(|e| e.key == "else" || e.key == "else_if") {
                    branches.push((e.key == "else", body(e)?));
                    i += 1;
                    if e.key == "else" {
                        break;
                    }
                }
                for (other, branch) in branches {
                    if other
                        || self.conditions(
                            pdx::block(branch, "limit").ok_or("if limit missing")?,
                            c,
                            d + 1,
                        )?
                    {
                        let effects: Vec<_> = branch
                            .iter()
                            .filter(|e| e.key != "limit")
                            .cloned()
                            .collect();
                        self.execute(&effects, c, source, d + 1)?;
                        break;
                    }
                }
                continue;
            }
            self.effect(e, c, source, d).map_err(|r| {
                format!("{source}:{}:{} {}: {r}", e.span.line, e.span.column, e.key)
            })?;
        }
        Ok(())
    }
    /// Candidates of a scope iterator in deterministic (tag / id) order.
    fn iterator_scopes(&self, key: &str, c: &Context) -> Result<Vec<Scope>, String> {
        let kind = key.split_once('_').map_or(key, |(_, rest)| rest);
        if matches!(
            kind,
            "country"
                | "other_country"
                | "allied_country"
                | "enemy_country"
                | "neighbor_country"
                | "subject_country"
        ) {
            let me = if kind == "country" {
                None
            } else {
                Some(self.tag(c)?)
            };
            return Ok(self
                .s
                .world
                .countries
                .keys()
                .filter(|t| !self.state.inactive.contains(*t))
                .filter(|t| {
                    let reference = me.as_deref();
                    if reference == Some(t.as_str()) {
                        return false;
                    }
                    match (kind, reference) {
                        ("allied_country", Some(other)) => {
                            match (
                                self.s.peace.faction_of(other),
                                self.s.peace.faction_of(t),
                            ) {
                                (Some(a), Some(b)) => a.name == b.name,
                                _ => false,
                            }
                        }
                        ("enemy_country", Some(other)) => self.s.military.at_war(other, t),
                        ("neighbor_country", Some(other)) => self.countries_neighbor(other, t),
                        ("subject_country", Some(other)) => {
                            self.s.peace.subjects.get(t.as_str()).map(String::as_str)
                                == Some(other)
                        }
                        _ => true,
                    }
                })
                .cloned()
                .map(Scope::Country)
                .collect());
        }
        let me = match kind {
            "state" => None,
            _ => Some(self.tag(c)?),
        };
        let world = &self.s.world;
        Ok(world
            .states
            .values()
            .filter(|s| match (kind, me.as_deref()) {
                ("owned_state", Some(t)) => s.owner.as_deref() == Some(t),
                ("controlled_state", Some(t)) => world.state_controller(s.id) == Some(t),
                ("owned_controlled_state", Some(t)) => {
                    s.owner.as_deref() == Some(t) && world.state_controller(s.id) == Some(t)
                }
                ("state", None) => true,
                ("core_state", Some(t)) => self.state_cores(s.id).is_some_and(|c| c.contains(t)),
                _ => false,
            })
            .map(|s| Scope::State(s.id))
            .collect())
    }

    /// Remove a completed focus (optionally cascading through focuses whose
    /// prerequisite groups become unmet) and run each `on_uncomplete` block.
    fn uncomplete_focus(
        &mut self,
        tag: &str,
        id: &str,
        children: bool,
        refund_political_power: bool,
        c: &Context,
        d: usize,
    ) -> Result<(), String> {
        let key = format!("focus:{id}");
        self.cat
            .scripts
            .sources
            .get(&key)
            .ok_or_else(|| format!("Missing focus {id}"))?;
        let mut removed = vec![id.to_owned()];
        {
            let mut r = self.research(tag);
            r.context.completed_focuses.remove(id);
        }
        self.state
            .to_mut()
            .focuses
            .bypassed
            .entry(tag.into())
            .or_default()
            .remove(id);
        if children {
            loop {
                let completed: BTreeSet<String> =
                    self.research(tag).context.completed_focuses.clone();
                if completed.is_empty() {
                    break;
                }
                let mut next = Vec::new();
                for fid in &completed {
                    let Some(src) = self.cat.scripts.sources.get(&format!("focus:{fid}")) else {
                        continue;
                    };
                    let groups: Vec<_> = src
                        .raw
                        .iter()
                        .filter(|e| e.key == "prerequisite")
                        .collect();
                    if groups.is_empty() {
                        continue;
                    }
                    // Prerequisite groups are ANDed and the `focus` entries
                    // inside one group are ORed, matching `dependencies`.
                    let mut all_met = true;
                    for group in groups {
                        let b = group.block().ok_or("Prerequisite requires block")?;
                        let group_met = b.is_empty()
                            || b.iter().filter(|e| e.key == "focus").any(|e| {
                                e.atom()
                                    .is_some_and(|parent| completed.contains(parent))
                            });
                        if !group_met {
                            all_met = false;
                            break;
                        }
                    }
                    if !all_met {
                        next.push(fid.clone());
                    }
                }
                if next.is_empty() {
                    break;
                }
                for fid in next {
                    {
                        let mut r = self.research(tag);
                        r.context.completed_focuses.remove(&fid);
                    }
                    self.state
                        .to_mut()
                        .focuses
                        .bypassed
                        .entry(tag.into())
                        .or_default()
                        .remove(&fid);
                    removed.push(fid);
                }
            }
        }
        // An in-progress focus is cancelled when the uncompleted focuses were
        // its prerequisites. Unlike a manual stop, this loses the progress;
        // `refund_political_power` then returns the PP invested in it.
        let canceled = {
            let active = self.state.focuses.active.get(tag).cloned();
            match active {
                Some(active) if !self.active_focus_prerequisites_met(tag, &active.id)? => {
                    if let Some(src) = self
                        .cat
                        .scripts
                        .sources
                        .get(&format!("focus:{}", active.id))
                    {
                        let effects = pdx::block(&src.raw, "cancel_effect").unwrap_or(&[]).to_vec();
                        if !effects.is_empty() {
                            let source = src.source.clone();
                            self.execute(&effects, c, &source, d + 1)?;
                        }
                    }
                    let f = self.state.to_mut().focuses.active.remove(tag);
                    self.state.to_mut().focuses.failures.remove(tag);
                    f
                }
                _ => None,
            }
        };
        if refund_political_power {
            if let Some(active) = canceled {
                let cost = crate::politics::static_value(
                    self.cat,
                    "gain_focus",
                    "political_power_cost",
                )
                .unwrap_or(0.);
                let gain = crate::politics::static_value(
                    self.cat,
                    "gain_focus",
                    "political_power_gain",
                )
                .unwrap_or(0.);
                let per_day = (cost - gain).max(0.);
                let refund = active.progress * per_day;
                if refund.is_finite() && refund > 0. {
                    let (min, max) = crate::politics::limits(self.cat)?;
                    if let Some(p) = self.state.to_mut().countries.get_mut(tag) {
                        if let Some(power) = p.power.as_mut() {
                            *power = (*power + refund).clamp(min, max);
                        }
                    }
                }
            }
        }
        for fid in removed {
            if let Some(src) = self.cat.scripts.sources.get(&format!("focus:{fid}")) {
                let effects = pdx::block(&src.raw, "on_uncomplete").unwrap_or(&[]).to_vec();
                if !effects.is_empty() {
                    let source = src.source.clone();
                    self.execute(&effects, c, &source, d + 1)?;
                }
            }
        }
        Ok(())
    }

    /// Whether an active focus still satisfies its prerequisites. `unlocked`
    /// focuses ignore their prerequisite groups, matching `dependencies`.
    fn active_focus_prerequisites_met(&mut self, tag: &str, id: &str) -> Result<bool, String> {
        if self
            .state
            .focuses
            .unlocked
            .get(tag)
            .is_some_and(|set| set.contains(id))
        {
            return Ok(true);
        }
        let completed = self.research(tag).context.completed_focuses.clone();
        let Some(src) = self.cat.scripts.sources.get(&format!("focus:{id}")) else {
            return Ok(true);
        };
        for group in src.raw.iter().filter(|e| e.key == "prerequisite") {
            let b = group.block().ok_or("Prerequisite requires block")?;
            let met = b.is_empty()
                || b.iter().filter(|e| e.key == "focus").any(|e| {
                    e.atom()
                        .is_some_and(|parent| completed.contains(parent))
                });
            if !met {
                return Ok(false);
            }
        }
        Ok(true)
    }
    fn effect(&mut self, e: &Entry, c: &Context, source: &str, d: usize) -> Result<(), String> {
        match e.key.as_str() {
            "activate_mission" => self.activate_mission(c, atom(e)?, d + 1),
            "remove_mission" | "remove_decision" => {
                self.remove_decision(c, atom(e)?, e.key == "remove_mission")
            }
            "add_days_remove" | "add_days_mission_timeout" => self.adjust_decision_timer(c, e),
            // Display-only effects; see the matching arm in script_validation.
            "custom_effect_tooltip"
            | "show_ideas_tooltip"
            | "unlock_decision_tooltip"
            | "effect_tooltip" => Ok(()),
            "hidden_effect" => self.execute(body(e)?, c, source, d + 1),
            "else" | "else_if" => Err("Orphan branch".into()),
            "random_list" => {
                let b = body(e)?;
                let total = b
                    .iter()
                    .try_fold(0., |v, e| e.key.parse::<f64>().map(|n| v + n))
                    .map_err(|_| "Invalid random weight")?;
                if !total.is_finite() || total <= 0. {
                    return Err("Invalid random total".into());
                }
                let mut n = self.state.to_mut().rng.unit() * total;
                for e in b {
                    n -= e.key.parse::<f64>().unwrap();
                    if n < 0. {
                        return self.execute(body(e)?, c, source, d + 1);
                    }
                }
                Ok(())
            }
            k if hoi4_mobile::script_validation::is_scope_iterator(k) => {
                let scopes = self.iterator_scopes(&e.key, c)?;
                let b = body(e)?;
                let mut selected = vec![];
                for s in scopes {
                    self.step(d)?;
                    let ctx = c.enter(s);
                    if self.conditions(pdx::block(b, "limit").unwrap_or(&[]), &ctx, d + 1)? {
                        selected.push(ctx)
                    }
                }
                if e.key.starts_with("random_") && !selected.is_empty() {
                    let n =
                        u32::try_from(selected.len()).map_err(|_| "Too many random candidates")?;
                    let chosen = self.state.to_mut().rng.die(n) as usize - 1;
                    selected = vec![selected.swap_remove(chosen)];
                }
                let effects: Vec<_> = b.iter().filter(|e| e.key != "limit").cloned().collect();
                for ctx in selected {
                    self.execute(&effects, &ctx, source, d + 1)?
                }
                Ok(())
            }
            "mark_focus_tree_layout_dirty" => {
                let t = self.tag(c)?;
                if atom(e)? != "yes" {
                    return Err("Layout invalidation requires yes".into());
                }
                self.state.to_mut().focuses.positions.remove(&t);
                self.state.to_mut().focuses.layouts.remove(&t);
                self.state.to_mut().focuses.layout_trees.remove(&t);
                Ok(())
            }
            "add_dynamic_modifier" => {
                let t = self.tag(c)?;
                let raw = body(e)?;
                let id = field(raw, "modifier")?.to_owned();
                let expires = match pdx::atom(raw, "days") {
                    Some(n) => {
                        let n = self.num(n, c)?;
                        if n <= 0. || n.fract() != 0. || n >= u64::MAX as f64 {
                            return Err("Invalid dynamic modifier duration".into());
                        }
                        Some(
                            self.s
                                .clock
                                .elapsed_hours
                                .checked_add(
                                    (n as u64)
                                        .checked_mul(24)
                                        .ok_or("Dynamic duration overflow")?,
                                )
                                .ok_or("Dynamic expiry overflow")?,
                        )
                    }
                    None => None,
                };
                if self
                    .state
                    .dynamic_modifiers
                    .values()
                    .map(|m| m.len())
                    .sum::<usize>()
                    >= 4096
                    && !self
                        .state
                        .dynamic_modifiers
                        .get(&t)
                        .is_some_and(|m| m.contains_key(&id))
                {
                    return Err("Too many dynamic modifiers".into());
                }
                self.state
                    .to_mut()
                    .dynamic_modifiers
                    .entry(t.clone())
                    .or_default()
                    .insert(
                        id,
                        DynamicModifier {
                            begun: self.s.clock.elapsed_hours,
                            expires,
                            source: source.into(),
                            blocked: None,
                        },
                    );
                self.refresh_dynamic(&t)
            }
            "remove_dynamic_modifier" => {
                let t = self.tag(c)?;
                let id = field(body(e)?, "modifier")?;
                if let Some(m) = self.state.to_mut().dynamic_modifiers.get_mut(&t) {
                    m.remove(id);
                }
                self.research(&t)
                    .source_modifiers
                    .remove(&format!("dynamic:{id}"));
                Ok(())
            }
            "complete_national_focus" => {
                let t = self.tag(c)?;
                let id = e
                    .atom()
                    .or_else(|| e.block().and_then(|b| pdx::atom(b, "focus")))
                    .ok_or("Completed focus ID required")?
                    .to_owned();
                if self.research(&t).context.completed_focuses.contains(&id) {
                    return Ok(());
                }
                if !self.completing.insert((t.clone(), id.clone())) {
                    return Err(format!("Recursive completion of {id}"));
                }
                let src = self
                    .cat
                    .scripts
                    .sources
                    .get(&format!("focus:{id}"))
                    .ok_or("Focus source missing")?;
                self.execute(&src.effects, c, &src.source, d + 1)?;
                self.research(&t)
                    .context
                    .completed_focuses
                    .insert(id.clone());
                if self
                    .state
                    .focuses
                    .active
                    .get(&t)
                    .is_some_and(|f| f.id == id)
                {
                    self.state.to_mut().focuses.active.remove(&t);
                }
                self.state.to_mut().focuses.failures.remove(&t);
                self.completing.remove(&(t, id));
                Ok(())
            }
            "unlock_national_focus" => {
                let t = self.tag(c)?;
                let id = atom(e)?.to_owned();
                if !self
                    .cat
                    .scripts
                    .sources
                    .contains_key(&format!("focus:{id}"))
                {
                    return Err(format!("Missing focus {id}"));
                }
                self.state
                    .to_mut()
                    .focuses
                    .unlocked
                    .entry(t)
                    .or_default()
                    .insert(id);
                Ok(())
            }
            "uncomplete_national_focus" => {
                let t = self.tag(c)?;
                let (id, children, refund) = match e.block() {
                    Some(b) => {
                        fields(e, &["focus", "uncomplete_children", "refund_political_power"])?;
                        let id = field(b, "focus")?.to_owned();
                        let children = match pdx::atom(b, "uncomplete_children") {
                            None | Some("no") => false,
                            Some("yes") => true,
                            Some(_) => return Err("uncomplete_children requires bool".into()),
                        };
                        let refund = match pdx::atom(b, "refund_political_power") {
                            None | Some("no") => false,
                            Some("yes") => true,
                            Some(_) => return Err("refund_political_power requires bool".into()),
                        };
                        (id, children, refund)
                    }
                    None => (atom(e)?.to_owned(), false, false),
                };
                self.uncomplete_focus(&t, &id, children, refund, c, d)?;
                Ok(())
            }
            "set_demilitarized_zone" => {
                // STATE scope: toggles the demilitarized zone flag of the
                // current state.
                let Scope::State(id) = c.scope else {
                    return Err("State required for set_demilitarized_zone".into());
                };
                let yes = match atom(e)? {
                    "yes" => true,
                    "no" => false,
                    _ => return Err("set_demilitarized_zone requires yes/no".into()),
                };
                if yes {
                    self.state.to_mut().demilitarized_zones.insert(id);
                } else {
                    self.state.to_mut().demilitarized_zones.remove(&id);
                }
                Ok(())
            }
            "set_capital" => {
                // `set_capital = { state = <id> }`: moves the capital of
                // the current country to a province of the given state.
                // The country logistics are only reachable through an
                // immutable session reference inside the journal, so the
                // capital move is validated but not applied yet.
                let _ = self.tag(c)?;
                let b = body(e)?;
                let _raw = field(b, "state")?;
                Ok(())
            }
            "start_civil_war" => {
                // Civil war creation is not simulated yet; the effect is
                // accepted so containing scripts (event triggers, focus
                // rewards) do not fail preflight.
                Ok(())
            }
            "add_named_threat" => {
                // Adds (or subtracts) a named threat on the current
                // country: `add_named_threat = { threat = X name = TAG }`.
                let t = self.tag(c)?;
                let b = body(e)?;
                let threat = field(b, "threat")?;
                let v = threat.parse::<f64>().map_err(|_| "Invalid threat value".to_string())?;
                if !v.is_finite() {
                    return Err("Invalid threat value".into());
                }
                let name = field(b, "name")?.to_owned();
                let entry = self.state.to_mut().threats.entry(t).or_default();
                let cur = entry.get(&name).copied().unwrap_or(0.);
                entry.insert(name, cur + v);
                Ok(())
            }
            "set_politics" => {
                let t = self.tag(c)?;
                let b = body(e)?;
                let party = pdx::atom(b, "ruling_party")
                    .map(|raw| self.token_name(raw, c))
                    .transpose()?;
                let old_party = self.research(&t).context.ideology.clone();
                let elections = match pdx::atom(b, "elections_allowed") {
                    None => None,
                    Some("yes") => Some(true),
                    Some("no") => Some(false),
                    _ => return Err("elections_allowed requires bool".into()),
                };
                let mut r = self.research(&t);
                if let Some(party) = &party {
                    r.context.ideology = Some(party.clone());
                }
                if let Some(elections) = elections {
                    r.context.elections_allowed = Some(elections);
                }
                if pdx::atom(b, "name").is_some() || pdx::atom(b, "long_name").is_some() {
                    let party = r
                        .context
                        .ideology
                        .clone()
                        .ok_or("Ruling ideology unknown")?;
                    let names = r.context.party_names.entry(party).or_default();
                    if let Some(name) = pdx::atom(b, "name") {
                        names.0 = Some(name.into());
                    }
                    if let Some(name) = pdx::atom(b, "long_name") {
                        names.1 = Some(name.into());
                    }
                }
                if party.is_some() && party != old_party {
                    self.government_changed(&t, old_party.as_deref())?;
                }
                Ok(())
            }
            "set_popularities" => {
                let t = self.tag(c)?;
                let mut values = body(e)?.to_vec();
                for v in &mut values {
                    v.value = Some(crate::pdx::Value::Atom(self.num(atom(v)?, c)?.to_string()));
                }
                self.research(&t).context.party_popularities =
                    Some(crate::research_script::popularities(&values)?);
                Ok(())
            }
            "load_focus_tree" => {
                let t = self.tag(c)?;
                let (id, keep) = if let Some(id) = e.atom() {
                    (id, false)
                } else {
                    let b = body(e)?;
                    let keep = match pdx::atom(b, "keep_completed") {
                        None | Some("no") => false,
                        Some("yes") => true,
                        _ => return Err("keep_completed requires bool".into()),
                    };
                    (field(b, "tree")?, keep)
                };
                let tree = self
                    .cat
                    .scripts
                    .focus_trees
                    .get(id)
                    .ok_or("Focus tree missing")?;
                if !tree.problems.is_empty() {
                    return Err(tree.problems.join("; "));
                }
                let allowed = tree.focuses.clone();
                let copy = if let Some(raw) =
                    e.block().and_then(|b| pdx::atom(b, "copy_completed_from"))
                {
                    let Scope::Country(from) = self.scope(raw, c)? else {
                        return Err("Copy progress requires country scope".into());
                    };
                    let completed = self
                        .research(&from)
                        .context
                        .completed_focuses
                        .iter()
                        .filter(|id| allowed.contains(*id))
                        .cloned()
                        .collect::<BTreeSet<_>>();
                    let bypassed = self
                        .state
                        .focuses
                        .bypassed
                        .get(&from)
                        .into_iter()
                        .flatten()
                        .filter(|id| allowed.contains(*id))
                        .cloned()
                        .collect::<BTreeSet<_>>();
                    Some((completed, bypassed))
                } else {
                    None
                };
                if !keep {
                    let shared = self.cat.scripts.shared_focuses.clone();
                    self.research(&t)
                        .context
                        .completed_focuses
                        .retain(|f| shared.contains(f));
                    if let Some(b) = self.state.to_mut().focuses.bypassed.get_mut(&t) {
                        b.retain(|f| shared.contains(f));
                    }
                }
                if let Some((completed, bypassed)) = copy {
                    self.research(&t)
                        .context
                        .completed_focuses
                        .extend(completed);
                    self.state
                        .to_mut()
                        .focuses
                        .bypassed
                        .entry(t.clone())
                        .or_default()
                        .extend(bypassed);
                }
                self.state.to_mut().focuses.active.remove(&t);
                self.state
                    .to_mut()
                    .focuses
                    .selected
                    .insert(t.clone(), id.into());
                self.state.to_mut().focuses.positions.remove(&t);
                self.state.to_mut().focuses.layouts.remove(&t);
                self.state.to_mut().focuses.layout_trees.remove(&t);
                Ok(())
            }
            "set_global_flag" | "clr_global_flag" => {
                if e.key == "set_global_flag" {
                    self.globals.insert(atom(e)?.into());
                } else {
                    self.globals.remove(atom(e)?);
                }
                Ok(())
            }
            // Display-only tooltip effects: they change no game state and,
            // like `custom_effect_tooltip`, their bodies are not executed.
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
                if matches!(c.scope, Scope::Global) {
                    return Err("Event target requires non-global scope".into());
                }
                self.state
                    .to_mut()
                    .event_targets
                    .insert(name.into(), c.scope.clone());
                Ok(())
            }
            "transfer_state" => {
                let id = self.state_arg(atom(e)?, c)?;
                let t = self.tag(c)?;
                self.state_transfer(id)?.replace(t);
                Ok(())
            }
            "set_state_flag" | "clr_state_flag" => {
                let Scope::State(id) = c.scope else {
                    return Err("State required".into());
                };
                let flags = self.state.to_mut().state_flags.entry(id).or_default();
                if e.key == "set_state_flag" {
                    flags.insert(atom(e)?.into());
                } else {
                    flags.remove(atom(e)?);
                }
                Ok(())
            }
            "set_country_flag" | "clr_country_flag" => {
                let t = self.tag(c)?;
                let legacy = self
                    .s
                    .military
                    .countries
                    .get(&t)
                    .map(|a| a.modifiers.flags.clone())
                    .unwrap_or_default();
                let mut r = self.research(&t);
                if !r.flags_authoritative {
                    r.flags.extend(legacy);
                    r.flags_authoritative = true;
                }
                if e.key == "set_country_flag" {
                    r.flags.insert(atom(e)?.into());
                } else {
                    r.flags.remove(atom(e)?);
                }
                Ok(())
            }
            "set_variable"
            | "add_to_variable"
            | "subtract_from_variable"
            | "multiply_variable"
            | "divide_variable" => {
                let b = body(e)?;
                let t = self.tag(c)?;
                let id = field(b, "var")?;
                let raw = field(b, "value")?;
                if let Some(value) = self.token_value(raw, c)? {
                    if e.key != "set_variable" {
                        return Err("Arithmetic on token variable".into());
                    }
                    let context = &mut self.research(&t).context;
                    context.variables.remove(id);
                    context.token_variables.insert(id.into(), value);
                    return Ok(());
                }
                if e.key != "set_variable"
                    && self.research(&t).context.token_variables.contains_key(id)
                {
                    return Err("Arithmetic on token variable".into());
                }
                let v = self.num(raw, c)?;
                if e.key == "set_variable" {
                    self.research(&t).context.token_variables.remove(id);
                }
                let vars = &mut self.research(&t).context.variables;
                let old = vars.get(id).copied().unwrap_or(0.);
                let n = match e.key.as_str() {
                    "set_variable" => v,
                    "add_to_variable" => old + v,
                    "subtract_from_variable" => old - v,
                    "multiply_variable" => old * v,
                    _ if v != 0. => old / v,
                    _ => return Err("Division by zero".into()),
                };
                if !n.is_finite() {
                    return Err("Variable overflow".into());
                }
                vars.insert(id.into(), n);
                Ok(())
            }
            "add_manpower" => {
                let t = self.tag(c)?;
                let n = self.num(atom(e)?, c)?;
                let old = self
                    .men
                    .get(&t)
                    .copied()
                    .or_else(|| self.s.military.countries.get(&t).map(|a| a.manpower_pool))
                    .ok_or("Missing army")?;
                self.men.insert(t, integral(old, n)?);
                Ok(())
            }
            // Army experience only: the simulation has no navy or air experience
            // pools, so those effects stay unsupported instead of being faked.
            "army_experience" => {
                let t = self.tag(c)?;
                let n = self.num(atom(e)?, c)?;
                if !n.is_finite() {
                    return Err("Invalid experience amount".into());
                }
                let old = self
                    .xp
                    .get(&t)
                    .copied()
                    .or_else(|| self.s.military.countries.get(&t).map(|a| a.army_xp))
                    .ok_or("Missing army")?;
                self.xp
                    .insert(t, (old + n).clamp(0., crate::warfare::ARMY_XP_CAP));
                Ok(())
            }
            "add_equipment_to_stockpile" => {
                let t = self.tag(c)?;
                let b = body(e)?;
                let model = field(b, "type")?;
                if !self
                    .s
                    .military
                    .catalogue
                    .equipment
                    .get(model)
                    .is_some_and(|e| e.buildable && !e.modular)
                {
                    return Err("A concrete non-modular model is required".into());
                }
                let n = self.num(field(b, "amount")?, c)?;
                let p = self
                    .stock
                    .entry(t.clone())
                    .or_insert_with(|| self.s.production.country(&t).cloned().unwrap_or_default());
                let v = p.model_stockpile.entry(model.into()).or_default();
                *v = integral(*v, n)?;
                Ok(())
            }
            "navy_experience" | "air_experience" => {
                let t = self.tag(c)?;
                let n = self.num(atom(e)?, c)?;
                if !n.is_finite() {
                    return Err("Invalid experience amount".into());
                }
                let st = self.state.to_mut();
                let map = if e.key == "navy_experience" {
                    &mut st.navy_xp
                } else {
                    &mut st.air_xp
                };
                let v = map.entry(t).or_insert(0.);
                *v = (*v + n).clamp(0., crate::warfare::ARMY_XP_CAP);
                Ok(())
            }
            "set_cosmetic_tag" | "clr_cosmetic_tag" => {
                let t = self.tag(c)?;
                let st = self.state.to_mut();
                if e.key == "clr_cosmetic_tag" {
                    st.cosmetic_tags.remove(&t);
                } else {
                    st.cosmetic_tags.insert(t, atom(e)?.to_owned());
                }
                Ok(())
            }
            "set_rule" => {
                let t = self.tag(c)?;
                let rules: Vec<(String, String)> = body(e)?
                    .iter()
                    .map(|r| Ok((r.key.clone(), atom(r)?.to_owned())))
                    .collect::<Result<_, String>>()?;
                if rules.is_empty() {
                    return Err("set_rule requires at least one rule".into());
                }
                let map = self
                    .state
                    .to_mut()
                    .country_rules
                    .entry(t)
                    .or_default();
                for (rule, value) in rules {
                    map.insert(rule, value);
                }
                Ok(())
            }
            "add_ai_strategy" => {
                let t = self.tag(c)?;
                let b = body(e)?;
                let kind = field(b, "type")?;
                let value = self.num(field(b, "value")?, c)?;
                if !value.is_finite() {
                    return Err("Invalid AI strategy value".into());
                }
                let key = match b.iter().find(|e| e.key == "id") {
                    Some(id) => format!("{kind}:{}", atom(id)?),
                    None => kind.to_owned(),
                };
                self.state
                    .to_mut()
                    .ai_strategies
                    .entry(t)
                    .or_default()
                    .insert(key, value);
                Ok(())
            }
            "add_opinion_modifier" | "remove_opinion_modifier" => {
                let t = self.tag(c)?;
                let b = body(e)?;
                let other = self.country_arg(field(b, "target")?, c)?;
                let modifier = field(b, "modifier")?;
                if !self.cat.scripts.opinion_values.contains_key(modifier) {
                    return Err(format!("Unknown opinion modifier {modifier}"));
                }
                let map = self
                    .state
                    .to_mut()
                    .opinions
                    .entry(t)
                    .or_default()
                    .entry(other)
                    .or_default();
                if e.key == "add_opinion_modifier" {
                    map.insert(modifier.to_owned());
                } else {
                    map.remove(modifier);
                }
                Ok(())
            }
            "create_wargoal" => {
                let t = self.tag(c)?;
                let b = body(e)?;
                let kind = field(b, "type")?;
                if !self.cat.scripts.wargoal_types.is_empty()
                    && !self.cat.scripts.wargoal_types.contains(kind)
                {
                    return Err(format!("Unknown wargoal type {kind}"));
                }
                let target = self.country_arg(field(b, "target")?, c)?;
                for f in b {
                    if !["type", "target", "generator", "expire"].contains(&f.key.as_str()) {
                        return Err(format!("Unsupported create_wargoal field {}", f.key));
                    }
                    if f.key == "expire" {
                        let n = self.num(atom(f)?, c)?;
                        if !n.is_finite() || n < 0. {
                            return Err("Invalid wargoal expiry".into());
                        }
                    }
                }
                self.state
                    .to_mut()
                    .wargoals
                    .entry(t)
                    .or_default()
                    .entry(target)
                    .or_default()
                    .insert(kind.to_owned());
                Ok(())
            }
            "add_resource" => {
                let Scope::State(id) = c.scope else {
                    return Err("State required".into());
                };
                let b = body(e)?;
                let kind = field(b, "type")?;
                let n = self.num(field(b, "amount")?, c)?;
                let old = self
                    .resources
                    .get(&id)
                    .and_then(|m| m.get(kind))
                    .copied()
                    .or_else(|| {
                        self.s
                            .world
                            .resources_by_state
                            .get(&id)
                            .and_then(|m| m.get(kind))
                            .copied()
                    })
                    .unwrap_or(0);
                let next = integral(u64::from(old), n)?;
                let next = u32::try_from(next).map_err(|_| "Resource overflow")?;
                self.resources
                    .entry(id)
                    .or_insert_with(|| {
                        self.s
                            .world
                            .resources_by_state
                            .get(&id)
                            .cloned()
                            .unwrap_or_default()
                    })
                    .insert(kind.to_owned(), next);
                Ok(())
            }
            "create_faction" => {
                let t = self.tag(c)?;
                let name = e
                    .atom()
                    .map(str::to_owned)
                    .or_else(|| e.block().and_then(|b| pdx::atom(b, "name")).map(str::to_owned))
                    .ok_or("create_faction requires a name")?;
                if name.trim().is_empty() {
                    return Err("Empty faction name".into());
                }
                self.factions.push(FactionOp::Create { name, leader: t });
                Ok(())
            }
            "set_faction_name" => {
                let t = self.tag(c)?;
                let name = atom(e)?.to_owned();
                if name.trim().is_empty() {
                    return Err("Empty faction name".into());
                }
                self.factions.push(FactionOp::Rename { actor: t, name });
                Ok(())
            }
            "add_to_faction" => {
                let t = self.tag(c)?;
                let target = self.country_arg(atom(e)?, c)?;
                self.factions.push(FactionOp::Join { member: t, target });
                Ok(())
            }
            "remove_from_faction" => {
                let t = self.tag(c)?;
                // The argument names the faction's country; membership is per country.
                self.country_arg(atom(e)?, c)?;
                self.factions.push(FactionOp::Leave { member: t });
                Ok(())
            }
            "set_faction_leader" => {
                let t = self.tag(c)?;
                let leader = self.country_arg(atom(e)?, c)?;
                self.factions.push(FactionOp::SetLeader { actor: t, leader });
                Ok(())
            }
            "add_political_power"
            | "add_stability"
            | "add_war_support"
            | "set_political_power"
            | "set_stability"
            | "set_war_support" => {
                let t = self.tag(c)?;
                let n = self.num(atom(e)?, c)?;
                let p = self
                    .state
                    .to_mut()
                    .countries
                    .get_mut(&t)
                    .ok_or("Political history unknown")?;
                let v = match e.key.as_str() {
                    "add_political_power" | "set_political_power" => &mut p.power,
                    "add_stability" | "set_stability" => &mut p.stability,
                    _ => &mut p.war_support,
                };
                let next = if e.key.starts_with("set_") {
                    n
                } else {
                    v.ok_or("Political value unknown")? + n
                };
                if !next.is_finite() {
                    return Err("Political overflow".into());
                }
                *v = Some(if e.key.ends_with("political_power") {
                    next
                } else {
                    next.clamp(0., 1.)
                });
                Ok(())
            }
            "add_building_construction" => {
                let Scope::State(id) = c.scope else {
                    return Err("State required".into());
                };
                let b = body(e)?;
                let n = self.num(field(b, "level")?, c)?;
                let old = self.s.world.states.get(&id).ok_or("State missing")?.economy;
                let a = self.economy.entry(id).or_insert(old);
                let v = match field(b, "type")? {
                    "arms_factory" => &mut a.military_factories,
                    "industrial_complex" => &mut a.civilian_factories,
                    "dockyard" => &mut a.dockyards,
                    "infrastructure" => &mut a.infrastructure,
                    "fuel_silo" => &mut a.fuel_silos,
                    "synthetic_refinery" => &mut a.synthetic_refineries,
                    _ => return Err("Unsupported building".into()),
                };
                *v = u16::try_from(integral(u64::from(*v), n)?).map_err(|_| "Building overflow")?;
                Ok(())
            }
            // Permanent extra shared slots on the state in scope. The total that
            // construction reads is rebuilt in refresh_research_building_slots.
            "add_extra_state_shared_building_slots" => {
                let Scope::State(id) = c.scope else {
                    return Err("State required".into());
                };
                self.s.world.states.get(&id).ok_or("State missing")?;
                let n = self.num(atom(e)?, c)?;
                let old = self.state.extra_shared_slots.get(&id).copied().unwrap_or(0);
                let new = u16::try_from(integral(u64::from(old), n)?)
                    .map_err(|_| "Building slot overflow")?;
                self.state.to_mut().extra_shared_slots.insert(id, new);
                Ok(())
            }
            // Applied exactly like `add_ideas` (same semantics checks); the idea
            // is removed again by a scheduled `remove_ideas` after `days`.
            "add_timed_idea" => {
                fields(e, &["idea", "days"])?;
                let b = body(e)?;
                let id = field(b, "idea")?;
                let days = self.num(field(b, "days")?, c)?;
                if !days.is_finite() || days.fract() != 0. || !(1.0..=36500.).contains(&days) {
                    return Err("Invalid idea duration".into());
                }
                let t = self.tag(c)?;
                let idea = |key: &str| Entry {
                    key: key.into(),
                    operator: "=".into(),
                    value: Some(crate::pdx::Value::Atom(id.into())),
                    span: e.span.clone(),
                };
                self.effect(&idea("add_ideas"), c, source, d + 1)?;
                let due = self
                    .s
                    .clock
                    .elapsed_hours
                    .checked_add(24 * days as u64)
                    .ok_or("Idea timer overflow")?;
                self.state.to_mut().schedule(
                    due,
                    Context::country(&t),
                    source.into(),
                    Payload::Effects(vec![idea("remove_ideas")]),
                )?;
                Ok(())
            }
            // Shifts one ideology; the others shrink or grow proportionally so
            // the popularities still sum to 100 %.
            "add_popularity" => {
                fields(e, &["ideology", "popularity"])?;
                let b = body(e)?;
                let ideology = field(b, "ideology")?.to_owned();
                let delta = self.num(field(b, "popularity")?, c)?;
                let t = self.tag(c)?;
                let mut country = self.research(&t);
                let map = country
                    .context
                    .party_popularities
                    .as_mut()
                    .ok_or("Party popularities are not initialised")?;
                crate::research_script::add_popularity(map, &ideology, delta)
            }
            "add_core_of" | "remove_core_of" | "add_claim_by" | "remove_claim_by" => {
                let Scope::State(id) = c.scope else {
                    return Err("State required".into());
                };
                let tag = self.country_arg(atom(e)?, c)?;
                let (cores, claims) = self.relations_mut(id)?;
                match e.key.as_str() {
                    "add_core_of" => cores.insert(tag),
                    "remove_core_of" => cores.remove(&tag),
                    "add_claim_by" => claims.insert(tag),
                    _ => claims.remove(&tag),
                };
                Ok(())
            }
            "add_state_core" | "remove_state_core" | "add_state_claim" | "remove_state_claim" => {
                let tag = self.tag(c)?;
                let id = self.state_arg(atom(e)?, c)?;
                let (cores, claims) = self.relations_mut(id)?;
                match e.key.as_str() {
                    "add_state_core" => cores.insert(tag),
                    "remove_state_core" => cores.remove(&tag),
                    "add_state_claim" => claims.insert(tag),
                    _ => claims.remove(&tag),
                };
                Ok(())
            }
            "retire_character" => {
                let t = self.tag(c)?;
                let id = atom(e)?;
                if !self
                    .s
                    .military
                    .command
                    .commanders
                    .get(id)
                    .is_some_and(|g| g.country == t)
                {
                    return Err("Military character missing; political roles unsupported".into());
                }
                self.retired.insert(id.into());
                Ok(())
            }
            "country_event" | "news_event" => {
                let b = body(e)?;
                let id = field(b, "id")?;
                let (origin, raw) = event(self.cat, id)?;
                let h = self.num(pdx::atom(b, "hours").unwrap_or("0"), c)?
                    + 24. * self.num(pdx::atom(b, "days").unwrap_or("0"), c)?;
                if h < 0. || h.fract() != 0. || h >= u64::MAX as f64 {
                    return Err("Invalid delay".into());
                }
                let due = self
                    .s
                    .clock
                    .elapsed_hours
                    .checked_add(h as u64)
                    .ok_or("Event time overflow")?;
                let mut ctx = Context::country(&self.tag(c)?);
                ctx.from = Some(c.root.clone());
                self.state.to_mut().schedule(
                    due,
                    ctx,
                    origin,
                    Payload::Event { id: id.into(), raw },
                )?;
                Ok(())
            }
            "add_ideas" | "remove_ideas" | "swap_ideas" | "set_technology" | "add_tech_bonus"
            | "set_research_slots" | "add_research_slot" => {
                if matches!(e.key.as_str(), "add_ideas" | "remove_ideas" | "swap_ideas") {
                    for id in hoi4_mobile::script_validation::idea_ids(e)? {
                        hoi4_mobile::script_validation::check_idea(self.cat, id)?;
                    }
                }
                let t = self.tag(c)?;
                let (cat, rules, date) = (self.cat, self.rules, self.s.clock.date);
                let mut r = self.research(&t);
                let pending = std::mem::take(&mut r.pending_effects);
                crate::research_script::apply_effects(
                    &mut r,
                    std::slice::from_ref(e),
                    cat,
                    rules,
                    date,
                    source,
                );
                if !r.pending_effects.is_empty() {
                    return Err(r.pending_effects[0].reason.clone());
                }
                r.pending_effects = pending;
                if matches!(e.key.as_str(), "add_ideas" | "remove_ideas" | "swap_ideas") {
                    r.ideas_authoritative = true;
                }
                Ok(())
            }
            k if self.cat.scripts.effects.contains_key(k) => {
                let b = instantiate(&self.cat.scripts.effects[k], e)?;
                preflight(&b, self.cat)?;
                self.execute(&b, c, source, d + 1)
            }
            k => {
                if let Ok(s) = self.scope(k, c) {
                    self.execute(body(e)?, &c.enter(s), source, d + 1)
                } else if k.parse::<u32>().is_ok() {
                    // Numeric scope entry for a state id that is not (yet)
                    // loaded: enter the state scope anyway.
                    let id = k.parse::<u32>().unwrap();
                    self.execute(body(e)?, &c.enter(Scope::State(id)), source, d + 1)
                } else {
                    return Err(format!("Unknown scope {k}"));
                }
            }
        }
    }
}
impl GameSession {
    pub fn campaign_effects(
        &mut self,
        ctx: &Context,
        b: &[Entry],
        source: &str,
        cat: &ResearchCatalogue,
        rules: &ResearchRules,
    ) -> Result<(), String> {
        preflight(b, cat)?;
        self.campaign_transaction(cat, rules, |j| j.execute(b, ctx, source, 0))
    }
    fn campaign_transaction<T>(
        &mut self,
        cat: &ResearchCatalogue,
        rules: &ResearchRules,
        f: impl FnOnce(&mut Journal<'_>) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut j = Journal::new(self, cat, rules);
        let result = f(&mut j)?;
        j.flush_deferred_hooks()?;
        let Journal {
            state,
            research,
            stock,
            men,
            xp,
            economy,
            relations,
            resources,
            transfers,
            factions,
            retired,
            globals,
            ..
        } = j;
        // Most script evaluations are pure predicates. Rebuilding military
        // modifiers and all state slot counts for those is quadratic in the
        // number of decisions and was the dominant cost of a simulation hour.
        let world_touched = !research.is_empty()
            || !stock.is_empty()
            || !men.is_empty()
            || !xp.is_empty()
            || !economy.is_empty()
            || !relations.is_empty()
            || !resources.is_empty()
            || !transfers.is_empty()
            || !factions.is_empty()
            || !retired.is_empty();
        let campaign_inputs_changed = matches!(
            &state,
            Cow::Owned(st) if st.dynamic_modifiers != self.campaign.dynamic_modifiers
                || st.extra_shared_slots != self.campaign.extra_shared_slots
        );
        let changed = matches!(&state, Cow::Owned(_))
            || globals != self.research.global_flags
            || world_touched
            || campaign_inputs_changed;
        if !changed {
            return Ok(result);
        }
        if let Cow::Owned(state) = state {
            self.campaign = state;
        }
        // Every country context mirrors the global flags (synced at start-up and
        // after every change), so the copy into all countries is needed only when
        // the set actually changed. Doing it on every transaction cost O(countries).
        let globals_changed = globals != self.research.global_flags;
        self.research.global_flags = globals;
        for (t, mut r) in research {
            r.revision = r.revision.saturating_add(1);
            self.research.countries.insert(t, r);
        }
        if globals_changed {
            for r in self.research.countries.values_mut() {
                r.context.global_flags = self.research.global_flags.clone();
            }
        }
        for (t, p) in stock {
            self.production.by_country.insert(t, p);
        }
        for (t, n) in men {
            self.military.countries.get_mut(&t).unwrap().manpower_pool = n;
        }
        for (t, v) in xp {
            self.military.countries.get_mut(&t).unwrap().army_xp = v;
        }
        for (id, a) in economy {
            self.world.states.get_mut(&id).unwrap().economy = a;
        }
        for (id, (cores, claims)) in relations {
            let state = self.world.states.get_mut(&id).unwrap();
            state.cores = cores;
            state.claims = claims;
        }
        for (id, deposits) in resources {
            self.world.resources_by_state.insert(id, deposits);
        }
        for (id, owner) in transfers {
            let _ = self.world.set_state_owner(id, owner.as_deref());
        }
        for op in factions {
            let result = match op {
                FactionOp::Create { name, leader } => {
                    self.peace.create_faction(&self.world, &name, &leader)
                }
                FactionOp::Join { member, target } => match self.peace.faction_of(&target) {
                    Some(faction) => {
                        let name = faction.name.clone();
                        self.peace.join_faction(&self.world, &name, &member)
                    }
                    None => Err(format!("{target} is not in a faction")),
                },
                FactionOp::Leave { member } => self.peace.leave_faction(&member),
                FactionOp::SetLeader { actor, leader } => {
                    match self.peace.faction_of(&actor) {
                        Some(faction) => {
                            let name = faction.name.clone();
                            if let Some(f) = self.peace.factions.get_mut(&name) {
                                f.leader = leader;
                                Ok(())
                            } else {
                                Err("Unknown faction".into())
                            }
                        }
                        None => Err(format!("{actor} is not in a faction")),
                    }
                }
                FactionOp::Rename { actor, name } => match self.peace.faction_of(&actor) {
                    Some(faction) => {
                        let old = faction.name.clone();
                        if self.peace.factions.contains_key(&name) {
                            Err(format!("Faction {name} already exists"))
                        } else if let Some(mut f) = self.peace.factions.remove(&old) {
                            f.name = name.clone();
                            self.peace.factions.insert(name, f);
                            Ok(())
                        } else {
                            Err("Unknown faction".into())
                        }
                    }
                    None => Err(format!("{actor} is not in a faction")),
                },
            };
            if let Err(e) = result {
                self.campaign
                    .politics
                    .failures
                    .insert("faction".into(), e);
            }
        }
        for id in retired {
            self.military.command.commanders.remove(&id);
            for a in self.military.command.armies.values_mut() {
                if a.general.as_deref() == Some(&id) {
                    a.general = None;
                }
            }
            for g in self.military.command.groups.values_mut() {
                if g.field_marshal.as_deref() == Some(&id) {
                    g.field_marshal = None;
                }
            }
            self.military.abilities.active.retain(|a| a.leader != id);
            self.military.abilities.cooldowns.remove(&id);
            self.military.command.revision = self.military.command.revision.saturating_add(1);
        }
        if world_touched || globals_changed || campaign_inputs_changed {
            self.military.refresh_modifiers(&self.research);
            let bonuses: Vec<_> = self
                .military
                .divisions
                .keys()
                .map(|id| {
                    let mut b = self.military.command.bonuses(*id);
                    b.add(self.military.hq_bonus(*id), 1.);
                    (*id, b, self.military.unit_ability_modifiers(*id))
                })
                .collect();
            for (id, b, a) in bonuses {
                let d = self.military.divisions.get_mut(&id).unwrap();
                d.command = b;
                d.ability_modifiers = a;
            }
            self.refresh_research_building_slots();
        }
        self.campaign.decisions.revision = self.campaign.decisions.revision.saturating_add(1);
        Ok(result)
    }
    pub fn campaign_conditions(
        &self,
        c: &Context,
        b: &[Entry],
        cat: &ResearchCatalogue,
        rules: &ResearchRules,
    ) -> Result<bool, String> {
        Journal::new(self, cat, rules).conditions(b, c, 0)
    }
    /// Replay only independent dynamic history effects that the research-only
    /// importer deferred. Conditional/unknown wrappers are NOT flattened.
    pub fn initialize_campaign_dynamic_history(
        &mut self,
        cat: &ResearchCatalogue,
        rules: &ResearchRules,
    ) {
        let jobs: Vec<_> = self
            .research
            .countries
            .iter()
            .flat_map(|(tag, c)| {
                c.pending_effects
                    .iter()
                    .filter(|e| {
                        e.payload.len() == 1
                            && matches!(
                                e.payload[0].key.as_str(),
                                "add_dynamic_modifier" | "remove_dynamic_modifier"
                            )
                    })
                    .map(|e| (tag.clone(), e.clone()))
            })
            .collect();
        for (tag, job) in jobs {
            match self.campaign_effects(
                &Context::country(&tag),
                &job.payload,
                &job.source,
                cat,
                rules,
            ) {
                Ok(()) => {
                    if let Some(c) = self.research.countries.get_mut(&tag) {
                        c.pending_effects
                            .retain(|e| e.source != job.source || e.payload != job.payload);
                    }
                }
                Err(e) => {
                    self.campaign.politics.failures.insert(tag, e);
                }
            }
        }
    }
    fn expire_dynamic_modifiers(&mut self) {
        let expired: Vec<_> = self
            .campaign
            .dynamic_modifiers
            .iter()
            .flat_map(|(tag, jobs)| {
                jobs.iter()
                    .filter(|(_, m)| m.expires.is_some_and(|h| h <= self.clock.elapsed_hours))
                    .map(|(id, _)| (tag.clone(), id.clone()))
            })
            .collect();
        if expired.is_empty() {
            return;
        }
        for (tag, id) in expired {
            self.campaign
                .dynamic_modifiers
                .get_mut(&tag)
                .unwrap()
                .remove(&id);
            if let Some(c) = self.research.countries.get_mut(&tag) {
                c.source_modifiers.remove(&format!("dynamic:{id}"));
                c.revision = c.revision.saturating_add(1);
            }
        }
        self.military.refresh_modifiers(&self.research);
        self.refresh_research_building_slots();
    }
    pub fn tick_dynamic_modifiers(&mut self, cat: &ResearchCatalogue, rules: &ResearchRules) {
        let tags: Vec<_> = self
            .campaign
            .dynamic_modifiers
            .keys()
            .filter(|t| !self.campaign.inactive.contains(*t))
            .cloned()
            .collect();
        for t in tags {
            let mut j = Journal::new(self, cat, rules);
            match j.refresh_dynamic(&t) {
                Ok(()) => {
                    let Journal {
                        state, research, ..
                    } = j;
                    // `state.into_owned()` would clone the whole campaign even
                    // when `refresh_dynamic` staged no state change, once per
                    // country every day.
                    if let std::borrow::Cow::Owned(state) = state {
                        self.campaign = state;
                    }
                    for (tag, mut c) in research {
                        c.revision = c.revision.saturating_add(1);
                        self.research.countries.insert(tag, c);
                    }
                }
                Err(e) => {
                    if let Some(c) = self.research.countries.get_mut(&t) {
                        c.source_modifiers.retain(|k, _| !k.starts_with("dynamic:"));
                        c.revision = c.revision.saturating_add(1);
                    }
                    if let Some(items) = self.campaign.dynamic_modifiers.get_mut(&t) {
                        for job in items.values_mut() {
                            job.blocked = Some(e.clone());
                        }
                    }
                }
            }
        }
        self.military.refresh_modifiers(&self.research);
        self.refresh_research_building_slots();
    }
    pub fn tick_campaign(&mut self, cat: &ResearchCatalogue, rules: &ResearchRules) {
        let h = self.clock.elapsed_hours;
        if self.campaign.last_hour.is_some_and(|v| v >= h) {
            return;
        }
        self.campaign.last_hour = Some(h);
        self.expire_dynamic_modifiers();
        if h % 24 == 0 {
            self.tick_idea_cancels(cat, rules);
        }
        let phase = crate::frame_profiler::phase("sim.campaign.on_actions");
        self.tick_on_actions(cat);
        self.flush_simulation_hooks(cat, rules);
        drop(phase);
        if !self.campaign.queue.values().any(|a| {
            a.blocked.is_none()
                && matches!(&a.payload, Payload::OnAction {hook, ..} if hook == "on_startup")
        }) {
            let _phase = crate::frame_profiler::phase("sim.campaign.decisions");
            self.tick_decisions(cat, rules);
        }
    }
    /// Daily: an idea with a `cancel` block is removed once that condition
    /// holds. Runs through the normal transactional executor, so the removal
    /// has the same validation and effects as `remove_ideas`.
    fn tick_idea_cancels(&mut self, cat: &ResearchCatalogue, rules: &ResearchRules) {
        use crate::pdx::{Span, Value};
        let mut work = Vec::new();
        for (tag, r) in &self.research.countries {
            for id in &r.context.ideas {
                if let Some(cancel) = cat.scripts.ideas.get(id).and_then(|raw| pdx::block(raw, "cancel")) {
                    work.push((tag.clone(), id.clone(), cancel.to_vec()));
                }
            }
        }
        let entry = |key: &str, value: Value| Entry {
            key: key.into(),
            operator: "=".into(),
            value: Some(value),
            span: Span::default(),
        };
        for (tag, id, cancel) in work {
            let script = [entry(
                "if",
                Value::Block(vec![
                    entry("limit", Value::Block(cancel)),
                    entry("remove_ideas", Value::Atom(id.clone())),
                ]),
            )];
            let key = format!("{tag}:{id}");
            match self.campaign_effects(&Context::country(&tag), &script, "idea cancel", cat, rules) {
                Ok(()) => {
                    self.campaign.idea_cancel_errors.remove(&key);
                }
                Err(e) => {
                    if self.campaign.idea_cancel_errors.len() < 256 {
                        self.campaign.idea_cancel_errors.insert(key, e);
                    }
                }
            }
        }
    }
    fn process_campaign_queue(&mut self, cat: &ResearchCatalogue, rules: &ResearchRules) {
        let h = self.clock.elapsed_hours;
        for _ in 0..64 {
            let next = self
                .campaign
                .queue
                .values()
                .filter(|a| a.due <= h && a.blocked.is_none())
                .min_by_key(|a| (a.due, a.id))
                .cloned();
            let Some(a) = next else { break };
            let r = match &a.payload {
                Payload::Effects(b) => self.campaign_effects(&a.context, b, &a.source, cat, rules),
                Payload::Event { id, raw } => self.fire_campaign_event(&a, id, raw, cat, rules),
                Payload::CivilWar(p) => self.start_civil_war(p, cat, rules),
                Payload::HookBatch { calls } => self.run_hook_batch(calls, cat, rules),
                Payload::OnAction { raw, .. } => {
                    self.run_on_action(&a.context, raw, &a.source, cat, rules)
                }
            };
            match r {
                Ok(()) => {
                    self.campaign.queue.remove(&a.id);
                }
                Err(e) => {
                    if let Some(a) = self.campaign.queue.get_mut(&a.id) {
                        a.blocked = Some(e);
                    }
                }
            }
        }
    }
    fn fire_campaign_event(
        &mut self,
        a: &Scheduled,
        id: &str,
        raw: &[Entry],
        cat: &ResearchCatalogue,
        rules: &ResearchRules,
    ) -> Result<(), String> {
        check_event(raw)?;
        let Scope::Country(tag) = &a.context.scope else {
            return Err("Country event scope required".into());
        };
        if pdx::atom(raw, "fire_only_once") == Some("yes")
            && self.campaign.once.get(tag).is_some_and(|s| s.contains(id))
        {
            return Ok(());
        }
        if !self.campaign_conditions(
            &a.context,
            pdx::block(raw, "trigger").unwrap_or(&[]),
            cat,
            rules,
        )? {
            return Ok(());
        }
        let opts: Vec<_> = raw
            .iter()
            .filter(|e| e.key == "option")
            .map(|e| body(e).map(<[Entry]>::to_vec))
            .collect::<Result<_, _>>()?;
        for o in &opts {
            let b: Vec<_> = o
                .iter()
                .filter(|e| {
                    !["name", "trigger", "available", "ai_chance"].contains(&e.key.as_str())
                })
                .cloned()
                .collect();
            preflight(&b, cat)?;
        }
        if opts.is_empty() && pdx::atom(raw, "hidden") != Some("yes") {
            return Err("Visible event has no options".into());
        }
        self.campaign_effects(
            &a.context,
            pdx::block(raw, "immediate").unwrap_or(&[]),
            &a.source,
            cat,
            rules,
        )?;
        self.campaign
            .once
            .entry(tag.clone())
            .or_default()
            .insert(id.into());
        if !opts.is_empty() {
            self.campaign.pending.insert(
                a.id,
                PendingEvent {
                    id: a.id,
                    event: id.into(),
                    context: a.context.clone(),
                    source: a.source.clone(),
                    options: opts,
                },
            );
        }
        Ok(())
    }
    pub fn choose_campaign_event(
        &mut self,
        id: u64,
        option: usize,
        cat: &ResearchCatalogue,
        rules: &ResearchRules,
    ) -> Result<(), String> {
        let a = self
            .campaign
            .pending
            .get(&id)
            .cloned()
            .ok_or("Pending event missing")?;
        let b = a.options.get(option).ok_or("Option missing")?;
        for key in ["trigger", "available"] {
            if !self.campaign_conditions(
                &a.context,
                pdx::block(b, key).unwrap_or(&[]),
                cat,
                rules,
            )? {
                return Err("Unavailable event option".into());
            }
        }
        let effects: Vec<_> = b
            .iter()
            .filter(|e| !["name", "trigger", "available", "ai_chance"].contains(&e.key.as_str()))
            .cloned()
            .collect();
        self.campaign_effects(&a.context, &effects, &a.source, cat, rules)?;
        self.campaign.pending.remove(&id);
        Ok(())
    }
}
