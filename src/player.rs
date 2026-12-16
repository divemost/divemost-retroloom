//! Inline player for short, local H.264/AAC gameplay previews.
use super::*;
use std::{path::Path, sync::Mutex, time::Instant};

mod decode;

#[derive(Default, Clone, Copy)]
struct Clock {
    offset: f64,
    started: Option<Instant>,
    duration: f64,
    muted: bool,
    closed: bool,
}
impl Clock {
    fn position(&self) -> f64 {
        (self.offset + self.started.map_or(0., |t| t.elapsed().as_secs_f64())).min(self.duration)
    }
    fn playing(&self) -> bool {
        !self.closed && self.started.is_some() && self.position() < self.duration
    }
    fn seek(&mut self, time: f64, play: bool) {
        self.offset = time.clamp(0., self.duration);
        self.started = play.then(Instant::now);
    }
    fn toggle(&mut self) {
        let t = self.position();
        self.seek(if t >= self.duration { 0. } else { t }, !self.playing());
    }
}
type SharedClock = Arc<Mutex<Clock>>;

enum Update {
    Frame(ColorImage),
    Sound,
    Error(&'static str),
}

pub struct Player {
    clock: SharedClock,
    requests: mpsc::SyncSender<f64>,
    updates: mpsc::Receiver<Update>,
    texture: Option<TextureHandle>,
    sound: bool,
    error: Option<&'static str>,
}

impl Drop for Player {
    fn drop(&mut self) {
        self.clock.lock().unwrap().closed = true;
    }
}

pub fn checked_file(root: &Path, rom: &Rom, key: &str) -> Result<(PathBuf, Vec<u8>), String> {
    let (dir, _) = engine::location(root, rom).map_err(|e| e.to_string())?;
    let path = dir.join(key);
    if !engine::contained(&dir, key)
        || !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("mp4"))
    {
        return Err("Choose a local MP4 within the system folder.".into());
    }
    let bytes = artwork::read_file(&path, 128 << 20)?;
    media::validate(&bytes, true).map_err(|_| "Invalid video")?;
    Ok((path, bytes))
}

impl Player {
    fn open(ctx: Context, root: PathBuf, rom: Rom, key: String) -> Self {
        let clock = SharedClock::default();
        let state = clock.clone();
        let (requests, rx) = mpsc::sync_channel(1);
        let (tx, updates) = mpsc::sync_channel(2);
        std::thread::spawn(move || {
            // Rapid tab switches must not leave several large decoders active.
            static SLOT: Mutex<()> = Mutex::new(());
            let _slot = SLOT.lock().unwrap_or_else(|e| e.into_inner());
            if state.lock().unwrap().closed {
                return;
            }
            let send = |update| {
                let sent = tx.send(update).is_ok();
                ctx.request_repaint();
                sent
            };
            let run = || {
                let (_, bytes) =
                    checked_file(&root, &rom, &key).map_err(|_| "Missing or invalid MP4")?;
                let mut clip = decode::parse(bytes, &state)?;
                state.lock().unwrap().duration = clip.duration;
                let device = clip
                    .audio
                    .take()
                    .and_then(|audio| audio.output(state.clone()));
                if device.is_some() {
                    send(Update::Sound);
                }
                decode::stream(clip, &state, rx, |image| send(Update::Frame(image)))
            };
            if let Err(message) = run() {
                send(Update::Error(message));
            }
        });
        Self {
            clock,
            requests,
            updates,
            texture: None,
            sound: false,
            error: None,
        }
    }

    fn poll(&mut self, ctx: &Context) {
        loop {
            match self.updates.try_recv() {
                Ok(Update::Frame(frame)) => {
                    if let Some(texture) = &mut self.texture {
                        texture.set(frame, TextureOptions::LINEAR);
                    } else {
                        self.texture =
                            Some(ctx.load_texture("video", frame, TextureOptions::LINEAR));
                        self.clock.lock().unwrap().seek(0., true);
                    }
                }
                Ok(Update::Error(message)) => self.error = Some(message),
                Ok(Update::Sound) => self.sound = true,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.error.get_or_insert("Decoder unavailable");
                    return;
                }
                Err(mpsc::TryRecvError::Empty) => return,
            }
        }
    }

    fn draw(&mut self, ui: &mut Ui, r: Rect) {
        // Do not hold the audio callback's lock while laying out the controls.
        let mut clock = *self.clock.lock().unwrap();
        if let Some(tex) = &self.texture {
            let video = Rect::from_min_max(r.min, r.max - vec2(0., 44.));
            browser::picture(ui, tex, video, false);
            let controls = Rect::from_min_max(video.left_bottom() + vec2(0., 10.), r.max);
            let time = clock.position();
            let (symbol, hint) = if clock.playing() {
                (ic::PAUSE, "Pause")
            } else if time >= clock.duration {
                (ic::REPLAY, "Replay")
            } else {
                (ic::PLAY, "Play")
            };
            let surface = ui
                .interact(video, ui.scope_id().with("movie"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            surface.widget_info(|| WidgetInfo::labeled(Role::Button, true, hint));
            if ui
                .place(area(controls, 0., 35.), ghost(symbol))
                .on_hover_text(hint)
                .clicked()
                || surface.clicked()
            {
                clock.toggle();
                *self.clock.lock().unwrap() = clock;
            }
            let stamp = |t: f64| format!("{}:{:02}", t as usize / 60, t as usize % 60);
            text(
                ui,
                area(controls, 36., controls.width() - 78.),
                &format!("{} / {}", stamp(time), stamp(clock.duration)),
                FontId::proportional(13.),
                ui.visuals().text_color(),
                Align::Min,
            );
            if self.sound {
                let code = if clock.muted { ic::MUTED } else { ic::SOUND };
                if ui
                    .place(area(controls, controls.width() - 35., 35.), ghost(code))
                    .on_hover_text(if clock.muted { "Unmute" } else { "Mute" })
                    .clicked()
                {
                    clock.muted = !clock.muted;
                    *self.clock.lock().unwrap() = clock;
                }
            } else {
                glyph(
                    ui,
                    area(controls, controls.width() - 35., 35.),
                    ic::MUTED,
                    17.,
                    ui.visuals().weak_text_color(),
                );
            }
            let track = Rect::from_min_size(
                video.left_bottom() + vec2(7., -3.),
                vec2(r.width() - 14., 15.),
            );
            let handle = ui
                .interact(track, ui.scope_id().with("seek"), Sense::click_and_drag())
                .on_hover_cursor(CursorIcon::PointingHand);
            if (handle.clicked() || handle.dragged())
                && let Some(p) = handle.interact_pointer_pos()
            {
                let t =
                    ((p.x - track.left()) / track.width()).clamp(0., 1.) as f64 * clock.duration;
                let play = clock.playing() || time >= clock.duration;
                clock.seek(t, play);
                *self.clock.lock().unwrap() = clock;
            }
            let point = track.left_center()
                + vec2(
                    track.width() * (clock.position() / clock.duration) as f32,
                    0.,
                );
            ui.painter().hline(
                track.x_range(),
                track.center().y,
                Stroke::new(3., ui.visuals().weak_text_color()),
            );
            ui.painter()
                .line_segment([track.left_center(), point], Stroke::new(3., accent(ui)));
            ui.painter().circle_filled(point, 5., accent(ui));
        } else {
            Spinner::new().paint_at(ui, r);
        }
        let pending = self.requests.try_send(clock.position()).is_err();
        if pending || clock.playing() || self.texture.is_none() {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
    }
}

pub fn show(
    ui: &mut Ui,
    r: Rect,
    slot: &mut Option<Player>,
    root: &Path,
    rom: &Rom,
    key: &str,
    ready: bool,
) -> bool {
    ui.painter()
        .rect_filled(r, 6., ui.visuals().extreme_bg_color);
    let center = Rect::from_center_size(r.center(), vec2(175., 38.));
    if let Some(player) = slot {
        player.poll(ui.ctx());
        if let Some(error) = player.error {
            text(
                ui,
                center.translate(vec2(0., -23.)),
                error,
                FontId::proportional(13.),
                ui.visuals().warn_fg_color,
                Align::Center,
            );
            return ui
                .add_enabled_ui(ready, |ui| {
                    ui.place(
                        center.translate(vec2(0., 22.)),
                        Button::new("Open in system player"),
                    )
                })
                .inner
                .clicked();
        }
        player.draw(ui, r);
    } else {
        // Opening the Video tab, or selecting another game on it, starts playback.
        *slot = Some(Player::open(
            ui.ctx().clone(),
            root.into(),
            rom.clone(),
            key.into(),
        ));
        ui.ctx().request_repaint();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn video_checks_reject_outside_files_and_fake_mp4s() {
        let d = tempfile::tempdir().unwrap();
        let sys = d.path().join("gba");
        std::fs::create_dir(&sys).unwrap();
        std::fs::write(sys.join("example.gba"), b"abc").unwrap();
        let data = include_bytes!("../tests/fixtures/preview.mp4");
        std::fs::write(sys.join("good.mp4"), data).unwrap();
        std::fs::write(d.path().join("outside.mp4"), data).unwrap();
        std::fs::write(sys.join("bad.mp4"), b"bad").unwrap();
        let rom = &roms::scan(d.path()).unwrap()[0];
        assert!(checked_file(d.path(), rom, "./good.mp4").is_ok());
        assert!(checked_file(d.path(), rom, "../outside.mp4").is_err());
        assert!(checked_file(d.path(), rom, "./bad.mp4").is_err());
    }

    #[test]
    fn pause_seek_replay_and_drop_stop_the_clock() {
        let clock = SharedClock::default();
        {
            let mut c = clock.lock().unwrap();
            c.duration = 20.;
            c.seek(5., true);
            c.toggle();
            assert!(!c.playing());
            assert!(c.position() >= 5.);
            c.seek(99., false);
            assert_eq!(c.position(), 20.);
            c.toggle();
            assert!(c.playing());
            assert!(c.position() < 1.);
        }
        let player = Player {
            clock: clock.clone(),
            requests: mpsc::sync_channel(1).0,
            updates: mpsc::channel().1,
            texture: None,
            sound: false,
            error: None,
        };
        drop(player);
        assert!(!clock.lock().unwrap().playing());
    }
}
