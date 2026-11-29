use std::io::IsTerminal as _;
use std::sync::mpsc;

use camino::Utf8PathBuf;
use clap::CommandFactory as _;
use clap::Parser as _;
use firmament_server::catalog::Catalog;
use firmament_server::catalog::Effect;
use firmament_server::ddp;
use firmament_server::effect::effect_leds;
use firmament_server::live_effect::LiveEffect;
use firmament_server::positions;
use firmament_server::stream::Control;
use firmament_server::stream::Stream;
use firmament_server::wled::Wled;
use miette::IntoDiagnostic as _;
use tracing_subscriber::EnvFilter;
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
    /// Play an effect file on the mapped LEDs.
    Stream(StreamArgs),
}

#[derive(clap::Args)]
struct StreamArgs {
    /// Fennel file that evaluates to color(led, t), or a table holding it; or a built-in
    /// effect's name, such as rainbow.
    effect: Utf8PathBuf,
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
    // Reloads and the effect's errors at info and warn; anything else only if it's a warning.
    let filter = match std::env::var_os(EnvFilter::DEFAULT_ENV) {
        Some(_) => EnvFilter::try_from_default_env().into_diagnostic()?,
        None => EnvFilter::new("warn,firmament_server=info"),
    };
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .with_writer(std::io::stderr)
                .with_ansi(std::io::stderr().is_terminal())
                .without_time()
                .with_target(false),
        )
        .with(filter)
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
    let effect = if args.effect.is_file() || args.effect.extension() == Some("fnl") {
        Effect::File(args.effect)
    } else {
        Effect::builtin(args.effect.as_str()).ok_or_else(|| firmament_server::Error::NoEffect {
            name: args.effect.to_string(),
            builtins: Catalog::builtin().names().collect::<Vec<_>>().join(", "),
        })?
    };
    let effect = LiveEffect::open(effect)?;
    let name = effect.effect().file_name();
    let positions = positions::read(&args.map)?;
    let leds = effect_leds(&positions.leds, positions.cone.as_ref());
    let mut stream = Stream::new(Some(effect), &leds, args.fps, args.brightness);
    let mut targets = Vec::new();
    if let Some(host) = &args.host {
        let wled = Wled::connect(host, args.port)?;
        let ip = wled.address().map(|a| a.ip().to_string()).unwrap_or_default();
        targets.push(format!("{host} ({ip})"));
        stream.wled = Some(wled);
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

    let (control, controls) = mpsc::channel();
    ctrlc::set_handler(move || {
        // The stream is gone only once it's stopped, so there's nothing left to tell.
        let _ = control.send(Control::Stop);
    })
    .into_diagnostic()?;

    eprintln!(
        "firmament: streaming {} ({} LEDs) to {}; press Ctrl-C to stop",
        name,
        leds.len(),
        targets.join(" and ")
    );
    stream.play(&controls, |lag| {
        tracing::warn!("fell {} ms behind; restarting frame timing", lag.as_millis());
    })?;
    stream.stop();
    eprintln!("firmament: stopped");
    Ok(())
}
