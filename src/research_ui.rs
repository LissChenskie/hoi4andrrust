//! Original procedural research panel. Displays the imported tech DAG,
//! conditions, multiple parallel slots and day-step ETA without bundling art.
use crate::game::GameDate;
use crate::research::{CountryResearch, ResearchCatalogue, ResearchRules};
use vulkan::prelude::*;

#[derive(Debug, Default)]
pub struct ResearchView {
    pub open: bool,
    pub browsing: bool,
    pub slot_scroll: usize,
    pub tree_pan: Vec2,
    pub tree_zoom: f32,
    pub layout_key: String,
    pub layout: crate::research_layout::TreeLayout,
    pub pinch_last: Option<(f32, Vec2)>,
    pub estimate_key: String,
    pub estimates: Vec<Option<u32>>,
    pub available: std::collections::BTreeSet<String>,
    pub preview_key: String,
    pub preview_days: Option<u32>,
    pub preview_active: Option<crate::research::ActiveResearch>,
    pub last_completion_count: usize,
    pub completion_notice: String,
    pub completion_until: f64,

    pub drag_last: Option<Vec2>,
    pub folder_index: usize,
    pub selected: Option<String>,
    pub scroll_rows: usize,
    pub scroll_columns: usize,
    pub preferred_slot: Option<usize>,
    pub notice: String,
}

pub fn bounds(view: &ResearchView) -> Rect {
    let layout = crate::ui_layout::Layout::current();
    if view.browsing {
        layout.wide()
    } else {
        layout.primary()
    }
}

pub fn is_over_panel(point: Vec2, view: &ResearchView) -> bool {
    view.open && bounds(view).contains(point)
}
pub(crate) fn refresh_estimates(
    view: &mut ResearchView,
    country: &CountryResearch,
    cat: &ResearchCatalogue,
    rules: &ResearchRules,
    date: GameDate,
    tag: &str,
) {
    let key = format!("{tag}:{}:{}", date.display(), country.revision);
    if view.estimate_key != key {
        view.available = cat
            .technologies
            .keys()
            .filter(|id| cat.can_research(id, country).is_ok())
            .cloned()
            .collect();
        view.estimates = (0..country.slots.len())
            .map(|i| country.estimated_days(i, cat, rules, date))
            .collect();
        view.estimate_key = key;
    }
    if country.completed.len() < view.last_completion_count {
        view.last_completion_count = 0;
    }
    if country.completed.len() > view.last_completion_count {
        if let Some(id) = country.completed.last() {
            view.completion_notice = format!(
                "Завершено: {}",
                cat.technologies
                    .get(id)
                    .map_or(id.as_str(), |t| t.name.as_str())
            );
            view.completion_until = get_time() + 8.0;
        }
        view.last_completion_count = country.completed.len();
    }
}
pub(crate) fn effect_summary(t: &crate::research::Technology) -> String {
    use crate::research::TechnologyEffect;
    let mut parts = Vec::new();
    for e in &t.effects {
        parts.push(match e {
            TechnologyEffect::Building { id, level } => {
                format!("Здание {id}: максимальный уровень {level}")
            }
            TechnologyEffect::Unlock { kind, id, limit } => format!(
                "{kind}: {id}{}{}",
                if limit.is_empty() {
                    ""
                } else {
                    " (при выполнении limit)"
                },
                if kind == "enable_equipment_modules" {
                    " · конструктор пока не реализован"
                } else {
                    ""
                }
            ),
            TechnologyEffect::CountryModifier { key, value } => format!(
                "{key}: {value:+.3} · {}",
                crate::research::modifier_consumer(key)
                    .unwrap_or("хранится; потребитель пока отсутствует")
            ),
            TechnologyEffect::ScopedModifier { scope, values } => format!(
                "{scope}: {}",
                values
                    .iter()
                    .map(|(k, v)| format!("{k} {v:+.3}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            TechnologyEffect::Deferred { field, .. } => {
                format!("{field}: сохранён, выполнение пока не поддерживается")
            }
        });
    }
    if !t.on_complete.is_empty() {
        parts.push(format!(
            "Скрипт завершения: {}",
            t.on_complete
                .iter()
                .map(|e| e.key.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if parts.is_empty() {
        "Определение не содержит распознанных эффектов; исходные поля доступны в отчёте".into()
    } else {
        parts.join("\n")
    }
}
