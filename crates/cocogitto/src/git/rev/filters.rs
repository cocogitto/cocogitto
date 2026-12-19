use cocogitto_settings::MonoRepoPackage;
use globset::{Candidate, GlobBuilder, GlobSet, GlobSetBuilder};
use std::path::Path;

fn strip_leading_dot_slash(mut pattern: &str) -> &str {
    while let Some(stripped) = pattern.strip_prefix("./") {
        pattern = stripped;
    }
    pattern
}

#[derive(Debug)]
pub(crate) struct PackagePathFilter {
    include: GlobSet,
    exclude: GlobSet,
}

impl PackagePathFilter {
    pub(super) fn from_package(package: &MonoRepoPackage) -> Self {
        Self::new(
            package.path.to_str().expect("valid package path"),
            &package.include,
            &package.ignore,
        )
    }

    pub(super) fn is_match<P: AsRef<Path> + ?Sized>(&self, path: &P) -> bool {
        let candidate = Candidate::new(path);
        self.include.is_match_candidate(&candidate) && !self.exclude.is_match_candidate(&candidate)
    }

    fn new(package_path: &str, include_paths: &[String], exclude_paths: &[String]) -> Self {
        let normalized_package_path = strip_leading_dot_slash(package_path).trim_end_matches('/');
        let package_glob = if normalized_package_path.is_empty() || normalized_package_path == "." {
            "**".to_string()
        } else {
            format!("{normalized_package_path}/**")
        };

        let include = {
            let mut builder = GlobSetBuilder::new();
            builder.add(
                GlobBuilder::new(package_glob.as_str())
                    .literal_separator(true)
                    .build()
                    .expect("glob should be valid"),
            );
            for include in include_paths {
                builder.add(
                    GlobBuilder::new(strip_leading_dot_slash(include))
                        .literal_separator(true)
                        .build()
                        .expect("glob should be valid"),
                );
            }
            builder.build().expect("valid globset")
        };
        let exclude = {
            let mut builder = GlobSetBuilder::new();
            for exclude in exclude_paths {
                builder.add(
                    GlobBuilder::new(strip_leading_dot_slash(exclude))
                        .literal_separator(true)
                        .build()
                        .expect("glob should be valid"),
                );
            }
            builder.build().expect("valid globset")
        };

        PackagePathFilter { include, exclude }
    }
}

#[cfg(test)]
mod test {
    use super::PackagePathFilter;

    #[test]
    fn matches_package_path_with_trailing_slash() {
        let filter = PackagePathFilter::new("src/package-a/", &[], &[]);
        assert!(filter.is_match("src/package-a/lib.rs"));
        assert!(filter.is_match("src/package-a/nested/file.rs"));
        assert!(!filter.is_match("src/package-b/lib.rs"));
    }

    #[test]
    fn matches_package_path_and_globs_with_leading_dot_slash() {
        let filter = PackagePathFilter::new(
            "./package-a",
            &["./shared/**".to_string(), "./afile".to_string()],
            &["./package-a/ignored/**".to_string()],
        );
        assert!(filter.is_match("package-a/lib.rs"));
        assert!(filter.is_match("shared/util.rs"));
        assert!(filter.is_match("afile"));
        assert!(!filter.is_match("package-a/ignored/tmp.rs"));
        assert!(!filter.is_match("other/lib.rs"));
    }

    #[test]
    fn matches_root_package_path() {
        let filter_dot = PackagePathFilter::new(".", &[], &[]);
        assert!(filter_dot.is_match("Cargo.toml"));
        assert!(filter_dot.is_match("src/main.rs"));

        let filter_dot_slash = PackagePathFilter::new("./", &[], &[]);
        assert!(filter_dot_slash.is_match("Cargo.toml"));
        assert!(filter_dot_slash.is_match("src/main.rs"));
    }
}
