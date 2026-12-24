use crate::resolvers::DependencyResolver;
use globset::{GlobBuilder, GlobMatcher};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

#[derive(Debug, Deserialize)]
struct PackageJson {
    #[serde(default = "default_name")]
    name: String,
    #[serde(default)]
    dependencies: BTreeMap<String, String>,
    #[serde(default)]
    #[serde(rename = "devDependencies")]
    dev_dependencies: BTreeMap<String, String>,
    workspaces: Option<Workspaces>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Workspaces {
    List(Vec<String>),
    // Yarn also accepts `{ "packages": [..], "nohoist": [..] }`
    Object {
        #[serde(default)]
        packages: Vec<String>,
    },
}

fn default_name() -> String {
    "root".to_string()
}

fn parse_manifest(path: &Path, manifest: &str) -> io::Result<PackageJson> {
    serde_json::from_str(manifest)
        .map_err(|err| io::Error::other(format!("failed to parse {}: {err}", path.display())))
}

const GLOB_CHARS: [char; 4] = ['*', '?', '[', '{'];

fn glob_matcher(pattern: &str) -> io::Result<GlobMatcher> {
    let glob = GlobBuilder::new(pattern)
        .literal_separator(true)
        .build()
        .map_err(io::Error::other)?;

    Ok(glob.compile_matcher())
}

/// Directories matching `pattern`, relative to `root`, sorted by path
fn expand_glob(root: &Path, pattern: &str) -> io::Result<Vec<String>> {
    let matcher = glob_matcher(pattern)?;
    let recursive = pattern.contains("**");
    let depth = pattern.split('/').count();

    // Only walk below the leading components which are not globs
    let base: Vec<&str> = pattern
        .split('/')
        .take_while(|component| !component.contains(GLOB_CHARS))
        .collect();

    let mut found = vec![];
    let mut pending = vec![base.join("/")];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = fs::read_dir(root.join(&dir)) else {
            continue;
        };

        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            // `**` does not follow symlinks, they could form a loop
            let is_dir = if recursive {
                entry.file_type().is_ok_and(|kind| kind.is_dir())
            } else {
                entry.path().is_dir()
            };

            if !is_dir || name == "node_modules" || name.starts_with('.') {
                continue;
            }

            let path = if dir.is_empty() {
                name
            } else {
                format!("{dir}/{name}")
            };

            if matcher.is_match(&path) {
                found.push(path.clone());
            }

            if recursive || path.split('/').count() < depth {
                pending.push(path);
            }
        }
    }

    found.sort();
    Ok(found)
}

/// Resolve the `workspaces` patterns to package directories, as npm does: a `!`
/// pattern excludes its matches, unless a later pattern matches it again
fn workspace_dirs(root: &Path, patterns: &[String]) -> io::Result<Vec<String>> {
    let mut included = vec![];
    let mut excluded: Vec<GlobMatcher> = vec![];

    for pattern in patterns {
        let (negated, pattern) = match pattern.strip_prefix('!') {
            Some(pattern) => (true, pattern),
            None => (false, pattern.as_str()),
        };
        let pattern = pattern.trim_start_matches("./").trim_end_matches('/');

        if negated {
            excluded.push(glob_matcher(pattern)?);
        } else {
            excluded.retain(|matcher| !matcher.is_match(pattern));
            included.push(pattern);
        }
    }

    let mut dirs = vec![];
    for pattern in included {
        if pattern.contains(GLOB_CHARS) {
            dirs.extend(expand_glob(root, pattern)?);
        } else {
            dirs.push(pattern.to_string());
        }
    }
    dirs.retain(|dir| !excluded.iter().any(|matcher| matcher.is_match(dir)));

    Ok(dirs)
}

pub(crate) struct NpmResolver;

impl DependencyResolver for NpmResolver {
    fn get_dependencies(&self, path: &Path) -> io::Result<Vec<(String, Vec<String>)>> {
        let mut workspace = path.to_path_buf();
        workspace.pop();
        let root = fs::read_to_string(path)
            .map_err(|err| io::Error::other(format!("failed to read {}: {err}", path.display())))?;
        let root = parse_manifest(path, &root)?;

        let workspaces = match root.workspaces {
            Some(Workspaces::List(packages) | Workspaces::Object { packages }) => packages,
            None => Vec::new(),
        };

        let packages = workspace_dirs(&workspace, &workspaces)?
            .iter()
            .filter_map(|package| {
                let path = workspace.join(package).join("package.json");
                let manifest = fs::read_to_string(&path).ok()?;
                Some(parse_manifest(&path, &manifest))
            })
            .collect::<io::Result<Vec<_>>>()?;

        let packages_name: Vec<String> = packages.iter().map(|p| p.name.clone()).collect();

        let mut dependencies = vec![];
        for package_data in packages {
            let mut all_deps = Vec::new();
            all_deps.extend(
                package_data
                    .dependencies
                    .keys()
                    .filter(|dep| packages_name.contains(dep))
                    .cloned(),
            );
            all_deps.extend(
                package_data
                    .dev_dependencies
                    .keys()
                    .filter(|dep| packages_name.contains(dep))
                    .cloned(),
            );

            dependencies.push((package_data.name, all_deps));
        }

        Ok(dependencies)
    }
}
