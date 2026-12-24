use crate::{
    api::{error::AppError, handlers::marks::TeacherMark},
    models::{
        catalog::{CatalogResponse, Class, Course, Group, MAX_WEEK, Slot},
        schedule::{Schedule, ScheduleResponse},
    },
    services::solver::{self, Candidate, End, Mask},
};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    time::Instant,
};
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct Elective {
    courses: Vec<String>,
    choose: usize,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct Blocked {
    /// 1 为周一，7 为周日。
    day: i32,
    /// 起止节次，均包含，范围 1 到 11。
    start: i32,
    end: i32,
    /// 省略时涵盖所有周次。
    weeks: Option<Vec<i32>>,
}

#[derive(Default, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
struct Preferences {
    avoid_early_morning: f64,
    prefer_free_friday: f64,
    minimize_gaps: f64,
}

#[derive(Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct Credits {
    min: Option<f64>,
    max: Option<f64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub semester: String,
    /// 需要加入的必选课号，每门选择一个班组。
    #[serde(default)]
    required: Vec<String>,
    /// 每组从 courses 课号列表中选 choose 门。跨组不能重复选同一课号。
    #[serde(default)]
    electives: Vec<Elective>,
    /// 只为需要锁定班组的课程填写 group.id 白名单，其余课程允许所有可用班组。
    #[serde(default)]
    group_ids: Vec<String>,
    /// 硬性禁排，按周次检查。如不接受早八，给对应的 day 填 start=1、end=2。
    #[serde(default)]
    blocked: Vec<Blocked>,
    /// 为 true 时保留已选课、避开冲突且总学分包含已选课。默认 true。
    pub avoid_selected: Option<bool>,
    /// 默认排除已满班组。
    #[serde(default)]
    include_full: bool,
    /// 仅在学生明确提出假设时填写。只用于本次排课的先修检查。
    pub assume_passed: Option<super::catalog::Assumptions>,
    /// 总学分区间，含上下界。
    #[serde(default)]
    credits: Credits,
    /// 软偏好权重 0 到 1。按早八次数、周五上课周数与课间空节数加权最小化。
    #[serde(default)]
    preferences: Preferences,
    /// 返回 1 到 10 个方案，默认 3。
    top_k: Option<usize>,
}

impl Request {
    fn choices(&self) -> impl Iterator<Item = (usize, &[String])> {
        self.required
            .iter()
            .map(|code| (1, std::slice::from_ref(code)))
            .chain(
                self.electives
                    .iter()
                    .map(|e| (e.choose, e.courses.as_slice())),
            )
    }

    pub fn codes(&self) -> HashSet<String> {
        self.choices()
            .flat_map(|(_, codes)| codes)
            .map(|s| s.trim().to_uppercase())
            .collect()
    }

    pub fn validate(&self) -> Result<(), AppError> {
        let p = &self.preferences;
        if !(1..=10).contains(&self.top_k.unwrap_or(3))
            || [p.avoid_early_morning, p.prefer_free_friday, p.minimize_gaps]
                .iter()
                .any(|n| !(0.0..=1.0).contains(n))
        {
            return Err(AppError::bad_request("top_k 应为 1 到 10，权重应为 0 到 1"));
        }
        let min = self.credits.min.unwrap_or(0.0);
        if min < 0.0 || self.credits.max.is_some_and(|m| m < min) {
            return Err(AppError::bad_request("请检查总学分区间"));
        }
        let size = self.required.len()
            + self
                .electives
                .iter()
                .map(|e| e.courses.len())
                .sum::<usize>();
        if !(1..=120).contains(&size)
            || self
                .electives
                .iter()
                .any(|e| !(1..=e.courses.len()).contains(&e.choose))
        {
            return Err(AppError::bad_request(
                "请提供必选课号或有效的选课组，候选课号总数限 120",
            ));
        }
        for list in std::iter::once(&self.required).chain(self.electives.iter().map(|e| &e.courses))
        {
            let mut seen = HashSet::new();
            if list
                .iter()
                .any(|code| code.trim().is_empty() || !seen.insert(code.trim().to_uppercase()))
            {
                return Err(AppError::bad_request(
                    "课号不能为空，必选列表和各选课组内不能有重复课号",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(
    export,
    rename = "AgentPlan",
    rename_all = "camelCase",
    export_to = "../../frontend/src/bindings/AgentPlan.ts"
)]
pub struct Preview {
    pub plan_id: String,
    pub semester: String,
    pub ids: Vec<String>,
    pub avoid_selected: bool,
    #[serde(skip)]
    #[ts(skip)]
    pub created: Instant,
}

struct OptionInfo<'a> {
    course: &'a Course,
    class: &'a Class,
    group: &'a Group,
    credits: f64,
    full: Option<bool>,
}

impl OptionInfo<'_> {
    fn summary(&self) -> Value {
        json!({"code":self.course.code,"name":self.course.name,"credits":self.credits,
            "section":self.class.seq,"group":self.group.seq,"group_id":self.group.id,
            "teacher":self.class.teacher,"practice_teacher":self.group.teacher,
            "slots":self.class.slots.iter().chain(&self.group.slots).collect::<Vec<_>>(),
            "restriction_unverified": self.class.restricted.is_none(), "full":self.full})
    }
}

#[derive(Default, Serialize)]
struct Cost {
    early_mornings: u32,
    fridays: u32,
    gap_periods: u32,
}

impl Cost {
    fn measure(mask: &Mask) -> Self {
        let mut cost = Self::default();
        for (i, &day) in mask.0.iter().enumerate().filter(|(_, b)| **b != 0) {
            cost.early_mornings += u32::from(day & 1 != 0);
            cost.fridays += u32::from(i % 7 == 4);
            cost.gap_periods +=
                u16::BITS - day.leading_zeros() - day.trailing_zeros() - day.count_ones();
        }
        cost
    }
    fn score(&self, p: &Preferences) -> f64 {
        self.early_mornings as f64 * p.avoid_early_morning
            + self.fridays as f64 * p.prefer_free_friday
            + self.gap_periods as f64 * p.minimize_gaps
    }
}

fn number(s: &str) -> Option<f64> {
    s.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0)
}

fn full(group: &Group, level: &str) -> Option<bool> {
    let counts = &group.counts;
    let (limit, used) = if level == "2" {
        (&counts.graduate_capacity, &counts.graduate_capacity_number)
    } else {
        (
            &counts.undergraduate_capacity,
            &counts.undergraduate_capacity_number,
        )
    };
    Some(number(used.as_deref()?)? >= number(limit.as_deref()?)?)
}

fn mark_key(code: &str, teacher: &str) -> (String, String) {
    (
        code.trim().to_uppercase(),
        teacher.nfkc().collect::<String>().trim().to_lowercase(),
    )
}

fn credits(s: &str) -> Result<f64, AppError> {
    number(s).ok_or_else(|| AppError::bad_request("TIS 返回的学分不完整，无法核对总学分"))
}

pub struct Context {
    pub catalog: std::sync::Arc<CatalogResponse>,
    pub schedule: Option<Schedule>,
    pub level: String,
    pub marks: Vec<TeacherMark>,
    pub passed: Option<BTreeSet<String>>,
    pub assumed: BTreeSet<String>,
}

struct Candidates<'a> {
    groups: Vec<solver::Group>,
    available: HashMap<&'a str, OptionInfo<'a>>,
    excluded: BTreeMap<&'a str, BTreeSet<&'static str>>,
    unverified: BTreeSet<&'a str>,
    hypothetical: BTreeSet<&'a str>,
}

impl Context {
    fn selected(&self) -> &[ScheduleResponse] {
        self.schedule
            .as_ref()
            .map_or(&[][..], |s| s.courses.as_slice())
    }
    fn candidates(
        &self,
        request: &Request,
        unavailable: &Mask,
    ) -> Result<Candidates<'_>, AppError> {
        let selected: HashSet<_> = self.selected().iter().map(|s| s.code.as_str()).collect();
        let needed = request.codes();
        let mut available = HashMap::<&str, OptionInfo>::new();
        let mut by_code = BTreeMap::<String, Vec<Candidate>>::new();
        let pins: HashSet<_> = request.group_ids.iter().map(String::as_str).collect();
        let mut matched_pins = HashSet::new();
        let mut pinned_codes = HashSet::new();
        let marks: HashSet<_> = self
            .marks
            .iter()
            .map(|m| mark_key(&m.code, &m.teacher))
            .collect();
        let mut excluded = BTreeMap::<&str, BTreeSet<&str>>::new();
        let mut unverified = BTreeSet::new();
        let mut hypothetical = BTreeSet::new();
        for course in &self.catalog.courses {
            let code = course.code.to_uppercase();
            if !needed.contains(&code) {
                continue;
            }
            let options = by_code.entry(code).or_default();
            let points = credits(&course.credits)?;
            let missing = match (&course.dependencies, &self.passed) {
                (Some(deps), Some(passed)) => {
                    let check = super::catalog::prerequisites(deps, passed, &self.assumed);
                    if check.status == "assumed" {
                        hypothetical.insert(course.code.as_str());
                    }
                    !check.missing.is_empty()
                }
                (Some(deps), None) if deps.is_empty() => false,
                _ => {
                    unverified.insert(course.code.as_str());
                    false
                }
            };
            for class in &course.classes {
                for group in &class.groups {
                    if pins.contains(group.id.as_str()) {
                        matched_pins.insert(group.id.as_str());
                        pinned_codes.insert(course.code.as_str());
                    }
                    let is_full = full(group, &self.level);
                    let marked = !marks.is_empty()
                        && [&class.teacher, &group.teacher]
                            .into_iter()
                            .flatten()
                            .flat_map(|s| s.split(['、', '，', ',', '；', ';', '\n']))
                            .any(|name| marks.contains(&mark_key(&course.code, name)));
                    let mask = Mask::from_slots(class.slots.iter().chain(&group.slots))
                        .map_err(AppError::bad_request)?;
                    let reason = if selected.contains(course.code.as_str()) {
                        Some("已选")
                    } else if missing {
                        Some("缺少先修")
                    } else if class.restricted == Some(true) {
                        Some("限选或禁选")
                    } else if is_full == Some(true) && !request.include_full {
                        Some("已满")
                    } else if marked {
                        Some("不想选")
                    } else if class.slots.is_empty() && group.slots.is_empty() {
                        Some("时间待定")
                    } else if unavailable.intersects(&mask) {
                        Some("与已选课或禁排时间冲突")
                    } else {
                        None
                    };
                    if let Some(reason) = reason {
                        excluded.entry(&course.code).or_default().insert(reason);
                        continue;
                    }
                    if available
                        .insert(
                            &group.id,
                            OptionInfo {
                                course,
                                class,
                                group,
                                credits: points,
                                full: is_full,
                            },
                        )
                        .is_some()
                    {
                        return Err(AppError::bad_request("目录中班组 ID 重复，请刷新课程数据"));
                    }
                    options.push(Candidate {
                        id: group.id.clone(),
                        code: course.code.clone(),
                        mask,
                    });
                }
            }
        }
        if pins != matched_pins {
            return Err(AppError::bad_request(
                "指定班组不属于本学期的候选课程，请核对 group_ids",
            ));
        }
        let mut groups = Vec::new();
        for (target, courses) in request.choices() {
            let mut options = Vec::new();
            let codes: BTreeSet<_> = courses
                .iter()
                .map(|code| code.trim().to_uppercase())
                .collect();
            for code in codes {
                let Some(candidates) = by_code.get(&code) else {
                    return Err(AppError::bad_request(&format!(
                        "本学期未找到课号 {code}，请核对课程目录"
                    )));
                };
                options.extend(
                    candidates
                        .iter()
                        .filter(|o| {
                            !pinned_codes.contains(o.code.as_str()) || pins.contains(o.id.as_str())
                        })
                        .cloned(),
                );
            }
            groups.push(solver::Group { target, options });
        }

        Ok(Candidates {
            groups,
            available,
            excluded,
            unverified,
            hypothetical,
        })
    }
}

pub fn solve(mut request: Request, context: Context) -> Result<(Value, Vec<Preview>), AppError> {
    let selected = context.selected();
    let retained = selected
        .iter()
        .map(|c| credits(&c.credits))
        .sum::<Result<f64, _>>()?;
    let occupied =
        Mask::from_slots(selected.iter().flat_map(|c| &c.slots)).map_err(AppError::bad_request)?;
    let blocked: Vec<_> = std::mem::take(&mut request.blocked)
        .into_iter()
        .map(|s| Slot {
            day: s.day,
            period: (s.start, s.end),
            room: String::new(),
            weeks: s.weeks.unwrap_or_else(|| (1..=MAX_WEEK).collect()),
        })
        .collect();
    let mut unavailable = Mask::from_slots(&blocked).map_err(AppError::bad_request)?;
    if occupied.intersects(&unavailable) {
        return Err(AppError::bad_request(
            "已选课程与禁排时间冲突，请调整禁排时段或明确不保留已选课程",
        ));
    }
    unavailable.merge(&occupied);
    let Candidates {
        mut groups,
        available,
        excluded,
        unverified,
        hypothetical,
    } = context.candidates(&request, &unavailable)?;
    let top = request.top_k.unwrap_or(3);
    let mut best: Vec<(f64, Vec<String>, f64, Cost)> = Vec::new();
    let mut examined = 0usize;
    let mut feasible = 0usize;
    let end = solver::search(&mut groups, &Mask::default(), &[], |ids, mask, _| {
        examined += 1;
        let total = retained + ids.iter().map(|id| available[id].credits).sum::<f64>();
        if !request.credits.min.is_some_and(|n| total + 1e-8 < n)
            && !request.credits.max.is_some_and(|n| total - 1e-8 > n)
        {
            feasible += 1;
            let mut all = mask.clone();
            all.merge(&occupied);
            let cost = Cost::measure(&all);
            let score = cost.score(&request.preferences);
            if (best.len() < top || score < best.last().unwrap().0)
                && !best
                    .iter()
                    .any(|(_, plan, _, _)| plan.iter().all(|id| ids.contains(&id.as_str())))
            {
                let list = ids.iter().map(|id| id.to_string()).collect();
                let pos = best.partition_point(|v| v.0 <= score);
                best.insert(pos, (score, list, total, cost));
                best.truncate(top);
            }
        }
        examined < 200_000
    })
    .map_err(AppError::bad_request)?;
    let mut previews = Vec::new();
    let mut plans = Vec::new();
    for (score, ids, points, cost) in best {
        let plan_id = Uuid::new_v4().to_string();
        let courses: Vec<_> = ids
            .iter()
            .map(|id| available[id.as_str()].summary())
            .collect();
        plans.push(json!({"plan_id":plan_id,"credits":points,"courses":courses,"penalty":score,"metrics":cost}));
        previews.push(Preview {
            plan_id,
            semester: request.semester.clone(),
            ids,
            avoid_selected: context.schedule.is_some(),
            created: Instant::now(),
        });
    }
    Ok((
        json!({"semester":request.semester,"retained_credits":retained,"plans":plans,
        "retained_times_unknown":selected.iter().filter(|s|s.slots.is_empty()).map(|s|&s.code).collect::<Vec<_>>(),
        "excluded_reasons_by_code":excluded,"prerequisites_unverified":unverified,
        "prerequisites_assumed":hypothetical,"assumed_passed_codes":context.assumed,
        "catalog_omitted_rows":context.catalog.omitted, "examined":examined,"feasible":feasible,
        "search_end":match end { End::Complete=>"complete",End::Timeout=>"timeout",End::Stopped=>"limit" }}),
        previews,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::schedule::RawScheduleResponse;

    fn course(code: &str, day: i32, start: i32, weeks: &[i32]) -> Course {
        serde_json::from_value(json!({
            "era":"1","code":code,"id":code,"name":code,"category":"必修","department":"CS","credits":"3",
            "dependencies":[],"classes":[{
                "department":"CS","seq":"01","teacher":"甲老师","restricted":false,
                "slots":[{"day":day,"room":"","period":[start,start+1],"weeks":weeks}],
                "groups":[{"id":format!("{code}-1"),"seq":"0","counts":{},"slots":[]}]
            }]
        })).unwrap()
    }

    fn context(courses: Vec<Course>) -> Context {
        Context {
            catalog: std::sync::Arc::new(CatalogResponse {
                courses,
                omitted: 0,
            }),
            schedule: None,
            level: "1".into(),
            marks: vec![],
            passed: Some(BTreeSet::new()),
            assumed: BTreeSet::new(),
        }
    }

    fn request(mut value: Value) -> Request {
        value["semester"] = json!("2026-20271");
        serde_json::from_value(value).unwrap()
    }

    fn result(input: Value, ctx: Context) -> Value {
        let q = request(input);
        assert!(q.validate().is_ok());
        solve(q, ctx).unwrap_or_else(|e| panic!("{}", e.message)).0
    }

    #[test]
    fn overlap_between_elective_pools_never_duplicates_a_suggestion() {
        let ctx = context(vec![
            course("A", 2, 1, &[1, 3]),
            course("B", 2, 1, &[2, 4]),
            course("C", 5, 3, &[2, 4]),
        ]);
        let value = result(
            json!({"electives":[{"courses":["A","B","C"],"choose":1},{"courses":["A","B"],"choose":1}],
            "preferences":{"prefer_free_friday":1.0},"top_k":10}),
            ctx,
        );
        assert_eq!(value["plans"].as_array().unwrap().len(), 3);
        assert_eq!(value["plans"][0]["metrics"]["fridays"], 0);
        assert_eq!(value["plans"][0]["metrics"]["early_mornings"], 4);
        assert_eq!(value["plans"][0]["credits"], 6.0);
        assert_eq!(value["search_end"], "complete");
    }

    #[test]
    fn only_the_pinned_practice_group_is_eligible_even_if_full_or_blocked() {
        let mut a = course("A", 1, 3, &[1, 2]);
        let class = &mut a.classes[0];
        let mut other = class.groups[0].clone();
        other.id = "A-2".into();
        other.slots = vec![Slot {
            day: 2,
            room: "".into(),
            period: (1, 2),
            weeks: vec![2],
        }];
        other.counts.undergraduate_capacity = Some("20.0".into());
        other.counts.undergraduate_capacity_number = Some("21".into());
        class.groups.push(other);
        let make = || context(vec![a.clone()]);
        let mut q = json!({"required":["a"],"group_ids":["A-2"]});
        assert_eq!(result(q.clone(), make())["plans"], json!([]));
        q["include_full"] = json!(true);
        q["blocked"] = json!([{"day":2,"start":2,"end":3,"weeks":[1]}]);
        let value = result(q.clone(), make());
        assert_eq!(value["plans"][0]["courses"][0]["group_id"], "A-2");
        assert_eq!(value["plans"][0]["courses"][0]["full"], true);
        q["blocked"][0]["weeks"] = json!([2]);
        assert_eq!(result(q, make())["plans"], json!([]));
        assert!(
            solve(
                request(json!({"required":["A"],"group_ids":["unknown"]})),
                make()
            )
            .is_err()
        );
    }

    #[test]
    fn prerequisites_marks_restrictions_and_time_uncertainty_have_distinct_explanations() {
        let mut courses: Vec<_> = ["MISSING", "DENIED", "UNKNOWN", "MARKED", "TBD"]
            .map(|code| course(code, 3, 5, &[1]))
            .into();
        courses[0].dependencies=Some(serde_json::from_value(json!([[{"code":"A","name":"A"},{"code":"B","name":"B"}],[{"code":"C","name":"C"}]])).unwrap());
        courses[1].classes[0].restricted = Some(true);
        courses[2].dependencies = None;
        courses[2].classes[0].restricted = None;
        courses[3].classes[0].groups[0].teacher = Some("乙老师、ＬＥＥ".into());
        courses[4].classes[0].slots.clear();
        let mut ctx = context(courses);
        ctx.passed = Some(["A".to_string()].into());
        ctx.marks =
            serde_json::from_value(json!([{"code":"marked","name":"课","teacher":"Lee"}])).unwrap();
        let value = result(
            json!({"electives":[{"courses":["MISSING","DENIED","UNKNOWN","MARKED","TBD"],"choose":1}]}),
            ctx,
        );
        assert_eq!(value["plans"][0]["courses"][0]["code"], "UNKNOWN");
        assert_eq!(
            value["plans"][0]["courses"][0]["restriction_unverified"],
            true
        );
        assert_eq!(value["prerequisites_unverified"], json!(["UNKNOWN"]));
        assert_eq!(
            value["excluded_reasons_by_code"],
            json!({"MISSING":["缺少先修"],"DENIED":["限选或禁选"],"MARKED":["不想选"],"TBD":["时间待定"]})
        );
    }

    #[test]
    fn assumptions_are_separate_from_passed_codes_and_only_cover_their_groups() {
        let mut course = course("CS208", 3, 5, &[1]);
        course.dependencies = Some(
            serde_json::from_value(json!([
                [{"code":"A","name":"A"},{"code":"B","name":"B"}],
                [{"code":"C","name":"C"}]
            ]))
            .unwrap(),
        );
        let mut ctx = context(vec![course]);
        ctx.passed = Some(["A".to_owned()].into());
        ctx.assumed.insert("C".to_owned());
        let value = result(json!({"required":["CS208"]}), ctx);
        assert_eq!(value["prerequisites_assumed"], json!(["CS208"]));
        assert_eq!(value["assumed_passed_codes"], json!(["C"]));
        assert!(value["plans"][0]["courses"][0]["full"].is_null());
        assert_eq!(value["search_end"], "complete");
    }

    #[test]
    fn retained_courses_count_for_credits_occupied_time_and_gaps() {
        let make = || {
            let mut ctx = context(vec![
                course("OLD", 3, 5, &[1]),
                course("BUSY", 1, 2, &[1]),
                course("FREE", 1, 5, &[1, 2]),
            ]);
            let raw:RawScheduleResponse=serde_json::from_value(json!({"xkgzszList":[],"yxkcList":[{
                "kxh":"001","kcdm":"OLD","kcmc":"已选","xf":"2.5","kclbmc":"必修","kkyxmc":"学院",
                "id":"existing","pkjgmx":"1周,星期一第1-2节 A"
            }]})).unwrap();
            ctx.schedule = Some(raw.try_into().unwrap());
            ctx
        };
        let mut q = json!({"electives":[{"courses":["OLD","BUSY","FREE"],"choose":1}],
            "credits":{"min":5.5,"max":5.5},"preferences":{"minimize_gaps":0.5}});
        let value = result(q.clone(), make());
        assert_eq!(value["retained_credits"], 2.5);
        assert_eq!(value["plans"][0]["credits"], 5.5);
        assert_eq!(value["plans"][0]["penalty"], 1.0);
        assert_eq!(value["plans"][0]["courses"][0]["code"], "FREE");
        assert_eq!(value["plans"].as_array().unwrap().len(), 1);
        q["credits"] = json!({"min":6});
        assert_eq!(result(q.clone(), make())["plans"], json!([]));
        q["blocked"] = json!([{"day":1,"start":2,"end":2}]);
        assert!(solve(request(q), make()).is_err());
    }

    #[test]
    fn invalid_requests_fail_before_loading_the_catalog() {
        for input in [
            json!({}),
            json!({"required":[" CS101","cs101 "]}),
            json!({"electives":[{"courses":["A"],"choose":2}]}),
            json!({"required":["A"],"top_k":11}),
            json!({"required":["A"],"credits":{"min":3,"max":2}}),
            json!({"required":["A"],"preferences":{"prefer_free_friday":-0.1}}),
        ] {
            assert!(request(input).validate().is_err());
        }
    }
}
