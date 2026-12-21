use git2::Commit;

use crate::git::oid::CommitInfo;

pub mod cache;
pub mod filters;
pub mod revspec;
pub mod revwalk;

#[derive(Debug)]
pub struct CommitIter<'repo>(Vec<(CommitInfo, Commit<'repo>)>, Option<CommitInfo>);

impl<'repo> CommitIter<'repo> {
    pub fn new(commits: Vec<(CommitInfo, Commit<'repo>)>, from: Option<CommitInfo>) -> Self {
        CommitIter(commits, from)
    }

    /// The commit the range starts after, if the range has a lower bound
    pub fn from(&self) -> Option<CommitInfo> {
        self.1.clone()
    }

    pub fn single(oid_of: CommitInfo, commit: Commit<'repo>) -> Self {
        CommitIter::<'repo>(vec![(oid_of, commit)], None)
    }

    pub fn from_oid(&self) -> CommitInfo {
        self.0.last().expect("non empty commit range").0.clone()
    }

    pub fn to_oid(&self) -> CommitInfo {
        self.0.first().expect("non empty commit range").0.clone()
    }

    pub fn iter_commits(&self) -> impl Iterator<Item = &'_ Commit<'_>> {
        self.0.iter().map(|(_, commit)| commit)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<'repo> IntoIterator for CommitIter<'repo> {
    type Item = (CommitInfo, Commit<'repo>);
    type IntoIter = std::vec::IntoIter<Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}
