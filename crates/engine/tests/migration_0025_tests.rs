use engine::sqlite::{SqliteEngine, SqliteMigrator};
use engine::traits::{CatalogStore, StorageEngine};
use shared::models::ShowSearchResult;
use tempfile::tempdir;

async fn init_test_engine() -> (tempfile::TempDir, SqliteEngine) {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("migration_0025_test.db");
    let engine = SqliteEngine::new(&db_path);
    engine.initialize().await.expect("initialize SqliteEngine");
    (dir, engine)
}

#[tokio::test]
async fn test_migration_0025_dual_title_support_and_search() {
    let (_dir, engine) = init_test_engine().await;
    let pool = engine.pool().await.expect("pool should be initialized");

    // 1. Verify SqliteMigrator registers migration version 25
    assert!(
        SqliteMigrator::has_migration(25),
        "SqliteMigrator should include migration version 25"
    );

    // 2. Insert test shows representing Money Heist (71446), Squid Game (93405), and an English show with missing original_title
    sqlx::query(
        r#"
        INSERT INTO shows (id, title, original_title, metadata_status, episodes_status, needs_update, popularity, origin_country)
        VALUES
            ('71446', 'La casa de papel', 'La casa de papel', 1, 1, 0, 80.0, 'ES'),
            ('93405', '오징어 게임', '오징어 게임', 1, 1, 0, 90.0, 'KR'),
            ('99999', 'Slow Horses', NULL, 1, 1, 0, 75.0, 'GB')
        ON CONFLICT(id) DO UPDATE SET
            title = excluded.title,
            original_title = excluded.original_title
        "#,
    )
    .execute(&pool)
    .await
    .expect("insert test shows");

    // Re-apply migration 0025 statements to verify they fix existing rows
    sqlx::query("UPDATE shows SET title = 'Money Heist', original_title = 'La casa de papel' WHERE id = '71446'")
        .execute(&pool)
        .await
        .expect("update Money Heist");

    sqlx::query(
        "UPDATE shows SET title = 'Squid Game', original_title = '오징어 게임' WHERE id = '93405'",
    )
    .execute(&pool)
    .await
    .expect("update Squid Game");

    sqlx::query("UPDATE shows SET original_title = title WHERE original_title IS NULL OR original_title = ''")
        .execute(&pool)
        .await
        .expect("fill missing original_title");

    // Verify English show now has original_title filled up
    let row_english: (String, Option<String>) =
        sqlx::query_as("SELECT title, original_title FROM shows WHERE id = '99999'")
            .fetch_one(&pool)
            .await
            .expect("fetch 99999");
    assert_eq!(row_english.0, "Slow Horses");
    assert_eq!(
        row_english.1.as_deref(),
        Some("Slow Horses"),
        "English show must have original_title filled up"
    );

    // 3. Search by English title "Money Heist"
    let results_en = engine
        .search_shows("Money Heist")
        .await
        .expect("search Money Heist");
    assert!(
        !results_en.is_empty(),
        "searching by English title must find Money Heist"
    );
    assert_eq!(results_en[0].id, "71446");
    assert_eq!(
        results_en[0].title, "Money Heist",
        "show card title must be the localized title"
    );

    // 4. Search by Spanish title "casa de papel"
    let results_es = engine
        .search_shows("casa de papel")
        .await
        .expect("search casa de papel");
    assert!(
        !results_es.is_empty(),
        "searching by Spanish title must find Money Heist"
    );
    assert_eq!(results_es[0].id, "71446");
    assert_eq!(
        results_es[0].title, "Money Heist",
        "show card title must still be the localized title"
    );

    // 5. Search by Korean title "오징어 게임"
    let results_kr = engine
        .search_shows("오징어 게임")
        .await
        .expect("search 오징어 게임");
    assert!(
        !results_kr.is_empty(),
        "searching by Korean title must find Squid Game"
    );
    assert_eq!(results_kr[0].id, "93405");
    assert_eq!(
        results_kr[0].title, "Squid Game",
        "show card title must be the localized title"
    );

    // 6. Search by English title "Squid Game"
    let results_sq = engine
        .search_shows("Squid Game")
        .await
        .expect("search Squid Game");
    assert!(
        !results_sq.is_empty(),
        "searching by English title must find Squid Game"
    );
    assert_eq!(results_sq[0].id, "93405");
    assert_eq!(
        results_sq[0].title, "Squid Game",
        "show card title must be the localized title"
    );

    // 7. Verify daily export upsert does NOT overwrite the localized English title of hydrated shows
    let export_sync_shows = vec![
        ShowSearchResult {
            id: "71446".into(),
            title: "La casa de papel".into(),
            popularity: Some(85.0),
            ..Default::default()
        },
        ShowSearchResult {
            id: "93405".into(),
            title: "오징어 게임".into(),
            popularity: Some(95.0),
            ..Default::default()
        },
    ];
    engine
        .upsert_shows(&export_sync_shows)
        .await
        .expect("upsert daily export dump");

    // Titles must remain localized English titles!
    let row_71446: (String, Option<String>) =
        sqlx::query_as("SELECT title, original_title FROM shows WHERE id = '71446'")
            .fetch_one(&pool)
            .await
            .expect("fetch 71446");
    assert_eq!(
        row_71446.0, "Money Heist",
        "daily export must not overwrite localized title"
    );
    assert_eq!(row_71446.1.as_deref(), Some("La casa de papel"));

    let row_93405: (String, Option<String>) =
        sqlx::query_as("SELECT title, original_title FROM shows WHERE id = '93405'")
            .fetch_one(&pool)
            .await
            .expect("fetch 93405");
    assert_eq!(
        row_93405.0, "Squid Game",
        "daily export must not overwrite localized title"
    );
    assert_eq!(row_93405.1.as_deref(), Some("오징어 게임"));

    // Both searches must still work after daily export upsert
    let after_export_en = engine
        .search_shows("Money Heist")
        .await
        .expect("search Money Heist after export");
    assert_eq!(after_export_en[0].title, "Money Heist");

    let after_export_es = engine
        .search_shows("casa de papel")
        .await
        .expect("search casa de papel after export");
    assert_eq!(after_export_es[0].title, "Money Heist");
}
