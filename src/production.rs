//! Data-driven military-factory production prototype.
//!
//! Implements factory allocation by line priority, equipment output (IC),
//! efficiency growth and national stockpiles. Exact equipment definitions,
//! starting lines and stockpiles come from selected country/OOB effects.
//! Resource consumption and energy still require further modelling. Defaults below are explicit prototypes, not hidden
//! guesses about a country's historical production.
use crate::world::World;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Equipment {
    InfantryKit,
    SupportKit,
    Truck,
    FieldEquipment,
    Aircraft,
}

impl Equipment {
    pub const ALL: [Self; 5] = [
        Self::InfantryKit,
        Self::SupportKit,
        Self::Truck,
        Self::FieldEquipment,
        Self::Aircraft,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::InfantryKit => "Пехотное снаряжение",
            Self::SupportKit => "Доп. оснащение",
            Self::Truck => "Грузовики",
            Self::FieldEquipment => "Артиллерия",
            Self::Aircraft => "Авиация",
        }
    }
    pub fn short_label(self) -> &'static str {
        match self {
            Self::InfantryKit => "ПЕХ",
            Self::SupportKit => "ДОП",
            Self::Truck => "АВТО",
            Self::FieldEquipment => "АРТ",
            Self::Aircraft => "АВИА",
        }
    }
    /// Deliberately provisional IC costs for an original prototype.
    pub fn placeholder_cost(self) -> f64 {
        match self {
            Self::InfantryKit => 0.6,
            Self::SupportKit => 4.0,
            Self::Truck => 2.5,
            Self::FieldEquipment => 3.5,
            Self::Aircraft => 25.0,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ProductionRules {
    pub base_factory_output: f64,
    pub powered_factory_output: f64,
    pub powered_fraction: f64,
    pub factory_output_bonus: f64,
    pub resource_factor: f64,
    /// Output penalty per missing unit of a required resource, per factory.
    pub resource_lack_penalty: f64,
    pub starting_efficiency: f64,
    pub efficiency_cap: f64,
    pub efficiency_growth: f64,
    pub switch_retention: f64,
    pub max_factories_per_line: u32,
    /// Efficiency a factory slot loses per day while the line asks for it but the
    /// country has no free factory to put in it (EFFICIENCY_LOSS_PER_UNUSED_DAY, in points).
    #[serde(default = "default_unused_slot_loss")]
    pub unused_slot_loss: f64,
    /// Share of a slot's efficiency kept when the line is switched to equipment
    /// of the given relation (defines BASE_FACTORY_EFFICIENCY_*_CHANGE_FACTOR).
    #[serde(default = "default_retention_variant")]
    pub retention_variant: f64,
    #[serde(default = "default_retention_parent")]
    pub retention_parent: f64,
    #[serde(default = "default_retention_family")]
    pub retention_family: f64,
    #[serde(default = "default_retention_archetype")]
    pub retention_archetype: f64,
}

fn default_retention_variant() -> f64 {
    0.9
}
fn default_retention_parent() -> f64 {
    0.3
}
fn default_retention_family() -> f64 {
    0.7
}
fn default_retention_archetype() -> f64 {
    0.2
}

fn default_unused_slot_loss() -> f64 {
    0.01
}

impl Default for ProductionRules {
    fn default() -> Self {
        Self {
            // Published industry mechanics distinguish energy-starved
            // factories (3.5 IC) from fully powered factories (4.5 IC).
            base_factory_output: 3.5,
            powered_factory_output: 4.5,
            powered_fraction: 1.0,
            factory_output_bonus: 0.0,
            resource_factor: 1.0,
            resource_lack_penalty: 0.05,
            starting_efficiency: 0.10,
            efficiency_cap: 0.50,
            efficiency_growth: 0.001,
            switch_retention: 0.50,
            max_factories_per_line: 150,
            unused_slot_loss: 0.01,
            retention_variant: 0.9,
            retention_parent: 0.3,
            retention_family: 0.7,
            retention_archetype: 0.2,
        }
    }
}

impl ProductionRules {
    pub fn from_defines(defines: &BTreeMap<String, f64>) -> Self {
        let mut r = Self::default();
        for (key, field, scale) in [
            ("BASE_FACTORY_SPEED_MIL", &mut r.powered_factory_output, 1.0),
            (
                "BASE_FACTORY_START_EFFICIENCY_FACTOR",
                &mut r.starting_efficiency,
                0.01,
            ),
            (
                "BASE_FACTORY_MAX_EFFICIENCY_FACTOR",
                &mut r.efficiency_cap,
                0.01,
            ),
            (
                "EFFICIENCY_LOSS_PER_UNUSED_DAY",
                &mut r.unused_slot_loss,
                0.01,
            ),
            (
                "BASE_FACTORY_EFFICIENCY_VARIANT_CHANGE_FACTOR",
                &mut r.retention_variant,
                0.01,
            ),
            (
                "BASE_FACTORY_EFFICIENCY_PARENT_CHANGE_FACTOR",
                &mut r.retention_parent,
                0.01,
            ),
            (
                "BASE_FACTORY_EFFICIENCY_FAMILY_CHANGE_FACTOR",
                &mut r.retention_family,
                0.01,
            ),
            (
                "BASE_FACTORY_EFFICIENCY_ARCHETYPE_CHANGE_FACTOR",
                &mut r.retention_archetype,
                0.01,
            ),
        ] {
            if let Some(value) = defines
                .get(&format!("NDefines.NProduction.{key}"))
                .copied()
                .filter(|n| n.is_finite() && *n >= 0.0)
            {
                *field = value * scale;
            }
        }
        // Growth coefficient = gain x balance factor, converted from percent.
        // The shipped values (1 x 0.1 x 0.01) give 0.001, the long-standing
        // default; taking the gain define alone was 1000 times too large and
        // lifted every new line to its efficiency cap on the first day.
        let define = |key: &str| {
            defines
                .get(&format!("NDefines.NProduction.{key}"))
                .copied()
                .filter(|n| n.is_finite() && *n >= 0.0)
        };
        if let Some(gain) = define("BASE_FACTORY_EFFICIENCY_GAIN") {
            let balance = define("BASE_FACTORY_EFFICIENCY_BALANCE_FACTOR").unwrap_or(0.1);
            r.efficiency_growth = gain * balance * 0.01;
        }
        if let Some(penalty) = defines
            .get("NDefines.NProduction.PRODUCTION_RESOURCE_LACK_PENALTY")
            .copied()
            .filter(|v| v.is_finite() && *v <= 0.0)
        {
            r.resource_lack_penalty = (-penalty).clamp(0.0, 1.0);
        }
        r.starting_efficiency = r.starting_efficiency.min(r.efficiency_cap);
        r
    }
    pub fn for_research(&self, c: Option<&crate::research::CountryResearch>) -> Self {
        let mut r = *self;
        if let Some(c) = c {
            r.factory_output_bonus += c.modifier("industrial_capacity_factory");
            r.efficiency_cap = (r.efficiency_cap
                + c.modifier("production_factory_max_efficiency_factor"))
            .max(0.0);
            r.efficiency_growth *=
                (1.0 + c.modifier("production_factory_efficiency_gain_factor")).max(0.0);
            r.starting_efficiency = (r.starting_efficiency
                + c.modifier("production_factory_start_efficiency_factor"))
            .clamp(0.0, r.efficiency_cap.max(0.0));
        }
        r
    }

    pub fn ic_per_factory(&self) -> f64 {
        let power = self.powered_fraction.clamp(0.0, 1.0);
        let output = self.base_factory_output
            + (self.powered_factory_output - self.base_factory_output) * power;
        (output * (1.0 + self.factory_output_bonus).max(0.0) * self.resource_factor.clamp(0.0, 1.0))
            .max(0.0)
    }
    pub fn efficiency_gain(&self, efficiency: f64) -> f64 {
        let cap = self.efficiency_cap.max(0.0);
        if efficiency >= cap || cap == 0.0 {
            return 0.0;
        }
        // HOI4-like curve: growth slows as the line nears its cap.
        (self.efficiency_growth * cap * cap / efficiency.max(0.01)).max(0.0)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartingProduction {
    pub equipment: String,
    pub creator: Option<String>,
    pub variant: Option<String>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductionLine {
    pub id: u64,
    #[serde(default)]
    pub starting: Option<StartingProduction>,
    #[serde(default)]
    pub blocked_reason: Option<String>,
    #[serde(default)]
    pub remaining: Option<u64>,
    pub equipment: Equipment,
    /// Concrete imported equipment model; None retains the original prototype category.
    pub model: Option<String>,
    pub requested_factories: u32,
    /// Average efficiency of the line's factory slots (what the player sees).
    pub efficiency: f64,
    /// Efficiency of every factory slot, best first. Empty in saves from before
    /// slots were tracked: it is then filled from `efficiency` on first use.
    #[serde(default)]
    pub slot_efficiency: Vec<f64>,
    /// Unspent industrial capacity towards the next whole equipment item.
    pub partial_ic: f64,
    pub total_produced: u64,
    pub last_day_units: u64,
    pub last_day_ic: f64,
}

/// Share of efficiency a line keeps when switched from `from` to `to`, from how the two
/// equipment definitions are related: the best of same family, parent/child and same
/// archetype; 0 for known but unrelated equipment. `None` when either is not in the
/// catalogue. Not covered: designed variants (VARIANT_CHANGE_FACTOR), which the
/// catalogue does not link to their base.
pub fn model_retention(
    rules: &ProductionRules,
    catalogue: &crate::military_model::MilitaryCatalogue,
    from: &str,
    to: &str,
) -> Option<f64> {
    let (a, b) = (catalogue.equipment.get(from)?, catalogue.equipment.get(to)?);
    let (la, lb) = (
        catalogue.equipment_relations.get(from),
        catalogue.equipment_relations.get(to),
    );
    let mut keep = 0.0f64;
    if a.archetype == b.archetype {
        keep = keep.max(rules.retention_archetype);
    }
    let family = la.and_then(|l| l.family.as_deref());
    if family.is_some() && family == lb.and_then(|l| l.family.as_deref()) {
        keep = keep.max(rules.retention_family);
    }
    if la.and_then(|l| l.parent.as_deref()) == Some(to)
        || lb.and_then(|l| l.parent.as_deref()) == Some(from)
    {
        keep = keep.max(rules.retention_parent);
    }
    Some(keep)
}

impl ProductionLine {
    /// Make the slot list match the requested factory count. New slots start at the
    /// starting efficiency, they do not inherit the line's; when slots are removed
    /// the least efficient go first (assumption: the original keeps the best).
    pub(crate) fn ensure_slots(&mut self, rules: &ProductionRules) {
        let want = self.requested_factories.min(rules.max_factories_per_line) as usize;
        if self.slot_efficiency.is_empty() && want > 0 {
            self.slot_efficiency = vec![self.efficiency; want];
        } else if self.slot_efficiency.len() < want {
            self.slot_efficiency.resize(want, rules.starting_efficiency);
        } else if self.slot_efficiency.len() > want {
            self.slot_efficiency.sort_by(|a, b| b.total_cmp(a));
            self.slot_efficiency.truncate(want);
        }
        if want == 0 {
            self.efficiency = rules.starting_efficiency;
        } else {
            self.refresh_average(want);
        }
    }
    /// Set the efficiency of the whole line (every slot), e.g. for an imported
    /// historical line. Writing `efficiency` alone no longer reaches the slots.
    pub fn set_efficiency(&mut self, value: f64) {
        self.efficiency = value;
        for e in &mut self.slot_efficiency {
            *e = value;
        }
    }
    /// `efficiency` = mean of the first `count` slots (the ones with factories).
    pub(crate) fn refresh_average(&mut self, count: usize) {
        let count = count.min(self.slot_efficiency.len());
        if count > 0 {
            self.efficiency = self.slot_efficiency[..count].iter().sum::<f64>() / count as f64;
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Allocation {
    pub assigned: u32,
    pub requested: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CountryProduction {
    pub lines: Vec<ProductionLine>,
    pub stockpile: BTreeMap<Equipment, u64>,
    pub model_stockpile: BTreeMap<String, u64>,
    /// Average material availability factor for each line's last production day.
    #[serde(default)]
    pub last_day_resource_factors: BTreeMap<u64, f64>,
    #[serde(default)]
    pub starting_data_applied: bool,
    #[serde(default)]
    pub starting_stockpile_effects: u32,
    #[serde(default)]
    pub starting_import_errors: Vec<String>,
    next_id: u64,
}

impl CountryProduction {
    pub(crate) fn can_absorb(&self, p: &Self) -> bool {
        self.next_id.checked_add(p.lines.len() as u64).is_some()
            && p.model_stockpile.iter().all(|(k, n)| {
                self.model_stockpile
                    .get(k)
                    .copied()
                    .unwrap_or(0)
                    .checked_add(*n)
                    .is_some()
            })
            && p.stockpile.iter().all(|(k, n)| {
                self.stockpile
                    .get(k)
                    .copied()
                    .unwrap_or(0)
                    .checked_add(*n)
                    .is_some()
            })
    }
    pub(crate) fn absorb(&mut self, p: Self) {
        for (k, n) in p.model_stockpile {
            *self.model_stockpile.entry(k).or_default() += n;
        }
        for (k, n) in p.stockpile {
            *self.stockpile.entry(k).or_default() += n;
        }
        for mut l in p.lines {
            let old = l.id;
            self.next_id += 1;
            l.id = self.next_id;
            if let Some(f) = p.last_day_resource_factors.get(&old) {
                self.last_day_resource_factors.insert(l.id, *f);
            }
            self.lines.push(l);
        }
        self.starting_data_applied = true;
    }

    pub fn create(&mut self, equipment: Equipment, requested: u32, rules: &ProductionRules) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.lines.push(ProductionLine {
            id,
            starting: None,
            blocked_reason: None,
            remaining: None,
            equipment,
            model: None,
            requested_factories: requested.min(rules.max_factories_per_line),
            efficiency: rules.starting_efficiency,
            slot_efficiency: vec![
                rules.starting_efficiency;
                requested.min(rules.max_factories_per_line) as usize
            ],
            partial_ic: 0.0,
            total_produced: 0,
            last_day_units: 0,
            last_day_ic: 0.0,
        });
        id
    }
    pub fn create_model(
        &mut self,
        model: &str,
        equipment: Equipment,
        requested: u32,
        rules: &ProductionRules,
    ) -> u64 {
        let id = self.create(equipment, requested, rules);
        self.lines.last_mut().unwrap().model = Some(model.to_owned());
        id
    }
    pub fn remove(&mut self, id: u64) -> bool {
        let old = self.lines.len();
        self.lines.retain(|line| line.id != id);
        self.lines.len() != old
    }
    pub fn change_requested(&mut self, id: u64, delta: i32, rules: &ProductionRules) -> bool {
        let Some(line) = self.lines.iter_mut().find(|line| line.id == id) else {
            return false;
        };
        let old = line.requested_factories;
        line.requested_factories = (i64::from(old) + i64::from(delta))
            .clamp(0, i64::from(rules.max_factories_per_line))
            as u32;
        line.ensure_slots(rules);
        old != line.requested_factories
    }
    pub fn move_up(&mut self, id: u64) -> bool {
        let Some(index) = self.lines.iter().position(|line| line.id == id) else {
            return false;
        };
        if index == 0 {
            return false;
        }
        self.lines.swap(index - 1, index);
        true
    }
    pub fn move_down(&mut self, id: u64) -> bool {
        let Some(index) = self.lines.iter().position(|line| line.id == id) else {
            return false;
        };
        if index + 1 >= self.lines.len() {
            return false;
        }
        self.lines.swap(index, index + 1);
        true
    }
    pub fn switch_equipment(
        &mut self,
        id: u64,
        equipment: Equipment,
        rules: &ProductionRules,
    ) -> bool {
        let Some(line) = self.lines.iter_mut().find(|line| line.id == id) else {
            return false;
        };
        if line.equipment == equipment {
            return false;
        }
        line.equipment = equipment;
        line.starting = None;
        line.blocked_reason = None;
        line.remaining = None;
        line.model = None;
        line.ensure_slots(rules);
        for e in &mut line.slot_efficiency {
            *e = (*e * rules.switch_retention).clamp(rules.starting_efficiency, rules.efficiency_cap);
        }
        line.efficiency = (line.efficiency * rules.switch_retention)
            .clamp(rules.starting_efficiency, rules.efficiency_cap);
        let slots = line.slot_efficiency.len();
        line.refresh_average(slots);
        line.partial_ic = 0.0;
        line.last_day_units = 0;
        line.last_day_ic = 0.0;
        true
    }
    pub fn switch_model(
        &mut self,
        id: u64,
        model: &str,
        equipment: Equipment,
        rules: &ProductionRules,
    ) -> bool {
        self.switch_model_with(id, model, equipment, rules, |_, _| None)
    }
    /// Like `switch_model`, but `relation(old_model, new_model)` may return the share of
    /// efficiency to keep for that pair (see `model_retention`); `None` means
    /// unknown and the general `switch_retention` applies.
    pub fn switch_model_with(
        &mut self,
        id: u64,
        model: &str,
        equipment: Equipment,
        rules: &ProductionRules,
        relation: impl Fn(&str, &str) -> Option<f64>,
    ) -> bool {
        let Some(line) = self.lines.iter_mut().find(|line| line.id == id) else {
            return false;
        };
        if line.model.as_deref() == Some(model) {
            return false;
        }
        let retention = line
            .model
            .as_deref()
            .and_then(|old| relation(old, model))
            .unwrap_or(rules.switch_retention);
        line.equipment = equipment;
        line.starting = None;
        line.blocked_reason = None;
        line.remaining = None;
        line.model = Some(model.into());
        line.ensure_slots(rules);
        for e in &mut line.slot_efficiency {
            *e = (*e * retention).clamp(rules.starting_efficiency, rules.efficiency_cap);
        }
        line.efficiency = (line.efficiency * retention)
            .clamp(rules.starting_efficiency, rules.efficiency_cap);
        let slots = line.slot_efficiency.len();
        line.refresh_average(slots);
        line.partial_ic = 0.0;
        line.last_day_units = 0;
        line.last_day_ic = 0.0;
        true
    }
    pub fn allocations(
        &self,
        available_factories: u32,
        rules: &ProductionRules,
    ) -> Vec<Allocation> {
        let mut free = available_factories;
        self.lines
            .iter()
            .map(|line| {
                let requested = line.requested_factories.min(rules.max_factories_per_line);
                let assigned = if line.blocked_reason.is_some() || line.remaining == Some(0) {
                    0
                } else {
                    free.min(requested)
                };
                free -= assigned;
                Allocation {
                    assigned,
                    requested,
                }
            })
            .collect()
    }
    pub fn allocated_total(&self, available: u32, rules: &ProductionRules) -> u32 {
        self.allocations(available, rules)
            .iter()
            .map(|a| a.assigned)
            .sum()
    }
    pub fn tick(&mut self, available_factories: u32, rules: &ProductionRules) {
        self.tick_with_models(available_factories, rules, &BTreeMap::new());
    }
    pub fn tick_with_models(
        &mut self,
        available_factories: u32,
        rules: &ProductionRules,
        model_costs: &BTreeMap<String, f64>,
    ) {
        self.tick_with_resource_pool(
            available_factories,
            rules,
            model_costs,
            &BTreeMap::new(),
            &mut BTreeMap::new(),
        );
    }

    /// Assign finite non-stockpiled resources per factory in line priority
    /// order. One missing resource penalizes only the affected factory, not
    /// every line uniformly. Each factory consumes all inputs it can obtain.
    pub fn tick_with_resource_pool(
        &mut self,
        available_factories: u32,
        rules: &ProductionRules,
        model_costs: &BTreeMap<String, f64>,
        resource_costs: &BTreeMap<String, BTreeMap<String, u32>>,
        resource_pool: &mut BTreeMap<String, u32>,
    ) {
        let allocations = self.allocations(available_factories, rules);
        self.last_day_resource_factors.clear();
        let ic_per_factory = rules.ic_per_factory();
        for (line, allocation) in self.lines.iter_mut().zip(allocations) {
            line.last_day_units = 0;
            line.last_day_ic = 0.0;
            line.ensure_slots(rules);
            // Slots the line asks for but has no factory for lose efficiency.
            let active = line.blocked_reason.is_none() && line.remaining != Some(0);
            if active && allocation.assigned < allocation.requested {
                line.slot_efficiency.sort_by(|a, b| b.total_cmp(a));
                for e in line.slot_efficiency.iter_mut().skip(allocation.assigned as usize) {
                    // Idle slots lose what they had built up, but never fall below
                    // the starting efficiency a fresh factory would have.
                    let floor = rules.starting_efficiency.min(*e);
                    *e = (*e - rules.unused_slot_loss).max(floor);
                }
            }
            if allocation.assigned == 0 || line.blocked_reason.is_some() {
                continue;
            }
            // Factories work the best slots.
            line.slot_efficiency.sort_by(|a, b| b.total_cmp(a));
            let inputs = line
                .model
                .as_ref()
                .and_then(|model| resource_costs.get(model));
            let mut available_factor_sum = 0.0;
            let mut weighted_efficiency = 0.0;
            for factory in 0..allocation.assigned as usize {
                let mut maximum_missing = 0;
                if let Some(inputs) = inputs {
                    for (resource, &needed) in inputs {
                        let remaining = resource_pool.entry(resource.clone()).or_default();
                        let shortfall = needed.saturating_sub(*remaining);
                        maximum_missing = maximum_missing.max(shortfall);
                        *remaining = remaining.saturating_sub(needed);
                    }
                }
                let factor = (1.0 - f64::from(maximum_missing) * rules.resource_lack_penalty)
                    .clamp(0.0, 1.0);
                available_factor_sum += factor;
                weighted_efficiency +=
                    factor * line.slot_efficiency.get(factory).copied().unwrap_or(0.0).max(0.0);
            }
            let resource_factor = available_factor_sum / f64::from(allocation.assigned);
            self.last_day_resource_factors
                .insert(line.id, resource_factor);
            let ic = weighted_efficiency * ic_per_factory;
            if !ic.is_finite() || ic <= 0.0 {
                continue;
            }
            line.last_day_ic = ic;
            let item_cost = if let Some(model) = line.model.as_ref() {
                let Some(cost) = model_costs
                    .get(model)
                    .copied()
                    .filter(|v| v.is_finite() && *v > 0.0)
                else {
                    continue;
                };
                cost
            } else {
                line.equipment.placeholder_cost()
            };
            let budget = line.partial_ic + ic;
            let made = ((budget / item_cost).floor().clamp(0.0, u64::MAX as f64) as u64)
                .min(line.remaining.unwrap_or(u64::MAX));
            if let Some(remaining) = &mut line.remaining {
                *remaining -= made;
            }
            line.partial_ic = if line.remaining == Some(0) {
                0.0
            } else {
                (budget - made as f64 * item_cost).max(0.0)
            };
            if line.partial_ic >= item_cost {
                // Floating point roundoff correction only; never lose whole items.
                line.partial_ic %= item_cost;
            }
            line.total_produced = line.total_produced.saturating_add(made);
            line.last_day_units = made;
            let stock = if let Some(model) = &line.model {
                self.model_stockpile.entry(model.clone()).or_default()
            } else {
                self.stockpile.entry(line.equipment).or_default()
            };
            *stock = stock.saturating_add(made);
            let assigned = allocation.assigned as usize;
            for e in line.slot_efficiency.iter_mut().take(assigned) {
                *e = (*e + rules.efficiency_gain(*e)).min(rules.efficiency_cap);
            }
            line.refresh_average(assigned);
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ProductionState {
    pub by_country: BTreeMap<String, CountryProduction>,
}

impl ProductionState {
    pub fn country(&self, tag: &str) -> Option<&CountryProduction> {
        self.by_country.get(tag)
    }
    pub fn country_mut(&mut self, tag: &str) -> &mut CountryProduction {
        self.by_country.entry(tag.to_owned()).or_default()
    }
    pub fn tick_country(&mut self, world: &World, tag: &str, rules: &ProductionRules) {
        let Some(economy) = world.country_economy(tag) else {
            return;
        };
        self.country_mut(tag)
            .tick(economy.military_factories, rules);
    }
}

#[cfg(test)]
mod tests {
    fn related_equipment() -> crate::military_model::MilitaryCatalogue {
        let root = std::env::temp_dir().join(format!(
            "hoi4-production-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let dir = root.join("common/units/equipment");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("test.txt"),
            "equipments={ inf={is_archetype=yes active=yes build_cost_ic=1} \
             inf_0={archetype=inf year=1918} inf_1={archetype=inf year=1936 parent=inf_0} \
             inf_2={archetype=inf year=1939 parent=inf_1} \
             tank={is_archetype=yes active=yes build_cost_ic=5} \
             tank_a={archetype=tank year=1936 family=heavy} tank_b={archetype=tank year=1939 family=heavy} \
             tank_c={archetype=tank year=1939} \
             gun={is_archetype=yes active=yes build_cost_ic=2} gun_1={archetype=gun year=1936} }",
        )
        .unwrap();
        let db = crate::military_data::load(&root);
        let _ = std::fs::remove_dir_all(&root);
        db
    }

    /// Retention between equipment follows how the definitions are related.
    #[test]
    fn efficiency_kept_when_switching_follows_equipment_relations() {
        let (rules, db) = (ProductionRules::default(), related_equipment());
        let keep = |a: &str, b: &str| model_retention(&rules, &db, a, b);
        assert_eq!(keep("inf_2", "inf_1"), Some(0.3), "parent and child");
        assert_eq!(keep("inf_1", "inf_2"), Some(0.3), "symmetric");
        assert_eq!(keep("inf_2", "inf_0"), Some(0.2), "same archetype only");
        assert_eq!(keep("tank_a", "tank_b"), Some(0.7), "same family beats archetype");
        assert_eq!(keep("tank_a", "tank_c"), Some(0.2));
        assert_eq!(keep("inf_1", "gun_1"), Some(0.0), "unrelated equipment keeps nothing");
        assert_eq!(keep("inf_1", "not_in_catalogue"), None);
        assert_eq!(db.equipment_relations["inf_1"].parent.as_deref(), Some("inf_0"));
        assert_eq!(db.equipment_relations["tank_b"].family.as_deref(), Some("heavy"));
        assert!(!db.equipment_relations.contains_key("tank_c"));
    }

    #[test]
    fn switching_a_line_uses_the_relation_and_falls_back_when_unknown() {
        let (rules, db) = (ProductionRules::default(), related_equipment());
        let switch = |to: &str| {
            let mut p = CountryProduction::default();
            let id = p.create_model("inf_1", Equipment::InfantryKit, 4, &rules);
            p.lines[0].set_efficiency(0.5);
            assert!(p.switch_model_with(id, to, Equipment::InfantryKit, &rules, |a, b| {
                model_retention(&rules, &db, a, b)
            }));
            p.lines[0].slot_efficiency.clone()
        };
        assert_eq!(switch("inf_2"), vec![0.5 * 0.3; 4]);
        assert_eq!(switch("gun_1"), vec![rules.starting_efficiency; 4], "unrelated resets to the start");
        assert_eq!(switch("unknown_model"), vec![0.5 * rules.switch_retention; 4]);
    }

    #[test]
    fn retention_factors_come_from_the_real_defines() {
        let mut d = real_1_15_defines();
        for (key, value) in [("VARIANT", 90.0), ("PARENT", 30.0), ("FAMILY", 70.0), ("ARCHETYPE", 20.0)] {
            d.insert(format!("NDefines.NProduction.BASE_FACTORY_EFFICIENCY_{key}_CHANGE_FACTOR"), value);
        }
        let r = ProductionRules::from_defines(&d);
        for (got, want) in [
            (r.retention_variant, 0.9),
            (r.retention_parent, 0.3),
            (r.retention_family, 0.7),
            (r.retention_archetype, 0.2),
        ] {
            assert!((got - want).abs() < 1e-12, "{got} vs {want}");
        }
    }

    fn mature_line(factories: u32, rules: &ProductionRules) -> (CountryProduction, u64) {
        let mut p = CountryProduction::default();
        let id = p.create(Equipment::InfantryKit, factories, rules);
        let line = p.lines.iter_mut().find(|l| l.id == id).unwrap();
        line.slot_efficiency = vec![0.5; factories as usize];
        line.set_efficiency(0.5);
        (p, id)
    }

    /// New factories do not inherit the efficiency of a mature line.
    #[test]
    fn added_factories_start_at_the_starting_efficiency_and_output_follows_each_slot() {
        let rules = ProductionRules::default();
        let (mut p, id) = mature_line(10, &rules);
        assert!(p.change_requested(id, 10, &rules));
        let line = &p.lines[0];
        assert_eq!(line.slot_efficiency.len(), 20);
        assert_eq!(line.slot_efficiency.iter().filter(|e| **e == 0.5).count(), 10);
        assert_eq!(line.slot_efficiency.iter().filter(|e| **e == 0.1).count(), 10);
        assert!((line.efficiency - 0.3).abs() < 1e-12);
        p.tick(20, &rules);
        let expected = rules.ic_per_factory() * (10.0 * 0.5 + 10.0 * 0.1);
        assert!((p.lines[0].last_day_ic - expected).abs() < 1e-9, "{} vs {expected}", p.lines[0].last_day_ic);
    }

    #[test]
    fn removing_factories_drops_the_least_efficient_slots() {
        let rules = ProductionRules::default();
        let (mut p, id) = mature_line(10, &rules);
        p.change_requested(id, 5, &rules);
        p.change_requested(id, -10, &rules);
        let line = &p.lines[0];
        assert_eq!(line.slot_efficiency, vec![0.5; 5]);
        assert!((line.efficiency - 0.5).abs() < 1e-12);
        p.change_requested(id, -5, &rules);
        assert!(p.lines[0].slot_efficiency.is_empty());
        assert!((p.lines[0].efficiency - rules.starting_efficiency).abs() < 1e-12);
        // Growing again from nothing starts at the starting efficiency.
        p.change_requested(id, 3, &rules);
        assert_eq!(p.lines[0].slot_efficiency, vec![rules.starting_efficiency; 3]);
    }

    /// Slots the line asks for but cannot staff lose efficiency; staffed ones grow.
    #[test]
    fn unstaffed_slots_lose_efficiency_each_day() {
        let rules = ProductionRules::default();
        let (mut p, _) = mature_line(10, &rules);
        p.tick(4, &rules);
        let line = &p.lines[0];
        let (staffed, idle) = line.slot_efficiency.split_at(4);
        assert!(staffed.iter().all(|e| *e > 0.5 - 1e-12), "{staffed:?}");
        assert!(idle.iter().all(|e| (*e - (0.5 - rules.unused_slot_loss)).abs() < 1e-12), "{idle:?}");
        // A finished or blocked line is not "short of factories".
        let (mut p, _) = mature_line(10, &rules);
        p.lines[0].remaining = Some(0);
        p.tick(0, &rules);
        assert_eq!(p.lines[0].slot_efficiency, vec![0.5; 10]);
    }

    /// Assumption (not verified against the original): idle slots do not drop below
    /// the efficiency a fresh factory starts with.
    #[test]
    fn idle_slots_never_fall_below_the_starting_efficiency() {
        let rules = ProductionRules::default();
        let mut p = CountryProduction::default();
        p.create(Equipment::InfantryKit, 3, &rules);
        for _ in 0..30 {
            p.tick(1, &rules);
        }
        let idle = &p.lines[0].slot_efficiency[1..];
        assert!(idle.iter().all(|e| (*e - rules.starting_efficiency).abs() < 1e-12), "{idle:?}");
        assert!(p.lines[0].slot_efficiency[0] > rules.starting_efficiency);
    }

    /// Saves from before slots were tracked fill them from the line efficiency.
    #[test]
    fn legacy_lines_without_slots_keep_their_efficiency() {
        let rules = ProductionRules::default();
        let mut p = CountryProduction::default();
        p.create(Equipment::InfantryKit, 6, &rules);
        let mut json = serde_json::to_value(&p).unwrap();
        let line = json["lines"][0].as_object_mut().unwrap();
        line.remove("slot_efficiency");
        line.insert("efficiency".into(), serde_json::json!(0.4));
        let mut old: CountryProduction = serde_json::from_value(json).unwrap();
        assert!(old.lines[0].slot_efficiency.is_empty());
        old.tick(6, &rules);
        assert_eq!(old.lines[0].slot_efficiency.len(), 6);
        assert!(old.lines[0].slot_efficiency.iter().all(|e| *e >= 0.4));
    }

    #[test]
    fn unused_slot_loss_comes_from_the_real_defines() {
        let mut d = real_1_15_defines();
        d.insert("NDefines.NProduction.EFFICIENCY_LOSS_PER_UNUSED_DAY".into(), 1.0);
        assert!((ProductionRules::from_defines(&d).unused_slot_loss - 0.01).abs() < 1e-12);
    }

    /// The shipped 1.15.4 values of NDefines.NProduction.
    fn real_1_15_defines() -> BTreeMap<String, f64> {
        [
            ("BASE_FACTORY_SPEED_MIL", 4.5),
            ("BASE_FACTORY_START_EFFICIENCY_FACTOR", 10.0),
            ("BASE_FACTORY_MAX_EFFICIENCY_FACTOR", 50.0),
            ("BASE_FACTORY_EFFICIENCY_GAIN", 1.0),
            ("BASE_FACTORY_EFFICIENCY_BALANCE_FACTOR", 0.1),
            ("PRODUCTION_RESOURCE_LACK_PENALTY", -0.05),
        ]
        .into_iter()
        .map(|(k, v)| (format!("NDefines.NProduction.{k}"), v))
        .collect()
    }

    /// With the real defines a new line must climb gradually. It used to reach
    /// the cap on its first day because the gain define was applied as the
    /// growth coefficient without the balance factor and percent conversion.
    #[test]
    fn real_defines_make_efficiency_climb_gradually_not_jump_to_the_cap() {
        let rules = ProductionRules::from_defines(&real_1_15_defines());
        let mut efficiency = rules.starting_efficiency;
        assert!((efficiency - 0.10).abs() < 1e-12 && (rules.efficiency_cap - 0.50).abs() < 1e-12);
        efficiency = (efficiency + rules.efficiency_gain(efficiency)).min(rules.efficiency_cap);
        assert!(efficiency < 0.12, "first day gain must be small, got {efficiency}");
        let mut days = 1;
        while efficiency < rules.efficiency_cap && days < 2000 {
            efficiency = (efficiency + rules.efficiency_gain(efficiency)).min(rules.efficiency_cap);
            days += 1;
        }
        assert!(days > 100 && days < 1000, "reached the cap after {days} days");
    }

    /// The code default is exactly what the real defines produce.
    #[test]
    fn default_growth_equals_the_value_derived_from_real_defines() {
        let derived = ProductionRules::from_defines(&real_1_15_defines());
        assert!((derived.efficiency_growth - ProductionRules::default().efficiency_growth).abs() < 1e-12);
        // A modded gain define scales it.
        let mut modded = real_1_15_defines();
        modded.insert("NDefines.NProduction.BASE_FACTORY_EFFICIENCY_GAIN".into(), 2.0);
        let r = ProductionRules::from_defines(&modded);
        assert!((r.efficiency_growth - 2.0 * derived.efficiency_growth).abs() < 1e-12);
    }

    use super::*;
    #[test]
    fn concrete_models_use_imported_cost_and_only_the_model_stockpile() {
        let rules = ProductionRules {
            starting_efficiency: 1.0,
            efficiency_cap: 1.0,
            ..Default::default()
        };
        let mut country = CountryProduction::default();
        country.create_model("rifle_1936", Equipment::InfantryKit, 1, &rules);
        country.tick_with_models(1, &rules, &BTreeMap::from([("rifle_1936".into(), 1.0)]));
        let expected = rules.ic_per_factory().floor() as u64;
        assert_eq!(country.model_stockpile["rifle_1936"], expected);
        assert!(country.stockpile.is_empty());
        let before = country.model_stockpile.clone();
        country.tick_with_models(1, &rules, &BTreeMap::new());
        assert_eq!(before, country.model_stockpile);
    }
    use crate::state::StateEconomy;
    use std::collections::HashMap;

    fn world(factories: u16) -> World {
        World::from_map_data(
            &HashMap::from([(12, 1)]),
            &HashMap::from([(1, "ABC".to_owned())]),
            &HashMap::new(),
            &HashMap::from([(
                1,
                StateEconomy {
                    military_factories: factories,
                    ..Default::default()
                },
            )]),
            &HashMap::new(),
        )
    }

    #[test]
    fn production_uses_fractional_ic_and_adds_to_national_stockpile() {
        let rules = ProductionRules::default();
        let mut game = ProductionState::default();
        let id = game
            .country_mut("ABC")
            .create(Equipment::InfantryKit, 2, &rules);
        game.tick_country(&world(2), "ABC", &rules);
        let country = game.country("ABC").unwrap();
        assert_eq!(country.lines[0].id, id);
        assert_eq!(country.lines[0].last_day_ic, 0.9);
        assert_eq!(country.stockpile[&Equipment::InfantryKit], 1);
        assert!((country.lines[0].partial_ic - 0.3).abs() < 0.000001);
        game.tick_country(&world(2), "ABC", &rules);
        assert!(game.country("ABC").unwrap().stockpile[&Equipment::InfantryKit] > 1);
    }

    #[test]
    fn line_priority_and_factory_capacity_apply_without_overallocation() {
        let rules = ProductionRules::default();
        let mut c = CountryProduction::default();
        let a = c.create(Equipment::SupportKit, 6, &rules);
        let b = c.create(Equipment::Truck, 4, &rules);
        assert_eq!(
            c.allocations(7, &rules)
                .iter()
                .map(|a| a.assigned)
                .collect::<Vec<_>>(),
            vec![6, 1]
        );
        assert!(c.move_up(b));
        assert_eq!(
            c.allocations(7, &rules)
                .iter()
                .map(|a| a.assigned)
                .collect::<Vec<_>>(),
            vec![4, 3]
        );
        assert!(c.change_requested(b, 2000, &rules));
        assert_eq!(c.lines[0].requested_factories, 150);
        assert!(!c.move_up(b));
        assert!(c.remove(a));
        assert_eq!(c.lines.len(), 1);
    }

    #[test]
    fn newly_built_factories_become_available_next_production_tick() {
        let rules = ProductionRules::default();
        let mut game = ProductionState::default();
        game.country_mut("ABC")
            .create(Equipment::SupportKit, 7, &rules);
        game.tick_country(&world(2), "ABC", &rules);
        let first = game.country("ABC").unwrap().lines[0].last_day_ic;
        game.tick_country(&world(7), "ABC", &rules);
        let second = game.country("ABC").unwrap().lines[0].last_day_ic;
        assert!(second > first);
        assert!(second > 3.0 * first);
    }

    #[test]
    fn production_efficiency_grows_and_pauses_without_factories() {
        let rules = ProductionRules::default();
        let mut c = CountryProduction::default();
        let id = c.create(Equipment::Aircraft, 1, &rules);
        let start = c.lines[0].efficiency;
        c.tick(0, &rules);
        assert_eq!(c.lines[0].efficiency, start);
        for _ in 0..1000 {
            c.tick(1, &rules);
        }
        assert!(c.lines[0].efficiency <= rules.efficiency_cap);
        assert!(c.lines[0].efficiency > 0.45);
        assert!(c.switch_equipment(id, Equipment::Truck, &rules));
        assert!(c.lines[0].efficiency < rules.efficiency_cap);
        assert_eq!(c.lines[0].partial_ic, 0.0);
    }

    #[test]
    fn country_stockpiles_are_isolated_and_no_hidden_starting_lines() {
        let rules = ProductionRules::default();
        let mut game = ProductionState::default();
        game.country_mut("ABC")
            .create(Equipment::InfantryKit, 2, &rules);
        game.tick_country(&world(2), "ABC", &rules);
        assert!(game.country("DEF").is_none());
        assert!(game.country("ABC").unwrap().stockpile[&Equipment::InfantryKit] > 0);
    }

    #[test]
    fn completed_military_factory_increases_real_production_next_day() {
        use crate::construction::{
            self, BuildingRules, BuildingType, ConstructionModifiers, ConstructionOrder,
            ConstructionQueues, CountryConstructionPolicy,
        };
        let rules = ProductionRules::default();
        let mut world = world(1);
        let state = world.states.get_mut(&1).unwrap();
        state.economy.civilian_factories = 15;
        state.shared_building_slots = 25;
        let mut game = ProductionState::default();
        game.country_mut("ABC")
            .create(Equipment::InfantryKit, 2, &rules);
        let mut queue = ConstructionQueues::new();
        let building_rules = BuildingRules::default();
        construction::enqueue_project(
            &world,
            "ABC",
            1,
            &mut queue,
            &building_rules,
            BuildingType::MilitaryFactory,
        )
        .unwrap();
        // Fast-forward one building for integration testing without simulating
        // thousands of days; completion is still performed by the real engine.
        queue.get_mut(&1).unwrap()[0].cost = 1.0;
        let mut order = ConstructionOrder::default();

        // Day 1: equipment production only sees the old one MIL factory.
        game.tick_country(&world, "ABC", &rules);
        let day_one = game.country("ABC").unwrap().lines[0].last_day_ic;
        construction::advance_day_by_order(
            &mut world,
            "ABC",
            &mut queue,
            &mut order,
            &building_rules,
            CountryConstructionPolicy::default(),
            &ConstructionModifiers::default(),
        );
        assert_eq!(world.country_economy("ABC").unwrap().military_factories, 2);
        assert!(queue.is_empty());

        // Day 2: the second factory contributes output.
        game.tick_country(&world, "ABC", &rules);
        let day_two = game.country("ABC").unwrap().lines[0].last_day_ic;
        assert!(day_two > day_one * 2.0 - 0.0001);
    }

    #[test]
    fn equipment_switch_retains_some_efficiency_but_not_old_fractional_work() {
        let mut c = CountryProduction::default();
        let rules = ProductionRules::default();
        let id = c.create(Equipment::SupportKit, 4, &rules);
        for _ in 0..40 {
            c.tick(4, &rules);
        }
        let previous = c.lines[0].efficiency;
        let old_stock = c
            .stockpile
            .get(&Equipment::SupportKit)
            .copied()
            .unwrap_or(0);
        assert!(c.switch_equipment(id, Equipment::Aircraft, &rules));
        assert!(c.lines[0].efficiency < previous);
        assert_eq!(c.lines[0].partial_ic, 0.0);
        c.tick(4, &rules);
        assert_eq!(
            c.stockpile
                .get(&Equipment::SupportKit)
                .copied()
                .unwrap_or(0),
            old_stock
        );
    }

    #[test]
    fn unavailable_resources_pause_production_but_do_not_forge_stockpile() {
        let mut rules = ProductionRules::default();
        rules.resource_factor = 0.0;
        let mut c = CountryProduction::default();
        c.create(Equipment::InfantryKit, 10, &rules);
        c.tick(10, &rules);
        assert_eq!(c.stockpile.get(&Equipment::InfantryKit), None);
    }
}

#[cfg(test)]
mod historical_line_regressions {
    use super::*;
    #[test]
    fn blocked_and_finished_orders_never_consume_factories_or_create_prototype_stock() {
        let rules = ProductionRules::default();
        let mut c = CountryProduction::default();
        c.create(Equipment::FieldEquipment, 5, &rules);
        c.lines[0].blocked_reason = Some("unresolved variant".into());
        c.create_model("rifle_1", Equipment::InfantryKit, 5, &rules);
        c.lines[1].remaining = Some(3);
        c.lines[1].set_efficiency(0.5);
        c.tick_with_models(5, &rules, &BTreeMap::from([("rifle_1".into(), 1.0)]));
        assert_eq!(c.model_stockpile["rifle_1"], 3);
        assert!(c.stockpile.is_empty());
        assert_eq!(c.lines[1].remaining, Some(0));
        assert_eq!(c.lines[1].partial_ic, 0.0);
        assert!(c.allocations(5, &rules).iter().all(|a| a.assigned == 0));
        c.tick_with_models(5, &rules, &BTreeMap::from([("rifle_1".into(), 1.0)]));
        assert_eq!(c.model_stockpile["rifle_1"], 3);
    }
}

#[cfg(test)]
mod material_allocation_tests {
    use super::*;
    #[test]
    fn shortage_is_prioritized_per_factory_and_by_line_not_uniformly() {
        let rules = ProductionRules {
            resource_lack_penalty: 0.05,
            ..Default::default()
        };
        let mut c = CountryProduction::default();
        let top = c.create_model("steel_model", Equipment::InfantryKit, 2, &rules);
        let bottom = c.create_model("steel_model", Equipment::InfantryKit, 2, &rules);
        let costs = BTreeMap::from([("steel_model".into(), 1.0)]);
        let inputs =
            BTreeMap::from([("steel_model".into(), BTreeMap::from([("steel".into(), 2)]))]);
        let mut pool = BTreeMap::from([("steel".into(), 5)]);
        c.tick_with_resource_pool(4, &rules, &costs, &inputs, &mut pool);
        assert_eq!(pool["steel"], 0);
        assert_eq!(c.last_day_resource_factors[&top], 1.0);
        assert!((c.last_day_resource_factors[&bottom] - 0.925).abs() < 1e-10);
        assert!(c.lines[0].last_day_ic > c.lines[1].last_day_ic);
    }
    #[test]
    fn materials_are_daily_flows_without_persisted_stocks() {
        let rules = ProductionRules::default();
        let mut c = CountryProduction::default();
        let id = c.create_model("test", Equipment::InfantryKit, 1, &rules);
        let costs = BTreeMap::from([("test".into(), 1.0)]);
        let inputs = BTreeMap::from([("test".into(), BTreeMap::from([("rubber".into(), 1)]))]);
        let mut pool = BTreeMap::from([("rubber".into(), 0)]);
        c.tick_with_resource_pool(1, &rules, &costs, &inputs, &mut pool);
        assert!((c.last_day_resource_factors[&id] - 0.95).abs() < 1e-9);
        pool.insert("rubber".into(), 1);
        c.tick_with_resource_pool(1, &rules, &costs, &inputs, &mut pool);
        assert_eq!(c.last_day_resource_factors[&id], 1.0);
        assert_eq!(pool["rubber"], 0);
    }
}
