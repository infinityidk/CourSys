use crate::{
    api::error::AppError,
    models::catalog::{CatalogResponse, Course, Dependency},
};
use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Search {
    /// 学期代码，如 2026-20272 表示 2027 年春季。
    pub semester: String,
    /// 课号、课程名、院系、课程类别、任课或实践教师。多个词以空格分隔。
    pub query: Option<String>,
    pub credits: Option<f64>,
    /// 从 0 开始，使用上次的 next_offset 继续。
    pub offset: Option<usize>,
    /// 仅需课号和名称时设为 true，便于整学期遍历。
    pub compact: Option<bool>,
    /// 最多返回 50 门，compact 时最多 200 门。
    pub limit: Option<usize>,
    /// 为 true 时重新从 TIS 获取目录。否则可复用一分钟内的数据。
    pub refresh: Option<bool>,
}

pub fn find<'a>(
    catalog: &'a CatalogResponse,
    code: &str,
    id: Option<&str>,
) -> Result<&'a Course, AppError> {
    let mut matches = catalog
        .courses
        .iter()
        .filter(|c| c.code.eq_ignore_ascii_case(code.trim()) && id.is_none_or(|id| id == c.id));
    let first = matches.next().ok_or_else(|| {
        AppError::bad_request("本学期没有此课程，请先用 search_courses 核对课号和 course_id")
    })?;
    if matches.next().is_some() {
        return Err(AppError::bad_request(
            "课号对应多条记录，请用 search_courses 查询并指定 course_id",
        ));
    }
    Ok(first)
}

pub fn search(catalog: &CatalogResponse, query: Search) -> Value {
    let words: Vec<_> = query
        .query
        .as_deref()
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_lowercase)
        .collect();
    let offset = query.offset.unwrap_or_default();
    let compact = query.compact.unwrap_or(false);
    let limit = if compact {
        query.limit.unwrap_or(200).clamp(1, 200)
    } else {
        query.limit.unwrap_or(15).clamp(1, 50)
    };
    let matches: Vec<_> = catalog
        .courses
        .iter()
        .filter(|c| {
            if query
                .credits
                .is_some_and(|value| c.credits.trim().parse::<f64>().ok() != Some(value))
            {
                return false;
            }
            if words.is_empty() {
                return true;
            }
            let fields = [&c.code, &c.name, &c.category, &c.department].map(|s| s.to_lowercase());
            c.classes.iter().any(|class| {
                class.groups.iter().any(|g| {
                    let extra = [
                        Some(&class.department),
                        class.teacher.as_ref(),
                        g.teacher.as_ref(),
                        c.nature.as_ref(),
                        class.language.as_ref(),
                    ]
                    .map(|s| s.map(|s| s.to_lowercase()));
                    words.iter().all(|word| {
                        fields
                            .iter()
                            .chain(extra.iter().flatten())
                            .any(|s| s.contains(word))
                    })
                })
            })
        })
        .collect();
    let courses: Vec<_> = matches
        .iter()
        .skip(offset)
        .take(limit)
        .map(|c| {
            if compact {
                json!({"course_id":c.id,"code":c.code,"name":c.name})
            } else {
                summary(c)
            }
        })
        .collect();
    let end = offset.saturating_add(courses.len());
    json!({"semester":query.semester,"total":matches.len(),"next_offset":(end<matches.len()).then_some(end),
        "omitted_rows":catalog.omitted,"courses":courses})
}

pub fn summary(c: &Course) -> Value {
    let teachers: BTreeSet<_> = c
        .classes
        .iter()
        .filter_map(|cl| cl.teacher.as_deref())
        .collect();
    let practice: BTreeSet<_> = c
        .classes
        .iter()
        .flat_map(|cl| &cl.groups)
        .filter_map(|g| g.teacher.as_deref())
        .collect();
    let languages: BTreeSet<_> = c
        .classes
        .iter()
        .filter_map(|cl| cl.language.as_deref())
        .collect();
    json!({"course_id":c.id, "code":c.code, "name":c.name, "credits":c.credits, "category":c.category,
        "nature":c.nature, "department":c.department, "teachers":teachers, "practice_teachers":practice,
        "languages":languages,"class_count":c.classes.len(),"era":c.era})
}

#[derive(Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Assumptions {
    /// 假设该学期已选课程均通过，跳过明确未生效的课，例如本学期的 2026-20271。
    pub semester: Option<String>,
    /// 额外假设通过的课号，只影响本次核对。
    #[serde(default)]
    pub codes: Vec<String>,
}

pub struct Check<'a> {
    pub status: &'static str,
    pub missing: Vec<&'a Vec<Dependency>>,
}

// Course groups form a conjunction of alternatives. Report whether any
// otherwise unsatisfied group relied on the student's what-if scenario.
pub fn prerequisites<'a>(
    deps: &'a [Vec<Dependency>],
    passed: &BTreeSet<String>,
    assumed: &BTreeSet<String>,
) -> Check<'a> {
    let mut missing = Vec::new();
    let mut hypothetical = false;
    for group in deps {
        let met = |codes: &BTreeSet<String>| {
            group.iter().any(|d| {
                codes
                    .iter()
                    .any(|c| c.trim().eq_ignore_ascii_case(d.code.trim()))
            })
        };
        if !met(passed) {
            if met(assumed) {
                hypothetical = true;
            } else {
                missing.push(group);
            }
        }
    }
    let status = if deps.is_empty() {
        "none"
    } else if !missing.is_empty() {
        "missing"
    } else if hypothetical {
        "assumed"
    } else {
        "met"
    };
    Check { status, missing }
}
