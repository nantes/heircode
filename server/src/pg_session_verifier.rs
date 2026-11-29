//! Database session validation only. No account provisioning or credential issuance.
use crate::web_identity::{AccountSessionVerifier, VerifiedPlayer};
use sha2::{Digest,Sha256};
use sqlx::{PgPool,Row};
use std::{future::Future,pin::Pin,time::Duration};
const DEADLINE:Duration=Duration::from_secs(2);
const WATCH_INTERVAL:Duration=Duration::from_secs(1);

pub(crate) async fn migrate(pool:&PgPool)->Result<(),String>{
    tokio::time::timeout(DEADLINE,async{
        sqlx::query("CREATE TABLE IF NOT EXISTS meow_private_accounts(account_id TEXT PRIMARY KEY, owner_id TEXT NOT NULL UNIQUE REFERENCES lab_players(id), disabled BOOLEAN NOT NULL DEFAULT FALSE)").execute(pool).await?;
        sqlx::query("CREATE TABLE IF NOT EXISTS meow_private_sessions(token_digest BYTEA PRIMARY KEY CHECK(octet_length(token_digest)=32), account_id TEXT NOT NULL REFERENCES meow_private_accounts(account_id), expires_at TIMESTAMPTZ NOT NULL, revoked_at TIMESTAMPTZ, version SMALLINT NOT NULL DEFAULT 1 CHECK(version=1))").execute(pool).await?;
        Ok::<(),sqlx::Error>(())
    }).await.map_err(|_|"Session schema deadline exceeded".to_string())?.map_err(|_|"Session schema unavailable".into())
}

// The accepted wire format is 32 random bytes encoded as 64 hex characters.
// Digesting a password or player ID does not turn it into a valid session.
fn digest(token:&str)->Option<Vec<u8>>{
    if token.len()!=64||!token.bytes().all(|b|b.is_ascii_hexdigit()&&!b.is_ascii_uppercase()){return None;}
    Some(Sha256::digest(token.as_bytes()).to_vec())
}

async fn claims(pool:&PgPool,digest:&[u8])->Result<Option<(String,String,Duration)>,String>{
    let row=tokio::time::timeout(DEADLINE,sqlx::query("SELECT a.account_id,a.owner_id,LEAST(EXTRACT(EPOCH FROM (s.expires_at-clock_timestamp())),86400)::double precision AS ttl FROM meow_private_sessions s JOIN meow_private_accounts a ON a.account_id=s.account_id WHERE s.token_digest=$1 AND s.revoked_at IS NULL AND s.expires_at>clock_timestamp() AND s.version=1 AND NOT a.disabled").bind(digest).fetch_optional(pool)).await.map_err(|_|"Session verification deadline exceeded".to_string())?.map_err(|_|"Session verification unavailable".to_string())?;
    let Some(row)=row else{return Ok(None)};
    let ttl:f64=row.get("ttl");
    if !ttl.is_finite()||ttl<=0.0{return Ok(None)}
    Ok(Some((row.get("account_id"),row.get("owner_id"),Duration::from_secs_f64(ttl))))
}

struct Watch {
    account:String, owner:String,
    flag:std::sync::Weak<std::sync::atomic::AtomicBool>,
}
struct Monitor {
    pool:PgPool,
    watches:std::sync::Mutex<std::collections::HashMap<Vec<u8>,Watch>>,
    requests:tokio::sync::Semaphore,
    recent:std::sync::Mutex<std::collections::VecDeque<std::time::Instant>>,
}
impl Drop for Monitor{
    fn drop(&mut self){for watch in self.watches.lock().unwrap().values(){if let Some(flag)=watch.flag.upgrade(){flag.store(true,std::sync::atomic::Ordering::Release);}}}
}
pub(crate) struct PgSessionVerifier{monitor:std::sync::Arc<Monitor>}
impl PgSessionVerifier{
    pub(crate) fn new(pool:PgPool)->Self{
        let monitor=std::sync::Arc::new(Monitor{pool,watches:Default::default(),requests:tokio::sync::Semaphore::new(32),recent:Default::default()});
        let weak=std::sync::Arc::downgrade(&monitor);
        tokio::spawn(async move{loop{
            tokio::time::sleep(WATCH_INTERVAL).await;
            let Some(monitor)=weak.upgrade()else{break};
            let digests={let mut watches=monitor.watches.lock().unwrap();watches.retain(|_,w|w.flag.strong_count()>0);watches.keys().cloned().collect::<Vec<_>>()};
            if digests.is_empty(){continue;}
            let result=tokio::time::timeout(DEADLINE,sqlx::query("SELECT s.token_digest,a.account_id,a.owner_id FROM meow_private_sessions s JOIN meow_private_accounts a ON a.account_id=s.account_id WHERE s.token_digest=ANY($1::bytea[]) AND s.revoked_at IS NULL AND s.expires_at>clock_timestamp() AND s.version=1 AND NOT a.disabled").bind(&digests).fetch_all(&monitor.pool)).await;
            let live=match result{Ok(Ok(rows))=>Some(rows.into_iter().map(|row|(row.get::<Vec<u8>,_>("token_digest"),(row.get::<String,_>("account_id"),row.get::<String,_>("owner_id")))).collect::<std::collections::HashMap<_,_>>()),_=>None};
            let mut watches=monitor.watches.lock().unwrap();
            // Only evaluate the batch queried, never invalidate a newly registered digest.
            for digest in digests{if let Some(watch)=watches.get(&digest){let valid=live.as_ref().and_then(|r|r.get(&digest)).is_some_and(|(a,o)|a==&watch.account&&o==&watch.owner);if !valid{if let Some(flag)=watch.flag.upgrade(){flag.store(true,std::sync::atomic::Ordering::Release);}watches.remove(&digest);}}}
        }});
        Self{monitor}
    }
    async fn check(&self,token:&str)->Result<Option<VerifiedPlayer>,String>{
        let Some(digest)=digest(token)else{return Ok(None)};
        {let now=std::time::Instant::now();let mut recent=self.monitor.recent.lock().unwrap();while recent.front().is_some_and(|t|now.duration_since(*t)>=Duration::from_secs(60)){recent.pop_front();}if recent.len()>=120{return Err("Session verification rate limit reached".into());}recent.push_back(now);}
        let _permit=self.monitor.requests.try_acquire().map_err(|_|"Session verification busy".to_string())?;
        let Some((account,owner,ttl))=claims(&self.monitor.pool,&digest).await? else{return Ok(None)};
        let mut watches=self.monitor.watches.lock().unwrap();
        watches.retain(|_,w|w.flag.strong_count()>0);
        let flag=if let Some(watch)=watches.get(&digest){
            if watch.account!=account||watch.owner!=owner{return Err("Session mapping changed; retry required".into());}
            watch.flag.upgrade().filter(|f|!f.load(std::sync::atomic::Ordering::Acquire))
        }else{None};
        let player=if let Some(flag)=flag{VerifiedPlayer::from_verified_account_with_flag(owner.clone(),ttl,flag)?}else{
            if watches.len()>=256{return Err("Session monitor capacity reached".into());}
            VerifiedPlayer::from_verified_account(owner.clone(),ttl)?
        };
        watches.insert(digest,Watch{account,owner,flag:player.revocation_watch()});
        Ok(Some(player))
    }
}
impl AccountSessionVerifier for PgSessionVerifier{
    fn verify<'a>(&'a self,token:&'a str)->Pin<Box<dyn Future<Output=Result<Option<VerifiedPlayer>,String>>+Send+'a>>{Box::pin(self.check(token))}
}

#[cfg(test)]mod tests{
use super::*;
#[test]fn wire_format_is_not_identity(){for value in ["equipment_demo_a","",&"A".repeat(64),&"z".repeat(64)]{assert!(digest(value).is_none());}assert_eq!(digest(&"a".repeat(64)).unwrap().len(),32);}
#[tokio::test]#[ignore="isolated PostgreSQL private session verifier, synthetic accounts only"]
async fn own_pg_session_verifier(){
 let pool=PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();migrate(&pool).await.unwrap();
 sqlx::query("INSERT INTO meow_private_accounts(account_id,owner_id)VALUES('synthetic-account','equipment_demo_a')").execute(&pool).await.unwrap();
 // Synthetic test credential is never emitted and exists only in this disposable DB.
 let token=format!("{:032x}{:032x}",rand::random::<u128>(),rand::random::<u128>());let hashed=digest(&token).unwrap();
 sqlx::query("INSERT INTO meow_private_sessions(token_digest,account_id,expires_at)VALUES($1,'synthetic-account',clock_timestamp()+interval '1 hour')").bind(&hashed).execute(&pool).await.unwrap();
 let verifier=PgSessionVerifier::new(pool.clone());assert!(verifier.check("equipment_demo_a").await.unwrap().is_none());assert!(verifier.check(&"0".repeat(64)).await.unwrap().is_none());
 let player=verifier.check(&token).await.unwrap().unwrap();assert_eq!(player.id(),"equipment_demo_a");let second=verifier.check(&token).await.unwrap().unwrap();assert!(std::sync::Weak::ptr_eq(&player.revocation_watch(),&second.revocation_watch()));assert_eq!(verifier.monitor.watches.lock().unwrap().len(),1);
 let busy=verifier.monitor.requests.acquire_many(32).await.unwrap();assert!(verifier.check(&token).await.unwrap_err().contains("busy"));drop(busy);

 let mut app=crate::own_guard_regressions::app();app.pool=Some(pool.clone());let app=std::sync::Arc::new(app);let sessions=crate::web_identity::SessionRegistry::with_verifier("https://meow.example",std::sync::Arc::new(PgSessionVerifier::new(pool.clone())));let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let address=listener.local_addr().unwrap();let router=crate::web_identity::scoped_router(app,sessions);let server=tokio::spawn(async move{axum::serve(listener,router).await.unwrap()});
 use tokio_tungstenite::tungstenite::client::IntoClientRequest;let mut request=format!("ws://{address}/ws").into_client_request().unwrap();request.headers_mut().insert("Origin","https://meow.example".parse().unwrap());request.headers_mut().insert("Cookie",format!("meow_session={token}").parse().unwrap());let(mut socket,_)=tokio_tungstenite::connect_async(request).await.unwrap();

 sqlx::query("UPDATE meow_private_sessions SET revoked_at=clock_timestamp() WHERE token_digest=$1").bind(&hashed).execute(&pool).await.unwrap();assert!(verifier.check(&token).await.unwrap().is_none());tokio::time::timeout(Duration::from_secs(4),async{while player.is_active(){tokio::time::sleep(Duration::from_millis(20)).await;}}).await.unwrap();
 {use futures_util::StreamExt;tokio::time::timeout(Duration::from_secs(4),async{loop{match socket.next().await{None|Some(Err(_))|Some(Ok(tokio_tungstenite::tungstenite::Message::Close(_)))=>break,_=>{}}}}).await.unwrap();}server.abort();
 sqlx::query("UPDATE meow_private_sessions SET revoked_at=NULL,expires_at=clock_timestamp()-interval '1 second'").execute(&pool).await.unwrap();assert!(verifier.check(&token).await.unwrap().is_none());
 sqlx::query("UPDATE meow_private_sessions SET expires_at=clock_timestamp()+interval '1 hour'").execute(&pool).await.unwrap();let player=verifier.check(&token).await.unwrap().unwrap();sqlx::query("UPDATE meow_private_accounts SET disabled=TRUE").execute(&pool).await.unwrap();assert!(verifier.check(&token).await.unwrap().is_none());tokio::time::timeout(Duration::from_secs(4),async{while player.is_active(){tokio::time::sleep(Duration::from_millis(20)).await;}}).await.unwrap();
 sqlx::query("UPDATE meow_private_accounts SET disabled=FALSE").execute(&pool).await.unwrap();let player=verifier.check(&token).await.unwrap().unwrap();pool.close().await;tokio::time::timeout(Duration::from_secs(4),async{while player.is_active(){tokio::time::sleep(Duration::from_millis(20)).await;}}).await.unwrap();assert!(verifier.check(&token).await.is_err());
 {let mut recent=verifier.monitor.recent.lock().unwrap();recent.clear();for _ in 0..120{recent.push_back(std::time::Instant::now());}}assert!(verifier.check(&token).await.unwrap_err().contains("rate limit"));
 println!("PG SESSION PASS: synthetic mapped account, digest-only storage, unknown/identity token denied, expiry, revocation, disabled account, live-principal invalidation and closed-pool failclosed.");
}
}
