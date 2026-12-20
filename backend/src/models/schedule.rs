use crate::models::catalog::{EnrollmentCounts, Slot};
use crate::utils::parser::{parse_course_sequence, parse_info, parse_slots};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Deserialize)]
pub struct RawScheduleResponse {
    #[serde(rename = "yxkcList")]
    pub courses: Vec<ScheduleItem>,
    #[serde(rename = "xkgzszList")]
    pub settings: Vec<RawScheduleSettings>,
}

#[derive(Debug, Deserialize)]
pub struct RawScheduleSettings {
    #[serde(rename = "jfxs")]
    total_coin: Option<String>,
    #[serde(rename = "xkfsdm")]
    code: Option<String>,
    #[serde(rename = "xkfsmc")]
    name: Option<String>,
    #[serde(rename = "ktxkkssj")]
    start: Option<String>,
    #[serde(rename = "ktxkjssj")]
    end: Option<String>,
    #[serde(rename = "dqsj")]
    now: Option<String>,
    #[serde(rename = "sfkx")]
    selectable: Option<String>,
    #[serde(rename = "sfkf")]
    enabled: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ScheduleItem {
    #[serde(rename = "kxh")]
    seq: String,
    #[serde(rename = "kcdm")]
    code: String,
    #[serde(rename = "kcmc")]
    name: String,
    #[serde(rename = "xf")]
    credits: String,
    #[serde(rename = "kclbmc")]
    category: String,
    #[serde(rename = "kcxzmc")]
    nature: Option<String>,
    #[serde(rename = "kkyxmc")]
    department: String,
    #[serde(rename = "dgjsmc")]
    teacher: Option<String>,
    #[serde(rename = "pkjgmx")]
    slots: Option<String>,
    #[serde(rename = "skyymc")]
    language: Option<String>,
    #[serde(rename = "kcxx")]
    info: Option<String>,
    id: String,
    #[serde(flatten)]
    counts: EnrollmentCounts,
    #[serde(rename = "jfzlbmc")]
    grade_type: Option<String>,
    #[serde(rename = "xkxs")]
    coin: Option<String>,
    #[serde(rename = "sfkt")]
    can_drop: Option<String>,
    #[serde(rename = "sfzktsjn")]
    in_drop_window: Option<String>,
    #[serde(rename = "sxbj")]
    effective: Option<String>,
    #[serde(rename = "xkfsdm")]
    method: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export, export_to = "../../frontend/src/bindings/ScheduleResponse.ts")]
pub struct ScheduleResponse {
    pub class: String,
    pub group: Option<String>,
    pub code: String,
    pub name: String,
    pub credits: String,
    pub category: String,
    pub nature: Option<String>,
    pub department: String,
    pub teacher: Option<String>,
    pub slots: Vec<Slot>,
    pub language: Option<String>,
    pub info: Option<String>,
    pub id: String,
    pub counts: EnrollmentCounts,
    pub grade_type: Option<String>,
    pub coin: Option<String>,
    pub can_drop: bool,
    pub effective: Option<bool>,
    pub method: Option<String>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export, export_to = "../../frontend/src/bindings/EnrollmentMethod.ts")]
pub struct EnrollmentMethod {
    pub code: String,
    pub name: String,
    pub start: Option<String>,
    pub end: Option<String>,
    pub open: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(export, export_to = "../../frontend/src/bindings/Schedule.ts")]
pub struct Schedule {
    pub total_coin: Option<u32>,
    pub courses: Vec<ScheduleResponse>,
    pub methods: Vec<EnrollmentMethod>,
}

impl RawScheduleSettings {
    fn method(self) -> Option<EnrollmentMethod> {
        // TIS supplies all three times in the same local time zone.
        let parse = |date: &Option<String>| {
            chrono::NaiveDateTime::parse_from_str(date.as_deref()?, "%Y-%m-%d %H:%M:%S").ok()
        };
        let in_window = matches!(
            (parse(&self.start), parse(&self.now), parse(&self.end)),
            (Some(start), Some(now), Some(end)) if start <= now && now <= end
        );
        let code = self.code?;
        Some(EnrollmentMethod {
            name: self.name.unwrap_or_else(|| code.clone()),
            code,
            start: self.start,
            end: self.end,
            open: in_window
                && self.selectable.as_deref() == Some("1")
                && self.enabled.as_deref() == Some("1"),
        })
    }
}

impl TryFrom<RawScheduleResponse> for Schedule {
    type Error = anyhow::Error;

    fn try_from(raw: RawScheduleResponse) -> anyhow::Result<Self> {
        let total_coin = raw
            .settings
            .iter()
            .find_map(|s| s.total_coin.as_ref()?.parse::<u32>().ok());
        let methods = raw
            .settings
            .into_iter()
            .filter_map(RawScheduleSettings::method)
            .collect();
        let courses = raw
            .courses
            .into_iter()
            .map(|item| {
                let (class, group) = parse_course_sequence(&item.seq)?;
                Ok(ScheduleResponse {
                    class,
                    group,
                    code: item.code,
                    name: item.name,
                    credits: item.credits,
                    category: item.category,
                    nature: item.nature,
                    department: item.department,
                    teacher: item.teacher,
                    slots: parse_slots(item.slots.as_deref()),
                    language: item.language,
                    info: item.info.as_deref().and_then(parse_info),
                    id: item.id,
                    counts: item.counts,
                    grade_type: item.grade_type,
                    coin: item.coin,
                    can_drop: item.can_drop.as_deref() == Some("1")
                        && item.in_drop_window.as_deref() == Some("1"),
                    effective: item.effective.map(|flag| flag == "1"),
                    method: item.method,
                })
            })
            .collect::<anyhow::Result<_>>()?;
        Ok(Self {
            total_coin,
            courses,
            methods,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpublished_enrollment_is_a_valid_empty_schedule() {
        let raw = serde_json::from_str::<RawScheduleResponse>(r#"{"yxkcList":[],"xkgzszList":[]}"#)
            .unwrap();
        let data = Schedule::try_from(raw).unwrap();
        assert!(data.courses.is_empty() && data.methods.is_empty());
        assert!(data.total_coin.is_none());
    }

    #[test]
    fn distinguishes_tis_time_and_permission_flags_and_optional_fields() {
        let raw = serde_json::from_value::<RawScheduleResponse>(serde_json::json!({
            "yxkcList":[{"kxh":"001", "kcdm":"CS1", "kcmc":"测试", "xf":"3.0","kclbmc":"必修",
                "kkyxmc":"院系","id":"sample","bksyxrs":"36","bksyxrlrs":"34",
                "sfkt":"1","sfzktsjn":"0","kcxx":null,"pkjgmx":null}],
            "xkgzszList":[
                {"jfxs":"150","xkfsdm":"a","sfkx":"1","sfkf":"1","ktxkkssj":"2026-07-06 13:00:00","ktxkjssj":"2026-09-24 17:30:00","dqsj":"2026-12-20 16:40:18"},
                {"xkfsdm":"b","sfkx":"1","sfkf":"1","ktxkkssj":"2026-07-06 13:00:00","ktxkjssj":"2026-09-24 17:30:00","dqsj":"2026-08-15 16:40:18"}
            ]
        })).unwrap();
        let data = Schedule::try_from(raw).unwrap();
        assert!(!data.methods[0].open && data.methods[1].open);
        assert_eq!(data.total_coin, Some(150));
        let course = &data.courses[0];
        assert!(!course.can_drop && course.slots.is_empty());
        assert_eq!(
            course.counts.undergraduate_capacity_number.as_deref(),
            Some("34")
        );
        assert_eq!(course.counts.undergraduate_number.as_deref(), Some("36"));
    }
}
