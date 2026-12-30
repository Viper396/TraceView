// Developer-only capture of the bundled fixture, with no external input.
use super::*;
use eframe::icon_data::IconDataExt;

#[derive(Default)]
pub struct Capture {
    step: usize,
    frames: u8,
}

impl App {
    pub fn capture(&mut self, ctx: &Context) {
        assert!(self.sample());
        ctx.request_repaint_after(Duration::from_millis(40));
        if self.busy || self.flow.busy() {
            return;
        }
        let compact = std::env::args_os()
            .nth(2)
            .is_some_and(|arg| arg == "--minimum");
        let dir = if compact {
            "target/minimum"
        } else {
            "assets/screenshots"
        };
        if compact {
            ctx.set_pixels_per_point(1.5);
            if self.shots.frames == 2 {
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(900., 580.)));
            }
        }
        let names = ["trace-flow", "trace-timeline", "event-stream"];
        if self.shots.step >= names.len() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if let Some(img) = ctx.input(|input| {
            input.events.iter().find_map(|e| {
                if let eframe::egui::Event::Screenshot { image, .. } = e {
                    Some(image.clone())
                } else {
                    None
                }
            })
        }) {
            let data = IconData {
                width: img.width() as u32,
                height: img.height() as u32,
                rgba: img
                    .pixels
                    .iter()
                    .flat_map(|c| c.to_srgba_unmultiplied())
                    .collect(),
            };
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(
                format!("{dir}/{}.png", names[self.shots.step]),
                data.to_png_bytes().unwrap(),
            )
            .unwrap();
            self.shots.step += 1;
            self.shots.frames = 0;
            if self.shots.step == names.len() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
                return;
            }
        }
        if self.shots.frames == 0 {
            self.prefs = Default::default();
            self.prefs.motion = false;
            self.flow.timeline = self.shots.step == 1;
            if self.shots.step == 1 {
                self.prefs.light = true;
            }
            if self.shots.step == 2 {
                self.flow.open = false;
                self.error(false);
            }
        }
        if self.shots.frames == 8 {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
        }
        self.shots.frames = self.shots.frames.saturating_add(1);
    }
}
