use crate::store::{DocsStore, StoreError, store_blocking};
use rusqlite::{OptionalExtension, TransactionBehavior, params};

impl DocsStore {
    pub fn schedule_sync_job(&self, doc: &str, kind: &str) -> Result<(), StoreError> {
        store_blocking(|| {
            self.retry_conn(|conn| {
                let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
                tx.execute("UPDATE sync_job_clock SET value=value+1 WHERE id=1", [])?;
                tx.execute(
                    "INSERT INTO chat_sync_jobs(doc_id,kind,version) SELECT ?1,?2,value FROM sync_job_clock WHERE id=1
                     ON CONFLICT(doc_id,kind) DO UPDATE SET version=excluded.version,cursor=''",
                    params![doc, kind],
                )?;
                tx.commit()
            })?;
            self.note_sync_jobs_changed();
            Ok(())
        })
    }

    pub fn sync_job_version(&self, doc: &str, kind: &str) -> Result<Option<i64>, StoreError> {
        store_blocking(|| {
            Ok(self
                .conn()
                .query_row(
                    "SELECT version FROM chat_sync_jobs WHERE doc_id=?1 AND kind=?2",
                    params![doc, kind],
                    |r| r.get(0),
                )
                .optional()?)
        })
    }

    pub fn complete_sync_job(&self, doc: &str, kind: &str, version: i64) -> Result<(), StoreError> {
        store_blocking(|| {
            let removed = self.retry_conn(|conn| {
                conn.execute(
                    "DELETE FROM chat_sync_jobs WHERE doc_id=?1 AND kind=?2 AND version=?3",
                    params![doc, kind, version],
                )
            })?;
            if removed > 0 {
                self.note_sync_jobs_changed();
            }
            Ok(())
        })
    }

    pub fn pending_sync_jobs(
        &self,
        kind: &str,
        after: &str,
        limit: usize,
    ) -> Result<Vec<String>, StoreError> {
        store_blocking(|| {
            let conn = self.conn();
            let mut q = conn.prepare("SELECT doc_id FROM chat_sync_jobs WHERE kind=?1 AND doc_id>?2 ORDER BY doc_id LIMIT ?3")?;
            Ok(
                q.query_map(params![kind, after, limit.min(64) as i64], |r| r.get(0))?
                    .collect::<Result<_, _>>()?,
            )
        })
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jobs_survive_a_restart_and_page_in_order() {
        let dir = tempfile::tempdir().unwrap();
        {
            let store = DocsStore::open(dir.path()).unwrap();
            for n in 0..300 {
                store.schedule_sync_job(&format!("chat-{n:04}"), "recovery").unwrap();
            }
        }
        let store = DocsStore::open(dir.path()).unwrap();
        let (mut after, mut total) = (String::new(), 0);
        loop {
            let page = store.pending_sync_jobs("recovery", &after, 17).unwrap();
            let Some(last) = page.last() else { break };
            after = last.clone();
            total += page.len();
        }
        assert_eq!(total, 300);
    }

    #[test]
    fn finishing_an_old_request_keeps_a_newer_one() {
        let dir = tempfile::tempdir().unwrap();
        let store = DocsStore::open(dir.path()).unwrap();
        store.schedule_sync_job("chat", "recovery").unwrap();
        let old = store.sync_job_version("chat", "recovery").unwrap().unwrap();
        store.schedule_sync_job("chat", "recovery").unwrap();
        store.complete_sync_job("chat", "recovery", old).unwrap();
        let newer = store.sync_job_version("chat", "recovery").unwrap().expect("asked again");
        assert!(newer > old);
        store.complete_sync_job("chat", "recovery", newer).unwrap();
        assert_eq!(store.sync_job_version("chat", "recovery").unwrap(), None);
    }

    #[test]
    fn a_job_waits_out_another_connections_commit() {
        let dir = tempfile::tempdir().unwrap();
        let store = std::sync::Arc::new(DocsStore::open(dir.path()).unwrap());
        let other = rusqlite::Connection::open(dir.path().join("docs.sqlite3")).unwrap();
        other
            .execute_batch("BEGIN IMMEDIATE; UPDATE sync_job_clock SET value = value + 100 WHERE id = 1;")
            .unwrap();
        let scheduling = {
            let store = store.clone();
            std::thread::spawn(move || store.schedule_sync_job("chat", "recovery"))
        };
        std::thread::sleep(std::time::Duration::from_millis(150));
        other.execute_batch("COMMIT;").unwrap();
        scheduling.join().unwrap().expect("the job failed instead of waiting");
        assert_eq!(store.sync_job_version("chat", "recovery").unwrap(), Some(101));
    }
}
