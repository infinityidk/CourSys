use crate::{
    models::catalog::{CatalogResponse, Class, Course, Group, RawCourse},
    models::user::UserInfoResponse,
    services::prerequisites::{Clauses, Prerequisites, fetch_dependency_tree},
    utils::{
        parser::{get_era, parse_course_sequence, parse_info, parse_slots},
        tis::{TisClient, split_semester},
    },
};
use dashmap::DashMap;
use futures::{StreamExt, TryStreamExt, stream};
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, OnceCell, RwLock};

#[derive(Default)]
pub struct CatalogCache {
    recent: Mutex<Option<Snapshot>>,
    terms: DashMap<String, HashMap<String, String>>,
    prerequisites: OnceCell<RwLock<Prerequisites>>,
    // Concurrent requests for the same course share one lookup, even across terms.
    lookups: DashMap<String, Arc<Mutex<Option<Instant>>>>,
}

struct Snapshot {
    semester: String,
    fetched: Instant,
    data: Arc<CatalogResponse>,
}

pub enum Lookup {
    Ready(Clauses),
    Missing,
    TooSoon,
}

impl CatalogCache {
    pub async fn courses(
        &self,
        tis: &TisClient,
        user: &UserInfoResponse,
        semester: &str,
        refresh: bool,
    ) -> anyhow::Result<Arc<CatalogResponse>> {
        let (year, season) =
            split_semester(semester).ok_or_else(|| anyhow::anyhow!("Invalid semester"))?;
        // Share one recent catalog across a chain of tools. A desktop refresh
        // still goes to TIS, even when the previous query is only seconds old.
        let mut recent = self.recent.lock().await;
        if !refresh
            && let Some(snapshot) = recent.as_ref()
            && snapshot.semester == semester
            && snapshot.fetched.elapsed() < Duration::from_secs(60)
        {
            return Ok(snapshot.data.clone());
        }
        let first = tis.catalog_page(year, season, 1, 500).await?.courses;
        let mut rows = first.list;
        let mut pages = stream::iter(2..=first.pages)
            .map(|n| tis.catalog_page(year, season, n, 500))
            .buffered(3);
        while let Some(page) = pages.try_next().await? {
            rows.extend(page.courses.list);
        }
        let result = assemble(rows, &*self.table().await.read().await, user);
        self.terms.insert(
            semester.to_owned(),
            result
                .courses
                .iter()
                .map(|c| (c.id.clone(), c.code.clone()))
                .collect(),
        );
        let data = Arc::new(result);
        *recent = Some(Snapshot {
            semester: semester.into(),
            fetched: Instant::now(),
            data: data.clone(),
        });
        Ok(data)
    }

    async fn table(&self) -> &RwLock<Prerequisites> {
        self.prerequisites
            .get_or_init(|| async { RwLock::new(Prerequisites::load().await) })
            .await
    }

    pub async fn dependencies(
        &self,
        tis: &TisClient,
        semester: &str,
        id: &str,
        refresh: bool,
    ) -> anyhow::Result<Lookup> {
        let Some(code) = self
            .terms
            .get(semester)
            .and_then(|ids| ids.get(id).cloned())
        else {
            return Ok(Lookup::Missing);
        };
        let gate = self.lookups.entry(id.to_owned()).or_default().clone();
        let mut last = gate.lock().await;
        let table = self.table().await;
        if !refresh && let Some(found) = table.read().await.get(&code) {
            return Ok(Lookup::Ready(found.clone()));
        }
        if last.is_some_and(|at| at.elapsed() < Duration::from_mins(1)) {
            return Ok(Lookup::TooSoon);
        }
        let tree = fetch_dependency_tree(tis, id, &code).await?;
        *last = Some(Instant::now());
        if let Err(err) = table.write().await.update(code.clone(), tree.clone()).await {
            tracing::warn!(%err, "Failed to persist prerequisites");
        }
        // Keep the cached catalog usable across a series of prerequisite checks.
        if let Some(snapshot) = self.recent.lock().await.as_mut() {
            for course in &mut Arc::make_mut(&mut snapshot.data).courses {
                if course.code == code {
                    course.dependencies = Some(tree.clone());
                }
            }
        }
        Ok(Lookup::Ready(tree))
    }
}

#[derive(Default)]
struct Section {
    base: Option<RawCourse>,
    groups: Vec<(String, RawCourse)>,
}

fn assemble(
    rows: Vec<RawCourse>,
    deps: &Prerequisites,
    user: &UserInfoResponse,
) -> CatalogResponse {
    let mut by_course = BTreeMap::<_, BTreeMap<String, Section>>::new();
    let mut omitted = 0;
    for row in rows {
        let Ok((class, group)) = parse_course_sequence(&row.seq) else {
            omitted += 1;
            continue;
        };
        let section = by_course
            .entry((row.code.clone(), row.course_id.clone()))
            .or_default()
            .entry(class)
            .or_default();
        if let Some(group) = group {
            section.groups.push((group, row));
        } else if section.base.replace(row).is_some() {
            omitted += 1;
        }
    }

    let mut courses = Vec::new();
    for ((code, id), sections) in by_course {
        let mut course = None;
        for (seq, section) in sections {
            let Some(base) = section.base else {
                omitted += section.groups.len();
                continue;
            };
            let item = course.get_or_insert_with(|| Course {
                era: get_era(&code, &base.level),
                code: code.clone(),
                id: id.clone(),
                name: base.name.clone(),
                credits: base.credits.clone(),
                category: base.category.clone(),
                nature: base.nature.clone(),
                department: base.department.clone(),
                classes: vec![],
                dependencies: deps.get(&code).cloned(),
            });
            let slots = parse_slots(base.slots.as_deref());
            let mut groups: Vec<_> = section
                .groups
                .into_iter()
                .map(|(seq, row)| Group {
                    seq,
                    id: row.id,
                    teacher: row.teacher,
                    counts: row.counts,
                    slots: parse_slots(row.slots.as_deref())
                        .into_iter()
                        .filter(|s| !slots.contains(s))
                        .collect(),
                })
                .collect();
            groups.sort_by_key(|g| g.seq.parse::<u8>().unwrap_or_default());
            if groups.is_empty() {
                groups.push(Group {
                    id: base.id,
                    seq: "0".into(),
                    teacher: None,
                    counts: base.counts,
                    slots: vec![],
                });
            }
            item.classes.push(Class {
                seq,
                teacher: base.teacher,
                language: base.language,
                department: base.department,
                restricted: user.restricted(base.allowed.as_deref(), base.denied.as_deref()),
                allowed: base.allowed,
                denied: base.denied,
                info: base.info.as_deref().and_then(parse_info),
                note: base.note,
                slots,
                groups,
            });
        }
        courses.extend(course);
    }
    CatalogResponse { courses, omitted }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(seq: &str, slots: &str) -> RawCourse {
        serde_json::from_value(serde_json::json!({
            "kxh":seq, "pylx":"1","kcdm":"SAMPLE101","kcmc":"编程","xf":"3",
            "kclbmc":"必修","kkyxmc":"学院","kcid":"course","pkjgmx":slots,"id":seq,
            "bksrl":"40","bksyxrs":"42","bksyxrlrs":"39"
        }))
        .unwrap()
    }

    #[test]
    fn grouping_is_deterministic_and_does_not_repeat_main_slots() {
        let main = "<p>1-16周,星期一第3-4节 A</p>";
        let rows = vec![
            row("002", ""),
            row("001B", main),
            row("001A", &format!("<p>2-8双,14周,星期三第1-2节 B</p>{main}")),
            row("001", main),
            row("bad", ""),
            row("003A", ""),
        ];
        let result = assemble(
            rows,
            &Prerequisites::default(),
            &UserInfoResponse::default(),
        );
        assert_eq!(result.omitted, 2);
        let course = &result.courses[0];
        assert!(course.dependencies.is_none());
        assert_eq!(course.classes[0].seq, "01");
        assert_eq!(course.classes[0].slots.len(), 1);
        assert_eq!(course.classes[0].groups[0].slots[0].weeks, [2, 4, 6, 8, 14]);
        assert!(course.classes[0].groups[1].slots.is_empty());
        assert_eq!(course.classes[1].groups[0].id, "002");
        assert_eq!(
            course.classes[1].groups[0]
                .counts
                .undergraduate_number
                .as_deref(),
            Some("42")
        );
    }

    #[tokio::test]
    async fn prerequisites_are_shared_but_each_term_must_offer_the_course() {
        let cache = CatalogCache::default();
        let tis = TisClient::new(reqwest::Client::new());
        tis.expire(); // Fail the test if a cached read attempts a network request.
        let mut data = Prerequisites::default();
        data.update("TEST".into(), vec![]).await.unwrap();
        cache
            .prerequisites
            .get_or_init(|| async { RwLock::new(data) })
            .await;
        for term in ["2025-20261", "2026-20272"] {
            cache.terms.insert(
                term.into(),
                HashMap::from([("course".into(), "TEST".into())]),
            );
            let result = cache
                .dependencies(&tis, term, "course", false)
                .await
                .unwrap();
            assert!(matches!(result, Lookup::Ready(list) if list.is_empty()));
        }
        let result = cache
            .dependencies(&tis, "2026-20273", "course", false)
            .await
            .unwrap();
        assert!(matches!(result, Lookup::Missing));
    }

    #[test]
    fn published_terms_with_no_rows_remain_empty() {
        let result = assemble(
            vec![],
            &Prerequisites::default(),
            &UserInfoResponse::default(),
        );
        assert!(result.courses.is_empty());
        assert_eq!(result.omitted, 0);
    }
}
