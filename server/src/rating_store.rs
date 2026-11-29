//! Experimental persistence and read-only display for the per-user rating (Unit B). Not wired: nothing in play,
//! startup or routes calls it, and no migration runs unless a caller invokes `migrate`. Time comes from the caller.
#![allow(dead_code)]
use crate::rating::{band, glicko2_update, project, provisional_text, Band, GameResult, Glicko2, RatingConfig, StoredRating};
use sqlx::PgPool;

pub const MIGRATION: &str = "CREATE TABLE IF NOT EXISTS user_ratings (\
 user_id TEXT PRIMARY KEY,\
 visible DOUBLE PRECISION NOT NULL,\
 rd DOUBLE PRECISION NOT NULL,\
 sigma DOUBLE PRECISION NOT NULL,\
 last_valid_match_utc BIGINT NOT NULL,\
 version BIGINT NOT NULL DEFAULT 1,\
 updated_at TIMESTAMPTZ NOT NULL DEFAULT now())";
/// One row per (user, match) already applied: makes settlement of a rating idempotent.
pub const MIGRATION_APPLIED: &str = "CREATE TABLE IF NOT EXISTS rating_applied_matches (\
 user_id TEXT NOT NULL, match_id TEXT NOT NULL, applied_at TIMESTAMPTZ NOT NULL DEFAULT now(),\
 PRIMARY KEY (user_id, match_id))";

pub async fn migrate(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query(MIGRATION).execute(pool).await?;
    sqlx::query(MIGRATION_APPLIED).execute(pool).await.map(|_| ())
}

#[derive(Clone, Debug, PartialEq)]
pub struct PersistedRating { pub stored: StoredRating, pub sigma: f64 }

/// A rating row with its version. The whole row (strength, deviation, volatility, last match) changes together or not at all.
#[derive(Clone, Debug, PartialEq)]
pub struct Versioned { pub rating: PersistedRating, pub version: i64 }

pub async fn load_versioned(pool: &PgPool, user_id: &str) -> Result<Option<Versioned>, sqlx::Error> {
    let row: Option<(f64, f64, f64, i64, i64)> = sqlx::query_as("SELECT visible, rd, sigma, last_valid_match_utc, version FROM user_ratings WHERE user_id = $1")
        .bind(user_id).fetch_optional(pool).await?;
    Ok(row.map(|(visible, rd, sigma, last, version)| Versioned { rating: PersistedRating { stored: StoredRating { visible, rd, last_valid_match_utc: last }, sigma }, version }))
}

pub async fn load(pool: &PgPool, user_id: &str) -> Result<Option<PersistedRating>, sqlx::Error> {
    Ok(load_versioned(pool, user_id).await?.map(|v| v.rating))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applied { Applied, AlreadyApplied }

/// Atomic and idempotent rating settlement for one (user, match). Runs inside the caller's transaction so a settlement
/// can include it with its own writes (the settlement lifecycle itself is out of scope here; this is the boundary).
/// Locks the user's row (created from `initial` if missing), skips if (user, match_id) was already applied, otherwise
/// computes the new state from the LOCKED current state and writes the whole row with version+1. No stale overwrite is
/// possible: the function receives the current state, never a value read earlier by the caller.
pub async fn apply_in_tx<F>(tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, user_id: &str, match_id: &str, initial: &PersistedRating, f: F) -> Result<Applied, sqlx::Error>
where F: FnOnce(&PersistedRating) -> PersistedRating {
    sqlx::query("INSERT INTO user_ratings (user_id, visible, rd, sigma, last_valid_match_utc, version) VALUES ($1,$2,$3,$4,$5,0) ON CONFLICT (user_id) DO NOTHING")
        .bind(user_id).bind(initial.stored.visible).bind(initial.stored.rd).bind(initial.sigma).bind(initial.stored.last_valid_match_utc).execute(&mut **tx).await?;
    let (visible, rd, sigma, last, version): (f64, f64, f64, i64, i64) = sqlx::query_as("SELECT visible, rd, sigma, last_valid_match_utc, version FROM user_ratings WHERE user_id = $1 FOR UPDATE")
        .bind(user_id).fetch_one(&mut **tx).await?;
    let fresh = sqlx::query("INSERT INTO rating_applied_matches (user_id, match_id) VALUES ($1,$2) ON CONFLICT DO NOTHING")
        .bind(user_id).bind(match_id).execute(&mut **tx).await?.rows_affected();
    if fresh == 0 { return Ok(Applied::AlreadyApplied); }
    let cur = PersistedRating { stored: StoredRating { visible, rd, last_valid_match_utc: last }, sigma };
    let next = f(&cur);
    sqlx::query("UPDATE user_ratings SET visible=$2, rd=$3, sigma=$4, last_valid_match_utc=$5, version=$6, updated_at=now() WHERE user_id=$1")
        .bind(user_id).bind(next.stored.visible).bind(next.stored.rd).bind(next.sigma).bind(next.stored.last_valid_match_utc).bind(version + 1).execute(&mut **tx).await?;
    Ok(Applied::Applied)
}

pub async fn apply<F>(pool: &PgPool, user_id: &str, match_id: &str, initial: &PersistedRating, f: F) -> Result<Applied, sqlx::Error>
where F: FnOnce(&PersistedRating) -> PersistedRating {
    let mut tx = pool.begin().await?;
    let out = apply_in_tx(&mut tx, user_id, match_id, initial, f).await?;
    tx.commit().await?;
    Ok(out)
}

/// Outcome of a two-player rated match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairResult<'a> { Winner(&'a str), Draw }

/// Exactly-once rating settlement for both players of one match, inside the caller's transaction (lab::finalize owns it).
/// Rows are locked in sorted player order (no cross-writer deadlock). The two applied markers are written together, so a
/// replay sees both or none. Both updates start from the pre-match, decay-projected state of each player, so neither side
/// is computed from the other's new value. The match clock resets the absence grace for both. `now` is UTC seconds.
pub async fn settle_pair_in_tx(tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, match_id: &str, a: &str, b: &str, result: PairResult<'_>, now: i64, cfg: &RatingConfig) -> Result<Applied, sqlx::Error> {
    if a == b { return Err(sqlx::Error::Protocol("rating pair needs two different players".into())); }
    let (lo, hi) = if a < b { (a, b) } else { (b, a) };
    let init = unrated(now, cfg);
    for u in [lo, hi] {
        sqlx::query("INSERT INTO user_ratings (user_id, visible, rd, sigma, last_valid_match_utc, version) VALUES ($1,$2,$3,0.06,$4,0) ON CONFLICT (user_id) DO NOTHING")
            .bind(u).bind(init.visible).bind(init.rd).bind(init.last_valid_match_utc).execute(&mut **tx).await?;
    }
    let mut cur = Vec::new();
    for u in [lo, hi] {
        let (visible, rd, sigma, last, version): (f64, f64, f64, i64, i64) = sqlx::query_as("SELECT visible, rd, sigma, last_valid_match_utc, version FROM user_ratings WHERE user_id = $1 FOR UPDATE")
            .bind(u).fetch_one(&mut **tx).await?;
        cur.push((StoredRating { visible, rd, last_valid_match_utc: last }, sigma, version));
    }
    let mut fresh = 0u64;
    for u in [lo, hi] {
        fresh += sqlx::query("INSERT INTO rating_applied_matches (user_id, match_id) VALUES ($1,$2) ON CONFLICT DO NOTHING").bind(u).bind(match_id).execute(&mut **tx).await?.rows_affected();
    }
    if fresh == 0 { return Ok(Applied::AlreadyApplied); }
    if fresh != 2 { return Err(sqlx::Error::Protocol("partial rating marker for match".into())); }
    let proj: Vec<Glicko2> = cur.iter().map(|(st, sg, _)| { let p = project(st, now, cfg); Glicko2 { rating: p.visible, rd: p.rd, sigma: *sg } }).collect();
    let score = |me: &str| match result { PairResult::Draw => 0.5, PairResult::Winner(w) => if w == me { 1.0 } else { 0.0 } };
    for (i, u) in [lo, hi].into_iter().enumerate() {
        let opp = &proj[1 - i];
        let next = glicko2_update(&proj[i], &[GameResult { opp_rating: opp.rating, opp_rd: opp.rd, score: score(u) }], 0.5);
        sqlx::query("UPDATE user_ratings SET visible=$2, rd=$3, sigma=$4, last_valid_match_utc=$5, version=$6, updated_at=now() WHERE user_id=$1")
            .bind(u).bind(next.rating).bind(next.rd).bind(next.sigma).bind(now).bind(cur[i].2 + 1).execute(&mut **tx).await?;
    }
    Ok(Applied::Applied)
}

/// What a player may see. Rounded visible rating, band, the explained provisional state, and the absence clock.
/// Deviation is never shown as a number mixed with the rating.
#[derive(Clone, Debug, PartialEq)]
pub struct RatingDisplay {
    pub rating: i64,
    pub band: Band,
    pub provisional_note: Option<&'static str>,
    pub days_absent: i64,
    pub grace_days_left: i64,
    pub decayed_points: i64,
}

pub fn display(stored: &StoredRating, now_utc: i64, cfg: &RatingConfig) -> RatingDisplay {
    let p = project(stored, now_utc, cfg);
    RatingDisplay { rating: p.visible.round() as i64, band: band(p.visible, cfg), provisional_note: provisional_text(&p), days_absent: p.days_absent, grace_days_left: p.grace_days_left, decayed_points: p.decayed.round() as i64 }
}

pub fn display_json(d: &RatingDisplay) -> serde_json::Value {
    serde_json::json!({"state":"ok","rating":d.rating,"band":match d.band{Band::A=>"A",Band::B=>"B"},"provisional_note":d.provisional_note,"days_absent":d.days_absent,"grace_days_left":d.grace_days_left,"decayed_points":d.decayed_points})
}

/// A user with no stored row is unrated: starting rating/deviation, no decay, provisional.
pub fn unrated(now_utc: i64, cfg: &RatingConfig) -> StoredRating {
    StoredRating { visible: 1500.0, rd: cfg.initial_rd, last_valid_match_utc: now_utc }
}

/// Read-only: loads and projects; writes nothing (decay is a projection of stored state and the clock).
pub async fn read_display(pool: &PgPool, user_id: &str, now_utc: i64, cfg: &RatingConfig) -> Result<RatingDisplay, sqlx::Error> {
    let stored = load(pool, user_id).await?.map(|p| p.stored).unwrap_or_else(|| unrated(now_utc, cfg));
    Ok(display(&stored, now_utc, cfg))
}

#[allow(unused)]
fn _glicko_state(p: &PersistedRating) -> Glicko2 { Glicko2 { rating: p.stored.visible, rd: p.stored.rd, sigma: p.sigma } }

#[cfg(test)]
mod tests {
    use super::*;
    const T0: i64 = 1_800_000_000;
    const DAY: i64 = 86_400;
    fn pr(v: f64, last: i64) -> PersistedRating { PersistedRating { stored: StoredRating { visible: v, rd: 50.0, last_valid_match_utc: last }, sigma: 0.06 } }

    #[test]
    fn display_is_a_projection_and_does_not_mutate() {
        let s = pr(1500.0, T0).stored;
        let d = display(&s, T0 + 60 * DAY, &RatingConfig::default());
        assert_eq!((d.rating, d.decayed_points, d.days_absent), (1410, 90, 60));
        assert_eq!(s.visible, 1500.0);
        assert_eq!(display(&s, T0 + 60 * DAY, &RatingConfig::default()), d);
    }
    #[test]
    fn unrated_user_is_provisional_with_no_decay() {
        let c = RatingConfig::default();
        // a user with no row is unrated at read time: the absence clock starts when a row exists, never before
        let now = T0 + 100 * DAY;
        let d = display(&unrated(now, &c), now, &c);
        assert_eq!((d.rating, d.decayed_points, d.days_absent), (1500, 0, 0));
        assert!(d.provisional_note.is_some());
    }
    #[test]
    fn display_shows_band_and_note_separately() {
        let c = RatingConfig::default();
        let d = display(&pr(1499.0, T0).stored, T0, &c);
        assert_eq!(d.band, Band::B);
        assert!(d.provisional_note.is_none());
    }

    fn url() -> String { std::env::var("DATABASE_URL").expect("isolated PostgreSQL required") }
    fn bump(v: f64) -> impl FnOnce(&PersistedRating) -> PersistedRating { move |c: &PersistedRating| PersistedRating { stored: StoredRating { visible: c.stored.visible + v, rd: c.stored.rd, last_valid_match_utc: c.stored.last_valid_match_utc.max(T0 + DAY) }, sigma: c.sigma } }
    async fn pool() -> PgPool { let p = PgPool::connect(&url()).await.unwrap(); migrate(&p).await.unwrap(); migrate(&p).await.unwrap(); p }
    fn uid(tag: &str) -> String { format!("unitb-{tag}-{}", std::process::id()) }
    async fn cleanup(p: &PgPool, u: &str) { sqlx::query("DELETE FROM rating_applied_matches WHERE user_id=$1").bind(u).execute(p).await.unwrap(); sqlx::query("DELETE FROM user_ratings WHERE user_id=$1").bind(u).execute(p).await.unwrap(); }

    #[tokio::test]
    #[ignore = "requires an isolated PostgreSQL (DATABASE_URL)"]
    async fn same_match_applied_twice_changes_state_once() {
        let (p, u) = (pool().await, uid("idem"));
        let init = pr(1500.0, T0);
        assert_eq!(apply(&p, &u, "m1", &init, bump(10.0)).await.unwrap(), Applied::Applied);
        assert_eq!(apply(&p, &u, "m1", &init, bump(10.0)).await.unwrap(), Applied::AlreadyApplied);
        let v = load_versioned(&p, &u).await.unwrap().unwrap();
        assert_eq!((v.rating.stored.visible, v.version), (1510.0, 1));
        cleanup(&p, &u).await;
    }
    #[tokio::test]
    #[ignore = "requires an isolated PostgreSQL (DATABASE_URL)"]
    async fn concurrent_distinct_matches_do_not_lose_updates_and_duplicates_collapse() {
        let (p, u) = (pool().await, uid("conc"));
        let init = pr(1500.0, T0);
        let mut hs = vec![];
        for i in 0..20 { // 20 distinct matches, each submitted twice at the same time
            for _ in 0..2 { let (p, u, init) = (p.clone(), u.clone(), init.clone()); hs.push(tokio::spawn(async move { apply(&p, &u, &format!("m{i}"), &init, bump(1.0)).await.unwrap() })); }
        }
        let mut applied = 0; for h in hs { if h.await.unwrap() == Applied::Applied { applied += 1; } }
        let v = load_versioned(&p, &u).await.unwrap().unwrap();
        assert_eq!(applied, 20);
        assert_eq!((v.rating.stored.visible, v.version), (1520.0, 20), "no lost update, each match counted once");
        cleanup(&p, &u).await;
    }
    #[tokio::test]
    #[ignore = "requires an isolated PostgreSQL (DATABASE_URL)"]
    async fn old_read_before_a_new_match_cannot_overwrite_and_failed_apply_rolls_back_whole() {
        let (p, u) = (pool().await, uid("stale"));
        let init = pr(1500.0, T0);
        apply(&p, &u, "a", &init, bump(5.0)).await.unwrap();
        let old = load_versioned(&p, &u).await.unwrap().unwrap(); // reader holds version 1
        apply(&p, &u, "b", &init, bump(5.0)).await.unwrap();
        // the old reader applies a result computed from its OLD snapshot: it receives the locked CURRENT state instead
        apply(&p, &u, "c", &init, |c| { assert_eq!(c.stored.visible, 1510.0); bump(5.0)(c) }).await.unwrap();
        let now = load_versioned(&p, &u).await.unwrap().unwrap();
        assert!(now.version > old.version);
        assert_eq!(now.rating.stored.visible, 1515.0);
        // a transaction that aborts after apply leaves neither the row change nor the applied marker
        let mut tx = p.begin().await.unwrap();
        apply_in_tx(&mut tx, &u, "d", &init, bump(100.0)).await.unwrap();
        tx.rollback().await.unwrap();
        assert_eq!(load_versioned(&p, &u).await.unwrap().unwrap(), now);
        assert_eq!(apply(&p, &u, "d", &init, bump(5.0)).await.unwrap(), Applied::Applied, "rolled-back match is not marked applied");
        cleanup(&p, &u).await;
    }
    #[tokio::test]
    #[ignore = "requires an isolated PostgreSQL (DATABASE_URL)"]
    async fn read_display_is_read_only_and_unknown_user_is_unrated() {
        let (p, u) = (pool().await, uid("disp"));
        apply(&p, &u, "x", &pr(1500.0, T0), bump(0.0)).await.unwrap();
        let before = load_versioned(&p, &u).await.unwrap().unwrap();
        let d1 = read_display(&p, &u, T0 + 60 * DAY, &RatingConfig::default()).await.unwrap();
        let d2 = read_display(&p, &u, T0 + 60 * DAY, &RatingConfig::default()).await.unwrap();
        assert_eq!(d1, d2);
        assert_eq!(load_versioned(&p, &u).await.unwrap().unwrap(), before);
        assert!(read_display(&p, "nobody-unitb", T0, &RatingConfig::default()).await.unwrap().provisional_note.is_some());
        cleanup(&p, &u).await;
    }
}
