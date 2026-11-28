use std::ops::ControlFlow;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::Duration;
use std::time::Instant;

use crate::ddp::Sender;
use crate::effect::EffectLed;
use crate::effect::render;
use crate::effect::scale;
use crate::effects::Builtin;
use crate::error::Error;
use crate::schedule;

/// An effect playing on the mapped LEDs, frame by frame, to WLED.
pub struct Stream<'a> {
    pub effect: Builtin,
    pub leds: &'a [EffectLed],
    /// Frames per second.
    pub fps: u32,
    /// Scale for the colors sent to WLED, 0 to 255.
    pub brightness: u8,
    pub sender: Option<Sender>,
}

impl Stream<'_> {
    /// Play frames until `running` goes false or a frame can't be sent, telling `on_rebase` when
    /// the frame timing falls behind.
    pub fn play(
        &mut self,
        running: &AtomicBool,
        on_rebase: impl FnMut(Duration),
    ) -> Result<(), Error> {
        let period = self.period();
        schedule::run(
            |k| self.tick(k, running),
            period,
            on_rebase,
            Instant::now,
            std::thread::sleep,
        )
    }

    /// Turn the LEDs off, if there's a sender. WLED goes back to its own effect after its
    /// realtime timeout anyway, so this is a courtesy.
    pub fn stop(&mut self) -> Result<(), Error> {
        let black = vec![0; self.leds.len().saturating_mul(3)];
        self.sender.as_mut().map_or(Ok(()), |sender| sender.send(&black))
    }

    fn period(&self) -> Duration {
        Duration::from_secs_f64(1.0 / f64::from(self.fps))
    }

    fn tick(&mut self, k: u64, running: &AtomicBool) -> ControlFlow<Result<(), Error>> {
        // Exact for any frame count a stream could reach.
        #[allow(clippy::cast_precision_loss)]
        let t = k as f64 / f64::from(self.fps);
        let frame = render(|led, t| self.effect.color(led, t), self.leds, t);
        if let Some(sender) = &mut self.sender
            && let Err(e) = sender.send(&scale(&frame, self.brightness))
        {
            return ControlFlow::Break(Err(e));
        }
        if running.load(Ordering::SeqCst) {
            ControlFlow::Continue(())
        } else {
            ControlFlow::Break(Ok(()))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::UdpSocket;

    use super::*;
    use crate::ddp::HEADER_SIZE;
    use crate::effect::effect_leds;
    use crate::positions::Led;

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

    #[test]
    fn sends_scaled_frames_until_stopped_then_black() {
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        receiver.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
        let sender = Sender::connect("127.0.0.1", receiver.local_addr().unwrap().port()).unwrap();
        let leds = leds();
        let mut stream = Stream {
            effect: Builtin::Rainbow,
            leds: &leds,
            fps: 60,
            brightness: 128,
            sender: Some(sender),
        };
        let running = AtomicBool::new(false);

        stream.play(&running, |_| {}).unwrap();
        stream.stop().unwrap();

        let mut buffer = [0; 64];
        let mut data = || {
            let n = receiver.recv(&mut buffer).unwrap();
            buffer[HEADER_SIZE..n].to_vec()
        };
        // At t=0 the bottom LED is red and the top, 1.5 bands up, is cyan, at half brightness.
        assert_eq!(data(), [128, 0, 0, 0, 128, 128]);
        assert_eq!(data(), [0; 6]);
    }

    #[test]
    fn stops_at_the_first_frame_it_cant_send() {
        let mut stream = Stream {
            effect: Builtin::Rainbow,
            leds: &[],
            fps: 30,
            brightness: 64,
            sender: Some(Sender::connect("127.0.0.1", 9).unwrap()),
        };
        let result = stream.play(&AtomicBool::new(true), |_| {});
        assert!(matches!(result, Err(Error::Frame { len: 0 })));
    }

    #[test]
    fn keeps_playing_while_running_with_one_frame_per_period() {
        let leds = leds();
        let mut stream =
            Stream { effect: Builtin::Rainbow, leds: &leds, fps: 30, brightness: 64, sender: None };
        assert!(stream.tick(0, &AtomicBool::new(true)).is_continue());
        assert_eq!(stream.period(), Duration::from_secs_f64(1.0 / 30.0));
    }

    #[test]
    fn plays_frame_k_at_k_over_fps_seconds() {
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        receiver.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
        let sender = Sender::connect("127.0.0.1", receiver.local_addr().unwrap().port()).unwrap();
        let leds = leds();
        let mut stream = Stream {
            effect: Builtin::Rainbow,
            leds: &leds,
            fps: 30,
            brightness: 255,
            sender: Some(sender),
        };

        assert!(stream.tick(15, &AtomicBool::new(true)).is_continue());

        // At t=0.5 the hue has fallen a tenth of the way around: the bottom is a red-magenta.
        let mut buffer = [0; 64];
        let n = receiver.recv(&mut buffer).unwrap();
        assert_eq!(buffer[HEADER_SIZE..n][..3], [255, 0, 153]);
    }

    #[test]
    fn plays_without_a_sender() {
        let leds = leds();
        let mut stream =
            Stream { effect: Builtin::Rainbow, leds: &leds, fps: 30, brightness: 64, sender: None };
        stream.play(&AtomicBool::new(false), |_| {}).unwrap();
        stream.stop().unwrap();
    }
}
