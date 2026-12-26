//! Cached, paginated decisions/missions shown by the `egui` panel.
use crate::{
    campaign::decisions::DecisionRow,
    research::{ResearchCatalogue, ResearchRules},
    session::GameSession,
};

#[derive(Default)]
pub struct View {
    key: Option<(String, u64, u64)>,
    pub rows: Vec<DecisionRow>,
    pub events: bool,
}

impl View {
    pub fn refresh(&mut self, s: &GameSession, cat: &ResearchCatalogue, rules: &ResearchRules) {
        let Some(t) = s.player_country.as_deref() else {
            self.rows.clear();
            self.key = None;
            return;
        };
        let key = (
            t.to_owned(),
            s.clock.elapsed_hours,
            s.campaign.decisions.revision,
        );
        if self.key.as_ref() == Some(&key) {
            return;
        }
        self.rows = s.decision_rows(t, cat, rules);
        self.key = Some(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        campaign::{Context, CountryPolitics},
        pdx::parse_pdx,
        research_script::DecisionRecord,
    };
    #[test]
    fn cached_rows_refresh_for_same_hour_effects_without_drawing_mutating_campaign() {
        let mut s = GameSession::new(crate::warfare::tests::world());
        s.campaign.countries.insert(
            "A".into(),
            CountryPolitics {
                power: Some(10.),
                ..Default::default()
            },
        );
        s.player_country = Some("A".into());
        let mut cat = ResearchCatalogue::default();
        cat.scripts
            .decision_categories
            .insert("c".into(), DecisionRecord::default());
        cat.scripts.decisions.insert(
            "d".into(),
            DecisionRecord {
                category: "c".into(),
                raw: parse_pdx("cost=3 available={has_country_flag=ready}").unwrap(),
                ..Default::default()
            },
        );
        s.initialize_decisions(&cat, &Default::default());
        let before = serde_json::to_value(&s).unwrap();
        let mut view = View::default();
        view.refresh(&s, &cat, &Default::default());
        assert!(!view.rows[0].selectable);
        view.refresh(&s, &cat, &Default::default());
        assert_eq!(before, serde_json::to_value(&s).unwrap());
        s.campaign_effects(
            &Context::country("A"),
            &parse_pdx("set_country_flag=ready").unwrap(),
            "authored",
            &cat,
            &Default::default(),
        )
        .unwrap();
        view.refresh(&s, &cat, &Default::default());
        assert!(view.rows[0].selectable);
        assert!(view.rows[0].button.contains("3 PP"));
        assert_eq!(s.campaign.countries["A"].power, Some(10.));
    }
}
