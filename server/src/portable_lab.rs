//! Self-contained private loopback distribution. Same laboratory and PostgreSQL.
use super::*;
use axum::{body::Body,extract::Request,http::{header,StatusCode},middleware::{self,Next},response::{Response,IntoResponse}};
use std::{path::PathBuf,process::{Command,Stdio},time::Duration};
use tokio::sync::Notify;
include!(concat!(env!("OUT_DIR"),"/portable_assets.rs"));
pub struct Runtime{pub pool:sqlx::PgPool,root:PathBuf,pg:PathBuf,listener:std::sync::Mutex<Option<tokio::net::TcpListener>>,origin:String,token:String,checkpoint_url:String,_lock:std::fs::File}
fn command(path:&std::path::Path)->Command{let mut c=Command::new(path);c.stdin(Stdio::null());#[cfg(windows)]{use std::os::windows::process::CommandExt;c.creation_flags(0x08000000);}c}
fn checked(c:&mut Command)->Result<(),Box<dyn std::error::Error>>{let result=c.output()?;if !result.status.success(){return Err(format!("Proceso local falló: {}",String::from_utf8_lossy(&result.stderr)).into())}Ok(())}
fn executable(name:&str)->String{format!("{name}{}",std::env::consts::EXE_SUFFIX)}
impl Drop for Runtime{fn drop(&mut self){let _=command(&self.pg.join("bin").join(executable("pg_ctl"))).args(["stop","-m","fast","-w","-D"]).arg(self.root.join("datos")).output();}}
impl Runtime{
 pub async fn start()->Result<Self,Box<dyn std::error::Error>>{
  let root=std::env::current_exe()?.parent().ok_or("Sin carpeta")?.to_path_buf();let pg=root.join("postgres");let data=root.join("datos");
  runtime_preflight(&pg,cfg!(windows))?;
  dependency_preflight()?;
  // Never attach to an unrelated database or reuse a live distribution.
  let lock=root.join("meow.lock");let lock_file=std::fs::OpenOptions::new().create(true).truncate(false).read(true).write(true).open(&lock)?;lock_file.try_lock().map_err(|_|"Meow ya está abierto. No se abre otra copia de la misma base.")?;
  let result=async {
   let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await?;let origin=format!("http://127.0.0.1:{}",listener.local_addr()?.port());
   if !data.join("PG_VERSION").exists(){if data.exists(){return Err("Datos incompletos. No se borran ni sustituyen automáticamente.".into())}checked(command(&pg.join("bin").join(executable("initdb"))).arg("-D").arg(&data).args(["-U","meow","--auth=trust","--encoding=UTF8","--no-locale"]))?;}
   let reservation=std::net::TcpListener::bind("127.0.0.1:0")?;let port=reservation.local_addr()?.port();drop(reservation);
   let options=postgres_options(port,cfg!(windows));
   if data.join("postmaster.pid").exists(){let status=command(&pg.join("bin").join(executable("pg_ctl"))).arg("status").arg("-D").arg(&data).output()?;if status.status.success(){checked(command(&pg.join("bin").join(executable("pg_ctl"))).args(["stop","-m","fast","-w","-D"]).arg(&data))?;}}
   checked_logged(command(&pg.join("bin").join(executable("pg_ctl"))).arg("-D").arg(&data).arg("-l").arg(root.join("base.log")).args(["-w","start","-o",&options]),&root.join("iniciador.log"))?;
   let pool=sqlx::PgPool::connect(&format!("postgres://meow@127.0.0.1:{port}/postgres")).await?;
   let initialized:bool=sqlx::query_scalar("SELECT to_regclass('public.lab_players') IS NOT NULL").fetch_one(&pool).await?;
   if !initialized{let mut tx=pool.begin().await?;for script in[include_str!("../migrations/20240312_init.sql"),include_str!("../migrations/20240322_rankings.sql"),include_str!("../migrations/20240325_teams_rosters.sql"),include_str!("../lab_schema.sql"),include_str!("../lab_equipment_schema.sql"),include_str!("../lab_practice_fixture.sql")]{sqlx::raw_sql(&script.replace("BEGIN;", "").replace("COMMIT;", "")).execute(&mut *tx).await?;}tx.commit().await?;}
   sqlx::query("CREATE TABLE IF NOT EXISTS lab_checkpoints(match_id TEXT PRIMARY KEY REFERENCES lab_matches(id),payload JSONB NOT NULL)").execute(&pool).await?;
   club::migrate(&pool).await?;club::ensure(&pool,"practice_demo_a").await?;
   let checkpoint_url=format!("postgres://meow@127.0.0.1:{port}/postgres");
   let token=(0..32).map(|_|format!("{:02x}",rand::random::<u8>())).collect::<String>();
   for(key,value)in[("MEOW_LAB","1"),("MEOW_LOADOUT_EXPERIMENT","1"),("MEOW_LAB_EQUIPMENT","1"),("MEOW_LAB_PRACTICE_PLAYER","practice_demo_bot")]{std::env::set_var(key,value);}std::env::remove_var("MEOW_PREVIEW_LOCAL");std::env::remove_var("MEOW_TRIAL_EPHEMERAL");std::env::remove_var("MEOW_LAB_SCENARIO");
   Ok(Self{pool,root:root.clone(),pg:pg.clone(),listener:std::sync::Mutex::new(Some(listener)),origin,token,checkpoint_url,_lock:lock_file})
  }.await;
  if result.is_err(){let _=command(&pg.join("bin").join(executable("pg_ctl"))).args(["stop","-m","fast","-w","-D"]).arg(&data).output();}result
 }
 pub fn checkpoint_store(&self)->CheckpointStore{CheckpointStore::database(self.checkpoint_url.clone())}
 pub async fn restore(&self,state:&Arc<AppState>)->Result<(),String>{
  crate::match_checkpoint::restore(&self.pool,state).await.map(|_|())
 }
 pub async fn serve(&self,app:Router,state:Arc<AppState>)->Result<(),Box<dyn std::error::Error>>{
  let stop=Arc::new(Notify::new());let gate=Gate{token:self.token.clone(),origin:self.origin.clone(),stop:stop.clone(),state:state.clone()};
  let app=app.route("/shutdown",post(shutdown)).fallback(asset).layer(middleware::from_fn_with_state(gate.clone(),gate_request)).layer(axum::Extension(gate));
  let url=format!("{}/?experiment=1&saved_trial=1&lab_player=practice_demo_a&portable_lab=1&token={}",self.origin,self.token);println!("Meow local: {url}\nUsá Guardar y salir de Meow. No cierres esta ventana durante una partida.");
  if !std::env::args().any(|a|a=="--no-browser"){open_browser(&url);}
  let listener=self.listener.lock().unwrap().take().ok_or("Servidor ya iniciado")?;
  let address=listener.local_addr()?;let diagnostic_root=self.root.clone();
  tokio::spawn(async move{
   use tokio::io::{AsyncReadExt,AsyncWriteExt};
   let probe=tokio::time::timeout(Duration::from_secs(5),async{
    let mut stream=tokio::net::TcpStream::connect(address).await?;
    stream.write_all(format!("GET /health HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n").as_bytes()).await?;
    let mut bytes=Vec::new();stream.read_to_end(&mut bytes).await?;
    Ok::<bool,std::io::Error>(bytes.starts_with(b"HTTP/1.1 200")&&bytes.ends_with(b"OK"))
   }).await;
   let text=match probe{Ok(Ok(true))=>"Autoprueba HTTP local: OK".to_string(),other=>format!("Autoprueba HTTP local falló: {other:?}")};
   diagnostic(&diagnostic_root,&text);println!("{text}");
  });
  axum::serve(listener,app).with_graceful_shutdown(async move{tokio::select!{_=stop.notified()=>{},_=tokio::signal::ctrl_c()=>{let _=finish(&state).await;CLOSED.store(true,std::sync::atomic::Ordering::SeqCst);}}}).await?;self.pool.close().await;Ok(())
 }
}
#[derive(Clone)]struct Gate{token:String,origin:String,stop:Arc<Notify>,state:Arc<AppState>}
async fn gate_request(State(g):State<Gate>,req:Request,next:Next)->Response{
 let path=req.uri().path().to_owned();let root=std::env::current_exe().ok().and_then(|p|p.parent().map(|p|p.to_path_buf()));
 if let Some(root)=&root{diagnostic(root,&format!("HTTP recibido {}",path));}
 if req.headers().get(header::HOST).and_then(|x|x.to_str().ok())!=Some(g.origin.trim_start_matches("http://")){return StatusCode::FORBIDDEN.into_response()}
 if !matches!(req.uri().path(),"/"|"/ws"|"/health"|"/shutdown")&&!req.uri().path().starts_with("/assets/"){return StatusCode::NOT_FOUND.into_response()}
 if req.uri().path()=="/ws"&&req.headers().get(header::ORIGIN).and_then(|x|x.to_str().ok())!=Some(g.origin.as_str()){return StatusCode::FORBIDDEN.into_response()}
 if req.method()!=axum::http::Method::GET&&(req.uri().path()!="/shutdown"||req.headers().get("x-meow-token").and_then(|x|x.to_str().ok())!=Some(g.token.as_str())||req.headers().get(header::ORIGIN).and_then(|x|x.to_str().ok()).is_some_and(|v|v!=g.origin)){return StatusCode::FORBIDDEN.into_response()}
 let response=next.run(req).await;
 if let Some(root)=&root{diagnostic(root,&format!("HTTP respuesta {} {}",path,response.status()));}
 response
}
async fn asset(req:Request)->Response{let path=req.uri().path().trim_start_matches('/');let key=if path.is_empty(){"index.html"}else{path};if let Some((_,b,m))=ASSETS.iter().find(|(n,_,_)|*n==key){Response::builder().header(header::CONTENT_TYPE,*m).header(header::CACHE_CONTROL,"no-store").body(Body::from(*b)).unwrap()}else{StatusCode::NOT_FOUND.into_response()}}
async fn finish(state:&Arc<AppState>)->Result<(),String>{let games=state.matches.lock().unwrap().iter().map(|(id,g)|(id.clone(),g.players[0].clone())).collect::<Vec<_>>();for(sid,player)in games{state.process_surrender(Envelope{sender_id:player,message:GameMessage::Surrender},&sid);}for _ in 0..100{let n:i64=sqlx::query_scalar("SELECT count(*) FROM lab_matches WHERE state='active'").fetch_one(state.pool.as_ref().unwrap()).await.map_err(|e|e.to_string())?;if n==0{return Ok(())}tokio::time::sleep(Duration::from_millis(100)).await;}Err("Resultado todavía pendiente. No cerrar.".into())}
async fn shutdown(axum::Extension(g):axum::Extension<Gate>)->Response{if finish(&g.state).await.is_err(){return StatusCode::SERVICE_UNAVAILABLE.into_response()}CLOSED.store(true,std::sync::atomic::Ordering::SeqCst);g.stop.notify_one();StatusCode::OK.into_response()}
#[cfg(windows)]fn open_browser(url:&str){let _=command(std::path::Path::new("rundll32.exe")).args(["url.dll,FileProtocolHandler",url]).spawn();}
#[cfg(not(windows))]fn open_browser(url:&str){let _=Command::new("xdg-open").arg(url).spawn();}

static CLOSED:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
pub async fn wait_closed(){loop{if CLOSED.load(std::sync::atomic::Ordering::SeqCst){return}tokio::time::sleep(Duration::from_millis(50)).await;}}

/// Fail before opening data or starting PostgreSQL when this update lacks its runtime.
fn runtime_preflight(pg:&std::path::Path,windows:bool)->Result<(),Box<dyn std::error::Error>>{
 for name in ["initdb","pg_ctl","postgres"]{let name=if windows{format!("{name}.exe")}else{name.to_string()};let file=pg.join("bin").join(name);if !file.is_file(){return Err(format!("Runtime PostgreSQL incompleto: falta {}. No se inició ni modificó la base. Este ZIP de actualización no incluye PostgreSQL; no borres ni copies datos para intentar repararlo.",file.display()).into())}}
 Ok(())
}
/// All startup failures must leave evidence even when Explorer closes the console.
pub fn startup_failure(error:&str){
 let root=std::env::current_exe().ok().and_then(|p|p.parent().map(|p|p.to_path_buf()));
 let text=format!("Meow no pudo abrirse: {error}\nNo borres datos, locks ni postgres. No se confirma que la partida haya cambiado.\n");
 let detail=if let Some(root)=root{let path=root.join("ERROR-ARRANQUE.txt");match std::fs::write(&path,&text){Ok(())=>format!("{text}\nDetalle conservado en {}",path.display()),Err(e)=>format!("{text}\nNo se pudo escribir el diagnóstico: {e}")}}else{text};
 eprintln!("{detail}");
 #[cfg(windows)]{
  use std::os::windows::ffi::OsStrExt;
  #[link(name="user32")]unsafe extern "system"{fn MessageBoxW(window:*mut std::ffi::c_void,text:*const u16,title:*const u16,flags:u32)->i32;}
  let message=std::ffi::OsStr::new(&detail).encode_wide().chain(Some(0)).collect::<Vec<_>>();let title=std::ffi::OsStr::new("Meow: error de arranque").encode_wide().chain(Some(0)).collect::<Vec<_>>();unsafe{MessageBoxW(std::ptr::null_mut(),message.as_ptr(),title.as_ptr(),0x10);}
 }
}
#[cfg(test)]mod runtime_preflight_tests{use super::*;#[test]fn missing_runtime_has_actionable_error_without_creating_data(){let root=std::env::temp_dir().join(format!("meow-missing-runtime-{}",std::process::id()));let e=runtime_preflight(&root.join("postgres"),true).unwrap_err().to_string();assert!(e.contains("initdb.exe"));assert!(!root.exists());}#[test]fn checks_all_three_runtime_programs(){let root=std::env::temp_dir().join(format!("meow-partial-runtime-{}",std::process::id()));let bin=root.join("bin");std::fs::create_dir_all(&bin).unwrap();std::fs::write(bin.join("initdb.exe"),b"fixture").unwrap();assert!(runtime_preflight(&root,true).unwrap_err().to_string().contains("pg_ctl.exe"));std::fs::write(bin.join("pg_ctl.exe"),b"fixture").unwrap();assert!(runtime_preflight(&root,true).unwrap_err().to_string().contains("postgres.exe"));std::fs::write(bin.join("postgres.exe"),b"fixture").unwrap();assert!(runtime_preflight(&root,true).is_ok());std::fs::remove_dir_all(root).unwrap();}}

#[cfg(not(windows))]fn dependency_preflight()->Result<(),Box<dyn std::error::Error>>{Ok(())}
#[cfg(windows)]fn dependency_preflight()->Result<(),Box<dyn std::error::Error>>{
 use std::os::windows::ffi::OsStrExt;
 #[link(name="kernel32")]unsafe extern "system"{fn LoadLibraryExW(name:*const u16,file:*mut std::ffi::c_void,flags:u32)->*mut std::ffi::c_void;fn FreeLibrary(module:*mut std::ffi::c_void)->i32;}
 let mut missing=Vec::new();
 for name in["VCRUNTIME140.dll","VCRUNTIME140_1.dll","MSVCP140.dll"]{let wide=std::ffi::OsStr::new(name).encode_wide().chain(Some(0)).collect::<Vec<_>>();let module=unsafe{LoadLibraryExW(wide.as_ptr(),std::ptr::null_mut(),0x00000800)};if module.is_null(){missing.push(name)}else{unsafe{FreeLibrary(module);}}}
 if missing.is_empty(){Ok(())}else{Err(format!("Faltan dependencias de Windows: {}. No se instalará nada. La base no se ha iniciado ni modificado. Esta candidata necesita revisión antes de usarse.",missing.join(", ")).into())}
}

pub use crate::match_checkpoint::CheckpointStore;

fn postgres_options(port:u16,windows:bool)->String{if windows{format!("-h 127.0.0.1 -p {port} -c max_connections=20")}else{format!("-h 127.0.0.1 -p {port} -c unix_socket_directories='' -c max_connections=20")}}
#[cfg(test)]mod startup_option_tests{use super::*;#[test]fn windows_uses_empty_socket_default_not_shell_single_quotes(){let value=postgres_options(34742,true);assert_eq!(value,"-h 127.0.0.1 -p 34742 -c max_connections=20");assert!(!value.contains("unix_socket"));assert!(!value.contains(char::from(39)));}#[test]fn linux_retains_explicit_no_unix_socket(){assert!(postgres_options(1234,false).contains("unix_socket_directories=''"));}}

// pg_ctl on Windows launches a long-lived CMD that inherits standard handles.
// Never use output()/wait_with_output() here: an inherited pipe may never reach
// EOF until the database is stopped, even after pg_ctl has successfully exited.
fn checked_logged(c:&mut Command,log:&std::path::Path)->Result<(),Box<dyn std::error::Error>>{
 let file=std::fs::OpenOptions::new().create(true).append(true).open(log)?;
 let status=c.stdout(Stdio::from(file.try_clone()?)).stderr(Stdio::from(file)).status()?;
 if !status.success(){return Err(format!("Proceso local falló ({status}). Ver {} y base.log",log.display()).into())}Ok(())
}
#[cfg(all(test,unix))]
mod inherited_handle_tests{
 use super::*;
 #[test]fn detached_descendant_does_not_delay_checked_status(){
  let log=std::env::temp_dir().join(format!("meow-inherited-handle-test-{}.log",std::process::id()));
  let start=std::time::Instant::now();
  checked_logged(Command::new("sh").args(["-c","sleep 2 & exit 0"]),&log).unwrap();
  assert!(start.elapsed()<Duration::from_secs(1),"Waited for inherited handles instead of parent exit");
  let _=std::fs::remove_file(log);
 }
}

fn diagnostic(root:&std::path::Path,text:&str){use std::io::Write;if let Ok(mut f)=std::fs::OpenOptions::new().create(true).append(true).open(root.join("servidor-diagnostico.log")){let _=writeln!(f,"{text}");}}

