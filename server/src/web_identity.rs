//! Server-owned identity boundary. Sessions are ephemeral test infrastructure,
//! not a production account system. A production verifier must supply the same
//! private principal type after validating the account and session.
use axum::{extract::{Request, State}, http::{header, StatusCode}, middleware::Next, response::{IntoResponse, Response}};
#[cfg(test)]
use std::time::Duration;
#[cfg(test)]
use std::collections::HashMap;
#[cfg(test)]
use std::sync::Mutex;
use std::{sync::Arc, time::Instant};

#[derive(Clone, Debug)]
pub(crate) struct VerifiedPlayer { id: String, expiry: Instant, revoked: Arc<std::sync::atomic::AtomicBool> }
impl VerifiedPlayer {
    /// The caller must already have authenticated the account in trusted server code.
    #[allow(dead_code)]
    pub(crate) fn from_verified_account(id:String,lifetime:std::time::Duration)->Result<Self,String>{
        if id.is_empty()||id.len()>256||id.chars().any(char::is_control)||lifetime.is_zero()||lifetime>std::time::Duration::from_secs(86400){return Err("Invalid verified session claims".into());}
        Ok(Self{id,expiry:Instant::now()+lifetime,revoked:Arc::new(false.into())})
    }
    pub(crate) fn from_verified_account_with_flag(id:String,lifetime:std::time::Duration,flag:Arc<std::sync::atomic::AtomicBool>)->Result<Self,String>{let mut principal=Self::from_verified_account(id,lifetime)?;principal.revoked=flag;Ok(principal)}
    pub(crate) fn revocation_watch(&self)->std::sync::Weak<std::sync::atomic::AtomicBool>{Arc::downgrade(&self.revoked)}
    pub(crate) fn id(&self) -> &str { &self.id }
    #[cfg(test)]
    fn test_player(id: &str, lifetime: Duration) -> Self { Self { id:id.into(), expiry:Instant::now()+lifetime, revoked:Arc::new(false.into()) } }
    pub(crate) fn is_active(&self) -> bool { self.expiry > Instant::now() && !self.revoked.load(std::sync::atomic::Ordering::Acquire) }
}

pub(crate) async fn wait_inactive(player: Option<VerifiedPlayer>) {
    let Some(player)=player else { std::future::pending::<()>().await; return; };
    loop {
        if !player.is_active() { return; }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

/// Ordinary builds accept principals only from a server-side verifier.
/// The implementation must validate the opaque session against its account store.
pub(crate) trait AccountSessionVerifier:Send+Sync {
    fn verify<'a>(&'a self,token:&'a str)->std::pin::Pin<Box<dyn std::future::Future<Output=Result<Option<VerifiedPlayer>,String>>+Send+'a>>;
}

#[derive(Clone)]
pub(crate) struct SessionRegistry {
    origin: String,
    #[cfg(any(test,feature="local-hosted"))] writer:Option<(Arc<crate::experimental_match_lease::WriterRegistry>,sqlx::PgPool)>,
    #[cfg(test)] sessions: Arc<Mutex<HashMap<String, VerifiedPlayer>>>,
    verifier:Option<Arc<dyn AccountSessionVerifier>>,
}
impl SessionRegistry {
    #[cfg(feature="local-hosted")]
    pub(crate) fn locked(origin:&str)->Self{Self{origin:origin.into(),#[cfg(test)]sessions:Default::default(),writer:None,verifier:None}}
    #[cfg(test)]
    pub(crate) fn test_registry(origin: &str) -> Self {
        Self { origin: origin.into(), sessions: Default::default(),writer:None,verifier:None }
    }
    /// Test code supplies the account binding, never a browser request.
    #[cfg(test)]
    pub(crate) fn issue_test_session(&self, player: &str, lifetime: Duration) -> String {
        let token = format!("{:032x}{:032x}", rand::random::<u128>(), rand::random::<u128>());
        self.sessions.lock().unwrap().insert(token.clone(), VerifiedPlayer::test_player(player, lifetime));
        token
    }
    #[cfg(test)]
    pub(crate) fn revoke(&self, token: &str) { if let Some(player)=self.sessions.lock().unwrap().remove(token) { player.revoked.store(true,std::sync::atomic::Ordering::Release); } }
    #[cfg(any(test,feature="local-hosted"))]pub(crate) fn with_writer(mut self,registry:Arc<crate::experimental_match_lease::WriterRegistry>,pool:sqlx::PgPool)->Self{self.writer=Some((registry,pool));self}
    #[allow(dead_code)]
    pub(crate) fn with_verifier(origin:&str,verifier:Arc<dyn AccountSessionVerifier>)->Self {
        Self{origin:origin.into(),#[cfg(test)]sessions:Default::default(),#[cfg(any(test,feature="local-hosted"))]writer:None,verifier:Some(verifier)}
    }
    async fn resolve_current(&self,cookie:Option<&str>)->Option<VerifiedPlayer>{
        if let Some(verifier)=&self.verifier{
            let mut tokens=cookie?.split(';').filter_map(|part|part.trim().strip_prefix("meow_session="));
            let token=tokens.next()?;
            if token.is_empty()||tokens.next().is_some(){return None;}
            let principal=tokio::time::timeout(std::time::Duration::from_secs(2),verifier.verify(token)).await.ok()?.ok()??;
            return principal.is_active().then_some(principal);
        }
        #[cfg(test)]{return self.resolve(cookie);}
        #[cfg(not(test))]{None}
    }
    #[cfg(test)]
    fn resolve(&self, cookie: Option<&str>) -> Option<VerifiedPlayer> {
        let mut tokens = cookie?.split(';').filter_map(|part| part.trim().strip_prefix("meow_session="));
        let token = tokens.next()?;
        if tokens.next().is_some() { return None; }
        let mut sessions = self.sessions.lock().unwrap();
        sessions.retain(|_, player| player.is_active());
        sessions.get(token).cloned()
    }
}

pub(crate) async fn require_session(State(sessions): State<SessionRegistry>, mut request: Request, next: Next) -> Response {
    // WebSocket Origin is checked even for GET: otherwise a hostile page can
    // drive a browser's authenticated socket through cross-site requests.
    if request.headers().get_all(header::COOKIE).iter().count()>1 {let mut response=StatusCode::UNAUTHORIZED.into_response();response.headers_mut().insert(header::CACHE_CONTROL,"no-store".parse().unwrap());return response;}
    if request.headers().get_all(header::ORIGIN).iter().count()>1 {return StatusCode::FORBIDDEN.into_response();}
    let is_socket = request.uri().path() == "/ws";
    let origin = request.headers().get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if (is_socket || request.method() != axum::http::Method::GET || request.headers().contains_key(header::ORIGIN)) && origin != Some(sessions.origin.as_str()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let cookie = request.headers().get(header::COOKIE).and_then(|v| v.to_str().ok());
    let Some(player) = sessions.resolve_current(cookie).await else { return StatusCode::UNAUTHORIZED.into_response(); };
    #[cfg(any(test,feature="local-hosted"))]if is_socket{if let Some((registry,pool))=&sessions.writer{
      let matches=tokio::time::timeout(std::time::Duration::from_secs(2),sqlx::query_scalar::<_,String>("SELECT DISTINCT m.id FROM lab_matches m JOIN lab_match_units u ON u.match_id=m.id WHERE m.state='active' AND u.player_id=$1").bind(player.id()).fetch_all(pool)).await;
      match matches{Ok(Ok(ids))=>{for id in ids{if tokio::time::timeout(std::time::Duration::from_secs(2),registry.route(pool,&id)).await.ok().and_then(Result::ok).flatten().is_none(){return StatusCode::SERVICE_UNAVAILABLE.into_response();}}},_=>return StatusCode::SERVICE_UNAVAILABLE.into_response()}
    }}
    request.extensions_mut().insert(player);
    let mut response = next.run(request).await;
    response.headers_mut().insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn opaque_sessions_resolve_to_server_account_only() {
        let r = SessionRegistry::test_registry("https://meow.example");
        let a = r.issue_test_session("alice", Duration::from_secs(60));
        let b = r.issue_test_session("bob", Duration::from_secs(60));
        assert_ne!(a,b);
        assert_eq!(r.resolve(Some(&format!("meow_session={a}"))).unwrap().id(), "alice");
        assert!(r.resolve(Some("meow_session=alice")).is_none());
        assert!(r.resolve(Some(&format!("meow_session={a}; meow_session={b}"))).is_none());
        r.revoke(&a);
        assert!(r.resolve(Some(&format!("meow_session={a}"))).is_none());
    }
    #[test] fn expired_session_has_no_principal() {
        let r=SessionRegistry::test_registry("https://meow.example");
        let token=r.issue_test_session("alice",Duration::ZERO);
        assert!(r.resolve(Some(&format!("meow_session={token}"))).is_none());
    }
}

/// This router intentionally has no public startup entry point. It is exercised
/// locally with test-issued sessions until a real account verifier is integrated.
#[allow(dead_code)]
pub(crate) fn scoped_router(state: Arc<crate::AppState>, sessions: SessionRegistry) -> axum::Router {
    use axum::{Extension, routing::get, Json};
    async fn me(Extension(player): Extension<VerifiedPlayer>) -> Json<serde_json::Value> {
        Json(serde_json::json!({"player_id":player.id()}))
    }
    async fn socket(
        ws: axum::extract::WebSocketUpgrade,
        State(state): State<Arc<crate::AppState>>,
        Extension(player): Extension<VerifiedPlayer>,
    ) -> Response {
        #[cfg(any(test,feature="local-hosted"))]
        if state.checkpoint.is_hosted_writer() {
            let (adm, _) = crate::existing_match_admission::inspect_with_reason(&state, &player).await;
            if matches!(
                adm,
                crate::existing_match_admission::Admission::OtherInstance
                    | crate::existing_match_admission::Admission::Unavailable
            ) {
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            }
        }
        ws.max_message_size(64 * 1024).max_frame_size(64 * 1024).on_upgrade(|socket| crate::handle_socket(socket, state, Some(player))).into_response()
    }
    async fn roster(State(state): State<Arc<crate::AppState>>, Extension(player): Extension<VerifiedPlayer>) -> Response {
        let Some(pool)=state.pool.as_ref() else { return StatusCode::SERVICE_UNAVAILABLE.into_response(); };
        match crate::lab::inspect(pool,player.id()).await {
            Ok(mut report)=>{
                #[cfg(any(test,feature="local-hosted"))]
                if state.checkpoint.is_hosted_writer() {
                    report["hosted_preparation"] = serde_json::Value::Bool(true);
                    if crate::lab_equipment::enabled() && (std::env::var("MEOW_LAB_PRACTICE_PLAYER").is_ok() || report.get("club").and_then(|c| c.get("competition")).is_some()) {
                        report["practice_available"] = serde_json::Value::Bool(true);
                    }
                }
                Json(report).into_response()
            }
            Err(_)=>StatusCode::SERVICE_UNAVAILABLE.into_response(),
        }
    }
    /// LOCAL LAB ONLY (MEOW_LAB_HOTSEAT=1): saved state of the rival club of the player's latest encounter, read-only.
    async fn rival_roster(State(state): State<Arc<crate::AppState>>, Extension(player): Extension<VerifiedPlayer>) -> Response {
        if std::env::var("MEOW_LAB_HOTSEAT").as_deref()!=Ok("1")||!crate::lab::enabled(){return StatusCode::NOT_FOUND.into_response();}
        let Some(pool)=state.pool.as_ref() else { return StatusCode::SERVICE_UNAVAILABLE.into_response(); };
        let other:Option<String>=sqlx::query_scalar("SELECT u.player_id FROM lab_match_units u WHERE u.match_id=(SELECT m.id FROM lab_matches m WHERE EXISTS(SELECT 1 FROM lab_match_units x WHERE x.match_id=m.id AND x.player_id=$1) ORDER BY m.created_at DESC LIMIT 1) AND u.player_id<>$1 LIMIT 1").bind(player.id()).fetch_optional(pool).await.unwrap_or(None);
        let Some(other)=other else { return StatusCode::NOT_FOUND.into_response(); };
        match crate::lab::inspect(pool,&other).await { Ok(r)=>Json(r).into_response(), Err(_)=>StatusCode::SERVICE_UNAVAILABLE.into_response() }
    }
    #[cfg(any(test,feature="local-hosted"))]
    async fn admission(State(state):State<Arc<crate::AppState>>,Extension(player):Extension<VerifiedPlayer>)->Response{
        let (result,reason)=crate::existing_match_admission::inspect_with_reason(&state,&player).await;
        let mut body=serde_json::to_value(&result).unwrap_or(serde_json::Value::Null);
        if let (Some(reason),Some(map))=(reason,body.as_object_mut()){map.insert("reason".into(),serde_json::to_value(reason).unwrap_or(serde_json::Value::Null));}
        Json(body).into_response()
    }
    /// Ends only the caller's own session: the cookie token (already verified by `require_session`, which also checked Origin for
    /// this POST) is digested and marked revoked; the cookie is cleared. Idempotent. Open sockets drop at the next session watch.
    #[cfg(any(test,feature="local-hosted"))]
    async fn logout(State(state):State<Arc<crate::AppState>>,headers:axum::http::HeaderMap)->Response{
        use sha2::{Digest,Sha256};
        let Some(pool)=state.pool.as_ref() else {return StatusCode::SERVICE_UNAVAILABLE.into_response();};
        let token=headers.get(header::COOKIE).and_then(|v|v.to_str().ok()).and_then(|c|c.split(';').filter_map(|p|p.trim().strip_prefix("meow_session=")).next()).unwrap_or("");
        if token.len()!=64||!token.bytes().all(|b|b.is_ascii_hexdigit()&&!b.is_ascii_uppercase()){return StatusCode::UNAUTHORIZED.into_response();}
        let digest=Sha256::digest(token.as_bytes()).to_vec();
        match sqlx::query("UPDATE meow_private_sessions SET revoked_at=clock_timestamp() WHERE token_digest=$1 AND revoked_at IS NULL").bind(digest).execute(pool).await{
            Ok(_)=>{let mut r=StatusCode::NO_CONTENT.into_response();r.headers_mut().insert(header::SET_COOKIE,"meow_session=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Strict".parse().unwrap());r}
            Err(_)=>StatusCode::SERVICE_UNAVAILABLE.into_response(),
        }
    }
    /// Read-only rating display for the authenticated player only (the key is the verified id, never a request value).
    #[cfg(any(test,feature="local-hosted"))]
    async fn my_rating(State(state):State<Arc<crate::AppState>>,Extension(player):Extension<VerifiedPlayer>)->Response{
        let unavailable=|reason:&str|Json(serde_json::json!({"state":"unavailable","reason":reason})).into_response();
        let Some(pool)=state.pool.as_ref() else {return unavailable("no_database");};
        let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d|d.as_secs() as i64).unwrap_or(0);
        match crate::rating_store::read_display(pool,player.id(),now,&crate::rating::RatingConfig::default()).await{
            Ok(d)=>{let mut j=crate::rating_store::display_json(&d);
                if let Ok(si)=crate::rating_store::season_info(pool,player.id(),now,&crate::season::SeasonConfig::default(),&crate::rating::RatingConfig::default()).await{j["season"]=si;}
                Json(j).into_response()},
            Err(_)=>unavailable("rating_unavailable"),
        }
    }
    /// Read-only: the general per-user ranking (approved model 29 Nov). Built behind the client flag, no deploy yet.
    /// D1/D2 are env flips (D4: reversible config, no code): MEOW_RANKING_SHOW_NUMBER=0 hides the numeric rating,
    /// MEOW_RANKING_SHOW_DECAY=0 keeps a player's absence private. Any verified player may read it (private pilot).
    async fn ranking_general(State(state):State<Arc<crate::AppState>>,Extension(player):Extension<VerifiedPlayer>)->Response{
        let unavailable=|reason:&str|Json(serde_json::json!({"state":"unavailable","reason":reason})).into_response();
        let Some(pool)=state.pool.as_ref() else {return unavailable("no_database");};
        let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d|d.as_secs() as i64).unwrap_or(0);
        let show_number=std::env::var("MEOW_RANKING_SHOW_NUMBER").map(|v|v!="0").unwrap_or(true);
        let show_decay=std::env::var("MEOW_RANKING_SHOW_DECAY").map(|v|v!="0").unwrap_or(true);
        match crate::rating_store::list_displays(pool,now,&crate::rating::RatingConfig::default()).await{
            Ok(list)=>{
                let entries:Vec<serde_json::Value>=list.iter().enumerate().map(|(i,(u,d))|{
                    let mut e=serde_json::json!({"position":i+1,"player":u,"band":match d.band{crate::rating::Band::A=>"A",crate::rating::Band::B=>"B"},"provisional":d.provisional_note.is_some(),"you":u==player.id()});
                    if show_number{e["rating"]=serde_json::json!(d.rating);}
                    if show_decay{e["decayed_points"]=serde_json::json!(d.decayed_points);e["days_absent"]=serde_json::json!(d.days_absent);}
                    e
                }).collect();
                Json(serde_json::json!({"state":"ok","show":{"number":show_number,"decay":show_decay},"entries":entries})).into_response()},
            Err(_)=>unavailable("ranking_unavailable"),
        }
    }
    /// Read-only: the latest annulled ranked encounter of this player in the last 24 h (provisional window), so whoever returns late is told.
    /// The reason is kept apart: our own restart is not an abandonment.
    async fn my_last_voided(State(state):State<Arc<crate::AppState>>,Extension(player):Extension<VerifiedPlayer>)->Response{
        let none=||Json(serde_json::json!({"state":"none"})).into_response();
        let Some(pool)=state.pool.as_ref() else {return Json(serde_json::json!({"state":"unavailable","reason":"no_database"})).into_response();};
        let row:Result<Option<String>,_>=sqlx::query_scalar("SELECT m.outcome->>'reason' FROM lab_matches m JOIN lab_match_units u ON u.match_id=m.id WHERE u.player_id=$1 AND m.state='voided' AND (to_jsonb(m)->>'voided_at')::timestamptz > now()-interval '24 hours' ORDER BY (to_jsonb(m)->>'voided_at')::timestamptz DESC LIMIT 1").bind(player.id()).fetch_optional(pool).await;
        match row{Ok(Some(reason))=>Json(serde_json::json!({"state":"voided","reason":reason})).into_response(),Ok(None)=>none(),Err(_)=>Json(serde_json::json!({"state":"unavailable","reason":"voided_lookup_failed"})).into_response()}
    }
    #[cfg(any(test,feature="local-hosted"))]
    fn now_secs()->i64{std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d|d.as_secs() as i64).unwrap_or(0)}
    #[cfg(any(test,feature="local-hosted"))]
    fn queue_svc()->&'static crate::queue_service::QueueService{static Q:std::sync::OnceLock<crate::queue_service::QueueService>=std::sync::OnceLock::new();Q.get_or_init(||{let mut c=crate::rating_queue::QueueConfig::default();if let Some(v)=std::env::var("MEOW_QUEUE_MAX_WAIT_SECS").ok().and_then(|v|v.parse().ok()){c.max_wait_secs=v;}crate::queue_service::QueueService::with_cfg(c)})}
    /// Presence + status in one call (each poll is a heartbeat). Simulation only: never starts a match.
    #[cfg(any(test,feature="local-hosted"))]
    async fn queue_status(State(state):State<Arc<crate::AppState>>,Extension(player):Extension<VerifiedPlayer>)->Response{
        let mut view=queue_svc().poll(player.id(),now_secs());
        // A started encounter that is no longer active (finished, surrendered, annulled) must not stay as "started" in the queue.
        if let (crate::queue_service::View::MatchStarted{match_id},Some(pool))=(&view,state.pool.as_ref()){
            let active:Option<String>=sqlx::query_scalar("SELECT state FROM lab_matches WHERE id=$1").bind(match_id).fetch_optional(pool).await.ok().flatten();
            if matches!(active.as_deref(),Some(s) if s!="active"){queue_svc().match_ended(match_id);view=queue_svc().poll(player.id(),now_secs());}
        }
        Json(serde_json::to_value(view).unwrap_or_default()).into_response()
    }
    #[cfg(any(test,feature="local-hosted"))]
    async fn queue_join(State(state):State<Arc<crate::AppState>>,Extension(player):Extension<VerifiedPlayer>,headers:axum::http::HeaderMap)->Response{
        if let Err(r)=precheck_mutation(&state,&player,&headers){return r;}
        let Some(pool)=state.pool.as_ref() else {return Json(serde_json::json!({"state":"unavailable","reason":"no_database"})).into_response();};
        let now=now_secs();
        let Ok(d)=crate::rating_store::read_display(pool,player.id(),now,&crate::rating::RatingConfig::default()).await else {return Json(serde_json::json!({"state":"unavailable","reason":"rating_unavailable"})).into_response();};
        queue_svc().join(player.id(),d.rating as f64,now);
        Json(serde_json::to_value(queue_svc().poll(player.id(),now)).unwrap_or_default()).into_response()
    }
    /// Lock in a squad while paired. When both sides are ready, exactly one caller creates the ranked encounter (start_ranked_pair).
    #[cfg(any(test,feature="local-hosted"))]
    async fn queue_ready(State(state):State<Arc<crate::AppState>>,Extension(player):Extension<VerifiedPlayer>,headers:axum::http::HeaderMap,body:axum::body::Bytes)->Response{
        if let Err(r)=precheck_mutation(&state,&player,&headers){return r;}
        #[derive(serde::Deserialize)]#[serde(deny_unknown_fields)]
        struct ReadyInput{choices:Vec<crate::preparation::TrialChoice>}
        let Ok(input)=serde_json::from_slice::<ReadyInput>(&body) else {return (StatusCode::BAD_REQUEST,Json(serde_json::json!({"error":"Invalid payload","code":"InvalidPayload"}))).into_response();};
        if input.choices.is_empty()||input.choices.len()>3{return (StatusCode::BAD_REQUEST,Json(serde_json::json!({"error":"Elegí de uno a tres individuos","code":"InvalidSquadSize"}))).into_response();}
        let now=now_secs();let q=queue_svc();
        if !q.set_ready(player.id(),input.choices,now){return (StatusCode::CONFLICT,Json(serde_json::json!({"error":"No hay rival reservado","code":"NotPaired"}))).into_response();}
        if let Some(claim)=q.claim_start(player.id()){
            use crate::hosted_encounter::StartOutcome;
            let r=crate::hosted_encounter::start_ranked_pair(&state,&claim.initiator,None,claim.initiator_choices.clone(),&claim.request_id,&claim.rival,claim.rival_choices.clone(),false).await;
            match r{
                StartOutcome::Created{match_id,..}|StartOutcome::IdempotentReady{match_id,..}=>q.finish_start(&claim,Ok(match_id)),
                other=>{q.finish_start(&claim,Err(format!("{:?}",serde_json::to_value(&other).unwrap_or_default())));return (StatusCode::CONFLICT,Json(serde_json::json!({"state":"start_failed","detail":other}))).into_response();}
            }
        }
        Json(serde_json::to_value(q.poll(player.id(),now)).unwrap_or_default()).into_response()
    }
    #[cfg(any(test,feature="local-hosted"))]
    async fn queue_leave(State(state):State<Arc<crate::AppState>>,Extension(player):Extension<VerifiedPlayer>,headers:axum::http::HeaderMap)->Response{
        if let Err(r)=precheck_mutation(&state,&player,&headers){return r;}
        queue_svc().leave(player.id());Json(serde_json::json!({"state":"not_queued"})).into_response()
    }
    #[cfg(any(test,feature="local-hosted"))]
    fn is_json_content_type(headers: &axum::http::HeaderMap) -> bool {
        headers.get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.split(';').next().unwrap_or("").trim().eq_ignore_ascii_case("application/json"))
    }
    #[cfg(any(test,feature="local-hosted"))]
    fn precheck_mutation(state: &crate::AppState, player: &VerifiedPlayer, headers: &axum::http::HeaderMap) -> Result<(), Response> {
        if !is_json_content_type(headers) {
            return Err((StatusCode::UNSUPPORTED_MEDIA_TYPE, Json(serde_json::json!({"error":"Content-Type application/json required","code":"UnsupportedMediaType"}))).into_response());
        }
        if !player.is_active() || state.checkpoint.writes_blocked() {
            return Err((StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({"error":"Service unavailable","code":"ServiceUnavailable"}))).into_response());
        }
        Ok(())
    }
    #[cfg(any(test,feature="local-hosted"))]
    async fn equip_action(
        State(state): State<Arc<crate::AppState>>,
        Extension(player): Extension<VerifiedPlayer>,
        headers: axum::http::HeaderMap,
        body: axum::body::Bytes,
    ) -> Response {
        if let Err(resp) = precheck_mutation(&state, &player, &headers) { return resp; }
        let Some(pool) = state.pool.as_ref() else { return StatusCode::SERVICE_UNAVAILABLE.into_response(); };
        if !crate::lab_equipment::enabled() {
            return (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({"error":"Equipment laboratory disabled","code":"EquipmentDisabled"}))).into_response();
        }
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct EquipInput { entity_id: i32, chip_id: Option<String>, ability: Option<crate::skills::SkillType> }
        let Ok(input) = serde_json::from_slice::<EquipInput>(&body) else {
            return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error":"Invalid equipment request payload","code":"InvalidPayload"}))).into_response();
        };
        if let Err(err) = crate::lab_equipment::edit(pool, player.id(), input.entity_id, input.chip_id.as_deref(), input.ability).await {
            return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": err, "code": "EquipmentRejected"}))).into_response();
        }
        roster(State(state), Extension(player)).await
    }
    #[cfg(any(test,feature="local-hosted"))]
    async fn club_action_route(
        State(state): State<Arc<crate::AppState>>,
        Extension(player): Extension<VerifiedPlayer>,
        headers: axum::http::HeaderMap,
        body: axum::body::Bytes,
    ) -> Response {
        if let Err(resp) = precheck_mutation(&state, &player, &headers) { return resp; }
        let Some(pool) = state.pool.as_ref() else { return StatusCode::SERVICE_UNAVAILABLE.into_response(); };
        if !crate::lab_equipment::enabled() {
            return (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({"error":"Club management disabled","code":"EquipmentDisabled"}))).into_response();
        }
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct ClubActionInput {
            expected_day: i32,
            action: String,
            first: Option<i32>,
            second: Option<i32>,
            ability: Option<crate::skills::SkillType>,
            #[serde(default)]
            deployment_order: Option<Vec<i32>>,
        }
        let Ok(input) = serde_json::from_slice::<ClubActionInput>(&body) else {
            return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error":"Invalid club action payload","code":"InvalidPayload"}))).into_response();
        };
        if let Err(err) = crate::club::act_with_deployment(
            pool,
            player.id(),
            &input.action,
            input.first,
            input.second,
            input.ability,
            input.expected_day,
            input.deployment_order.as_deref(),
        ).await {
            return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": err, "code": "ClubActionRejected"}))).into_response();
        }
        roster(State(state), Extension(player)).await
    }
    #[cfg(any(test,feature="local-hosted"))]
    async fn save_lineup_route(
        State(state): State<Arc<crate::AppState>>,
        Extension(player): Extension<VerifiedPlayer>,
        headers: axum::http::HeaderMap,
        body: axum::body::Bytes,
    ) -> Response {
        if let Err(resp) = precheck_mutation(&state, &player, &headers) { return resp; }
        let Some(pool) = state.pool.as_ref() else { return StatusCode::SERVICE_UNAVAILABLE.into_response(); };
        if !crate::lab_equipment::enabled() {
            return (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({"error":"Lineup saving disabled","code":"EquipmentDisabled"}))).into_response();
        }
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct SaveLineupInput { expected_day: i32, choices: Vec<crate::preparation::TrialChoice> }
        let Ok(input) = serde_json::from_slice::<SaveLineupInput>(&body) else {
            return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error":"Invalid lineup payload","code":"InvalidPayload"}))).into_response();
        };
        if let Err(err) = crate::club::save_lineup(pool, player.id(), input.choices, input.expected_day).await {
            return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": err, "code": "LineupRejected"}))).into_response();
        }
        roster(State(state), Extension(player)).await
    }
    #[cfg(any(test,feature="local-hosted"))]
    async fn start_practice_route(
        State(state): State<Arc<crate::AppState>>,
        Extension(player): Extension<VerifiedPlayer>,
        headers: axum::http::HeaderMap,
        body: axum::body::Bytes,
    ) -> Response {
        if let Err(resp) = precheck_mutation(&state, &player, &headers) { return resp; }
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct StartPracticeInput {
            #[serde(default)]
            expected_day: Option<i32>,
            choices: Vec<crate::preparation::TrialChoice>,
            request_id: String,
            #[serde(default)]
            free_practice: bool,
        }
        let Ok(input) = serde_json::from_slice::<StartPracticeInput>(&body) else {
            return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error":"Invalid encounter request payload","code":"InvalidPayload"}))).into_response();
        };
        use crate::hosted_encounter::StartOutcome;
        let started = if input.free_practice { crate::hosted_encounter::start_free_practice(&state, player.id(), input.expected_day, input.choices, &input.request_id).await } else { crate::hosted_encounter::start_practice(&state, player.id(), input.expected_day, input.choices, &input.request_id).await };
        match started {
            o @ StartOutcome::Created { .. } => (StatusCode::CREATED, Json(o)).into_response(),
            o @ StartOutcome::IdempotentReady { .. } => (StatusCode::OK, Json(o)).into_response(),
            o @ StartOutcome::OtherInstance { .. } => (StatusCode::CONFLICT, Json(o)).into_response(),
            o @ StartOutcome::Conflict { .. } => (StatusCode::CONFLICT, Json(o)).into_response(),
            o @ StartOutcome::Invalid { .. } => (StatusCode::BAD_REQUEST, Json(o)).into_response(),
            o @ StartOutcome::Unavailable { .. } => (StatusCode::SERVICE_UNAVAILABLE, Json(o)).into_response(),
        }
    }
    let router=axum::Router::new().route("/me", get(me)).route("/me/roster",get(roster)).route("/me/lab/rival-roster",get(rival_roster)).route("/ws", get(socket))
        .with_state(state.clone());
    #[cfg(any(test,feature="local-hosted"))]
    let router=router
        .route("/me/match",get(admission))
        .route("/me/rating",get(my_rating))
        .route("/ranking/general",get(ranking_general))
        .route("/session/logout",axum::routing::post(logout))
        .route("/me/last-voided",get(my_last_voided))
        .route("/me/queue",get(queue_status).post(queue_join).delete(queue_leave))
        .route("/me/queue/ready",axum::routing::post(queue_ready))
        .route("/me/equipment",axum::routing::post(equip_action))
        .route("/me/club/action",axum::routing::post(club_action_route))
        .route("/me/lineup",axum::routing::post(save_lineup_route))
        .route("/me/encounters/practice",axum::routing::post(start_practice_route))
        .with_state(state);
    router.layer(axum::middleware::from_fn_with_state(sessions, require_session))
}
#[cfg(test)]
mod integration_tests {
    use super::*;
    use axum::http::Request as HttpRequest;
    use futures_util::{SinkExt, StreamExt};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio_tungstenite::{connect_async, tungstenite::{client::IntoClientRequest, Message}};
    use crate::messages::{Envelope, GameMessage};

    fn state() -> Arc<crate::AppState> {
        Arc::new(crate::AppState {
            connections: Mutex::new(HashMap::new()), tx:tokio::sync::broadcast::channel(100).0,
            matches:Mutex::new(HashMap::new()),bot_matches:Mutex::new(HashMap::new()),
            matchmaker:Mutex::new(crate::Matchmaker{enrolling:Default::default(),queue:Default::default(),loadouts:Default::default(),orders:Default::default(),saved_choices:Default::default()}),pool:None,
            #[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::memory_fixture(),
        })
    }
    async fn http(addr:std::net::SocketAddr,path:&str,cookie:Option<&str>)->String {
        let mut stream=tokio::net::TcpStream::connect(addr).await.unwrap();
        let cookie=cookie.map(|s|format!("Cookie: {s}\r\n")).unwrap_or_default();
        stream.write_all(format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\n{cookie}Connection: close\r\n\r\n").as_bytes()).await.unwrap();
        let mut data=Vec::new();stream.read_to_end(&mut data).await.unwrap();String::from_utf8(data).unwrap()
    }
    fn request(addr:std::net::SocketAddr,origin:&str,token:&str)->HttpRequest<()> {
        let mut req=format!("ws://{addr}/ws").into_client_request().unwrap();
        req.headers_mut().insert("Origin",origin.parse().unwrap());
        req.headers_mut().insert("Cookie",format!("meow_session={token}").parse().unwrap());req
    }
    #[tokio::test]
    async fn idle_socket_closes_when_session_expires() {
        let sessions=SessionRegistry::test_registry("https://meow.example");
        let token=sessions.issue_test_session("alice",Duration::from_millis(200));
        let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let addr=listener.local_addr().unwrap();
        let app=scoped_router(state(),sessions);let server=tokio::spawn(async move{axum::serve(listener,app).await.unwrap()});
        let(mut socket,_)=connect_async(request(addr,"https://meow.example",&token)).await.unwrap();
        let closed=tokio::time::timeout(Duration::from_secs(2),socket.next()).await;
        assert!(closed.is_ok(),"idle expired socket stayed open");server.abort();
    }
    #[tokio::test]
    async fn identity_http_and_websocket_cannot_select_another_account() {
        let sessions=SessionRegistry::test_registry("https://meow.example");
        let a=sessions.issue_test_session("alice",Duration::from_secs(60));
        let b=sessions.issue_test_session("bob",Duration::from_secs(60));
        let state=state();let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let addr=listener.local_addr().unwrap();
        let app=scoped_router(state.clone(),sessions.clone());let server=tokio::spawn(async move{axum::serve(listener,app).await.unwrap()});
        assert!(http(addr,"/me",None).await.starts_with("HTTP/1.1 401"));
        assert!(http(addr,"/me",Some("meow_session=alice")).await.starts_with("HTTP/1.1 401"));
        let own=http(addr,"/me?player_id=bob",Some(&format!("meow_session={a}"))).await;
        assert!(own.contains("\"player_id\":\"alice\""));assert!(!own.contains("\"player_id\":\"bob\""));
        assert!(http(addr,"/lab/roster/bob",Some(&format!("meow_session={a}"))).await.starts_with("HTTP/1.1 404"));
        assert!(connect_async(request(addr,"https://hostile.example",&a)).await.is_err());
        assert!(connect_async(request(addr,"https://meow.example","alice")).await.is_err());
        let(mut socket,_)=connect_async(request(addr,"https://meow.example",&a)).await.unwrap();
        let(mut bob,_)=connect_async(request(addr,"https://meow.example",&b)).await.unwrap();
        // A first-frame impersonation cannot bind this authenticated socket.
        let forged=Envelope{sender_id:"bob".into(),message:GameMessage::MatchmakingJoin{mode:"season".into(),tier:None,loadout:None,order:None}};
        socket.send(Message::Text(serde_json::to_string(&forged).unwrap())).await.unwrap();
        let own_join=Envelope{sender_id:"alice".into(),..forged};
        socket.send(Message::Text(serde_json::to_string(&own_join).unwrap())).await.unwrap();
        for _ in 0..100 {if state.matchmaker.lock().unwrap().queue.len()==1{break}tokio::time::sleep(Duration::from_millis(5)).await;}
        assert_eq!(state.matchmaker.lock().unwrap().queue.iter().cloned().collect::<Vec<_>>(),vec!["alice"]);
        let _=state.tx.send(Envelope{sender_id:"alice".into(),message:GameMessage::LabReport(serde_json::json!({"owner":"alice"}))});
        let text=tokio::time::timeout(Duration::from_secs(1),socket.next()).await.unwrap().unwrap().unwrap().into_text().unwrap();
        assert!(text.contains("alice"));assert!(tokio::time::timeout(Duration::from_millis(100),bob.next()).await.is_err());
        sessions.revoke(&a);
        assert!(http(addr,"/me",Some(&format!("meow_session={a}"))).await.starts_with("HTTP/1.1 401"));
        socket.send(Message::Text(serde_json::to_string(&own_join).unwrap())).await.unwrap();
        let _=tokio::time::timeout(Duration::from_secs(1),socket.next()).await.unwrap();
        bob.close(None).await.unwrap();server.abort();
    }
    /// Local route walkthrough: identity -> rating key -> read-only display. 401 anon, no_database, then (isolated PG) unrated, decayed, per-user isolation, no writes.
    #[tokio::test]
    async fn me_rating_without_database_is_401_anon_and_a_fixed_reason() {
        let state=state();
        let sessions=SessionRegistry::test_registry("https://meow.example");
        let a=sessions.issue_test_session("rating_demo_a",Duration::from_secs(60));
        let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let addr=listener.local_addr().unwrap();
        let app=scoped_router(state,sessions);let server=tokio::spawn(async move{axum::serve(listener,app).await.unwrap()});
        let body=|raw:&str|serde_json::from_str::<serde_json::Value>(raw.split_once("\r\n\r\n").unwrap().1.trim()).unwrap_or(serde_json::Value::Null);
        assert!(http(addr,"/me/rating",None).await.starts_with("HTTP/1.1 401"));
        let v=body(&http(addr,"/me/rating",Some(&format!("meow_session={a}"))).await);
        assert_eq!((v["state"].as_str(),v["reason"].as_str()),(Some("unavailable"),Some("no_database")));
        server.abort();
    }
    #[tokio::test]
    #[ignore="isolated PostgreSQL fixture (DATABASE_URL)"]
    async fn me_rating_reads_only_the_session_players_row_and_writes_nothing() {
        use crate::rating_store::*;use crate::rating::StoredRating;
        let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();migrate(&pool).await.unwrap();
        let (ua,ub)=(format!("rating_demo_a_{}",std::process::id()),format!("rating_demo_b_{}",std::process::id()));
        let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        let init=|v:f64,days:i64|PersistedRating{stored:StoredRating{visible:v,rd:50.0,last_valid_match_utc:now-days*86_400},sigma:0.06};
        apply(&pool,&ua,"seed",&init(1500.0,60),|c|c.clone()).await.unwrap(); // A: 60 days absent
        apply(&pool,&ub,"seed",&init(1800.0,0),|c|c.clone()).await.unwrap();   // B: different rating, active
        let mut st=state();Arc::get_mut(&mut st).unwrap().pool=Some(pool.clone());
        let sessions=SessionRegistry::test_registry("https://meow.example");
        let (ta,tn)=(sessions.issue_test_session(&ua,Duration::from_secs(60)),sessions.issue_test_session("never_rated_user",Duration::from_secs(60)));
        let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let addr=listener.local_addr().unwrap();
        let app=scoped_router(st,sessions);let server=tokio::spawn(async move{axum::serve(listener,app).await.unwrap()});
        let body=|raw:&str|serde_json::from_str::<serde_json::Value>(raw.split_once("\r\n\r\n").unwrap().1.trim()).unwrap();
        let before_a=load_versioned(&pool,&ua).await.unwrap();
        let va=body(&http(addr,"/me/rating",Some(&format!("meow_session={ta}"))).await);
        assert_eq!((va["rating"].as_i64(),va["decayed_points"].as_i64(),va["days_absent"].as_i64()),(Some(1410),Some(90),Some(60)),"{va}");
        let vn=body(&http(addr,"/me/rating",Some(&format!("meow_session={tn}"))).await);
        assert_eq!((vn["rating"].as_i64(),vn["decayed_points"].as_i64()),(Some(1500),Some(0)));assert!(vn["provisional_note"].is_string());
        assert_eq!(load_versioned(&pool,&ua).await.unwrap(),before_a,"GET wrote nothing");
        assert!(load_versioned(&pool,"never_rated_user").await.unwrap().is_none(),"reading never creates a row");
        assert_ne!(va["rating"],body(&http(addr,"/me/rating",Some(&format!("meow_session={ta}"))).await)["rating"].as_i64().map(|_|serde_json::json!(1800)).unwrap_or_default(),"A never sees B's 1800");
        for u in [&ua,&ub]{sqlx::query("DELETE FROM rating_applied_matches WHERE user_id=$1").bind(u).execute(&pool).await.unwrap();sqlx::query("DELETE FROM user_ratings WHERE user_id=$1").bind(u).execute(&pool).await.unwrap();}
        server.abort();
    }
    /// Local demo server for screenshots (ignored): two seeded players, sessions written to MEOW_DEMO_OUT, static client from MEOW_DEMO_DIST.
    #[tokio::test]
    #[ignore="manual local demo server (DATABASE_URL, MEOW_DEMO_OUT, MEOW_DEMO_DIST)"]
    async fn local_demo_server_two_identities() {
        use crate::rating_store::*;use crate::rating::StoredRating;
        let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();migrate(&pool).await.unwrap();
        let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        let seed=|v:f64,days:i64|PersistedRating{stored:StoredRating{visible:v,rd:50.0,last_valid_match_utc:now-days*86_400},sigma:0.06};
        for (u,v,d) in [("demo_alba",1520.0,0),("demo_bruno",1560.0,0),("demo_carla",1900.0,0),("demo_dani",1480.0,60)]{let _=apply(&pool,u,&format!("demo-seed-{now}"),&seed(v,d),|c|c.clone()).await;}
        let mut st=state();Arc::get_mut(&mut st).unwrap().pool=Some(pool);
        let sessions=SessionRegistry::test_registry("http://127.0.0.1:18080");
        let toks:Vec<(String,String)>=["demo_alba","demo_bruno","demo_carla","demo_dani"].iter().map(|u|(u.to_string(),sessions.issue_test_session(u,Duration::from_secs(900)))).collect();
        std::fs::write(std::env::var("MEOW_DEMO_OUT").unwrap(),serde_json::to_string(&toks).unwrap()).unwrap();
        let dist=std::env::var("MEOW_DEMO_DIST").unwrap();
        async fn file(axum::Extension(dist):axum::Extension<String>,uri:axum::http::Uri)->Response{
            let name=uri.path().trim_start_matches('/').to_string();let name=if name.is_empty(){"index.html".to_string()}else{name};
            if name.contains("..")||name.contains('\\'){return StatusCode::BAD_REQUEST.into_response();}
            let ct=if name.ends_with(".html"){"text/html"}else if name.ends_with(".js"){"text/javascript"}else if name.ends_with(".css"){"text/css"}else{"application/octet-stream"};
            match std::fs::read(format!("{dist}/{name}")){Ok(b)=>([(header::CONTENT_TYPE,ct)],b).into_response(),Err(_)=>StatusCode::NOT_FOUND.into_response()}
        }
        let app=scoped_router(st,sessions);
        let stat=axum::Router::new().fallback(file).layer(axum::Extension(dist));
        let app=app.merge(stat);
        let listener=tokio::net::TcpListener::bind("127.0.0.1:18080").await.unwrap();
        let secs:u64=std::env::var("MEOW_DEMO_SECS").ok().and_then(|v|v.parse().ok()).unwrap_or(300);
        let _=tokio::time::timeout(Duration::from_secs(secs),axum::serve(listener,app)).await;
    }
    /// Real HTTP over a local socket: /me/match answers 401 without a session, and a fixed reason code when unavailable.
    #[tokio::test]
    async fn me_match_http_reports_reason_codes_and_401() {
        let state=state();
        let sessions=SessionRegistry::test_registry("https://meow.example");
        let a=sessions.issue_test_session("equipment_demo_a",Duration::from_secs(60));
        let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let addr=listener.local_addr().unwrap();
        let app=scoped_router(state.clone(),sessions);let server=tokio::spawn(async move{axum::serve(listener,app).await.unwrap()});
        let body=|raw:&str|serde_json::from_str::<serde_json::Value>(raw.split_once("\r\n\r\n").unwrap().1.trim()).unwrap_or(serde_json::Value::Null);
        let anon=http(addr,"/me/match",None).await;assert!(anon.starts_with("HTTP/1.1 401"),"no session must be 401: {}",&anon[..40.min(anon.len())]);
        let cookie=format!("meow_session={a}");
        let first=http(addr,"/me/match",Some(&cookie)).await;assert!(first.starts_with("HTTP/1.1 200"));let v=body(&first);assert_eq!(v["state"],"unavailable");assert_eq!(v["reason"],"no_database");assert_eq!(v.as_object().unwrap().len(),2,"only state and a fixed reason code");
        state.checkpoint.block_writes();
        let second=body(&http(addr,"/me/match",Some(&cookie)).await);assert_eq!(second["state"],"unavailable");assert_eq!(second["reason"],"writes_blocked");
        server.abort();println!("HTTP PASS: 401 without session, no_database, writes_blocked");
    }
    #[tokio::test]
    #[ignore="isolated PostgreSQL fixture"]
    async fn scoped_roster_and_mutation_are_bound_to_session_account() {
        let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();
        crate::club::migrate(&pool).await.unwrap();
        let mut state=state();Arc::get_mut(&mut state).unwrap().pool=Some(pool.clone());
        let sessions=SessionRegistry::test_registry("https://meow.example");
        let a=sessions.issue_test_session("equipment_demo_a",Duration::from_secs(60));
        let b=sessions.issue_test_session("equipment_demo_b",Duration::from_secs(60));
        let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let addr=listener.local_addr().unwrap();
        let app=scoped_router(state.clone(),sessions);let server=tokio::spawn(async move{axum::serve(listener,app).await.unwrap()});
        let report_a=http(addr,"/me/roster?player=equipment_demo_b",Some(&format!("meow_session={a}"))).await;
        let report_b=http(addr,"/me/roster",Some(&format!("meow_session={b}"))).await;
        let parse=|raw:&str|serde_json::from_str::<serde_json::Value>(raw.split_once("\r\n\r\n").unwrap().1).unwrap();
        let ra=parse(&report_a);let rb=parse(&report_b);
        assert_eq!(ra["player"],"equipment_demo_a");assert_eq!(rb["player"],"equipment_demo_b");
        let ids_a=ra["units"].as_array().unwrap().iter().map(|u|u["id"].as_i64().unwrap()).collect::<Vec<_>>();
        let ids_b=rb["units"].as_array().unwrap().iter().map(|u|u["id"].as_i64().unwrap()).collect::<Vec<_>>();
        assert!(!ids_a.is_empty()&&!ids_b.is_empty());assert!(ids_a.iter().all(|id|!ids_b.contains(id)));
        let(mut socket,_)=connect_async(request(addr,"https://meow.example",&a)).await.unwrap();
        let attack=Envelope{sender_id:"equipment_demo_a".into(),message:GameMessage::LabEquip{entity_id:ids_b[0] as i32,chip_id:Some("equipment_demo_b_filo_1".into()),ability:Some(crate::skills::SkillType::FiloEstocada)}};
        socket.send(Message::Text(serde_json::to_string(&attack).unwrap())).await.unwrap();
        let message=tokio::time::timeout(Duration::from_secs(2),socket.next()).await.unwrap().unwrap().unwrap().into_text().unwrap();
        let rejection:Envelope=serde_json::from_str(&message).unwrap();
        match rejection.message {GameMessage::LabReport(report)=>{assert!(report["equipment_error"].is_string());assert_eq!(report["player"],"equipment_demo_a");},_=>panic!("expected owner-scoped rejection")}
        let assignments:i64=sqlx::query_scalar("SELECT count(*) FROM lab_chip_assignments WHERE entity_id=$1").bind(ids_b[0] as i32).fetch_one(&pool).await.unwrap();
        assert_eq!(assignments,0);
        let own=Envelope{sender_id:"equipment_demo_a".into(),message:GameMessage::LabEquip{entity_id:ids_a[0] as i32,chip_id:Some("equipment_demo_a_filo_1".into()),ability:Some(crate::skills::SkillType::FiloEstocada)}};
        socket.send(Message::Text(serde_json::to_string(&own).unwrap())).await.unwrap();
        let message=tokio::time::timeout(Duration::from_secs(2),socket.next()).await.unwrap().unwrap().unwrap().into_text().unwrap();
        let accepted:Envelope=serde_json::from_str(&message).unwrap();match accepted.message{GameMessage::LabReport(report)=>assert!(report.get("equipment_error").is_none()),_=>panic!("expected owner report")}
        assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM lab_chip_assignments WHERE entity_id=$1").bind(ids_a[0] as i32).fetch_one(&pool).await.unwrap(),1);
        assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM lab_chip_assignments WHERE entity_id=$1").bind(ids_b[0] as i32).fetch_one(&pool).await.unwrap(),0);
        socket.close(None).await.unwrap();server.abort();pool.close().await;
        println!("SCOPED DB: cookie principal, independent rosters, ignored target query, rejected foreign equipment with no write, accepted owner equipment PASS");
    }

    #[cfg(feature="durable-matches")]
    #[tokio::test]
    #[ignore="isolated PostgreSQL fixture"]
    async fn scoped_match_checkpoint_survives_new_application_and_reattaches_owner() {
        let url=std::env::var("DATABASE_URL").unwrap();let pool=sqlx::PgPool::connect(&url).await.unwrap();
        crate::match_checkpoint::migrate(&pool).await.unwrap();crate::club::migrate(&pool).await.unwrap();
        let mut app=state();{let app=Arc::get_mut(&mut app).unwrap();app.pool=Some(pool.clone());app.checkpoint=crate::match_checkpoint::CheckpointStore::database(url.clone());}
        let players=["equipment_demo_a","equipment_demo_b"];let mut choices=Vec::new();
        for player in players {
            let id:i32=sqlx::query_scalar("SELECT entity_id FROM lab_owned_units WHERE player_id=$1 ORDER BY entity_id DESC LIMIT 1").bind(player).fetch_one(&pool).await.unwrap();
            let chip=format!("{player}_filo_spare");crate::lab_equipment::edit(&pool,player,id,Some(&chip),Some(crate::skills::SkillType::FiloEstocada)).await.unwrap();
            choices.push(vec![crate::preparation::TrialChoice{individual_id:id.to_string(),ability:crate::skills::SkillType::FiloEstocada}]);
        }
        crate::lab::join_selected(&app,players[0],choices[0].clone()).await.unwrap();crate::lab::join_selected(&app,players[1],choices[1].clone()).await.unwrap();
        let(sid,entity)={let games=app.matches.lock().unwrap();let(sid,g)=games.iter().next().unwrap();(sid.clone(),g.state.current_turn.clone())};
        app.process_action(Envelope{sender_id:players[0].into(),message:GameMessage::Action(crate::messages::Action{entity_id:entity,action_type:crate::messages::ActionType::EndTurn})},&sid);
        let entity=app.matches.lock().unwrap()[&sid].state.current_turn.clone();
        let command=Envelope{sender_id:players[1].into(),message:GameMessage::Action(crate::messages::Action{entity_id:entity,action_type:crate::messages::ActionType::Move{x:8,y:7}})};
        app.process_action_at(command.clone(),&sid,Some(1));
        assert_eq!(app.matches.lock().unwrap()[&sid].state.tick,2);
        let after_once=serde_json::to_value(&app.matches.lock().unwrap()[&sid]).unwrap();
        app.process_action_at(command.clone(),&sid,Some(1));
        assert_eq!(serde_json::to_value(&app.matches.lock().unwrap()[&sid]).unwrap(),after_once,"duplicate command changed state");
        let saved=serde_json::to_value(&*app.matches.lock().unwrap()).unwrap();
        drop(app);
        let mut recovered=state();{let app=Arc::get_mut(&mut recovered).unwrap();app.pool=Some(pool.clone());app.checkpoint=crate::match_checkpoint::CheckpointStore::database(url);}
        assert_eq!(crate::match_checkpoint::restore(&pool,&recovered).await.unwrap(),1);assert_eq!(serde_json::to_value(&*recovered.matches.lock().unwrap()).unwrap(),saved);
        recovered.process_action_at(command,&sid,Some(1));
        assert_eq!(serde_json::to_value(&*recovered.matches.lock().unwrap()).unwrap(),saved,"retry after restart changed confirmed state");
        let sessions=SessionRegistry::test_registry("https://meow.example");let token=sessions.issue_test_session(players[0],Duration::from_secs(60));
        let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let addr=listener.local_addr().unwrap();let app=scoped_router(recovered.clone(),sessions);let server=tokio::spawn(async move{axum::serve(listener,app).await.unwrap()});
        let(mut socket,_)=connect_async(request(addr,"https://meow.example",&token)).await.unwrap();socket.send(Message::Text(serde_json::to_string(&Envelope{sender_id:players[0].into(),message:GameMessage::LabInspect}).unwrap())).await.unwrap();
        let mut saw_state=false;for _ in 0..2{let text=tokio::time::timeout(Duration::from_secs(2),socket.next()).await.unwrap().unwrap().unwrap().into_text().unwrap();let e:Envelope=serde_json::from_str(&text).unwrap();if let GameMessage::GameState(s)=e.message{assert_eq!(s.tick,2);saw_state=true;}}
        assert!(saw_state,"authenticated owner did not receive recovered match");assert_eq!(recovered.matches.lock().unwrap().len(),1);
        let action=crate::messages::Action{entity_id:choices[0][0].individual_id.clone(),action_type:crate::messages::ActionType::EndTurn};
        for (message,code) in [
            (GameMessage::Action(action.clone()),"SequencedActionRequired"),
            (GameMessage::TurnAction{match_id:"another-match".into(),expected_tick:2,action:action.clone()},"WrongMatch"),
            (GameMessage::TurnAction{match_id:sid.clone(),expected_tick:1,action},"StaleTick")
        ] {
            socket.send(Message::Text(serde_json::to_string(&Envelope{sender_id:players[0].into(),message}).unwrap())).await.unwrap();
            let text=tokio::time::timeout(Duration::from_secs(2),socket.next()).await.unwrap().unwrap().unwrap().into_text().unwrap();
            let e:Envelope=serde_json::from_str(&text).unwrap();assert!(matches!(e.message,GameMessage::ActionRejected{code:ref actual,..} if actual==code));
        }
        assert_eq!(serde_json::to_value(&*recovered.matches.lock().unwrap()).unwrap(),saved);
        socket.close(None).await.unwrap();server.abort();
        sqlx::query("INSERT INTO lab_matches(id,state)VALUES('missing-checkpoint-negative','active')").execute(&pool).await.unwrap();
        let empty=state();assert!(crate::match_checkpoint::restore(&pool,&empty).await.is_err());
        assert!(empty.matches.lock().unwrap().is_empty(),"failed restore partially published valid matches");
        println!("SCOPED RECOVERY: initial checkpoint, authoritative turns persisted, stale duplicate rejected before/after new application exact restoration, authenticated non-practice match reattachment without reenrollment; missing checkpoint fails atomically PASS");pool.close().await;
    }

    #[cfg(feature="durable-matches")]
    #[tokio::test]
    #[ignore="isolated process-kill PostgreSQL fixture"]
    async fn process_kill_recovery_fixture() {
        let phase=std::env::var("MEOW_KILL_TEST_PHASE").expect("explicit kill-test phase");
        let marker=std::env::var("MEOW_KILL_TEST_MARKER").unwrap();
        let url=std::env::var("DATABASE_URL").unwrap();let pool=sqlx::PgPool::connect(&url).await.unwrap();
        crate::match_checkpoint::migrate(&pool).await.unwrap();crate::club::migrate(&pool).await.unwrap();
        let mut app=state();{let app=Arc::get_mut(&mut app).unwrap();app.pool=Some(pool.clone());app.checkpoint=crate::match_checkpoint::CheckpointStore::database(url);}
        if phase=="before-kill" {
            let players=["equipment_demo_a","equipment_demo_b"];
            for player in players {
                let id:i32=sqlx::query_scalar("SELECT entity_id FROM lab_owned_units WHERE player_id=$1 ORDER BY entity_id LIMIT 1").bind(player).fetch_one(&pool).await.unwrap();
                crate::lab_equipment::edit(&pool,player,id,Some(&format!("{player}_filo_1")),Some(crate::skills::SkillType::FiloEstocada)).await.unwrap();
                crate::lab::join_selected(&app,player,vec![crate::preparation::TrialChoice{individual_id:id.to_string(),ability:crate::skills::SkillType::FiloEstocada}]).await.unwrap();
            }
            let(sid,entity)={let games=app.matches.lock().unwrap();let(sid,g)=games.iter().next().unwrap();(sid.clone(),g.state.current_turn.clone())};
            app.process_action_at(Envelope{sender_id:players[0].into(),message:GameMessage::Action(crate::messages::Action{entity_id:entity,action_type:crate::messages::ActionType::EndTurn})},&sid,Some(0));
            assert_eq!(app.matches.lock().unwrap()[&sid].state.tick,1);
            std::fs::write(&marker,serde_json::to_vec(&*app.matches.lock().unwrap()).unwrap()).unwrap();
            std::future::pending::<()>().await;
        } else {
            assert_eq!(phase,"after-kill");
            let before:serde_json::Value=serde_json::from_slice(&std::fs::read(marker).unwrap()).unwrap();
            assert_eq!(crate::match_checkpoint::restore(&pool,&app).await.unwrap(),1);
            assert_eq!(serde_json::to_value(&*app.matches.lock().unwrap()).unwrap(),before);
            let sessions=SessionRegistry::test_registry("https://meow.example");let token=sessions.issue_test_session("equipment_demo_a",Duration::from_secs(30));
            let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let addr=listener.local_addr().unwrap();let router=scoped_router(app.clone(),sessions);
            let server=tokio::spawn(async move{axum::serve(listener,router).await.unwrap()});
            let(mut socket,_)=connect_async(request(addr,"https://meow.example",&token)).await.unwrap();
            socket.send(Message::Text(serde_json::to_string(&Envelope{sender_id:"equipment_demo_a".into(),message:GameMessage::LabInspect}).unwrap())).await.unwrap();
            let mut tick=None;for _ in 0..2{let text=tokio::time::timeout(Duration::from_secs(2),socket.next()).await.unwrap().unwrap().unwrap().into_text().unwrap();if let GameMessage::GameState(state)=serde_json::from_str::<Envelope>(&text).unwrap().message{tick=Some(state.tick)}}
            assert_eq!(tick,Some(1));
            let active:i64=sqlx::query_scalar("SELECT count(*) FROM lab_matches WHERE state='active'").fetch_one(&pool).await.unwrap();assert_eq!(active,1);
            let dead:i64=sqlx::query_scalar("SELECT count(*) FROM lab_owned_units WHERE life_state='dead'").fetch_one(&pool).await.unwrap();assert_eq!(dead,0);
            socket.close(None).await.unwrap();server.abort();pool.close().await;
            println!("PROCESS KILL PASS: SIGKILL after committed turn; fresh OS process restores exact match and authenticated owner; one active match and no invented casualties");
        }
    }


    #[tokio::test]
    async fn own_duplicate_headers_and_cross_origin_read_are_denied(){
      let sessions=SessionRegistry::test_registry("https://meow.example");let token=sessions.issue_test_session("alice",Duration::from_secs(30));let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let addr=listener.local_addr().unwrap();let router=scoped_router(state(),sessions);let server=tokio::spawn(async move{axum::serve(listener,router).await.unwrap()});
      for(path,extra,expected)in[("/me",format!("Cookie: meow_session={token}\r\nCookie: meow_session=other\r\n"),"401"),("/me",format!("Cookie: meow_session={token}\r\nOrigin: https://hostile.invalid\r\n"),"403"),("/ws",format!("Cookie: meow_session={token}\r\nOrigin: https://meow.example\r\nOrigin: https://hostile.invalid\r\n"),"403")]{let mut stream=tokio::net::TcpStream::connect(addr).await.unwrap();stream.write_all(format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\n{extra}Connection: close\r\n\r\n").as_bytes()).await.unwrap();let mut bytes=Vec::new();stream.read_to_end(&mut bytes).await.unwrap();assert!(String::from_utf8(bytes).unwrap().starts_with(&format!("HTTP/1.1 {expected}")));}
      assert!(http(addr,"/me",Some(&format!("meow_session={token}"))).await.starts_with("HTTP/1.1 200"));server.abort();
    }

    #[tokio::test]
    async fn own_terminal_event_clears_socket_scope(){
      let sessions=SessionRegistry::test_registry("https://meow.example");let token=sessions.issue_test_session("alice",Duration::from_secs(30));let app=state();let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let addr=listener.local_addr().unwrap();let router=scoped_router(app.clone(),sessions);let server=tokio::spawn(async move{axum::serve(listener,router).await.unwrap()});let(mut ws,_)=connect_async(request(addr,"https://meow.example",&token)).await.unwrap();
      app.tx.send(Envelope{sender_id:"alice".into(),message:GameMessage::MatchFound{session_id:"scope-fixture".into(),opponent_name:"bob".into()}}).unwrap();assert!(matches!(serde_json::from_str::<Envelope>(&ws.next().await.unwrap().unwrap().into_text().unwrap()).unwrap().message,GameMessage::MatchFound{..}));
      app.tx.send(Envelope{sender_id:"scope-fixture".into(),message:GameMessage::GameOver{winner_id:"alice".into(),score:0,surrender:None}}).unwrap();assert!(matches!(serde_json::from_str::<Envelope>(&ws.next().await.unwrap().unwrap().into_text().unwrap()).unwrap().message,GameMessage::GameOver{..}));
      app.tx.send(Envelope{sender_id:"scope-fixture".into(),message:GameMessage::MatchDraw{score:0}}).unwrap();assert!(tokio::time::timeout(Duration::from_millis(100),ws.next()).await.is_err());server.abort();
    }



}

#[cfg(test)]mod verifier_contract_tests{
use super::*;
struct Verifier{principal:VerifiedPlayer}
impl AccountSessionVerifier for Verifier{fn verify<'a>(&'a self,token:&'a str)->std::pin::Pin<Box<dyn std::future::Future<Output=Result<Option<VerifiedPlayer>,String>>+Send+'a>>{Box::pin(async move{if token=="opaque-valid"{Ok(Some(self.principal.clone()))}else if token=="upstream-error"{Err("backend unavailable".into())}else{Ok(None)}})}}
#[tokio::test]async fn verifier_required_and_failclosed(){let principal=VerifiedPlayer::test_player("verified-account",Duration::from_secs(20));let registry=SessionRegistry::with_verifier("https://meow.example",Arc::new(Verifier{principal:principal.clone()}));assert_eq!(registry.resolve_current(Some("meow_session=opaque-valid")).await.unwrap().id(),"verified-account");for cookie in ["meow_session=verified-account","meow_session=upstream-error","meow_session=opaque-valid; meow_session=other","meow_session="]{assert!(registry.resolve_current(Some(cookie)).await.is_none());}principal.revoked.store(true,std::sync::atomic::Ordering::Release);assert!(registry.resolve_current(Some("meow_session=opaque-valid")).await.is_none());}
}

#[cfg(test)]
mod hosted_http_preparation_tests {
    use super::*;
    use crate::experimental_hosted_service::HostedService;
    use futures_util::{SinkExt, StreamExt};
    use crate::{Envelope, GameMessage};
    use tokio_tungstenite::{connect_async, tungstenite::{client::IntoClientRequest, Message}};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    async fn http(addr:std::net::SocketAddr,path:&str,cookie:Option<&str>)->String {
        let mut stream=tokio::net::TcpStream::connect(addr).await.unwrap();
        let cookie=cookie.map(|s|format!("Cookie: {s}\r\n")).unwrap_or_default();
        stream.write_all(format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\n{cookie}Connection: close\r\n\r\n").as_bytes()).await.unwrap();
        let mut data=Vec::new();stream.read_to_end(&mut data).await.unwrap();String::from_utf8(data).unwrap()
    }

    /// Ranked human path over real HTTP on an isolated PG: two identities join the queue, get paired, lock squads, and the
    /// encounter is created exactly once by one of the two calls; both see match_started; a second ready is refused.
    #[tokio::test]
    #[ignore="isolated PostgreSQL fixture"]
    async fn http_ranked_queue_two_identities_pair_ready_and_start_once() {
        std::env::set_var("MEOW_RANKED_DISCONNECT_WINDOW_MS", "1500");
        std::env::set_var("MEOW_LAB", "1");
        std::env::set_var("MEOW_LAB_EQUIPMENT", "1");
        let url = std::env::var("DATABASE_URL").unwrap();
        let pool = sqlx::PgPool::connect(&url).await.unwrap();
        for stmt in [
            include_str!("../migrations/20240312_init.sql"),
            include_str!("../migrations/20240322_rankings.sql"),
            include_str!("../migrations/20240325_teams_rosters.sql"),
            include_str!("../lab_schema.sql"),
            include_str!("../lab_equipment_schema.sql"),
        ] {
            let _ = sqlx::raw_sql(stmt).execute(&pool).await;
        }
        crate::match_checkpoint::migrate(&pool).await.unwrap();
        crate::club::migrate(&pool).await.unwrap();
        crate::experimental_match_lease::migrate(&pool).await.unwrap();
        crate::hosted_encounter::migrate(&pool).await.unwrap();
        crate::pg_session_verifier::migrate(&pool).await.unwrap();
        crate::rating_store::migrate(&pool).await.unwrap();
        let pfx = format!("http_rq_{}", rand::random::<u32>());
        let (alice, bob) = (format!("{pfx}_alice"), format!("{pfx}_bob"));
        let mut unit = std::collections::HashMap::new();
        for p in [&alice, &bob] {
            sqlx::query("INSERT INTO lab_players(id) VALUES($1)").bind(p).execute(&pool).await.unwrap();
            let id: i32 = sqlx::query_scalar("INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen) VALUES('triangle',100,10,20,30) RETURNING id").fetch_one(&pool).await.unwrap();
            sqlx::query("INSERT INTO lab_owned_units(entity_id,player_id) VALUES($1,$2)").bind(id).bind(p).execute(&pool).await.unwrap();
            let chip = format!("{p}_c_{id}");
            sqlx::query("INSERT INTO lab_class_chips(id,player_id,class) VALUES($1,$2,'triangle')").bind(&chip).bind(p).execute(&pool).await.unwrap();
            sqlx::query("INSERT INTO lab_chip_assignments(chip_id,entity_id,ability) VALUES($1,$2,'FiloEstocada')").bind(&chip).bind(id).execute(&pool).await.unwrap();
            crate::club::ensure(&pool, p).await.unwrap();
            unit.insert(p.clone(), id);
        }
        sqlx::query("INSERT INTO meow_private_accounts(account_id,owner_id) VALUES($1,$2),($3,$4)")
            .bind(format!("acc_{alice}")).bind(&alice).bind(format!("acc_{bob}")).bind(&bob).execute(&pool).await.unwrap();
        let service = HostedService::restore(url.clone()).await.unwrap();
        let sessions = SessionRegistry::test_registry("https://meow.example");
        let ca = format!("meow_session={}", sessions.issue_test_session(&alice, Duration::from_secs(120)));
        let cb = format!("meow_session={}", sessions.issue_test_session(&bob, Duration::from_secs(120)));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        let router = service.router(sessions.clone());
        let srv = tokio::spawn(async move { axum::serve(l, router).await.unwrap(); });
        let js = |b: &str| serde_json::from_str::<serde_json::Value>(b.trim()).unwrap_or(serde_json::Value::Null);
        let ok = Some("https://meow.example"); let j = Some("application/json");
        let (s1, b1) = post_http(addr, "/me/queue", ok, Some(&ca), j, "").await; assert_eq!(s1, 200, "{b1}");
        let (s2, _) = post_http(addr, "/me/queue", ok, Some(&cb), j, "").await; assert_eq!(s2, 200);
        let st = js(http(addr, "/me/queue", Some(&ca)).await.split_once("\r\n\r\n").unwrap().1);
        assert_eq!(st["state"], "pair_found", "{st}");
        let squad = |p: &String| format!("{{\"choices\":[{{\"individual_id\":\"{}\",\"ability\":\"FiloEstocada\"}}]}}", unit[p]);
        // not paired / bad payload are refused
        let (sx, _) = post_http(addr, "/me/queue/ready", ok, Some(&ca), j, "{\"choices\":[]}").await; assert_eq!(sx, 400);
        let n0: i64 = sqlx::query_scalar("SELECT count(*) FROM lab_matches WHERE ranked").fetch_one(&pool).await.unwrap();
        let (sa, ba) = post_http(addr, "/me/queue/ready", ok, Some(&ca), j, &squad(&alice)).await; assert_eq!(sa, 200, "{ba}");
        assert_eq!(js(&ba)["you_ready"], true);
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM lab_matches WHERE ranked").fetch_one(&pool).await.unwrap();
        assert_eq!(n, n0, "one side ready must not start anything");
        let (sb, bb) = post_http(addr, "/me/queue/ready", ok, Some(&cb), j, &squad(&bob)).await; assert_eq!(sb, 200, "{bb}");
        assert_eq!(js(&bb)["state"], "match_started", "{bb}");
        let mid = js(&bb)["match_id"].as_str().unwrap().to_string();
        let sa2 = js(http(addr, "/me/queue", Some(&ca)).await.split_once("\r\n\r\n").unwrap().1);
        assert_eq!((sa2["state"].as_str(), sa2["match_id"].as_str()), (Some("match_started"), Some(mid.as_str())), "alice sees the same match");
        let rows: Vec<(String, bool)> = sqlx::query_as("SELECT m.id, m.ranked FROM lab_matches m JOIN lab_match_units u ON u.match_id=m.id WHERE u.player_id IN ($1,$2) GROUP BY m.id, m.ranked").bind(&alice).bind(&bob).fetch_all(&pool).await.unwrap();
        assert_eq!(rows, vec![(mid.clone(), true)], "exactly one ranked encounter for the pair");
        let sides: i64 = sqlx::query_scalar("SELECT count(DISTINCT player_id) FROM lab_match_units WHERE match_id=$1").bind(&mid).fetch_one(&pool).await.unwrap();
        assert_eq!(sides, 2);
        let (sr, _) = post_http(addr, "/me/queue/ready", ok, Some(&ca), j, &squad(&alice)).await;
        assert_eq!(sr, 409, "a started pair cannot start again");
        // Two real sockets, one per human, play the same encounter. No bot acts; only the turn owner can act.
        let ws = |cookie: &str| { let mut r = format!("ws://{addr}/ws").into_client_request().unwrap(); r.headers_mut().insert("Origin", "https://meow.example".parse().unwrap()); r.headers_mut().insert("Cookie", cookie.parse().unwrap()); r };
        let (mut wa, _) = connect_async(ws(&ca)).await.unwrap();
        let (mut wb, _) = connect_async(ws(&cb)).await.unwrap();
        async fn next_state_after(w: &mut (impl StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin), min_tick: i64) -> crate::skills::GameState {
            for _ in 0..12 {
                let t = tokio::time::timeout(Duration::from_secs(3), w.next()).await.expect("ws timeout").unwrap().unwrap().into_text().unwrap();
                let e: Envelope = serde_json::from_str(&t).unwrap();
                if let GameMessage::GameState(g) = e.message { if g.tick as i64 >= min_tick { return g; } }
            }
            panic!("no GameState")
        }
        for (w, who) in [(&mut wa, &alice), (&mut wb, &bob)] {
            w.send(Message::Text(serde_json::to_string(&Envelope { sender_id: who.clone(), message: GameMessage::LabInspect }).unwrap())).await.unwrap();
        }
        let ga = next_state_after(&mut wa, 0).await; let gb = next_state_after(&mut wb, 0).await;
        assert_eq!((ga.tick, ga.current_team_id.clone()), (gb.tick, gb.current_team_id.clone()), "both humans see the same state");
        let owner = ga.teams.iter().find(|t| t.id == ga.current_team_id).unwrap().player_id.clone();
        let other = if owner == alice { bob.clone() } else { alice.clone() };
        let act = |who: &String, tick: u64, ent: &String| Envelope { sender_id: who.clone(), message: GameMessage::TurnAction { match_id: mid.clone(), expected_tick: tick, action: crate::messages::Action { entity_id: ent.clone(), action_type: crate::messages::ActionType::EndTurn } } };
        // the player who does not own the turn is rejected
        {
            let w = if other == alice { &mut wa } else { &mut wb };
            w.send(Message::Text(serde_json::to_string(&act(&other, ga.tick, &ga.current_turn)).unwrap())).await.unwrap();
            tokio::time::sleep(Duration::from_millis(600)).await;
            let live = service.state().matches.lock().unwrap()[&mid].state.clone();
            assert_eq!((live.tick, live.current_team_id.clone()), (ga.tick, ga.current_team_id.clone()), "a non-owner action must change nothing");
        }
        // the owner acts: state advances for both sockets
        {
            let w = if owner == alice { &mut wa } else { &mut wb };
            w.send(Message::Text(serde_json::to_string(&act(&owner, ga.tick, &ga.current_turn)).unwrap())).await.unwrap();
        }
        let na = next_state_after(&mut wa, ga.tick as i64 + 1).await;
        let nb = next_state_after(&mut wb, ga.tick as i64 + 1).await;
        assert!(na.tick > ga.tick && na.tick == nb.tick, "both sockets see the advance");
        assert_ne!(na.current_team_id, ga.current_team_id, "the turn passed to the other human");
        tokio::time::sleep(Duration::from_millis(1800)).await;
        let live = service.state().matches.lock().unwrap()[&mid].state.tick;
        assert_eq!(live, na.tick, "no bot moved on its own");
        // and now the other human acts
        {
            let w = if other == alice { &mut wa } else { &mut wb };
            w.send(Message::Text(serde_json::to_string(&act(&other, na.tick, &na.current_turn)).unwrap())).await.unwrap();
        }
        let (n2a, n2b) = (next_state_after(&mut wa, na.tick as i64 + 1).await, next_state_after(&mut wb, na.tick as i64 + 1).await);
        assert!(n2a.tick > na.tick && n2a.tick == n2b.tick);
        // Disconnect: bob's socket drops. The encounter freezes (alice's action is rejected), and nothing is lost.
        let _ = wb.close(None).await; drop(wb);
        tokio::time::sleep(Duration::from_millis(400)).await;
        let turn_now = |svc: &HostedService| { let m = svc.state().matches.lock().unwrap(); let g = &m[&mid].state; (g.tick, g.current_turn.clone(), g.teams.iter().find(|t| t.id == g.current_team_id).unwrap().player_id.clone()) };
        let (t0, ent0, owner0) = turn_now(&service);
        assert_eq!(owner0, alice, "alice is to move");
        wa.send(Message::Text(serde_json::to_string(&act(&alice, t0 as u64, &ent0)).unwrap())).await.unwrap();
        let mut rejected = false;
        for _ in 0..6 { let t = tokio::time::timeout(Duration::from_secs(2), wa.next()).await.unwrap().unwrap().unwrap().into_text().unwrap(); if let GameMessage::ActionRejected { code, .. } = serde_json::from_str::<Envelope>(&t).unwrap().message { assert_eq!(code, "OpponentDisconnected"); rejected = true; break; } }
        assert!(rejected, "frozen while the rival is away");
        assert_eq!(turn_now(&service).0, t0, "frozen: state unchanged");
        // Reconnect inside the window resumes the same encounter.
        let (mut wb2, _) = connect_async(ws(&cb)).await.unwrap();
        wb2.send(Message::Text(serde_json::to_string(&Envelope { sender_id: bob.clone(), message: GameMessage::LabInspect }).unwrap())).await.unwrap();
        let rb2 = next_state_after(&mut wb2, 0).await;
        assert_eq!(rb2.tick, t0, "bob is back in the same encounter, same state");
        wa.send(Message::Text(serde_json::to_string(&act(&alice, t0 as u64, &ent0)).unwrap())).await.unwrap();
        let after = next_state_after(&mut wb2, t0 as i64 + 1).await;
        assert!(after.tick > t0, "play resumed after reconnection");
        // Abandonment: bob drops again and stays away past the window: he surrenders, rating settles once, the match ends.
        let _ = wb2.close(None).await; drop(wb2);
        let mut ended = false;
        for _ in 0..40 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let st: String = sqlx::query_scalar("SELECT state FROM lab_matches WHERE id=$1").bind(&mid).fetch_one(&pool).await.unwrap();
            if st != "active" { ended = true; break; }
        }
        assert!(ended, "the absent human's surrender must end the encounter after the window");
        let ra = crate::rating_store::load_versioned(&pool, &alice).await.unwrap().expect("alice rated");
        let rb = crate::rating_store::load_versioned(&pool, &bob).await.unwrap().expect("bob rated");
        assert_eq!((ra.version, rb.version), (1, 1), "rating applied exactly once");
        assert!(ra.rating.stored.visible > rb.rating.stored.visible, "the one who stayed wins");
        let locks: i64 = sqlx::query_scalar("SELECT count(*) FROM lab_unit_locks WHERE match_id=$1").bind(&mid).fetch_one(&pool).await.unwrap();
        assert_eq!(locks, 0, "units are released");
        // the finished encounter no longer shows as "started" in the queue, for either player
        for c in [&ca,&cb]{let v=js(http(addr,"/me/queue",Some(c)).await.split_once("\r\n\r\n").unwrap().1);assert_ne!(v["state"],"match_started","queue forgets a finished encounter: {v}");}
        // /me/last-voided: 401 anon, none after a normal (surrender) result, voided with reason after an annulment, isolated per user
        assert!(http(addr,"/me/last-voided",None).await.starts_with("HTTP/1.1 401"));
        let lv=|c:&String|{let c=c.clone();async move{js(http(addr,"/me/last-voided",Some(&c)).await.split_once("\r\n\r\n").unwrap().1)}};
        assert_eq!(lv(&ca).await["state"],"none");
        sqlx::query("UPDATE lab_matches SET state='voided',outcome='{\"voided\":true,\"reason\":\"server_restart_nobody_returned\"}'::jsonb,voided_at=now() WHERE id=$1").bind(&mid).execute(&pool).await.unwrap();
        let v=lv(&ca).await; assert_eq!((v["state"].as_str(),v["reason"].as_str()),(Some("voided"),Some("server_restart_nobody_returned")));
        assert_eq!(lv(&cb).await["state"],"voided");
        sqlx::query("UPDATE lab_matches SET voided_at=now()-interval '25 hours' WHERE id=$1").bind(&mid).execute(&pool).await.unwrap();
        assert_eq!(lv(&ca).await["state"],"none","older than the (provisional) 24 h window");
        srv.abort();
        let _ = service.shutdown().await;
    }
    /// Manual local demo (ignored): hosted service + two seeded identities with saved lineups, static client from MEOW_DEMO_DIST,
    /// tokens written to MEOW_DEMO_OUT. Port 18081. Local only.
    #[tokio::test]
    #[ignore="manual local demo server (DATABASE_URL, MEOW_DEMO_OUT, MEOW_DEMO_DIST)"]
    async fn local_ranked_demo_server() {
        std::env::set_var("MEOW_LAB", "1");
        std::env::set_var("MEOW_LAB_EQUIPMENT", "1");
        let url = std::env::var("DATABASE_URL").unwrap();
        let pool = sqlx::PgPool::connect(&url).await.unwrap();
        for stmt in [include_str!("../migrations/20240312_init.sql"), include_str!("../migrations/20240322_rankings.sql"), include_str!("../migrations/20240325_teams_rosters.sql"), include_str!("../lab_schema.sql"), include_str!("../lab_equipment_schema.sql")] { let _ = sqlx::raw_sql(stmt).execute(&pool).await; }
        crate::match_checkpoint::migrate(&pool).await.unwrap(); crate::club::migrate(&pool).await.unwrap(); crate::experimental_match_lease::migrate(&pool).await.unwrap();
        crate::hosted_encounter::migrate(&pool).await.unwrap(); crate::pg_session_verifier::migrate(&pool).await.unwrap(); crate::rating_store::migrate(&pool).await.unwrap();
        let names = ["demo_alba", "demo_bruno"];
        for p in names.into_iter().filter(|_| std::env::var("MEOW_DEMO_RESTART").is_err()) {
            // Real onboarding path: the operator provisioning function instead of any seeding.
            if std::env::var("MEOW_DEMO_PROVISIONED").is_ok() { crate::provisioning::provision_player(&pool, &format!("acc_{p}"), p).await.unwrap(); continue; }
            sqlx::query("INSERT INTO lab_players(id) VALUES($1) ON CONFLICT DO NOTHING").bind(p).execute(&pool).await.unwrap();
            let unseeded = std::env::var("MEOW_DEMO_UNSEEDED").is_ok();
            let id: i32 = sqlx::query_scalar("INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen) VALUES('triangle',100,10,20,30) RETURNING id").fetch_one(&pool).await.unwrap();
            sqlx::query("INSERT INTO lab_owned_units(entity_id,player_id) VALUES($1,$2)").bind(id).bind(p).execute(&pool).await.unwrap();
            let chip = format!("{p}_c_{id}");
            sqlx::query("INSERT INTO lab_class_chips(id,player_id,class) VALUES($1,$2,'triangle')").bind(&chip).bind(p).execute(&pool).await.unwrap();
            if !unseeded { sqlx::query("INSERT INTO lab_chip_assignments(chip_id,entity_id,ability) VALUES($1,$2,'FiloEstocada')").bind(&chip).bind(id).execute(&pool).await.unwrap(); }
            if unseeded { let id2: i32 = sqlx::query_scalar("INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen) VALUES('triangle',100,12,18,30) RETURNING id").fetch_one(&pool).await.unwrap(); sqlx::query("INSERT INTO lab_owned_units(entity_id,player_id) VALUES($1,$2)").bind(id2).bind(p).execute(&pool).await.unwrap(); }
            crate::club::ensure(&pool, p).await.unwrap();
            if !unseeded { crate::club::save_lineup(&pool, p, vec![crate::preparation::TrialChoice { individual_id: id.to_string(), ability: crate::skills::SkillType::FiloEstocada }], 0).await.unwrap(); }
            sqlx::query("INSERT INTO meow_private_accounts(account_id,owner_id) VALUES($1,$2) ON CONFLICT DO NOTHING").bind(format!("acc_{p}")).bind(p).execute(&pool).await.unwrap();
        }
        let service = HostedService::restore(url.clone()).await.unwrap();
        let sessions = SessionRegistry::test_registry("http://127.0.0.1:18081");
        let toks: Vec<(String, String)> = names.iter().map(|u| (u.to_string(), sessions.issue_test_session(u, Duration::from_secs(1200)))).collect();
        std::fs::write(std::env::var("MEOW_DEMO_OUT").unwrap(), serde_json::to_string(&toks).unwrap()).unwrap();
        let dist = std::env::var("MEOW_DEMO_DIST").unwrap();
        async fn file(axum::Extension(dist): axum::Extension<String>, uri: axum::http::Uri) -> Response {
            let name = uri.path().trim_start_matches('/').to_string(); let name = if name.is_empty() { "index.html".to_string() } else { name };
            if name.contains("..") || name.contains('\\') { return StatusCode::BAD_REQUEST.into_response(); }
            let ct = if name.ends_with(".html") { "text/html" } else if name.ends_with(".js") { "text/javascript" } else if name.ends_with(".css") { "text/css" } else { "application/octet-stream" };
            match std::fs::read(format!("{dist}/{name}")) { Ok(b) => ([(header::CONTENT_TYPE, ct)], b).into_response(), Err(_) => StatusCode::NOT_FOUND.into_response() }
        }
        let app = service.router(sessions).merge(axum::Router::new().fallback(file).layer(axum::Extension(dist)));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:18081").await.unwrap();
        let secs: u64 = std::env::var("MEOW_DEMO_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(120);
        let _ = tokio::time::timeout(Duration::from_secs(secs), axum::serve(listener, app)).await;
    }
    async fn post_http(
        addr: std::net::SocketAddr,
        path: &str,
        origin: Option<&str>,
        cookie: Option<&str>,
        content_type: Option<&str>,
        body: &str,
    ) -> (u16, String) {
        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        let mut req = format!("POST {path} HTTP/1.1\r\nHost: {addr}\r\n");
        if let Some(o) = origin {
            req.push_str(&format!("Origin: {o}\r\n"));
        }
        if let Some(c) = cookie {
            req.push_str(&format!("Cookie: {c}\r\n"));
        }
        if let Some(ct) = content_type {
            req.push_str(&format!("Content-Type: {ct}\r\n"));
        }
        req.push_str(&format!("Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()));
        stream.write_all(req.as_bytes()).await.unwrap();
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).await.unwrap();
        let raw = String::from_utf8_lossy(&bytes).into_owned();
        let status: u16 = raw
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let resp_body = raw.split_once("\r\n\r\n").map(|x| x.1).unwrap_or("").to_string();
        (status, resp_body)
    }

    #[tokio::test]
    async fn locked_registry_rejects_all_authenticated_prep_and_start_routes() {
        let app = Arc::new(crate::own_guard_regressions::app());
        let sessions = SessionRegistry {
            origin: "https://meow.example".into(),
            writer: None,
            sessions: Default::default(),
            verifier: None,
        };
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            axum::serve(l, scoped_router(app, sessions)).await.unwrap();
        });
        for (path, body) in [
            ("/me/equipment", "{\"entity_id\":1}"),
            ("/me/club/action", "{\"expected_day\":0,\"action\":\"friendly\"}"),
            ("/me/lineup", "{\"expected_day\":0,\"choices\":[]}"),
            ("/me/encounters/practice", "{\"choices\":[],\"request_id\":\"aaaaaaaaaaaaaaaa\"}"),
        ] {
            let (st, _) = post_http(
                addr,
                path,
                Some("https://meow.example"),
                Some("meow_session=alice"),
                Some("application/json"),
                body,
            )
            .await;
            assert_eq!(st, 401, "expected 401 for {path}");
        }
        srv.abort();
    }

    #[tokio::test]
    #[ignore = "isolated PostgreSQL HTTP preparation & encounter loop"]
    async fn http_prep_isolation_creation_replay_and_next_encounter() {
        std::env::set_var("MEOW_LAB", "1");
        std::env::set_var("MEOW_LAB_EQUIPMENT", "1");
        let url = std::env::var("DATABASE_URL").unwrap();
        let pool = sqlx::PgPool::connect(&url).await.unwrap();
        for stmt in [
            include_str!("../migrations/20240312_init.sql"),
            include_str!("../migrations/20240322_rankings.sql"),
            include_str!("../migrations/20240325_teams_rosters.sql"),
            include_str!("../lab_schema.sql"),
            include_str!("../lab_equipment_schema.sql"),
        ] {
            let _ = sqlx::raw_sql(stmt).execute(&pool).await;
        }
        crate::match_checkpoint::migrate(&pool).await.unwrap();
        crate::club::migrate(&pool).await.unwrap();
        crate::experimental_match_lease::migrate(&pool).await.unwrap();
        crate::hosted_encounter::migrate(&pool).await.unwrap();
        crate::pg_session_verifier::migrate(&pool).await.unwrap();

        let pfx = format!("http_p_{}", rand::random::<u32>());
        let alice = format!("{pfx}_alice");
        let bob = format!("{pfx}_bob");
        let mut alice_unit = 0;
        let mut alice_chip = String::new();
        let mut bob_unit = 0;
        let mut bob_chip = String::new();
        for (p, slot) in [(&alice, 0), (&bob, 1)] {
            sqlx::query("INSERT INTO lab_players(id) VALUES($1)").bind(p).execute(&pool).await.unwrap();
            let id: i32 = sqlx::query_scalar(
                "INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen) VALUES('triangle',100,10,20,30) RETURNING id",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            sqlx::query("INSERT INTO lab_owned_units(entity_id,player_id) VALUES($1,$2)").bind(id).bind(p).execute(&pool).await.unwrap();
            let chip = format!("{p}_c_{id}");
            sqlx::query("INSERT INTO lab_class_chips(id,player_id,class) VALUES($1,$2,'triangle')").bind(&chip).bind(p).execute(&pool).await.unwrap();
            sqlx::query("INSERT INTO lab_chip_assignments(chip_id,entity_id,ability) VALUES($1,$2,'FiloEstocada')").bind(&chip).bind(id).execute(&pool).await.unwrap();
            crate::club::ensure(&pool, p).await.unwrap();
            if slot == 0 { alice_unit = id; alice_chip = chip; } else { bob_unit = id; bob_chip = chip; }
        }
        sqlx::query("INSERT INTO meow_private_accounts(account_id,owner_id) VALUES($1,$2),($3,$4)")
            .bind(format!("acc_{alice}")).bind(&alice)
            .bind(format!("acc_{bob}")).bind(&bob)
            .execute(&pool).await.unwrap();

        let service = HostedService::restore(url.clone()).await.unwrap();
        let sessions = SessionRegistry::test_registry("https://meow.example");
        let tok_a = sessions.issue_test_session(&alice, Duration::from_secs(120));
        let tok_b = sessions.issue_test_session(&bob, Duration::from_secs(120));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        let router = service.router(sessions.clone());
        let srv = tokio::spawn(async move { axum::serve(l, router).await.unwrap(); });

        // Reject missing origin, wrong origin, missing session, cross-owner mutations, extra unknown fields.
        let (st, _) = post_http(addr, "/me/equipment", Some("https://evil.example"), Some(&format!("meow_session={tok_a}")), Some("application/json"), &format!("{{\"entity_id\":{alice_unit},\"chip_id\":\"{alice_chip}\",\"ability\":\"FiloTorbellino\"}}")).await;
        assert_eq!(st, 403);
        let (st, _) = post_http(addr, "/me/equipment", Some("https://meow.example"), None, Some("application/json"), &format!("{{\"entity_id\":{alice_unit},\"chip_id\":\"{alice_chip}\",\"ability\":\"FiloTorbellino\"}}")).await;
        assert_eq!(st, 401);
        let (st, _) = post_http(addr, "/me/equipment", Some("https://meow.example"), Some(&format!("meow_session={tok_b}")), Some("application/json"), &format!("{{\"entity_id\":{alice_unit},\"chip_id\":\"{alice_chip}\",\"ability\":\"FiloTorbellino\"}}")).await;
        assert_eq!(st, 400);
        let (st, _) = post_http(addr, "/me/encounters/practice", Some("https://meow.example"), Some(&format!("meow_session={tok_a}")), Some("application/json"), &format!("{{\"owner\":\"{bob}\",\"choices\":[{{\"individual_id\":\"{alice_unit}\",\"ability\":\"FiloEstocada\"}}],\"request_id\":\"aaaa1111bbbb2222\"}}")).await;
        assert_eq!(st, 400);

        // Mutate equipment + switch to league + save lineup as alice.
        let (st, body) = post_http(addr, "/me/equipment", Some("https://meow.example"), Some(&format!("meow_session={tok_a}")), Some("application/json"), &format!("{{\"entity_id\":{alice_unit},\"chip_id\":\"{alice_chip}\",\"ability\":\"FiloTorbellino\"}}")).await;
        assert_eq!(st, 200);
        assert!(body.contains("FiloTorbellino"));
        let (st, _) = post_http(addr, "/me/club/action", Some("https://meow.example"), Some(&format!("meow_session={tok_a}")), Some("application/json"), "{\"expected_day\":0,\"action\":\"league\"}").await;
        assert_eq!(st, 200);
        let (st, _) = post_http(addr, "/me/lineup", Some("https://meow.example"), Some(&format!("meow_session={tok_a}")), Some("application/json"), &format!("{{\"expected_day\":0,\"choices\":[{{\"individual_id\":\"{alice_unit}\",\"ability\":\"FiloTorbellino\"}}]}}")).await;
        assert_eq!(st, 200);

        // Bob cannot use Alice's unit or chip; Alice starts league encounter atomically.
        let (st, _) = post_http(addr, "/me/encounters/practice", Some("https://meow.example"), Some(&format!("meow_session={tok_b}")), Some("application/json"), &format!("{{\"expected_day\":0,\"choices\":[{{\"individual_id\":\"{alice_unit}\",\"ability\":\"FiloTorbellino\"}}],\"request_id\":\"bbbb1111cccc2222\"}}")).await;
        assert_eq!(st, 400);
        assert_eq!(bob_unit > 0 && !bob_chip.is_empty(), true);

        let (st, created_body) = post_http(addr, "/me/encounters/practice", Some("https://meow.example"), Some(&format!("meow_session={tok_a}")), Some("application/json"), &format!("{{\"expected_day\":0,\"choices\":[{{\"individual_id\":\"{alice_unit}\",\"ability\":\"FiloTorbellino\"}}],\"request_id\":\"cccc1111dddd2222\"}}")).await;
        assert_eq!(st, 201, "start failed: {created_body}");
        let created_json: serde_json::Value = serde_json::from_str(&created_body).unwrap();
        let mid = created_json["match_id"].as_str().unwrap().to_string();

        // Equipment mutation during active encounter must fail; same request_id replays 200; new request_id returns 409.
        let (st, _) = post_http(addr, "/me/equipment", Some("https://meow.example"), Some(&format!("meow_session={tok_a}")), Some("application/json"), &format!("{{\"entity_id\":{alice_unit},\"chip_id\":null,\"ability\":null}}")).await;
        assert_eq!(st, 400);
        let (st, replay_body) = post_http(addr, "/me/encounters/practice", Some("https://meow.example"), Some(&format!("meow_session={tok_a}")), Some("application/json"), &format!("{{\"expected_day\":0,\"choices\":[{{\"individual_id\":\"{alice_unit}\",\"ability\":\"FiloTorbellino\"}}],\"request_id\":\"cccc1111dddd2222\"}}")).await;
        assert_eq!(st, 200);
        assert_eq!(serde_json::from_str::<serde_json::Value>(&replay_body).unwrap()["match_id"], mid);
        let (st, _) = post_http(addr, "/me/encounters/practice", Some("https://meow.example"), Some(&format!("meow_session={tok_a}")), Some("application/json"), &format!("{{\"expected_day\":0,\"choices\":[{{\"individual_id\":\"{alice_unit}\",\"ability\":\"FiloTorbellino\"}}],\"request_id\":\"eeee1111ffff2222\"}}")).await;
        assert_eq!(st, 409);

        srv.abort();
        service.shutdown().await;
        pool.close().await;
    }
}
