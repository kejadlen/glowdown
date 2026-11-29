use camino::Utf8PathBuf;
use miette::Diagnostic;

#[derive(Debug, thiserror::Error, Diagnostic)]
pub enum Error {
    #[error(transparent)]
    #[diagnostic(code(firmament::io))]
    Io(#[from] std::io::Error),

    #[error("can't read {path}")]
    #[diagnostic(code(firmament::positions::csv))]
    Csv {
        path: Utf8PathBuf,
        #[source]
        source: csv::Error,
    },

    #[error("{path}: missing column {}", columns.join(", "))]
    #[diagnostic(
        code(firmament::positions::missing_column),
        help("see SPEC.md (LED positions) for the columns a positions file needs")
    )]
    MissingColumns { path: Utf8PathBuf, columns: Vec<&'static str> },

    #[error("{path}, line {line}: {problem}")]
    #[diagnostic(code(firmament::positions::bad_row))]
    BadRow { path: Utf8PathBuf, line: u64, problem: RowProblem },

    #[error("{path}: expected LED {expected} next, found {found}")]
    #[diagnostic(
        code(firmament::positions::out_of_order),
        help("every index from 0 to the LED count minus 1 appears once, in order")
    )]
    OutOfOrder { path: Utf8PathBuf, expected: usize, found: usize },

    #[error("{path}: {count} LEDs is outside {min} to {max}", min = crate::positions::MIN_LEDS, max = crate::positions::MAX_LEDS)]
    #[diagnostic(code(firmament::positions::count))]
    LedCount { path: Utf8PathBuf, count: usize },

    #[error("can't find {host}")]
    #[diagnostic(
        code(firmament::ddp::connect),
        help("check the hostname or IP address, and that WLED is on the network")
    )]
    Connect {
        host: String,
        #[source]
        source: std::io::Error,
    },

    #[error("can't find {host}: it has no addresses")]
    #[diagnostic(code(firmament::ddp::no_addresses))]
    NoAddresses { host: String },

    #[error("can't send to {host}")]
    #[diagnostic(code(firmament::ddp::send))]
    Send {
        host: String,
        #[source]
        source: std::io::Error,
    },

    #[error("frame is {len} bytes; expected a nonzero multiple of 3, under 4 GiB")]
    #[diagnostic(code(firmament::ddp::frame))]
    Frame { len: usize },

    #[cfg(feature = "preview")]
    #[error("can't show the preview")]
    #[diagnostic(code(firmament::preview))]
    Preview(#[from] rerun::RecordingStreamError),

    #[error("sequence {sequence} is outside 1 to 15")]
    #[diagnostic(code(firmament::ddp::sequence))]
    Sequence { sequence: u8 },

    #[error("can't find the effect file {path}")]
    #[diagnostic(code(firmament::effect::missing))]
    NoEffectFile { path: Utf8PathBuf },

    #[error("can't use the MQTT broker URL {url}")]
    #[diagnostic(
        code(firmament::mqtt::url),
        help("give it as mqtt://host:port; TLS (mqtts://) isn't supported")
    )]
    MqttUrl {
        url: String,
        #[source]
        source: rumqttc::OptionError,
    },

    #[error("{name} is neither an effect file nor a built-in effect")]
    #[diagnostic(code(firmament::effect::unknown), help("the built-in effects are {builtins}"))]
    NoEffect { name: String, builtins: String },
}

/// Why an effect file couldn't load or render a frame. The stream reports these and keeps going.
#[derive(Debug, thiserror::Error)]
pub enum EffectError {
    #[error(transparent)]
    Read(std::io::Error),
    /// A Fennel parse or compile error, or a Lua error raised while running the effect, with its
    /// file and line.
    #[error("{0}")]
    Script(String),
    #[error("{file} doesn't define color")]
    NoColor { file: String },
    #[error("color returned {returned} for LED {index}; expected r, g, b")]
    NotRgb { returned: String, index: usize },
    #[error("color returned {returned} for LED {index}; expected numbers")]
    NotNumbers { returned: String, index: usize },
}

/// What's wrong with one row of a positions file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RowProblem {
    #[error("expected whole numbers for index and views, and numbers for x, y, and z")]
    NotNumbers,
    #[error("x, y, and z must be finite")]
    NotFinite,
    #[error("views must be 0 or more")]
    NegativeViews,
    #[error("{0} must be 0 or 1")]
    NotAFlag(&'static str),
    #[error("expected numbers for cone_axis_x, cone_axis_z, cone_apex_y, cone_slope")]
    ConeNotNumbers,
    #[error("the cone's slope must be positive")]
    ConeSlope,
}
