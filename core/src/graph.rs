//! The citation graph of a project from OpenAlex's `referenced_works`; a complete cached graph
//! outranks a failed recompute.

use crate::error::CoreError;
use crate::facade::Core;
use crate::openalex::model::Work;
use crate::util::now;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphNode {
    pub openalex_id: String,
    /// 0 for the root, 1 for a resolved reference.
    pub level: i32,
    pub title: Option<String>,
    pub year: Option<i32>,
    pub cited_by_count: i64,
    /// How many level-1 members cite this node.
    pub intra_set_indegree: i32,
    pub held: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphEdge {
    pub citing: String,
    pub cited: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphResponse {
    pub root: String,
    pub computed_at: String,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    /// Served from the cache because the recompute could not run.
    pub stale: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GraphView {
    Ready { graph: GraphResponse },
    RootUnresolved { paper_key: String },
    Unavailable { reason: String, code: String },
}

struct Input {
    id: String,
    title: Option<String>,
    year: Option<i32>,
    cited_by_count: i64,
    referenced: Vec<String>,
}

fn input(work: &Work) -> Input {
    Input {
        id: work.openalex_id().to_owned(),
        title: work.resolved_title().map(str::to_owned),
        year: work.publication_year,
        cited_by_count: work.cited_by_count,
        referenced: work.referenced_work_ids(),
    }
}

fn compute(
    root: &Input,
    members: &[Input],
    held: &dyn Fn(&str) -> bool,
) -> (Vec<GraphNode>, Vec<GraphEdge>) {
    let members: BTreeMap<&str, &Input> = members
        .iter()
        .filter(|m| m.id != root.id)
        .map(|m| (m.id.as_str(), m))
        .collect();
    let cites: BTreeMap<&str, BTreeSet<&str>> = members
        .iter()
        .map(|(id, m)| {
            (
                *id,
                m.referenced
                    .iter()
                    .map(String::as_str)
                    .filter(|t| t != id)
                    .collect(),
            )
        })
        .collect();
    let indegree = |target: &str| cites.values().filter(|set| set.contains(target)).count() as i32;
    let mut nodes = vec![GraphNode {
        openalex_id: root.id.clone(),
        level: 0,
        title: root.title.clone(),
        year: root.year,
        cited_by_count: root.cited_by_count,
        intra_set_indegree: indegree(&root.id),
        held: held(&root.id),
    }];
    nodes.extend(members.values().map(|m| GraphNode {
        openalex_id: m.id.clone(),
        level: 1,
        title: m.title.clone(),
        year: m.year,
        cited_by_count: m.cited_by_count,
        intra_set_indegree: indegree(&m.id),
        held: held(&m.id),
    }));
    let mut edges: BTreeSet<(&str, &str)> =
        members.keys().map(|id| (root.id.as_str(), *id)).collect();
    for (id, targets) in &cites {
        for target in targets {
            if *target == root.id || members.contains_key(target) {
                edges.insert((id, target));
            }
        }
    }
    (
        nodes,
        edges
            .into_iter()
            .map(|(a, b)| GraphEdge {
                citing: a.to_owned(),
                cited: b.to_owned(),
            })
            .collect(),
    )
}

pub struct Graph<'a> {
    core: &'a Core,
}

impl Core {
    pub fn graph(&self) -> Graph<'_> {
        Graph { core: self }
    }
}

impl Graph<'_> {
    async fn cached(&self, root: &str) -> Result<Option<GraphResponse>, CoreError> {
        let library = self.core.library()?;
        let row = sqlx::query(
            "SELECT nodes, edges, computed_at FROM graph_cache WHERE root_paper_key = ?",
        )
        .bind(root)
        .fetch_optional(library.store.pool())
        .await?;
        let Some(row) = row else { return Ok(None) };
        let nodes: Vec<GraphNode> =
            serde_json::from_str(&row.try_get::<String, _>("nodes")?).unwrap_or_default();
        let edges: Vec<GraphEdge> =
            serde_json::from_str(&row.try_get::<String, _>("edges")?).unwrap_or_default();
        if nodes.is_empty() {
            return Ok(None);
        }
        Ok(Some(GraphResponse {
            root: root.to_owned(),
            computed_at: row.try_get("computed_at")?,
            nodes,
            edges,
            stale: false,
        }))
    }

    async fn store(&self, graph: &GraphResponse) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query(
            "INSERT INTO graph_cache (root_paper_key, nodes, edges, computed_at) VALUES (?, ?, ?, ?) \
             ON CONFLICT(root_paper_key) DO UPDATE SET nodes = excluded.nodes, edges = excluded.edges, computed_at = excluded.computed_at",
        )
        .bind(&graph.root)
        .bind(serde_json::to_string(&graph.nodes)?)
        .bind(serde_json::to_string(&graph.edges)?)
        .bind(&graph.computed_at)
        .execute(library.store.pool())
        .await?;
        Ok(())
    }

    async fn members_of(&self, root: &str) -> Result<Vec<String>, CoreError> {
        let view = self.core.extraction().view(root).await?;
        let mut ids: Vec<String> = view
            .outputs
            .bibliography
            .into_iter()
            .filter_map(|r| r.cited.map(|c| c.openalex_id))
            .collect();
        ids.sort();
        ids.dedup();
        ids.retain(|id| id != root);
        Ok(ids)
    }

    /// The project's graph. Served from the cache when its membership still matches;
    /// recomputed otherwise, with the cached graph as the fallback when OpenAlex cannot be
    /// reached or the budget is exhausted.
    pub async fn get(&self, project_id: &str) -> Result<GraphView, CoreError> {
        let project = self
            .core
            .projects()
            .get(project_id)
            .await?
            .ok_or_else(|| CoreError::InvalidInput(format!("no project {project_id}")))?;
        let root = project.root_paper_key;
        if !crate::paper_key::is_work_id(&root) {
            return Ok(GraphView::RootUnresolved { paper_key: root });
        }
        let members = self.members_of(&root).await?;
        let cached = self.cached(&root).await?;
        if let Some(cached) = &cached {
            let cached_ids: BTreeSet<&str> = cached
                .nodes
                .iter()
                .filter(|n| n.level == 1)
                .map(|n| n.openalex_id.as_str())
                .collect();
            let wanted: BTreeSet<&str> = members.iter().map(String::as_str).collect();
            if cached_ids == wanted {
                return Ok(GraphView::Ready {
                    graph: cached.clone(),
                });
            }
        }
        match self.recompute(&root, &members).await {
            Ok(graph) => {
                self.store(&graph).await?;
                Ok(GraphView::Ready { graph })
            }
            Err(e) => match cached {
                Some(mut graph) => {
                    graph.stale = true;
                    Ok(GraphView::Ready { graph })
                }
                None => Ok(GraphView::Unavailable {
                    reason: e.to_string(),
                    code: e.code().to_owned(),
                }),
            },
        }
    }

    async fn recompute(&self, root: &str, members: &[String]) -> Result<GraphResponse, CoreError> {
        let openalex = self.core.openalex();
        let root_work = openalex
            .work(root)
            .await?
            .ok_or_else(|| CoreError::OpenAlex(format!("OpenAlex no longer answers for {root}")))?;
        let mut inputs = Vec::with_capacity(members.len());
        for id in members {
            let work = openalex.work(id).await?.ok_or_else(|| {
                CoreError::OpenAlex(format!("OpenAlex no longer answers for {id}"))
            })?;
            inputs.push(input(&work));
        }
        let layout = self.core.papers().layout()?;
        let held = |id: &str| layout.is_held(id);
        let (nodes, edges) = compute(&input(&root_work), &inputs, &held);
        Ok(GraphResponse {
            root: root.to_owned(),
            computed_at: now(),
            nodes,
            edges,
            stale: false,
        })
    }
}
