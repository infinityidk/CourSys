//! Deterministic schedule enumeration shared by the planner and MCP.
//! A cursor is the path to the last complete solution, in search order. No
//! search state has to survive between HTTP requests or between students.
use crate::models::catalog::{MAX_PERIOD, MAX_WEEK, Slot};
use serde::Deserialize;
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

const DAYS: usize = 7 * MAX_WEEK as usize;

#[derive(Clone, Debug, Deserialize)]
#[serde(try_from = "Vec<Slot>")]
pub struct Mask(pub [u16; DAYS]);

impl Default for Mask {
    fn default() -> Self {
        Self([0; DAYS])
    }
}

impl TryFrom<Vec<Slot>> for Mask {
    type Error = &'static str;
    fn try_from(value: Vec<Slot>) -> Result<Self, Self::Error> {
        Self::from_slots(&value)
    }
}

impl Mask {
    pub fn from_slots<'a>(slots: impl IntoIterator<Item = &'a Slot>) -> Result<Self, &'static str> {
        let mut mask = Self::default();
        for slot in slots {
            let (start, end) = slot.period;
            if !(1..=7).contains(&slot.day)
                || !(1..=MAX_PERIOD).contains(&start)
                || !(start..=MAX_PERIOD).contains(&end)
                || slot.weeks.is_empty()
            {
                return Err("课程时间超出有效范围");
            }
            let bits = (1 << end) - (1 << (start - 1));
            for &week in &slot.weeks {
                if !(1..=MAX_WEEK).contains(&week) {
                    return Err("周次超出有效范围");
                }
                mask.0[((week - 1) * 7 + slot.day - 1) as usize] |= bits;
            }
        }
        Ok(mask)
    }

    pub fn intersects(&self, other: &Self) -> bool {
        self.0.iter().zip(&other.0).any(|(a, b)| a & b != 0)
    }

    pub fn merge(&mut self, other: &Self) {
        for (a, b) in self.0.iter_mut().zip(&other.0) {
            *a |= b;
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Candidate {
    pub id: String,
    pub code: String,
    #[serde(rename = "slots")]
    pub mask: Mask,
}

#[derive(Debug, Deserialize)]
pub struct Group {
    pub target: usize,
    pub options: Vec<Candidate>,
}

pub enum End {
    Complete,
    Stopped,
    Timeout,
}

struct Search<'a, F> {
    groups: Vec<(usize, &'a Group)>,
    after: &'a [usize],
    path: Vec<usize>,
    chosen: HashSet<&'a str>,
    ids: Vec<&'a str>,
    deadline: Instant,
    steps: usize,
    visit: F,
}

/// Return false from the visitor to stop at a page boundary or work limit.
/// Only complete solutions reach the visitor, including for multi-course groups.
pub fn search(
    groups: &mut [Group],
    blocked: &Mask,
    after: &[usize],
    visit: impl FnMut(&[&str], &Mask, &[usize]) -> bool,
) -> Result<End, &'static str> {
    let mut count = 0;
    let mut ordered = Vec::with_capacity(groups.len());
    for group in groups {
        if group.target == 0 || group.target > 96 - count {
            return Err("请检查课程组目标门数，最多选择 96 门");
        }
        group.options.retain(|o| !blocked.intersects(&o.mask));
        if group
            .options
            .iter()
            .map(|o| &o.code)
            .collect::<HashSet<_>>()
            .len()
            < group.target
        {
            return Ok(End::Complete);
        }
        ordered.push((count, &*group));
        count += group.target;
    }
    if count == 0 {
        return Ok(End::Complete);
    }
    if !after.is_empty() && after.len() != count {
        return Err("排课分页位置无效");
    }
    ordered.sort_by_key(|(_, g)| g.options.len());
    let target = ordered[0].1.target;
    let mut search = Search {
        groups: ordered,
        after,
        visit,
        path: Vec::with_capacity(count),
        chosen: HashSet::with_capacity(count),
        ids: vec![""; count],
        deadline: Instant::now() + Duration::from_secs(8),
        steps: 0,
    };
    Ok(search.walk(0, 0, target, &Mask::default(), !after.is_empty()))
}

impl<F: FnMut(&[&str], &Mask, &[usize]) -> bool> Search<'_, F> {
    fn walk(
        &mut self,
        index: usize,
        start: usize,
        remaining: usize,
        mask: &Mask,
        resume: bool,
    ) -> End {
        let (offset, group) = self.groups[index];
        let cursor = if resume {
            self.after[self.path.len()]
        } else {
            0
        };
        for i in start.max(cursor)..=group.options.len() - remaining {
            self.steps += 1;
            if self.steps.is_multiple_of(1024) && Instant::now() >= self.deadline {
                return End::Timeout;
            }
            let item = &group.options[i];
            if self.chosen.contains(item.code.as_str()) || item.mask.intersects(mask) {
                continue;
            }
            let mut occupied = mask.clone();
            occupied.merge(&item.mask);
            self.chosen.insert(&item.code);
            self.ids[offset + group.target - remaining] = &item.id;
            self.path.push(i);
            let same = resume && i == cursor;
            // Prune a whole branch as soon as a later group is impossible.
            let possible = self.groups[index + 1..].iter().all(|(_, g)| {
                g.options
                    .iter()
                    .filter(|o| {
                        !self.chosen.contains(o.code.as_str()) && !o.mask.intersects(&occupied)
                    })
                    .take(g.target)
                    .count()
                    == g.target
            });
            let end = if !possible {
                End::Complete
            } else if remaining > 1 {
                self.walk(index, i + 1, remaining - 1, &occupied, same)
            } else if let Some((_, next)) = self.groups.get(index + 1) {
                self.walk(index + 1, 0, next.target, &occupied, same)
            } else if same || (self.visit)(&self.ids, &occupied, &self.path) {
                End::Complete
            } else {
                End::Stopped
            };
            self.path.pop();
            self.chosen.remove(item.code.as_str());
            if !matches!(end, End::Complete) {
                return end;
            }
        }
        End::Complete
    }
}
