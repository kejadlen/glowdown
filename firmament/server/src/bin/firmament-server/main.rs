use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

use camino::Utf8PathBuf;
use clap::CommandFactory as _;
use clap::Parser as _;
use firmament_server::ddp;
use firmament_server::effect::effect_leds;
use firmament_server::effects::Builtin;
use firmament_server::positions;
use firmament_server::stream::Stream;
use miette::IntoDiagnostic as _;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::prelude::*;

const VERSION: &str = env!("FIRMAMENT_SERVER_VERSION");

#[derive(clap::Parser)]
#[command(name = "firmament-server", version = VERSION, about = "Stream 3D effects to mapped LEDs")]
struct Cli {
    /// Generate shell completions and exit.
    #[arg(long, value_enum)]
    completions: Option<clap_complete::Shell>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(clap::Subcommand)]
enum Command {
    /// Play a built-in effect on the mapped LEDs.
    Stream(StreamArgs),
}

#[derive(clap::Args)]
struct StreamArgs {
    /// The effect to play.
    #[arg(value_enum)]
    effect: Builtin,
    /// LED positions file (leds.csv, see SPEC.md).
    #[arg(long)]
    map: Utf8PathBuf,
    /// WLED hostname or IP address; leave out to only preview.
    #[cfg_attr(feature = "preview", arg(long, required_unless_present = "preview"))]
    #[cfg_attr(not(feature = "preview"), arg(long, required = true))]
    host: Option<String>,
    /// DDP port.
    #[arg(long, default_value_t = ddp::PORT)]
    port: u16,
    /// Show the effect in Rerun's viewer, which needs the `rerun` command on PATH.
    #[cfg(feature = "preview")]
    #[arg(long)]
    preview: bool,
    /// With --preview, draw a solid cone inside the tree so the LEDs behind it are hidden.
    #[cfg(feature = "preview")]
    #[arg(long, requires = "preview")]
    occlude: bool,
    /// Frames per second, 1 to 60.
    #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u32).range(1..=60))]
    fps: u32,
    /// Scale for the colors sent to WLED, 0 to 255; the preview isn't scaled.
    #[arg(long, default_value_t = 64)]
    brightness: u8,
}

fn main() -> miette::Result<()> {
    miette::set_panic_hook();
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer().with_writer(std::io::stderr))
        .with(
            EnvFilter::builder()
                .with_default_directive(LevelFilter::WARN.into())
                .from_env()
                .into_diagnostic()?,
        )
        .init();

    let cli = Cli::parse();
    if let Some(shell) = cli.completions {
        clap_complete::generate(
            shell,
            &mut Cli::command(),
            "firmament-server",
            &mut std::io::stdout(),
        );
        return Ok(());
    }
    let Some(command) = cli.command else {
        Cli::command().print_help().into_diagnostic()?;
        return Ok(());
    };
    match command {
        Command::Stream(args) => stream(args),
    }
}

fn stream(args: StreamArgs) -> miette::Result<()> {
    let positions = positions::read(&args.map)?;
    let leds = effect_leds(&positions.leds, positions.cone.as_ref());
    let mut stream = Stream::new(args.effect, &leds, args.fps, args.brightness);
    let mut targets = Vec::new();
    if let Some(host) = &args.host {
        let sender = ddp::Sender::connect(host, args.port)?;
        targets.push(format!("{host} ({})", sender.address().ip()));
        stream.sender = Some(sender);
    }
    #[cfg(feature = "preview")]
    if args.preview {
        let recording = rerun::RecordingStreamBuilder::new("firmament")
            .spawn()
            .map_err(firmament_server::Error::from)?;
        let preview = firmament_server::preview::Preview::new(
            recording,
            &positions.leds,
            positions.cone.as_ref(),
            args.occlude,
        )?;
        targets.push("the preview".to_owned());
        stream.preview = Some(preview);
    }

    let running = Arc::new(AtomicBool::new(true));
    let handler_running = Arc::clone(&running);
    ctrlc::set_handler(move || handler_running.store(false, Ordering::SeqCst)).into_diagnostic()?;

    eprintln!(
        "firmament: streaming {} ({} LEDs) to {}; press Ctrl-C to stop",
        args.effect.name(),
        leds.len(),
        targets.join(" and ")
    );
    stream.play(&running, |lag| {
        tracing::warn!("fell {} ms behind; restarting frame timing", lag.as_millis());
    })?;
    let sending = stream.sender.is_some();
    match (sending, stream.stop()) {
        (false, _) => eprintln!("firmament: stopped"),
        (true, Ok(())) => eprintln!("firmament: stopped and turned the LEDs off"),
        (true, Err(e)) => tracing::warn!("stopped, but couldn't turn the LEDs off: {e}"),
    }
    Ok(())
}
