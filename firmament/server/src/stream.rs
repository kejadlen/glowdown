use std::ops::ControlFlow;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::TryRecvError;
use std::time::Duration;
use std::time::Instant;

use crate::catalog::Effect;
use crate::effect::EffectLed;
use crate::effect::scale;
use crate::error::Error;
use crate::live_effect::LiveEffect;
use crate::live_effect::Report;
use crate::schedule;
use crate::wled::Status;
use crate::wled::Wled;

/// An effect playing on the mapped LEDs, frame by frame, to WLED, the preview, or both.
pub struct Stream<'a> {
    /// What's playing; none while the stream is dark.
    pub effect: Option<LiveEffect>,
    pub leds: &'a [EffectLed],
    /// Frames per second.
    pub fps: u32,
    /// Scale for the colors sent to WLED, 0 to 255; the preview isn't scaled.
    pub brightness: u8,
    pub wled: Option<Wled>,
    #[cfg(feature = "preview")]
    pub preview: Option<crate::preview::Preview>,
}

/// A change to the stream, taken between frames.
#[derive(Debug)]
pub enum Control {
    /// Play `effect` from its start, `t` = 0.
    Play(Effect),
    Brightness(u8),
    /// Turn the LEDs off and stop sending, so WLED goes back to its own state.
    Dark,
    Stop,
}

/// What comes after a change: going on, or why one run of the frame schedule ended.
enum Ended {
    Continue,
    Restart,
    Stop,
    Failed(Error),
}

impl<'a> Stream<'a> {
    /// A stream with nowhere to go yet; set `wled`, `preview`, or both.
    pub fn new(
        effect: Option<LiveEffect>,
        leds: &'a [EffectLed],
        fps: u32,
        brightness: u8,
    ) -> Self {
        Self {
            effect,
            leds,
            fps,
            brightness,
            wled: None,
            #[cfg(feature = "preview")]
            preview: None,
        }
    }

    /// Play frames, taking each change from `control` between them, until it says to stop or
    /// every sender to it is gone, and tell `on_rebase` when the frame timing falls behind.
    ///
    /// Frames that don't reach WLED don't stop the stream; only the preview failing does.
    pub fn play(
        &mut self,
        control: &Receiver<Control>,
        mut on_rebase: impl FnMut(Duration),
    ) -> Result<(), Error> {
        loop {
            if self.effect.is_none() {
                // Dark: wait for a change rather than spin.
                match control.recv().map(|change| self.change(change)) {
                    Ok(Ended::Stop) | Err(_) => return Ok(()),
                    _ => continue,
                }
            }
            let period = self.period();
            let ended = schedule::run(
                |k| self.tick(k, control),
                period,
                &mut on_rebase,
                Instant::now,
                std::thread::sleep,
            );
            match ended {
                Ended::Continue | Ended::Restart => {}
                Ended::Stop => return Ok(()),
                Ended::Failed(e) => return Err(e), // cov-excl-line: see tick.
            }
        }
    }

    /// Turn the LEDs off, if there's a WLED. It goes back to its own effect after its realtime
    /// timeout anyway, so this is a courtesy.
    pub fn stop(&mut self) {
        self.send(&self.black(), Instant::now());
    }

    fn period(&self) -> Duration {
        Duration::from_secs_f64(1.0 / f64::from(self.fps))
    }

    fn black(&self) -> Vec<u8> {
        vec![0; self.leds.len().saturating_mul(3)]
    }

    /// Apply one change, and say whether the frame schedule goes on, starts over, or stops.
    fn change(&mut self, change: Control) -> Ended {
        match change {
            Control::Play(effect) => {
                self.effect = match LiveEffect::open(effect) {
                    Ok(effect) => Some(effect),
                    Err(e) => {
                        tracing::warn!("{e}; going dark");
                        self.stop();
                        None
                    }
                };
                Ended::Restart
            }
            Control::Brightness(brightness) => {
                self.brightness = brightness;
                Ended::Continue
            }
            Control::Dark => {
                if self.effect.take().is_some() {
                    self.stop();
                }
                Ended::Restart
            }
            Control::Stop => Ended::Stop,
        }
    }

    fn tick(&mut self, k: u64, control: &Receiver<Control>) -> ControlFlow<Ended> {
        loop {
            match control.try_recv() {
                Ok(change) => match self.change(change) {
                    Ended::Continue => {}
                    ended => return ControlFlow::Break(ended),
                },
                Err(TryRecvError::Disconnected) => return ControlFlow::Break(Ended::Stop),
                Err(TryRecvError::Empty) => break,
            }
        }
        let Some(effect) = &mut self.effect else { return ControlFlow::Break(Ended::Restart) };
        // Exact for any frame count a stream could reach.
        #[allow(clippy::cast_precision_loss)]
        let t = k as f64 / f64::from(self.fps);
        let frame = effect.frame(self.leds, t, &mut |report| match report {
            Report::Reloaded { file } => tracing::info!("reloaded {file}"),
            Report::Problem(message) => tracing::warn!("{message}"),
        });
        if let Err(e) = self.show(t, &frame) {
            // The preview fails only to serialize, which its points never do.
            return ControlFlow::Break(Ended::Failed(e)); // cov-excl-line
        }
        self.send(&scale(&frame, self.brightness), Instant::now());
        ControlFlow::Continue(())
    }

    fn send(&mut self, frame: &[u8], now: Instant) {
        let Some(wled) = &mut self.wled else { return };
        let Some(status) = wled.send(frame, now) else { return };
        let message = status.describe(wled.host());
        match status {
            Status::Down(_) => tracing::warn!("{message}"),
            Status::StillDown(_) => tracing::error!("{message}"),
            Status::Up => tracing::info!("{message}"),
        }
    }

    #[cfg(feature = "preview")]
    fn show(&self, t: f64, frame: &[u8]) -> Result<(), Error> {
        self.preview.as_ref().map_or(Ok(()), |preview| preview.show(t, frame))
    }

    #[cfg(not(feature = "preview"))]
    #[allow(clippy::unused_self, clippy::unnecessary_wraps)]
    fn show(&self, _t: f64, _frame: &[u8]) -> Result<(), Error> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::net::UdpSocket;
    use std::sync::mpsc;

    use super::*;
    use crate::ddp::HEADER_SIZE;
    use crate::effect::effect_leds;
    use crate::positions::Led;

    fn rainbow() -> Option<LiveEffect> {
        Some(LiveEffect::open(Effect::builtin("rainbow").unwrap()).unwrap())
    }

    fn leds() -> Vec<EffectLed> {
        let led = |index, y| Led {
            index,
            x: 0.0,
            y,
            z: 0.0,
            views: 1,
            suspect: false,
            extrapolated: false,
        };
        effect_leds(&[led(0, 0.0), led(1, 1.0)], None)
    }

    struct Receiver(UdpSocket);

    impl Receiver {
        fn new() -> Self {
            let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            Self(socket)
        }

        fn wled(&self) -> Wled {
            Wled::new("127.0.0.1", self.0.local_addr().unwrap().port())
        }

        fn frame(&self) -> Vec<u8> {
            let mut buffer = [0; 64];
            let n = self.0.recv(&mut buffer).unwrap();
            buffer[HEADER_SIZE..n].to_vec()
        }

        fn nothing_more(&self) -> bool {
            self.0.set_read_timeout(Some(Duration::from_millis(100))).unwrap();
            self.0.recv(&mut [0; 64]).is_err()
        }
    }

    fn controls(changes: impl IntoIterator<Item = Control>) -> mpsc::Receiver<Control> {
        let (sender, receiver) = mpsc::channel();
        for change in changes {
            sender.send(change).unwrap();
        }
        receiver
    }

    #[test]
    fn sends_scaled_frames_then_black_when_stopped() {
        let receiver = Receiver::new();
        let leds = leds();
        let mut stream =
            Stream { wled: Some(receiver.wled()), ..Stream::new(rainbow(), &leds, 60, 128) };
        let (_sender, control) = mpsc::channel();

        assert!(stream.tick(0, &control).is_continue());
        stream.stop();

        // At t=0 the bottom LED is red and the top, 1.5 bands up, is cyan, at half brightness.
        assert_eq!(receiver.frame(), [128, 0, 0, 0, 128, 128]);
        assert_eq!(receiver.frame(), [0; 6]);
    }

    #[test]
    fn plays_until_told_to_stop_or_left_alone() {
        let leds = leds();
        let mut stream = Stream::new(rainbow(), &leds, 30, 64);
        stream.play(&controls([Control::Stop]), |_| {}).unwrap();
        stream.play(&controls([]), |_| {}).unwrap();
        assert!(stream.effect.is_some());
    }

    #[test]
    fn plays_frame_k_at_k_over_fps_seconds_with_one_frame_per_period() {
        let receiver = Receiver::new();
        let leds = leds();
        let mut stream =
            Stream { wled: Some(receiver.wled()), ..Stream::new(rainbow(), &leds, 30, 255) };

        let (_sender, control) = mpsc::channel();
        assert!(stream.tick(15, &control).is_continue());

        // At t=0.5 the hue has fallen a tenth of the way around: the bottom is a red-magenta.
        assert_eq!(receiver.frame()[..3], [255, 0, 153]);
        assert_eq!(stream.period(), Duration::from_secs_f64(1.0 / 30.0));
    }

    #[test]
    fn keeps_playing_when_frames_dont_reach_wled() {
        // No LEDs make an empty frame, which fails to send.
        let mut stream =
            Stream { wled: Some(Wled::new("127.0.0.1", 9)), ..Stream::new(rainbow(), &[], 30, 64) };
        let (_sender, control) = mpsc::channel();
        assert!(stream.tick(0, &control).is_continue());
        assert!(stream.tick(1, &control).is_continue());
    }

    #[test]
    fn keeps_playing_through_reloads_and_effect_errors() {
        let dir = tempfile::tempdir().unwrap();
        let path = camino::Utf8PathBuf::from_path_buf(dir.path().join("e.fnl")).unwrap();
        let save = |source: &str, seconds| {
            fs_err::write(&path, source).unwrap();
            let file = fs_err::File::options().write(true).open(&path).unwrap();
            let modified = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
            file.set_modified(modified).unwrap();
        };
        save("(fn [] (values 1 2 3))", 1);
        let leds = leds();
        let effect = LiveEffect::open(Effect::File(path.clone())).unwrap();
        let mut stream = Stream::new(Some(effect), &leds, 30, 64);
        let (_sender, control) = mpsc::channel();
        assert!(stream.tick(0, &control).is_continue());
        save("(fn [] (error \"no\"))", 2);
        assert!(stream.tick(1, &control).is_continue());
    }

    #[test]
    fn sets_the_brightness_from_the_next_frame() {
        let receiver = Receiver::new();
        let leds = leds();
        let mut stream =
            Stream { wled: Some(receiver.wled()), ..Stream::new(rainbow(), &leds, 30, 64) };
        let (sender, control) = mpsc::channel();
        sender.send(Control::Brightness(255)).unwrap();
        assert!(stream.tick(0, &control).is_continue());
        assert_eq!(receiver.frame(), [255, 0, 0, 0, 255, 255]);
    }

    #[test]
    fn plays_a_new_effect_from_its_start() {
        let leds = leds();
        let mut stream = Stream::new(rainbow(), &leds, 30, 64);
        let sun = Effect::builtin("sun").unwrap();
        let control = controls([Control::Play(sun.clone()), Control::Stop]);
        assert!(matches!(stream.tick(40, &control), ControlFlow::Break(Ended::Restart)));
        assert_eq!(stream.effect.as_ref().map(LiveEffect::effect), Some(&sun));
        assert!(matches!(stream.tick(0, &control), ControlFlow::Break(Ended::Stop)));
    }

    #[test]
    fn goes_dark_with_one_black_frame_then_waits_to_play_again() {
        let receiver = Receiver::new();
        let leds = leds();
        let mut stream =
            Stream { wled: Some(receiver.wled()), ..Stream::new(rainbow(), &leds, 30, 255) };
        let rainbow = Effect::builtin("rainbow").unwrap();
        let control =
            controls([Control::Dark, Control::Dark, Control::Play(rainbow), Control::Stop]);

        stream.play(&control, |_| {}).unwrap();

        assert_eq!(receiver.frame(), [0; 6]);
        assert!(receiver.nothing_more(), "the second Dark sends nothing, and Stop comes first");
        assert!(stream.effect.is_some());
    }

    #[test]
    fn stops_waiting_in_the_dark_when_left_alone() {
        let leds = leds();
        let mut stream = Stream::new(None, &leds, 30, 64);
        stream.play(&controls([Control::Brightness(1)]), |_| {}).unwrap();
        assert_eq!(stream.brightness, 1);
        stream.play(&controls([Control::Stop]), |_| {}).unwrap();
    }

    #[test]
    fn goes_dark_when_the_effect_to_play_is_gone() {
        let receiver = Receiver::new();
        let leds = leds();
        let mut stream =
            Stream { wled: Some(receiver.wled()), ..Stream::new(rainbow(), &leds, 30, 64) };
        let control = controls([Control::Play(Effect::File("gone.fnl".into()))]);
        assert!(stream.tick(0, &control).is_break());
        assert!(stream.effect.is_none());
        assert_eq!(receiver.frame(), [0; 6]);
    }

    #[test]
    fn plays_without_a_wled() {
        let leds = leds();
        let mut stream = Stream::new(rainbow(), &leds, 30, 64);
        let (_sender, control) = mpsc::channel();
        assert!(stream.tick(0, &control).is_continue());
        stream.stop();
    }

    #[test]
    fn says_when_wled_goes_away_stays_away_and_comes_back() {
        let receiver = Receiver::new();
        let leds = leds();
        let mut stream = Stream { wled: Some(receiver.wled()), ..Stream::new(None, &leds, 30, 64) };
        let start = Instant::now();
        // An empty frame fails the way a send does.
        stream.send(&[], start);
        stream.send(&[], start + crate::wled::GRACE);
        stream.send(&[1, 2, 3], start + crate::wled::GRACE * 2);
        assert_eq!(receiver.frame(), [1, 2, 3]);
    }

    #[cfg(feature = "preview")]
    #[test]
    fn shows_unscaled_frames_in_the_preview() {
        let (recording, storage) = rerun::RecordingStreamBuilder::new("test").memory().unwrap();
        let leds = leds();
        let placed: Vec<_> = leds.iter().map(|e| e.led.clone()).collect();
        let preview = crate::preview::Preview::new(recording, &placed, None, false).unwrap();
        let mut stream = Stream { preview: Some(preview), ..Stream::new(rainbow(), &leds, 30, 64) };
        let before = storage.num_msgs();
        let (_sender, control) = mpsc::channel();
        assert!(stream.tick(0, &control).is_continue());
        assert!(storage.num_msgs() > before);
    }
}
