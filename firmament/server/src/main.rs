//! `firmament-server stream`: play a built-in effect on the mapped LEDs, over DDP to WLED
//! and in a 3D preview.

mod ddp;
mod effect;
mod effects;
mod positions;
#[cfg(feature = "preview")]
mod preview;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use clap::{Args, Parser, Subcommand};

use crate::ddp::{DdpSender, PORT};
use crate::effect::{Effect, effect_leds, render, scale};

#[derive(Parser)]
#[command(name = "firmament-server", about = "Stream 3D effects to mapped LEDs")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Play an effect on the mapped LEDs.
    Stream(StreamArgs),
}

#[derive(Args)]
struct StreamArgs {
    /// The effect to play.
    #[arg(value_parser = clap::builder::PossibleValuesParser::new(effects::NAMES))]
    effect: String,
    /// LED positions file (leds.csv, see SPEC.md).
    #[arg(long)]
    map: PathBuf,
    /// WLED hostname or IP address; leave out to only preview.
    #[arg(long)]
    host: Option<String>,
    /// DDP port.
    #[arg(long, default_value_t = PORT)]
    port: u16,
    /// Show the effect in Rerun's viewer.
    #[arg(long)]
    preview: bool,
    /// Frames per second, 1 to 60.
    #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u32).range(1..=60))]
    fps: u32,
    /// Scale for the colors sent to WLED, 0 to 255; the preview isn't scaled.
    #[arg(long, default_value_t = 64)]
    brightness: u8,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Stream(args) => stream(args),
    }
}

fn report(message: impl std::fmt::Display) {
    eprintln!("firmament: {message}");
}

fn stream(args: StreamArgs) -> ExitCode {
    if args.host.is_none() && !args.preview {
        clap_error("stream needs --host, --preview, or both");
    }
    #[cfg(not(feature = "preview"))]
    if args.preview {
        clap_error("this build has no preview; build with the preview feature");
    }
    let leds = match positions::read_leds(&args.map) {
        Ok(leds) => leds,
        Err(e) => clap_error(&format!("{e:#}")),
    };
    let mut effect: Option<Box<dyn Effect>> = effects::find(&args.effect);
    let placed = effect_leds(&leds);

    let mut sender = match &args.host {
        None => None,
        Some(host) => match DdpSender::new(host, args.port) {
            Ok(sender) => Some(sender),
            Err(e) => {
                report(format!("can't find {host}: {e}"));
                return ExitCode::FAILURE;
            }
        },
    };
    #[cfg(feature = "preview")]
    let preview = if args.preview {
        match preview::Preview::spawn(&leds) {
            Ok(preview) => Some(preview),
            Err(e) => {
                report(format!("can't start the preview: {e}"));
                return ExitCode::FAILURE;
            }
        }
    } else {
        None
    };

    let running = Arc::new(AtomicBool::new(true));
    {
        let running = running.clone();
        ctrlc::set_handler(move || running.store(false, Ordering::SeqCst))
            .expect("can set a Ctrl-C handler once");
    }

    let host = args.host.as_deref().unwrap_or_default();
    let mut targets = Vec::new();
    if let Some(sender) = &sender {
        targets.push(format!("{host} ({})", sender.address.ip()));
    }
    if args.preview {
        targets.push("the preview".to_owned());
    }
    report(format!(
        "streaming {} ({} LEDs) to {}; press Ctrl-C to stop",
        args.effect,
        leds.len(),
        targets.join(" and ")
    ));

    let black = vec![0; 3 * leds.len()];
    let fps = f64::from(args.fps);
    let mut send_error = None;
    run(
        |k| {
            let t = k as f64 / fps;
            let frame = match effect.as_deref_mut().map(|e| render(e, &placed, t)) {
                Some(Ok(frame)) => frame,
                Some(Err(e)) => {
                    report(format!("{e}; showing black"));
                    effect = None;
                    black.clone()
                }
                None => black.clone(),
            };
            #[cfg(feature = "preview")]
            if let Some(preview) = &preview {
                // The viewer going away shouldn't stop the LEDs.
                let _ = preview.show(t, &frame);
            }
            if let Some(sender) = &mut sender
                && let Err(e) = sender.send(&scale(&frame, args.brightness))
            {
                send_error = Some(e);
                return false;
            }
            running.load(Ordering::SeqCst)
        },
        Duration::from_secs_f64(1.0 / fps),
        |lag| {
            report(format!(
                "fell {:.0} ms behind; restarting frame timing",
                lag.as_secs_f64() * 1000.0
            ))
        },
        Instant::now,
        std::thread::sleep,
    );
    if let Some(e) = send_error {
        report(format!("can't send to {host}: {e}"));
        return ExitCode::FAILURE;
    }
    match &mut sender {
        Some(sender) => match sender.send(&black) {
            // WLED goes back to its own effect after its realtime timeout anyway.
            Err(_) => report("stopped, but couldn't turn the LEDs off"),
            Ok(()) => report("stopped and turned the LEDs off"),
        },
        None => report("stopped"),
    }
    ExitCode::SUCCESS
}

fn clap_error(message: &str) -> ! {
    use clap::CommandFactory;
    let mut command = Cli::command();
    let stream = command.find_subcommand_mut("stream").expect("stream is a subcommand");
    stream.error(clap::error::ErrorKind::ValueValidation, message).exit()
}

/// Call `tick` with 0, 1, 2, ... once per `period`, until it returns false.
///
/// If a tick runs more than half a period late, start a fresh schedule rather than
/// rushing to catch up, and tell `on_rebase` how far behind it fell.
fn run(
    mut tick: impl FnMut(u64) -> bool,
    period: Duration,
    mut on_rebase: impl FnMut(Duration),
    clock: impl Fn() -> Instant,
    mut sleep: impl FnMut(Duration),
) {
    let mut next_at = clock();
    for k in 0.. {
        if !tick(k) {
            return;
        }
        next_at += period;
        let now = clock();
        if now <= next_at {
            sleep(next_at - now);
        } else if now - next_at > period / 2 {
            on_rebase(now - next_at);
            next_at = clock();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    #[test]
    fn run_sleeps_to_the_schedule_and_rebases_when_far_behind() {
        let start = Instant::now();
        let now = Cell::new(start);
        let ms = Duration::from_millis;
        // How long each tick's work takes.
        let work = [ms(10), ms(60), ms(10), ms(160), ms(10)];
        let slept = RefCell::new(Vec::new());
        let mut rebased = Vec::new();
        run(
            |k| {
                now.set(now.get() + work[k as usize]);
                k + 1 < work.len() as u64
            },
            ms(100),
            |lag| rebased.push(lag),
            || now.get(),
            |d| {
                slept.borrow_mut().push(d);
                now.set(now.get() + d);
            },
        );
        // 10 ms of work leaves 90 to sleep; 60 leaves 40; 160 is 60 late, so it rebases.
        assert_eq!(*slept.borrow(), [ms(90), ms(40), ms(90)]);
        assert_eq!(rebased, [ms(60)]);
    }
}
