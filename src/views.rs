use super::*;
use crate::ui::{eyebrow, family, metric, nice, serif};
use eframe::egui::{pos2, vec2, Rect, RichText, Sense, Stroke, StrokeKind};

impl App {
    fn colors(&self) -> (Color32, Color32, Color32, Color32) {
        let (_, bg, text, dim, accent) = THEMES[self.prefs.theme];
        (rgb(bg), rgb(text), rgb(dim), rgb(accent))
    }
    pub(super) fn top_bar(&mut self, ctx: &egui::Context) {
        let (_, text, dim, accent) = self.colors();
        egui::TopBottomPanel::top("bar").show(ctx, |ui| {
            let bar = ui.available_rect_before_wrap();
            let drag = ui.interact(bar, egui::Id::new("drag"), Sense::click_and_drag());
            if drag.drag_started() { ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag); }
            if drag.double_clicked() { let m = ctx.input(|i| i.viewport().maximized.unwrap_or(false)); ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!m)); }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                let (r, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                ui.painter().circle_stroke(r.center(), 15.0, (1.0, dim));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, "s.", FontId::new(17.0, family("italic")), accent);
                ui.label(RichText::new("stilltype").size(18.0).strong());
                if self.prefs.onboarded {
                    ui.add_space(12.0);
                    if self.open.is_some() && ui.button("← Library").clicked() { self.open = None; self.stats = false; }
                    if ui.button("Search  Esc").clicked() { self.show(Popup::Commands); }
                }
                ui.label(RichText::new(&self.message).small().color(accent));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(6.0);
                    let hover = |ui: &mut egui::Ui, kind: u8| -> bool {
                        let (r, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
                        if resp.hovered() { ui.painter().circle_filled(r.center(), 13.0, if kind == 2 { Color32::from_rgb(200, 60, 60) } else { text.gamma_multiply(0.14) }); }
                        let c = r.center();
                        let stroke = (1.6_f32, if kind == 2 && resp.hovered() { Color32::WHITE } else { text });
                        match kind {
                            0 => { ui.painter().hline(c.x - 5.0..=c.x + 5.0, c.y + 3.0, stroke); }
                            1 => { ui.painter().rect_stroke(Rect::from_center_size(c, vec2(10.0, 10.0)), 1.0, stroke, StrokeKind::Inside); }
                            _ => { ui.painter().line_segment([c - vec2(5.0, 5.0), c + vec2(5.0, 5.0)], stroke); ui.painter().line_segment([c - vec2(5.0, -5.0), c + vec2(5.0, -5.0)], stroke); }
                        }
                        resp.clicked()
                    };
                    if hover(ui, 2) { self.show(Popup::Quit); }
                    if hover(ui, 1) { let m = ctx.input(|i| i.viewport().maximized.unwrap_or(false)); ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!m)); }
                    if hover(ui, 0) { ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)); }
                    ui.add_space(10.0);
                    if self.prefs.onboarded {
                        if ui.button("Preferences").clicked() { self.run(Act::Settings, ctx); }
                        if ui.button("Statistics").clicked() { self.run(Act::Stats, ctx); }
                        ui.menu_button("Volume", |ui| { ui.add(egui::Slider::new(&mut self.prefs.master, 0.0..=1.0).show_value(false)); });
                    }
                });
            });
            ui.add_space(4.0);
        });
    }
    fn cover(&mut self, ctx: &egui::Context, i: usize) -> Option<egui::TextureHandle> {
        let book = &self.books[i];
        self.covers.entry(book.title.clone()).or_insert_with(|| {
            let image = image::load_from_memory(&std::fs::read(book.cover_file()).ok()?).ok()?.thumbnail(400, 600).to_rgba8();
            let size = [image.width() as usize, image.height() as usize];
            Some(ctx.load_texture(&book.title, egui::ColorImage::from_rgba_unmultiplied(size, &image), egui::TextureOptions::LINEAR))
        }).clone()
    }
    pub(super) fn library(&mut self, ui: &mut egui::Ui) {
        let (bg, text, dim, accent) = self.colors();
        let ctx = ui.ctx().clone();
        let mut open = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| egui::Frame::new().inner_margin(36).show(ui, |ui| {
            eyebrow(ui, "A QUIETER WAY TO READ", accent);
            ui.label(serif("Read with your", 44.0));
            ui.label(RichText::new("whole attention.").family(family("italic")).size(44.0).color(accent));
            ui.add_space(24.0);
            ui.horizontal(|ui| {
                ui.label(serif("The library", 28.0));
                eyebrow(ui, &format!("· {} BOOKS", self.books.len()), dim);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new("+ Add a book  Shift+Enter").color(bg)).fill(accent)).clicked() { self.add(); }
                    if ui.button(if self.picking { "Cancel  Shift+S" } else { "Select  Shift+S" }).clicked() { self.picking = !self.picking; self.selected.clear(); self.deleting = false; }
                    if !self.selected.is_empty() && ui.button(format!("Delete ({})  Shift+Del", self.selected.len())).clicked() { self.show(Popup::DeleteBooks); }
                });
            });
            ui.add_space(18.0);
            self.cols = (ui.available_width() / 244.0).floor().max(1.0) as usize;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(24.0, 24.0);
                for i in 0..self.books.len() {
                    let (slot, response) = ui.allocate_exact_size(vec2(220.0, 410.0), Sense::click());
                    let t = ctx.animate_bool_with_time(response.id, response.hovered() || i == self.lib_cursor, 0.22);
                    let ease = t * t * (3.0 - 2.0 * t);
                    let card = slot.shrink(6.0).translate(vec2(0.0, -6.0 * ease)).expand(4.0 * ease);
                    let cover = self.cover(&ctx, i);
                    let p = ui.painter();
                    p.rect_filled(card.translate(vec2(0.0, 10.0 * ease)), 14.0, Color32::from_black_alpha((70.0 * ease) as u8));
                    p.rect_filled(card, 14.0, bg.lerp_to_gamma(text, 0.04 + 0.04 * ease));
                    let picked = self.selected.contains(&i);
                    let border = if picked { accent } else { text.gamma_multiply(0.12).lerp_to_gamma(accent, ease) };
                    p.rect_stroke(card, 14.0, Stroke::new(if picked { 3.0_f32 } else { 1.0_f32 }, border), StrokeKind::Inside);
                    let art = Rect::from_min_size(card.min + vec2(14.0, 14.0), vec2(card.width() - 28.0, (card.width() - 28.0) * 1.45));
                    let title = nice(&self.books[i].title);
                    match cover {
                        Some(tex) => egui::Image::new(&tex).corner_radius(8).paint_at(ui, art),
                        None => {
                            ui.painter().rect_filled(art, 8.0, accent.gamma_multiply(0.18));
                            let galley = ui.painter().layout(title.clone(), FontId::new(20.0, family("italic")), text, art.width() - 24.0);
                            ui.painter().galley(art.min + vec2(12.0, 40.0), galley, text);
                        }
                    }
                    let b = &self.books[i];
                    let p = ui.painter().with_clip_rect(card);
                    p.text(pos2(art.left(), art.bottom() + 12.0), Align2::LEFT_TOP, title, FontId::new(15.0, family("Noto Serif")), text);
                    let done = b.pos as f32 / b.words.len().max(1) as f32;
                    p.text(pos2(art.left(), art.bottom() + 36.0), Align2::LEFT_TOP, format!("{:.0}% COMPLETE", done * 100.0), FontId::monospace(10.0), dim);
                    let bar = Rect::from_min_size(pos2(art.left(), card.bottom() - 14.0), vec2(art.width(), 3.0));
                    p.rect_filled(bar, 2.0, text.gamma_multiply(0.1));
                    p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * done, 3.0)), 2.0, accent);
                    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        if self.picking { if !self.selected.remove(&i) { self.selected.insert(i); } self.deleting = false; } else { open = Some(i); }
                    }
                }
            });
        }));
        if let Some(i) = open {
            self.open = Some(i);
            self.go(self.books[i].pos);
        }
    }
    pub(super) fn contents(&mut self, ui: &mut egui::Ui) {
        let (_, _, dim, accent) = self.colors();
        let b = self.book();
        let mut jump = None;
        let item = |ui: &mut egui::Ui, on: bool, label: RichText| {
            let r = ui.add(egui::Button::new(label).frame(false).wrap().min_size(vec2(ui.available_width(), 30.0)));
            let t = ui.ctx().animate_bool(r.id, on || r.hovered());
            ui.painter().vline(r.rect.left() - 6.0, r.rect.y_range(), (2.0, accent.gamma_multiply(t)));
            r.clicked()
        };
        ui.add_space(12.0);
        eyebrow(ui, if self.marks { "BOOKMARKS" } else { "CHAPTERS" }, dim);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| egui::Frame::new().inner_margin(vec2(10.0, 0.0)).show(ui, |ui| {
            if self.marks {
                for &m in &b.bookmarks {
                    if item(ui, m == b.pos, serif(format!("{}…", b.words[m..(m + 6).min(b.words.len())].join(" ")), 14.0)) { jump = Some(m); }
                }
                return;
            }
            for (i, (name, start)) in b.chapters.iter().enumerate() {
                let end = b.chapters.get(i + 1).map_or(b.words.len(), |c| c.1);
                let here = (*start..end).contains(&b.pos);
                let done = b.read.range(*start..end).count() * PAGE >= end - start;
                if item(ui, here, serif(format!("{name}{}", if done { "  ✔" } else { "" }), 15.0).color(if done { dim } else { ui.visuals().text_color() })) { jump = Some(*start); }
            }
            ui.add_space(10.0);
            eyebrow(ui, "PAGES", dim);
            let count = if b.pages.is_empty() { b.words.len().div_ceil(250) } else { b.pages.len() };
            for n in 0..count {
                let start = b.pages.get(n).copied().unwrap_or(n * 250);
                let end = b.pages.get(n + 1).copied().unwrap_or(if b.pages.is_empty() { (start + 250).min(b.words.len()) } else { b.words.len() });
                if start >= end { continue; }
                let read = b.read.range(start..end).next().is_some();
                let label = RichText::new(format!("Page {}{}", n + 1, if read { "  ✔" } else { "" }));
                if item(ui, (start..end).contains(&b.pos), if read { label.color(dim) } else { label.strong() }) { jump = Some(start); }
            }
        }));
        if let Some(p) = jump { self.go(p); }
    }
    pub(super) fn session(&mut self, ui: &mut egui::Ui) {
        let (_, _, dim, accent) = self.colors();
        ui.add_space(12.0);
        egui::Frame::new().stroke((1.0, dim.gamma_multiply(0.4))).corner_radius(12).inner_margin(18).show(ui, |ui| {
            ui.set_width(ui.available_width());
            eyebrow(ui, "THIS SESSION", dim);
            ui.label(serif(self.session.0.to_string(), 40.0));
            ui.label(RichText::new("words typed").color(dim));
            ui.separator();
            ui.label(format!("Time reading   {:.0} min", self.session.1 / 60.0));
            ui.label(format!("Best pace   {:.0} WPM", self.session.2));
        });
        let next = self.book().chapters.iter().map(|c| c.1).find(|&s| s > self.book().pos);
        if let Some(start) = next {
            if ui.add(egui::Button::new(RichText::new("Next chapter →").color(accent)).frame(false)).clicked() { self.go(start); }
        }
    }
    pub(super) fn reader(&mut self, ui: &mut egui::Ui) {
        let (bg, text, dim, accent) = self.colors();
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let mut act = None;
        ui.add_space(8.0);
        let b = self.book();
        let total = if b.pages.is_empty() { b.words.len().div_ceil(250) } else { b.pages.len() };
        let page_no = if b.pages.is_empty() { b.pos / 250 + 1 } else { b.pages.partition_point(|&s| s <= b.pos) };
        let done = b.pos as f32 / b.words.len() as f32;
        ui.vertical_centered(|ui| {
            eyebrow(ui, "NOW READING", dim);
            ui.label(serif(nice(&b.title), 22.0));
        });
        let tools = [(if b.bookmarks.contains(&b.pos) { "★ Bookmarked" } else { "☆ Bookmark" }, Act::Bookmark), ("Bookmarks", Act::Marks),
            (if b.read.contains(&b.pos) { "✔ Read" } else { "○ Unread" }, Act::Read), ("Find", Act::Find), ("Dictionary", Act::Define), ("Tape", Act::Tape), ("Repeat word", Act::Repeat)];
        ui.horizontal_wrapped(|ui| for (label, a) in tools { if ui.button(label).clicked() { act = Some(a); } });
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), Sense::hover());
        ui.painter().rect_filled(bar, 2.0, text.gamma_multiply(0.1));
        let shown = ctx.animate_value_with_time("progress".into(), done, 0.4);
        ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * shown, 3.0)), 2.0, accent);
        eyebrow(ui, &format!("PAGE {page_no} OF {total}  ·  {:.0}%", done * 100.0), dim);

        let size = self.prefs.size;
        let fade = ((now - self.page_at) / 0.3).clamp(0.0, 1.0) as f32;
        if fade < 1.0 { ctx.request_repaint(); }
        let format = |c: Color32| TextFormat { font_id: crate::ui::reading(self.prefs.font, size), color: c.gamma_multiply(fade), line_height: Some(size * 1.8), ..Default::default() };
        let mut job = LayoutJob::default();
        let (mut count, mut caret) = (0, 0);
        for (w, word) in self.page().iter().enumerate() {
            let typed: Vec<char> = self.typed.get(w).map(|s| s.chars().collect()).unwrap_or_default();
            let target: Vec<char> = word.chars().collect();
            for i in 0..target.len().max(typed.len()) {
                let color = match (typed.get(i), target.get(i)) {
                    (Some(&a), Some(&t)) if self.same(a, t) => text,
                    (Some(_), _) => Color32::from_rgb(220, 80, 80),
                    (None, _) if w + 1 < self.typed.len() => Color32::from_rgb(150, 80, 80),
                    _ => dim,
                };
                job.append(&target.get(i).or(typed.get(i)).unwrap().to_string(), 0.0, format(color));
            }
            if w + 1 == self.typed.len() { caret = count + typed.len(); }
            count += target.len().max(typed.len()) + 1;
            job.append(" ", 0.0, format(dim));
        }
        let width = ui.available_width().min(1000.0);
        job.wrap.max_width = if self.tape { f32::INFINITY } else { width };
        ui.add_space((ui.available_height() * 0.08).max(16.0));
        let galley = ui.fonts(|f| f.layout_job(job));
        let height = if self.tape { size * 2.0 } else { galley.size().y };
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let at = galley.pos_from_ccursor(CCursor::new(caret));
        let next = galley.pos_from_ccursor(CCursor::new(caret + 1));
        let tape_x = rect.left() + rect.width() * 0.35;
        let left = if self.tape { tape_x - at.left() } else { rect.center().x - width / 2.0 };
        let glide = if self.prefs.smooth { 0.09 } else { 0.0 };
        let x = ctx.animate_value_with_time("x".into(), if self.tape { left } else { left + at.left() }, glide);
        let y = ctx.animate_value_with_time("y".into(), rect.top() + at.top(), glide);
        let painter = ui.painter().with_clip_rect(rect);
        let w = if next.left() > at.left() { next.left() - at.left() } else { size * 0.5 };
        let cursor = Rect::from_min_size(pos2(if self.tape { tape_x } else { x }, y + size * 0.15), vec2(w, size * 1.3));
        if self.prefs.caret == 1 { painter.rect_filled(cursor, 4.0, accent.gamma_multiply(0.35)); }
        if self.prefs.highlight {
            let cur = self.typed.len() - 1;
            let len = self.page()[cur].chars().count().max(self.typed[cur].chars().count());
            let start = caret - self.typed[cur].chars().count();
            let (a, z) = (galley.pos_from_ccursor(CCursor::new(start)), galley.pos_from_ccursor(CCursor::new(start + len)));
            let origin = pos2(if self.tape { x } else { left }, rect.top());
            let (top, bottom) = (origin.y + a.top() + size * 0.15, origin.y + a.top() + size * 1.45);
            let tint = accent.gamma_multiply(0.16);
            if (a.top() - z.top()).abs() < 1.0 {
                painter.rect_filled(Rect::from_min_max(pos2(origin.x + a.left() - 3.0, top), pos2(origin.x + z.left() + 3.0, bottom)), 5.0, tint);
            } else {
                painter.rect_filled(Rect::from_min_max(pos2(origin.x + a.left() - 3.0, top), pos2(origin.x + width, bottom)), 5.0, tint);
                painter.rect_filled(Rect::from_min_max(pos2(origin.x, origin.y + z.top() + size * 0.15), pos2(origin.x + z.left() + 3.0, origin.y + z.top() + size * 1.45)), 5.0, tint);
            }
        }
        painter.galley(pos2(if self.tape { x } else { left }, rect.top()), galley, text);
        match self.prefs.caret {
            0 => { painter.vline(cursor.left(), cursor.y_range(), (2.0, accent)); }
            2 => { painter.rect_stroke(cursor, 4.0, (2.0, accent), StrokeKind::Inside); }
            3 => { painter.hline(cursor.x_range(), cursor.bottom(), (3.0, accent)); }
            _ => {}
        }
        ui.add_space(20.0);
        if self.prefs.keyboard {
            let next_key = self.page()[self.typed.len() - 1].chars().nth(self.typed.last().unwrap().chars().count()).map_or(' ', |c| plain(c).to_ascii_lowercase());
            let (key, when) = self.last_key;
            let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 220.0), Sense::hover());
            for (row, keys) in ["1234567890-=", "qwertyuiop[]", "asdfghjkl;'", "zxcvbnm,./", " "].iter().enumerate() {
                let start = area.center().x - 264.0 + row as f32 * 14.0;
                for (n, c) in keys.chars().enumerate() {
                    let r = if c == ' ' { Rect::from_min_size(pos2(area.center().x - 150.0, area.top() + 176.0), vec2(300.0, 38.0)) }
                        else { Rect::from_min_size(pos2(start + n as f32 * 43.0, area.top() + row as f32 * 44.0), vec2(38.0, 38.0)) };
                    let on = if self.prefs.reactive { c == key && now - when < 0.12 } else { c == next_key };
                    let t = ctx.animate_bool_with_time(egui::Id::new(("key", c)), on, 0.12);
                    ui.painter().rect_filled(r, 7.0, bg.lerp_to_gamma(accent, t));
                    ui.painter().rect_stroke(r, 7.0, (1.0, text.gamma_multiply(0.14)), StrokeKind::Inside);
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, c, FontId::monospace(14.0), if t > 0.5 { bg } else { dim });
                }
            }
            if self.prefs.reactive && now - when < 0.3 { ctx.request_repaint(); }
        }
        let score = self.score();
        let pace = if self.prefs.seconds > 30.0 { self.prefs.correct as f32 / 5.0 / (self.prefs.seconds / 60.0) } else { 50.0 };
        let b = self.book();
        let chapter_end = b.chapters.iter().map(|c| c.1).find(|&s| s > b.pos).unwrap_or(b.words.len());
        ui.separator();
        ui.horizontal(|ui| {
            metric(ui, format!("{:.0}", self.wpm()), "WPM", dim);
            metric(ui, format!("{:.0}%", if score.1 == 0 { 100.0 } else { 100.0 * score.0 as f32 / score.1 as f32 }), "ACCURACY", dim);
            let secs = self.started.map_or(0, |s| s.elapsed().as_secs());
            metric(ui, format!("{}:{:02}", secs / 60, secs % 60), "PAGE TIME", dim);
            if let Some(w) = self.last_wpm { metric(ui, format!("{w:.0}"), "LAST PAGE WPM", dim); }
            if self.prefs.eta {
                metric(ui, format!("{:.0}m", (chapter_end - b.pos) as f32 / pace), "CHAPTER LEFT", dim);
                metric(ui, format!("{:.0}m", (b.words.len() - b.pos) as f32 / pace), "BOOK LEFT", dim);
            }
        });
        if self.prefs.hints { eyebrow(ui, "ESC search   ENTER next page   TAB restart   CTRL+P preferences   CTRL+W repeat   CTRL+K dictionary", dim); }
        if self.started.is_some() { ctx.request_repaint_after(std::time::Duration::from_millis(500)); }
        if let Some(a) = act { self.run(a, &ctx); }
    }
}

impl App {
    pub(super) fn stats_view(&mut self, ui: &mut egui::Ui) {
        let (_, text, dim, accent) = self.colors();
        let p = &self.prefs;
        let day = today();
        let week: (usize, f32) = (0..7).filter_map(|d| p.days.get(&(day - d))).fold((0, 0.0), |a, d| (a.0 + d.0, a.1 + d.1));
        let streak = (0..).take_while(|d| p.days.contains_key(&(day - d)) || (*d == 0 && p.days.contains_key(&(day - 1)))).count().saturating_sub(if p.days.contains_key(&day) { 0 } else { 0 });
        let avg = p.correct as f32 / 5.0 / (p.seconds.max(1.0) / 60.0);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| egui::Frame::new().inner_margin(36).show(ui, |ui| {
            eyebrow(ui, "YOUR READING PRACTICE", accent);
            ui.label(serif("Small steps add up.", 40.0));
            ui.add_space(18.0);
            let today_words = p.days.get(&day).map_or(0, |d| d.0);
            let cards = [(p.words.to_string(), "WORDS TYPED"), (format!("{:.1} h", p.seconds / 3600.0), "TIME IN BOOKS"), (format!("{avg:.0}"), "AVERAGE WPM"), (format!("{:.0}", p.best), "BEST PAGE WPM"),
                (format!("{:.1}%", 100.0 * p.correct as f32 / p.chars.max(1) as f32), "ACCURACY"), (today_words.to_string(), "WORDS TODAY"), (week.0.to_string(), "WORDS THIS WEEK"), (format!("{streak} days"), "CURRENT STREAK")];
            let per_row = ((ui.available_width() / 200.0) as usize).clamp(1, 4);
            egui::Grid::new("cards").spacing([16.0, 16.0]).show(ui, |ui| {
                for (n, (value, label)) in cards.into_iter().enumerate() {
                    egui::Frame::new().stroke((1.0, dim.gamma_multiply(0.4))).corner_radius(12).inner_margin(18).show(ui, |ui| { ui.set_min_width(150.0); metric(ui, value, label, dim); });
                    if n % per_row == per_row - 1 { ui.end_row(); }
                }
            });
            ui.add_space(24.0);
            eyebrow(ui, "WORDS PER DAY, LAST 14 DAYS", dim);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().min(900.0), 160.0), Sense::hover());
            let most = (0..14).map(|d| p.days.get(&(day - d)).map_or(0, |x| x.0)).max().unwrap_or(1).max(1) as f32;
            for d in 0..14u64 {
                let words = p.days.get(&(day - (13 - d))).map_or(0, |x| x.0) as f32;
                let w = rect.width() / 14.0;
                let h = 8.0 + (rect.height() - 8.0) * words / most;
                let bar = Rect::from_min_size(pos2(rect.left() + d as f32 * w + 4.0, rect.bottom() - h), vec2(w - 8.0, h));
                ui.painter().rect_filled(bar, 4.0, if words > 0.0 { accent } else { text.gamma_multiply(0.08) });
            }
            ui.add_space(24.0);
            eyebrow(ui, "YOUR BOOKS", dim);
            for b in &self.books {
                let done = b.pos as f32 / b.words.len().max(1) as f32;
                ui.label(format!("{}   {:.0}%  ·  {} pages read", nice(&b.title), done * 100.0, b.read.len()));
                ui.add(egui::ProgressBar::new(done).desired_width(500.0).corner_radius(3).fill(accent));
            }
        }));
    }
}

impl App {
    pub(super) fn onboarding(&mut self, ui: &mut egui::Ui) {
        let (bg, _, dim, accent) = self.colors();
        const STEPS: usize = 6;
        let mut finish = false;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| ui.vertical_centered(|ui| {
            ui.set_max_width(640.0);
            ui.add_space(40.0);
            ui.horizontal(|ui| { ui.add_space((ui.available_width() - STEPS as f32 * 22.0) / 2.0); for n in 0..STEPS { let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover()); ui.painter().circle_filled(r.center(), if n == self.step { 6.0 } else { 4.0 }, if n <= self.step { accent } else { dim.gamma_multiply(0.5) }); } });
            ui.add_space(30.0);
            match self.step {
                0 => {
                    eyebrow(ui, "WELCOME", accent);
                    ui.label(serif("Read with your", 44.0));
                    ui.label(RichText::new("whole attention.").family(family("italic")).size(44.0).color(accent));
                    ui.add_space(14.0);
                    ui.label("Stilltype turns any book into a typing practice. You type the words as you read them, and your place is always saved.\n\nSetup takes a minute. Everything stays on this computer, and you can change it all later.");
                }
                1 => {
                    ui.label(serif("Choose your room", 32.0));
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| for (i, t) in THEMES.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(vec2(130.0, 64.0), Sense::click());
                        ui.painter().rect_filled(r, 10.0, rgb(t.1));
                        ui.painter().rect_stroke(r, 10.0, (if self.prefs.theme == i { 3.0_f32 } else { 1.0 }, if self.prefs.theme == i { rgb(t.4) } else { rgb(t.3) }), StrokeKind::Inside);
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, t.0, FontId::proportional(15.0), rgb(t.2));
                        if resp.clicked() { self.prefs.theme = i; }
                    });
                    ui.add_space(14.0);
                    egui::ComboBox::from_label("Reading font").selected_text(crate::ui::FONTS[self.prefs.font.min(6)]).show_ui(ui, |ui| for (i, f) in crate::ui::FONTS.iter().enumerate().take(6) { ui.selectable_value(&mut self.prefs.font, i, *f); });
                    ui.add(egui::Slider::new(&mut self.prefs.size, 16.0..=56.0).text("Text size"));
                    ui.add_space(8.0);
                    ui.label(RichText::new("The quiet reader hears every word.").font(crate::ui::reading(self.prefs.font, self.prefs.size)));
                }
                2 => {
                    ui.label(serif("Hear your books", 32.0));
                    ui.label("Natural voices read each word as you type it. Pick one to download (about 60 MB the first time, with the speech engine), or skip.");
                    ui.add_space(10.0);
                    egui::Grid::new("picks").spacing([8.0, 8.0]).show(ui, |ui| {
                        for (n, (name, id, note)) in [("Lessac", "en_US-lessac-medium", "clear American"), ("Amy", "en_US-amy-medium", "friendly American"), ("Ryan", "en_US-ryan-medium", "steady American"), ("Joe", "en_US-joe-medium", "relaxed American"),
                            ("Alba", "en_GB-alba-medium", "warm British"), ("Cori", "en_GB-cori-high", "polished British"), ("Alan", "en_GB-alan-medium", "calm British"), ("Jenny", "en_GB-jenny_dioco-medium", "soft British")].into_iter().enumerate() {
                            if ui.add_sized([250.0, 38.0], egui::Button::new(format!("{name}  ·  {note}"))).clicked() { self.message = format!("Downloading {name}…"); self.get_voice(id.to_owned()); }
                            if n % 2 == 1 { ui.end_row(); }
                        }
                    });
                    if ui.button("Browse all voices and languages…").clicked() { self.run(Act::Voices, ui.ctx()); }
                    ui.add_space(8.0);
                    if ui.button("▶ Hear the current voice").clicked() { let v = self.prefs.voice.clone(); self.audio.speak("Welcome to Stilltype", &v, 1.0, 1.0, true); }
                    ui.checkbox(&mut self.prefs.speak, "Speak each word as I type");
                    ui.weak(if self.message.is_empty() { "You can skip this and use the robotic voice, or add voices later." } else { "" });
                }
                3 => {
                    ui.label(serif("Look up words", 32.0));
                    ui.label("Press Ctrl+K on any word for its meaning.");
                    ui.add_space(10.0);
                    for (label, act) in [("Download Webster 1913  ·  offline, 25 MB", Act::GetDict(0)), ("Wiktionary  ·  needs internet", Act::GetDict(2)), ("WordNet  ·  offline, from your system", Act::GetDict(1))] {
                        if ui.add_sized([340.0, 40.0], egui::Button::new(label)).clicked() { self.run(act, ui.ctx()); }
                    }
                    ui.weak(format!("Selected: {}", self.prefs.dict));
                }
                4 => {
                    ui.label(serif("Typing feel", 32.0));
                    ui.add_space(10.0);
                    egui::ComboBox::from_label("Keyboard sound").selected_text(SOUNDS[self.prefs.sound]).show_ui(ui, |ui| for (i, s) in SOUNDS.iter().enumerate() { if ui.selectable_value(&mut self.prefs.sound, i, *s).clicked() && i > 0 { { let c = self.prefs.custom_sound.clone(); self.audio.click(i, self.prefs.sound_volume, 7, &c); } } });
                    egui::ComboBox::from_label("Caret").selected_text(CARETS[self.prefs.caret]).show_ui(ui, |ui| for (i, s) in CARETS.iter().enumerate() { ui.selectable_value(&mut self.prefs.caret, i, *s); });
                    ui.checkbox(&mut self.prefs.keyboard, "Show the on-screen keyboard");
                    ui.checkbox(&mut self.prefs.highlight, "Highlight the current word");
                    ui.checkbox(&mut self.prefs.hints, "Show shortcut hints");
                    ui.checkbox(&mut self.prefs.lowercase, "Easy lowercase (ignore capital letters)");
                }
                _ => {
                    ui.label(serif("Add your first book", 32.0));
                    ui.label("EPUB, PDF, text or Markdown. Your files are never changed or uploaded.");
                    ui.add_space(10.0);
                    if ui.add(egui::Button::new(RichText::new("+ Choose a book").color(bg)).fill(accent).min_size(vec2(240.0, 44.0))).clicked() { self.add(); if !self.books.is_empty() { finish = true; } }
                    ui.add_space(14.0);
                    ui.weak("Handy keys: Esc searches everything, Ctrl+P preferences, Ctrl+K dictionary, Ctrl+T tape mode.");
                }
            }
            ui.add_space(30.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - if self.step == 0 { 200.0 } else { 270.0 }).max(0.0) / 2.0);
                if self.step > 0 && ui.button("Back").clicked() { self.step -= 1; }
                if self.step + 1 < STEPS { if ui.add(egui::Button::new(RichText::new("Next").color(bg)).fill(accent)).clicked() { self.step += 1; } }
                else if ui.button("Finish without a book").clicked() { finish = true; }
                if ui.add(egui::Button::new("Skip setup").frame(false)).clicked() { finish = true; }
            });
        }));
        if finish { self.prefs.onboarded = true; self.message.clear(); }
    }
}
