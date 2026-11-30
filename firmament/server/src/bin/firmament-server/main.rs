use std::io::IsTerminal as _;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc;

use camino::Utf8PathBuf;
use clap::CommandFactory as _;
use clap::Parser as _;
use firmament_server::bridge::Bridge;
use firmament_server::catalog::Catalog;
use firmament_server::catalog::Effect;
use firmament_server::ddp;
use firmament_server::effect::effect_leds;
use firmament_server::light::DEFAULT_BRIGHTNESS;
use firmament_server::light::Device;
use firmament_server::live_effect::LiveEffect;
use firmament_server::mqtt;
use firmament_server::positions;
use firmament_server::stream::Control;
use firmament_server::stream::Stream;
use firmament_server::wled::Wled;
use miette::IntoDiagnostic as _;
use sentry::integrations::tracing::BreadcrumbLayer;
use sentry::integrations::tracing::ErrorLayer;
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
    /// Play an effect file on the mapped LEDs.
    Stream(StreamArgs),
    /// Play effects on the mapped LEDs as Home Assistant says, over MQTT.
    Serve(ServeArgs),
}

#[derive(clap::Args)]
struct ServeArgs {
    /// LED positions file (leds.csv, see SPEC.md).
    #[arg(long, env = "FIRMAMENT_MAP")]
    map: Utf8PathBuf,
    /// Folder of effect files to offer besides the built-in ones; a file named like a built-in
    /// effect replaces it.
    #[arg(long, env = "FIRMAMENT_EFFECTS")]
    effects: Option<Utf8PathBuf>,
    /// WLED hostname or IP address.
    #[arg(long, env = "FIRMAMENT_WLED_HOST")]
    host: String,
    /// DDP port.
    #[arg(long, env = "FIRMAMENT_WLED_PORT", default_value_t = ddp::PORT)]
    port: u16,
    /// MQTT broker, as mqtt://host:port.
    #[arg(long, env = "FIRMAMENT_MQTT_URL")]
    mqtt: String,
    /// MQTT username.
    #[arg(long, env = "FIRMAMENT_MQTT_USERNAME")]
    mqtt_username: Option<String>,
    /// MQTT password; set it in the environment, so it stays out of the process list.
    #[arg(long, env = "FIRMAMENT_MQTT_PASSWORD", hide_env_values = true)]
    mqtt_password: Option<String>,
    /// Names the MQTT topics and the light in Home Assistant: letters, digits, _, and -.
    #[arg(long, env = "FIRMAMENT_ID", default_value = "firmament", value_parser = device_id)]
    id: String,
    /// The device's name in Home Assistant.
    #[arg(long, env = "FIRMAMENT_NAME", default_value = "Tree")]
    name: String,
    /// Home Assistant's MQTT discovery prefix.
    #[arg(long, env = "FIRMAMENT_DISCOVERY_PREFIX", default_value = "homeassistant")]
    discovery_prefix: String,
    /// Frames per second, 1 to 60.
    #[arg(long, env = "FIRMAMENT_FPS", default_value_t = 30, value_parser = clap::value_parser!(u32).range(1..=60))]
    fps: u32,
}

/// An id Home Assistant takes in a discovery topic.
fn device_id(id: &str) -> Result<String, String> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if !id.is_empty() && id.chars().all(allowed) {
        Ok(id.to_owned())
    } else {
        Err("use only letters, digits, _, and -".to_owned())
    }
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
    // Off unless SENTRY_DSN is set. After miette's panic hook, so Sentry hears of panics too.
    let mut sentry_options = sentry::ClientOptions::new().release(VERSION);
    sentry_options.dsn = sentry_dsn()?;
    let _sentry = sentry::init(sentry_options);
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
        // Errors become Sentry events; warnings and info go along with them as breadcrumbs.
        .with(ErrorLayer::new().with_filter(LevelFilter::ERROR))
        .with(BreadcrumbLayer::new().with_filter(LevelFilter::INFO))
        .with(filter)
        .init();

    let result = run(Cli::parse());
    if let Err(e) = &result {
        let causes: Vec<String> = e.chain().map(ToString::to_string).collect();
        sentry::capture_message(&causes.join(": "), sentry::Level::Fatal);
    }
    result
}

/// Sentry's DSN, if it's set; sentry itself would quietly ignore one it can't read.
fn sentry_dsn() -> miette::Result<Option<sentry::types::Dsn>> {
    match std::env::var("SENTRY_DSN") {
        Ok(dsn) if !dsn.is_empty() => dsn.parse().map(Some).map_err(|e| {
            miette::miette!(code = "firmament::sentry", "SENTRY_DSN isn't a Sentry DSN: {e}")
        }),
        _ => Ok(None),
    }
}

fn run(cli: Cli) -> miette::Result<()> {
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
        Command::Serve(args) => serve(args),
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

fn serve(args: ServeArgs) -> miette::Result<()> {
    let positions = positions::read(&args.map)?;
    let leds = effect_leds(&positions.leds, positions.cone.as_ref());
    let device = Device { id: args.id, name: args.name, version: VERSION.to_owned() };
    let bridge = Bridge::new(device, &args.discovery_prefix, args.effects)?;
    let broker =
        mqtt::Broker { url: args.mqtt, username: args.mqtt_username, password: args.mqtt_password };
    let options = mqtt::options(&broker, &bridge)?;
    let id = bridge.device().id.clone();

    let (control, controls) = mpsc::channel();
    let stopping = Arc::new(AtomicBool::new(false));
    {
        let stopping = Arc::clone(&stopping);
        let control = control.clone();
        ctrlc::set_handler(move || {
            stopping.store(true, Ordering::SeqCst);
            // The stream is gone only once it's stopped, so there's nothing left to tell.
            let _ = control.send(Control::Stop);
        })
        .into_diagnostic()?;
    }
    let talking = {
        let stopping = Arc::clone(&stopping);
        std::thread::Builder::new()
            .name("mqtt".to_owned())
            .spawn(move || mqtt::run(options, bridge, &control, &stopping))
            .into_diagnostic()?
    };

    let mut stream = Stream::new(None, &leds, args.fps, DEFAULT_BRIGHTNESS);
    stream.wled = Some(Wled::new(&args.host, args.port));
    eprintln!(
        "firmament: serving {} LEDs on {} as {id}, for Home Assistant at {}; press Ctrl-C to stop",
        leds.len(),
        args.host,
        broker.url
    );
    let played = stream.play(&controls, |lag| {
        tracing::warn!("fell {} ms behind; restarting frame timing", lag.as_millis());
    });
    stream.stop();
    stopping.store(true, Ordering::SeqCst);
    if talking.join().is_err() {
        tracing::error!("the MQTT thread panicked");
    }
    played?;
    eprintln!("firmament: stopped");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_id_takes_letters_digits_underscores_and_dashes() {
        assert_eq!(device_id("Tree_2-b"), Ok("Tree_2-b".to_owned()));
        assert!(device_id("").is_err());
        assert!(device_id("my tree").is_err());
    }
}
