use super::super::{error::AppError, extractor::AuthSession};
use crate::services::solver::{self, End, Group, Mask};
use axum::Json;
use serde::{Deserialize, Serialize};

const PAGE_SIZE: usize = 2_000;

#[derive(Deserialize)]
pub struct Input {
    groups: Vec<Group>,
    blocked: Mask,
    #[serde(default)]
    after: Vec<usize>,
}

#[derive(Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(
    export,
    rename = "SolverPage",
    rename_all = "camelCase",
    export_to = "../../frontend/src/bindings/SolverPage.ts"
)]
pub struct Page {
    solutions: Vec<Vec<String>>,
    next: Option<Vec<usize>>,
    page_size: usize,
}

fn page(input: &mut Input, size: usize) -> Result<Page, &'static str> {
    let mut solutions = Vec::new();
    let mut next = None;
    let end = solver::search(
        &mut input.groups,
        &input.blocked,
        &input.after,
        |ids, _, path| {
            if solutions.len() == size {
                return false;
            }
            solutions.push(ids.iter().map(|s| s.to_string()).collect());
            if solutions.len() == size {
                next = Some(path.to_vec());
            }
            true
        },
    )?;
    match end {
        End::Timeout => return Err("排课计算超时，请缩小候选范围后重试"),
        End::Complete => next = None,
        End::Stopped => {}
    }
    Ok(Page {
        solutions,
        next,
        page_size: size,
    })
}

pub async fn solve(
    _auth: AuthSession,
    Json(mut input): Json<Input>,
) -> Result<Json<Page>, AppError> {
    tokio::task::spawn_blocking(move || page(&mut input, PAGE_SIZE))
        .await?
        .map(Json)
        .map_err(AppError::bad_request)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::solver::Candidate;

    fn option(id: &str, code: &str, bits: u16) -> Candidate {
        let mut mask = Mask::default();
        mask.0[0] = bits;
        Candidate {
            id: id.into(),
            code: code.into(),
            mask,
        }
    }

    fn all(groups: Vec<Group>, blocked: u16, size: usize) -> Vec<Vec<String>> {
        let mut mask = Mask::default();
        mask.0[0] = blocked;
        let mut input = Input {
            groups,
            blocked: mask,
            after: vec![],
        };
        let mut out = Vec::new();
        loop {
            let page = page(&mut input, size).unwrap();
            assert!(!page.solutions.is_empty() || out.is_empty());
            out.extend(page.solutions);
            let Some(next) = page.next else { break };
            assert!(input.after < next);
            input.after = next;
        }
        out
    }

    #[test]
    fn multiple_choices_resume_after_complete_plans_in_original_order() {
        let groups = vec![
            Group {
                target: 2,
                options: vec![
                    option("a", "A", 1),
                    option("b", "B", 2),
                    option("c", "C", 4),
                    option("x", "D", 8),
                ],
            },
            Group {
                target: 1,
                options: vec![option("d", "D", 8)],
            },
        ];
        assert_eq!(
            all(groups, 0, 2),
            [["a", "b", "d"], ["a", "c", "d"], ["b", "c", "d"]]
        );
        assert!(all(vec![], 0, 1).is_empty());
    }

    #[test]
    fn pruning_skips_large_dead_branches_without_truncating_candidates() {
        let mut groups: Vec<_> = (0..10)
            .map(|i| Group {
                target: 1,
                options: (0..10)
                    .map(|j| {
                        let id = format!("{i}-{j}");
                        option(&id, &id, 0)
                    })
                    .collect(),
            })
            .collect();
        groups.push(Group {
            target: 1,
            options: vec![option("a", "A", 1)],
        });
        groups.push(Group {
            target: 1,
            options: vec![option("b", "B", 1)],
        });
        assert!(all(groups, 0, 1).is_empty());
        assert_eq!(
            all(
                vec![
                    Group {
                        target: 1,
                        options: vec![option("bad", "A", 1), option("ok", "A", 2)]
                    },
                    Group {
                        target: 1,
                        options: vec![option("only", "B", 1)]
                    },
                ],
                0,
                1
            ),
            [["ok", "only"]]
        );
    }

    #[test]
    fn pages_match_exhaustive_enumeration_with_shared_courses_and_blocked_times() {
        let mut seed = 321_u32;
        let mut sample = |n| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            ((seed as u64 * n as u64) >> 32) as usize
        };
        for round in 0..256 {
            let groups: Vec<_> = (0..3)
                .map(|g| Group {
                    target: 1 + sample(2),
                    options: (0..1 + sample(3))
                        .map(|i| {
                            option(
                                &format!("{g}-{i}"),
                                &sample(6).to_string(),
                                sample(8) as u16,
                            )
                        })
                        .collect(),
                })
                .collect();
            let blocked = sample(3) as u16;
            let mut expected = Vec::new();
            let count = groups.iter().map(|g| g.options.len()).sum::<usize>();
            'sets: for mut bits in 0..1usize << count {
                let mut times = blocked;
                let mut codes = std::collections::HashSet::new();
                let mut ids = Vec::new();
                for group in &groups {
                    let before = ids.len();
                    for o in &group.options {
                        let selected = bits & 1 == 1;
                        bits >>= 1;
                        if !selected {
                            continue;
                        }
                        if !codes.insert(&o.code) || o.mask.0[0] & times != 0 {
                            continue 'sets;
                        }
                        times |= o.mask.0[0];
                        ids.push(o.id.clone());
                    }
                    if ids.len() - before != group.target {
                        continue 'sets;
                    }
                }
                expected.push(ids);
            }
            let mut actual = all(groups, blocked, 1 + round % 3);
            actual.sort();
            expected.sort();
            assert_eq!(actual, expected, "round {round}");
        }
    }
}
