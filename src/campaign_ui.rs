//! Campaign HUD, navigation and visible shells for systems not simulated yet.
//! The HUD reads the campaign; placeholder controls never manufacture game state.
use crate::{
    army_ui::ArmyView, construction_ui::ConstructionView, production_ui::ProductionView,
    research_ui::ResearchView,
};
use crate::{
    ui_layout::Layout,
};
use crate::{
    naval_warfare::NavalMission,
};
use vulkan::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Politics,
    Decisions,
    Research,
    Diplomacy,
    Trade,
    Construction,
    Production,
    Recruitment,
    Logistics,
    Agency,
    Officer,
    Focus,
    Army,
    Navy,
    Air,
}
impl Panel {
    pub const NAV: [Self; 12] = [
        Self::Politics,
        Self::Decisions,
        Self::Research,
        Self::Diplomacy,
        Self::Trade,
        Self::Construction,
        Self::Production,
        Self::Recruitment,
        Self::Logistics,
        Self::Agency,
        Self::Officer,
        Self::Focus,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Self::Politics => "Политика",
            Self::Decisions => "События и решения",
            Self::Research => "Исследования",
            Self::Diplomacy => "Дипломатия",
            Self::Trade => "Торговля",
            Self::Construction => "Строительство",
            Self::Production => "Производство",
            Self::Recruitment => "Набор и развёртывание",
            Self::Logistics => "Логистика",
            Self::Agency => "Разведывательное агентство",
            Self::Officer => "Офицерский корпус",
            Self::Focus => "Национальные фокусы",
            Self::Army => "Сухопутные войска",
            Self::Navy => "Военно-морской флот",
            Self::Air => "Военно-воздушные силы",
        }
    }
    pub fn short(self) -> &'static str {
        match self {
            Self::Politics => "ПОЛИТ.",
            Self::Decisions => "РЕШЕНИЯ",
            Self::Research => "НАУКА",
            Self::Diplomacy => "ДИПЛ.",
            Self::Trade => "ТОРГ.",
            Self::Construction => "СТРОЙКА",
            Self::Production => "ВЫПУСК",
            Self::Recruitment => "НАБОР",
            Self::Logistics => "СКЛАД",
            Self::Agency => "РАЗВЕДКА",
            Self::Officer => "КОРПУС",
            Self::Focus => "ФОКУСЫ",
            _ => self.title(),
        }
    }
    pub fn binding(self) -> Option<(KeyCode, bool)> {
        Some(match self {
            Self::Politics => (KeyCode::Q, false),
            Self::Decisions => (KeyCode::Q, true),
            Self::Research => (KeyCode::W, false),
            Self::Diplomacy => (KeyCode::E, false),
            Self::Trade => (KeyCode::R, false),
            Self::Construction => (KeyCode::T, false),
            Self::Production => (KeyCode::Y, false),
            Self::Recruitment => (KeyCode::U, false),
            Self::Logistics => (KeyCode::I, false),
            Self::Agency => (KeyCode::W, true),
            Self::Officer => (KeyCode::E, true),
            Self::Army => (KeyCode::O, false),
            Self::Navy => (KeyCode::P, false),
            Self::Air => (KeyCode::L, false),
            Self::Focus => return None,
        })
    }
    pub fn placeholder(self) -> bool {
        false
    }
}

pub struct Hud {
    pub politics: Option<crate::politics::Display>,
    pub active: Option<Panel>,
    pub diplomacy_country: Option<String>,
    pub outliner: bool,
    pub minimap: bool,
    pub orders_layout: bool,
    pub map_palette: bool,
    pub war_panel_open: bool,
    pub menu: bool,
    pub menu_was_paused: bool,
    pub reload_requested: bool,
    pub save_requested: bool,
    pub load_requested: bool,
    pub detail: Option<String>,
    pub scroll: usize,
    pub outliner_scroll: usize,
    pub army_dock_scroll: usize,
    pub notice: String,
    pub trade_partner_index: usize,
    pub trade_resource_index: usize,
    pub trade_factories: u32,
    pub naval_region_index: usize,
    pub naval_hull_index: usize,
    pub naval_page: u8,
    pub naval_slot_index: usize,
    pub naval_module_index: usize,
    pub naval_design_index: usize,
    pub naval_refit_index: usize,
    pub naval_aircraft_index: usize,
    pub naval_carrier_index: usize,
    pub naval_target_planes: u32,
    pub naval_draft: std::collections::BTreeMap<String, String>,
    pub focus_view: crate::focus_ui::View,
    pub focus_request: Option<crate::focus_ui::Request>,
    pub event_request: Option<(u64, usize)>,
    pub decision_request: Option<String>,
    pub decision_view: crate::campaign_events_ui::View,
}
impl Default for Hud {
    fn default() -> Self {
        Self {
            politics: None,
            active: None,
            diplomacy_country: None,
            outliner: true,
            minimap: true,
            orders_layout: false,
            map_palette: false,
            war_panel_open: false,
            menu: false,
            menu_was_paused: true,
            reload_requested: false,
            save_requested: false,
            load_requested: false,
            detail: None,
            scroll: 0,
            outliner_scroll: 0,
            army_dock_scroll: 0,
            notice: String::new(),
            trade_partner_index: 0,
            trade_resource_index: 0,
            trade_factories: 1,
            naval_region_index: 0,
            naval_hull_index: 0,
            naval_page: 0,
            naval_slot_index: 0,
            naval_module_index: 0,
            naval_design_index: 0,
            naval_refit_index: 0,
            naval_aircraft_index: 0,
            naval_carrier_index: 0,
            naval_target_planes: 10,
            naval_draft: Default::default(),
            focus_view: Default::default(),
            focus_request: None,
            event_request: None,
            decision_request: None,
            decision_view: Default::default(),
        }
    }
}
impl Hud {
    pub fn open(
        &mut self,
        panel: Option<Panel>,
        c: &mut ConstructionView,
        p: &mut ProductionView,
        r: &mut ResearchView,
        a: &mut ArmyView,
    ) {
        self.map_palette = false;
        self.war_panel_open = false;
        c.close();
        p.close();
        r.open = false;
        r.browsing = false;
        a.close();
        a.deployment_pick = false;
        self.active = panel;
        self.scroll = 0;
        self.detail = None;
        match panel {
            Some(Panel::Construction) => c.open = true,
            Some(Panel::Production) => p.open = true,
            Some(Panel::Research) => {
                r.open = true;
                r.browsing = false;
            }
            Some(Panel::Army) => a.open = true,
            Some(Panel::Recruitment) => a.show_recruitment(),
            Some(Panel::Officer) => a.show_command(false),
            Some(Panel::Air) => {
                a.show_command(false);
                a.mobile.page = crate::mobile_army_ui::MobilePage::Logistics;
            }
            _ => {}
        }
    }
    pub fn toggle(
        &mut self,
        panel: Panel,
        c: &mut ConstructionView,
        p: &mut ProductionView,
        r: &mut ResearchView,
        a: &mut ArmyView,
    ) {
        self.open(
            if self.active == Some(panel) {
                None
            } else {
                Some(panel)
            },
            c,
            p,
            r,
            a,
        );
    }
    pub fn reconcile(
        &mut self,
        c: &ConstructionView,
        p: &ProductionView,
        r: &ResearchView,
        a: &ArmyView,
    ) {
        let closed = match self.active {
            Some(Panel::Construction) => !c.open,
            Some(Panel::Production) => !p.open,
            Some(Panel::Research) => !r.open,
            Some(Panel::Army | Panel::Recruitment | Panel::Officer | Panel::Air) => !a.open,
            _ => false,
        };
        if closed {
            self.active = None;
        }
    }
    pub fn minimap_bounds(&self) -> Rect {
        let mut r = Layout::current().minimap();
        if self.orders_layout {
            r.y = crate::battle_plan_ui::toolbar_bounds().y - 42.0 - 8.0 - r.h;
        }
        r
    }
    pub fn regions(&self) -> Vec<Rect> {
        let l = Layout::current();
        let mut out = vec![
            Rect::new(0.0, 0.0, l.width, l.top),
            l.army_dock(),
            l.map_modes(),
        ];
        // Left navigation strip used by the egui shell.
        let nav_y = if l.compact { 70.0 } else { 35.0 * l.scale };
        let nav_w = if l.compact { (l.width - 8.0) / 12.0 } else { 55.0 * l.scale };
        out.push(Rect::new(0.0, nav_y, nav_w, (l.top - nav_y - 4.0).max(20.0)));
        if self.active == Some(Panel::Focus)
            || self.war_panel_open
            || self.menu
            || self.detail.is_some()
            || self.map_palette
        {
            out.push(Rect::new(0.0, 0.0, l.width, l.height));
        } else if self.active.is_some() {
            out.push(l.primary());
        }
        if !l.compact {
            let x = if self.active.is_some() {
                l.primary().right() + 8.0
            } else {
                12.0
            };
            if x + 150.0 < l.outliner().x {
                out.push(Rect::new(x, l.top + 8.0, 83.0, 31.0));
            }
            out.push(Rect::new(l.width - 93.0, l.top + 4.0, 53.0, 29.0));
        }
        if self.outliner && !l.compact {
            out.push(l.outliner());
        }
        out.push(Rect::new(l.width - 33.0, l.top + 5.0, 28.0, 28.0));
        if self.minimap && !l.compact {
            out.push(self.minimap_bounds());
        }
        out
    }
    pub fn blocked(&self, p: Vec2) -> bool {
        self.regions().iter().any(|r| r.contains(p))
    }
}

#[derive(Debug)]
pub enum Action {
    Open(Panel),
    CloseState,
    Select(u64),
    SelectAll,
    SelectArmy(u64, bool),
    AssignArmy(u64),
    ToggleArmy(u64),
    CreateArmy,
    Commander,
    Designer(usize),
    Stop,
    Redeploy,
    MapMode(usize),
    Zoom(f32),
    Fit,
    Menu,
    Resume,
    MainMenu,
    Save,
    Load,
    Reload,
    DeclareWar(String),
    NavalOrder(u64, NavalMission, u32),
    NavalQueueShip(String, u32),
    NavalCancelShip(u64),
    NavalAssignAdmiral(u64, Option<String>),
    NavalSaveDesign(String, String, std::collections::BTreeMap<String, String>),
    NavalQueueDesign(String, u32),
    NavalQueueRefit(u64, usize, String),
    NavalAssignCarrierWing(u64, usize, String, u32),
    NavalSetCarrierStance(u64, crate::naval_carrier::CarrierStance),
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn existing_air_button_opens_real_mission_inspector_and_closes_with_it() {
        let mut hud = Hud::default();
        let mut c = ConstructionView::default();
        let mut p = ProductionView::default();
        let mut r = ResearchView::default();
        let mut a = ArmyView::default();
        hud.open(Some(Panel::Air), &mut c, &mut p, &mut r, &mut a);
        assert!(a.open);
        assert!(!Panel::Air.placeholder());
        assert_eq!(a.mobile.page, crate::mobile_army_ui::MobilePage::Logistics);
        assert_eq!(a.navigation_panel(), Panel::Air);
        a.close();
        hud.reconcile(&c, &p, &r, &a);
        assert!(hud.active.is_none());
    }
    #[test]
    fn hoi_shortcuts_are_unique_and_shift_does_not_open_two_panels() {
        let mut bindings = std::collections::BTreeSet::new();
        for panel in Panel::NAV
            .into_iter()
            .chain([Panel::Army, Panel::Navy, Panel::Air])
        {
            if let Some((key, shift)) = panel.binding() {
                assert!(
                    bindings.insert((key as u32, shift)),
                    "Conflicting shortcut for {panel:?}"
                );
            }
        }
        assert_eq!(Panel::Research.binding(), Some((KeyCode::W, false)));
        assert_eq!(Panel::Construction.binding(), Some((KeyCode::T, false)));
        assert_eq!(Panel::Production.binding(), Some((KeyCode::Y, false)));
        assert_eq!(Panel::Agency.binding(), Some((KeyCode::W, true)));
    }
    #[test]
    fn navigation_has_single_owner_and_placeholders_leave_simulation_untouched() {
        let mut hud = Hud::default();
        let mut c = ConstructionView::default();
        let mut p = ProductionView::default();
        let mut r = ResearchView::default();
        let mut a = ArmyView::default();
        for panel in Panel::NAV {
            hud.open(Some(panel), &mut c, &mut p, &mut r, &mut a);
            assert_eq!(hud.active, Some(panel));
            assert_eq!(c.open, panel == Panel::Construction);
            assert_eq!(p.open, panel == Panel::Production);
            assert_eq!(r.open, panel == Panel::Research);
            assert_eq!(a.open, matches!(panel, Panel::Recruitment | Panel::Officer));
            hud.toggle(panel, &mut c, &mut p, &mut r, &mut a);
            assert!(hud.active.is_none());
            assert!(!c.open && !p.open && !r.open && !a.open);
        }
    }
}
