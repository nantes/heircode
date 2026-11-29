//! Experimental lease API used only by the test-owned hosted candidate.
use sqlx::{PgPool,Postgres,Transaction,Row};
#[derive(Clone,Debug)]pub struct MatchLease{pub match_id:String,pub owner:String,pub token:i64}
pub async fn migrate(pool:&PgPool)->Result<(),sqlx::Error>{sqlx::query("CREATE TABLE IF NOT EXISTS meow_writer_leases(match_id TEXT PRIMARY KEY,owner TEXT NOT NULL,token BIGINT NOT NULL,expires_at TIMESTAMPTZ NOT NULL)").execute(pool).await?;Ok(())}
pub async fn acquire(pool:&PgPool,match_id:&str,owner:&str)->Result<Option<MatchLease>,sqlx::Error>{
 let row=sqlx::query("INSERT INTO meow_writer_leases(match_id,owner,token,expires_at)VALUES($1,$2,1,clock_timestamp()+interval '30 seconds') ON CONFLICT(match_id)DO UPDATE SET owner=EXCLUDED.owner,token=meow_writer_leases.token+1,expires_at=clock_timestamp()+interval '30 seconds' WHERE meow_writer_leases.expires_at<=clock_timestamp() RETURNING token").bind(match_id).bind(owner).fetch_optional(pool).await?;
 Ok(row.map(|r|MatchLease{match_id:match_id.into(),owner:owner.into(),token:r.get("token")}))
}
pub async fn acquire_in_tx(tx:&mut Transaction<'_,Postgres>,match_id:&str,owner:&str)->Result<Option<MatchLease>,sqlx::Error>{
 let row=sqlx::query("INSERT INTO meow_writer_leases(match_id,owner,token,expires_at)VALUES($1,$2,1,clock_timestamp()+interval '30 seconds') ON CONFLICT(match_id)DO UPDATE SET owner=EXCLUDED.owner,token=meow_writer_leases.token+1,expires_at=clock_timestamp()+interval '30 seconds' WHERE meow_writer_leases.expires_at<=clock_timestamp() RETURNING token").bind(match_id).bind(owner).fetch_optional(&mut **tx).await?;
 Ok(row.map(|r|MatchLease{match_id:match_id.into(),owner:owner.into(),token:r.get("token")}))
}
pub async fn renew(pool:&PgPool,lease:&MatchLease)->Result<bool,sqlx::Error>{Ok(sqlx::query("UPDATE meow_writer_leases SET expires_at=clock_timestamp()+interval '30 seconds' WHERE match_id=$1 AND owner=$2 AND token=$3 AND expires_at>clock_timestamp()").bind(&lease.match_id).bind(&lease.owner).bind(lease.token).execute(pool).await?.rows_affected()==1)}
/// Caller MUST keep this transaction until its protected game write commits.
/// Read-only lease check for routing/admission. Takes no row lock, so readers never queue
/// behind (or ahead of) the writer's checkpoint guard, which keeps FOR UPDATE.
pub async fn guard_read(pool:&PgPool,lease:&MatchLease)->Result<bool,sqlx::Error>{let row=sqlx::query("SELECT owner,token,expires_at>clock_timestamp() AS live FROM meow_writer_leases WHERE match_id=$1").bind(&lease.match_id).fetch_optional(pool).await?;Ok(row.is_some_and(|r|r.get::<String,_>("owner")==lease.owner&&r.get::<i64,_>("token")==lease.token&&r.get::<bool,_>("live")))}
pub async fn guard(tx:&mut Transaction<'_,Postgres>,lease:&MatchLease)->Result<bool,sqlx::Error>{let row=sqlx::query("SELECT owner,token,expires_at>clock_timestamp() AS live FROM meow_writer_leases WHERE match_id=$1 FOR UPDATE").bind(&lease.match_id).fetch_optional(&mut **tx).await?;Ok(row.is_some_and(|r|r.get::<String,_>("owner")==lease.owner&&r.get::<i64,_>("token")==lease.token&&r.get::<bool,_>("live")))}
pub struct WriterRegistry{pub owner:String,leases:std::sync::Mutex<std::collections::HashMap<String,MatchLease>>,revoked_players:std::sync::Mutex<std::collections::HashSet<String>>,player_epochs:std::sync::Mutex<std::collections::HashMap<String,u64>>}
impl WriterRegistry{
 pub fn new(owner:String)->Self{Self{owner,leases:Default::default(),revoked_players:Default::default(),player_epochs:Default::default()}}
 pub fn allow_players(&self,players:&[String]){let mut revoked=self.revoked_players.lock().unwrap();for player in players{revoked.remove(player);}}
 pub fn player_epoch(&self,player:&str)->u64{*self.player_epochs.lock().unwrap().get(player).unwrap_or(&0)}
 pub fn forget(&self,id:&str){self.leases.lock().unwrap().remove(id);}
 pub fn revoke_players(&self,players:&[String]){self.revoked_players.lock().unwrap().extend(players.iter().cloned());let mut epochs=self.player_epochs.lock().unwrap();for player in players{*epochs.entry(player.clone()).or_default()+=1;}}
 pub fn player_revoked(&self,player:&str)->bool{self.revoked_players.lock().unwrap().contains(player)}
 pub fn tokens(&self)->Vec<MatchLease>{self.leases.lock().unwrap().values().cloned().collect()}
 pub fn token(&self,id:&str)->Option<MatchLease>{self.leases.lock().unwrap().get(id).cloned()}
 pub fn register_committed(&self,lease:MatchLease){self.leases.lock().unwrap().insert(lease.match_id.clone(),lease);}
 pub async fn release_one(&self,pool:&PgPool,id:&str){
  let removed=self.leases.lock().unwrap().remove(id);
  if let Some(lease)=removed{
   let _=tokio::time::timeout(std::time::Duration::from_secs(2),sqlx::query("UPDATE meow_writer_leases SET expires_at=clock_timestamp() WHERE match_id=$1 AND owner=$2 AND token=$3").bind(&lease.match_id).bind(&lease.owner).bind(lease.token).execute(pool)).await;
  }
 }
 pub async fn claim(&self,pool:&PgPool,id:&str)->Result<bool,sqlx::Error>{let lease=acquire(pool,id,&self.owner).await?;if let Some(lease)=lease{self.leases.lock().unwrap().insert(id.into(),lease);Ok(true)}else{Ok(false)}}
 pub async fn reclaim_own_untracked(&self,pool:&PgPool,id:&str)->Result<Option<MatchLease>,sqlx::Error>{
  if self.leases.lock().unwrap().contains_key(id){return Ok(None);}
  let row=sqlx::query("SELECT token FROM meow_writer_leases WHERE match_id=$1 AND owner=$2 AND expires_at>clock_timestamp()").bind(id).bind(&self.owner).fetch_optional(pool).await?;
  let Some(row)=row else{return Ok(None);};
  let lease=MatchLease{match_id:id.into(),owner:self.owner.clone(),token:row.get("token")};
  self.leases.lock().unwrap().insert(id.into(),lease.clone());
  Ok(Some(lease))
 }
 pub async fn renew_all(&self,pool:&PgPool)->Result<Vec<String>,sqlx::Error>{let current=self.leases.lock().unwrap().clone();let mut lost=Vec::new();for(id,lease)in current{if !renew(pool,&lease).await?{let mut leases=self.leases.lock().unwrap();if leases.get(&id).is_some_and(|current|current.token==lease.token&&current.owner==lease.owner){leases.remove(&id);lost.push(id);}}}Ok(lost)}
 pub async fn route(&self,pool:&PgPool,id:&str)->Result<Option<MatchLease>,sqlx::Error>{let lease=self.leases.lock().unwrap().get(id).cloned();let Some(lease)=lease else{return Ok(None)};let live=guard_read(pool,&lease).await?;if live{Ok(Some(lease))}else{let mut leases=self.leases.lock().unwrap();if leases.get(id).is_some_and(|current|current.token==lease.token&&current.owner==lease.owner){leases.remove(id);}Ok(None)}}
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn player_epoch_survives_recovery(){let r=WriterRegistry::new("epoch-test".into());let players=vec!["owner".to_string()];let before=r.player_epoch("owner");r.revoke_players(&players);assert!(r.player_revoked("owner"));r.allow_players(&players);assert!(!r.player_revoked("owner"));assert_ne!(before,r.player_epoch("owner"));assert_eq!(r.player_epoch("other"),0);}

 #[tokio::test]#[ignore="new isolated PostgreSQL writer registry"]async fn own_writer_registry_routing(){
 let pool=PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();migrate(&pool).await.unwrap();let a=WriterRegistry::new("registry-A".into());let b=WriterRegistry::new("registry-B".into());assert!(a.claim(&pool,"registry-match").await.unwrap());assert!(!b.claim(&pool,"registry-match").await.unwrap());assert!(a.route(&pool,"registry-match").await.unwrap().is_some());assert!(b.route(&pool,"registry-match").await.unwrap().is_none());assert!(a.renew_all(&pool).await.unwrap().is_empty());sqlx::query("UPDATE meow_writer_leases SET expires_at=clock_timestamp()-interval '1 second' WHERE match_id='registry-match'").execute(&pool).await.unwrap();assert!(b.claim(&pool,"registry-match").await.unwrap());assert_eq!(a.renew_all(&pool).await.unwrap(),vec!["registry-match".to_string()]);assert!(a.route(&pool,"registry-match").await.unwrap().is_none());assert!(b.route(&pool,"registry-match").await.unwrap().is_some());pool.close().await;println!("REGISTRY PASS: per-match claims, renewal, takeover removes old route, current route validates PG authority. No network routing yet.");
 }
 #[tokio::test]#[ignore="new isolated PostgreSQL experimental lease only"]async fn own_lease_fencing_api(){
 let pool=PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();migrate(&pool).await.unwrap();let(a,b)=tokio::join!(acquire(&pool,"lease-api-match","instance-a"),acquire(&pool,"lease-api-match","instance-b"));let(a,b)=(a.unwrap(),b.unwrap());assert_ne!(a.is_some(),b.is_some());let first=a.or(b).unwrap();let mut tx=pool.begin().await.unwrap();assert!(guard(&mut tx,&first).await.unwrap());tx.commit().await.unwrap();assert!(renew(&pool,&first).await.unwrap());
 sqlx::query("UPDATE meow_writer_leases SET expires_at=clock_timestamp()-interval '1 second' WHERE match_id=$1").bind(&first.match_id).execute(&pool).await.unwrap();assert!(!renew(&pool,&first).await.unwrap());let mut tx=pool.begin().await.unwrap();assert!(!guard(&mut tx,&first).await.unwrap());tx.rollback().await.unwrap();
 let next=acquire(&pool,&first.match_id,"takeover").await.unwrap().unwrap();assert_eq!(next.token,first.token+1);let mut tx=pool.begin().await.unwrap();assert!(!guard(&mut tx,&first).await.unwrap());assert!(guard(&mut tx,&next).await.unwrap());tx.commit().await.unwrap();assert!(!renew(&pool,&first).await.unwrap());pool.close().await;println!("RUST LEASE API PASS: concurrent acquire, renewal, expiry, takeover token, stale owner guard. NOT AppState integration.");
 }

 #[tokio::test]#[ignore="isolated PG: route() cancelled by timeout while the lease row is locked"]async fn route_does_not_wait_for_held_lease_lock(){
  let url=std::env::var("DATABASE_URL").unwrap();
  let pool=sqlx::postgres::PgPoolOptions::new().max_connections(3).connect(&url).await.unwrap();migrate(&pool).await.unwrap();
  let reg=WriterRegistry::new("route-timeout".into());sqlx::query("DELETE FROM meow_writer_leases WHERE match_id='route-timeout-match'").execute(&pool).await.unwrap();
  assert!(reg.claim(&pool,"route-timeout-match").await.unwrap());
  let lease=reg.leases.lock().unwrap().get("route-timeout-match").cloned().unwrap();
  let mut holder=pool.begin().await.unwrap();assert!(guard(&mut holder,&lease).await.unwrap());
  let mut timed_out=0;for _ in 0..6{if tokio::time::timeout(std::time::Duration::from_millis(300),reg.route(&pool,"route-timeout-match")).await.is_err(){timed_out+=1;}}
  assert_eq!(timed_out,0,"route() is read-only and must not queue behind a held checkpoint row lock");
  holder.rollback().await.unwrap();
  let started=std::time::Instant::now();
  let live=tokio::time::timeout(std::time::Duration::from_secs(2),reg.route(&pool,"route-timeout-match")).await;
  let waited=started.elapsed();
  let idle_tx:i64=sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname=current_database() AND state='idle in transaction'").fetch_one(&pool).await.unwrap();
  println!("ROUTE-TIMEOUT: after release route ok={} waited={:?} idle_in_tx={}",live.as_ref().map(|r|r.is_ok()).unwrap_or(false),waited,idle_tx);
  assert!(live.is_ok(),"route() must recover once the lock is released");assert_eq!(idle_tx,0,"cancelled route() must not leave an open transaction");
 }
}
