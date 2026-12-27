//! Update notice and the Settings transition.
use super::*;
use eframe::egui::{Align, Layout, UiBuilder};

const LATEST_URL: &str = "https://github.com/kimaro-sadori/my-todo-widget/releases/latest";

/// "v3.1.0" / "3.1" -> (3, 1, 0)
fn version(s: &str) -> Option<(u64, u64, u64)> {
    let mut it = s.trim().trim_start_matches('v').split('.');
    let a = it.next()?.parse().ok()?;
    let b = it.next().unwrap_or("0").parse().ok()?;
    let c = it.next().unwrap_or("0").parse().ok()?;
    Some((a, b, c))
}
pub(crate) fn is_newer(latest: &str, current: &str) -> bool {
    matches!((version(latest), version(current)), (Some(l), Some(c)) if l > c)
}

/// GitHub redirects ".../releases/latest" to ".../releases/tag/vX.Y.Z". Only that address is read
/// (with the curl.exe that ships with Windows 10 / 11); nothing is downloaded or run.
#[cfg(windows)]
fn latest_tag() -> Option<String> {
    use std::os::windows::process::CommandExt;
    let curl = PathBuf::from(std::env::var_os("SystemRoot")?).join("System32").join("curl.exe");
    let out = std::process::Command::new(curl)
        .args(["-s", "-o", "NUL", "--max-time", "10", "-w", "%{redirect_url}", LATEST_URL])
        .creation_flags(0x0800_0000) // no console window
        .output()
        .ok()?;
    let url = String::from_utf8(out.stdout).ok()?;
    let tag = url.trim().split("/releases/tag/").nth(1)?;
    version(tag).map(|_| tag.to_string())
}
#[cfg(not(windows))]
fn latest_tag() -> Option<String> {
    let _ = LATEST_URL;
    None
}

/// One sleeping thread: checks at startup and then once a day. Offline = silently nothing.
pub(crate) fn start_update_check(shared: Arc<Mutex<Shared>>, ctx: egui::Context) {
    std::thread::spawn(move || loop {
        let mut wait = 86_400;
        match latest_tag() {
            Some(tag) => {
                if let Ok(mut s) = shared.lock() { s.latest = Some(tag); }
                ctx.request_repaint();
            }
            None => wait = 3_600, // offline right after boot, for example
        }
        std::thread::sleep(Duration::from_secs(wait));
    });
}

/// Lays `add` out in its own area and reveals it from the top: `t` goes 0 -> 1 to open, back to close.
pub(crate) fn reveal(ui: &mut egui::Ui, t: f32, add: impl FnOnce(&mut egui::Ui)) {
    if t <= 0.001 { return; }
    let start = ui.cursor().min;
    let w = ui.available_width();
    let mut child = ui.new_child(UiBuilder::new().id_salt("reveal")
        .max_rect(Rect::from_min_size(start, Vec2::new(w, 100_000.0)))
        .layout(Layout::top_down(Align::Min)));
    let id = egui::Id::new("reveal_h");
    let last: f32 = ui.ctx().data(|m| m.get_temp(id)).unwrap_or(0.0);
    let ease = t * t * (3.0 - 2.0 * t);
    if t < 1.0 {
        child.set_clip_rect(Rect::from_min_size(start, Vec2::new(w, last * ease)).intersect(ui.clip_rect()));
        let op = ui.opacity() * t;
        child.set_opacity(op);
    }
    add(&mut child);
    let full = child.min_rect().height();
    if (full - last).abs() > 0.5 { ui.ctx().request_repaint(); }
    ui.ctx().data_mut(|m| m.insert_temp(id, full));
    ui.allocate_space(Vec2::new(w, if t < 1.0 { last * ease } else { full }));
}

impl TodoApp {
    pub(crate) fn update_pending(&self) -> bool {
        self.cfg.update_seen.as_deref().map_or(false, |v| is_newer(v, VERSION))
    }
    fn update_banner_wanted(&self) -> bool {
        self.update_pending() && (self.banner_open || self.cfg.update_later != self.cfg.update_seen)
    }
    pub(crate) fn update_banner(&mut self, ui: &mut egui::Ui, accent: Color32, pal: Pal) {
        let show = self.update_banner_wanted();
        let t = ui.ctx().animate_bool_with_time(egui::Id::new("update_t"), show, 0.16);
        if !show { return; }
        let before = ui.opacity();
        ui.set_opacity(before * t);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(14.0, 16.0), Sense::hover());
            update_glyph(ui.painter(), r.center(), accent);
            ui.label(egui::RichText::new("A new version is available!").size(12.0).color(pal.ink));
        });
        ui.horizontal(|ui| {
            ui.add_space(22.0);
            let go = egui::Button::new(egui::RichText::new("Update Now").size(12.0).color(Color32::WHITE)).fill(accent);
            if ui.add(go).clicked() {
                open_url(LATEST_URL);
                self.banner_open = false;
                self.cfg.update_later = self.cfg.update_seen.clone(); // the icon stays until updated
                self.needs_save = true;
            }
            if ui.button(egui::RichText::new("Later").size(12.0)).clicked() {
                self.banner_open = false;
                self.cfg.update_later = self.cfg.update_seen.clone();
                self.needs_save = true;
                ui.ctx().request_repaint();
            }
        });
        ui.add_space(4.0);
        ui.set_opacity(before);
    }
    /// Small icon under the Settings icon while an update is waiting and its notice is closed.
    pub(crate) fn update_icon(&mut self, ui: &mut egui::Ui, rect: Rect, accent: Color32) {
        if !self.update_pending() || self.update_banner_wanted() { return; }
        let resp = ui.interact(rect, egui::Id::new("update_icon"), Sense::click());
        update_glyph(ui.painter(), rect.center(), accent);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.banner_open = true;
            ui.ctx().request_repaint();
        }
    }
}

fn update_glyph(p: &egui::Painter, c: Pos2, col: Color32) {
    let st = Stroke::new(1.4_f32, col);
    p.circle_stroke(c, 6.5, st);
    p.line_segment([c + Vec2::new(0.0, 3.0), c + Vec2::new(0.0, -3.0)], st);
    p.line_segment([c + Vec2::new(-2.5, -0.5), c + Vec2::new(0.0, -3.0)], st);
    p.line_segment([c + Vec2::new(2.5, -0.5), c + Vec2::new(0.0, -3.0)], st);
}
