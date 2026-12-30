use super::*;
use crate::flow::Graph;
impl App {
    pub(crate) fn open_flow(&mut self, id: Option<String>, ctx: &Context) {
        if id.is_none() && self.flow.graph.is_some() {
            self.flow.open = true;
            return;
        }
        self.flow.start(self.sources.clone(), id, ctx.clone());
    }
    pub(super) fn appearance(&mut self, ctx: &Context, t: Theme, palette: [C; 6]) {
        if !self.settings {
            return;
        }
        let mut open = true;
        Window::new("Appearance")
            .id(eframe::egui::Id::new("appearance"))
            .open(&mut open)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .resizable(false)
            .collapsible(false)
            .default_width(350.)
            .frame(
                Frame::window(&ctx.style())
                    .fill(t.raised)
                    .inner_margin(20)
                    .corner_radius(14),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if button(ui, "Dark", t, !self.prefs.light).clicked() {
                        self.prefs.light = false
                    }
                    if button(ui, "Light", t, self.prefs.light).clicked() {
                        self.prefs.light = true
                    }
                    ui.add_space(12.);
                    ui.checkbox(&mut self.prefs.motion, "Animate flow");
                });
                ui.add_space(10.);
                ui.add(
                    Slider::new(&mut self.prefs.opacity, 75..=100)
                        .suffix("%")
                        .text("Window opacity"),
                );
                ui.add_space(12.);
                ui.label(small("COLORS FOR THIS THEME", t.muted));
                let colors = &mut self.prefs.colors[self.prefs.light as usize];
                Grid::new("colors").spacing([16., 10.]).show(ui, |ui| {
                    for (i, label) in ["Accent", "Error", "Warning", "Info", "Debug", "Background"]
                        .iter()
                        .enumerate()
                    {
                        ui.label(*label);
                        let color = palette[i];
                        let mut rgb = [color.r(), color.g(), color.b()];
                        if ui.color_edit_button_srgb(&mut rgb).changed() {
                            colors[i] = Some(rgb)
                        }
                        ui.monospace(format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]));
                        if ui.small_button("Default").clicked() {
                            colors[i] = None
                        }
                        ui.end_row()
                    }
                });
                ui.add_space(14.);
                ui.horizontal(|ui| {
                    if button(ui, "Reset theme", t, false).clicked() {
                        self.prefs.colors[self.prefs.light as usize] = Default::default();
                        self.prefs.opacity = 100
                    }
                    if button(ui, "Save appearance", t, true).clicked() {
                        match self.prefs.save() {
                            Ok(()) => self.settings = false,
                            Err(e) => self.notice = format!("Could not save appearance: {e}"),
                        }
                    }
                });
                ui.label(small(
                    "Changes apply immediately. Save to keep them on restart.",
                    t.muted,
                ));
            });
        self.settings &= open
    }
    pub(super) fn diagram(&mut self, ui: &mut Ui, t: Theme) {
        let mut load = None;
        let mut reveal = None;
        frame(C::TRANSPARENT, 18).show(ui, |ui| self.flow_content(ui, t, &mut load, &mut reveal));
        if let Some(id) = load {
            self.flow.query.clear();
            self.flow
                .start(self.sources.clone(), Some(id), ui.ctx().clone())
        }
        if let Some(id) = reveal {
            self.filter = Default::default();
            if !self.sample() {
                self.full = None;
                self.epoch += 1;
                self.cache.clear();
                self.requested.clear();
            }
            self.change();
            self.anchor = Some(id);
            self.refresh(false)
        }
    }
    fn flow_content(
        &mut self,
        ui: &mut Ui,
        t: Theme,
        load: &mut Option<String>,
        reveal: &mut Option<engine::Id>,
    ) {
        ui.horizontal(|ui| {
            ui.heading("Trace flow");
            ui.add_space(8.);
            let label = if self.flow.timeline {
                "Show diagram"
            } else {
                "Timeline"
            };
            if self.flow.graph.is_some()
                && button(ui, label, t, self.flow.timeline)
                    .on_hover_text("Switch between the component diagram and event timing")
                    .clicked()
            {
                self.flow.timeline = !self.flow.timeline;
            }
            if button(ui, "Event stream", t, false).clicked() {
                self.flow.open = false
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, "Reload", t, false).clicked() {
                    self.flow.catalog.clear();
                    self.flow.query.clear();
                    self.flow
                        .start(self.sources.clone(), None, ui.ctx().clone())
                }
                let tip = "Copies trace ID, counts and up to 25 issues. Check for sensitive data.";
                if let Some(g) = &self.flow.graph
                    && button(ui, "Copy report", t, false)
                        .on_hover_text(tip)
                        .clicked()
                {
                    ui.ctx().copy_text(g.summary());
                    self.notice = "Trace report copied. Review messages before sharing.".into();
                }
                if ui.available_width() > 100. {
                    ui.label(txt(format!("{} traces", self.flow.catalog.len()), t.muted));
                }
            });
        });
        ui.add_space(8.);
        ui.horizontal_wrapped(|ui| {
            let id = eframe::egui::Id::new("trace_id_input");
            let active = ui.memory(|m| m.has_focus(id));
            let res = Frame::NONE
                .fill(t.panel)
                .stroke(Stroke::new(1_f32, if active { t.accent } else { t.line }))
                .corner_radius(9)
                .inner_margin(Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.flow.query)
                            .id(id)
                            .frame(false)
                            .hint_text("Find or enter a trace ID")
                            .desired_width(205.),
                    )
                })
                .inner;
            if (button(ui, "Draw", t, true).clicked()
                || res.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                && !self.flow.query.trim().is_empty()
            {
                *load = Some(self.flow.query.trim().to_string())
            }
            ComboBox::from_id_salt("traces")
                .width(255.)
                .selected_text(
                    self.flow
                        .graph
                        .as_ref()
                        .map_or("Choose trace", |g| g.id.as_str())
                        .chars()
                        .take(30)
                        .collect::<String>(),
                )
                .show_ui(ui, |ui| {
                    let mut any = false;
                    for (id, n) in self
                        .flow
                        .catalog
                        .iter()
                        .filter(|(id, n)| {
                            (!self.flow.failed_only || *n > 0)
                                && id.contains(self.flow.query.trim())
                        })
                        .take(150)
                    {
                        any = true;
                        if ui
                            .selectable_label(
                                self.flow.graph.as_ref().is_some_and(|g| g.id == *id),
                                format!(
                                    "{}   /   {}",
                                    id.chars().take(32).collect::<String>(),
                                    count(*n, "error")
                                ),
                            )
                            .clicked()
                        {
                            *load = Some(id.clone())
                        }
                    }
                    if !any {
                        ui.label("No matching traces");
                    }
                });
            ui.checkbox(&mut self.flow.failed_only, "Errors only")
                .on_hover_text("Only show trace IDs with recorded errors in the picker");
        });
        ui.add_space(6.);
        if self.flow.busy() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading trace IDs and component logs…");
                if ui.button("Cancel").clicked() {
                    self.flow = Default::default()
                }
            });
            return;
        }
        if !self.flow.error.is_empty() {
            ui.label(txt(&self.flow.error, t.levels[0]));
            return;
        }
        let Some(g) = &self.flow.graph else {
            ui.add_space(38.);
            ui.heading(if self.flow.catalog.is_empty() {
                "No trace IDs found"
            } else {
                "No matching trace found"
            });
            ui.label(txt("Look for trace_id, request_id or correlation_id in the logs. Open an event to inspect its fields.",t.muted));
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(small(
                if self.flow.timeline {
                    "Observed events"
                } else if g.inferred {
                    "First appearance order   /   Calls unverified"
                } else {
                    "Parent span links"
                },
                t.accent,
            ));
            ui.label(small(
                format!(
                    "   {} components    /    {} events",
                    g.nodes.len(),
                    g.events.len()
                ),
                t.muted,
            ));
            if let Some((a, b)) = g.bounds() {
                ui.label(small(format!("   /    {} ms observed", b - a), t.muted))
                    .on_hover_text("Elapsed time between the first and last timestamped events");
            }
            if self.flow.limited {
                ui.label(small("First 5,000 IDs indexed", t.levels[1]));
            }
            if g.truncated {
                ui.label(small(
                    "Partial diagram: 64 components or 4,096 events reached",
                    t.levels[1],
                ));
            }
        });
        ui.add_space(6.);
        let h = (ui.available_height() * 0.48).clamp(130., 315.);
        Frame::NONE
            .fill(t.panel)
            .stroke(Stroke::new(1_f32, t.line))
            .corner_radius(12)
            .inner_margin(6)
            .show(ui, |ui| {
                if self.flow.timeline {
                    timeline(ui, g, &mut self.flow.selected, h, t, reveal);
                    return;
                }
                ScrollArea::both()
                    .id_salt(("graph", &g.id))
                    .max_height(h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        canvas(ui, g, &mut self.flow.selected, h, t, self.prefs.motion);
                    });
            });
        ui.add_space(12.);
        let node = &g.nodes[self.flow.selected];
        let facts: Vec<_> = g
            .events
            .iter()
            .filter(|e| e.component == node.name)
            .collect();
        let problem = facts
            .iter()
            .find(|e| e.event.level == 0)
            .or_else(|| facts.iter().find(|e| e.event.level == 1));
        ui.horizontal(|ui| {
            ui.heading(node.name.chars().take(32).collect::<String>());
            ui.label(txt(
                format!(
                    "{}   /   {}",
                    count(node.counts[0], "error"),
                    count(node.counts[1], "warning")
                ),
                t.muted,
            ));
        });
        ScrollArea::vertical()
            .id_salt(("evidence", &g.id, self.flow.selected))
            .show(ui, |ui| {
                if let Some(f) = problem {
                    let col = t.levels[f.event.level as usize];
                    Frame::NONE
                        .fill(t.bg.lerp_to_gamma(col, 0.09))
                        .stroke(Stroke::new(1_f32, t.bg.lerp_to_gamma(col, 0.36)))
                        .inner_margin(12)
                        .corner_radius(9)
                        .show(ui, |ui| {
                            ui.set_min_width((ui.available_width() - 2.).max(1.));
                            ui.horizontal(|ui| {
                                ui.label(small(
                                    if f.event.level == 0 {
                                        "FIRST ERROR"
                                    } else {
                                        "FIRST WARNING"
                                    },
                                    col,
                                ));
                                ui.label(small(f.event.time(), t.muted));
                                if button(ui, "Open event", t, false).clicked() {
                                    *reveal = Some(f.event.id())
                                }
                            });
                            ui.add(Label::new(txt(&f.message, t.fg).strong()).wrap());
                            if !f.detail.is_empty() {
                                ui.add(
                                    Label::new(RichText::new(&f.detail).monospace().color(t.muted))
                                        .wrap(),
                                );
                            }
                        });
                } else {
                    ui.label(txt(
                        "No error or warning recorded for this component.",
                        t.accent,
                    ));
                }
                ui.add_space(6.);

                for f in &facts {
                    let (r, res) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 29.), Sense::click());
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    if res.hovered() {
                        ui.painter().rect_filled(r, 5, t.raised);
                    }
                    paint(
                        ui,
                        r.left_center(),
                        f.event.time(),
                        t.muted,
                        13.,
                        true,
                        113.,
                    );
                    paint(
                        ui,
                        r.left_center() + vec2(118., 0.),
                        LEVELS[f.event.level as usize],
                        t.levels[f.event.level as usize],
                        13.,
                        false,
                        58.,
                    );
                    paint(
                        ui,
                        r.left_center() + vec2(176., 0.),
                        &f.message,
                        t.fg,
                        13.,
                        true,
                        r.width() - 184.,
                    );
                    accessible(
                        ui,
                        &res,
                        || {
                            format!(
                                "{}, {}, {}",
                                f.event.time(),
                                LEVELS[f.event.level as usize],
                                f.message
                            )
                        },
                        t,
                    );
                    if res
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(&f.message)
                        .clicked()
                    {
                        *reveal = Some(f.event.id())
                    }
                }
            });
    }
}
fn count(n: usize, name: &str) -> String {
    format!("{n} {name}{}", if n == 1 { "" } else { "s" })
}
fn layout(g: &Graph) -> Vec<(usize, usize)> {
    let mut depth = vec![0; g.nodes.len()];
    // Assign each component its shortest distance from a root. Break cycles deterministically.
    let mut seen = vec![false; depth.len()];
    let mut queue = std::collections::VecDeque::new();
    for (i, v) in seen.iter_mut().enumerate() {
        if !g.edges.iter().any(|&(_, b)| b == i) {
            *v = true;
            queue.push_back(i)
        }
    }
    loop {
        while let Some(i) = queue.pop_front() {
            for &(_, b) in g.edges.iter().filter(|&&(a, _)| a == i) {
                if !seen[b] {
                    depth[b] = depth[i] + 1;
                    seen[b] = true;
                    queue.push_back(b)
                }
            }
        }
        let Some(i) = seen.iter().position(|v| !*v) else {
            break;
        };
        seen[i] = true;
        queue.push_back(i)
    }
    let mut slots = vec![0; depth.len()];
    depth
        .into_iter()
        .map(|d| {
            let slot = slots[d];
            slots[d] += 1;
            (d, slot)
        })
        .collect()
}
fn canvas(ui: &mut Ui, g: &Graph, selected: &mut usize, h: f32, t: Theme, motion: bool) {
    let grid = layout(g);
    let cols = 1 + grid.iter().map(|v| v.0).max().unwrap_or(0);
    let rows = 1 + grid.iter().map(|v| v.1).max().unwrap_or(0);
    let width = ui.available_width().max(cols as f32 * 202.);
    let height = h.max(rows as f32 * 78.);
    let compact = height / (rows as f32) < 99.;
    let node_width = (width / cols as f32 - 42.).clamp(152., 184.);
    let (r, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let p = ui.painter_at(r);
    let clip = p.clip_rect();
    for i in 0..=(clip.width() / 20.) as usize {
        for j in 0..=(clip.height() / 20.) as usize {
            p.circle_filled(
                clip.min + vec2(i as f32 * 20. + 8., j as f32 * 20. + 8.),
                1.,
                t.line,
            );
        }
    }
    let boxes: Vec<_> = grid
        .iter()
        .map(|&(d, row)| {
            let count = grid.iter().filter(|v| v.0 == d).count();
            let center = r.min
                + vec2(
                    width * (d as f32 + 0.5) / cols as f32,
                    height * (row as f32 + 0.5) / count as f32,
                );
            Rect::from_center_size(center, vec2(node_width, if compact { 66. } else { 85. }))
        })
        .collect();
    let time = ui.input(|i| i.time) as f32;
    for &(a, b) in &g.edges {
        let (start, end) = if boxes[b].center().x > boxes[a].center().x {
            (boxes[a].right_center(), boxes[b].left_center())
        } else {
            (boxes[a].center_bottom(), boxes[b].center_top())
        };
        let dx = (end.x - start.x) * 0.5;
        let c1 = start + vec2(dx, 0.);
        let c2 = end - vec2(dx, 0.);
        let point = |u: f32| {
            let v = 1. - u;
            (start.to_vec2() * v.powi(3)
                + c1.to_vec2() * 3. * v * v * u
                + c2.to_vec2() * 3. * v * u * u
                + end.to_vec2() * u.powi(3))
            .to_pos2()
        };
        let active = a == *selected || b == *selected;
        let color = if active { t.accent } else { t.muted };
        p.add(Shape::line(
            (0..=32).map(|i| point(i as f32 / 32.)).collect(),
            Stroke::new(1.6f32, color.gamma_multiply(0.65)),
        ));
        let dir = (end - point(0.94)).normalized();
        p.add(Shape::convex_polygon(
            vec![
                end,
                end - dir * 8. + dir.rot90() * 4.,
                end - dir * 8. - dir.rot90() * 4.,
            ],
            color,
            Stroke::NONE,
        ));
        if motion && active {
            let dot = point((time * 0.53).fract());
            p.circle_filled(dot, 6., color.gamma_multiply(0.2));
            p.circle_filled(dot, 2.8, color);
            ui.ctx().request_repaint_after(Duration::from_millis(30))
        }
    }
    for (i, n) in g.nodes.iter().enumerate() {
        let rect = boxes[i];
        let res = ui.interact(rect, ui.id().with(("component", i)), Sense::click());
        if res.clicked() {
            *selected = i
        }
        let on = *selected == i;
        let k = if n.counts[0] > 0 {
            0
        } else if n.counts[1] > 0 {
            1
        } else {
            2
        };
        let col = if k == 2 { t.accent } else { t.levels[k] };
        let f = if motion {
            ui.ctx()
                .animate_bool(res.id.with("lift"), on || res.hovered())
        } else {
            u8::from(on || res.hovered()) as f32
        };
        let rect = rect.translate(vec2(0., -2. * f));
        p.rect_filled(rect.expand(5. * f), 14, col.gamma_multiply(0.11 * f));
        p.rect_filled(rect, 10, t.raised.lerp_to_gamma(col, 0.055 + f * 0.05));
        p.rect_stroke(
            rect,
            10,
            Stroke::new(
                1. + f,
                if on {
                    col
                } else {
                    t.line.lerp_to_gamma(col, 0.4)
                },
            ),
            StrokeKind::Inside,
        );
        let origin = rect.min;
        let label_y = if compact { 14. } else { 19. };
        p.circle_filled(origin + vec2(18., label_y), 4., col);
        paint(
            ui,
            origin + vec2(30., label_y),
            ["ERROR", "WARNING", "NO ERRORS"][k],
            col,
            11.5,
            false,
            140.,
        );
        paint(
            ui,
            origin + vec2(14., if compact { 32. } else { 42. }),
            &n.name,
            t.fg,
            16.,
            false,
            node_width - 24.,
        );
        paint(
            ui,
            origin + vec2(14., if compact { 52. } else { 65. }),
            format!(
                "{}   /   {}",
                count(n.counts.iter().sum::<usize>(), "event"),
                count(n.counts[0], "error")
            ),
            t.muted,
            12.,
            false,
            155.,
        );
        accessible(
            ui,
            &res,
            || {
                format!(
                    "{}, {} events, {} errors, {} warnings",
                    n.name,
                    n.counts.iter().sum::<usize>(),
                    n.counts[0],
                    n.counts[1]
                )
            },
            t,
        );
        res.on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(&n.name);
    }
}

fn timeline(
    ui: &mut Ui,
    g: &Graph,
    selected: &mut usize,
    height: f32,
    t: Theme,
    reveal: &mut Option<engine::Id>,
) {
    let timed = g
        .bounds()
        .filter(|(a, b)| a < b && g.events.iter().all(|f| f.event.dated));
    let map = |i: usize| match timed {
        Some((a, b)) => (g.events[i].event.sort - a) as f32 / (b - a) as f32,
        None => i as f32 / (g.events.len() - 1).max(1) as f32,
    };
    let lane = ((height - 38.) / g.nodes.len() as f32).clamp(28., 62.);
    ScrollArea::vertical()
        .id_salt(("lanes", &g.id))
        .max_height(height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let (r, _) = ui.allocate_exact_size(
                vec2(ui.available_width(), 38. + lane * g.nodes.len() as f32),
                Sense::hover(),
            );
            let p = ui.painter_at(r);
            let start = r.left() + 171.;
            let width = r.right() - start - 40.;
            let x = |ratio: f32| start + ratio * width;
            paint(
                ui,
                r.min + vec2(12., 17.),
                if timed.is_some() {
                    "ELAPSED TIME"
                } else {
                    "EVENT ORDER"
                },
                t.muted,
                12.,
                false,
                145.,
            );
            for i in 0..=4 {
                let ratio = i as f32 / 4.;
                let label = match timed {
                    Some((a, b)) => format!("{} ms", (b - a) * i / 4),
                    None => format!("#{}", 1 + (g.events.len() - 1) * i as usize / 4),
                };
                p.text(
                    pos2(x(ratio), r.top() + 17.),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::monospace(12.),
                    t.muted,
                );
                p.vline(
                    x(ratio),
                    r.top() + 34. ..=r.bottom(),
                    Stroke::new(1_f32, t.line),
                );
            }
            for (row, node) in g.nodes.iter().enumerate() {
                let rect = Rect::from_min_size(
                    r.min + vec2(0., 35. + row as f32 * lane),
                    vec2(r.width(), lane - 4.),
                );
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                let res = ui.interact(rect, ui.id().with(("lane", row)), Sense::click());
                let y = rect.center().y;
                if *selected == row || res.hovered() {
                    p.rect_filled(rect, 7, if *selected == row { t.sel } else { t.raised });
                }
                paint(
                    ui,
                    rect.left_center() + vec2(12., if lane < 44. { 0. } else { -8. }),
                    &node.name,
                    t.fg,
                    14.,
                    false,
                    142.,
                );
                if lane >= 44. {
                    paint(
                        ui,
                        rect.left_center() + vec2(12., 10.),
                        count(node.counts.iter().sum(), "event"),
                        t.muted,
                        12.,
                        false,
                        142.,
                    );
                }
                let points: Vec<_> = g
                    .events
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.component == node.name)
                    .collect();
                let left = x(map(points.first().unwrap().0));
                let right = x(map(points.last().unwrap().0));
                p.hline(start..=x(1.), y, Stroke::new(1_f32, t.line));
                p.hline(
                    left..=right,
                    y,
                    Stroke::new(3_f32, t.accent.gamma_multiply(0.55)),
                );
                let mut hit = None;
                let mut distance = 11.;
                for (i, f) in points {
                    let at = pos2(x(map(i)), y);
                    let col = t.levels[f.event.level as usize];
                    let radius = if f.event.level <= 1 { 6.5 } else { 5. };
                    if f.event.level == 0 {
                        p.circle_filled(at, 12., col.gamma_multiply(0.22));
                    }
                    p.circle_filled(at, radius + 1.5, t.bg);
                    p.circle_filled(at, radius, col);
                    if let Some(pos) = res.hover_pos()
                        && pos.distance(at) < distance
                    {
                        distance = pos.distance(at);
                        hit = Some((at, f));
                    }
                }
                if res.clicked() {
                    *selected = row;
                    if let Some((_, f)) = hit {
                        *reveal = Some(f.event.id())
                    }
                }
                accessible(ui, &res, || format!("{} timeline", node.name), t);
                let res = res.on_hover_cursor(CursorIcon::PointingHand);
                if let Some((at, f)) = hit {
                    p.circle_stroke(at, 10., Stroke::new(1.5_f32, t.fg));
                    res.on_hover_text(format!(
                        "{}  •  {}\n{}\nClick to open event",
                        f.event.time(),
                        LEVELS[f.event.level as usize],
                        f.message
                    ));
                } else {
                    res.on_hover_text(format!("Inspect {}", node.name));
                }
            }
        });
}

#[test]
fn marker_opens_its_exact_source_event() {
    let ctx = Context::default();
    let mut flow = crate::flow::Flow::default();
    flow.start(crate::demo::demo(), None, ctx.clone());
    let start = Instant::now();
    while flow.busy() {
        flow.poll();
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(4));
    }
    let graph = flow.graph.take().unwrap();
    let mut selected = 3;
    let mut reveal = None;
    let mut pos = Pos2::ZERO;
    for step in 0..3 {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200., 650.))),
            ..Default::default()
        };
        if step > 0 {
            input.events.push(eframe::egui::Event::PointerMoved(pos));
            input.events.push(eframe::egui::Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: step == 1,
                modifiers: Modifiers::NONE,
            });
        }
        let _ = ctx.run(input, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                pos = ui.cursor().min + vec2(171., 64.);
                timeline(
                    ui,
                    &graph,
                    &mut selected,
                    300.,
                    Theme::new(false),
                    &mut reveal,
                );
            });
        });
    }
    assert_eq!(selected, 0);
    assert_eq!(reveal, Some(graph.events[0].event.id()));
}
