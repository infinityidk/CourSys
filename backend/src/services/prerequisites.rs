use crate::{
    models::catalog::{Dependency, Leaf, Node},
    utils::tis::{TisClient, TisError},
};
use async_recursion::async_recursion;
use futures::{StreamExt, TryStreamExt};
use itertools::Itertools;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::LazyLock;

pub type Clauses = Vec<Vec<Dependency>>;
type Records = BTreeMap<String, Clauses>;

// TIS attaches prerequisites to a course, not to its teaching assignments.
static BUNDLED: LazyLock<Records> = LazyLock::new(|| {
    serde_json::from_slice(include_bytes!("../../resources/prerequisites.json"))
        .expect("invalid bundled prerequisites")
});

#[derive(Default)]
pub struct Prerequisites {
    changes: Records,
    path: Option<PathBuf>,
}

struct BuildCnfContext<'a> {
    tis: &'a TisClient,
    leaves: &'a BTreeMap<String, BTreeSet<Dependency>>,
    course_id: &'a str,
    course_code: &'a str,
    list_type: &'a str,
}

#[derive(Deserialize)]
struct LeafResponse {
    list: Vec<Leaf>,
}

#[derive(Deserialize)]
struct NodeResponse {
    #[serde(rename = "kzList1")]
    nodes: Vec<Node>,
}

async fn fetch_leaves(
    tis: &TisClient,
    course_id: &str,
) -> anyhow::Result<BTreeMap<String, BTreeSet<Dependency>>> {
    let response: LeafResponse = tis
        .json(
            tis.post("/kck/xxxxkzkc/queryXxkc")
                .json(&serde_json::json!({ "kcid": course_id })),
        )
        .await?;
    let mut leaves = BTreeMap::new();
    for raw in response.list {
        let code = raw.code.trim();
        let name = raw.name.trim();
        anyhow::ensure!(
            !code.is_empty() && !name.is_empty(),
            TisError::InvalidResponse
        );
        leaves
            .entry(raw.group_code)
            .or_insert_with(BTreeSet::new)
            .insert(Dependency {
                code: code.to_owned(),
                name: name.to_owned(),
            });
    }
    Ok(leaves)
}

fn combine(
    children: Vec<Clauses>,
    relation: Option<&str>,
    course_code: &str,
) -> anyhow::Result<Clauses> {
    anyhow::ensure!(!children.is_empty(), TisError::InvalidResponse);
    let mut clauses: Clauses = if relation == Some("1") {
        children
            .into_iter()
            .multi_cartesian_product()
            .map(|choices| choices.into_iter().flatten().sorted().dedup().collect())
            .collect()
    } else {
        children.into_iter().flatten().collect()
    };
    clauses.sort_unstable();
    clauses.dedup();
    // Some TIS parents omit the relation (e.g. BMEB215). Only accept the
    // conjunction if these exact groups were verified in the bundled table.
    anyhow::ensure!(
        relation.is_some() || BUNDLED.get(course_code) == Some(&clauses),
        TisError::InvalidResponse
    );
    Ok(clauses)
}

#[async_recursion]
async fn build_cnf(
    ctx: &BuildCnfContext<'_>,
    parent: Option<Node>,
    depth: usize,
) -> anyhow::Result<Clauses> {
    anyhow::ensure!(depth < 16, TisError::InvalidResponse);
    let (params, relation) = match &parent {
        None => (
            vec![
                ("kzdm", ""),
                ("kcid", ctx.course_id),
                ("kzlx", ctx.list_type),
            ],
            Some("2"),
        ),
        Some(node) if node.relation.is_none() && node.parent.as_deref() != Some("1") => {
            let courses = ctx
                .leaves
                .get(&node.group_code)
                .ok_or(TisError::InvalidResponse)?;
            return Ok(vec![courses.iter().cloned().collect()]);
        }
        Some(node) => (
            vec![("kzdm", node.group_code.as_str())],
            node.relation.as_deref(),
        ),
    };
    let response: NodeResponse = ctx
        .tis
        .json(ctx.tis.post("/kck/xxxxkzkc/queryKzxx").form(&params))
        .await?;
    let children = futures::stream::iter(response.nodes)
        .map(|node| build_cnf(ctx, Some(node), depth + 1))
        .buffered(3)
        .try_collect()
        .await?;
    combine(children, relation, ctx.course_code)
}

pub async fn fetch_dependency_tree(
    tis: &TisClient,
    course_id: &str,
    course_code: &str,
) -> anyhow::Result<Clauses> {
    let leaves = fetch_leaves(tis, course_id).await?;
    if leaves.is_empty() {
        return Ok(vec![]);
    }
    let ctx = BuildCnfContext {
        tis,
        leaves: &leaves,
        course_id,
        course_code,
        list_type: "1",
    };
    match build_cnf(&ctx, None, 0).await {
        Err(error)
            if matches!(
                error.downcast_ref::<TisError>(),
                Some(TisError::InvalidResponse)
            ) =>
        {
            let fallback = BuildCnfContext {
                list_type: "2",
                ..ctx
            };
            build_cnf(&fallback, None, 0).await
        }
        result => result,
    }
}

impl Prerequisites {
    pub async fn load() -> Self {
        let path = dirs::cache_dir().map(|dir| dir.join("CourSys").join("prerequisites.json"));
        Self::load_from(path).await
    }

    async fn load_from(path: Option<PathBuf>) -> Self {
        let mut changes = match &path {
            Some(path) => tokio::fs::read(path)
                .await
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Records>(&bytes).ok())
                .unwrap_or_default(),
            None => Records::new(),
        };
        changes.retain(|code, value| BUNDLED.get(code) != Some(value));
        Self { changes, path }
    }

    pub fn get(&self, code: &str) -> Option<&Clauses> {
        self.changes.get(code).or_else(|| BUNDLED.get(code))
    }

    pub async fn update(&mut self, code: String, value: Clauses) -> std::io::Result<()> {
        if self.get(&code) == Some(&value) {
            return Ok(());
        }
        if BUNDLED.get(&code) == Some(&value) {
            self.changes.remove(&code);
        } else {
            self.changes.insert(code, value);
        }
        let Some(path) = &self.path else {
            return Ok(());
        };
        if self.changes.is_empty() {
            return match tokio::fs::remove_file(path).await {
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
                result => result,
            };
        }
        if let Some(dir) = path.parent() {
            tokio::fs::create_dir_all(dir).await?;
        }
        let tmp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        tokio::fs::write(&tmp, serde_json::to_vec(&self.changes)?).await?;
        if let Err(err) = tokio::fs::rename(&tmp, path).await {
            let _ = tokio::fs::remove_file(tmp).await;
            return Err(err);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_records_distinguish_unknown_courses_from_those_without_prerequisites() {
        let table = Prerequisites::default();
        assert!(
            table.get("CS203").unwrap()[0]
                .iter()
                .any(|d| d.code == "CS109")
        );
        assert_eq!(table.get("ACA6007"), Some(&vec![]));
        assert_eq!(table.get("UNKNOWN"), None);
        for (code, clauses) in BUNDLED.iter() {
            assert!(!code.trim().is_empty());
            for choices in clauses {
                assert!(!choices.is_empty(), "{code}");
                assert!(
                    choices
                        .iter()
                        .all(|v| !v.code.trim().is_empty() && !v.name.trim().is_empty()),
                    "{code}"
                );
            }
        }
    }

    #[test]
    fn combining_groups_is_order_independent_and_deduplicates_alternatives() {
        let dependency = |code: &str| Dependency {
            code: code.into(),
            name: code.into(),
        };
        let (a, b, c) = (dependency("A"), dependency("B"), dependency("C"));
        let children = vec![
            vec![vec![c.clone()], vec![a.clone()]],
            vec![vec![b.clone(), c.clone()]],
        ];
        assert_eq!(
            combine(children.clone(), Some("1"), "TEST").unwrap(),
            vec![
                vec![a.clone(), b.clone(), c.clone()],
                vec![b.clone(), c.clone()]
            ]
        );
        assert_eq!(
            combine(children, Some("2"), "TEST").unwrap(),
            vec![vec![a], vec![b, c.clone()], vec![c]]
        );
    }

    #[test]
    fn missing_relations_need_matching_verified_groups() {
        let verified = &BUNDLED["BMEB215"];
        assert_eq!(verified.len(), 2);
        let mut children = vec![vec![verified[1].clone()], vec![verified[0].clone()]];
        assert_eq!(
            &combine(children.clone(), None, "BMEB215").unwrap(),
            verified
        );
        assert!(combine(children.clone(), None, "UNKNOWN").is_err());
        children[1][0].pop();
        assert!(combine(children, None, "BMEB215").is_err());
        assert!(combine(vec![], Some("2"), "BMEB215").is_err());
    }

    #[tokio::test]
    async fn only_changes_are_saved_and_reverting_to_the_bundle_clears_them() {
        let root = std::env::temp_dir().join(format!("coursys-{}", uuid::Uuid::new_v4()));
        let path = root.join("prerequisites.json");
        let load = || Prerequisites::load_from(Some(path.clone()));
        let mut deps = load().await;
        let original = deps.get("CS203").unwrap().clone();
        deps.update("CS203".into(), original.clone()).await.unwrap();
        assert!(!path.exists());
        deps.update("CS203".into(), vec![]).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Records>(&tokio::fs::read(&path).await.unwrap()).unwrap(),
            Records::from([("CS203".into(), vec![])])
        );
        let mut reloaded = load().await;
        assert_eq!(reloaded.get("CS203"), Some(&vec![]));
        assert_eq!(reloaded.get("ACA6007"), Some(&vec![]));
        reloaded
            .update("CS203".into(), original.clone())
            .await
            .unwrap();
        assert!(!path.exists());
        tokio::fs::write(&path, b"{").await.unwrap();
        assert_eq!(load().await.get("CS203"), Some(&original));
        tokio::fs::remove_dir_all(root).await.unwrap();
    }
}
