use crate::{api::extractor::AuthSession, models::meta::MetaResponse};
use axum::Json;
use chrono::{Datelike, FixedOffset, Utc};

// The next catalog can be published months before enrollment opens.
// Use a calendar default and let each view query any semester explicitly.
fn default_semester(year: i32, month: u32) -> String {
    let (start, term) = match month {
        1 => (year - 1, 1),
        2..=6 => (year - 1, 2),
        7..=8 => (year - 1, 3),
        _ => (year, 1),
    };
    format!("{start}-{}{term}", start + 1)
}

pub fn current_semester() -> String {
    let today = Utc::now().with_timezone(&FixedOffset::east_opt(8 * 3600).unwrap());
    default_semester(today.year(), today.month())
}

pub async fn meta_handler(_auth: AuthSession) -> Json<MetaResponse> {
    Json(MetaResponse {
        current_semester: current_semester(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn academic_year_changes_in_fall() {
        for (month, expected) in [
            (1, "2025-20261"),
            (3, "2025-20262"),
            (7, "2025-20263"),
            (12, "2026-20271"),
        ] {
            assert_eq!(default_semester(2026, month), expected);
        }
    }
}
