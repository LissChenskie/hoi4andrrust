//! Cached imported national-focus graph. Rendering never grants rewards.
use crate::{
    pdx,
    research::{ResearchCatalogue, ResearchRules},
    session::GameSession,
};
use vulkan::prelude::*;
use std::collections::BTreeMap;
#[derive(Debug, Clone)]
pub enum Request {
    Begin(String),
    Cancel,
}
#[derive(Debug, Clone)]
pub(crate) struct Node {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) icon: String,
    pub(crate) position: Vec2,
    pub(crate) reason: Option<String>,
    pub(crate) done: bool,
    pub(crate) active: bool,
    pub(crate) bypassed: bool,
    pub(crate) duration: String,
    pub(crate) reward: String,
}
#[derive(Debug, Clone)]
pub(crate) struct Link {
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) alternative: bool,
    pub(crate) exclusive: bool,
}
#[derive(Debug, Default)]
pub struct View {
    pub(crate) stamp: String,
    pub(crate) tree: String,
    pub(crate) error: Option<String>,
    pub(crate) nodes: Vec<Node>,
    pub(crate) links: Vec<Link>,
    pub selected: Option<String>,
    pub(crate) pan: Vec2,
    pub(crate) zoom: f32,
    pub(crate) centered: bool,
    pub(crate) active_label: String,
    pub(crate) progress: f32,
    pub(crate) cancelable: bool,
    pub(crate) reward_tab: bool,
}
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '§' {
            chars.next();
        } else {
            out.push(ch);
        }
    }
    out
}
fn summary(b: &[pdx::Entry], out: &mut String, depth: usize) {
    if depth > 5 {
        out.push_str("…\n");
        return;
    }
    for e in b {
        if out.len() > 2000 {
            out.push('…');
            break;
        }
        let name = match e.key.as_str() {
            "add_political_power" => "Политическая власть",
            "add_stability" => "Стабильность",
            "add_war_support" => "Поддержка войны",
            "add_manpower" => "Людские ресурсы",
            "add_research_slot" => "Ячейки исследований",
            k => k,
        };
        for _ in 0..depth {
            out.push_str("  ");
        }
        out.push_str(name);
        if let Some(v) = e.atom() {
            out.push_str(": ");
            out.push_str(v);
            out.push('\n');
        } else if let Some(b) = e.block() {
            out.push_str(":\n");
            summary(b, out, depth + 1);
        }
    }
}
/// Rebuild condition/status presentation only when simulation/country/content
/// changes. Coordinates/links and text are retained between rendered frames.
pub fn prepare(
    session: &GameSession,
    cat: &ResearchCatalogue,
    rules: &ResearchRules,
    view: &mut View,
) {
    let Some(tag) = session.player_country.as_deref() else {
        view.error = Some("Выберите страну".into());
        view.stamp.clear();
        return;
    };
    let revision = session.research.country(tag).map_or(0, |c| c.revision);
    let stamp = format!(
        "{tag}:{}:{}:{revision}:{:?}:{:?}:{:?}:{}",
        cat.fingerprint,
        session.clock.elapsed_hours,
        session.campaign.focuses.selected.get(tag),
        session.campaign.focuses.layout_trees.get(tag),
        session.campaign.focuses.active.get(tag),
        session.campaign.focuses.layout_revision
    );
    if view.stamp == stamp {
        return;
    }
    view.stamp = stamp;
    let result = (|| -> Result<(), String> {
        let tree = session.focus_tree(tag, cat, rules)?;
        if !tree.problems.is_empty() {
            return Err(tree.problems.join("; "));
        }
        if view.tree != tree.id {
            view.centered = false;
            view.selected = None;
        }
        view.tree = tree.id.clone();
        let positions = session
            .campaign
            .focuses
            .positions
            .get(tag)
            .ok_or("Разметка дерева не загружена")?;
        view.nodes.clear();
        view.links.clear();
        let c = session
            .research
            .country(tag)
            .ok_or("Country history missing")?;
        let mut indexes = BTreeMap::new();
        for id in &tree.focuses {
            let src = cat
                .scripts
                .sources
                .get(&format!("focus:{id}"))
                .ok_or("Focus source missing")?;
            if session
                .campaign
                .focuses
                .layouts
                .get(tag)
                .and_then(|v| v.get(id))
                == Some(&false)
            {
                continue;
            }
            if let Some(b) = pdx::block(&src.raw, "visible") {
                if !session.campaign_conditions(
                    &crate::campaign::Context::country(tag),
                    b,
                    cat,
                    rules,
                )? {
                    continue;
                }
            }
            let key = pdx::atom(&src.raw, "text").unwrap_or(id);
            let name = plain(
                cat.scripts
                    .localisation
                    .get(key)
                    .map(String::as_str)
                    .unwrap_or(key),
            );
            let description = plain(
                cat.scripts
                    .localisation
                    .get(&format!("{key}_desc"))
                    .map(String::as_str)
                    .unwrap_or("Описание отсутствует в импортированных данных"),
            );
            let mut reward = String::new();
            summary(
                pdx::block(&src.raw, "completion_reward").unwrap_or(&[]),
                &mut reward,
                0,
            );
            let required = pdx::atom(&src.raw, "cost")
                .and_then(|n| n.parse::<f64>().ok())
                .zip(
                    session
                        .military
                        .catalogue
                        .literal_defines
                        .get("NDefines.NFocus.FOCUS_POINT_DAYS"),
                )
                .map(|(a, b)| (a * b).floor());
            let (x, y) = positions[id];
            let mut icon = pdx::atom(&src.raw, "icon")
                .map(str::to_owned)
                .unwrap_or_default();
            if let Some(b) = pdx::block(&src.raw, "icon") {
                for e in b {
                    if e.atom() == Some("yes")
                        || e.block().is_some_and(|b| {
                            session.campaign_conditions(
                                &crate::campaign::Context::country(tag),
                                b,
                                cat,
                                rules,
                            ) == Ok(true)
                        })
                    {
                        icon = e.key.clone();
                        break;
                    }
                }
            }
            indexes.insert(id.clone(), view.nodes.len());
            view.nodes.push(Node {
                id: id.clone(),
                name,
                description,
                icon,
                position: vec2(x * 90., y * 110.),
                reason: if let Some(active) = session
                    .campaign
                    .focuses
                    .active
                    .get(tag)
                    .filter(|a| a.id == *id)
                {
                    active.blocked.clone()
                } else {
                    session.focus_blocked_reason(tag, id, cat, rules).err()
                },
                done: c.context.completed_focuses.contains(id),
                active: session
                    .campaign
                    .focuses
                    .active
                    .get(tag)
                    .is_some_and(|a| a.id == *id),
                bypassed: session
                    .campaign
                    .focuses
                    .bypassed
                    .get(tag)
                    .is_some_and(|b| b.contains(id)),
                duration: required
                    .map(|n| format!("{n:.0} дн."))
                    .unwrap_or_else(|| "Длительность неизвестна".into()),
                reward,
            });
        }
        for (id, &to) in &indexes {
            let raw = &cat.scripts.sources[&format!("focus:{id}")].raw;
            for group in raw
                .iter()
                .filter(|e| e.key == "prerequisite")
                .filter_map(pdx::Entry::block)
            {
                let parents: Vec<_> = group
                    .iter()
                    .filter(|e| e.key == "focus")
                    .filter_map(pdx::Entry::atom)
                    .collect();
                for parent in &parents {
                    if let Some(&from) = indexes.get(*parent) {
                        view.links.push(Link {
                            from,
                            to,
                            alternative: parents.len() > 1,
                            exclusive: false,
                        });
                    }
                }
            }
            for other in hoi4_mobile::focus_data::references(raw, "mutually_exclusive") {
                if let Some(&from) = indexes.get(other) {
                    if from < to {
                        view.links.push(Link {
                            from,
                            to,
                            alternative: false,
                            exclusive: true,
                        });
                    }
                }
            }
        }
        let active = session.campaign.focuses.active.get(tag);
        view.progress = active.map_or(0., |a| (a.progress / a.required) as f32);
        view.active_label = active
            .map(|a| {
                format!(
                    "{} · {:.0}/{:.0} дн.",
                    view.nodes
                        .iter()
                        .find(|n| n.id == a.id)
                        .map(|n| n.name.as_str())
                        .unwrap_or(&a.id),
                    a.progress,
                    a.required
                )
            })
            .unwrap_or_else(|| "Национальный фокус не выбран".into());
        view.cancelable = active.is_some_and(|a| !a.manual_cancel_forbidden);
        if !view.centered {
            let initial = pdx::block(&tree.raw, "initial_show_position");
            let pos = initial
                .and_then(|b| pdx::atom(b, "focus"))
                .and_then(|id| positions.get(id))
                .copied()
                .or_else(|| {
                    initial.map(|b| {
                        (
                            pdx::number(b, "x").unwrap_or(0.) as f32,
                            pdx::number(b, "y").unwrap_or(0.) as f32,
                        )
                    })
                })
                .map(|(x, y)| vec2(x * 90., y * 110.))
                .or_else(|| view.nodes.first().map(|n| n.position))
                .unwrap_or(Vec2::ZERO);
            view.zoom = 0.8;
            view.pan = -pos * view.zoom;
            view.centered = true;
        }
        Ok(())
    })();
    view.error = result.err();
}
pub(crate) fn node_rect(node: &Node, area: Rect, view: &View) -> Rect {
    let center = vec2(area.x + area.w * 0.5, area.y + 72.) + view.pan + node.position * view.zoom;
    Rect::new(
        center.x - 67. * view.zoom,
        center.y - 36. * view.zoom,
        134. * view.zoom,
        92. * view.zoom,
    )
}
pub(crate) fn zoom_at(view: &mut View, area: Rect, point: Vec2, factor: f32) {
    let old = view.zoom;
    let next = (old * factor).clamp(0.35, 1.75);
    let origin = vec2(area.x + area.w * 0.5, area.y + 72.);
    view.pan = point - origin - (point - origin - view.pan) * (next / old);
    view.zoom = next;
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zoom_preserves_world_point_under_finger_and_clamps() {
        let mut v = View {
            zoom: 1.,
            pan: vec2(13., 29.),
            ..Default::default()
        };
        let area = Rect::new(20., 50., 800., 400.);
        let p = vec2(200., 170.);
        let origin = vec2(420., 122.);
        let before = (p - origin - v.pan) / v.zoom;
        zoom_at(&mut v, area, p, 1.5);
        assert!(((p - origin - v.pan) / v.zoom - before).length() < 0.001);
        zoom_at(&mut v, area, p, 100.);
        assert_eq!(v.zoom, 1.75);
        zoom_at(&mut v, area, p, 0.001);
        assert_eq!(v.zoom, 0.35);
        assert_eq!(plain("§GЗелёный§!"), "Зелёный");
    }
    #[test]
    fn prepared_view_uses_persisted_offsets_and_explicit_layout_invalidation() {
        let (mut s, mut cat, rules) = crate::focus::tests::prepared();
        s.player_country = Some("A".into());
        cat.scripts
            .sources
            .get_mut("focus:first")
            .unwrap()
            .raw
            .extend(pdx::parse_pdx("x=2 offset={x=3 trigger={has_country_flag=shift}}").unwrap());
        s.refresh_focus_layout("A", &cat, &rules).unwrap();
        let mut view = View::default();
        prepare(&s, &cat, &rules, &mut view);
        assert!(view.error.is_none(), "{:?}", view.error);
        assert_eq!(
            view.nodes
                .iter()
                .find(|n| n.id == "first")
                .unwrap()
                .position
                .x,
            180.
        );
        let stamp = view.stamp.clone();
        view.pan = vec2(12., 34.);
        prepare(&s, &cat, &rules, &mut view);
        assert_eq!(view.stamp, stamp);
        assert_eq!(view.pan, vec2(12., 34.));
        s.campaign_effects(
            &crate::campaign::Context::country("A"),
            &pdx::parse_pdx("set_country_flag=shift mark_focus_tree_layout_dirty=yes").unwrap(),
            "authored",
            &cat,
            &rules,
        )
        .unwrap();
        s.refresh_focus_layout("A", &cat, &rules).unwrap();
        prepare(&s, &cat, &rules, &mut view);
        assert_eq!(
            view.nodes
                .iter()
                .find(|n| n.id == "first")
                .unwrap()
                .position
                .x,
            450.
        );
        let before = view.stamp.clone();
        s.campaign_effects(
            &crate::campaign::Context::country("A"),
            &pdx::parse_pdx("mark_focus_tree_layout_dirty=yes").unwrap(),
            "authored",
            &cat,
            &rules,
        )
        .unwrap();
        s.refresh_focus_layout("A", &cat, &rules).unwrap();
        prepare(&s, &cat, &rules, &mut view);
        assert_ne!(view.stamp, before);
        s.begin_focus("A", "first", &cat, &rules).unwrap();
        prepare(&s, &cat, &rules, &mut view);
        assert!(view.nodes.iter().find(|n| n.id == "first").unwrap().active);
        assert!(
            view.nodes
                .iter()
                .find(|n| n.id == "second")
                .unwrap()
                .reason
                .is_some()
        );
    }
}
