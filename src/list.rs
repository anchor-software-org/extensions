//! The public list, `extensions.json`, which Anchor reads.

use std::{collections::BTreeMap, env, fs, process::Command};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::files::{Files, parse_version, valid_id};

const PATH: &str = "extensions.json";
const CPUS: [&str; 3] = ["x86_64", "aarch64", "any"];

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct List {
    schema: u32,
    extensions: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    name: String,
    author: String,
    description: String,
    repo: String,
    version: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    needs: Vec<String>,
    packages: BTreeMap<String, Package>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Package {
    sha256: String,
    size: u64,
}

impl List {
    fn parse(text: &str) -> Result<Self> {
        let list: Self = serde_json::from_str(text).context(PATH)?;
        ensure!(list.schema == 1, "{PATH}: schema must be 1");
        for pair in list.extensions.windows(2) {
            ensure!(pair[0].id < pair[1].id, "{PATH}: '{}' is out of order or listed twice", pair[1].id);
        }
        for e in &list.extensions {
            ensure!(valid_id(&e.id), "{PATH}: '{}' is not a valid id", e.id);
            ensure!(valid_repo(&e.repo), "{}: repo must look like owner/name", e.id);
            ensure!(parse_version(&e.version).is_some(), "{}: version must look like 1.2.3", e.id);
            ensure!(
                !e.packages.is_empty() && e.packages.keys().all(|c| CPUS.contains(&c.as_str())),
                "{}: packages must be for x86_64, aarch64 or any",
                e.id
            );
        }
        Ok(list)
    }

    fn load() -> Result<Self> {
        let text = fs::read_to_string(PATH)
            .context("run this from your copy of the anchor-software-org/extensions repository")?;
        Self::parse(&text)
    }

    fn save(&mut self) -> Result<()> {
        self.extensions.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(fs::write(PATH, serde_json::to_string_pretty(self)? + "\n")?)
    }
}

fn valid_repo(repo: &str) -> bool {
    let ok = |part: &str| {
        !part.is_empty()
            && !part.starts_with(['.', '-'])
            && part.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    repo.split_once('/').is_some_and(|(owner, name)| ok(owner) && ok(name))
}

fn download(url: &str) -> Result<Vec<u8>> {
    let mut curl = Command::new("curl");
    curl.args(["-fsSL", "--max-time", "120", "--max-filesize", "33554432"]);
    // Tests use a local server.
    if env::var_os("EXT_TEST_SERVER").is_none() {
        curl.args(["--proto", "=https", "--proto-redir", "=https"]);
    }
    let out = curl.arg("--").arg(url).output().context("cannot run curl")?;
    ensure!(out.status.success(), "{url}: {}", String::from_utf8_lossy(&out.stderr).trim());
    Ok(out.stdout)
}

fn server(default: &str) -> String {
    env::var("EXT_TEST_SERVER").unwrap_or_else(|_| default.into())
}

fn fetch_package(repo: &str, version: &str, file: &str) -> Result<Vec<u8>> {
    let web = server("https://github.com");
    download(&format!("{web}/{repo}/releases/download/{version}/{file}"))
}

/// Build a list entry from a repository's latest release.
fn latest(repo: &str) -> Result<Entry> {
    #[derive(Deserialize)]
    struct Release {
        tag_name: String,
        assets: Vec<Asset>,
    }
    #[derive(Deserialize)]
    struct Asset {
        name: String,
    }
    ensure!(valid_repo(repo), "the repository must look like owner/name");
    let api = server("https://api.github.com");
    let release: Release =
        serde_json::from_slice(&download(&format!("{api}/repos/{repo}/releases/latest"))?)?;
    let mut entry: Option<Entry> = None;
    for asset in &release.assets {
        let Some((id, cpu)) = asset.name.strip_suffix(".tar.gz").and_then(|n| n.rsplit_once('-'))
        else {
            continue;
        };
        if !CPUS.contains(&cpu) {
            continue;
        }
        let bytes = fetch_package(repo, &release.tag_name, &asset.name)?;
        let mut found = describe(repo, cpu, &bytes).with_context(|| asset.name.clone())?;
        ensure!(found.id == id, "{} contains '{}'", asset.name, found.id);
        ensure!(
            found.version == release.tag_name,
            "the release is {}, but the manifest says {}",
            release.tag_name,
            found.version
        );
        if let Some(earlier) = entry.take() {
            let packages = std::mem::replace(&mut found.packages, earlier.packages.clone());
            ensure!(found == earlier, "the packages have different manifests");
            found.packages.extend(packages);
        }
        entry = Some(found);
    }
    entry.context("the latest release has no extension packages")
}

/// Check one package and describe it as a list entry.
fn describe(repo: &str, cpu: &str, bytes: &[u8]) -> Result<Entry> {
    let m = Files::unpack(bytes)?.check(cpu)?;
    let link = format!("https://github.com/{repo}");
    ensure!(
        m.repository.trim_end_matches('/').eq_ignore_ascii_case(&link),
        "manifest.json says the repository is {}, not {link}",
        m.repository
    );
    let sha256 = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    let package = Package { sha256, size: bytes.len() as u64 };
    Ok(Entry {
        id: m.id,
        name: m.name,
        author: m.authors.join(", "),
        description: m.description,
        repo: repo.into(),
        version: m.version,
        needs: m.requires,
        packages: BTreeMap::from([(cpu.to_string(), package)]),
    })
}

pub fn add(repo: &str) -> Result<()> {
    let mut list = List::load()?;
    let entry = latest(repo)?;
    if list.extensions.iter().any(|e| e.id == entry.id) {
        bail!("'{0}' is already listed (to update it: cargo ext update {0})", entry.id);
    }
    println!("Added {} {}. Commit extensions.json and open a pull request.", entry.name, entry.version);
    list.extensions.push(entry);
    list.save()
}

pub fn update(id: &str) -> Result<()> {
    let mut list = List::load()?;
    let old = list.extensions.iter_mut().find(|e| e.id == id);
    let old = old.with_context(|| format!("'{id}' is not listed"))?;
    let new = latest(&old.repo)?;
    check_update(old, &new)?;
    println!("Updated {} to {}. Commit extensions.json and open a pull request.", new.name, new.version);
    *old = new;
    list.save()
}

fn check_update(old: &Entry, new: &Entry) -> Result<()> {
    ensure!(new.id == old.id, "the id changed from '{}' to '{}'", old.id, new.id);
    ensure!(
        parse_version(&new.version) > parse_version(&old.version),
        "{}: the version must be higher than {}",
        old.id,
        old.version
    );
    Ok(())
}

/// Check the list. With `base`, also download everything that changed since then.
pub fn check(base: Option<&str>) -> Result<()> {
    let list = List::load()?;
    if let Some(base) = base {
        let out = Command::new("git").args(["show", &format!("{base}:{PATH}")]).output()?;
        ensure!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr).trim());
        let before = List::parse(&String::from_utf8(out.stdout)?)?;
        for entry in &list.extensions {
            let old = before.extensions.iter().find(|e| e.id == entry.id);
            if old == Some(entry) {
                continue;
            }
            if let Some(old) = old {
                check_update(old, entry)?;
                if old.repo != entry.repo {
                    println!("warning: {} moved from {} to {}", entry.id, old.repo, entry.repo);
                }
            }
            for (cpu, package) in &entry.packages {
                let file = format!("{}-{cpu}.tar.gz", entry.id);
                let bytes = fetch_package(&entry.repo, &entry.version, &file)?;
                let mut found = describe(&entry.repo, cpu, &bytes).with_context(|| file.clone())?;
                ensure!(found.packages.get(cpu) == Some(package), "{file}: the checksum is wrong");
                found.packages = entry.packages.clone();
                ensure!(found == *entry, "{file}: the listing doesn't match its manifest");
            }
            println!("{} {} passed", entry.name, entry.version);
        }
    }
    println!("{} extension(s) listed", list.extensions.len());
    Ok(())
}
