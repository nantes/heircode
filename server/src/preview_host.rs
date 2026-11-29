//! Single-origin local preview adapter. Does not publish or create a tunnel.
use axum::{extract::{State,Request},middleware::Next,response::{Response,Html,IntoResponse},http::{StatusCode,header},routing::post,Router,Form};
use std::sync::{Arc,Mutex,OnceLock};
use std::collections::VecDeque;
struct Lifetime{expires:std::time::Instant,revoke:std::path::PathBuf}
static LIFETIME:OnceLock<Lifetime>=OnceLock::new();
fn closed()->bool{LIFETIME.get().is_some_and(|l|std::time::Instant::now()>=l.expires||l.revoke.exists())}
pub async fn wait_closed(){if LIFETIME.get().is_none(){std::future::pending::<()>().await;}loop{if closed(){return;}tokio::time::sleep(std::time::Duration::from_millis(100)).await;}}
use tower_http::services::ServeDir;
#[derive(Clone)]struct Gate{secret:String,session:String,origin:String,tunnel:bool,expires:std::time::Instant,attempts:Arc<Mutex<VecDeque<std::time::Instant>>>}
#[derive(serde::Deserialize)]struct Login{access:String}
async fn login(State(g):State<Arc<Gate>>,request:Request)->Response{
 if closed()||std::time::Instant::now()>=g.expires{return (StatusCode::GONE,"Prueba local caducada").into_response()}
 let valid_origin=request.headers().get(header::ORIGIN).and_then(|h|h.to_str().ok())==Some(g.origin.as_str());
 if !valid_origin{return StatusCode::FORBIDDEN.into_response()}
 {
  let mut attempts=g.attempts.lock().unwrap();let now=std::time::Instant::now();
  while attempts.front().is_some_and(|t|now.duration_since(*t)>=std::time::Duration::from_secs(60)){attempts.pop_front();}
  if attempts.len()>=5{return (StatusCode::TOO_MANY_REQUESTS,[(header::RETRY_AFTER,"60")],"Demasiados intentos. Esperá un minuto.").into_response()}
  attempts.push_back(now);
 }
 let Ok(Form(form))=Form::<Login>::from_request(request,&()).await else{return StatusCode::BAD_REQUEST.into_response()};
 if form.access!=g.secret{return (StatusCode::UNAUTHORIZED,"Acceso no válido").into_response()}
 let cookie=format!("meow_preview={}; HttpOnly; SameSite=Strict; Max-Age=3600; Path=/{}",g.session,if g.origin.starts_with("https://"){"; Secure"}else{""});
 ([(header::SET_COOKIE,cookie),(header::LOCATION,"/?experiment=1".into())],StatusCode::SEE_OTHER).into_response()
}
use axum::extract::FromRequest;
async fn gate(State(g):State<Arc<Gate>>,request:Request,next:Next)->Response{
 if closed()||std::time::Instant::now()>=g.expires{return (StatusCode::GONE,"Prueba local caducada").into_response()}
 // Protected-connector mode: an ephemeral origin capability is injected into Host
 // by cloudflared after its own OTP/session authorization. Never accept identity
 // headers supplied by the browser as authentication. Origin remains loopback.
 if g.tunnel{
  if request.headers().get(header::HOST).and_then(|h|h.to_str().ok())!=Some(g.secret.as_str()){return StatusCode::UNAUTHORIZED.into_response()}
  if request.uri().path()=="/preview-login"{return StatusCode::NOT_FOUND.into_response()}
  if request.uri().path()=="/ws"&&request.headers().get(header::ORIGIN).and_then(|h|h.to_str().ok())!=Some(g.origin.as_str()){return StatusCode::FORBIDDEN.into_response()}
  let mut response=next.run(request).await;response.headers_mut().insert(header::CACHE_CONTROL,"no-store".parse().unwrap());return response;
 }
 if request.uri().path()=="/preview-login"{return next.run(request).await}
 let allowed=request.headers().get(header::COOKIE).and_then(|h|h.to_str().ok()).is_some_and(|s|s.split(';').any(|p|p.trim()==format!("meow_preview={}",g.session)));
 if !allowed{return (StatusCode::UNAUTHORIZED,Html("<!doctype html><meta name=viewport content='width=device-width'><title>Meow privado</title><h1>Meow · prueba privada</h1><p>Acceso requerido. No hay cuentas ni criaturas guardadas.</p><form method=post action=/preview-login><label>Clave de acceso <input name=access type=password required autocomplete=off></label><button>Entrar</button></form>")).into_response()}
 if request.uri().path()=="/ws"&&request.headers().get(header::ORIGIN).and_then(|h|h.to_str().ok())!=Some(g.origin.as_str()){return StatusCode::FORBIDDEN.into_response()}
 let mut response=next.run(request).await;response.headers_mut().insert(header::CACHE_CONTROL,"no-store".parse().unwrap());response
}
pub fn configure(app:Router,dist:String,origin:String,key_path:String)->Router{
 assert!(origin.starts_with("https://")||origin.starts_with("http://127.0.0.1:"),"Preview origin must be HTTPS or loopback HTTP");
 let secret=std::fs::read_to_string(key_path).expect("Missing preview access secret file").trim().to_string();assert!(secret.len()>=32,"Preview access secret must have at least32characters");
 let seconds=std::env::var("MEOW_PREVIEW_SECONDS").ok().and_then(|s|s.parse::<u64>().ok()).unwrap_or(3600).clamp(1,3600);
 let expires=std::time::Instant::now()+std::time::Duration::from_secs(seconds);
 let revoke=std::path::PathBuf::from(std::env::var("MEOW_PREVIEW_REVOKE_FILE").expect("Preview revocation path required"));
 assert!(!revoke.exists(),"Preview already revoked");
 assert!(LIFETIME.set(Lifetime{expires,revoke}).is_ok(),"Preview configured twice");
 let gate_state=Arc::new(Gate{secret,origin,tunnel:std::env::var("MEOW_PREVIEW_PROTECTED_CONNECTOR").as_deref()==Ok("1"),expires,attempts:Arc::new(Mutex::new(VecDeque::new())),session:format!("{:032x}{:032x}",rand::random::<u128>(),rand::random::<u128>())});
 let login_route=Router::new().route("/preview-login",post(login)).layer(axum::extract::DefaultBodyLimit::max(1024)).with_state(gate_state.clone());
 app.merge(login_route).fallback_service(ServeDir::new(dist)).layer(axum::middleware::from_fn_with_state(gate_state,gate))
}
