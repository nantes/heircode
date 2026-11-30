//! Operator-side provisioning of a new private participant: player row, account mapping, the starting roster and its
//! class chips, and the club. It replaces SQL fixtures for real participants. It is not an HTTP endpoint and never
//! touches an existing account or player.
//!
//! The starting roster is the same three base units that `club` "rebuild" creates (triangle, square, circle; genes
//! 100/10/20/30; one class chip each). The club is built by `club::ensure`, which gives them the same life values.
use sqlx::PgPool;

pub const START_KINDS: [&str; 3] = ["triangle", "square", "circle"];

fn valid_id(s: &str) -> bool { (3..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') }

pub async fn provision_player(pool: &PgPool, account: &str, owner: &str) -> Result<(), String> {
    if !valid_id(account) || !valid_id(owner) { return Err("account and owner must be 3-64 characters of letters, digits, _ or -".into()); }
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM lab_players WHERE id=$1)").bind(owner).fetch_one(&mut *tx).await.map_err(|e| e.to_string())?;
    if exists { return Err("owner already exists; nothing changed".into()); }
    let mapped: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM meow_private_accounts WHERE account_id=$1 OR owner_id=$2)").bind(account).bind(owner).fetch_one(&mut *tx).await.map_err(|e| e.to_string())?;
    if mapped { return Err("account or owner already mapped; nothing changed".into()); }
    sqlx::query("INSERT INTO lab_players(id) VALUES($1)").bind(owner).execute(&mut *tx).await.map_err(|e| e.to_string())?;
    for kind in START_KINDS {
        let id: i32 = sqlx::query_scalar("INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen) VALUES($1,100,10,20,30) RETURNING id").bind(kind).fetch_one(&mut *tx).await.map_err(|e| e.to_string())?;
        sqlx::query("INSERT INTO lab_owned_units(entity_id,player_id) VALUES($1,$2)").bind(id).bind(owner).execute(&mut *tx).await.map_err(|e| e.to_string())?;
        sqlx::query("INSERT INTO lab_class_chips(id,player_id,class) VALUES($1,$2,$3)").bind(format!("{owner}_start_{id}")).bind(owner).bind(kind).execute(&mut *tx).await.map_err(|e| e.to_string())?;
    }
    sqlx::query("INSERT INTO meow_private_accounts(account_id,owner_id) VALUES($1,$2)").bind(account).bind(owner).execute(&mut *tx).await.map_err(|e| e.to_string())?;
    tx.commit().await.map_err(|e| e.to_string())?;
    crate::club::ensure(pool, owner).await
}
