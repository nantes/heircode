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
    sqlx::query(MIGRATION_APPLIED).execute(pool).await?;
    for q in MIGRATION_SEASON { sqlx::query(q).execute(pool).await?; }
    Ok(())
}

/// Season columns and tables. Existing players keep the band they had (derived once from the rating at migration time,
/// while the column is still NULL); rows created afterwards default to B. Nothing here changes a band by itself.
pub const MIGRATION_SEASON: [&str; 7] = [
 "ALTER TABLE user_ratings ADD COLUMN IF NOT EXISTS band TEXT",
 "UPDATE user_ratings SET band = CASE WHEN visible >= 1600 THEN 'A' ELSE 'B' END WHERE band IS NULL",
 "ALTER TABLE user_ratings ALTER COLUMN band SET DEFAULT 'B'",
 "ALTER TABLE user_ratings ADD COLUMN IF NOT EXISTS season_matches INTEGER NOT NULL DEFAULT 0",
 "ALTER TABLE user_ratings ADD COLUMN IF NOT EXISTS inactive_seasons INTEGER NOT NULL DEFAULT 0",
 "CREATE TABLE IF NOT EXISTS season_closes (season_id BIGINT PRIMARY KEY, closed_at TIMESTAMPTZ NOT NULL DEFAULT now(), players INTEGER NOT NULL, eligible INTEGER NOT NULL)",
 "CREATE TABLE IF NOT EXISTS season_history (season_id BIGINT NOT NULL, user_id TEXT NOT NULL, rating_before DOUBLE PRECISION NOT NULL, rating_after DOUBLE PRECISION NOT NULL, band_before TEXT NOT NULL, band_after TEXT NOT NULL, matches INTEGER NOT NULL, PRIMARY KEY (season_id, user_id))",
];

/// Season 0 starts at this UTC instant (a Monday 00:00). Seasons repeat without end, `season_days` apart.
pub const SEASON_ANCHOR_UTC: i64 = 1_796_601_600;

/// Index of the season that contains `now` (negative before the anchor). Pure.
pub fn season_index(now: i64, anchor: i64, season_days: i64) -> i64 { (now - anchor).div_euclid(season_days.max(1) * 86_400) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeasonClose { Closed { players: usize, eligible: usize }, AlreadyClosed }

/// Closes season `season_id` exactly once, in one transaction: a transaction-level advisory lock serializes closers,
/// the `season_closes` row is the idempotency marker (a replay changes nothing), all rating rows are locked in id order,
/// `season::season_close` decides, history is appended, and bands/ratings/counters are written with version+1.
pub async fn close_season(pool: &PgPool, season_id: i64, scfg: &crate::season::SeasonConfig, rcfg: &RatingConfig) -> Result<SeasonClose, sqlx::Error> {
    use crate::season::{season_close, SeasonEntry};
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(7771001)").execute(&mut *tx).await?;
    let rows: Vec<(String, f64, f64, String, i32, i32, i64)> = sqlx::query_as("SELECT user_id, visible, rd, COALESCE(band,'B'), season_matches, inactive_seasons, version FROM user_ratings ORDER BY user_id FOR UPDATE")
        .fetch_all(&mut *tx).await?;
    let marker = sqlx::query("INSERT INTO season_closes (season_id, players, eligible) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING")
        .bind(season_id).bind(rows.len() as i32).bind(rows.iter().filter(|r| r.4 as u32 >= scfg.min_matches).count() as i32).execute(&mut *tx).await?.rows_affected();
    if marker == 0 { tx.rollback().await?; return Ok(SeasonClose::AlreadyClosed); }
    let entries: Vec<SeasonEntry> = rows.iter().enumerate().map(|(i, r)| SeasonEntry { id: i as u64, band: if r.3 == "A" { Band::A } else { Band::B }, rating: r.1, rd: r.2, matches: r.4 as u32, inactive_seasons: r.5 as u32 }).collect();
    let out = season_close(&entries, scfg, rcfg);
    for (r, o) in rows.iter().zip(out.iter()) {
        let ba = if o.band == Band::A { "A" } else { "B" };
        sqlx::query("INSERT INTO season_history (season_id, user_id, rating_before, rating_after, band_before, band_after, matches) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(season_id).bind(&r.0).bind(r.1).bind(o.rating).bind(&r.3).bind(ba).bind(r.4).execute(&mut *tx).await?;
        sqlx::query("UPDATE user_ratings SET visible=$2, rd=$3, band=$4, season_matches=0, inactive_seasons=$5, version=$6, updated_at=now() WHERE user_id=$1")
            .bind(&r.0).bind(o.rating).bind(o.rd).bind(ba).bind(o.inactive_seasons as i32).bind(r.6 + 1).execute(&mut *tx).await?;
    }
    let eligible = rows.iter().filter(|r| r.4 as u32 >= scfg.min_matches).count();
    tx.commit().await?;
    Ok(SeasonClose::Closed { players: rows.len(), eligible })
}

/// Closes the most recent finished season if it is not closed yet (older missed seasons are not replayed: closing them
/// one after another would count idle time as inactivity). Safe to call on every start and on a timer.
pub async fn close_due_season(pool: &PgPool, now: i64, scfg: &crate::season::SeasonConfig, rcfg: &RatingConfig) -> Result<Option<SeasonClose>, sqlx::Error> {
    let last_finished = season_index(now, SEASON_ANCHOR_UTC, scfg.season_days) - 1;
    if last_finished < 0 { return Ok(None); }
    close_season(pool, last_finished, scfg, rcfg).await.map(Some)
}

/// Season progress for one player: matches played, matches still needed, when the season closes (UTC seconds), and the band
/// the close would give today (None when the player is not eligible yet or fewer than `min_eligible` players qualify).
/// Reads every rating row once (private scale); it writes nothing.
pub async fn season_info(pool: &PgPool, user_id: &str, now: i64, scfg: &crate::season::SeasonConfig, rcfg: &RatingConfig) -> Result<serde_json::Value, sqlx::Error> {
    use crate::season::{season_close, SeasonEntry};
    let rows: Vec<(String, f64, f64, String, i32, i32)> = sqlx::query_as("SELECT user_id, visible, rd, COALESCE(band,'B'), season_matches, inactive_seasons FROM user_ratings ORDER BY user_id").fetch_all(pool).await?;
    let idx = season_index(now, SEASON_ANCHOR_UTC, scfg.season_days);
    // Before the anchor, matches already count toward season 0, so the first close is the end of season 0 (anchor + one season).
    let ends = SEASON_ANCHOR_UTC + (idx.max(0) + 1) * scfg.season_days * 86_400;
    let me = rows.iter().position(|r| r.0 == user_id);
    let matches = me.map(|i| rows[i].4).unwrap_or(0);
    let entries: Vec<SeasonEntry> = rows.iter().enumerate().map(|(i, r)| SeasonEntry { id: i as u64, band: if r.3 == "A" { Band::A } else { Band::B }, rating: r.1, rd: r.2, matches: r.4 as u32, inactive_seasons: r.5 as u32 }).collect();
    let eligible = entries.iter().filter(|e| e.matches >= scfg.min_matches).count();
    let projected = match me {
        Some(i) if matches as u32 >= scfg.min_matches && eligible >= scfg.min_eligible => {
            Some(if season_close(&entries, scfg, rcfg)[i].band == Band::A { "A" } else { "B" })
        }
        _ => None,
    };
    let last: Option<(i64, String, String, i32)> = sqlx::query_as("SELECT season_id, band_before, band_after, matches FROM season_history WHERE user_id=$1 ORDER BY season_id DESC LIMIT 1").bind(user_id).fetch_optional(pool).await?;
    let last_json = last.map(|(id, b, a, m)| serde_json::json!({"season_id": id, "band_before": b, "band_after": a, "matches": m}));
    Ok(serde_json::json!({"last_season": last_json, "matches": matches, "min_matches": scfg.min_matches, "ends_at_utc": ends, "eligible": eligible, "min_eligible": scfg.min_eligible, "projected_band": projected, "before_first_season": idx < 0}))
}

/// The stored band of a player (B when unrated).
pub async fn load_band(pool: &PgPool, user_id: &str) -> Result<Band, sqlx::Error> {
    let r: Option<(Option<String>,)> = sqlx::query_as("SELECT band FROM user_ratings WHERE user_id=$1").bind(user_id).fetch_optional(pool).await?;
    Ok(if r.and_then(|x| x.0).as_deref() == Some("A") { Band::A } else { Band::B })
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
        sqlx::query("UPDATE user_ratings SET visible=$2, rd=$3, sigma=$4, last_valid_match_utc=$5, version=$6, season_matches=season_matches+1, updated_at=now() WHERE user_id=$1")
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
    let mut d = display(&stored, now_utc, cfg);
    d.band = load_band(pool, user_id).await?;
    Ok(d)
}

/// Read-only: every stored rating projected at `now`, sorted by projected visible (ties by user_id), for the
/// general ranking screen. The band is the stored column (only changes at season close), never re-derived here.
pub async fn list_displays(pool: &PgPool, now_utc: i64, cfg: &RatingConfig) -> Result<Vec<(String, RatingDisplay)>, sqlx::Error> {
    let rows: Vec<(String, f64, f64, f64, i64, Option<String>)> = sqlx::query_as("SELECT user_id, visible, rd, sigma, last_valid_match_utc, band FROM user_ratings ORDER BY user_id").fetch_all(pool).await?;
    let mut out: Vec<(String, RatingDisplay)> = Vec::with_capacity(rows.len());
    for (user_id, visible, rd, _sigma, last, band_raw) in rows {
        let stored = StoredRating { visible, rd, last_valid_match_utc: last };
        let mut d = display(&stored, now_utc, cfg);
        d.band = match band_raw.as_deref() { Some("A") => Band::A, _ => Band::B };
        out.push((user_id, d));
    }
    out.sort_by(|a, b| b.1.rating.cmp(&a.1.rating).then_with(|| a.0.cmp(&b.0)));
    Ok(out)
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

    #[test]
    fn season_index_repeats_without_end() {
        let a = SEASON_ANCHOR_UTC;
        assert_eq!(season_index(a - 1, a, 56), -1);
        assert_eq!(season_index(a, a, 56), 0);
        assert_eq!(season_index(a + 56 * DAY - 1, a, 56), 0);
        assert_eq!(season_index(a + 56 * DAY, a, 56), 1);
        assert_eq!(season_index(a + 56 * DAY * 1000, a, 56), 1000);
    }

    #[tokio::test]
    #[ignore = "requires an isolated PostgreSQL (DATABASE_URL), fresh database"]
    async fn season_close_is_exactly_once_under_concurrency_and_rolls_back_on_failure() {
        let p = pool().await;
        sqlx::query("DELETE FROM season_history").execute(&p).await.unwrap();
        sqlx::query("DELETE FROM season_closes").execute(&p).await.unwrap();
        sqlx::query("DELETE FROM user_ratings").execute(&p).await.unwrap();
        for i in 0..40 {
            // ratings 1790..1010 step 20; rows 0..7 qualify for the top 20% (8 of 40), all with 12 matches
            sqlx::query("INSERT INTO user_ratings (user_id, visible, rd, sigma, last_valid_match_utc, version, band, season_matches) VALUES ($1,$2,80,0.06,$3,5,'B',12)")
                .bind(format!("s{i:02}")).bind(1790.0 - 20.0 * i as f64).bind(T0).execute(&p).await.unwrap();
        }
        let (scfg, rcfg) = (crate::season::SeasonConfig::default(), RatingConfig::default());
        let mut hs = vec![];
        for _ in 0..6 { let (p, s, r) = (p.clone(), scfg.clone(), rcfg.clone()); hs.push(tokio::spawn(async move { close_season(&p, 9001, &s, &r).await.unwrap() })); }
        let mut closed = 0; for h in hs { if matches!(h.await.unwrap(), SeasonClose::Closed { .. }) { closed += 1; } }
        assert_eq!(closed, 1, "only one closer wins");
        let a: i64 = sqlx::query_scalar("SELECT count(*) FROM user_ratings WHERE band='A'").fetch_one(&p).await.unwrap();
        assert_eq!(a, 8, "top 20% of 40 with rating >= 1600");
        let (hist, v): (i64, i64) = (sqlx::query_scalar("SELECT count(*) FROM season_history WHERE season_id=9001").fetch_one(&p).await.unwrap(), sqlx::query_scalar("SELECT max(version) FROM user_ratings").fetch_one(&p).await.unwrap());
        assert_eq!((hist, v), (40, 6));
        let r0 = load_versioned(&p, "s00").await.unwrap().unwrap();
        assert_eq!(r0.rating.stored.visible, 1500.0 + 0.75 * 290.0);
        let m: i64 = sqlx::query_scalar("SELECT count(*) FROM user_ratings WHERE season_matches<>0").fetch_one(&p).await.unwrap();
        assert_eq!(m, 0);
        // replay: nothing moves
        assert_eq!(close_season(&p, 9001, &scfg, &rcfg).await.unwrap(), SeasonClose::AlreadyClosed);
        assert_eq!(load_versioned(&p, "s00").await.unwrap().unwrap(), r0);
        // season 9002: nobody played -> no one eligible, A players stay (first inactive season), counters grow
        assert!(matches!(close_season(&p, 9002, &scfg, &rcfg).await.unwrap(), SeasonClose::Closed { eligible: 0, .. }));
        let a2: i64 = sqlx::query_scalar("SELECT count(*) FROM user_ratings WHERE band='A'").fetch_one(&p).await.unwrap();
        assert_eq!(a2, 8);
        // a failure after the marker rolls the whole close back
        let mut tx = p.begin().await.unwrap();
        sqlx::query("INSERT INTO season_closes (season_id, players, eligible) VALUES (9003,0,0)").execute(&mut *tx).await.unwrap();
        tx.rollback().await.unwrap();
        assert!(matches!(close_season(&p, 9003, &scfg, &rcfg).await.unwrap(), SeasonClose::Closed { .. }), "rolled-back marker does not block a later close");
        // season 9004 + 9005 inactive again: 2 inactive seasons drop A to B
        close_season(&p, 9004, &scfg, &rcfg).await.unwrap();
        let a3: i64 = sqlx::query_scalar("SELECT count(*) FROM user_ratings WHERE band='A'").fetch_one(&p).await.unwrap();
        assert_eq!(a3, 0, "third consecutive inactive season (9002,9003,9004 all empty): A dropped at the 2nd, none left");
    }

    #[tokio::test]
    #[ignore = "requires an isolated PostgreSQL (DATABASE_URL), fresh database"]
    async fn band_survives_migration_and_a_win_does_not_change_it() {
        let p = pool().await;
        let (a, b) = (uid("bw-a"), uid("bw-b"));
        let c = RatingConfig::default();
        let mut tx = p.begin().await.unwrap();
        settle_pair_in_tx(&mut tx, &format!("bwm-{}", std::process::id()), &a, &b, PairResult::Winner(&a), T0, &c).await.unwrap();
        tx.commit().await.unwrap();
        let ra = load_versioned(&p, &a).await.unwrap().unwrap();
        assert!(ra.rating.stored.visible >= 1600.0, "one win from 1500/350 passes 1600");
        assert_eq!(load_band(&p, &a).await.unwrap(), Band::B, "band does not move on a win");
        assert_eq!(read_display(&p, &a, T0, &c).await.unwrap().band, Band::B);
        let sm: i32 = sqlx::query_scalar("SELECT season_matches FROM user_ratings WHERE user_id=$1").bind(&a).fetch_one(&p).await.unwrap();
        assert_eq!(sm, 1);
        for u in [&a, &b] { cleanup(&p, u).await; }
    }

    #[tokio::test]
    #[ignore = "requires an isolated PostgreSQL (DATABASE_URL), fresh database"]
    async fn season_info_reports_progress_and_projection_without_writing() {
        let p = pool().await;
        for t in ["season_history", "season_closes", "rating_applied_matches", "user_ratings"] { sqlx::query(&format!("DELETE FROM {t}")).execute(&p).await.unwrap(); }
        for i in 0..40 {
            sqlx::query("INSERT INTO user_ratings (user_id, visible, rd, sigma, last_valid_match_utc, version, band, season_matches) VALUES ($1,$2,80,0.06,$3,5,'B',$4)")
                .bind(format!("p{i:02}")).bind(1790.0 - 20.0 * i as f64).bind(T0).bind(if i == 39 { 3 } else { 12 }).execute(&p).await.unwrap();
        }
        let (scfg, rcfg) = (crate::season::SeasonConfig::default(), RatingConfig::default());
        let now = SEASON_ANCHOR_UTC + 3 * DAY;
        let top = season_info(&p, "p00", now, &scfg, &rcfg).await.unwrap();
        assert_eq!((top["projected_band"].as_str(), top["matches"].as_i64()), (Some("A"), Some(12)));
        assert_eq!(top["ends_at_utc"].as_i64(), Some(SEASON_ANCHOR_UTC + 56 * DAY));
        assert_eq!(season_info(&p, "p20", now, &scfg, &rcfg).await.unwrap()["projected_band"].as_str(), Some("B"));
        let low = season_info(&p, "p39", now, &scfg, &rcfg).await.unwrap();
        assert!(low["projected_band"].is_null() && low["matches"].as_i64() == Some(3), "not eligible yet: no projection");
        assert!(season_info(&p, "nobody", now, &scfg, &rcfg).await.unwrap()["projected_band"].is_null());
        let v: i64 = sqlx::query_scalar("SELECT max(version) FROM user_ratings").fetch_one(&p).await.unwrap();
        assert_eq!(v, 5, "read only");
        for t in ["user_ratings"] { sqlx::query(&format!("DELETE FROM {t}")).execute(&p).await.unwrap(); }
    }

    #[tokio::test]
    #[ignore = "requires an isolated PostgreSQL (DATABASE_URL), fresh database"]
    async fn real_flow_matches_then_timed_close_with_an_injected_failure_rolls_back_and_retries() {
        let p = pool().await;
        for t in ["season_history", "season_closes", "rating_applied_matches", "user_ratings"] { sqlx::query(&format!("DELETE FROM {t}")).execute(&p).await.unwrap(); }
        let (scfg, rcfg) = (crate::season::SeasonConfig::default(), RatingConfig::default());
        let users: Vec<String> = (0..32).map(|i| format!("rf{i:02}")).collect();
        // 32 players, 10 rounds, each round pairs i with i+1 (even/odd) or shifted; the lower index always wins
        let inside = SEASON_ANCHOR_UTC + 5 * DAY;
        let mut n = 0;
        for round in 0..10 {
            let shift = round % 2;
            for k in 0..16 {
                let (a, b) = (&users[(2 * k + shift) % 32], &users[(2 * k + 1 + shift) % 32]);
                let (w, _) = if a < b { (a, b) } else { (b, a) };
                let mut tx = p.begin().await.unwrap();
                settle_pair_in_tx(&mut tx, &format!("rf-{n}"), a, b, PairResult::Winner(w), inside + n, &rcfg).await.unwrap();
                tx.commit().await.unwrap();
                n += 1;
            }
        }
        let played: i32 = sqlx::query_scalar("SELECT min(season_matches) FROM user_ratings").fetch_one(&p).await.unwrap();
        assert_eq!(played, 10);
        let before: Vec<(String, f64, String, i64)> = sqlx::query_as("SELECT user_id, visible, band, version FROM user_ratings ORDER BY user_id").fetch_all(&p).await.unwrap();
        assert!(before.iter().all(|r| r.2 == "B"), "no band changed during the season");
        // during the season nothing is due
        assert_eq!(close_due_season(&p, inside, &scfg, &rcfg).await.unwrap(), None);
        // after the season ends, inject a failure: the history table is unavailable
        let after_end = SEASON_ANCHOR_UTC + 56 * DAY + 3600;
        sqlx::query("ALTER TABLE season_history RENAME TO season_history_off").execute(&p).await.unwrap();
        assert!(close_due_season(&p, after_end, &scfg, &rcfg).await.is_err());
        sqlx::query("ALTER TABLE season_history_off RENAME TO season_history").execute(&p).await.unwrap();
        let again: Vec<(String, f64, String, i64)> = sqlx::query_as("SELECT user_id, visible, band, version FROM user_ratings ORDER BY user_id").fetch_all(&p).await.unwrap();
        assert_eq!(again, before, "failed close changed nothing");
        let marks: i64 = sqlx::query_scalar("SELECT count(*) FROM season_closes").fetch_one(&p).await.unwrap();
        assert_eq!(marks, 0, "failed close left no marker");
        // retry works, once
        assert!(matches!(close_due_season(&p, after_end, &scfg, &rcfg).await.unwrap(), Some(SeasonClose::Closed { players: 32, eligible: 32 })));
        assert_eq!(close_due_season(&p, after_end, &scfg, &rcfg).await.unwrap(), Some(SeasonClose::AlreadyClosed));
        let a: i64 = sqlx::query_scalar("SELECT count(*) FROM user_ratings WHERE band='A'").fetch_one(&p).await.unwrap();
        assert!(a >= 1 && a <= 7, "top 20% of 32 = 7 at most, got {a}");
        let top: (f64, String) = sqlx::query_as("SELECT visible, band FROM user_ratings WHERE user_id='rf00'").fetch_one(&p).await.unwrap();
        assert_eq!(top.1, "A");
        let hist: i64 = sqlx::query_scalar("SELECT count(*) FROM season_history").fetch_one(&p).await.unwrap();
        assert_eq!(hist, 32);
        let ls = season_info(&p, "rf00", after_end, &scfg, &rcfg).await.unwrap();
        assert_eq!((ls["last_season"]["band_before"].as_str(), ls["last_season"]["band_after"].as_str()), (Some("B"), Some("A")), "promotion notice data");
        // season 1 plays nothing: its close (a year later) finds nobody eligible and keeps bands for the first inactive season
        let later = SEASON_ANCHOR_UTC + 2 * 56 * DAY + 3600;
        assert!(matches!(close_due_season(&p, later, &scfg, &rcfg).await.unwrap(), Some(SeasonClose::Closed { eligible: 0, .. })));
        let a2: i64 = sqlx::query_scalar("SELECT count(*) FROM user_ratings WHERE band='A'").fetch_one(&p).await.unwrap();
        assert_eq!(a2, a);
        sqlx::query("DELETE FROM user_ratings").execute(&p).await.unwrap();
    }
}
