use std::path::Path;

use super::{open_history, RecoveryNotice};

#[tokio::test]
async fn newer_schema_migration_error_is_not_quarantined() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("history.db");
    let (pool, moved) = open_history(&db).await.unwrap();
    assert!(moved.is_none());
    // As if a newer app version had migrated it further.
    sqlx::query(
        "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) \
         VALUES (99999, 'future', 1, x'00', 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    assert!(
        open_history(&db).await.is_err(),
        "left as an error, not wiped"
    );
    assert!(db.exists(), "the newer database stays where it is");
    let leftovers = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().contains("corrupt"))
        .count();
    assert_eq!(leftovers, 0);
}

#[tokio::test]
async fn corrupt_history_database_is_quarantined_and_migrated_fresh() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("history.db");
    let original = b"not a sqlite database";
    std::fs::write(&db, original).unwrap();

    let (pool, moved) = open_history(&db).await.unwrap();
    let moved = moved.expect("the damaged file is reported");
    assert_eq!(std::fs::read(&moved).unwrap(), original);
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM play_events")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    pool.close().await;

    let (pool, moved) = open_history(&db).await.unwrap();
    assert!(moved.is_none());
    pool.close().await;
}

#[test]
fn recovery_notice_is_returned_once() {
    let notice = RecoveryNotice::default();
    notice.set(Path::new("/tmp/history.db.corrupt-123"));

    assert_eq!(
        notice.take().as_deref(),
        Some("/tmp/history.db.corrupt-123")
    );
    assert_eq!(notice.take(), None);
}
