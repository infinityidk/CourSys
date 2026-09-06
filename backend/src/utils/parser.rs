use crate::models::catalog::Slot;
use regex::Regex;
use std::{collections::HashMap, sync::LazyLock};
type GroupMap = HashMap<(i32, String, Vec<i32>), Vec<(i32, i32)>>;
static SLOT_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([\d\-,]+)(周|单周|双周),星期([一二三四五六日])第(\d+(?:-\d+)?)节\s+([^<]+)")
        .unwrap()
});
static INFO_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r".*选课要求:\s*([\s\S]*?)</p>").unwrap());
const MAX_TEACHING_PERIOD: i32 = 11;

pub fn get_era(code: Option<&str>, level: Option<&str>) -> String {
    if level == Some("2") {
        return "G".to_string();
    }

    code.and_then(|c| c.chars().find(char::is_ascii_digit))
        .filter(|&ch| ('1'..='5').contains(&ch))
        .map_or_else(|| "O".to_string(), |ch| ch.to_string())
}

pub fn parse_info(text: &str) -> Option<String> {
    INFO_REGEX
        .captures(text)
        .and_then(|caps| caps.get(1).map(|m| m.as_str().trim().to_string()))
}

pub fn parse_course_sequence(sequence: &str) -> anyhow::Result<(String, Option<String>)> {
    let class = sequence
        .get(1..3)
        .ok_or_else(|| anyhow::anyhow!("Course sequence is missing its class number"))?;
    let group = sequence
        .as_bytes()
        .get(3)
        .map(|value| {
            if !value.is_ascii_uppercase() {
                return Err(anyhow::anyhow!("Course sequence has an invalid group"));
            }
            Ok((value - b'A' + 1).to_string())
        })
        .transpose()?;
    Ok((class.to_string(), group))
}

pub fn parse_slots(html: Option<&str>) -> Vec<Slot> {
    let Some(text) = html else {
        return Vec::new();
    };

    let mut raw_map: HashMap<(i32, (i32, i32), String), Vec<i32>> = HashMap::new();

    for caps in SLOT_REGEX.captures_iter(text) {
        let (Some(w_str), Some(mode_str), Some(d_str), Some(p_str), Some(room)) = (
            caps.get(1),
            caps.get(2),
            caps.get(3),
            caps.get(4),
            caps.get(5),
        ) else {
            continue;
        };
        let w_str = w_str.as_str();
        let mode_str = mode_str.as_str();
        let d_str = d_str.as_str();
        let p_str = p_str.as_str();
        let room = room.as_str().trim().to_string();

        let mode = match mode_str {
            "单周" => 1,
            "双周" => 2,
            _ => 0,
        };
        let mut weeks = Vec::new();

        for part in w_str.split(',') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            if let Some((s_str, e_str)) = part.split_once('-') {
                if let (Ok(s), Ok(e)) = (s_str.parse::<i32>(), e_str.parse::<i32>()) {
                    if mode == 0 {
                        weeks.extend(s..=e);
                    } else {
                        let start = if s % 2 == mode % 2 { s } else { s + 1 };
                        weeks.extend((start..=e).step_by(2));
                    }
                }
            } else if let Ok(w) = part.parse::<i32>() {
                weeks.push(w);
            }
        }

        let day = match d_str {
            "一" => 1,
            "二" => 2,
            "三" => 3,
            "四" => 4,
            "五" => 5,
            "六" => 6,
            "日" => 7,
            _ => continue,
        };

        let parsed_period = if let Some((start, end)) = p_str.split_once('-') {
            start.parse::<i32>().ok().zip(end.parse::<i32>().ok())
        } else {
            p_str.parse::<i32>().ok().map(|period| (period, period))
        };
        let Some(period @ (start, end)) = parsed_period else {
            continue;
        };
        if start < 1 || start > end || end > MAX_TEACHING_PERIOD {
            tracing::warn!(start, end, "Ignoring invalid teaching period");
            continue;
        }

        raw_map
            .entry((day, period, room))
            .or_default()
            .extend(weeks);
    }

    let mut group_map: GroupMap = HashMap::new();
    for ((day, period, room), mut weeks) in raw_map {
        weeks.sort_unstable();
        weeks.dedup();
        group_map
            .entry((day, room, weeks))
            .or_default()
            .push(period);
    }

    let mut res = Vec::with_capacity(group_map.len());
    for ((day, room, weeks), mut periods) in group_map {
        periods.sort_unstable();
        if periods.is_empty() {
            continue;
        }

        let Some(&(mut current_start, mut current_end)) = periods.first() else {
            continue;
        };

        for &(ns, ne) in periods.iter().skip(1) {
            if ns <= current_end + 1 {
                current_end = current_end.max(ne);
            } else {
                res.push(Slot {
                    weeks: weeks.clone(),
                    day,
                    period: (current_start, current_end),
                    room: room.clone(),
                });
                current_start = ns;
                current_end = ne;
            }
        }
        res.push(Slot {
            weeks,
            day,
            period: (current_start, current_end),
            room,
        });
    }
    res
}

#[cfg(test)]
mod tests {
    use super::{parse_course_sequence, parse_slots};

    #[test]
    fn parses_course_sequences_without_unchecked_slicing() {
        assert_eq!(
            parse_course_sequence("001A").unwrap(),
            ("01".to_string(), Some("1".to_string()))
        );
        assert_eq!(
            parse_course_sequence("001").unwrap(),
            ("01".to_string(), None)
        );
        assert!(parse_course_sequence("短").is_err());
        assert!(parse_course_sequence("0011").is_err());
    }

    #[test]
    fn parses_single_period_within_the_teaching_domain() {
        let slots = parse_slots(Some("1-2周,星期一第11节 教室A"));
        assert_eq!(slots.len(), 1);
        assert_eq!(slots[0].period, (11, 11));
    }

    #[test]
    fn ignores_periods_outside_the_teaching_domain() {
        let slots = parse_slots(Some("1-2周,星期一第11-12节 教室A"));
        assert!(slots.is_empty());
    }
}
