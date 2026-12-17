use crate::model::{EventKind, MacroFile};
use eframe::egui::{self, Color32, RichText};

#[derive(Default)]
pub struct EventListAction {
    pub deleted_index: Option<usize>,
    pub delay_edited: Option<(usize, u64)>,
    pub trim_leading_delay: bool,
    pub clear_all: bool,
}

pub fn show_event_list(
    ui: &mut egui::Ui,
    macro_file: &MacroFile,
    active_index: Option<usize>,
    editable: bool,
) -> EventListAction {
    let mut action = EventListAction::default();

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!(
                "{} events · {:.2}s total",
                macro_file.events.len(),
                macro_file.total_duration_ms() as f64 / 1000.0
            ))
            .weak()
            .small(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(
                    editable && !macro_file.events.is_empty(),
                    egui::Button::new("Clear").small(),
                )
                .clicked()
            {
                action.clear_all = true;
            }
            if ui
                .add_enabled(
                    editable
                        && macro_file
                            .events
                            .first()
                            .map(|e| e.dt_ms > 0)
                            .unwrap_or(false),
                    egui::Button::new("Trim Start Wait").small(),
                )
                .on_hover_text("Zero out the delay before the first event")
                .clicked()
            {
                action.trim_leading_delay = true;
            }
        });
    });

    ui.add_space(4.0);

    if macro_file.events.is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(16.0);
            ui.label(
                RichText::new("No recorded events yet. Press Record or load a .json macro.").weak(),
            );
            ui.add_space(16.0);
        });
        return action;
    }

    let row_height = 24.0;
    let total_rows = macro_file.events.len();

    egui::Frame::group(ui.style())
        .inner_margin(egui::Margin::same(4))
        .show(ui, |ui| {
            // Header row
            ui.horizontal(|ui| {
                ui.add_sized(
                    [36.0, 16.0],
                    egui::Label::new(RichText::new("#").weak().small()),
                );
                ui.add_sized(
                    [74.0, 16.0],
                    egui::Label::new(RichText::new("Delay (ms)").weak().small()),
                );
                ui.add_sized(
                    [48.0, 16.0],
                    egui::Label::new(RichText::new("Type").weak().small()),
                );
                ui.label(RichText::new("Action").weak().small());
            });
            ui.separator();

            egui::ScrollArea::vertical()
                .max_height(240.0)
                .auto_shrink([false, false])
                .show_rows(ui, row_height, total_rows, |ui, row_range| {
                    for idx in row_range {
                        let ev = &macro_file.events[idx];
                        let is_playing_row = active_index == Some(idx);

                        let bg = if is_playing_row {
                            Color32::from_rgba_unmultiplied(66, 135, 245, 55)
                        } else if idx % 2 == 1 {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 6)
                        } else {
                            Color32::TRANSPARENT
                        };

                        egui::Frame::NONE
                            .fill(bg)
                            .corner_radius(3.0)
                            .show(ui, |ui| {
                                ui.set_min_height(row_height);
                                ui.horizontal(|ui| {
                                    ui.add_sized(
                                        [36.0, 18.0],
                                        egui::Label::new(
                                            RichText::new(format!("{}", idx + 1))
                                                .weak()
                                                .monospace(),
                                        ),
                                    );

                                    let mut dt = ev.dt_ms;
                                    let drag = ui.add_enabled(
                                        editable,
                                        egui::DragValue::new(&mut dt)
                                            .speed(5.0)
                                            .range(0..=300_000)
                                            .suffix(" ms"),
                                    );
                                    if drag.changed() {
                                        action.delay_edited = Some((idx, dt));
                                    }

                                    let badge_color = match &ev.kind {
                                        EventKind::MouseMoveAbs { .. }
                                        | EventKind::MouseMoveRel { .. } => {
                                            Color32::from_rgb(130, 170, 220)
                                        }
                                        EventKind::MouseDown { .. } | EventKind::MouseUp { .. } => {
                                            Color32::from_rgb(235, 165, 85)
                                        }
                                        EventKind::MouseScroll { .. } => {
                                            Color32::from_rgb(155, 195, 130)
                                        }
                                        EventKind::KeyDown { .. } | EventKind::KeyUp { .. } => {
                                            Color32::from_rgb(195, 145, 235)
                                        }
                                    };

                                    ui.add_sized(
                                        [46.0, 18.0],
                                        egui::Label::new(
                                            RichText::new(ev.kind.category())
                                                .color(badge_color)
                                                .strong()
                                                .small(),
                                        ),
                                    );

                                    ui.label(RichText::new(ev.kind.summary()).monospace().small());

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add_enabled(
                                                    editable,
                                                    egui::Button::new("×").small().frame(false),
                                                )
                                                .on_hover_text("Delete event")
                                                .clicked()
                                            {
                                                action.deleted_index = Some(idx);
                                            }
                                        },
                                    );
                                });
                            });
                    }
                });
        });

    action
}
