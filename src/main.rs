#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod appearance;
mod demo;
mod engine;
mod flow;
mod parse;
#[cfg(feature = "readme-shots")]
mod screenshots;
#[cfg(test)]
mod ui_checks;
mod view;
use eframe::egui::*;
use engine::Event;
use engine::*;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, atomic::Ordering, mpsc},
    time::{Duration, Instant},
};
fn logo() -> IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/traceview.png"))
        .expect("valid embedded TraceView logo")
}
fn capturing() -> bool {
    cfg!(feature = "readme-shots")
        && std::env::args_os()
            .nth(1)
            .is_some_and(|s| s == "--readme-shots")
}
const PANIC_MESSAGE: &str =
    "TraceView encountered an unexpected error. Restart the app and reopen your logs.";
fn notify(message: &str) {
    static SHOWING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !SHOWING.swap(true, Ordering::SeqCst) {
        rfd::MessageDialog::new()
            .set_title("TraceView error")
            .set_level(rfd::MessageLevel::Error)
            .set_description(message)
            .show();
    }
}
fn launch(run: impl FnOnce() -> eframe::Result<()>, notify: impl Fn(&str)) -> eframe::Result<()> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => {
            notify(&format!(
                "TraceView could not open the display. Check OpenGL support and your graphics driver.\n\n{e}"
            ));
            Err(e)
        }
        Err(payload) => {
            notify(PANIC_MESSAGE);
            std::panic::resume_unwind(payload)
        }
    }
}
fn main() -> eframe::Result<()> {
    // Show the dialog before unwinding, including worker failures and OS callbacks.
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        notify(PANIC_MESSAGE)
    }));
    launch(run, notify)
}
fn run() -> eframe::Result<()> {
    let viewport = ViewportBuilder::default()
        .with_transparent(true)
        .with_inner_size([1280., 820.])
        .with_min_inner_size([900., 580.])
        .with_icon(logo());
    eframe::run_native(
        "TraceView",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(App::new(cc.egui_ctx.clone())))),
    )
}
struct App {
    #[cfg(feature = "readme-shots")]
    shots: screenshots::Capture,
    logo: Option<TextureHandle>,
    sources: Vec<Source>,
    index: Arc<Index>,
    full: Option<Arc<Index>>,
    engine: Engine,
    filter: Filter,
    marks: HashSet<engine::Id>,
    pending: Option<Instant>,
    busy: bool,
    tailing: bool,
    follow: bool,
    last: Instant,
    selected: Option<usize>,
    jump: Option<usize>,
    anchor: Option<engine::Id>,
    cache: HashMap<Event, String>,
    page_tx: mpsc::Sender<Vec<Page>>,
    epoch: usize,
    page_rx: mpsc::Receiver<(usize, Event, String)>,
    requested: Vec<Event>,
    prefs: appearance::Appearance,
    settings: bool,
    flow: flow::Flow,
    raw: bool,
    help: bool,
    confirm_close: bool,
    columns: [f32; 3],
    notice: String,
    focus: bool,
    load_tx: mpsc::Sender<(Vec<PathBuf>, String)>,
    load_rx: mpsc::Receiver<(Vec<PathBuf>, String)>,
}
impl App {
    fn new(ctx: Context) -> Self {
        #[cfg(windows)]
        if let Some(root) = std::env::var_os("WINDIR") {
            let mut fonts = FontDefinitions::default();
            for (file, family) in [
                ("segoeui.ttf", FontFamily::Proportional),
                ("consola.ttf", FontFamily::Monospace),
            ] {
                if let Ok(data) = std::fs::read(PathBuf::from(&root).join("Fonts").join(file)) {
                    fonts
                        .font_data
                        .insert(file.into(), FontData::from_owned(data).into());
                    fonts
                        .families
                        .get_mut(&family)
                        .unwrap()
                        .insert(0, file.into());
                }
            }
            ctx.set_fonts(fonts);
        }
        let (page_tx, page_rx) = pages(ctx.clone());
        let (load_tx, load_rx) = mpsc::channel();
        let mut a = Self {
            #[cfg(feature = "readme-shots")]
            shots: Default::default(),
            logo: None,
            sources: vec![],
            index: Default::default(),
            full: None,
            engine: Engine::new(ctx.clone()),
            filter: Default::default(),
            marks: Default::default(),
            pending: None,
            busy: false,
            tailing: false,
            follow: false,
            last: Instant::now(),
            selected: None,
            jump: None,
            anchor: None,
            cache: Default::default(),
            page_tx,
            epoch: 0,
            page_rx,
            requested: vec![],
            prefs: appearance::Appearance::load(),
            settings: false,
            flow: Default::default(),
            raw: false,
            help: false,
            confirm_close: false,
            columns: [0.; 3],
            notice: String::new(),
            focus: false,
            load_tx,
            load_rx,
        };
        let paths: Vec<_> = if cfg!(test) || capturing() {
            Vec::new()
        } else {
            std::env::args_os().skip(1).map(PathBuf::from).collect()
        };
        if paths.is_empty() {
            a.sources = demo::demo();
            a.open_flow(None, &ctx);
            a.refresh(false)
        } else {
            a.load(paths, ctx)
        }
        a
    }
    fn sample(&self) -> bool {
        self.sources.first().is_some_and(|s| s.sample.is_some())
    }
    fn load(&self, paths: Vec<PathBuf>, ctx: Context) {
        let tx = self.load_tx.clone();
        std::thread::spawn(move || {
            let mut files = vec![];
            let mut msg = String::new();
            for path in paths {
                if path.is_dir() {
                    match std::fs::read_dir(&path) {
                        Ok(dir) => {
                            for entry in dir.flatten() {
                                let p = entry.path();
                                if p.is_file()
                                    && p.extension().is_some_and(|x| {
                                        matches!(
                                            x.to_string_lossy().to_lowercase().as_str(),
                                            "log" | "txt" | "out" | "json" | "jsonl" | "ndjson"
                                        )
                                    })
                                {
                                    files.push(p)
                                }
                            }
                        }
                        Err(e) => msg = e.to_string(),
                    }
                } else {
                    files.push(path)
                }
            }
            files.sort();
            files.dedup();
            if files.is_empty() && msg.is_empty() {
                msg = "No supported log files in this folder".into()
            }
            let _ = tx.send((files, msg));
            ctx.request_repaint()
        });
    }
    fn open(&self, folder: bool, ctx: &Context) {
        let d = rfd::FileDialog::new();
        let paths = if folder {
            d.pick_folder().map(|p| vec![p])
        } else {
            d.pick_files()
        };
        if let Some(paths) = paths {
            self.load(paths, ctx.clone())
        }
    }
    fn reset(&mut self) {
        self.flow = Default::default();
        self.marks.clear();
        self.filter = Default::default();
        self.index = Default::default();
        self.full = None;
        self.selected = None;
        self.anchor = None;
        self.jump = Some(0);
        self.epoch += 1;
        self.cache.clear();
        self.requested.clear();
        self.follow = false;
        self.notice.clear();
        self.refresh(false)
    }
    fn refresh(&mut self, tail: bool) {
        self.pending = None;
        if tail {
            self.full = None;
        }
        self.busy = true;
        self.tailing = tail;
        let id = self.engine.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let _ = self.engine.tx.send((
            id,
            Job {
                cached: self.full.clone(),
                sources: self.sources.clone(),
                filter: self.filter.clone(),
                base: tail.then(|| self.index.clone()),
            },
        ));
    }
    fn change(&mut self) {
        self.flow.open = false;
        self.follow = false;
        self.selected = None;
        self.jump = Some(0);
        self.anchor = None;
        self.pending = Some(Instant::now());
        self.engine.generation.fetch_add(1, Ordering::Relaxed);
    }
    fn mark(&mut self, e: Event) {
        if !self.marks.remove(&e.id()) {
            self.marks.insert(e.id());
        }
        if self.filter.marks.is_some() {
            self.filter.marks = Some(self.marks.clone());
            self.change()
        }
    }
    fn goto(&mut self, i: usize) {
        if i < self.index.events.len() {
            self.selected = Some(i);
            self.jump = Some(i);
            self.follow = false
        }
    }
    fn error(&mut self, reverse: bool) {
        let rows = &self.index.events;
        let n = rows.len();
        let start = self
            .selected
            .unwrap_or(if reverse { 0 } else { n.saturating_sub(1) });
        if let Some(i) = (1..=n)
            .map(|k| {
                if reverse {
                    (start + n - k) % n
                } else {
                    (start + k) % n
                }
            })
            .find(|&i| rows[i].level == 0)
        {
            self.goto(i)
        } else {
            self.notice = "No errors in these results".into()
        }
    }
    fn poll(&mut self, ctx: &Context) {
        let paths: Vec<_> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !paths.is_empty() {
            self.load(paths, ctx.clone())
        }
        while let Ok((paths, msg)) = self.load_rx.try_recv() {
            if !paths.is_empty() {
                if self.sample() {
                    self.sources.clear()
                }
                for path in paths {
                    if self.sources.len() < u16::MAX as usize
                        && !self.sources.iter().any(|s| s.path == path)
                    {
                        self.sources.push(Source { path, sample: None })
                    }
                }
                self.reset();
            }
            self.notice = msg;
        }
        while let Ok((id, result)) = self.engine.rx.try_recv() {
            if id != self.engine.generation.load(Ordering::Relaxed) {
                continue;
            }
            self.busy = false;
            self.last = Instant::now();
            if let Some(idx) = result {
                self.notice = idx.errors.join("  |  ");
                if let Some(id) = self.anchor.take() {
                    self.selected = idx.events.iter().position(|e| e.id() == id);
                    self.jump = self.selected;
                    if self.selected.is_none() {
                        self.notice="Event unavailable in this snapshot. Check the file or narrow the results.".into();
                    }
                }
                if self.follow {
                    self.jump = idx.events.len().checked_sub(1);
                    self.selected = None
                }
                if !idx.errors.is_empty() {
                    self.follow = false;
                    self.full = None;
                }
                if !self.tailing {
                    self.jump = self.selected.or(Some(0));
                }
                if self.tailing {
                    self.epoch += 1;
                    self.cache.clear();
                    self.requested.clear();
                }
                self.index = Arc::new(idx);
                if self.filter == Filter::default() && self.index.errors.is_empty() {
                    self.full = Some(self.index.clone())
                }
            }
        }
        if self.pending.is_some_and(|t| t.elapsed().as_millis() >= 180) {
            self.refresh(false)
        }
        if self.follow
            && !self.busy
            && self.pending.is_none()
            && self.index.errors.is_empty()
            && self.last.elapsed().as_millis() > 800
        {
            self.refresh(true)
        }
        if self.pending.is_some() || self.busy || self.follow {
            ctx.request_repaint_after(Duration::from_millis(80))
        }
        while let Ok((epoch, e, text)) = self.page_rx.try_recv() {
            if epoch != self.epoch {
                continue;
            }
            if self.cache.len() >= 450 {
                self.epoch += 1;
                self.cache.clear();
                self.requested.clear()
            }
            self.cache.insert(e, text);
        }
    }
    fn keys(&mut self, ctx: &Context) {
        let key = |k| ctx.input(|i| i.key_pressed(k));
        let cmd = ctx.input(|i| i.modifiers.command);
        let shift = ctx.input(|i| i.modifiers.shift);
        if self.confirm_close {
            return;
        }
        if key(Key::Escape) {
            if ctx.memory(|m| m.any_popup_open()) {
                return;
            }
            if self.settings
                && ctx
                    .top_layer_id()
                    .is_some_and(|layer| layer.id == eframe::egui::Id::new("appearance"))
            {
                self.settings = false;
                return;
            }
            if self.help {
                self.help = false;
                return;
            }
            if self.settings {
                self.settings = false;
                return;
            }
            if !self.notice.is_empty() {
                self.notice.clear();
                return;
            }
            if self.flow.open {
                self.flow.open = false;
                return;
            }
            self.selected = None;
            return;
        }
        if key(Key::F1) {
            self.help = !self.help
        }
        if cmd && key(Key::O) {
            self.open(shift, ctx)
        }
        if cmd && key(Key::Comma) {
            self.settings = !self.settings;
        }
        if cmd && (key(Key::F) || key(Key::K)) {
            self.flow.open = false;
            self.settings = false;
            self.help = false;
            self.focus = true
        }
        if cmd && key(Key::T) && !self.sources.is_empty() {
            self.open_flow(None, ctx)
        }
        if self.flow.open || self.settings || self.help {
            return;
        }
        if key(Key::F3) {
            self.error(shift)
        }
        if key(Key::F5) {
            self.flow = Default::default();
            self.full = None;
            self.epoch += 1;
            self.cache.clear();
            self.requested.clear();
            self.selected = None;
            self.refresh(false)
        }
        if ctx.memory(|m| m.has_focus(eframe::egui::Id::new("global_search"))) {
            return;
        }
        if key(Key::ArrowDown) {
            self.goto(self.selected.map_or(0, |i| i + 1))
        }
        if key(Key::ArrowUp) {
            self.goto(self.selected.unwrap_or(1).saturating_sub(1))
        }
        if key(Key::End) {
            self.goto(self.index.events.len().saturating_sub(1))
        }
        if key(Key::Home) {
            self.goto(0)
        }
        if let Some(e) = self
            .selected
            .and_then(|i| self.index.events.get(i))
            .copied()
        {
            if cmd && key(Key::B) {
                self.mark(e)
            }
            if (cmd && key(Key::C) || ctx.input(|i| i.events.contains(&eframe::egui::Event::Copy)))
                && let Some(s) = self.cache.get(&e)
            {
                ctx.copy_text(s.clone())
            }
        }
    }
}
impl eframe::App for App {
    #[cfg(feature = "readme-shots")]
    fn raw_input_hook(&mut self, _: &Context, input: &mut RawInput) {
        if !capturing() {
            return;
        }
        input
            .events
            .retain(|e| matches!(e, eframe::egui::Event::Screenshot { .. }));
        input.dropped_files.clear();
        input.hovered_files.clear();
    }
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.poll(ctx);
        self.flow.poll();
        self.keys(ctx);
        self.draw(ctx);
        #[cfg(feature = "readme-shots")]
        if capturing() {
            self.capture(ctx);
        }
    }
}

#[cfg(test)]
mod ui_tests {
    use super::*;
    #[test]
    fn flow_and_search_keyboard() {
        let ctx = Context::default();
        let mut app = App::new(ctx.clone());
        app.prefs = Default::default();
        let start = Instant::now();
        while app.flow.busy() || app.busy {
            app.flow.poll();
            app.poll(&ctx);
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(app.flow.open);
        assert_eq!(
            app.flow.graph.as_ref().unwrap().nodes[app.flow.selected].name,
            "Payments"
        );
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 580.))),
            ..Default::default()
        };
        let draw = |app: &mut App, input| {
            ctx.run(input, |ctx| {
                app.keys(ctx);
                app.draw(ctx);
            })
        };
        assert!(!draw(&mut app, input.clone()).shapes.is_empty());
        let mut search = input.clone();
        search.modifiers = Modifiers::COMMAND;
        search.events.push(eframe::egui::Event::Key {
            key: Key::K,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        });
        let _ = draw(&mut app, search);
        assert!(!app.flow.open);
        assert!(ctx.memory(|m| m.has_focus(eframe::egui::Id::new("global_search"))));
        app.settings = true;
        app.prefs.light = true;
        app.prefs.opacity = 85;
        app.prefs.motion = false;
        assert!(!draw(&mut app, input).shapes.is_empty());
    }

    #[test]
    fn copy_event() {
        let ctx = Context::default();
        let mut app = App::new(ctx.clone());
        app.flow.open = false;
        let e = Event {
            file: 0,
            start: 0,
            size: 4,
            level: 2,
            sort: 0,
            dated: false,
        };
        Arc::make_mut(&mut app.index).events.push(e);
        app.selected = Some(0);
        app.cache.insert(e, "line".into());
        let output = ctx.run(
            RawInput {
                events: vec![eframe::egui::Event::Copy],
                ..Default::default()
            },
            |ctx| app.keys(ctx),
        );
        assert!(
            output
                .platform_output
                .commands
                .iter()
                .any(|c| matches!(c,OutputCommand::CopyText(s) if s=="line"))
        );
    }

    #[test]
    fn follow_preserves_flow() {
        let ctx = Context::default();
        let mut app = App::new(ctx.clone());
        let wait = |app: &mut App| {
            let start = Instant::now();
            while app.flow.busy() || app.busy {
                app.flow.poll();
                app.poll(&ctx);
                assert!(start.elapsed() < Duration::from_secs(8));
                std::thread::sleep(Duration::from_millis(4));
            }
        };
        wait(&mut app);
        let id = app.flow.graph.as_ref().unwrap().id.clone();
        let catalog = app.flow.catalog.clone();
        let before = app.index.events.len();
        let mut data = app.sources[0].sample.clone().unwrap().to_vec();
        data.extend(b"INFO appended\n");
        app.sources[0].sample = Some(data.into());
        app.follow = true;
        app.refresh(true);
        wait(&mut app);
        assert_eq!(app.index.events.len(), before + 1);
        assert!(app.flow.open);
        assert_eq!(app.flow.catalog, catalog);
        assert_eq!(app.flow.graph.as_ref().unwrap().id, id);
    }

    #[test]
    fn trace_input_outline() {
        let ctx = Context::default();
        let mut app = App::new(ctx.clone());
        app.prefs = Default::default();
        let output = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 700.))),
                ..Default::default()
            },
            |ctx| app.draw(ctx),
        );
        let pos = output
            .shapes
            .iter()
            .find_map(|item| match &item.shape {
                Shape::Text(s) if s.galley.text().contains("Find or enter") => Some(s.pos),
                _ => None,
            })
            .unwrap();
        assert!(output.shapes.iter().any(|item|matches!(&item.shape,Shape::Rect(r) if r.rect.contains(pos)&&r.rect.width()<300.&&r.stroke.width==1.&&r.stroke.color.a()>0)));
    }

    #[test]
    fn accesskit_enabled() {
        let ctx = Context::default();
        ctx.enable_accesskit();
        assert!(
            ctx.run(Default::default(), |_| {})
                .platform_output
                .accesskit_update
                .is_some()
        );
    }
    #[test]
    fn render_error_dialog() {
        let shown = std::cell::Cell::new(false);
        let r = launch(
            || Err(eframe::Error::AppCreation("OpenGL unavailable".into())),
            |msg| shown.set(msg.contains("OpenGL") && msg.contains('\n')),
        );
        assert!(r.is_err() && shown.get());
    }
    #[test]
    fn panic_dialog() {
        let shown = std::cell::Cell::new(false);
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            launch(|| panic!("test only"), |msg| shown.set(!msg.is_empty()))
        }));
        assert!(shown.get());
    }
}
