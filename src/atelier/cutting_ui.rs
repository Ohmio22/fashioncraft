//! A piece's cutting data in the inspector: how many to cut as drawn and mirrored, the
//! boundary it is cut on the fold along, its cutting category and notes for the cutter.
//! Typing stays in a draft until the field is left, so one change is one command and one
//! undo step. Cutting data is draft data: it never changes rest geometry or the drape.
use super::*;
use fashioncraft::{
    authoring::Command,
    garment::template::{CutInfo, Panel},
};

/// The notes as typed, one per line, without empty lines or trailing spaces.
fn notes_from_text(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim_end)
        .filter(|line| !line.trim().is_empty())
        .map(String::from)
        .collect()
}

/// The section title's summary: `1 + 1`, with the fold when there is one.
fn summary(cutting: &CutInfo, fold: &str) -> String {
    let mut text = format!("{} + {}", cutting.right, cutting.left);
    if cutting.fold_edge.is_some() {
        text.push_str(&format!(" · {fold}"));
    }
    text
}

impl Atelier {
    pub(super) fn piece_cutting(&mut self, ui: &mut egui::Ui, panel: &Panel) {
        let ui_lang = self.prefs.language;
        let t = |text| i18n::tr(ui_lang, text);
        let draft_id = ui.make_persistent_id(("piece-cutting-draft", &panel.id));
        let (mut cutting, mut notes) = ui
            .data(|d| d.get_temp::<(CutInfo, String)>(draft_id))
            .unwrap_or_else(|| (panel.cutting.clone(), panel.cutting.notes.join("\n")));
        // Whether a field is being edited (keep the draft) or one was just left (commit).
        let mut active = false;
        let mut track = |r: &egui::Response| active |= r.has_focus() || r.dragged();
        let title = format!(
            "{} ({})",
            t("Cutting"),
            summary(&panel.cutting, t("on the fold"))
        );
        egui::CollapsingHeader::new(super::workspace::section(title))
            .id_salt("piece_cutting")
            .show(ui, |ui| {
                super::workspace::prop_row_help(
                    ui,
                    t("Cut"),
                    t("How many to cut as drawn, and how many mirrored (the other half of a left/right pair)"),
                    |ui| {
                        let r = ui.add(
                            egui::DragValue::new(&mut cutting.right)
                                .range(0..=CutInfo::MAX_COUNT)
                                .speed(0.05),
                        );
                        track(&r);
                        ui.label(t("as drawn"));
                        let r = ui.add(
                            egui::DragValue::new(&mut cutting.left)
                                .range(0..=CutInfo::MAX_COUNT)
                                .speed(0.05),
                        );
                        track(&r);
                        ui.label(t("mirrored"));
                    },
                );
                let none = t("Not on the fold");
                super::workspace::prop_row_help(
                    ui,
                    t("On the fold"),
                    t("The straight boundary the piece is laid on the fold along; the DXF export writes it as the mirror line. The piece stays drawn as a half."),
                    |ui| {
                        let candidates = panel.fold_candidates();
                        let shown = match &cutting.fold_edge {
                            None => none.to_string(),
                            Some(edge) if candidates.contains(edge) => edge.clone(),
                            Some(edge) => format!("{edge} ({})", t("missing")),
                        };
                        egui::ComboBox::from_id_salt(("piece-cutting-fold", &panel.id))
                            .selected_text(shown)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut cutting.fold_edge, None, none);
                                for edge in candidates {
                                    let label = edge.clone();
                                    ui.selectable_value(&mut cutting.fold_edge, Some(edge), label);
                                }
                            });
                    },
                );
                super::workspace::prop_row_help(
                    ui,
                    t("Category"),
                    t("What the piece is cut from in the cutting room: shell, lining, interfacing…"),
                    |ui| {
                        let r = ui.add(
                            egui::TextEdit::singleline(&mut cutting.category)
                                .char_limit(CutInfo::MAX_CATEGORY)
                                .desired_width(140.),
                        );
                        track(&r);
                    },
                );
                ui.label(t("Notes for the cutter"));
                let r = ui.add(
                    egui::TextEdit::multiline(&mut notes)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY),
                );
                track(&r);
                ui.small(t("Cutting data never changes the drape. The DXF-AAMA/ASTM export and the 1:1 print use it."));
            });
        cutting.notes = notes_from_text(&notes);
        if active {
            ui.data_mut(|d| d.insert_temp(draft_id, (cutting, notes)));
            return;
        }
        ui.data_mut(|d| d.remove::<(CutInfo, String)>(draft_id));
        if cutting != panel.cutting {
            self.edit(Command::SetPanelCutting {
                panel: panel.id.clone(),
                cutting,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_are_the_lines_typed_without_blank_ones() {
        assert_eq!(
            notes_from_text("Nap up  \n\n  \nWash cold"),
            vec!["Nap up".to_string(), "Wash cold".to_string()]
        );
        assert!(notes_from_text("\n \n").is_empty());
    }

    #[test]
    fn the_summary_counts_pieces_and_names_the_fold() {
        let mut cutting = CutInfo::default();
        assert_eq!(summary(&cutting, "on the fold"), "1 + 0");
        cutting.left = 1;
        cutting.fold_edge = Some("centre".into());
        assert_eq!(summary(&cutting, "on the fold"), "1 + 1 · on the fold");
    }
}
