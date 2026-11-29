//! Test-only hosted construction. No public executable entry point.
use super::*;
use crate::experimental_match_lease::WriterRegistry;
use std::time::Duration;

const DB_DEADLINE: Duration = Duration::from_secs(2);
const RENEW_INTERVAL: Duration = Duration::from_secs(10);

pub struct HostedService {
    state: Arc<AppState>,
    registry: Arc<WriterRegistry>,
    pool: sqlx::PgPool,
    renewal: tokio::task::JoinHandle<()>,
    bot_loop: tokio::task::JoinHandle<()>,
    recovery: Arc<tokio::sync::Mutex<()>>,
}

fn stop_local(state: &AppState) {
    state.checkpoint.block_writes();
    state.matches.lock().unwrap().clear();
}

async fn release_owned(pool: &sqlx::PgPool, registry: &WriterRegistry) {
    for lease in registry.tokens() {
        // Matching the token prevents an old shutdown from expiring a successor.
        let release = sqlx::query(
            "UPDATE meow_writer_leases SET expires_at=clock_timestamp() WHERE match_id=$1 AND owner=$2 AND token=$3"
        ).bind(lease.match_id).bind(lease.owner).bind(lease.token).execute(pool);
        let _ = tokio::time::timeout(DB_DEADLINE, release).await;
    }
}

async fn renew_or_stop(
    state: &AppState,
    registry: &WriterRegistry,
    pool: &sqlx::PgPool,
) -> Result<Vec<String>, String> {
    match tokio::time::timeout(DB_DEADLINE, registry.renew_all(pool)).await {
        Ok(Ok(lost)) if lost.is_empty() => Ok(lost),
        Ok(Ok(lost)) => {
            let mut games=state.matches.lock().unwrap();
            for id in &lost { if let Some(game)=games.remove(id) {registry.revoke_players(&game.players);} }
            Ok(lost)
        }
        Ok(Err(error)) => { stop_local(state); Err(error.to_string()) }
        Err(_) => { stop_local(state); Err("Lease renewal deadline exceeded".into()) }
    }
}

/// Adopt active matches whose previous owner instance is gone (deploy overlap longer than the
/// startup claim window). Claim first, then read the snapshot. Failures release the claim.
async fn adopt_orphans(state: &Arc<AppState>, registry: &WriterRegistry, pool: &sqlx::PgPool) {
    let ids = match tokio::time::timeout(DB_DEADLINE, sqlx::query_scalar::<_, String>("SELECT id FROM lab_matches WHERE state='active'").fetch_all(pool)).await {
        Ok(Ok(ids)) => ids,
        _ => return,
    };
    for id in ids {
        if state.matches.lock().unwrap().contains_key(&id) || registry.token(&id).is_some() { continue; }
        if crate::lab::enabled()
            && matches!(tokio::time::timeout(DB_DEADLINE, crate::lab::recover_one(pool, &id)).await, Ok(Ok(true)))
        {
            continue;
        }
        let outcome = tokio::time::timeout(DB_DEADLINE, async {
            if !registry.claim(pool, &id).await.map_err(|e| e.to_string())?
                && registry.reclaim_own_untracked(pool, &id).await.map_err(|e| e.to_string())?.is_none()
            {
                return Ok::<bool, String>(false);
            }
            if crate::lab::enabled() && crate::lab::recover_one(pool, &id).await? {
                registry.release_one(pool, &id).await;
                return Ok::<bool, String>(false);
            }
            let mut restored = crate::match_checkpoint::read_restored(pool, state, Some(&id)).await?;
            let game = restored.remove(&id).ok_or("Match is no longer active")?;
            registry.allow_players(&game.players);
            state.matches.lock().unwrap().insert(id.clone(), game);
            Ok(true)
        }).await.map_err(|_| "Match adoption deadline exceeded".to_string()).and_then(|r| r);
        if outcome.is_err() {
            if let Some(lease) = registry.token(&id) {
                let _ = tokio::time::timeout(DB_DEADLINE, sqlx::query("UPDATE meow_writer_leases SET expires_at=clock_timestamp() WHERE match_id=$1 AND owner=$2 AND token=$3").bind(&lease.match_id).bind(&lease.owner).bind(lease.token).execute(pool)).await;
                registry.forget(&id);
            }
        }
    }
}

impl HostedService {
    pub async fn restore(url: String) -> Result<Self, String> {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(DB_DEADLINE).connect(&url).await
            .map_err(|error| error.to_string())?;
        tokio::time::timeout(DB_DEADLINE,async{
            crate::match_checkpoint::migrate(&pool).await?;
            crate::club::migrate(&pool).await?;
            crate::experimental_match_lease::migrate(&pool).await.map_err(|error|error.to_string())?;
            crate::hosted_encounter::migrate(&pool).await
        }).await.map_err(|_|"Hosted migration deadline exceeded".to_string())?
            .map_err(|error|error.to_string())?;
        let registry = Arc::new(WriterRegistry::new(
            format!("instance-{:032x}", rand::random::<u128>())
        ));
        let state = Arc::new(AppState {
            connections: Mutex::new(HashMap::new()),
            tx: tokio::sync::broadcast::channel(100).0,
            matches: Mutex::new(HashMap::new()),
            bot_matches: Mutex::new(HashMap::new()),
            matchmaker: Mutex::new(Matchmaker {
                enrolling: Default::default(), saved_choices: Default::default(),
                orders: Default::default(), loadouts: Default::default(),
                queue: Default::default(),
            }),
            pool: Some(pool.clone()),
            checkpoint: crate::match_checkpoint::CheckpointStore::hosted_database(url, registry.clone()),
        });
        let startup = tokio::time::timeout(Duration::from_secs(60), async {
            let has_pending: bool = sqlx::query_scalar("SELECT to_regclass('public.lab_pending_results') IS NOT NULL")
                .fetch_one(&pool).await.map_err(|error| error.to_string())?;
            if has_pending && crate::lab::enabled() {
                crate::lab::recover(&pool).await?;
            }
            let ids = sqlx::query_scalar::<_, String>("SELECT id FROM lab_matches WHERE state='active'")
                .fetch_all(&pool).await.map_err(|error| error.to_string())?;
            // Claim before reading snapshots, never restore a pre-claim snapshot.
            // A previous instance may still hold a live 30 s lease (deploy overlap or crash). Retry until it
            // expires instead of leaving the active match without an owner on this instance.
            let mut pending = ids;
            let claim_window = std::env::var("MEOW_CLAIM_WINDOW_SECS").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(40).min(40);
            let claim_deadline = std::time::Instant::now() + Duration::from_secs(claim_window);
            while !pending.is_empty() {
                let mut still = Vec::new();
                for id in pending {
                    if !registry.claim(&pool, &id).await.map_err(|error| error.to_string())? { still.push(id); }
                }
                pending = still;
                if pending.is_empty() || std::time::Instant::now() >= claim_deadline { break; }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            if has_pending && crate::lab::enabled() {
                crate::lab::recover(&pool).await?;
            }
            crate::match_checkpoint::restore(&pool, &state).await?;
            for lease in registry.tokens() {
                if !state.matches.lock().unwrap().contains_key(&lease.match_id) {
                    registry.release_one(&pool, &lease.match_id).await;
                }
            }
            Ok::<(), String>(())
        }).await.map_err(|_| "Hosted restore deadline exceeded".to_string()).and_then(|result| result);
        if let Err(error) = startup {
            release_owned(&pool, &registry).await;
            pool.close().await;
            return Err(error);
        }
        crate::ranked_presence::arm_unattended(&state).await;
        let recovery=Arc::new(tokio::sync::Mutex::new(()));
        let renew_coordination=recovery.clone();
        let weak = Arc::downgrade(&state);
        let renew_registry = registry.clone();
        let renew_pool = pool.clone();
        let renewal = tokio::spawn(async move {
            loop {
                tokio::time::sleep(RENEW_INTERVAL).await;
                let Some(state) = weak.upgrade() else { break; };
                let _coordination=renew_coordination.lock().await;
                // Lost ownership is isolated. Database failure stops the instance.
                if renew_or_stop(&state, &renew_registry, &renew_pool).await.is_err()
                    || state.checkpoint.writes_blocked() { break; }
                adopt_orphans(&state, &renew_registry, &renew_pool).await;
                crate::ranked_presence::arm_unattended(&state).await;
            }
        });
        let bot_weak = Arc::downgrade(&state);
        let bot_registry = registry.clone();
        let bot_loop = tokio::spawn(async move {
            let mut timer = tokio::time::interval(Duration::from_millis(350));
            loop {
                timer.tick().await;
                let Some(practice) = bot_weak.upgrade() else { break; };
                if practice.checkpoint.writes_blocked() { break; }
                let jobs = {
                    let connected = practice.connections.lock().unwrap().keys().cloned().collect::<Vec<_>>();
                    let matches = practice.matches.lock().unwrap();
                    matches.iter().filter_map(|(sid, game)| {
                        let bot = game.practice_player.as_ref()?; if std::env::var("MEOW_LAB_HOTSEAT").as_deref()==Ok("1") { return None; }
                        bot_registry.token(sid)?;
                        if !game.players.iter().filter(|p| *p != bot).any(|p| connected.contains(p)) {
                            return None;
                        }
                        let (entity, action_type) = crate::trial_practice::choose(&game.state, bot)?;
                        Some((
                            sid.clone(),
                            game.state.tick,
                            Envelope {
                                sender_id: bot.clone(),
                                message: GameMessage::Action(crate::messages::Action { entity_id: entity, action_type }),
                            },
                        ))
                    }).collect::<Vec<_>>()
                };
                for (sid, tick, action) in jobs {
                    let fallback = match &action.message {
                        GameMessage::Action(a) => Some((action.sender_id.clone(), a.entity_id.clone())),
                        _ => None,
                    };
                    practice.process_action_at(action, &sid, Some(tick));
                    let stalled = practice.matches.lock().unwrap().get(&sid).is_some_and(|g| g.state.tick == tick);
                    if stalled {
                        if let Some((sender_id, entity_id)) = fallback {
                            practice.process_action_at(
                                Envelope {
                                    sender_id,
                                    message: GameMessage::Action(crate::messages::Action {
                                        entity_id,
                                        action_type: ActionType::EndTurn,
                                    }),
                                },
                                &sid,
                                Some(tick),
                            );
                        }
                    }
                }
            }
        });
        Ok(Self { state, registry, pool, renewal, bot_loop, recovery })
    }

    pub(crate) fn state(&self) -> &Arc<AppState> { &self.state }
    pub(crate) fn pool(&self) -> &sqlx::PgPool { &self.pool }
    #[cfg(test)]
    pub(crate) fn registry_has_token(&self, id: &str) -> bool { self.registry.token(id).is_some() }
    #[cfg(test)]
    pub(crate) fn registry_arc(&self) -> Arc<WriterRegistry> { self.registry.clone() }
    #[cfg(test)]
    pub(crate) async fn release_match(&self, id: &str) { self.registry.release_one(&self.pool, id).await; }
    #[cfg(test)]
    pub(crate) async fn run_renewal_and_adoption_once(&self) -> Result<Vec<String>, String> {
        let _coordination = self.recovery.lock().await;
        let lost = renew_or_stop(&self.state, &self.registry, &self.pool).await?;
        if !self.state.checkpoint.writes_blocked() {
            adopt_orphans(&self.state, &self.registry, &self.pool).await;
        }
        Ok(lost)
    }

    pub fn router(&self, sessions: crate::web_identity::SessionRegistry) -> axum::Router {
        crate::web_identity::scoped_router(
            self.state.clone(), sessions.with_writer(self.registry.clone(), self.pool.clone())
        )
    }

    async fn renew_once(&self) -> Result<Vec<String>, String> {
        let _coordination=self.recovery.lock().await;
        renew_or_stop(&self.state, &self.registry, &self.pool).await
    }

    pub async fn recover_match(&self,id:&str)->Result<bool,String>{
        let _recovery=self.recovery.lock().await;
        if self.state.checkpoint.writes_blocked(){return Err("Instance failed closed; restart required".into());}
        if self.state.matches.lock().unwrap().contains_key(id){return Ok(true);}
        if crate::lab::enabled()
            && tokio::time::timeout(DB_DEADLINE, crate::lab::recover_one(&self.pool, id))
                .await
                .map_err(|_| "Match recovery deadline exceeded".to_string())
                .and_then(|r| r)?
        {
            return Ok(false);
        }
        let result=tokio::time::timeout(DB_DEADLINE,async{
            if !self.registry.claim(&self.pool,id).await.map_err(|e|e.to_string())?{return Ok(false);}
            if crate::lab::enabled() && crate::lab::recover_one(&self.pool, id).await? {
                self.registry.release_one(&self.pool, id).await;
                return Ok(false);
            }
            let mut restored=crate::match_checkpoint::read_restored(&self.pool,&self.state,Some(id)).await?;
            let game=restored.remove(id).ok_or("Match is no longer active")?;
            self.registry.allow_players(&game.players);
            self.state.matches.lock().unwrap().insert(id.to_string(),game);
            Ok(true)
        }).await.map_err(|_|"Match recovery deadline exceeded".to_string()).and_then(|r|r);
        if result.is_err(){if let Some(lease)=self.registry.token(id){let _=tokio::time::timeout(DB_DEADLINE,sqlx::query("UPDATE meow_writer_leases SET expires_at=clock_timestamp() WHERE match_id=$1 AND owner=$2 AND token=$3").bind(&lease.match_id).bind(&lease.owner).bind(lease.token).execute(&self.pool)).await;self.registry.forget(id);}}
        result
    }

    pub async fn serve_until<F>(self,listener:tokio::net::TcpListener,sessions:crate::web_identity::SessionRegistry,shutdown:F)->Result<(),String>
    where F:std::future::Future<Output=()>+Send+'static {
        let state=self.state.clone();
        let mut router=self.router(sessions);
        if let Ok(directory)=std::env::var("MEOW_LOCAL_CLIENT_DIST"){
            router=attach_client(router,std::path::Path::new(&directory))?;
        }
        let result=axum::serve(listener,router).with_graceful_shutdown(async move{
            shutdown.await;
            // Stop upgraded sockets before waiting for HTTP graceful drain.
            stop_local(&state);
        }).await.map_err(|error|error.to_string());
        self.shutdown().await;
        result
    }

    pub async fn shutdown(mut self) {
        stop_local(&self.state);
        self.bot_loop.abort();
        let _ = (&mut self.bot_loop).await;
        self.renewal.abort();
        let _ = (&mut self.renewal).await;
        release_owned(&self.pool, &self.registry).await;
        self.pool.close().await;
    }
}

pub(crate) fn attach_client(router:axum::Router,directory:&std::path::Path)->Result<axum::Router,String>{
    fn reject_links(path:&std::path::Path)->Result<(),String>{
        let metadata=std::fs::symlink_metadata(path).map_err(|e|e.to_string())?;
        if metadata.file_type().is_symlink(){return Err("Client dist must not contain symbolic links".into());}
        if metadata.is_dir(){for entry in std::fs::read_dir(path).map_err(|e|e.to_string())?{reject_links(&entry.map_err(|e|e.to_string())?.path())?;}}
        Ok(())
    }
    reject_links(directory)?;
    let directory=directory.canonicalize().map_err(|e|e.to_string())?;
    let index=directory.join("index.html");let assets=directory.join("assets");
    if !index.is_file()||!assets.is_dir(){return Err("Client dist requires index.html and assets directory".into());}
    // Only build assets and index are served. No catch-all over project files.
    // Local ranked flow (private demo): the queue page is a build file too, served by name only (no catch-all).
    let queue_page=directory.join("ranked-queue.html");
    let router=if queue_page.is_file(){router.route_service("/ranked-queue.html",tower_http::services::ServeFile::new(queue_page))}else{router};
    Ok(router.route_service("/",tower_http::services::ServeFile::new(index))
        .nest_service("/assets",tower_http::services::ServeDir::new(assets)))
}

impl Drop for HostedService {
    fn drop(&mut self) {
        // Drop cannot await lease release. Expiry is the crash fallback.
        stop_local(&self.state);
        self.bot_loop.abort();
        self.renewal.abort();
    }
}

#[cfg(test)]
include!("experimental_hosted_service_tests.rs");
