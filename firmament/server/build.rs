use std::fmt::Write as _;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let version = std::env::var("FIRMAMENT_SERVER_VERSION").unwrap_or_else(|_| {
        let date = cmd("date", &["-u", "+%Y-%m-%d-%H%M"]);
        let change = cmd("jj", &["log", "-r", "@", "--no-graph", "-T", "change_id.short()"]);
        format!("{date}+{change}-dev")
    });
    println!("cargo:rustc-env=FIRMAMENT_SERVER_VERSION={version}");
    // Declaring any rerun-if replaces cargo's default of watching every
    // package file, so the sources need listing alongside the env var.
    println!("cargo:rerun-if-env-changed=FIRMAMENT_SERVER_VERSION");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=effects");

    builtin_effects()
}

/// Writes `builtin.rs`, a table of every file under `effects/` by its path there. Each source
/// is an `include_str!`, so rustc tracks edits to it; the rerun above catches added files.
fn builtin_effects() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?).join("effects");
    let mut files = Vec::new();
    collect(&root, &root, &mut files)?;
    files.sort();
    let mut table = String::from("&[\n");
    for (relative, path) in files {
        writeln!(table, "    ({relative:?}, include_str!({path:?})),")?;
    }
    table.push(']');
    fs_err::write(PathBuf::from(std::env::var("OUT_DIR")?).join("builtin.rs"), table)?;
    Ok(())
}

fn collect(
    root: &Path,
    dir: &Path,
    files: &mut Vec<(String, String)>,
) -> Result<(), Box<dyn std::error::Error>> {
    for entry in fs_err::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect(root, &path, files)?;
        } else if path.extension().is_some_and(|e| e == "fnl") {
            let relative = path.strip_prefix(root)?.to_str().ok_or("non-UTF-8 effect path")?;
            let absolute = path.to_str().ok_or("non-UTF-8 effect path")?;
            files.push((relative.replace('\\', "/"), absolute.to_owned()));
        }
    }
    Ok(())
}

fn cmd(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "unknown".into())
}
