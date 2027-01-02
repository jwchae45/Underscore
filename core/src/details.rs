//! What the root paper of a project is known by, as the user can edit it.

use crate::error::CoreError;
use crate::identifiers::{arxiv_id_from, doi_from, work_id_from};
use crate::openalex::model::Work;
use crate::paper_key;
use crate::papers::PaperIdentity;
use crate::projects::{Project, Projects};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectDetails {
    /// What the project is called while the paper has none.
    pub title: String,
    pub authors: Vec<String>,
    pub year: Option<i32>,
    pub venue: Option<String>,
    pub doi: Option<String>,
    pub arxiv_id: Option<String>,
    /// None until the paper is identified.
    pub openalex_id: Option<String>,
}

impl ProjectDetails {
    fn new(title: String, identity: PaperIdentity, openalex_id: Option<String>) -> ProjectDetails {
        ProjectDetails {
            title,
            authors: identity.authors,
            year: identity.year,
            venue: identity.venue,
            doi: identity.doi,
            arxiv_id: identity.arxiv_id,
            openalex_id,
        }
    }

    /// What they say of the paper. Fails when a value cannot be one.
    fn identity(&self) -> Result<PaperIdentity, CoreError> {
        if self.year.is_some_and(|year| !(1000..=2200).contains(&year)) {
            return Err(CoreError::InvalidYear(
                "A year is between 1000 and 2200.".to_owned(),
            ));
        }
        let doi = written(&self.doi).map(|doi| doi_from(doi).ok_or(CoreError::InvalidDoi));
        let arxiv_id =
            written(&self.arxiv_id).map(|id| arxiv_id_from(id).ok_or(CoreError::InvalidArxivId));
        let authors = self.authors.iter().map(|name| name.trim());
        Ok(PaperIdentity {
            doi: doi.transpose()?,
            arxiv_id: arxiv_id.transpose()?,
            title: Some(self.title.trim().to_owned()),
            authors: authors
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect(),
            year: self.year,
            venue: written(&self.venue).map(str::to_owned),
        })
    }
}

fn written(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|v| !v.is_empty())
}

impl Projects<'_> {
    pub async fn details(&self, id: &str) -> Result<ProjectDetails, CoreError> {
        let project = self.require(id).await?;
        let key = project.root_paper_key;
        let paper = self.core.papers().require(&key).await?;
        let openalex_id = paper_key::is_work_id(&key).then_some(key);
        Ok(ProjectDetails::new(
            project.title.unwrap_or(project.name),
            paper.identity,
            openalex_id,
        ))
    }

    /// Writes everything at once. What differs from what the paper was known by stays as written,
    /// whatever OpenAlex says later. With the id of another work the paper becomes that work,
    /// without one it stays the work it is. Fails when a value cannot be one or
    /// when the library has a paper of that work already.
    pub async fn edit(&self, id: &str, details: &ProjectDetails) -> Result<Project, CoreError> {
        let project = self.require(id).await?;
        let key = project.root_paper_key;
        if details.title.trim().is_empty() {
            return Err(CoreError::BlankTitle);
        }
        let mut identity = details.identity()?;
        if project.title.is_none() && identity.title.as_ref() == Some(&project.name) {
            identity.title = None;
        }
        let papers = self.core.papers();
        match self.other_work(&key, details).await? {
            Some(work) => papers.promote(&key, &work, Some(&identity)).await?,
            None => papers.edit(&key, &identity).await?,
        }
        self.require(id).await
    }

    async fn other_work(
        &self,
        key: &str,
        details: &ProjectDetails,
    ) -> Result<Option<Work>, CoreError> {
        let Some(wanted) = written(&details.openalex_id).filter(|wanted| *wanted != key) else {
            return Ok(None);
        };
        let wanted = work_id_from(wanted).ok_or(CoreError::InvalidWorkId)?;
        let work = self.core.openalex().work(&wanted).await?;
        let work = work.ok_or(CoreError::UnknownWork(wanted))?;
        let papers = self.core.papers();
        let found = work.openalex_id();
        if found == key {
            return Ok(None);
        }
        if papers.is_held(found)? || papers.get(found).await?.is_some() {
            return Err(CoreError::DuplicateWork);
        }
        Ok(Some(work))
    }

    /// Looks up which work the root paper is, by an address or else by its PDF, and changes
    /// nothing. None when nothing is found.
    pub async fn detect(
        &self,
        id: &str,
        address: Option<&str>,
    ) -> Result<Option<ProjectDetails>, CoreError> {
        let project = self.require(id).await?;
        let openalex = self.core.openalex();
        let work = match address {
            Some(address) => openalex.work_at(address).await?.0,
            None => openalex.detect(&project.root_paper_key).await?,
        };
        Ok(work.map(|work| {
            let identity = PaperIdentity::from(&work);
            let title = identity
                .title
                .clone()
                .or(project.title)
                .unwrap_or(project.name);
            ProjectDetails::new(title, identity, Some(work.openalex_id().to_owned()))
        }))
    }
}
