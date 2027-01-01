//! The Start button: a small round, always-on-top button. It lights up on
//! hover, looks pressed while the menu is open, and can be dragged anywhere.

use eframe::egui::{self, Sense};

pub const SIZE: f32 = 56.0;

pub struct ButtonResponse {
    pub clicked: bool,
    pub hide_requested: bool,
    pub drag_finished: bool,
}

pub fn ui(ui: &mut egui::Ui, open: bool, tooltip: &str) -> ButtonResponse {
    let rect = ui.max_rect();
    let resp = ui.allocate_rect(rect, Sense::click_and_drag());
    let hovered = resp.hovered() || resp.is_pointer_button_down_on();
    let t = ui.ctx().animate_bool(resp.id, hovered || open);

    if resp.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }

    shell_ui::orb::paint(ui.painter(), rect.center(), SIZE / 2.0 - 4.0, t, open);

    let (clicked, drag_finished, hide_requested) = (
        resp.clicked(),
        resp.drag_stopped(),
        resp.secondary_clicked(),
    );
    if !open {
        resp.on_hover_text(tooltip);
    }
    ButtonResponse {
        clicked,
        hide_requested,
        drag_finished,
    }
}
