//! The command line and the MCP server, run as the real program on temporary libraries.

mod commands;
mod export;
mod mcp;
mod write;

use std::error::Error;
use std::fs;
use std::path::Path;
use std::process::Command;

type Res = Result<(), Box<dyn Error>>;

const NOTE: &str =
    "---\ntitle: Essai\ntags: [vigne, eau]\n---\n\n# Un\n\nUn *élève*.\n\n## Deux\n\n* a\n* b\n";

/// A folder holding a library (`lib`) and a document outside it (`secret.md`).
fn setup() -> Result<tempfile::TempDir, Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let lib = dir.path().join("lib");
    fs::create_dir_all(lib.join("Projets"))?;
    fs::create_dir_all(lib.join(".cache"))?;
    fs::write(lib.join("note.md"), NOTE)?;
    fs::write(lib.join("Projets/vigne.md"), "La vigne.\n")?;
    fs::write(lib.join(".cache/hidden.md"), "secret\n")?;
    fs::write(lib.join("data.txt"), "secret\n")?;
    fs::write(dir.path().join("secret.md"), "secret\n")?;
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dir.path().join("secret.md"), lib.join("link.md"))?;
        std::os::unix::fs::symlink(dir.path(), lib.join("up"))?;
    }
    Ok(dir)
}

fn cli(dir: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_feuillet-cli"));
    c.arg("--library").arg(dir.join("lib"));
    // Never the user's own preferences and version history.
    for var in ["HOME", "XDG_DATA_HOME", "XDG_CONFIG_HOME"] {
        c.env(var, dir.join("home"));
    }
    c
}
