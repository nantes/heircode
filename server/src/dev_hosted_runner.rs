//! Explicit isolated development runner for local HTTPS + disposable PostgreSQL + synthetic accounts.
//! NEVER compiled unless `--features dev-hosted-runner` is explicitly enabled AND
//! BOTH CLI flag `--dev-synthetic-hosted` and env `MEOW_DEV_SYNTHETIC_HOSTED=1` are present.
use crate::{
    experimental_hosted_service::{self, HostedService},
    private_access, web_boundary,
};
use std::net::IpAddr;

pub async fn run() {
    assert_eq!(
        std::env::var("MEOW_DEV_SYNTHETIC_HOSTED").as_deref(),
        Ok("1"),
        "dev-hosted-runner requires MEOW_DEV_SYNTHETIC_HOSTED=1"
    );
    assert!(
        std::env::args().any(|a| a == "--dev-synthetic-hosted"),
        "dev-hosted-runner requires explicit --dev-synthetic-hosted flag"
    );

    let bind_address =
        web_boundary::local_bind_address(std::env::var("MEOW_BIND_ADDR").ok().as_deref())
            .expect("Dev runner requires a loopback MEOW_BIND_ADDR");
    let origin = std::env::var("MEOW_DEV_ORIGIN")
        .expect("Dev runner requires explicit MEOW_DEV_ORIGIN (e.g. https://localhost:PORT)");
    let valid_local_https = origin.starts_with("https://localhost:")
        || origin.starts_with("https://127.0.0.1:")
        || origin == "https://localhost"
        || origin == "https://127.0.0.1";
    assert!(
        valid_local_https,
        "Dev runner MEOW_DEV_ORIGIN must be https://localhost or https://127.0.0.1"
    );

    let db_url = std::env::var("DATABASE_URL").expect("Dev runner requires explicit DATABASE_URL");
    let is_local_db = db_url.contains("127.0.0.1") || db_url.contains("localhost");
    assert!(
        is_local_db,
        "Dev runner refuses non-loopback DATABASE_URL"
    );

    // Explicitly enable isolated lab & equipment modes for the dev runner process only.
    std::env::set_var("MEOW_LAB", "1");
    std::env::set_var("MEOW_LAB_EQUIPMENT", "1");

    let dist = std::env::var("MEOW_LOCAL_CLIENT_DIST")
        .expect("Dev runner requires MEOW_LOCAL_CLIENT_DIST pointing to client/dist");
    let service = HostedService::restore(db_url.clone())
        .await
        .expect("Dev HostedService restore failed");

    let pool = service.pool().clone();
    crate::pg_session_verifier::migrate(&pool)
        .await
        .expect("Session verifier migration failed");
    crate::private_session_exchange::migrate(&pool)
        .await
        .expect("Private session exchange migration failed");

    let router = private_access::configure(&service, pool, &origin)
        .expect("Dev private_access router configuration failed");
    let router = experimental_hosted_service::attach_client(router, std::path::Path::new(&dist))
        .expect("Dev client dist attachment failed");

    assert!(bind_address.ip().is_loopback() && bind_address.ip() != IpAddr::from([0, 0, 0, 0]));
    let listener = tokio::net::TcpListener::bind(bind_address)
        .await
        .expect("Dev runner loopback bind failed");
    tracing::info!(
        "DEV_HOSTED_READY origin={} bind={} (synthetic isolated PostgreSQL only)",
        origin,
        bind_address
    );
    println!("DEV_HOSTED_READY bind={}", bind_address);

    let state_for_shutdown = service.state().clone();
    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            let _ = tokio::signal::ctrl_c().await;
            state_for_shutdown.checkpoint.block_writes();
        })
        .await
        .expect("Dev server failed");
    service.shutdown().await;
}
