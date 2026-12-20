use crate::models::catalog::Slot;
use regex::Regex;
use std::{collections::BTreeMap, sync::LazyLock};

static SLOT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([0-9单双,\-]+)周\s*[,，]\s*星期([一二三四五六日天])第([0-9]+(?:-[0-9]+)?)节[ \t]*([^<\r\n]*)").unwrap()
});
static INFO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"选课要求[:：]\s*([^<]+)").unwrap());
const MAX_WEEK: i32 = 30;
const MAX_PERIOD: i32 = 11;

pub fn get_era(code: &str, level: &str) -> String {
    if level == "2" {
        return "G".to_string();
    }
    code.chars()
        .find(char::is_ascii_digit)
        .filter(|ch| ('1'..='5').contains(ch))
        .map_or_else(|| "O".to_string(), |ch| ch.to_string())
}

pub fn parse_info(text: &str) -> Option<String> {
    INFO.captures(text)
        .map(|caps| caps[1].trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn parse_course_sequence(sequence: &str) -> anyhow::Result<(String, Option<String>)> {
    let bytes = sequence.as_bytes();
    anyhow::ensure!(
        matches!(bytes.len(), 3 | 4) && bytes[..3].iter().all(u8::is_ascii_digit),
        "Invalid class sequence"
    );
    let group = if let Some(&letter) = bytes.get(3) {
        anyhow::ensure!(letter.is_ascii_uppercase(), "Invalid group sequence");
        Some((letter - b'A' + 1).to_string())
    } else {
        None
    };
    let class = if bytes[0] == b'0' {
        &sequence[1..3]
    } else {
        &sequence[..3]
    };
    Ok((class.to_owned(), group))
}

fn range(text: &str, max: i32) -> Option<(i32, i32)> {
    let (a, b) = text.split_once('-').unwrap_or((text, text));
    let (a, b) = (a.parse().ok()?, b.parse().ok()?);
    (1 <= a && a <= b && b <= max).then_some((a, b))
}

// 单/双 applies to its own comma-separated range, e.g. 1-11单,14,15周.
fn weeks(text: &str) -> Vec<i32> {
    let mut result = Vec::new();
    for part in text.split(',') {
        let Some((start, end)) = range(part.trim_end_matches(['单', '双']), MAX_WEEK) else {
            continue;
        };
        result.extend((start..=end).filter(|week| match part.chars().last() {
            Some('单') => week % 2 == 1,
            Some('双') => week % 2 == 0,
            _ => true,
        }));
    }
    result
}

pub fn parse_slots(html: Option<&str>) -> Vec<Slot> {
    // First combine repeated dates, then adjacent periods with identical dates and room.
    let mut dates = BTreeMap::<_, Vec<i32>>::new();
    for caps in SLOT.captures_iter(html.unwrap_or_default()) {
        let Some(period) = range(&caps[3], MAX_PERIOD) else {
            continue;
        };
        let day = match &caps[2] {
            "一" => 1,
            "二" => 2,
            "三" => 3,
            "四" => 4,
            "五" => 5,
            "六" => 6,
            _ => 7,
        };
        let room = caps[4]
            .trim()
            .trim_start_matches("&nbsp;")
            .trim()
            .to_owned();
        dates
            .entry((day, period, room))
            .or_default()
            .extend(weeks(&caps[1]));
    }

    let mut periods = BTreeMap::<_, Vec<(i32, i32)>>::new();
    for ((day, period, room), mut weeks) in dates {
        if weeks.is_empty() {
            continue;
        }
        weeks.sort_unstable();
        weeks.dedup();
        periods.entry((day, room, weeks)).or_default().push(period);
    }

    let mut slots: Vec<Slot> = Vec::new();
    for ((day, room, weeks), times) in periods {
        let mut merged: Vec<(i32, i32)> = Vec::new();
        for (start, end) in times {
            if let Some(prev) = merged.last_mut()
                && start <= prev.1 + 1
            {
                prev.1 = prev.1.max(end);
            } else {
                merged.push((start, end));
            }
        }
        slots.extend(merged.into_iter().map(|period| Slot {
            day,
            period,
            weeks: weeks.clone(),
            room: room.clone(),
        }));
    }
    slots.sort_by_key(|s| (s.day, s.period));
    slots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_course_sequences_without_unchecked_slicing() {
        assert_eq!(
            parse_course_sequence("001A").unwrap(),
            ("01".into(), Some("1".into()))
        );
        assert_eq!(parse_course_sequence("001").unwrap(), ("01".into(), None));
        assert_eq!(parse_course_sequence("101").unwrap(), ("101".into(), None));
        for bad in ["短", "0011", "abc", "001XX", ""] {
            assert!(parse_course_sequence(bad).is_err());
        }
    }

    #[test]
    fn handles_mixed_single_double_and_regular_ranges_in_html() {
        let slots = parse_slots(Some(
            "<p>1-11单,14,15周,星期三第7-8节 教室A</p><p>2-6双,10-16双周,星期四第9-10节 教室B</p><p>2-8双,12-14,16周,星期四第1-2节 教室C</p>",
        ));
        assert_eq!(slots[0].weeks, [1, 3, 5, 7, 9, 11, 14, 15]);
        assert_eq!(slots[1].weeks, [2, 4, 6, 8, 12, 13, 14, 16]);
        assert_eq!(slots[2].weeks, [2, 4, 6, 10, 12, 14, 16]);
        assert_eq!(slots[1].room, "教室C");
    }

    #[test]
    fn merges_only_matching_periods_and_accepts_single_period_without_room() {
        let slots = parse_slots(Some(
            "1-2周,星期一第11节\n1,2周,星期一第10节\n2周,星期一第9节 教室A\n1周,星期一第9节 教室A",
        ));
        assert_eq!(slots.len(), 2);
        assert_eq!(slots[0].weeks, [1, 2]);
        assert_eq!(slots[1].period, (10, 11));
        assert_eq!(slots[1].room, "");
    }

    #[test]
    fn ignores_periods_and_weeks_outside_the_teaching_domain() {
        for input in [
            "1-2周,星期一第11-12节 教室A",
            "1-999999999周,星期二第2节 教室B",
            "0周,星期日第1节 教室C",
        ] {
            assert!(parse_slots(Some(input)).is_empty());
        }
    }
}
