//! Help › Keyboard shortcuts: every command that has keys, under its menu and in menu order,
//! with the keys of the keyboard map chosen in Settings, and a search field.
use super::commands::CommandId;
use super::menus::{Item, MENUS};
use super::*;

const OPEN: &str = "shortcuts.open";
const QUERY: &str = "shortcuts.query";

/// Opens the shortcuts window.
pub(super) fn open(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(OPEN), true));
}

/// One row of the sheet: the menu, the command's name (after its submenu's, if any) and its
/// keys, in the interface language.
pub(super) struct Row {
    pub menu: &'static str,
    pub label: String,
    pub keys: String,
}

/// Every command of `items` with keys, depth first, once each; `path` holds the names of the
/// submenus it is in, so "Project…" reads "Save as › Project…".
fn walk(items: &[Item], menu: &'static str, path: &str, sheet: &mut Sheet) {
    for item in items {
        match *item {
            Item::Run(label, id) => {
                let k = (sheet.keys)(id);
                if !k.is_empty() && !sheet.seen.contains(&id) {
                    sheet.seen.push(id);
                    let name = i18n::tr(sheet.language, label);
                    sheet.rows.push(Row {
                        menu,
                        label: if path.is_empty() {
                            name.to_owned()
                        } else {
                            format!("{path} › {name}")
                        },
                        keys: k,
                    });
                }
            }
            Item::Sub(sub, inner) => {
                let name = i18n::tr(sheet.language, sub);
                let inner_path = if path.is_empty() {
                    name.to_owned()
                } else {
                    format!("{path} › {name}")
                };
                walk(inner, menu, &inner_path, sheet);
            }
            Item::Custom(_) | Item::Separator => {}
        }
    }
}

/// The rows being gathered and how to read a command's keys.
struct Sheet<'a> {
    keys: &'a dyn Fn(CommandId) -> String,
    language: i18n::Language,
    seen: Vec<CommandId>,
    rows: Vec<Row>,
}

impl Atelier {
    /// The sheet's rows: the menus' commands with keys, in menu order, then the commands with
    /// keys that no menu lists (the tools of the tool rows), under "Tools".
    pub(super) fn shortcut_rows(&self) -> Vec<Row> {
        let keys = |id: CommandId| self.tool_keys(id);
        let mut sheet = Sheet {
            keys: &keys,
            language: self.prefs.language,
            seen: vec![],
            rows: vec![],
        };
        for (menu, items) in MENUS {
            walk(items, menu, "", &mut sheet);
        }
        for d in commands::REGISTRY {
            let k = keys(d.id);
            if !k.is_empty() && !sheet.seen.contains(&d.id) {
                sheet.seen.push(d.id);
                sheet.rows.push(Row {
                    menu: "Tools",
                    label: i18n::tr(self.prefs.language, d.label).to_owned(),
                    keys: k,
                });
            }
        }
        sheet.rows
    }

    pub(super) fn shortcuts_window(&mut self, ctx: &egui::Context) {
        let id = egui::Id::new(OPEN);
        let mut open = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        if !open {
            return;
        }
        let language = self.prefs.language;
        let query_id = egui::Id::new(QUERY);
        let mut query: String = ctx.data(|d| d.get_temp(query_id)).unwrap_or_default();
        let rows = self.shortcut_rows();
        egui::Window::new(i18n::tr(language, "Keyboard shortcuts"))
            .open(&mut open)
            .default_size([420., 520.])
            .show(ctx, |ui| {
                ui.small(i18n::tr(
                    language,
                    "The keys of the keyboard map chosen in Settings › Keyboard map. A tool shows \
                     its keys when you hover it, too.",
                ));
                ui.add(
                    egui::TextEdit::singleline(&mut query)
                        .hint_text(i18n::tr(language, "Search…"))
                        .desired_width(f32::INFINITY),
                );
                ui.separator();
                let q = query.to_lowercase();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let mut current = "";
                    let mut shown = 0;
                    for row in &rows {
                        let menu = i18n::tr(language, row.menu);
                        let label = row.label.as_str();
                        if !q.is_empty()
                            && ![menu, label, row.keys.as_str()]
                                .iter()
                                .any(|s| s.to_lowercase().contains(&q))
                        {
                            continue;
                        }
                        shown += 1;
                        if row.menu != current {
                            ui.add_space(6.);
                            ui.strong(menu);
                            current = row.menu;
                        }
                        ui.horizontal(|ui| {
                            ui.label(label);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.monospace(&row.keys);
                                },
                            );
                        });
                    }
                    if shown == 0 {
                        ui.weak(i18n::tr(language, "No command has those keys or that name"));
                    }
                });
            });
        ctx.data_mut(|d| {
            d.insert_temp(id, open);
            d.insert_temp(query_id, query);
        });
    }
}
