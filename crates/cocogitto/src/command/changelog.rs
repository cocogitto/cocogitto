use crate::conventional::changelog::context::MonoRepoContext;
use crate::conventional::changelog::context::PackageBumpContext;
use crate::conventional::changelog::release::Release;
use crate::conventional::changelog::template::Template;

use crate::conventional::changelog::ReleaseType;
use crate::CocoGitto;
use anyhow::anyhow;
use anyhow::Result;
use cocogitto_core::SETTINGS;

impl CocoGitto {
    /// ## Get a changelog between two oids
    /// - `from` default value:latest tag or else first commit
    /// - `to` default value:`HEAD` or else first commit
    pub fn get_changelog(&self, pattern: &str, _with_child_releases: bool) -> Result<Release> {
        let commit_range = self
            .repository
            .revwalk(self.repository.revspec_from_str(pattern)?)?;
        Release::try_from(commit_range).map_err(Into::into)
    }

    pub fn get_monorepo_changelog(
        &self,
        pattern: &str,
        template: Template,
        unified: bool,
    ) -> Result<String> {
        let mut packages = vec![];

        let mut package_data: Vec<(&String, String)> = SETTINGS
            .monorepo
            .as_ref()
            .map(|m| m.packages.iter())
            .unwrap_or_default()
            .map(|(name, p)| (name, p.path.to_string_lossy().to_string()))
            .collect();
        package_data.sort_by_key(|&(name, _)| name);

        let pattern = self.repository.revspec_from_str(pattern)?;
        for (package_name, package_path) in package_data.iter() {
            let range = self
                .repository
                .get_commit_range_for_package(pattern, package_name)?;
            if range.is_empty() {
                continue;
            }

            let from = Some(range.from_oid().into_version(Some(package_name)));

            let version = range.to_oid().into_version(Some(package_name));

            let context = PackageBumpContext {
                package_name,
                package_path,
                version,
                from,
            };

            packages.push(context);
        }
        let context = MonoRepoContext {
            package_lock: false,
            packages,
        };

        let commit_range = if unified {
            self.repository.revwalk(pattern)?
        } else {
            self.repository
                .get_commit_range_for_monorepo_global(pattern)?
        };

        let changelog = Release::try_from(commit_range)?;

        changelog
            .into_markdown(template, ReleaseType::MonoRepo(context))
            .map_err(Into::into)
    }

    pub fn get_changelog_at_tag(&self, tag: &str, template: Template) -> Result<String> {
        let changelog = self.get_changelog(tag, false)?;

        changelog
            .into_markdown(template, ReleaseType::Standard)
            .map_err(|err| anyhow!(err))
    }
}
