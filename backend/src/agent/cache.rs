use crate::api::error::AppError;
use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, OnceCell};

type Entry<V> = Arc<OnceCell<(Instant, V)>>;

// Each grant owns its caches. Share concurrent reads only for the same key.
// Cancelling the initiating request or receiving an error leaves the cell retryable.
pub(super) struct Recent<K, V, const N: usize> {
    entries: Mutex<VecDeque<(K, Entry<V>)>>,
}

impl<K, V, const N: usize> Default for Recent<K, V, N> {
    fn default() -> Self {
        Self {
            entries: Mutex::default(),
        }
    }
}

impl<K: PartialEq, V: Clone, const N: usize> Recent<K, V, N> {
    pub async fn get(
        &self,
        key: K,
        fetch: impl Future<Output = Result<V, AppError>>,
    ) -> Result<V, AppError> {
        let cell = {
            let mut entries = self.entries.lock().await;
            entries.retain(|(_, cell)| match cell.get() {
                Some((time, _)) => time.elapsed() < Duration::from_mins(1),
                None => Arc::strong_count(cell) > 1,
            });
            let cell = entries
                .iter()
                .position(|(k, _)| *k == key)
                .and_then(|i| entries.remove(i))
                .map(|(_, cell)| cell)
                .unwrap_or_default();
            if entries.len() == N {
                entries.pop_front();
            }
            entries.push_back((key, cell.clone()));
            cell
        };
        let (_, value) = cell
            .get_or_try_init(|| async {
                let value = fetch.await?;
                Ok::<_, AppError>((Instant::now(), value))
            })
            .await?;
        Ok(value.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test]
    async fn coalesces_only_identical_reads_and_retries_failures() {
        let cache = Recent::<_, _, 2>::default();
        let calls = AtomicUsize::new(0);
        let wait = tokio::sync::Barrier::new(2);
        let fetch = |key| {
            cache.get(key, async {
                calls.fetch_add(1, Ordering::SeqCst);
                wait.wait().await;
                Ok(42)
            })
        };
        tokio::time::timeout(Duration::from_secs(1), async {
            let (a, b, c) = tokio::join!(fetch(1), fetch(1), fetch(2));
            assert_eq!((a.ok(), b.ok(), c.ok()), (Some(42), Some(42), Some(42)));
        })
        .await
        .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert!(
            cache
                .get(3, async { Err(AppError::bad_request("retry")) })
                .await
                .is_err()
        );
        assert_eq!(cache.get(3, async { Ok(9) }).await.ok(), Some(9));
        assert_eq!(cache.get(3, async { Ok(8) }).await.ok(), Some(9));
    }
}
