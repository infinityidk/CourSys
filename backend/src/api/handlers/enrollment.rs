use crate::{
    api::{error::AppError, extractor::AuthSession, handlers::schedule::fetch_schedule},
    models::{actions::EnrollmentRequest, schedule::Schedule},
    state::Session,
    utils::tis::{TisError, split_semester},
};
use axum::{Form, http::StatusCode};
use serde_json::Value;

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Select,
    Modify,
    Quit,
}

impl Action {
    fn path(self) -> &'static str {
        match self {
            Self::Select => "/Xsxk/addGouwuche",
            Self::Modify => "/Xsxk/updXkxsByyx",
            Self::Quit => "/Xsxk/tuike",
        }
    }

    fn fields<'a>(
        self,
        input: &'a EnrollmentRequest,
        schedule: &Schedule,
    ) -> Result<Vec<(&'static str, &'a str)>, AppError> {
        let (year, season) =
            split_semester(&input.semester).ok_or_else(|| AppError::bad_request("学期格式有误"))?;
        let mut fields = vec![
            ("p_xn", year),
            ("p_xq", season),
            ("p_id", input.id.as_str()),
        ];
        let selected = schedule.courses.iter().find(|c| c.id == input.id);

        let existing = if self == Action::Select {
            if selected.is_some() {
                return Err(AppError::bad_request("已选该教学班，请刷新课表"));
            }
            let method = input
                .method
                .as_deref()
                .ok_or_else(|| AppError::bad_request("选课配置有误，请刷新课表"))?;
            if !schedule.methods.iter().any(|m| m.code == method && m.open) {
                return Err(AppError::bad_request("当前选课方式未开放，请刷新课表"));
            }
            fields.extend([("p_xktjz", "rwtjzyx"), ("p_xkfsdm", method)]);
            0
        } else {
            let course =
                selected.ok_or_else(|| AppError::bad_request("该课程已不在当前学期课表中"))?;
            let level = input
                .level
                .as_deref()
                .filter(|v| matches!(*v, "1" | "2"))
                .ok_or_else(|| AppError::bad_request("培养类型有误"))?;
            fields.push(("p_pylx", level));
            if self == Action::Quit {
                if !course.can_drop {
                    return Err(AppError::bad_request("TIS 当前不允许退选这门课"));
                }
                return Ok(fields);
            }
            if !schedule
                .methods
                .iter()
                .any(|m| m.open && course.method.as_ref().is_none_or(|code| &m.code == code))
            {
                return Err(AppError::bad_request("当前未开放学分币调整"));
            }
            coin_value(&course.coin)
        };
        let coin = input
            .coin
            .ok_or_else(|| AppError::bad_request("请填写非负整数"))?;
        let used: u64 = schedule.courses.iter().map(|c| coin_value(&c.coin)).sum();
        let budget = u64::from(schedule.total_coin.unwrap_or_default());
        if u64::from(coin) > budget.saturating_sub(used - existing) {
            return Err(AppError::bad_request("可用学分币不足"));
        }
        Ok(fields)
    }
}

fn coin_value(coin: &Option<String>) -> u64 {
    coin.as_deref()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0)
        .into()
}

fn receipt(value: Value) -> Result<StatusCode, AppError> {
    let ok = match value.get("jg") {
        Some(Value::String(s)) => s == "1",
        Some(Value::Number(n)) => n.as_u64() == Some(1),
        _ => return Err(TisError::InvalidResponse.into()),
    };
    if ok {
        return Ok(StatusCode::OK);
    }
    let message = ["msg", "message", "tsxx", "xx"]
        .iter()
        .filter_map(|key| value.get(*key)?.as_str().map(str::trim))
        .find(|text| !text.is_empty() && text.chars().count() <= 300 && !text.contains('<'))
        .unwrap_or("TIS 未接受本次操作，请核对选课时间和课程限制");
    Err(AppError::bad_request(message))
}

async fn submit(
    session: &Session,
    action: Action,
    input: EnrollmentRequest,
) -> Result<StatusCode, AppError> {
    if input.id.trim().is_empty() {
        return Err(AppError::bad_request("请选择课程"));
    }
    let _guard = session
        .enrollment
        .try_lock()
        .map_err(|_| AppError::new(StatusCode::CONFLICT, "上一项选课操作尚未完成"))?;
    let schedule = fetch_schedule(&session.tis, &input.semester).await?;
    let mut fields = action.fields(&input, &schedule)?;
    let coin = input.coin.map(|v| v.to_string());
    if action != Action::Quit
        && let Some(v) = &coin
    {
        fields.push(("p_xkxs", v));
    }

    let result = session
        .tis
        .json(session.tis.post(action.path()).form(&fields))
        .await;
    receipt(result?)
}

pub async fn select_handler(
    AuthSession(session): AuthSession,
    Form(input): Form<EnrollmentRequest>,
) -> Result<StatusCode, AppError> {
    submit(&session, Action::Select, input).await
}

pub async fn modify_handler(
    AuthSession(session): AuthSession,
    Form(input): Form<EnrollmentRequest>,
) -> Result<StatusCode, AppError> {
    submit(&session, Action::Modify, input).await
}

pub async fn quit_handler(
    AuthSession(session): AuthSession,
    Form(input): Form<EnrollmentRequest>,
) -> Result<StatusCode, AppError> {
    submit(&session, Action::Quit, input).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::schedule::EnrollmentMethod;
    use serde_json::json;

    #[test]
    fn enrollment_uses_the_selected_term_and_open_method() {
        let mut schedule = Schedule {
            total_coin: Some(20),
            courses: vec![],
            methods: vec![EnrollmentMethod {
                code: "xxxk".into(),
                name: "通识选修".into(),
                start: None,
                end: None,
                open: true,
            }],
        };
        let mut input = EnrollmentRequest {
            id: "id".into(),
            semester: "2026-20272".into(),
            coin: Some(19),
            level: None,
            method: Some("xxxk".into()),
        };
        let fields = Action::Select.fields(&input, &schedule).ok().unwrap();
        assert!(fields.contains(&("p_xn", "2026-2027")));
        assert!(fields.contains(&("p_xq", "2")));
        assert!(fields.contains(&("p_xkfsdm", "xxxk")));
        input.coin = Some(21);
        assert!(Action::Select.fields(&input, &schedule).is_err());
        input.coin = Some(0);
        schedule.methods[0].open = false;
        assert!(Action::Select.fields(&input, &schedule).is_err());
        assert!(Action::Quit.fields(&input, &schedule).is_err());
    }

    #[tokio::test]
    async fn preserves_the_official_rejection_message() {
        use axum::{body::to_bytes, response::IntoResponse};
        let rejected =
            receipt(json!({"jg":"-1","message":"不在退课时间内，课程：示例课程"})).unwrap_err();
        let response = rejected.into_response();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let bytes = to_bytes(response.into_body(), 1024).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap()["message"],
            "不在退课时间内，课程：示例课程"
        );
    }

    #[test]
    fn success_requires_an_explicit_positive_receipt() {
        assert!(receipt(json!({"jg":"1"})).is_ok());
        assert!(receipt(json!({"jg":1})).is_ok());
        assert!(receipt(json!({"jg":"0","msg":"尚未开放"})).is_err());
        assert!(receipt(json!({})).is_err());
    }
}
