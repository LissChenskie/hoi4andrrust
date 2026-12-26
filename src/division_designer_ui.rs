//! Division designer state shared with the `egui` editor.

use crate::military_model::DivisionTemplate;

#[derive(Debug, Default)]
pub struct DesignerView {
    pub template_index: usize,
    pub draft: Option<DivisionTemplate>,
    pub editing: Option<String>,
    pub name_active: bool,
    pub(crate) new_draft: bool,
    pub(crate) page: usize,
    pub(crate) slot: (usize, usize),
    pub(crate) support: bool,
    pub(crate) regimental: bool,
    pub(crate) picker: bool,
}

pub(crate) fn unique_name(
    w: &crate::warfare::Warfare,
    tag: &str,
    base: &str,
) -> String {
    let army = &w.countries[tag];
    if !army.templates.contains_key(base) {
        return base.into();
    }
    for i in 2..10000 {
        let name = format!("{base} {i}");
        if !army.templates.contains_key(&name) {
            return name;
        }
    }
    format!("{base} {}", army.templates.len() + 1)
}
