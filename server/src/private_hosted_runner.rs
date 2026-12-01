//! Private hosted mode for a tiny, invited audience. Compiled only with `--features private-hosted`.
//! It is NOT the synthetic dev runner. It never starts unless BOTH the CLI flag `--private-hosted`
//! and `MEOW_PRIVATE_HOSTED=1` are present, every setting is explicit and validated, and the only way in is a
//! single-use, short-lived credential exchanged (POST body) for a Secure HttpOnly session cookie.
//! Non-loopback bind is allowed ONLY here, and only behind a TLS-terminating proxy for an https origin.
use crate::{experimental_hosted_service::{self, HostedService}, private_access};
use std::net::SocketAddr;

#[derive(Debug, PartialEq)]
pub struct PrivateConfig { pub bind: SocketAddr, pub origin: String, pub database_url: String, pub dist: String }

fn host_of(url: &str) -> &str {
    let rest = url.split("://").nth(1).unwrap_or("");
    let rest = rest.rsplit('@').next().unwrap_or(rest);
    rest.split(|c| c == '/' || c == ':' || c == '?').next().unwrap_or("")
}

pub fn validate(get: &dyn Fn(&str) -> Option<String>) -> Result<PrivateConfig, &'static str> {
    if get("MEOW_PRIVATE_HOSTED").as_deref() != Some("1") { return Err("MEOW_PRIVATE_HOSTED=1 is required"); }
    let origin = get("MEOW_PUBLIC_ORIGIN").ok_or("MEOW_PUBLIC_ORIGIN is required")?;
    let host = host_of(&origin);
    if !origin.starts_with("https://") || origin.ends_with('/') || origin.matches("://").count() != 1 || host.is_empty() { return Err("MEOW_PUBLIC_ORIGIN must be a bare https origin without a trailing slash"); }
    if ["localhost", "127.0.0.1", "[::1]"].contains(&host) { return Err("MEOW_PUBLIC_ORIGIN must be the real public https host, not loopback"); }
    let bind: SocketAddr = get("MEOW_PRIVATE_BIND").ok_or("MEOW_PRIVATE_BIND is required (explicit ip:port)")?.parse().map_err(|_| "MEOW_PRIVATE_BIND must be ip:port")?;
    let database_url = get("DATABASE_URL").ok_or("DATABASE_URL is required")?;
    let dbhost = host_of(&database_url);
    let local_db = dbhost == "127.0.0.1" || dbhost == "localhost";
    if !local_db && !(database_url.contains("sslmode=require") || database_url.contains("sslmode=verify-full")) { return Err("Remote DATABASE_URL must require TLS (sslmode=require or verify-full)"); }
    let dist = get("MEOW_LOCAL_CLIENT_DIST").ok_or("MEOW_LOCAL_CLIENT_DIST is required")?;
    if get("MEOW_DEV_SYNTHETIC_HOSTED").is_some() { return Err("Synthetic dev mode must not be set in private hosted mode"); }
    Ok(PrivateConfig { bind, origin, database_url, dist })
}

fn pct_encode(v: &str) -> String {
    v.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Idempotent first-run schema + synthetic fixture. Skipped when the laboratory schema already exists.
async fn bootstrap(pool: &sqlx::PgPool) -> Result<(), String> {
    use sqlx::Executor;
    let exists: bool = sqlx::query_scalar("SELECT to_regclass('lab_players') IS NOT NULL").fetch_one(pool).await.map_err(|e| e.to_string())?;
    if exists { tracing::info!("BOOTSTRAP skipped: schema present"); return Ok(()); }
    for (name, sql) in [
        ("20240312_init", include_str!("../migrations/20240312_init.sql")),
        ("20240322_rankings", include_str!("../migrations/20240322_rankings.sql")),
        ("20240325_teams_rosters", include_str!("../migrations/20240325_teams_rosters.sql")),
        ("lab_schema", include_str!("../lab_schema.sql")),
        ("lab_equipment_schema", include_str!("../lab_equipment_schema.sql")),
        ("lab_equipment_fixture", include_str!("../lab_equipment_fixture.sql")),
        ("lab_practice_fixture", include_str!("../lab_practice_fixture.sql")),
    ] {
        pool.execute(sql).await.map_err(|e| format!("{name}: {e}"))?;
    }
    tracing::info!("BOOTSTRAP applied");
    Ok(())
}

pub async fn run() {
    assert!(std::env::args().any(|a| a == "--private-hosted" || a == "--private-close-season" || a == "--private-provision" || a == "--private-issue" || a == "--private-set-password"), "private hosted requires an explicit flag");
    // The database password can be supplied separately (MEOW_DB_PASSWORD) so that no full connection
    // string with a secret has to be composed by hand: "{PASSWORD}" in DATABASE_URL is replaced, percent-encoded.
    if let (Ok(url), Ok(pw)) = (std::env::var("DATABASE_URL"), std::env::var("MEOW_DB_PASSWORD")) {
        if url.contains("{PASSWORD}") { std::env::set_var("DATABASE_URL", url.replace("{PASSWORD}", &pct_encode(&pw))); }
    }
    let cfg = validate(&|k| std::env::var(k).ok()).expect("Unsafe or incomplete private hosted configuration");
    if std::env::var("MEOW_PRIVATE_BOOTSTRAP").as_deref() == Ok("1") {
        let pool = sqlx::PgPool::connect(&cfg.database_url).await.expect("Bootstrap connection failed");
        bootstrap(&pool).await.expect("Bootstrap failed");
        pool.close().await;
    }
    std::env::set_var("MEOW_LAB", "1");
    std::env::set_var("MEOW_LAB_EQUIPMENT", "1");
    let service = HostedService::restore(cfg.database_url.clone()).await.expect("Private HostedService restore failed");
    let pool = service.pool().clone();
    crate::pg_session_verifier::migrate(&pool).await.expect("Session verifier migration failed");
    crate::rating_store::migrate(&pool).await.expect("Rating store migration failed");
    {
        // Seasons repeat without end: close the latest finished season at start and then check hourly (idempotent).
        let pool = pool.clone();
        tokio::spawn(async move {
            let (scfg, rcfg) = (crate::season::SeasonConfig::default(), crate::rating::RatingConfig::default());
            loop {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
                // Test-only build (feature `season-test-clock`, never in the default or deployed build): shifts the clock and shortens the tick.
                #[cfg(feature = "season-test-clock")]
                let now = now + std::env::var("MEOW_TEST_CLOCK_OFFSET_SECS").ok().and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
                match crate::rating_store::close_due_season(&pool, now, &scfg, &rcfg).await {
                    Ok(Some(crate::rating_store::SeasonClose::Closed { players, eligible })) => eprintln!("season closed: {players} players, {eligible} eligible"),
                    Ok(_) => {}
                    Err(e) => eprintln!("season close failed (will retry): {e}"),
                }
                #[cfg(feature = "season-test-clock")]
                let tick = std::env::var("MEOW_TEST_TICK_SECS").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(3600);
                #[cfg(not(feature = "season-test-clock"))]
                let tick = 3600u64;
                tokio::time::sleep(std::time::Duration::from_secs(tick)).await;
            }
        });
    }
    crate::private_session_exchange::migrate(&pool).await.expect("Private session exchange migration failed");
    crate::private_password::migrate(&pool).await.expect("Private password migration failed");
    if let (Ok(pw), Ok(acct), Ok(owner)) = (std::env::var("MEOW_OWNER_PASSWORD"), std::env::var("MEOW_OWNER_ACCOUNT"), std::env::var("MEOW_OWNER_PLAYER")) {
        let has: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM meow_private_passwords WHERE account_id=$1)").bind(&acct).fetch_one(&pool).await.expect("password lookup failed");
        if !has { crate::private_password::set_password(&pool, &acct, &owner, pw.trim_end_matches(['\r', '\n'])).await.expect("owner password set failed"); tracing::info!("OWNER_PASSWORD set for account"); }
        else { tracing::info!("OWNER_PASSWORD present; env value ignored"); }
    }
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--private-set-password") {
        let (Some(acct), Some(owner)) = (args.get(i + 1), args.get(i + 2)) else { panic!("usage: --private-set-password ACCOUNT OWNER (password read from the file in MEOW_PRIVATE_PASSWORD_FILE)") };
        let path = std::env::var("MEOW_PRIVATE_PASSWORD_FILE").expect("MEOW_PRIVATE_PASSWORD_FILE is required");
        let password = std::fs::read_to_string(&path).expect("password file unreadable");
        crate::private_password::set_password(&pool, acct, owner, password.trim_end_matches(['\r', '\n'])).await.expect("set password failed");
        println!("password set for {acct}");
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--private-provision") {
        let (Some(acct), Some(owner)) = (args.get(i + 1), args.get(i + 2)) else { panic!("usage: --private-provision ACCOUNT OWNER (new participant with the three starting units; refuses an existing one)") };
        crate::club::migrate(&pool).await.expect("club migration failed");
        crate::provisioning::provision_player(&pool, acct, owner).await.expect("provisioning failed");
        println!("provisioned {acct} -> {owner}: 3 starting units, 3 class chips, club");
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--private-close-season") {
        // Operator command: closes season ID with the real, idempotent close (a replay changes nothing).
        let Some(id) = args.get(i + 1).and_then(|v| v.parse::<i64>().ok()) else { panic!("usage: --private-close-season SEASON_ID") };
        let out = crate::rating_store::close_season(&pool, id, &crate::season::SeasonConfig::default(), &crate::rating::RatingConfig::default()).await.expect("season close failed");
        println!("season {id}: {out:?}");
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--private-issue") {
        let (acct, owner, mins) = (args.get(i + 1), args.get(i + 2), args.get(i + 3));
        let (Some(acct), Some(owner), Some(mins)) = (acct, owner, mins) else { panic!("usage: --private-issue ACCOUNT OWNER MINUTES(1-30)") };
        let credential = crate::private_session_exchange::issue(&pool, acct, owner, mins.parse().expect("minutes")).await.expect("issuance failed");
        println!("{credential}");
        return;
    }
    let router = private_access::configure(&service, pool, &cfg.origin).expect("private_access configuration failed");
    let router = experimental_hosted_service::attach_client(router, std::path::Path::new(&cfg.dist)).expect("client dist attachment failed");
    let listener = tokio::net::TcpListener::bind(cfg.bind).await.expect("Private bind failed");
    tracing::info!("PRIVATE_HOSTED_READY origin={} bind={}", cfg.origin, cfg.bind);
    let state = service.state().clone();
    axum::serve(listener, router).with_graceful_shutdown(async move { let _ = tokio::signal::ctrl_c().await; state.checkpoint.block_writes(); state.matches.lock().unwrap().clear(); }).await.expect("Private server failed");
    service.shutdown().await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    fn good() -> HashMap<&'static str, String> {
        HashMap::from([("MEOW_PRIVATE_HOSTED", "1".to_string()), ("MEOW_PUBLIC_ORIGIN", "https://meow-private.example.com".into()), ("MEOW_PRIVATE_BIND", "0.0.0.0:10000".into()), ("DATABASE_URL", "postgres://u:p@db.example.com:5432/postgres?sslmode=require".into()), ("MEOW_LOCAL_CLIENT_DIST", "/app/client/dist".into())])
    }
    fn check(m: &HashMap<&'static str, String>) -> Result<PrivateConfig, &'static str> { validate(&|k| m.get(k).cloned()) }
    #[test] fn explicit_complete_config_is_accepted_including_remote_bind() { let c = check(&good()).unwrap(); assert_eq!(c.bind.to_string(), "0.0.0.0:10000"); }
    #[test] fn missing_flag_or_any_required_setting_is_rejected() {
        for k in ["MEOW_PRIVATE_HOSTED", "MEOW_PUBLIC_ORIGIN", "MEOW_PRIVATE_BIND", "DATABASE_URL", "MEOW_LOCAL_CLIENT_DIST"] { let mut m = good(); m.remove(k); assert!(check(&m).is_err(), "{k}"); }
        let mut m = good(); m.insert("MEOW_PRIVATE_HOSTED", "0".into()); assert!(check(&m).is_err());
    }
    #[test] fn origin_must_be_real_https() {
        for o in ["http://x.example.com", "https://localhost", "https://127.0.0.1", "https://x.example.com/", "x.example.com", "https://"] { let mut m = good(); m.insert("MEOW_PUBLIC_ORIGIN", o.into()); assert!(check(&m).is_err(), "{o}"); }
    }
    #[test] fn bind_must_be_explicit_ip_port() { for b in ["", "3000", "localhost:3000", "0.0.0.0"] { let mut m = good(); m.insert("MEOW_PRIVATE_BIND", b.into()); assert!(check(&m).is_err(), "{b}"); } }
    #[test] fn remote_database_requires_tls_and_local_does_not() {
        let mut m = good(); m.insert("DATABASE_URL", "postgres://u:p@db.example.com/postgres".into()); assert!(check(&m).is_err());
        m.insert("DATABASE_URL", "postgres://u:p@db.example.com/postgres?sslmode=verify-full".into()); assert!(check(&m).is_ok());
        m.insert("DATABASE_URL", "postgres://u@127.0.0.1:55432/x".into()); assert!(check(&m).is_ok());
    }
    #[test] fn synthetic_dev_mode_cannot_be_combined() { let mut m = good(); m.insert("MEOW_DEV_SYNTHETIC_HOSTED", "1".into()); assert!(check(&m).is_err()); }
    #[test] fn regular_build_still_rejects_remote_bind() { assert!(crate::web_boundary::local_bind_address(Some("0.0.0.0:10000")).is_err()); }
}
