use crate::api::error::AppError;
use futures::{StreamExt, stream};
use regex::{Regex, RegexBuilder};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::time::{Instant, timeout_at};

pub const MAX: usize = 24;

pub fn validate(len: usize) -> Result<(), AppError> {
    if !(1..=MAX).contains(&len) {
        return Err(AppError::bad_request("每批请提供 1 到 24 项"));
    }
    Ok(())
}

pub fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(45)
}

// Reserve time for serializing results before the transport deadline. All
// items retain their input positions, including errors and unfinished reads.
pub async fn collect<T, F, Fut>(items: Vec<T>, deadline: Instant, run: F) -> Vec<Value>
where
    T: serde::Serialize,
    F: Fn(T) -> Fut,
    Fut: Future<Output = Value>,
{
    let mut results = stream::iter(items.into_iter().enumerate())
        .map(|(i, input)| {
            let query = json!(input);
            let task = run(input);
            async move {
                let result = if Instant::now() < deadline {
                    timeout_at(deadline, task).await.ok()
                } else {
                    None
                };
                (
                    i,
                    result.unwrap_or_else(
                        || json!({"query":query,"error":"批次超时，请单独重试此项"}),
                    ),
                )
            }
        })
        .buffer_unordered(4)
        .collect::<Vec<_>>()
        .await;
    results.sort_unstable_by_key(|(i, _)| *i);
    results.into_iter().map(|(_, value)| value).collect()
}

pub struct Keywords(Vec<(String, Regex)>);

impl Keywords {
    pub fn new(terms: Vec<String>) -> Result<Self, AppError> {
        if terms.len() > 16
            || terms
                .iter()
                .any(|s| s.trim().is_empty() || s.chars().count() > 48)
        {
            return Err(AppError::bad_request("最多 16 个关键词，每个 1 到 48 字"));
        }
        let patterns = terms
            .into_iter()
            .map(|term| {
                let term = term.trim().to_owned();
                let pattern = RegexBuilder::new(&regex::escape(&term))
                    .case_insensitive(true)
                    .build()?;
                Ok((term, pattern))
            })
            .collect::<Result<_, AppError>>()?;
        Ok(Self(patterns))
    }

    // Scan the entire text, report every matching term and a context for its
    // first occurrence. Character offsets can be passed back to get_syllabus.
    pub fn matches(&self, text: &str) -> Vec<Value> {
        self.0
            .iter()
            .filter_map(|(term, re)| {
                let mut hits = re.find_iter(text);
                let first = hits.next()?;
                let start = text[..first.start()]
                    .char_indices()
                    .rev()
                    .nth(31)
                    .map_or(0, |(i, _)| i);
                let excerpt = text[start..].chars().take(96).collect::<String>();
                Some(json!({"keyword":term, "count":1+hits.count(),
                "offset":text[..start].chars().count(),"excerpt":excerpt}))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyword_scan_is_literal_and_includes_the_end_of_long_unicode_text() {
        let words = Keywords::new(vec!["C++".into(), "quiz".into(), "考勤".into()])
            .ok()
            .unwrap();
        let text = format!("{} C++ Quiz QUIZ", "长评🌱".repeat(2000));
        let hits = words.matches(&text);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[1]["count"], 2);
        assert_eq!(hits[0]["offset"], 5969);
        assert!(
            hits[0]["excerpt"]
                .as_str()
                .unwrap()
                .ends_with("C++ Quiz QUIZ")
        );
    }
}
