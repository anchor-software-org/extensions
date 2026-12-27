//! The contents of an extension, from a folder or a package.

use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    os::unix::fs::PermissionsExt,
    path::{Component, Path},
};

use anyhow::{Context, Result, bail, ensure};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde::Deserialize;

// Anchor refuses anything larger.
const MAX_PACKED: usize = 32 * 1024 * 1024;
const MAX_UNPACKED: u64 = 128 * 1024 * 1024;
const MAX_FILES: usize = 1000;
const MAX_ICON: usize = 64 * 1024;
const LICENSES: [&str; 4] = ["LICENSE", "LICENSE.md", "LICENSE.txt", "COPYING"];

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub authors: Vec<String>,
    pub license: String,
    pub repository: String,
    pub exec: Vec<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
}

pub fn valid_id(id: &str) -> bool {
    id.split('-').all(|part| {
        !part.is_empty() && part.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    })
}

pub fn parse_version(text: &str) -> Option<[u64; 3]> {
    let parts: Option<Vec<u64>> = text
        .split('.')
        .map(|p| p.parse().ok().filter(|n: &u64| n.to_string() == p))
        .collect();
    parts?.try_into().ok()
}

pub fn make_executable(path: &Path) -> Result<()> {
    Ok(fs::set_permissions(path, fs::Permissions::from_mode(0o755))?)
}

#[derive(Clone, Debug, Default)]
pub struct Files(BTreeMap<String, (bool, Vec<u8>)>);

impl Files {
    /// Read a folder, skipping hidden files, caches and build output.
    pub fn from_folder(root: &Path) -> Result<Self> {
        let mut files = Self::default();
        let mut folders = vec![root.to_path_buf()];
        while let Some(folder) = folders.pop() {
            let entries = fs::read_dir(&folder).with_context(|| folder.display().to_string())?;
            for entry in entries {
                let entry = entry?;
                let name = entry.file_name();
                let name = name.to_str().context("file names must be plain text")?;
                let skip = name.starts_with('.')
                    || name == "__pycache__"
                    || folder == root && ["target", "dist"].contains(&name)
                    || folder == root && name == "bin" && root.join("Cargo.toml").exists();
                if skip {
                    continue;
                }
                let path = entry.path();
                let shown = path.strip_prefix(root)?.to_str().unwrap().to_string();
                let kind = entry.file_type()?;
                if kind.is_dir() {
                    folders.push(path);
                } else if kind.is_file() {
                    let run = entry.metadata()?.permissions().mode() & 0o111 != 0;
                    files.insert(&shown, run, fs::read(&path)?);
                } else {
                    bail!("{shown}: links are not allowed");
                }
            }
        }
        Ok(files)
    }

    pub fn unpack(bytes: &[u8]) -> Result<Self> {
        ensure!(bytes.len() <= MAX_PACKED, "the package is over 32 MiB");
        let mut files = Self::default();
        let mut tar = tar::Archive::new(GzDecoder::new(bytes).take(MAX_UNPACKED));
        for entry in tar.entries()? {
            let mut entry = entry?;
            let path = entry.path()?.into_owned();
            let safe = |c| matches!(c, Component::Normal(_) | Component::CurDir);
            ensure!(path.components().all(safe), "unsafe path {}", path.display());
            let kind = entry.header().entry_type();
            if kind.is_dir() {
                continue;
            }
            ensure!(kind.is_file(), "{}: links are not allowed", path.display());
            let run = entry.header().mode()? & 0o111 != 0;
            let mut data = Vec::new();
            entry.read_to_end(&mut data)?;
            let name = path.to_str().context("file names must be plain text")?;
            let name = name.trim_start_matches("./").to_string();
            ensure!(files.0.insert(name, (run, data)).is_none(), "a file is listed twice");
        }
        Ok(files)
    }

    /// Pack without dates or owners, so the same files give the same package.
    pub fn pack(&self) -> Result<Vec<u8>> {
        let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::best()));
        for (name, (run, data)) in &self.0 {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(if *run { 0o755 } else { 0o644 });
            header.set_mtime(0);
            tar.append_data(&mut header, name, data.as_slice())?;
        }
        Ok(tar.into_inner()?.finish()?)
    }

    pub fn insert(&mut self, name: &str, run: bool, data: Vec<u8>) {
        self.0.insert(name.into(), (run, data));
    }

    /// Keep these files and folders, plus the license and icon.
    pub fn keep_only(&mut self, names: &[&str]) {
        let icon = self.manifest().ok().and_then(|m| m.icon);
        self.0.retain(|file, _| {
            LICENSES.contains(&file.as_str())
                || icon.as_ref() == Some(file)
                || names.iter().any(|n| file == n || n.ends_with('/') && file.starts_with(n))
        });
    }

    pub fn manifest(&self) -> Result<Manifest> {
        let (_, data) = self.0.get("manifest.json").context("manifest.json is missing")?;
        serde_json::from_slice(data).context("manifest.json")
    }

    /// Check the contents of a package for one CPU, or `any`.
    pub fn check(&self, cpu: &str) -> Result<Manifest> {
        let m = self.manifest()?;
        let line = |text: &str, max| {
            !text.trim().is_empty() && text.chars().count() <= max && !text.contains(char::is_control)
        };
        ensure!(valid_id(&m.id), "id must use lowercase letters, digits and single hyphens");
        ensure!(parse_version(&m.version).is_some(), "version must look like 1.2.3");
        ensure!(line(&m.name, 40), "name must be one line of up to 40 characters");
        ensure!(line(&m.description, 120), "description must be one line of up to 120 characters");
        ensure!(
            !m.authors.is_empty() && m.authors.iter().all(|a| line(a, 60)),
            "authors must list at least one name"
        );
        ensure!(line(&m.license, 60), "license must name the license, such as MIT");
        ensure!(
            m.repository.starts_with("https://github.com/"),
            "repository must be a https://github.com/ link"
        );
        ensure!(m.requires.iter().all(|r| line(r, 60)), "requires must list program names");
        for name in &m.capabilities {
            let reserved = name.trim() == "org.anchor" || name.trim().starts_with("org.anchor.");
            ensure!(!reserved, "capability '{name}' is reserved for Anchor");
        }

        let program = m.exec.first().context("exec must name a program")?;
        if let Some(path) = program.strip_prefix("./") {
            let (run, _) = self.0.get(path).with_context(|| format!("{program} is missing"))?;
            ensure!(run, "{program} is not executable (chmod +x)");
        } else {
            ensure!(!program.contains('/'), "exec must start with ./ or be a program name");
            ensure!(m.requires.contains(program), "requires must list '{program}', which exec runs");
        }
        if let Some(icon) = m.icon.as_ref().filter(|i| i.ends_with(".png")) {
            let (_, data) = self.0.get(icon).with_context(|| format!("{icon} is missing"))?;
            ensure!(
                data.starts_with(b"\x89PNG\r\n\x1a\n") && data.len() <= MAX_ICON,
                "{icon} must be a PNG of up to 64 KiB"
            );
        }
        ensure!(LICENSES.iter().any(|l| self.0.contains_key(*l)), "add a LICENSE file");
        ensure!(self.0.len() <= MAX_FILES, "there are over {MAX_FILES} files");
        for (name, (_, data)) in &self.0 {
            if data.starts_with(b"\x7fELF") {
                let built_for = match data.get(18) {
                    Some(0x3e) => "x86_64",
                    Some(0xb7) => "aarch64",
                    _ => "another CPU",
                };
                ensure!(built_for == cpu, "{name} is built for {built_for}, not {cpu}");
            }
        }
        Ok(m)
    }
}
