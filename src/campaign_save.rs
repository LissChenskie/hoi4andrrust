//! One atomic campaign snapshot: resources, clock, research and military orders
//! are restored together. Static game/map data must match before any mutation.
use crate::{research::ResearchCatalogue, session::GameSession};
use serde::{Deserialize, Serialize};
use std::{
    hash::{Hash, Hasher},
    io::{BufReader, BufWriter, Write},
    path::Path,
};
#[derive(Serialize)]
struct Save<'a> {
    schema: u32,
    map: u64,
    research: &'a str,
    military: u64,
    session: &'a GameSession,
}
#[derive(Deserialize)]
struct Load {
    schema: u32,
    map: u64,
    research: String,
    military: u64,
    session: GameSession,
}
fn military_fingerprint(w: &crate::warfare::Warfare) -> Result<u64, String> {
    let db = &w.catalogue;
    let mut abilities = w.abilities.definitions.clone();
    for a in abilities.values_mut() {
        a.source.clear();
    }
    let mut units = db.units.clone();
    for u in units.values_mut() {
        u.source.clear();
    }
    let mut equipment = db.equipment.clone();
    for e in equipment.values_mut() {
        e.source.clear();
    }
    let mut rules = db.rules.clone();
    rules.provenance.clear();
    rules.diagnostics.clear();
    let bytes = serde_json::to_vec(&(
        db.source_version.as_ref(),
        db.source_checksum.as_ref(),
        rules,
        units,
        equipment,
        &db.equipment_resources,
        &db.technologies,
        &db.terrains,
        &db.weather,
        &db.tactics,
        &db.literal_defines,
        &db.literal_arrays,
        &w.command.rules,
        abilities,
        &w.abilities.hq_rules,
    ))
    .map_err(|e| e.to_string())?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    Ok(h.finish())
}
impl GameSession {
    pub fn save_game(&mut self, path: &Path, cat: &ResearchCatalogue) -> Result<(), String> {
        crate::construction::initialize_builders(&self.world, &mut self.construction_queues);
        self.military.clean_references();
        let data = Save {
            schema: 1,
            map: self.world.geography.snapshot_fingerprint(),
            research: &cat.fingerprint,
            military: military_fingerprint(&self.military)?,
            session: self,
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let temp = path.with_extension("json.tmp");
        let mut out = BufWriter::new(std::fs::File::create(&temp).map_err(|e| e.to_string())?);
        serde_json::to_writer(&mut out, &data).map_err(|e| e.to_string())?;
        out.flush().map_err(|e| e.to_string())?;
        out.get_ref().sync_all().map_err(|e| e.to_string())?;
        drop(out);
        // Unix atomically replaces; Windows needs the existing file moved first.
        if let Err(first) = std::fs::rename(&temp, path) {
            if !path.is_file() {
                return Err(first.to_string());
            }
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|e| e.to_string())?
                .as_nanos();
            let backup = path.with_extension(format!("{nonce}.previous"));
            std::fs::rename(path, &backup).map_err(|e| e.to_string())?;
            if let Err(e) = std::fs::rename(&temp, path) {
                let _ = std::fs::rename(&backup, path);
                return Err(e.to_string());
            }
            let _ = std::fs::remove_file(backup);
        }
        Ok(())
    }
    pub fn restore_game(&mut self, path: &Path, cat: &ResearchCatalogue) -> Result<(), String> {
        if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > 128 * 1024 * 1024 {
            return Err("Сохранение превышает 128 MiB".into());
        }
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut data: Load =
            serde_json::from_reader(BufReader::new(file)).map_err(|e| e.to_string())?;
        if data.schema != 1
            || data.map != self.world.geography.snapshot_fingerprint()
            || !cat.matches_fingerprint(&data.research)
            || data.military != military_fingerprint(&self.military)?
        {
            return Err(
                "Сохранение относится к другой карте, версии или набору игровых определений".into(),
            );
        }
        let s = &mut data.session;
        s.campaign.validate(&s.world, s.clock.elapsed_hours)?;
        for c in s.research.countries.values() {
            c.context.validate_politics()?;
        }
        if s.clock.hour >= 24 || !s.clock.date.is_valid() {
            return Err("Повреждён игровой календарь".into());
        }
        if s.world.provinces.keys().ne(self.world.provinces.keys())
            || s.world.states.keys().ne(self.world.states.keys())
        {
            return Err("Несовместимый набор провинций/штатов".into());
        }
        crate::construction::initialize_builders(&s.world, &mut s.construction_queues);
        s.military.clean_references();
        s.military.validate_references(&s.world)?;
        s.peace.validate(&s.world)?;
        for (id, state) in &s.world.states {
            if state.province_ids != self.world.states[id].province_ids {
                return Err("Изменена география штатов".into());
            }
        }
        // All validation is complete; move the immutable shared data only now.
        s.military.catalogue = self.military.catalogue.clone();
        // Old snapshots have no support state. Migrate once from the already
        // loaded campaign data; new saves retain their consumed resources.
        if !s.military.logistics.enabled && self.military.logistics.enabled {
            s.military.logistics = self.military.logistics.clone();
        }
        if !s.military.air.enabled && self.military.air.enabled {
            s.military.air = self.military.air.clone();
        }
        for (tag, country) in &mut s.military.logistics.countries {
            if country.fuel_capacity_base.is_none() {
                // Legacy totals may already include captured or lost silos.
                // Recover the fixed term from the version-matched source profile,
                // never reinterpret the old total as a second permanent bonus.
                country.fuel_capacity_base = Some(
                    self.military
                        .logistics
                        .countries
                        .get(tag)
                        .map(|c| c.fuel_capacity_base.unwrap_or(c.fuel_capacity))
                        .unwrap_or(s.military.logistics.rules.base_fuel_capacity)
                        .max(s.military.logistics.rules.base_fuel_capacity),
                );
            }
        }
        for (tag, army) in &mut s.military.countries {
            if army.idea_modifiers.is_empty() {
                if let Some(source) = self.military.countries.get(tag) {
                    army.idea_modifiers = source.idea_modifiers.clone();
                }
            }
        }
        s.military.refresh_division_equipment();
        s.world.geography = std::mem::take(&mut self.world.geography);
        let result = s
            .military
            .logistics
            .validate(&s.world)
            .and_then(|_| s.military.air.validate(&s.world, &s.military));
        if let Err(e) = result {
            self.world.geography = std::mem::take(&mut s.world.geography);
            return Err(e);
        }
        s.military.air.reindex();
        s.military.command.data = self.military.command.data.clone();
        s.military.fronts.rebuild_after_restore(&s.world);
        let mut plans = std::mem::take(&mut s.military.plans);
        plans.rebuild_after_restore(&s.military, &s.world);
        s.military.plans = plans;
        s.clock.paused = true;
        *self = data.session;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        command::{Commander, Rank},
        military_model::{
            BattalionSlot, CountryArmy, EquipmentDefinition,
            tests::{division, template},
        },
        operations::{Activation, OrderType},
        production::ProductionState,
    };
    use std::{collections::BTreeMap, sync::Arc};
    fn file(label: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "hoi4-campaign-{label}-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }
    fn configured() -> GameSession {
        let (world, mut w, _, _) = crate::operations::tests::configured(OrderType::Offensive);
        w.next_division_id = 13;
        for tag in ["A", "B"] {
            w.countries.insert(
                tag.into(),
                CountryArmy {
                    templates: BTreeMap::from([("test".into(), template())]).into(),
                    manpower_pool: 10000,
                    army_xp: 100.0,
                    ..Default::default()
                },
            );
        }
        let mut s = GameSession::new(world);
        s.military = w;
        s.player_country = Some("A".into());
        s
    }
    fn tick(s: &mut GameSession) {
        s.clock.elapsed_hours += 1;
        s.clock.hour = (s.clock.elapsed_hours % 24) as u8;
        s.military.tick_hour(
            &mut s.world,
            s.clock.date,
            s.clock.hour,
            s.clock.elapsed_hours,
            Some("A"),
        );
    }
    #[test]
    fn source_matched_legacy_research_digest_restores_without_reapplying_starting_resources() {
        let mut s = configured();
        s.production
            .country_mut("A")
            .model_stockpile
            .insert("fixture".into(), 19);
        let mut old = ResearchCatalogue::default();
        old.fingerprint = "same-data-before-law-index".into();
        let path = file("legacy-research-digest");
        s.save_game(&path, &old).unwrap();
        let mut current = ResearchCatalogue::default();
        current.fingerprint = "same-data-with-law-index".into();
        current.compatible_fingerprints.insert(old.fingerprint);
        s.restore_game(&path, &current).unwrap();
        assert_eq!(
            s.production.country("A").unwrap().model_stockpile["fixture"],
            19
        );
        current.compatible_fingerprints.clear();
        assert!(s.restore_game(&path, &current).is_err());
        assert_eq!(
            s.production.country("A").unwrap().model_stockpile["fixture"],
            19
        );
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn legacy_fuel_capacity_recovers_fixed_term_from_source_instead_of_counting_silos_twice() {
        let mut original = configured();
        original
            .world
            .states
            .get_mut(&1)
            .unwrap()
            .economy
            .fuel_silos = 1;
        original.military.logistics.enabled = true;
        original.military.logistics.rules.base_fuel_capacity = 1000.;
        original.military.logistics.rules.silo_fuel_capacity = 1000.;
        original.military.logistics.countries.insert(
            "A".into(),
            crate::logistics::CountryLogistics {
                capital: Some(1),
                fuel_capacity: 2000.,
                fuel_capacity_base: Some(1000.),
                ..Default::default()
            },
        );
        let cat = ResearchCatalogue::default();
        let path = file("legacy-fuel");
        original.save_game(&path, &cat).unwrap();
        let mut json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        json["session"]["military"]["logistics"]["countries"]["A"]
            .as_object_mut()
            .unwrap()
            .remove("fuel_capacity_base");
        std::fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
        original.restore_game(&path, &cat).unwrap();
        assert_eq!(
            original.military.logistics.countries["A"].fuel_capacity_base,
            Some(1000.)
        );
        tick(&mut original);
        assert_eq!(
            original.military.logistics.countries["A"].fuel_capacity,
            2000.
        );
        for province in original.world.states[&1].province_ids.clone() {
            original.world.set_province_controller(province, Some("B"));
        }
        tick(&mut original);
        assert_eq!(
            original.military.logistics.countries["A"].fuel_capacity,
            1000.
        );
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn restore_reattaches_source_definitions_without_resetting_commander_xp() {
        let mut s = configured();
        s.military.command.data.import_characters("test.txt", "characters={g={name=GENERAL_NAME corps_commander={skill=1 attack_skill=1 defense_skill=1 planning_skill=1 logistics_skill=1}}}");
        s.military.command.commanders.insert(
            "g".into(),
            Commander {
                id: "g".into(),
                country: "A".into(),
                name: "General".into(),
                rank: Rank::General,
                skill: 1,
                attack: 1,
                defense: 1,
                planning: 1,
                logistics: 1,
                experience: 17.0,
                traits: Default::default(),
                source: "test.txt".into(),
            },
        );
        let cat = ResearchCatalogue::default();
        let path = file("command-source");
        s.save_game(&path, &cat).unwrap();
        let saved: serde_json::Value =
            serde_json::from_reader(std::fs::File::open(&path).unwrap()).unwrap();
        assert!(
            saved["session"]["military"]["command"]
                .get("data")
                .is_none()
        );
        s.military
            .command
            .commanders
            .get_mut("g")
            .unwrap()
            .experience = 999.0;
        s.military.command.data.import_localization(
            "latest.yml",
            "l_english:\n GENERAL_NAME:0 \"Current translation\"\n",
        );
        s.restore_game(&path, &cat).unwrap();
        assert_eq!(s.military.command.commanders["g"].experience, 17.0);
        assert_eq!(
            s.military.command.data.characters["g"].name_key,
            "GENERAL_NAME"
        );
        assert_eq!(
            crate::army_projection::commander(&s.military, "g", "english")
                .unwrap()
                .name,
            "Current translation"
        );
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn occupied_industry_and_starting_production_survive_load_and_legacy_defaults() {
        let mut s = configured();
        let cat = ResearchCatalogue::default();
        let path = file("starting-economy");
        s.world
            .geography
            .provinces
            .get_mut(&9)
            .unwrap()
            .victory_points = 20.0;
        s.world.set_province_controller(9, Some("A"));
        assert_eq!(s.world.state_controller(2), Some("A"));
        s.construction_queues.entry(2).or_default().push_back(
            crate::construction::ConstructionProject {
                builder: None,
                building: crate::construction::BuildingType::MilitaryFactory,
                progress: 17.0,
                cost: 100.0,
            },
        );
        let p = s.production.country_mut("A");
        p.starting_data_applied = true;
        p.model_stockpile.insert("fixture_model".into(), 19);
        p.create_model(
            "fixture_model",
            crate::production::Equipment::InfantryKit,
            2,
            &Default::default(),
        );
        p.lines[0].partial_ic = 0.25;
        p.lines[0].remaining = Some(3);
        s.save_game(&path, &cat).unwrap();
        let mut restored = configured();
        restored
            .world
            .geography
            .provinces
            .get_mut(&9)
            .unwrap()
            .victory_points = 20.0;
        restored.restore_game(&path, &cat).unwrap();
        assert_eq!(restored.world.state_controller(2), Some("A"));
        assert_eq!(restored.world.states[&2].owner.as_deref(), Some("B"));
        assert_eq!(
            restored.construction_queues[&2][0].builder.as_deref(),
            Some("B")
        );
        assert_eq!(restored.construction_queues[&2][0].progress, 17.0);
        assert!(
            restored
                .production
                .country("A")
                .unwrap()
                .starting_data_applied
        );
        assert_eq!(
            restored.production.country("A").unwrap().lines[0].remaining,
            Some(3)
        );
        assert_eq!(
            restored.production.country("A").unwrap().model_stockpile["fixture_model"],
            19
        );
        let mut raw: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        raw["session"]["construction_queues"]["2"][0]
            .as_object_mut()
            .unwrap()
            .remove("builder");
        let country = raw["session"]["production"]["by_country"]["A"]
            .as_object_mut()
            .unwrap();
        country.remove("starting_data_applied");
        for line in country.get_mut("lines").unwrap().as_array_mut().unwrap() {
            for field in ["remaining", "starting", "blocked_reason"] {
                line.as_object_mut().unwrap().remove(field);
            }
        }
        std::fs::write(&path, serde_json::to_vec(&raw).unwrap()).unwrap();
        restored.restore_game(&path, &cat).unwrap();
        assert!(
            !restored
                .production
                .country("A")
                .unwrap()
                .starting_data_applied
        );
        assert_eq!(
            restored.production.country("A").unwrap().model_stockpile["fixture_model"],
            19
        );
        assert_eq!(
            restored.construction_queues[&2][0].builder.as_deref(),
            Some("B")
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn full_chain_refit_front_battle_capture_and_save_replay() {
        let mut s = configured();
        let cat = ResearchCatalogue::default();
        let db = Arc::make_mut(&mut s.military.catalogue);
        let u = db.units.get_mut("infantry").unwrap();
        u.need.insert("rifles".into(), 100.0);
        u.stats.insert("soft_attack".into(), 0.0);
        let mut artillery = u.clone();
        artillery.id = "artillery".into();
        artillery.need = BTreeMap::from([("guns".into(), 12.0)]);
        artillery.stats.insert("combat_width".into(), 3.0);
        artillery.stats.insert("manpower".into(), 500.0);
        db.units.insert("artillery".into(), artillery);
        for (id, archetype, attack) in [("rifle", "rifles", 10.0), ("gun", "guns", 30.0)] {
            db.equipment.insert(
                id.into(),
                EquipmentDefinition {
                    id: id.into(),
                    archetype: archetype.into(),
                    year: 1936,
                    active: true,
                    buildable: true,
                    stats: BTreeMap::from([("soft_attack".into(), attack)]),
                    cost: 1.0,
                    modular: false,
                    source: "authored integration fixture".into(),
                },
            );
        }
        s.production.country_mut("A").model_stockpile =
            BTreeMap::from([("rifle".into(), 1200), ("gun".into(), 144)]);
        let mut t = template();
        t.line.push(BattalionSlot {
            unit: "artillery".into(),
            column: 1,
            row: 0,
        });
        s.military.save_template("A", Some("test"), t).unwrap();
        assert_eq!(s.military.countries["A"].army_xp, 95.0);
        assert_eq!(
            s.production.country("A").unwrap().model_stockpile["gun"],
            144
        );
        s.military.replenish(&mut s.production);
        assert_eq!(s.production.country("A").unwrap().model_stockpile["gun"], 0);
        assert_eq!(s.military.divisions[&1].derived.stats.width, 5.0);
        assert_eq!(s.military.divisions[&1].equipment["gun"], 12);
        let a = *s.military.command.armies.keys().next().unwrap();
        s.military.command.commanders.insert(
            "g".into(),
            Commander {
                id: "g".into(),
                country: "A".into(),
                name: "QA General".into(),
                rank: Rank::General,
                skill: 1,
                attack: 1,
                defense: 1,
                planning: 1,
                logistics: 1,
                experience: 0.0,
                traits: Default::default(),
                source: "authored fixture".into(),
            },
        );
        s.military.command.set_general("A", a, Some("g")).unwrap();
        for _ in 0..24 {
            tick(&mut s);
        }
        assert!(s.military.divisions.values().any(|d| d.planning > 0.0));
        let mut enemy = division(13, "B", 9);
        enemy.organization = 0.01;
        enemy.derived.stats.soft_attack = 0.0;
        enemy.derived.stats.defense = 0.0;
        s.military.divisions.insert(13, enemy);
        s.military.next_division_id = 14;
        let plan = *s.military.plans.plans.keys().next().unwrap();
        s.military.plans.activate("A", plan, true).unwrap();
        for _ in 0..24 {
            tick(&mut s);
            if !s.military.battles.is_empty() {
                break;
            }
        }
        assert!(!s.military.battles.is_empty());
        let path = file("replay");
        s.save_game(&path, &cat).unwrap();
        for _ in 0..96 {
            tick(&mut s);
        }
        let expected = serde_json::to_value(&s.military).unwrap();
        let control = s.world.provinces.clone();
        assert!(
            s.military
                .battles
                .values()
                .any(|b| b.outcome == Some(crate::land_combat::BattleOutcome::AttackerWon))
        );
        assert_eq!(
            s.military.plans.plans[&plan].activation,
            Activation::Completed
        );
        assert!(s.world.control_revision > 0);
        s.restore_game(&path, &cat).unwrap();
        assert!(s.clock.paused);
        for _ in 0..96 {
            tick(&mut s);
        }
        assert_eq!(s.world.provinces, control);
        assert_eq!(serde_json::to_value(&s.military).unwrap(), expected);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn incompatible_or_corrupt_save_never_partially_replaces_campaign() {
        let mut s = configured();
        let cat = ResearchCatalogue::default();
        let path = file("reject");
        s.save_game(&path, &cat).unwrap();
        let mut changed = cat.clone();
        changed.fingerprint = "different registry".into();
        assert!(s.restore_game(&path, &changed).is_err());
        assert_eq!(s.military.divisions.len(), 12);
        let mut json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        json["session"]["military"]["divisions"]["1"]["province"] = 999.into();
        std::fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
        assert!(s.restore_game(&path, &cat).is_err());
        assert_eq!(s.military.divisions[&1].province, 1);
        assert_eq!(s.world.geography.width, 8);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn encirclement_has_no_impossible_retreat_or_teleport() {
        let mut world = crate::warfare::tests::world();
        let mut w = crate::warfare::Warfare::new(crate::military_model::tests::catalogue());
        Arc::make_mut(&mut w.catalogue).rules.pixels_to_km = Some(1.0);
        w.ai_enabled = false;
        let mut a = division(1, "A", 1);
        a.derived.stats.soft_attack = 10000.0;
        let mut b = division(2, "B", 2);
        b.organization = 0.0001;
        w.divisions.insert(1, a);
        w.divisions.insert(2, b);
        world.set_province_controller(3, Some("A"));
        w.declare_war("A", "B", &world).unwrap();
        w.attack("A", &[1], 2, &world).unwrap();
        for h in 1..=30 {
            w.tick_hour(&mut world, crate::game::GameDate::START, 12, h, Some("A"));
        }
        assert!(w.divisions[&2].destroyed);
        assert_eq!(w.divisions[&2].manpower, 0);
        assert_eq!(world.controller_of_province(2), Some("A"));
    }
    #[test]
    fn snapshot_restores_economy_research_and_resources_together() {
        let mut s = configured();
        let cat = ResearchCatalogue::default();
        let path = file("economy");
        s.production
            .country_mut("A")
            .model_stockpile
            .insert("test equipment".into(), 47);
        s.world
            .states
            .get_mut(&1)
            .unwrap()
            .economy
            .military_factories = 6;
        s.research
            .country_mut("A", 2, &Default::default())
            .researched
            .insert("test tech".into());
        s.save_game(&path, &cat).unwrap();
        s.production = ProductionState::default();
        s.world
            .states
            .get_mut(&1)
            .unwrap()
            .economy
            .military_factories = 0;
        s.research = Default::default();
        s.restore_game(&path, &cat).unwrap();
        assert_eq!(s.world.states[&1].economy.military_factories, 6);
        assert_eq!(
            s.production.country("A").unwrap().model_stockpile["test equipment"],
            47
        );
        assert!(
            s.research
                .country("A")
                .unwrap()
                .researched
                .contains("test tech")
        );
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn preparation_and_temporary_manual_control_survive_campaign_load() {
        let mut s = configured();
        Arc::make_mut(&mut s.military.catalogue)
            .units
            .get_mut("infantry")
            .unwrap()
            .stats
            .insert("training_time".into(), 2.0);
        let job = s
            .military
            .queue_recruitment("A", "test", 1, &s.world, &mut s.production)
            .unwrap();
        s.military
            .issue_move("A", &[1], 2, &s.world, false, false)
            .unwrap();
        let before = s.military.countries["A"].manpower_pool;
        let path = file("queue-and-manual");
        let cat = ResearchCatalogue::default();
        s.save_game(&path, &cat).unwrap();
        s.military
            .cancel_recruitment("A", job, &mut s.production)
            .unwrap();
        s.military.fronts.manual_return.clear();
        s.restore_game(&path, &cat).unwrap();
        assert_eq!(s.military.countries["A"].manpower_pool, before);
        assert!(s.military.recruitment.contains_key(&job));
        assert!(s.military.fronts.manual_return.contains(&1));
        for _ in 0..50 {
            tick(&mut s);
        }
        assert!(s.military.recruitment.is_empty());
        assert_eq!(s.military.divisions.len(), 13);
        std::fs::remove_file(path).unwrap();
    }
}
