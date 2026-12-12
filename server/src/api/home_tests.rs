use super::*;
use crate::api::community::tests::{login, setup};

async fn table(s: &AppState, sql: &str, a: i64) -> String {
    crate::db::query_scalar::<Option<String>>(sqlx::AssertSqlSafe(sql)).bind(a).fetch_one(&s.db).await.unwrap().unwrap_or_default()
}

#[tokio::test]
async fn home_keeps_the_chosen_owned_hero_and_changes_nothing_else() {
    let s = setup().await;
    let a = n(&login(&s, "home-hero").await["UserInfo"], "AccountId");
    let other = n(&login(&s, "home-other").await["UserInfo"], "AccountId");
    let owned: Vec<i64> = crate::db::query_scalar("SELECT hero_index FROM heroes WHERE account_id=$1 ORDER BY hero_index")
        .bind(a).fetch_all(&s.db).await.unwrap();
    const PLAYER: &str = "SELECT json_group_array(json_array(gold,gem,stamina)) FROM user_info WHERE account_id=$1";
    const HEROES: &str = "SELECT json_group_array(json_array(hero_index,level,closeness)) FROM heroes WHERE account_id=$1";
    const REST: &str = "SELECT json_group_array(json_array(kind,idx,data)) FROM extension_state WHERE account_id=$1 AND kind<>'sprk_home'";
    let before = (table(&s, PLAYER, a).await, table(&s, HEROES, a).await, table(&s, REST, a).await);

    let mut db = s.db.acquire().await.unwrap();
    assert_eq!(view(&mut db, a).await.unwrap()["HeroIndex"], 0);
    let hero = owned[0];
    store(&mut db, a, hero).await.unwrap();
    assert_eq!(view(&mut db, a).await.unwrap()["HeroIndex"], json!(hero));
    // Not owned, or nonsense: refused, the saved Hero stays.
    for bad in [0, -1, 999_999] {
        assert!(store(&mut db, a, bad).await.is_err());
    }
    assert_eq!(view(&mut db, a).await.unwrap()["HeroIndex"], json!(hero));
    // Fields added later (friendship) survive a Hero change; other accounts are untouched.
    crate::api::extensions::put(&mut db, a, KIND, 0, &json!({"HeroIndex": hero, "Later": 7})).await.unwrap();
    store(&mut db, a, *owned.last().unwrap()).await.unwrap();
    let saved = crate::api::extensions::get(&mut db, a, KIND, 0).await.unwrap();
    assert_eq!((n(&saved, "HeroIndex"), n(&saved, "Later")), (*owned.last().unwrap(), 7));
    assert_eq!(view(&mut db, other).await.unwrap()["HeroIndex"], 0);
    drop(db);
    assert_eq!(before, (table(&s, PLAYER, a).await, table(&s, HEROES, a).await, table(&s, REST, a).await));
}
