//! Cocogitto Dependency Resolver
//!
//! This crate provides dependency resolution functionality for Cocogitto.
use crate::resolvers::cargo::CargoResolver;
use crate::resolvers::maven::MavenResolver;
use crate::resolvers::npm::NpmResolver;
use crate::resolvers::DependencyResolver;
use petgraph::algo::{tarjan_scc, toposort};
use petgraph::graphmap::DiGraphMap;
use std::io;
use std::path::Path;

mod resolvers;

pub enum DepGraphResolver {
    Cargo,
    Maven,
    Npm,
}

impl DepGraphResolver {
    /// Sort packages so that each one comes after its dependencies. The packages
    /// of a dependency cycle are kept together, in no dependency order.
    ///
    /// # Errors
    ///
    /// Fails on an unreadable or invalid npm manifest.
    pub fn topological_sort(&self, path: impl AsRef<Path>) -> io::Result<Vec<String>> {
        let mut graph = DiGraphMap::new();
        let mut all_packages = vec![];

        let dependencies = &self.get_dependencies(path)?;
        for (package, deps) in dependencies {
            graph.add_node(package);
            all_packages.push(package);
            for dep in deps {
                graph.add_node(dep);
                graph.add_edge(dep, package, 1);
            }
        }

        let sorted = toposort(&graph, None).unwrap_or_else(|_| {
            // Components come out dependents first, so reverse them
            tarjan_scc(&graph).into_iter().rev().flatten().collect()
        });

        Ok(sorted.into_iter().cloned().collect())
    }

    fn get_dependencies(&self, path: impl AsRef<Path>) -> io::Result<Vec<(String, Vec<String>)>> {
        let path = path.as_ref();
        match self {
            DepGraphResolver::Cargo => CargoResolver.get_dependencies(path),
            DepGraphResolver::Maven => MavenResolver.get_dependencies(path),
            DepGraphResolver::Npm => NpmResolver.get_dependencies(path),
        }
    }
}
