use super::*;
mod diagram;
use crate::parse::*;
type C = Color32;
fn c(n: u32) -> C {
    C::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
#[derive(Clone, Copy)]
struct Theme {
    bg: C,
    panel: C,
    raised: C,
    line: C,
    muted: C,
    fg: C,
    accent: C,
    sel: C,
    levels: [C; 5],
}
impl Theme {
    fn new(light: bool) -> Self {
        let [
            bg,
            panel,
            raised,
            line,
            muted,
            fg,
            accent,
            sel,
            red,
            yellow,
            blue,
            purple,
        ] = if light {
            [
                0xffffff, 0xf5f7fa, 0xeaf0f5, 0xdbe1e8, 0x59687a, 0x192436, 0x00775f, 0xd6f3ed,
                0xbe2945, 0x955400, 0x1667b9, 0x7141c4,
            ]
        } else {
            [
                0x0c101a, 0x141926, 0x202630, 0x293348, 0x99a8bf, 0xe6ecf7, 0x58e0ca, 0x193730,
                0xff8193, 0xffc376, 0x7bc1ff, 0xb89aff,
            ]
        }
        .map(c);
        Self {
            bg,
            panel,
            raised,
            line,
            muted,
            fg,
            accent,
            sel,
            levels: [red, yellow, blue, purple, muted],
        }
    }
}
fn frame(color: C, pad: i8) -> Frame {
    Frame::NONE.fill(color).inner_margin(pad)
}
fn txt(s: impl Into<String>, col: C) -> RichText {
    RichText::new(s).size(14.).color(col)
}
fn small(s: impl Into<String>, col: C) -> RichText {
    RichText::new(s).size(12.).color(col).strong()
}
fn button(ui: &mut Ui, s: &str, t: Theme, on: bool) -> Response {
    ui.add(
        Button::new(txt(s, if on { t.accent } else { t.fg }))
            .fill(if on { t.sel } else { t.raised })
            .corner_radius(6)
            .min_size(vec2(30., 29.)),
    )
}
fn paint(ui: &Ui, p: Pos2, s: impl ToString, col: C, size: f32, mono: bool, w: f32) {
    let rect = Rect::from_min_size(p - vec2(0., 14.), vec2(w.max(0.), 28.));
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .text(
            p,
            Align2::LEFT_CENTER,
            s,
            if mono {
                FontId::monospace(size)
            } else {
                FontId::proportional(size)
            },
            col,
        );
}
fn nav(ui: &mut Ui, name: &str, count: usize, color: C, on: bool, t: Theme) -> Response {
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool(res.id.with("hover"), res.hovered() || on);
    if hover > 0. {
        ui.painter().rect_filled(
            r,
            7,
            if on {
                t.sel
            } else {
                t.raised.gamma_multiply(hover)
            },
        );
    }
    if on {
        ui.painter().rect_filled(
            Rect::from_center_size(r.left_center(), vec2(3., 16. * hover)),
            2,
            t.accent,
        );
    }
    let mid = r.left_center();
    ui.painter().circle_filled(mid + vec2(14., 0.), 3.6, color);
    paint(
        ui,
        mid + vec2(27., 0.),
        name,
        if on { t.accent } else { t.fg },
        14.,
        false,
        r.width() - 82.,
    );
    ui.painter().text(
        r.right_center() - vec2(9., 0.),
        Align2::RIGHT_CENTER,
        count,
        FontId::monospace(12.),
        if on { t.accent } else { t.muted },
    );
    res.on_hover_cursor(CursorIcon::PointingHand)
}
fn section(ui: &mut Ui, s: &str, t: Theme) {
    ui.add_space(17.);
    ui.horizontal(|ui| {
        ui.add_space(8.);
        ui.label(small(s, t.muted));
    });
    ui.add_space(5.);
}
impl App {
    pub fn draw(&mut self, ctx: &Context) {
        let mut t = Theme::new(self.prefs.light);
        let mut palette = [
            t.accent,
            t.levels[0],
            t.levels[1],
            t.levels[2],
            t.levels[3],
            t.bg,
        ];
        for (base, custom) in palette
            .iter_mut()
            .zip(self.prefs.colors[self.prefs.light as usize])
        {
            if let Some([r, g, b]) = custom {
                *base = C::from_rgb(r, g, b)
            }
        }
        t.accent = palette[0];
        t.levels[..4].copy_from_slice(&palette[1..5]);
        t.bg = palette[5];
        t.sel = t.bg.lerp_to_gamma(t.accent, 0.17);
        t.panel = t.bg.lerp_to_gamma(t.fg, 0.045);
        t.raised = t.bg.lerp_to_gamma(t.fg, 0.095);
        let alpha = self.prefs.opacity as f32 / 100.;
        t.bg = t.bg.gamma_multiply(alpha);
        t.panel = t.panel.gamma_multiply(alpha);

        let mut v = if self.prefs.light {
            Visuals::light()
        } else {
            Visuals::dark()
        };
        v.panel_fill = t.panel;
        v.window_fill = t.panel;
        v.override_text_color = Some(t.fg);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, t.line);
        v.extreme_bg_color = t.bg;
        v.selection.bg_fill = t.sel;
        v.hyperlink_color = t.accent;
        ctx.set_visuals(v);
        ctx.style_mut(|s| {
            s.animation_time = if self.prefs.motion { 0.18 } else { 0. };
            s.spacing.button_padding = vec2(10., 5.);
            s.spacing.item_spacing = vec2(7., 4.);
            s.text_styles
                .insert(TextStyle::Heading, FontId::proportional(21.));
            s.text_styles
                .insert(TextStyle::Body, FontId::proportional(14.));
            s.text_styles
                .insert(TextStyle::Monospace, FontId::monospace(14.));
        });
        TopBottomPanel::top("top")
            .frame(frame(t.panel, 12))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(5.);
                    let mark = self.logo.get_or_insert_with(|| {
                        let data = logo();
                        ctx.load_texture(
                            "traceview-logo",
                            ColorImage::from_rgba_unmultiplied(
                                [data.width as usize, data.height as usize],
                                &data.rgba,
                            ),
                            TextureOptions::LINEAR,
                        )
                    });
                    ui.image((mark.id(), vec2(34., 34.)));
                    ui.label(RichText::new("TraceView").strong().size(21.));
                    ui.add_space(33.);
                    if button(ui, "+  Open files", t, true)
                        .on_hover_text("Ctrl+O")
                        .clicked()
                    {
                        self.open(false, ctx)
                    }
                    if button(ui, "Open folder", t, false)
                        .on_hover_text("Ctrl+Shift+O")
                        .clicked()
                    {
                        self.open(true, ctx)
                    }
                    if self.sample() && ctx.screen_rect().width() > 1020. {
                        Frame::NONE
                            .inner_margin(Margin::symmetric(9, 5))
                            .corner_radius(12)
                            .fill(t.sel)
                            .show(ui, |ui| {
                                ui.label(small("Sample session", t.accent));
                            });
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(ui, "?", t, false)
                            .on_hover_text("Keyboard shortcuts   F1")
                            .clicked()
                        {
                            self.help = true
                        }
                        if button(ui, "Appearance", t, self.settings)
                            .on_hover_text("Ctrl+,")
                            .clicked()
                        {
                            self.settings = !self.settings
                        }
                        if button(ui, "Search   Ctrl+K", t, false).clicked() {
                            self.flow.open = false;
                            self.focus = true
                        }
                        if !self.sources.is_empty() && button(ui, "Close all", t, false).clicked() {
                            self.sources.clear();
                            self.reset()
                        }
                    });
                });
            });
        TopBottomPanel::bottom("status")
            .frame(frame(t.panel, 7))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(8.);
                    if self.busy && !self.tailing {
                        ui.spinner();
                        ui.label(small(
                            format!(
                                "Scanning  •  {} lines",
                                self.engine.progress.load(Ordering::Relaxed)
                            ),
                            t.accent,
                        ));
                        if ui.small_button("Cancel").clicked() {
                            self.engine.generation.fetch_add(1, Ordering::Relaxed);
                            self.pending = None;
                            self.busy = false;
                            self.follow = false;
                            self.notice = "Scan cancelled. F5 to rescan.".into()
                        }
                    } else {
                        ui.label(small(
                            if self.follow {
                                "Following"
                            } else {
                                "Local session"
                            },
                            t.accent,
                        ));
                        ui.separator();
                        ui.label(small(
                            format!(
                                "{} files    /    {} events",
                                self.sources.len(),
                                self.index.counts.iter().sum::<usize>()
                            ),
                            t.muted,
                        ));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(6.);
                        ui.label(small(
                            "UTF-8     •     UTC       |       F1   Shortcuts",
                            t.muted,
                        ));
                    });
                });
            });
        if !self.notice.is_empty() {
            TopBottomPanel::top("notice")
                .frame(frame(t.raised, 8))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button("×").clicked() {
                            self.notice.clear()
                        }
                        ui.add(Label::new(txt(&self.notice, t.levels[1])).truncate())
                            .on_hover_text(&self.notice);
                    });
                });
        }
        SidePanel::left("sidebar")
            .exact_width(210.)
            .resizable(false)
            .frame(frame(t.panel, 12))
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    section(ui, "WORKSPACE", t);
                    if !self.sources.is_empty()
                        && ui
                            .add_sized(
                                [ui.available_width(), 36.],
                                Button::new(txt("Trace flow      Ctrl+T", t.accent))
                                    .fill(if self.flow.open { t.sel } else { t.raised })
                                    .corner_radius(7),
                            )
                            .clicked()
                    {
                        self.open_flow(None, ctx)
                    }

                    if nav(
                        ui,
                        "All events",
                        self.index.counts.iter().sum(),
                        t.accent,
                        !self.flow.open
                            && self.filter.file.is_none()
                            && self.filter.marks.is_none(),
                        t,
                    )
                    .clicked()
                    {
                        self.filter = Default::default();
                        self.change()
                    }
                    if nav(
                        ui,
                        "Bookmarks",
                        self.marks.len(),
                        t.levels[1],
                        self.filter.marks.is_some(),
                        t,
                    )
                    .clicked()
                    {
                        self.filter = Filter {
                            marks: Some(self.marks.clone()),
                            ..Default::default()
                        };
                        self.change()
                    }
                    section(ui, "SOURCES", t);
                    for i in 0..self.sources.len() {
                        let source = &self.sources[i];
                        let on = self.filter.file == Some(i as u16);
                        if nav(
                            ui,
                            &source.name(),
                            self.index.files.get(i).copied().unwrap_or(0),
                            [t.levels[2], t.levels[3], t.accent][i % 3],
                            on,
                            t,
                        )
                        .on_hover_text(source.path.display().to_string())
                        .clicked()
                        {
                            self.filter.file = (!on).then_some(i as u16);
                            self.filter.marks = None;
                            self.change()
                        }
                    }
                    if self.sources.is_empty() {
                        ui.label(txt("Drop files or a folder here", t.muted));
                    }
                    section(ui, "SEVERITY", t);
                    for (i, l) in LEVELS.iter().enumerate() {
                        let on = self.filter.level == Some(i as u8);
                        if nav(ui, l, self.index.counts[i], t.levels[i], on, t).clicked() {
                            self.filter.level = (!on).then_some(i as u8);
                            self.change()
                        }
                    }
                    ui.add_space(16.);
                    if self.filter != Filter::default()
                        && button(ui, "Clear filters", t, false).clicked()
                    {
                        self.filter = Default::default();
                        self.change()
                    }
                });
            });
        if !self.flow.open && self.selected.is_some() {
            self.detail(ctx, t)
        }
        CentralPanel::default()
            .frame(frame(t.bg, 0))
            .show(ctx, |ui| {
                if self.flow.open {
                    self.diagram(ui, t);
                    return;
                }
                if self.sources.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(ui.available_height() * 0.32);
                        ui.label(RichText::new("Drop logs here").size(27.).strong());
                        ui.label(txt("Open one or more files, or a folder of logs.", t.muted));
                        ui.add_space(14.);
                        if button(ui, "Open files", t, true).clicked() {
                            self.open(false, ctx)
                        }
                        if button(ui, "Explore sample session", t, false).clicked() {
                            self.sources = demo::demo();
                            self.reset();
                            self.open_flow(None, ctx)
                        }
                    });
                    return;
                }
                frame(t.bg, 16).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Event stream").size(21.).strong());
                        ui.label(txt(
                            format!("  {} results", self.index.events.len()),
                            t.muted,
                        ));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !self.sample()
                                && button(
                                    ui,
                                    if self.follow { "Pause" } else { "Follow" },
                                    t,
                                    self.follow,
                                )
                                .on_hover_text("Watch for appended events and scroll to the end")
                                .clicked()
                            {
                                self.follow = !self.follow;
                                if self.follow && !self.index.errors.is_empty() {
                                    self.refresh(false);
                                }
                                if self.follow {
                                    self.jump = self.index.events.len().checked_sub(1);
                                    self.selected = None
                                }
                            }
                            if button(ui, "Next error", t, false)
                                .on_hover_text("F3")
                                .clicked()
                            {
                                self.error(false)
                            }
                            if button(ui, "Previous", t, false)
                                .on_hover_text("Previous error   Shift+F3")
                                .clicked()
                            {
                                self.error(true)
                            }
                        });
                    });
                    ui.add_space(7.);
                    let sid = eframe::egui::Id::new("global_search");
                    let active = self.focus || ctx.memory(|m| m.has_focus(sid));
                    let glow = if self.prefs.motion {
                        ctx.animate_bool(sid.with("border"), active)
                    } else {
                        u8::from(active) as f32
                    };
                    Frame::NONE
                        .fill(t.panel.lerp_to_gamma(t.accent, glow * 0.04))
                        .inner_margin(6)
                        .stroke(Stroke::new(1_f32, t.line.lerp_to_gamma(t.accent, glow)))
                        .corner_radius(9)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(vec2(24., 26.), Sense::hover());
                                let p = r.center() - vec2(1., 1.);
                                ui.painter()
                                    .circle_stroke(p, 5.5, Stroke::new(1.6f32, t.muted));
                                ui.painter().line_segment(
                                    [p + vec2(4., 4.), p + vec2(9., 9.)],
                                    Stroke::new(1.6f32, t.muted),
                                );
                                let res = ui.add(
                                    TextEdit::singleline(&mut self.filter.text)
                                        .id(sid)
                                        .frame(false)
                                        .font(FontId::monospace(14.))
                                        .desired_width(ui.available_width() - 140.)
                                        .hint_text("Search messages, fields, trace IDs…    Ctrl+K"),
                                );
                                if self.focus {
                                    res.request_focus();
                                    if let Some(mut state) = TextEdit::load_state(ctx, sid) {
                                        state.cursor.set_char_range(Some(text::CCursorRange::two(
                                            text::CCursor::new(0),
                                            text::CCursor::new(self.filter.text.chars().count()),
                                        )));
                                        state.store(ctx, sid);
                                    }
                                    self.focus = false
                                }
                                if res.changed() {
                                    self.change()
                                }
                                if res.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                    self.refresh(false)
                                }
                                if button(ui, "Aa", t, self.filter.case)
                                    .on_hover_text("Match case")
                                    .clicked()
                                {
                                    self.filter.case = !self.filter.case;
                                    self.change()
                                }
                                if button(ui, ".*", t, self.filter.regex)
                                    .on_hover_text("Regular expression")
                                    .clicked()
                                {
                                    self.filter.regex = !self.filter.regex;
                                    self.change()
                                }
                                if button(ui, "×", t, false)
                                    .on_hover_text("Clear search")
                                    .clicked()
                                {
                                    self.filter.text.clear();
                                    self.change()
                                }
                            });
                        });
                    if !self.index.events.is_empty() && ui.available_height() > 290. {
                        self.timeline(ui, t)
                    }
                });
                self.rows(ui, t);
            });
        self.appearance(ctx, t, palette);
        if self.help {
            Window::new("Keyboard shortcuts")
                .collapsible(false)
                .resizable(false)
                .open(&mut self.help)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    Grid::new("keys").spacing([30., 12.]).show(ui, |ui| {
                        for (k, s) in [
                            ("Ctrl + O", "Add files"),
                            ("Ctrl + Shift + O", "Add folder"),
                            ("Ctrl + T", "Open trace flow"),
                            ("Ctrl + ,", "Appearance"),
                            ("Ctrl + K / F", "Search raw fields and messages"),
                            ("F3 / Shift + F3", "Next / previous error"),
                            ("Up / Down", "Inspect adjacent events"),
                            ("Home / End", "First / last result"),
                            ("Ctrl + B", "Toggle bookmark"),
                            ("Ctrl + C", "Copy selected event"),
                            ("F5", "Read files again"),
                            ("Esc", "Close details"),
                        ] {
                            ui.monospace(k);
                            ui.label(s);
                            ui.end_row()
                        }
                    });
                });
        }
    }
    fn timeline(&mut self, ui: &mut Ui, t: Theme) {
        ui.add_space(8.);
        let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 55.), Sense::click());
        let idx = &self.index;
        let rows = &idx.events;
        let a = rows[0];
        let b = *rows.last().unwrap();
        let step = r.width() / 120.;
        let max = idx
            .bins
            .iter()
            .map(|v| v.iter().sum::<usize>())
            .max()
            .unwrap_or(1)
            .max(1) as f32;
        for (i, bin) in idx.bins.iter().enumerate() {
            let p = r.left_bottom() + vec2(i as f32 * step, -18.);
            let mut y = p.y;
            for j in [4, 3, 2, 1, 0] {
                if bin[j] == 0 {
                    continue;
                }
                let h = (bin[j] as f32 / max * 32.).max(2.);
                ui.painter().rect_filled(
                    Rect::from_min_size(pos2(p.x, y - h), vec2(step - 1.5, h)),
                    1,
                    if j < 2 {
                        t.levels[j]
                    } else {
                        t.accent.gamma_multiply(0.53)
                    },
                );
                y -= h;
            }
        }
        for k in 0..=4 {
            let f = k as f32 / 4.;
            let label = if a.dated && b.sort > a.sort {
                clock((a.sort as i128 + (b.sort as i128 - a.sort as i128) * k / 4) as i64)[..8]
                    .to_owned()
            } else {
                format!("#{}", 1 + (rows.len() - 1) * k as usize / 4)
            };
            ui.painter().text(
                r.left_bottom() + vec2(f * r.width(), 0.),
                if k == 0 {
                    Align2::LEFT_BOTTOM
                } else if k == 4 {
                    Align2::RIGHT_BOTTOM
                } else {
                    Align2::CENTER_BOTTOM
                },
                label,
                FontId::monospace(11.),
                t.muted,
            );
        }
        if let Some(p) = res.hover_pos() {
            ui.painter()
                .vline(p.x, r.y_range(), Stroke::new(1_f32, t.accent));
            let f = ((p.x - r.left()) / r.width()).clamp(0., 1.);
            let n = if a.dated && b.sort > a.sort {
                let target =
                    a.sort as i128 + ((b.sort as i128 - a.sort as i128) as f64 * f as f64) as i128;
                rows.partition_point(|e| (e.sort as i128) < target)
            } else {
                (rows.len() as f32 * f) as usize
            }
            .min(rows.len() - 1);
            let click = res.clicked();
            res.on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(format!("Jump to {}  •  event {}", rows[n].time(), n + 1));
            if click {
                self.goto(n)
            }
        }
    }

    fn rows(&mut self, ui: &mut Ui, t: Theme) {
        let width = ui.available_width();
        let x = if width < 850. { 325. } else { 367. };
        let (r, _) = ui.allocate_exact_size(vec2(width, 31.), Sense::hover());
        ui.painter().rect_filled(r, 0, t.panel);
        for (offset, label) in [
            (32., "TIME"),
            (151., "LEVEL"),
            (230., "SOURCE"),
            (x, "MESSAGE"),
        ] {
            paint(
                ui,
                r.left_center() + vec2(offset, 0.),
                label,
                t.muted,
                12.5,
                false,
                100.,
            )
        }
        let idx = self.index.clone();
        if idx.events.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(45.);
                ui.label(txt(
                    if self.busy {
                        "Reading logs…"
                    } else if self.filter.marks.is_some() && self.marks.is_empty() {
                        "No bookmarks yet. Select a row and press Ctrl+B."
                    } else if self.index.counts.iter().sum::<usize>() == 0 {
                        "No events in these files"
                    } else {
                        "No matching events"
                    },
                    t.muted,
                ));
                if self.filter != Filter::default()
                    && button(ui, "Reset filters", t, true).clicked()
                {
                    self.filter = Default::default();
                    self.change()
                }
            });
            return;
        }
        let mut scroll = ScrollArea::vertical()
            .id_salt("stream")
            .auto_shrink([false, false]);
        if let Some(i) = self.jump.take() {
            scroll = scroll
                .vertical_scroll_offset((i as f32 * 31. - ui.available_height() * 0.4).max(0.))
        }
        let mut missing = vec![];
        ui.spacing_mut().item_spacing.y = 0.;
        scroll.show_rows(ui, 31., idx.events.len(), |ui, range| {
            for i in range {
                let e = idx.events[i];
                let lv = e.level as usize;
                let col = t.levels[lv];
                let (r, res) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 31.), Sense::click());
                let chosen = self.selected == Some(i);
                let p = r.left_center();
                if res.clicked() {
                    if res
                        .interact_pointer_pos()
                        .is_some_and(|pt| pt.x < p.x + 28.)
                    {
                        self.mark(e)
                    } else {
                        self.selected = (!chosen).then_some(i);
                        if !chosen && r.bottom() > ui.clip_rect().bottom() - 235. {
                            self.jump = Some(i)
                        }
                        self.follow = false
                    }
                }
                let painter = ui.painter();
                let bg = if chosen {
                    t.sel
                } else if res.hovered() {
                    t.raised
                } else if lv == 0 {
                    t.bg.lerp_to_gamma(col, 0.075)
                } else {
                    t.bg
                };
                painter.rect_filled(r, 0, bg);
                painter.hline(r.x_range(), r.bottom(), Stroke::new(0.5f32, t.line));
                if chosen || lv == 0 {
                    painter.rect_filled(
                        Rect::from_min_size(r.min, vec2(3., 31.)),
                        0,
                        if chosen { t.accent } else { col },
                    );
                }
                if self.marks.contains(&e.id()) || res.hovered() {
                    paint(ui, p + vec2(9., 0.), "★", t.levels[1], 14., false, 21.)
                }
                paint(
                    ui,
                    p + vec2(32., 0.),
                    e.time(),
                    if chosen { t.fg } else { t.muted },
                    13.,
                    true,
                    114.,
                );
                painter.rect_filled(
                    Rect::from_center_size(p + vec2(177., 0.), vec2(58., 20.)),
                    4,
                    bg.lerp_to_gamma(col, 0.13),
                );
                painter.text(
                    p + vec2(177., 0.),
                    Align2::CENTER_CENTER,
                    LEVELS[lv].to_uppercase(),
                    FontId::monospace(12.),
                    col,
                );
                let name = self.sources[e.file as usize].name();
                let marker = [t.levels[2], t.levels[3], t.accent][e.file as usize % 3];
                painter.circle_filled(p + vec2(232., 0.), 2.8, marker);
                paint(ui, p + vec2(242., 0.), name, t.muted, 13., false, x - 248.);
                if let Some(raw) = self.cache.get(&e) {
                    let msg = parse(raw).message;
                    let mut preview: String =
                        msg.lines().next().unwrap_or("").chars().take(300).collect();
                    if raw.contains('\n') {
                        preview.push_str(&format!(
                            "   +{} lines",
                            raw.lines().count().saturating_sub(1)
                        ));
                    }
                    if !self.filter.regex
                        && !self.filter.text.is_empty()
                        && self.filter.text.is_ascii()
                    {
                        let needle = &self.filter.text;
                        let found = if self.filter.case {
                            preview.find(needle)
                        } else {
                            preview
                                .to_ascii_lowercase()
                                .find(&needle.to_ascii_lowercase())
                        };
                        if let Some(pos) = found {
                            let char_width =
                                ui.fonts(|f| f.glyph_width(&FontId::monospace(14.0), 'a'));
                            let left = x + preview[..pos].chars().count() as f32 * char_width;
                            if left < width - 18. {
                                painter.rect_filled(
                                    Rect::from_min_size(
                                        p + vec2(left, -10.),
                                        vec2(
                                            (char_width * needle.len() as f32)
                                                .min(width - left - 18.),
                                            20.,
                                        ),
                                    ),
                                    2,
                                    bg.lerp_to_gamma(t.levels[1], 0.35),
                                );
                            }
                        }
                    }
                    paint(
                        ui,
                        p + vec2(x, 0.),
                        preview,
                        if lv == 0 { col } else { t.fg },
                        14.0,
                        true,
                        width - x - 18.,
                    );
                } else {
                    missing.push(e)
                }
                res.on_hover_cursor(CursorIcon::PointingHand);
            }
        });
        if let Some(e) = self.selected.and_then(|i| idx.events.get(i))
            && !self.cache.contains_key(e)
            && !missing.contains(e)
        {
            missing.push(*e)
        }
        if missing != self.requested {
            self.requested = missing.clone();
            if !missing.is_empty() {
                let _ = self.page_tx.send(
                    missing
                        .into_iter()
                        .map(|event| Page {
                            epoch: self.epoch,
                            source: self.sources[event.file as usize].clone(),
                            event,
                        })
                        .collect(),
                );
            }
        }
    }
    fn detail(&mut self, ctx: &Context, t: Theme) {
        let Some(e) = self
            .selected
            .and_then(|i| self.index.events.get(i))
            .copied()
        else {
            return;
        };
        TopBottomPanel::bottom("details")
            .default_height(220.)
            .min_height(115.)
            .max_height(ctx.screen_rect().height() * 0.46)
            .resizable(true)
            .frame(frame(t.panel, 13))
            .show(ctx, |ui| {
                let raw = self.cache.get(&e).cloned().unwrap_or_default();
                let parsed = parse(&raw);
                ui.horizontal(|ui| {
                    ui.label(small(
                        LEVELS[e.level as usize].to_uppercase(),
                        t.levels[e.level as usize],
                    ));
                    ui.add(Label::new(txt(
                        self.sources[e.file as usize]
                            .name()
                            .chars()
                            .take(19)
                            .collect::<String>(),
                        t.fg,
                    )))
                    .on_hover_text(self.sources[e.file as usize].path.display().to_string());
                    ui.label(txt(e.time(), t.muted));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(ui, "×", t, false).clicked() {
                            self.selected = None
                        }
                        if button(ui, "Copy", t, false).clicked() {
                            ctx.copy_text(raw.clone())
                        }
                        if button(
                            ui,
                            if self.marks.contains(&e.id()) {
                                "★ Saved"
                            } else {
                                "Bookmark"
                            },
                            t,
                            self.marks.contains(&e.id()),
                        )
                        .clicked()
                        {
                            self.mark(e)
                        }
                        if self.filter != Filter::default()
                            && button(ui, "Context", t, false)
                                .on_hover_text("Show surrounding events across all files")
                                .clicked()
                        {
                            self.filter = Default::default();
                            self.change();
                            self.anchor = Some(e.id())
                        }
                        if let Some(trace) = parsed.trace
                            && button(ui, "Trace flow", t, true)
                                .on_hover_text(format!("Draw components for {trace}"))
                                .clicked()
                        {
                            self.open_flow(Some(trace), ctx)
                        }
                        if parsed.json.is_some()
                            && button(ui, if self.raw { "Fields" } else { "Raw" }, t, false)
                                .clicked()
                        {
                            self.raw = !self.raw
                        }
                    });
                });
                ui.add_space(6.);
                ui.separator();
                ui.add_space(4.);
                ScrollArea::vertical().id_salt(e.id()).show(ui, |ui| {
                    if !self.raw
                        && let Some(json) = parsed.json.and_then(|v| v.as_object().cloned())
                    {
                        for (k, v) in json
                            .iter()
                            .filter(|(k, _)| matches!(k.as_str(), "message" | "msg"))
                            .chain(
                                json.iter()
                                    .filter(|(k, _)| !matches!(k.as_str(), "message" | "msg")),
                            )
                        {
                            ui.horizontal_top(|ui| {
                                ui.add_sized(
                                    [135., 19.],
                                    Label::new(RichText::new(k).monospace().color(t.levels[2]))
                                        .truncate(),
                                )
                                .on_hover_text(k);
                                let s = v.as_str().map(str::to_owned).unwrap_or_else(|| {
                                    serde_json::to_string_pretty(v).unwrap_or_default()
                                });
                                ui.add(
                                    Label::new(
                                        RichText::new(s).monospace().color(if v.is_number() {
                                            t.levels[1]
                                        } else {
                                            t.fg
                                        }),
                                    )
                                    .wrap()
                                    .selectable(true),
                                );
                            });
                        }
                    } else {
                        ui.add(
                            Label::new(RichText::new(raw).monospace().size(14.))
                                .wrap()
                                .selectable(true),
                        );
                    }
                });
            });
    }
}
