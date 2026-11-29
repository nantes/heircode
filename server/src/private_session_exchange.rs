//! One-use credential exchange core. No HTTP route or provisioning command.
use rand::RngCore;
use sha2::{Digest,Sha256};
use sqlx::{PgPool,Row};
use std::time::Duration;
const DEADLINE:Duration=Duration::from_secs(2);

pub(crate) async fn migrate(pool:&PgPool)->Result<(),String>{
 tokio::time::timeout(DEADLINE,sqlx::query("CREATE TABLE IF NOT EXISTS meow_private_exchanges(digest BYTEA PRIMARY KEY CHECK(octet_length(digest)=32),account_id TEXT NOT NULL REFERENCES meow_private_accounts(account_id),expires_at TIMESTAMPTZ NOT NULL,consumed_at TIMESTAMPTZ)").execute(pool)).await.map_err(|_|"Exchange schema deadline".to_string())?.map_err(|_|"Exchange schema unavailable".to_string())?;Ok(())
}
pub(crate) fn hash(value:&str)->Option<Vec<u8>>{if value.len()!=64||!value.bytes().all(|c|c.is_ascii_hexdigit()&&!c.is_ascii_uppercase()){None}else{Some(Sha256::digest(value.as_bytes()).to_vec())}}
pub(crate) fn opaque()->String{let mut bytes=[0u8;32];rand::rngs::OsRng.fill_bytes(&mut bytes);bytes.iter().map(|b|format!("{b:02x}")).collect()}
// Deliberately no Debug, serialization or token accessor. Caller may only place
// the returned cookie on an approved response, never in logs or a URL.
pub(crate) struct IssuedSession{cookie:String}
impl IssuedSession{pub(crate) fn into_set_cookie(self)->String{self.cookie}}

pub(crate) async fn new_session(tx:&mut sqlx::Transaction<'_,sqlx::Postgres>,account:&str)->Result<IssuedSession,String>{
 let token=opaque();let digest=hash(&token).unwrap();
 sqlx::query("INSERT INTO meow_private_sessions(token_digest,account_id,expires_at)VALUES($1,$2,clock_timestamp()+interval '1 hour')").bind(digest).bind(account).execute(&mut **tx).await.map_err(|_|"Session issuance unavailable".to_string())?;
 Ok(IssuedSession{cookie:format!("meow_session={token}; Path=/; Max-Age=3600; HttpOnly; Secure; SameSite=Strict")})
}
pub(crate) async fn exchange(pool:&PgPool,credential:&str,origin:&str,expected_origin:&str)->Result<Option<IssuedSession>,String>{
 // HTTPS-only policy. Loopback is not a reason to silently weaken the cookie.
 if !expected_origin.starts_with("https://")||origin!=expected_origin{return Ok(None);}
 let Some(digest)=hash(credential)else{return Ok(None)};
 tokio::time::timeout(DEADLINE,async{
  let mut tx=pool.begin().await.map_err(|_|"Exchange unavailable".to_string())?;
  let row=sqlx::query("UPDATE meow_private_exchanges e SET consumed_at=clock_timestamp() FROM meow_private_accounts a WHERE e.digest=$1 AND e.account_id=a.account_id AND NOT a.disabled AND e.consumed_at IS NULL AND e.expires_at>clock_timestamp() RETURNING e.account_id").bind(digest).fetch_optional(&mut *tx).await.map_err(|_|"Exchange unavailable".to_string())?;
  let Some(row)=row else{return Ok(None)};
  let account:String=row.get("account_id");let session=new_session(&mut tx,&account).await?;
  tx.commit().await.map_err(|_|"Exchange outcome uncertain; do not replay automatically".to_string())?;
  Ok(Some(session))
 }).await.map_err(|_|"Exchange deadline; outcome uncertain".to_string())?
}

/// Unmounted handler contract. Caller must install edge/rate-limit and HTTPS policy.
/// No GET, query credential, redirects or body/token echo are supported.
pub(crate) async fn handle(pool:&PgPool,expected_origin:&str,method:axum::http::Method,headers:axum::http::HeaderMap,body:&[u8])->axum::response::Response{
 use axum::{http::{StatusCode,header},response::IntoResponse};
 let mut response=if method!=axum::http::Method::POST{StatusCode::METHOD_NOT_ALLOWED.into_response()}
 else if headers.get_all(header::ORIGIN).iter().count()!=1||headers.get(header::CONTENT_TYPE).and_then(|v|v.to_str().ok())!=Some("application/json"){StatusCode::FORBIDDEN.into_response()}
 else if body.len()>256{StatusCode::PAYLOAD_TOO_LARGE.into_response()}
 else{
  #[derive(serde::Deserialize)]#[serde(deny_unknown_fields)]struct Input{credential:String}
  let input=serde_json::from_slice::<Input>(body);let origin=headers.get(header::ORIGIN).and_then(|v|v.to_str().ok()).unwrap_or("");
  match input{Ok(input)=>match exchange(pool,&input.credential,origin,expected_origin).await{
   Ok(Some(session))=>{let mut response=StatusCode::NO_CONTENT.into_response();match session.into_set_cookie().parse(){Ok(cookie)=>{response.headers_mut().insert(header::SET_COOKIE,cookie);response},Err(_)=>StatusCode::SERVICE_UNAVAILABLE.into_response()}},
   Ok(None)=>StatusCode::UNAUTHORIZED.into_response(),Err(_)=>StatusCode::SERVICE_UNAVAILABLE.into_response()
  },Err(_)=>StatusCode::BAD_REQUEST.into_response()}
 };
 response.headers_mut().insert(header::CACHE_CONTROL,"no-store".parse().unwrap());
 response.headers_mut().insert("Referrer-Policy","no-referrer".parse().unwrap());
 response
}

/// Operator-side issuance: creates (or reuses) the account and returns a fresh single-use credential
/// valid for `minutes` (1..=30). The caller prints it once to the operator's console; it is never stored in clear.
#[cfg(feature="private-hosted")]
pub(crate) async fn issue(pool:&PgPool,account_id:&str,owner_id:&str,minutes:i64)->Result<String,String>{
 if !(1..=30).contains(&minutes){return Err("minutes must be 1..=30".into());}
 let credential=opaque();let digest=hash(&credential).ok_or("hash")?;
 sqlx::query("INSERT INTO meow_private_accounts(account_id,owner_id)VALUES($1,$2)ON CONFLICT(account_id)DO NOTHING").bind(account_id).bind(owner_id).execute(pool).await.map_err(|e|e.to_string())?;
 let owner:String=sqlx::query_scalar("SELECT owner_id FROM meow_private_accounts WHERE account_id=$1").bind(account_id).fetch_one(pool).await.map_err(|e|e.to_string())?;
 if owner!=owner_id{return Err("account already bound to another owner".into());}
 sqlx::query("INSERT INTO meow_private_exchanges(digest,account_id,expires_at)VALUES($1,$2,clock_timestamp()+make_interval(mins=>$3::int))").bind(digest).bind(account_id).bind(minutes as i32).execute(pool).await.map_err(|e|e.to_string())?;
 Ok(credential)
}

#[cfg(test)]mod tests{
use super::*;
#[tokio::test]#[ignore="isolated PG one-use exchange synthetic account only"]async fn own_private_exchange(){
 let pool=PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();crate::pg_session_verifier::migrate(&pool).await.unwrap();migrate(&pool).await.unwrap();
 sqlx::query("INSERT INTO meow_private_accounts(account_id,owner_id)VALUES('synthetic-exchange','equipment_demo_a')").execute(&pool).await.unwrap();
 let credential=opaque();sqlx::query("INSERT INTO meow_private_exchanges(digest,account_id,expires_at)VALUES($1,'synthetic-exchange',clock_timestamp()+interval '5 minutes')").bind(hash(&credential).unwrap()).execute(&pool).await.unwrap();
 assert!(exchange(&pool,&credential,"https://other.example","https://meow.example").await.unwrap().is_none());assert!(exchange(&pool,&credential,"http://127.0.0.1","http://127.0.0.1").await.unwrap().is_none());
 let(a,b)=tokio::join!(exchange(&pool,&credential,"https://meow.example","https://meow.example"),exchange(&pool,&credential,"https://meow.example","https://meow.example"));let(a,b)=(a.unwrap(),b.unwrap());assert_ne!(a.is_some(),b.is_some());let cookie=a.or(b).unwrap().into_set_cookie();assert!(cookie.contains("HttpOnly; Secure; SameSite=Strict"));assert!(!cookie.contains(&credential));assert!(exchange(&pool,&credential,"https://meow.example","https://meow.example").await.unwrap().is_none());
 let token=cookie.strip_prefix("meow_session=").unwrap().split(';').next().unwrap();use crate::web_identity::AccountSessionVerifier;let verifier=crate::pg_session_verifier::PgSessionVerifier::new(pool.clone());assert_eq!(verifier.verify(token).await.unwrap().unwrap().id(),"equipment_demo_a");let count:i64=sqlx::query_scalar("SELECT count(*) FROM meow_private_sessions").fetch_one(&pool).await.unwrap();assert_eq!(count,1);
 let expired=opaque();sqlx::query("INSERT INTO meow_private_exchanges(digest,account_id,expires_at)VALUES($1,'synthetic-exchange',clock_timestamp()-interval '1 second')").bind(hash(&expired).unwrap()).execute(&pool).await.unwrap();assert!(exchange(&pool,&expired,"https://meow.example","https://meow.example").await.unwrap().is_none());
 let grant=opaque();sqlx::query("INSERT INTO meow_private_exchanges(digest,account_id,expires_at)VALUES($1,'synthetic-exchange',clock_timestamp()+interval '5 minutes')").bind(hash(&grant).unwrap()).execute(&pool).await.unwrap();let body=serde_json::to_vec(&serde_json::json!({"credential":grant})).unwrap();let mut headers=axum::http::HeaderMap::new();headers.insert("Origin","https://meow.example".parse().unwrap());headers.insert("Content-Type","application/json".parse().unwrap());
 for(method,input,expected)in [(axum::http::Method::GET,body.as_slice(),405),(axum::http::Method::POST,b"{}".as_slice(),400)]{let response=handle(&pool,"https://meow.example",method,headers.clone(),input).await;assert_eq!(response.status().as_u16(),expected);assert_eq!(response.headers()["cache-control"],"no-store");assert!(!response.headers().contains_key("set-cookie"));}
 let response=handle(&pool,"https://meow.example",axum::http::Method::POST,headers.clone(),&body).await;assert_eq!(response.status(),204);assert!(response.headers().contains_key("set-cookie"));assert_eq!(response.headers()["referrer-policy"],"no-referrer");assert!(axum::body::to_bytes(response.into_body(),1024).await.unwrap().is_empty());let response=handle(&pool,"https://meow.example",axum::http::Method::POST,headers,&body).await;assert_eq!(response.status(),401);assert!(!response.headers().contains_key("set-cookie"));
 pool.close().await;println!("PRIVATE EXCHANGE PASS: origin/TLS policy, atomic one-use concurrency, rotated random session, secure cookie attributes, mapped PG verifier and expired grant rejection; no real provisioning.");
}
}
