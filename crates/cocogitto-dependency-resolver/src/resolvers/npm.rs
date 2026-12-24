use crate::resolvers::DependencyResolver;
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

        let packages = workspaces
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
