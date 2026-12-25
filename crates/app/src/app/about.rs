//! The page about this app, and the dialog with its license (UI-017).

use eframe::egui::{Key, Modifiers, vec2};

use super::*;

const LICENSE_NAME: &str = "Apache License 2.0";
/// Built in, so that they cannot differ from the repository and need no network.
const LICENSE: &str = include_str!("../../../../LICENSE");
const NOTICE: &str = include_str!("../../../../NOTICE");
const DEVELOPER: &str = "Caio Rezende";
const PROFILE: &str = "https://github.com/caioxcezar";
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const ICON_SIZE: f32 = 72.0;

/// The dialog with the license.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Dialog {
    #[default]
    Closed,
    /// Still needs the keyboard focus.
    Opening,
    Open,
}

impl App {
    pub(super) fn about(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let icon = egui::include_image!("../../../../packaging/umbriel-config.svg");
            ui.add(egui::Image::new(icon).fit_to_exact_size(vec2(ICON_SIZE, ICON_SIZE)));
            ui.vertical(|ui| {
                ui.heading(self.text.get("app-title"));
                ui.label(self.text.get("about-description"));
            });
        });
        ui.separator();

        part(ui, self.text.get("about-version"));
        let app = [("version", env!("CARGO_PKG_VERSION"))];
        ui.label(self.text.with("about-version-app", &app));
        ui.label(if self.schema.version.is_empty() {
            self.text.get("about-version-unknown")
        } else {
            let umbriel = [("version", self.schema.version.as_str())];
            self.text.with("about-version-umbriel", &umbriel)
        });
        ui.label(self.tested());
        ui.separator();

        let developer = self.text.get("about-developer");
        part(ui, developer.clone());
        ui.label(DEVELOPER);
        self.address(ui, &developer, PROFILE);
        ui.separator();

        let source = self.text.get("about-source");
        part(ui, source.clone());
        self.address(ui, &source, REPOSITORY);
        ui.separator();

        part(ui, self.text.get("about-license"));
        let license = ui.link(LICENSE_NAME);
        let name = [("license", LICENSE_NAME)];
        name_link(&license, self.text.with("about-license-name", &name));
        if license.clicked() {
            self.license = Dialog::Opening;
        }
    }

    /// A link that opens in the browser.
    fn address(&self, ui: &mut egui::Ui, label: &str, url: &str) {
        let address = url.trim_start_matches("https://");
        let link = ui.hyperlink_to(address, url);
        let name = [("label", label), ("address", address)];
        name_link(&link, self.text.with("about-link-name", &name));
    }

    /// Waits while the user is asked about closing or about saved monitor changes.
    pub(super) fn show_license(&mut self, ctx: &egui::Context) {
        if self.license == Dialog::Closed || self.closing || self.trial.is_some() {
            return;
        }
        let dialog = egui::Modal::new(egui::Id::unique("license")).show(ctx, |ui| {
            let window = ui.ctx().content_rect().size();
            ui.set_max_width((window.x - 60.0).min(640.0));
            ui.heading(self.text.get("about-license"));
            // Leaves room for the title and the button.
            let height = (window.y - 140.0).max(60.0);
            egui::ScrollArea::vertical()
                // Both, because otherwise the dialog would grow to its height bit by bit.
                .min_scrolled_height(height)
                .max_height(height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    scroll_with_keys(ui);
                    ui.label(RichText::new(LICENSE).monospace());
                    ui.separator();
                    ui.label(RichText::new(NOTICE).monospace());
                });
            ui.add_space(8.0);
            let close = ui.button(self.text.get("close"));
            if self.license == Dialog::Opening {
                close.request_focus();
            }
            close.clicked()
        });
        self.license = if dialog.inner || dialog.should_close() {
            Dialog::Closed
        } else {
            Dialog::Open
        };
    }
}

fn part(ui: &mut egui::Ui, label: String) {
    ui.label(RichText::new(label).strong().size(15.0));
}

fn name_link(link: &egui::Response, name: String) {
    link.ctx
        .accesskit_node_builder(link.id, |node| node.set_label(name));
}

/// egui's scrolling areas do not react to the keyboard by themselves.
fn scroll_with_keys(ui: &egui::Ui) {
    let line = 3.0 * ui.text_style_height(&egui::TextStyle::Monospace);
    // Keeps a little of the previous page in view.
    let page = (ui.clip_rect().height() - line).max(line);
    // More than the text is long. The area stops at its ends.
    let all = 1.0e6;
    let down: f32 = ui.input_mut(|input| {
        [
            (Key::ArrowDown, line),
            (Key::ArrowUp, -line),
            (Key::PageDown, page),
            (Key::PageUp, -page),
            (Key::End, all),
            (Key::Home, -all),
        ]
        .into_iter()
        .map(|(key, distance)| input.count_and_consume_key(Modifiers::NONE, key) as f32 * distance)
        .sum()
    });
    if down != 0.0 {
        // A moving text is harder to follow than a jump, and a long way would take a while.
        let jump = egui::style::ScrollAnimation::none();
        ui.scroll_with_delta_animation(vec2(0.0, -down), jump);
    }
}

/// Whether a text of the page is the same in every language.
#[cfg(test)]
pub(super) fn is_untranslated(text: &str) -> bool {
    [LICENSE_NAME, LICENSE, NOTICE, DEVELOPER].contains(&text)
}
