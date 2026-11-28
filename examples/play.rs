//! Minimal player: `cargo run --release --example play -- <file-or-url>`.
//! The controls are plain GPUI divs, meant as a copy-paste starting point.
//!
//! Keys: Space play/pause, ←/→ seek 5 s, ↑/↓ volume, M mute, [ / ] speed, Backspace normal speed.

use std::time::Duration;

use gpui::{
    App, Application, Bounds, Context, Entity, FocusHandle, KeyDownEvent, SharedString, Window,
    WindowBounds, WindowOptions, div, prelude::*, px, relative, rgb, size,
};
use alhazen_gpui::alhazen_core::hls::Variant;
use alhazen_gpui::{PlayerConfig, PlayerEvent, PlayerState, Source, VideoPlayer, video_view};

struct PlayerWindow {
    video: Entity<VideoPlayer>,
    /// Latest warning from the player (e.g. no audio output), shown in the status bar.
    warning: Option<String>,
    /// The window title last set, so it is set only when it changes.
    title: Option<String>,
    /// HLS quality chosen with the Quality button: `None` is automatic.
    quality: Option<usize>,
    /// Holds keyboard focus so the shortcuts work.
    focus: FocusHandle,
}

impl PlayerWindow {
    fn new(source: Source, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let config = PlayerConfig { autoplay: true, ..Default::default() };
        let video = cx.new(|cx| VideoPlayer::new(source, config, cx));
        cx.observe(&video, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&video, |this, _, event: &PlayerEvent, cx| match event {
            PlayerEvent::Warning(w) => {
                eprintln!("warning: {w}");
                this.warning = Some(w.clone());
                cx.notify();
            }
            PlayerEvent::VariantChanged(_) => cx.notify(),
            _ => {}
        })
        .detach();
        let focus = cx.focus_handle();
        focus.focus(window);
        Self { video, warning: None, title: None, quality: None, focus }
    }

    /// HLS: Auto → each variant → Auto.
    fn next_quality(&mut self, cx: &mut Context<Self>) {
        let count = self.video.read(cx).variants().len();
        if count == 0 {
            return;
        }
        self.quality = match self.quality {
            None => Some(0),
            Some(i) if i + 1 < count => Some(i + 1),
            Some(_) => None,
        };
        let v = self.quality.map_or(Variant::Auto, Variant::Index);
        self.video.update(cx, |p, cx| p.set_variant(v, cx));
    }

    fn change_volume(&mut self, delta: f32, cx: &mut Context<Self>) {
        self.video.update(cx, |v, cx| v.set_volume(v.volume() + delta, cx));
    }

    /// Steps of 0.25×, within the player's 0.25–4.0.
    fn change_speed(&mut self, delta: f64, cx: &mut Context<Self>) {
        self.video.update(cx, |v, cx| v.set_speed(v.speed() + delta, cx));
    }

    fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if k.modifiers.control || k.modifiers.alt || k.modifiers.platform {
            return;
        }
        match k.key.as_str() {
            "space" if !event.is_held => self.video.update(cx, |v, cx| v.toggle(cx)),
            "left" => self.skip(-5, cx),
            "right" => self.skip(5, cx),
            "up" => self.change_volume(0.1, cx),
            "down" => self.change_volume(-0.1, cx),
            "m" if !event.is_held => self.video.update(cx, |v, cx| v.set_muted(!v.is_muted(), cx)),
            "[" => self.change_speed(-0.25, cx),
            "]" => self.change_speed(0.25, cx),
            "backspace" => self.video.update(cx, |v, cx| v.set_speed(1.0, cx)),
            _ => {}
        }
    }

    fn skip(&mut self, delta: i64, cx: &mut Context<Self>) {
        self.video.update(cx, |v, cx| {
            let pos = v.position().as_millis() as i64 + delta * 1000;
            v.seek(Duration::from_millis(pos.max(0) as u64), cx);
        });
    }
}

fn button(id: &'static str, label: impl Into<SharedString>) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_md()
        .bg(rgb(0x3a3a3a))
        .hover(|s| s.bg(rgb(0x505050)))
        .cursor_pointer()
        .child(label.into())
}

fn fmt(d: Duration) -> String {
    let s = d.as_secs();
    format!("{}:{:02}", s / 60, s % 60)
}

impl Render for PlayerWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let v = self.video.read(cx);
        let meta = v.metadata().unwrap_or_default();
        let title = meta.title.as_ref().map(|t| {
            let artist = meta.artist.as_deref().map(|a| format!("{a} — ")).unwrap_or_default();
            format!("{artist}{t}")
        });
        if title.is_some() && title != self.title {
            window.set_window_title(title.as_deref().unwrap_or_default());
            self.title = title;
        }
        let has_cover = v.cover().is_some();
        let (position, duration, state) = (v.position(), v.duration(), v.state());
        let progress = duration
            .filter(|d| !d.is_zero())
            .map(|d| (position.as_secs_f32() / d.as_secs_f32()).clamp(0.0, 1.0))
            .unwrap_or(0.0);
        let status = match (&state, &self.warning) {
            (PlayerState::Error(e), _) => format!("Error: {e}"),
            (other, Some(w)) => format!("{other:?} — {w}"),
            (other, None) => format!("{other:?}"),
        };
        let play_label = if v.is_playing() { "Pause" } else { "Play" };
        let mute_label = if v.is_muted() { "Unmute" } else { "Mute" };
        let volume = format!("Vol {:.0}%", v.volume() * 100.0);
        let speed = format!("{:.2}×", v.speed());
        let audio_only = !v.has_video() && v.has_audio();
        // HLS: "Auto (640×360)" or the chosen variant's size.
        let variants = v.variants();
        let quality = (!variants.is_empty()).then(|| {
            let size = |i: usize| variants.get(i).and_then(|x| x.resolution).map_or("?".into(), |(w, h)| format!("{w}×{h}"));
            match self.quality {
                None => format!("Auto ({})", v.current_variant().map_or("?".into(), size)),
                Some(i) => size(i),
            }
        });

        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| this.on_key(event, cx)))
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x101010))
            .text_color(rgb(0xffffff))
            .child(if audio_only {
                let byline = [meta.artist.clone(), meta.album.clone()].into_iter().flatten().collect::<Vec<_>>().join(" — ");
                div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(if has_cover {
                        video_view(self.video.clone()).w(px(320.)).h(px(320.)).into_any_element()
                    } else {
                        div().text_size(px(64.)).child("♪").into_any_element()
                    })
                    .child(div().text_size(px(24.)).child(meta.title.clone().unwrap_or_else(|| "audio only".into())))
                    .child(div().text_color(rgb(0xaaaaaa)).child(byline))
                    .into_any_element()
            } else {
                video_view(self.video.clone()).flex_1().w_full().into_any_element()
            })
            .child(div().h(px(4.)).w_full().bg(rgb(0x303030)).child(
                div().h_full().w(relative(progress)).bg(rgb(0xe04040)),
            ))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .p_2()
                    .items_center()
                    .child(button("back", "-5s").on_click(cx.listener(|this, _, _, cx| this.skip(-5, cx))))
                    .child(button("play", play_label).on_click(cx.listener(|this, _, _, cx| {
                        this.video.update(cx, |v, cx| v.toggle(cx))
                    })))
                    .child(button("fwd", "+5s").on_click(cx.listener(|this, _, _, cx| this.skip(5, cx))))
                    .child(button("mute", mute_label).on_click(cx.listener(|this, _, _, cx| {
                        this.video.update(cx, |v, cx| v.set_muted(!v.is_muted(), cx))
                    })))
                    .child(button("vol-down", "Vol -").on_click(cx.listener(|this, _, _, cx| this.change_volume(-0.1, cx))))
                    .child(button("vol-up", "Vol +").on_click(cx.listener(|this, _, _, cx| this.change_volume(0.1, cx))))
                    .child(volume)
                    .child(button("slower", "Slower").on_click(cx.listener(|this, _, _, cx| this.change_speed(-0.25, cx))))
                    .child(speed)
                    .child(button("faster", "Faster").on_click(cx.listener(|this, _, _, cx| this.change_speed(0.25, cx))))
                    .children(quality.map(|q| {
                        button("quality", q).on_click(cx.listener(|this, _, _, cx| this.next_quality(cx)))
                    }))
                    .child(format!(
                        "{} / {}",
                        fmt(position),
                        duration.map(fmt).unwrap_or_else(|| "--:--".into())
                    ))
                    .child(div().flex_1())
                    .child(status),
            )
    }
}

fn main() {
    let arg = std::env::args().nth(1).unwrap_or_else(|| {
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/av1.webm").to_string()
    });
    let source = Source::parse(&arg).expect("invalid source");
    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(960.), px(600.)), cx);
        cx.open_window(
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() },
            |window, cx| cx.new(|cx| PlayerWindow::new(source, window, cx)),
        )
        .unwrap();
        cx.activate(true);
    });
}
