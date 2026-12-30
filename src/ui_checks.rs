use super::*;
use eframe::egui::Event as Input;
struct Screen {
    app: App,
    ctx: Context,
    out: FullOutput,
    size: Vec2,
}
impl Screen {
    fn new(flow: bool) -> Self {
        let ctx = Context::default();
        ctx.enable_accesskit();
        let mut app = App::new(ctx.clone());
        app.prefs = Default::default();
        app.prefs.motion = false;
        let start = Instant::now();
        while app.flow.busy() || app.busy {
            app.flow.poll();
            app.poll(&ctx);
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(4));
        }
        app.flow.open = flow;
        let mut s = Self {
            app,
            ctx,
            out: Default::default(),
            size: vec2(1280., 820.),
        };
        s.frame(vec![]);
        s.frame(vec![]);
        s
    }
    fn frame(&mut self, events: Vec<Input>) {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            events,
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(1.5);
        self.out = self.ctx.run(input, |ctx| {
            self.app.keys(ctx);
            self.app.draw(ctx)
        });
    }
    fn text(&self, word: &str) -> Option<Rect> {
        self.out.shapes.iter().find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text().contains(word) => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
    }
    fn has_label(&self, word: &str) -> bool {
        self.out
            .platform_output
            .accesskit_update
            .as_ref()
            .unwrap()
            .nodes
            .iter()
            .any(|(_, n)| n.label().is_some_and(|v| v.contains(word)))
    }
    fn key(&mut self, key: Key) {
        self.frame(vec![Input::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
    }
    fn click(&mut self, word: &str) {
        let pos = self
            .text(word)
            .unwrap_or_else(|| panic!("missing {word}"))
            .center();
        self.pointer(pos, pos)
    }
    fn pointer(&mut self, pos: Pos2, end: Pos2) {
        self.frame(vec![
            Input::PointerMoved(pos),
            Input::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ]);
        self.frame(vec![Input::PointerMoved(end)]);
        self.frame(vec![Input::PointerButton {
            pos: end,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }]);
        self.frame(vec![]);
    }
}
#[test]
fn bookmark_feedback() {
    let mut s = Screen::new(false);
    let pos = s.text("14:00:00.017").unwrap().center();
    s.frame(vec![Input::PointerMoved(pos)]);
    assert!(s.text("☆").is_some() && s.text("★").is_none());
    s.app.marks.insert(s.app.index.events[0].id());
    s.frame(vec![]);
    assert!(s.text("★").is_some());
}
#[test]
fn escape_layers() {
    let mut s = Screen::new(true);
    s.app.help = true;
    s.key(Key::Escape);
    assert!(!s.app.help && s.app.flow.open)
}
#[test]
fn close_confirmation() {
    let mut s = Screen::new(false);
    s.app.marks.insert(s.app.index.events[0].id());
    s.click("Close all");
    assert_eq!(s.app.marks.len(), 1);
    assert!(!s.app.sources.is_empty());
    s.key(Key::Escape);
    s.frame(vec![]);
    s.frame(vec![]);
    assert_eq!(s.app.marks.len(), 1);
    s.click("Close all");
    s.frame(vec![]);
    s.click("Close files");
    assert!(s.app.sources.is_empty());
}
#[test]
fn custom_background_contrast() {
    let mut s = Screen::new(false);
    for light in [true, false] {
        for bg in [[255; 3], [0; 3], [120; 3], [170, 50, 200]] {
            s.app.prefs.light = light;
            s.app.prefs.colors[light as usize][5] = Some(bg);
            s.frame(vec![]);
            let fg = s.ctx.style().visuals.override_text_color.unwrap();
            let lum = |c: Color32| {
                let f = Rgba::from(c);
                0.2126 * f.r() + 0.7152 * f.g() + 0.0722 * f.b()
            };
            let a = lum(fg);
            let b = lum(Color32::from_rgb(bg[0], bg[1], bg[2]));
            assert!(
                (a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5,
                "{bg:?} {fg:?}"
            );
        }
    }
}
#[test]
fn sidebar_labels() {
    assert!(Screen::new(false).has_label("All events"))
}
#[test]
fn row_labels() {
    assert!(Screen::new(false).has_label("14:00:00.017"))
}
#[test]
fn component_labels() {
    assert!(Screen::new(true).has_label("PostgreSQL, 4 events"))
}
#[test]
fn evidence_labels() {
    assert!(Screen::new(true).has_label("Authorizing payment"))
}
#[test]
fn resize_source() {
    let mut s = Screen::new(false);
    let pos = s.text("MESSAGE").unwrap().left_center();
    let drag = pos - vec2(7., 0.);
    s.pointer(drag, drag + vec2(55., 0.));
    assert!(s.text("MESSAGE").unwrap().left() > pos.x + 40.);
}
#[test]
fn full_source_tooltip() {
    let mut s = Screen::new(false);
    s.app.sources[0].path = "long-filename-for-gateway.log".into();
    s.frame(vec![]);
    let pos = s.text("long-filename-for-gateway.log").unwrap().center();
    s.frame(vec![Input::PointerMoved(pos2(
        472.,
        s.text("14:00:00.017").unwrap().center().y,
    ))]);
    assert!(
        s.has_label("long-filename-for-gateway.log, 14:00:00.017"),
        "{pos:?}"
    );
}
#[test]
fn conditional_clear() {
    let mut s = Screen::new(false);
    assert!(s.text("×").is_none());
    s.app.filter.text = "pay".into();
    s.frame(vec![]);
    assert!(s.text("×").is_some());
}
#[test]
fn status_shortcuts() {
    let mut s = Screen::new(false);
    s.click("Shortcuts");
    assert!(s.app.help)
}
#[test]
fn minimum_size() {
    let mut s = Screen::new(false);
    s.size = vec2(900., 580.);
    s.app.filter.text = "ok".into();
    s.app.selected = Some(9);
    let e = s.app.index.events[9];
    s.app
        .cache
        .insert(e, r#"{"trace_id":"sample","message":"timeout"}"#.into());
    s.app.sources[1].path = "extremely-long-source-file.jsonl".into();
    for mode in 0..4 {
        s.app.flow.open = mode == 1 || mode == 2;
        s.app.flow.timeline = mode == 2;
        s.app.settings = mode == 3;
        for _ in 0..3 {
            s.frame(vec![])
        }
        assert_eq!(s.out.pixels_per_point, 1.5);
        for item in &s.out.shapes {
            if let Shape::Text(text) = &item.shape {
                if [
                    "Raw",
                    "Context",
                    "Trace flow",
                    "Bookmark",
                    "Copy",
                    "Open event",
                    "Reload",
                    "Appearance",
                    "Save appearance",
                    "Event stream",
                    "Next error",
                    "Show diagram",
                    "Copy report",
                    "Errors only",
                    "Close all",
                ]
                .contains(&text.galley.text())
                {
                    let rect = text.galley.rect.translate(text.pos.to_vec2());
                    assert!(
                        item.clip_rect.expand(1.).contains_rect(rect)
                            && rect.right() <= 901.
                            && rect.left() >= -1.
                            && rect.bottom() <= 581.,
                        "{} {mode} {rect:?} {:?}",
                        text.galley.text(),
                        item.clip_rect
                    )
                }
            }
        }
    }
}

impl Screen {
    fn tab_activate(&mut self, label: &str) {
        for _ in 0..55 {
            let mut events = vec![];
            for pressed in [true, false] {
                events.push(Input::Key {
                    key: Key::Tab,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                })
            }
            self.frame(events);
            let update = self.out.platform_output.accesskit_update.as_ref().unwrap();
            if let Some((_, n)) = update
                .nodes
                .iter()
                .find(|(id, n)| *id == update.focus && n.label().is_some_and(|l| l.contains(label)))
            {
                let b = n.bounds().unwrap();
                assert!(self.out.shapes.iter().any(|item|matches!(&item.shape,Shape::Rect(r) if r.stroke.width>=2.&& (r.rect.width()-(b.x1-b.x0)as f32).abs()<9.)),"No focus ring for {label}");
                self.key(Key::Enter);
                return;
            }
        }
        panic!("Could not tab to {label}");
    }
}
#[test]
fn tab_sidebar() {
    let mut s = Screen::new(false);
    s.tab_activate("Bookmarks");
    assert!(s.app.filter.marks.is_some());
}
#[test]
fn tab_rows() {
    let mut s = Screen::new(false);
    s.tab_activate("14:00:00.017");
    assert_eq!(s.app.selected, Some(0));
}
#[test]
fn tab_diagram() {
    let mut s = Screen::new(true);
    s.tab_activate("PostgreSQL, 4 events");
    assert_eq!(s.app.flow.selected, 2);
}
#[test]
fn tab_trace_events() {
    let mut s = Screen::new(true);
    s.tab_activate("Authorizing payment");
    assert!(!s.app.flow.open);
}
#[test]
fn stream_states() {
    let mut s = Screen::new(false);
    s.app.index = Default::default();
    s.app.busy = true;
    s.frame(vec![]);
    assert!(s.text("Reading logs").is_some());
    s.app.busy = false;
    s.frame(vec![]);
    assert!(s.text("No events").is_some());
    Arc::make_mut(&mut s.app.index).counts[1] = 10;
    s.frame(vec![]);
    assert!(s.text("No matching events").is_some());
    s.app.notice = "Cannot open fixture".into();
    Arc::make_mut(&mut s.app.index)
        .errors
        .push(s.app.notice.clone());
    s.frame(vec![]);
    assert!(s.text("Cannot open fixture").is_some() && s.text("No matching events").is_none());
    s.app.sources.clear();
    s.frame(vec![]);
    assert!(s.text("Drop logs").is_some());
}
#[test]
fn flow_states() {
    let mut s = Screen::new(true);
    s.app.flow.graph.as_mut().unwrap().truncated = true;
    s.frame(vec![]);
    assert!(s.text("Partial diagram").is_some());
    s.app.flow.graph = None;
    s.frame(vec![]);
    assert!(s.text("No matching trace").is_some());
    s.app.flow.catalog.clear();
    s.frame(vec![]);
    assert!(s.text("No trace IDs").is_some());
    s.app.flow.error = "Read failed".into();
    s.frame(vec![]);
    assert!(s.text("Read failed").is_some());
    s.app.flow.start(s.app.sources.clone(), None, s.ctx.clone());
    s.frame(vec![]);
    assert!(s.text("Reading trace IDs").is_some());
}
#[test]
fn partial_stream() {
    let mut s = Screen::new(false);
    Arc::make_mut(&mut s.app.index)
        .errors
        .push("failed source".into());
    s.frame(vec![]);
    assert!(s.text("Partial results").is_some());
    assert!(s.text("14:00:00.017").is_some());
}

#[test]
fn all_sample_nodes_visible_at_minimum() {
    let mut s = Screen::new(true);
    s.size = vec2(900., 580.);
    for _ in 0..3 {
        s.frame(vec![])
    }
    let update = s.out.platform_output.accesskit_update.as_ref().unwrap();
    for name in ["API gateway", "Checkout", "PostgreSQL", "Payments"] {
        let rect = update
            .nodes
            .iter()
            .find(|(_, n)| {
                n.label()
                    .is_some_and(|l| l.starts_with(&format!("{name},")))
            })
            .unwrap()
            .1
            .bounds()
            .unwrap();
        assert!(
            rect.x1 <= 900. && rect.y1 <= s.text("FIRST ERROR").unwrap().top() as f64 - 24.,
            "{name} {rect:?}"
        );
    }
}

#[test]
fn compact_controls() {
    let mut s = Screen::new(true);
    s.size = vec2(900., 580.);
    s.app.flow.timeline = true;
    for _ in 0..3 {
        s.frame(vec![])
    }
    for name in ["Other", "Payments timeline"] {
        let update = s.out.platform_output.accesskit_update.as_ref().unwrap();
        let node = update
            .nodes
            .iter()
            .find(|(_, n)| n.label().is_some_and(|l| l.starts_with(name)));
        let b = node
            .unwrap_or_else(|| panic!("missing {name}"))
            .1
            .bounds()
            .unwrap();
        let y = if name == "Other" {
            545.
        } else {
            s.text("FIRST ERROR").unwrap().top() as f64 - 45.
        };
        assert!(b.y1 < y, "{name} at {b:?}");
    }
}
#[test]
fn jump_aligns_row() {
    let mut s = Screen::new(false);
    s.size = vec2(900., 580.);
    s.app.goto(9);
    for _ in 0..3 {
        s.frame(vec![])
    }
    let top = s.text("TIME").unwrap().center().y + 15.5;
    let y = s
        .out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == "14:00:04.564" && t.pos.x < 260. => {
                Some(t.galley.rect.translate(t.pos.to_vec2()).center().y)
            }
            _ => None,
        })
        .unwrap();
    assert!(
        ((y - top - 15.5) / 31. - ((y - top - 15.5) / 31.).round()).abs() < 0.06,
        "{top} {y}"
    );
}

#[test]
fn esc_with_settings_in_front_of_help() {
    let mut s = Screen::new(true);
    s.app.help = true;
    s.frame(vec![]);
    s.click("Appearance");
    assert!(s.app.settings);
    s.key(Key::Escape);
    assert!(!s.app.settings && s.app.flow.open);
}
#[test]
fn text_entry_keeps_copy() {
    let mut s = Screen::new(false);
    s.app.selected = Some(0);
    let e = s.app.index.events[0];
    s.app.cache.insert(e, "event text".into());
    s.app.focus = true;
    s.app.filter.text = "query".into();
    s.frame(vec![]);
    s.frame(vec![Input::Copy]);
    assert!(
        !s.out
            .platform_output
            .commands
            .iter()
            .any(|c| matches!(c,OutputCommand::CopyText(v) if v=="event text"))
    );
}
#[test]
fn bookmark_glyphs_available() {
    let s = Screen::new(false);
    s.ctx.fonts(|fonts| {
        for glyph in ['☆', '★'] {
            assert!(
                fonts.has_glyph(&FontId::proportional(14.), glyph),
                "{glyph}"
            );
        }
    });
}
#[test]
fn compact_detail_controls_do_not_overlap() {
    let mut s = Screen::new(false);
    s.size = vec2(900., 580.);
    s.app.selected = Some(9);
    s.app.filter.text = "ok".into();
    let e = s.app.index.events[9];
    s.app
        .cache
        .insert(e, r#"{"trace_id":"sample","message":"timeout"}"#.into());
    s.app.sources[1].path = "WWWWWWWWWWWWWWWWWWWW.log".into();
    for _ in 0..3 {
        s.frame(vec![]);
    }
    let raw = s.text("Raw").unwrap();
    let time = s
        .out
        .shapes
        .iter()
        .find_map(|it| match &it.shape {
            Shape::Text(t) if t.galley.text() == "14:00:04.564" && t.pos.y > 390. => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
        .unwrap();
    assert!(time.right() + 4. < raw.left(), "{time:?} {raw:?}");
}

#[test]
fn background_contrast_at_low_opacity() {
    let mut s = Screen::new(false);
    s.app.prefs.opacity = 75;
    for gray in [30u8, 95, 116, 119, 128, 180, 230] {
        s.app.prefs.colors[0][5] = Some([gray; 3]);
        s.frame(vec![]);
        let v = &s.ctx.style().visuals;
        let fg = v.override_text_color.unwrap();
        let lum = |c: Color32| {
            let f = Rgba::from(c);
            0.2126 * f.r() + 0.7152 * f.g() + 0.0722 * f.b()
        };
        for bg in [v.extreme_bg_color, v.panel_fill, v.selection.bg_fill] {
            let channel = |x: u8| {
                if lum(fg) > 0.18 {
                    x.saturating_add(255 - bg.a())
                } else {
                    x
                }
            };
            let a = lum(fg);
            let b = lum(Color32::from_rgb(
                channel(bg.r()),
                channel(bg.g()),
                channel(bg.b()),
            ));
            assert!(
                (a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5,
                "{gray} {bg:?} {fg:?}"
            );
        }
    }
}
