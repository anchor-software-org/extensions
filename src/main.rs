//! Create, check and publish Anchor extensions.

mod files;
mod list;

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, bail, ensure};
use clap::Parser;

use files::{Files, Manifest, valid_id};

const TARGETS: [&str; 2] = ["x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl"];

/// Create and publish Anchor extensions.
#[derive(Parser)]
enum Cli {
    /// Start a new extension in Rust
    New { id: String, folder: Option<PathBuf> },
    /// Build an extension and load it into your Anchor
    Link { folder: PathBuf },
    /// Check an extension folder, or the public list if no folder is given
    Check {
        folder: Option<PathBuf>,
        /// Download and check only what changed since this git ref
        #[arg(long)]
        base: Option<String>,
    },
    /// Build the packages for a GitHub release into dist/
    Package {
        folder: PathBuf,
        /// The release tag, which must match the version in manifest.json
        #[arg(long)]
        tag: String,
    },
    /// Add an extension to the list from its latest GitHub release
    Add { repo: String },
    /// Move a listed extension to its latest GitHub release
    Update { id: String },
}

fn main() -> Result<()> {
    match Cli::parse() {
        Cli::New { id, folder } => new(&id, &folder.unwrap_or_else(|| id.clone().into())),
        Cli::Link { folder } => link(&folder),
        Cli::Check { folder: Some(folder), .. } => {
            let manifest = check_folder(&folder)?;
            println!("{} {} looks good", manifest.name, manifest.version);
            Ok(())
        }
        Cli::Check { folder: None, base } => list::check(base.as_deref()),
        Cli::Package { folder, tag } => package(&folder, &tag),
        Cli::Add { repo } => list::add(&repo),
        Cli::Update { id } => list::update(&id),
    }
}

fn run(command: &mut Command) -> Result<()> {
    let status = command.status().with_context(|| format!("cannot run {command:?}"))?;
    ensure!(status.success(), "{command:?} failed");
    Ok(())
}

fn new(id: &str, folder: &Path) -> Result<()> {
    ensure!(valid_id(id), "the id must use lowercase letters, digits and single hyphens");
    ensure!(!folder.exists(), "{} already exists", folder.display());
    let words = id.split('-').map(|w| w[..1].to_uppercase() + &w[1..]);
    let name = words.collect::<Vec<_>>().join(" ");
    for (path, text) in [
        ("manifest.json", include_str!("../template/manifest.json")),
        ("Cargo.toml", include_str!("../template/Cargo.toml")),
        ("README.md", include_str!("../template/README.md")),
        ("src/main.rs", include_str!("../template/src/main.rs")),
        (".gitignore", include_str!("../template/.gitignore")),
        (
            ".github/workflows/release.yml",
            include_str!("../template/.github/workflows/release.yml"),
        ),
    ] {
        let path = folder.join(path);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, text.replace("my-extension", id).replace("My Extension", &name))?;
    }
    run(Command::new("cargo").args(["generate-lockfile", "--quiet"]).current_dir(folder))?;
    let folder = folder.display();
    println!("Created {folder}\n\nTry it:   cargo ext link {folder}\nThen fill in manifest.json and add a LICENSE file.");
    Ok(())
}

fn is_rust(folder: &Path) -> bool {
    folder.join("Cargo.toml").is_file()
}

/// Build for one target, or for this computer, and return the program.
fn build(folder: &Path, id: &str, target: Option<&str>) -> Result<Vec<u8>> {
    let mut cargo = Command::new("cargo");
    cargo.args(["build", "--release", "--locked", "--target-dir", "target"]).current_dir(folder);
    let mut out = folder.join("target");
    if let Some(target) = target {
        // Rust's own linker can build for both CPUs without extra packages.
        cargo.args(["--target", target]);
        cargo.env("CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER", "rust-lld");
        cargo.env("CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER", "rust-lld");
        out.push(target);
    }
    run(&mut cargo)?;
    let program = out.join("release").join(id);
    fs::read(&program).with_context(|| {
        format!("{} is missing: the name in Cargo.toml must be '{id}'", program.display())
    })
}

/// Everything that ships, apart from a Rust extension's program.
fn read_folder(folder: &Path) -> Result<Files> {
    let mut files = Files::from_folder(folder)?;
    if is_rust(folder) {
        ensure!(folder.join("Cargo.lock").is_file(), "Cargo.lock is missing, run cargo build");
        files.keep_only(&["manifest.json", "README.md", "assets/"]);
    }
    Ok(files)
}

fn check_folder(folder: &Path) -> Result<Manifest> {
    let mut files = read_folder(folder)?;
    let manifest = files.manifest()?;
    if is_rust(folder) {
        // Stand in for the program, which is only built when packaging.
        files.insert(&format!("bin/{}", manifest.id), true, b"#!".to_vec());
    }
    files.check("any")
}

fn link(folder: &Path) -> Result<()> {
    let folder = folder.canonicalize().context("that folder doesn't exist")?;
    let manifest = read_folder(&folder)?.manifest()?;
    ensure!(valid_id(&manifest.id), "'{}' is not a valid id", manifest.id);
    if is_rust(&folder) {
        let program = build(&folder, &manifest.id, None)?;
        let path = folder.join("bin").join(&manifest.id);
        fs::create_dir_all(path.parent().unwrap())?;
        // Replace the file, since a running program can't be overwritten.
        let _ = fs::remove_file(&path);
        fs::write(&path, program)?;
        files::make_executable(&path)?;
    }
    let config = match env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        Some(path) => PathBuf::from(path),
        None => PathBuf::from(env::var_os("HOME").context("HOME is not set")?).join(".config"),
    };
    let target = config.join("anchor/extensions").join(&manifest.id);
    if target.is_symlink() && target.canonicalize().is_ok_and(|t| t == folder) {
        println!("Rebuilt {}. In Anchor, click Restart on it.", manifest.name);
        return Ok(());
    }
    if target.exists() || target.is_symlink() {
        bail!("{} already exists, so it was left alone", target.display());
    }
    fs::create_dir_all(target.parent().unwrap())?;
    std::os::unix::fs::symlink(&folder, &target)?;
    println!("Linked {}. In Anchor, open Extensions and click Enable.", manifest.name);
    Ok(())
}

fn package(folder: &Path, tag: &str) -> Result<()> {
    let folder = folder.canonicalize().context("that folder doesn't exist")?;
    check_folder(&folder)?;
    let files = read_folder(&folder)?;
    let manifest = files.manifest()?;
    ensure!(
        manifest.version.to_string() == tag,
        "the tag is {tag}, but manifest.json says {}",
        manifest.version
    );
    let dist = folder.join("dist");
    fs::create_dir_all(&dist)?;
    let write = |cpu: &str, files: &Files| -> Result<()> {
        files.check(cpu)?;
        let name = format!("{}-{cpu}.tar.gz", manifest.id);
        fs::write(dist.join(&name), files.pack()?)?;
        println!("dist/{name}");
        Ok(())
    };
    if !is_rust(&folder) {
        return write("any", &files);
    }
    for target in TARGETS {
        let mut files = files.clone();
        let program = build(&folder, &manifest.id, Some(target))?;
        files.insert(&format!("bin/{}", manifest.id), true, program);
        write(target.split('-').next().unwrap(), &files)?;
    }
    Ok(())
}
