//! Owner-chosen password login for the private hosted mode. Argon2id with a random salt,
//! persisted attempt counter with lockout. The password is never logged, echoed or put in a URL.
use argon2::{password_hash::{PasswordHash,PasswordHasher,PasswordVerifier,SaltString},Argon2};
use sqlx::PgPool;
use std::time::Duration;
const DEADLINE:Duration=Duration::from_secs(5);
const MAX_FAILURES:i32=5;
const LOCK_MINUTES:i32=15;

pub(crate) async fn migrate(pool:&PgPool)->Result<(),String>{
 sqlx::query("CREATE TABLE IF NOT EXISTS meow_private_passwords(account_id TEXT PRIMARY KEY REFERENCES meow_private_accounts(account_id),phc TEXT NOT NULL,failed INT NOT NULL DEFAULT 0,locked_until TIMESTAMPTZ,updated_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp())").execute(pool).await.map_err(|_|"Password schema unavailable".to_string())?;Ok(())
}
fn argon()->Argon2<'static>{Argon2::default()}
pub(crate) fn hash_password(password:&str)->Result<String,String>{
 let n=password.chars().count();if !(12..=128).contains(&n){return Err("password must be 12..=128 characters".into());}
 let salt=SaltString::generate(&mut rand::rngs::OsRng);
 argon().hash_password(password.as_bytes(),&salt).map(|h|h.to_string()).map_err(|_|"hash failed".to_string())
}
fn verify(phc:&str,password:&str)->bool{PasswordHash::new(phc).map(|h|argon().verify_password(password.as_bytes(),&h).is_ok()).unwrap_or(false)}
fn dummy()->&'static str{static D:std::sync::OnceLock<String>=std::sync::OnceLock::new();D.get_or_init(||hash_password("dummy-password-for-timing").unwrap())}

/// Operator-side: sets or replaces the owner's password. Password comes from a file, never argv.
#[cfg(feature="private-hosted")]
pub(crate) async fn set_password(pool:&PgPool,account_id:&str,owner_id:&str,password:&str)->Result<(),String>{
 let phc=hash_password(password)?;
 sqlx::query("INSERT INTO meow_private_accounts(account_id,owner_id)VALUES($1,$2)ON CONFLICT(account_id)DO NOTHING").bind(account_id).bind(owner_id).execute(pool).await.map_err(|e|e.to_string())?;
 let owner:String=sqlx::query_scalar("SELECT owner_id FROM meow_private_accounts WHERE account_id=$1").bind(account_id).fetch_one(pool).await.map_err(|e|e.to_string())?;
 if owner!=owner_id{return Err("account already bound to another owner".into());}
 sqlx::query("INSERT INTO meow_private_passwords(account_id,phc)VALUES($1,$2)ON CONFLICT(account_id)DO UPDATE SET phc=$2,failed=0,locked_until=NULL,updated_at=clock_timestamp()").bind(account_id).bind(phc).execute(pool).await.map_err(|e|e.to_string())?;Ok(())
}

pub(crate) async fn login(pool:&PgPool,account_id:&str,password:&str,origin:&str,expected_origin:&str)->Result<Option<crate::private_session_exchange::IssuedSession>,String>{
 if !expected_origin.starts_with("https://")||origin!=expected_origin{return Ok(None);}
 if account_id.is_empty()||account_id.len()>64||password.len()>512{return Ok(None);}
 tokio::time::timeout(DEADLINE,async{
  let mut tx=pool.begin().await.map_err(|_|"Login unavailable".to_string())?;
  let row:Option<(String,i32,bool,bool)>=sqlx::query_as("SELECT p.phc,p.failed,(p.locked_until IS NOT NULL AND p.locked_until>clock_timestamp()),a.disabled FROM meow_private_passwords p JOIN meow_private_accounts a USING(account_id) WHERE p.account_id=$1 FOR UPDATE OF p").bind(account_id).fetch_optional(&mut *tx).await.map_err(|_|"Login unavailable".to_string())?;
  let Some((phc,_failed,locked,disabled))=row else{let p=password.to_string();let _=tokio::task::spawn_blocking(move||verify(dummy(),&p)).await;return Ok(None)};
  if locked||disabled{return Ok(None);}
  let p=password.to_string();let ok=tokio::task::spawn_blocking(move||verify(&phc,&p)).await.map_err(|_|"Login unavailable".to_string())?;
  if !ok{
   sqlx::query("UPDATE meow_private_passwords SET failed=CASE WHEN failed+1>=$2 THEN 0 ELSE failed+1 END,locked_until=CASE WHEN failed+1>=$2 THEN clock_timestamp()+make_interval(mins=>$3) ELSE locked_until END WHERE account_id=$1").bind(account_id).bind(MAX_FAILURES).bind(LOCK_MINUTES).execute(&mut *tx).await.map_err(|_|"Login unavailable".to_string())?;
   tx.commit().await.map_err(|_|"Login unavailable".to_string())?;return Ok(None);
  }
  sqlx::query("UPDATE meow_private_passwords SET failed=0,locked_until=NULL WHERE account_id=$1").bind(account_id).execute(&mut *tx).await.map_err(|_|"Login unavailable".to_string())?;
  let session=crate::private_session_exchange::new_session(&mut tx,account_id).await?;
  tx.commit().await.map_err(|_|"Login outcome uncertain; do not replay automatically".to_string())?;
  Ok(Some(session))
 }).await.map_err(|_|"Login deadline".to_string())?
}

pub(crate) async fn handle(pool:&PgPool,expected_origin:&str,method:axum::http::Method,headers:axum::http::HeaderMap,body:&[u8])->axum::response::Response{
 use axum::{http::{StatusCode,header},response::IntoResponse};
 let mut response=if method!=axum::http::Method::POST{StatusCode::METHOD_NOT_ALLOWED.into_response()}
 else if headers.get_all(header::ORIGIN).iter().count()!=1||headers.get(header::CONTENT_TYPE).and_then(|v|v.to_str().ok())!=Some("application/json"){StatusCode::FORBIDDEN.into_response()}
 else if body.len()>768{StatusCode::PAYLOAD_TOO_LARGE.into_response()}
 else{
  #[derive(serde::Deserialize)]#[serde(deny_unknown_fields)]struct Input{account_id:String,password:String}
  let origin=headers.get(header::ORIGIN).and_then(|v|v.to_str().ok()).unwrap_or("");
  match serde_json::from_slice::<Input>(body){Ok(i)=>match login(pool,&i.account_id,&i.password,origin,expected_origin).await{
   Ok(Some(session))=>{let mut r=StatusCode::NO_CONTENT.into_response();match session.into_set_cookie().parse(){Ok(c)=>{r.headers_mut().insert(header::SET_COOKIE,c);r},Err(_)=>StatusCode::SERVICE_UNAVAILABLE.into_response()}},
   Ok(None)=>StatusCode::UNAUTHORIZED.into_response(),Err(_)=>StatusCode::SERVICE_UNAVAILABLE.into_response()},
   Err(_)=>StatusCode::BAD_REQUEST.into_response()}
 };
 response.headers_mut().insert(header::CACHE_CONTROL,"no-store".parse().unwrap());
 response.headers_mut().insert("Referrer-Policy","no-referrer".parse().unwrap());
 response
}

#[cfg(test)]mod tests{
use super::*;
#[test]fn hash_is_salted_and_verifies(){let a=hash_password("synthetic-long-password-1").unwrap();let b=hash_password("synthetic-long-password-1").unwrap();assert_ne!(a,b);assert!(a.starts_with("$argon2id$"));assert!(verify(&a,"synthetic-long-password-1"));assert!(!verify(&a,"synthetic-long-password-2"));assert!(hash_password("short").is_err());}
#[tokio::test]#[ignore="isolated PG synthetic password login only"]async fn own_private_password(){
 let pool=PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();crate::pg_session_verifier::migrate(&pool).await.unwrap();crate::private_session_exchange::migrate(&pool).await.unwrap();migrate(&pool).await.unwrap();
 sqlx::query("INSERT INTO meow_private_accounts(account_id,owner_id)VALUES('synthetic-pw','equipment_demo_a')ON CONFLICT DO NOTHING").execute(&pool).await.unwrap();
 let phc=hash_password("synthetic-long-password-1").unwrap();sqlx::query("INSERT INTO meow_private_passwords(account_id,phc)VALUES('synthetic-pw',$1)ON CONFLICT(account_id)DO UPDATE SET phc=$1,failed=0,locked_until=NULL").bind(phc.clone()).execute(&pool).await.unwrap();
 let o="https://meow.example";
 assert!(login(&pool,"synthetic-pw","synthetic-long-password-1","https://other.example",o).await.unwrap().is_none());
 assert!(login(&pool,"nobody","synthetic-long-password-1",o,o).await.unwrap().is_none());
 for _ in 0..4{assert!(login(&pool,"synthetic-pw","wrong-wrong-wrong",o,o).await.unwrap().is_none());}
 let cookie=login(&pool,"synthetic-pw","synthetic-long-password-1",o,o).await.unwrap().unwrap().into_set_cookie();assert!(cookie.contains("HttpOnly; Secure; SameSite=Strict")&&!cookie.contains("synthetic-long"));
 for _ in 0..5{assert!(login(&pool,"synthetic-pw","wrong-wrong-wrong",o,o).await.unwrap().is_none());}
 assert!(login(&pool,"synthetic-pw","synthetic-long-password-1",o,o).await.unwrap().is_none(),"locked even with the right password");
 sqlx::query("UPDATE meow_private_passwords SET locked_until=clock_timestamp()-interval '1 second' WHERE account_id='synthetic-pw'").execute(&pool).await.unwrap();
 assert!(login(&pool,"synthetic-pw","synthetic-long-password-1",o,o).await.unwrap().is_some());
 let stored:String=sqlx::query_scalar("SELECT phc FROM meow_private_passwords WHERE account_id='synthetic-pw'").fetch_one(&pool).await.unwrap();assert!(!stored.contains("synthetic-long"));
 let mut h=axum::http::HeaderMap::new();h.insert("Origin",o.parse().unwrap());h.insert("Content-Type","application/json".parse().unwrap());
 let body=serde_json::to_vec(&serde_json::json!({"account_id":"synthetic-pw","password":"synthetic-long-password-1"})).unwrap();
 let r=handle(&pool,o,axum::http::Method::POST,h.clone(),&body).await;assert_eq!(r.status(),204);assert_eq!(r.headers()["cache-control"],"no-store");
 let r=handle(&pool,o,axum::http::Method::GET,h.clone(),&body).await;assert_eq!(r.status(),405);
 let r=handle(&pool,o,axum::http::Method::POST,h,b"{}").await;assert_eq!(r.status(),400);
 pool.close().await;println!("PRIVATE PASSWORD PASS");
}
}
