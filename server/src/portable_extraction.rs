use axum::{body::Body,extract::{State,Request},http::{StatusCode,header},middleware::{self,Next},response::{Response,IntoResponse},routing::post,Router};
use std::sync::Arc;
use tokio::sync::Notify;
include!(concat!(env!("OUT_DIR"),"/portable_assets.rs"));
#[derive(Clone)]struct Guard{token:String,origin:String,stop:Arc<Notify>}
async fn gate(State(g):State<Guard>,req:Request,next:Next)->Response{
 let expected_host=g.origin.trim_start_matches("http://");
 if req.headers().get(header::HOST).and_then(|v|v.to_str().ok())!=Some(expected_host){return StatusCode::FORBIDDEN.into_response();}
 if req.method()!=axum::http::Method::GET {
  let origin=req.headers().get(header::ORIGIN).and_then(|v|v.to_str().ok());
  let token=req.headers().get("x-meow-token").and_then(|v|v.to_str().ok());
  if token!=Some(g.token.as_str())||origin.is_some_and(|v|v!=g.origin){return StatusCode::FORBIDDEN.into_response();}
 }
 next.run(req).await
}
async fn asset(req:Request)->Response{let path=req.uri().path();let key=if path=="/"{"index.html"}else{path.trim_start_matches('/')};
 if let Some((_,bytes,mime))=ASSETS.iter().find(|(name,_,_)|*name==key){Response::builder().header(header::CONTENT_TYPE,*mime).header(header::CACHE_CONTROL,"no-store").header(header::CONTENT_SECURITY_POLICY,"default-src 'self' data: blob:; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; connect-src 'self'").body(Body::from(*bytes)).unwrap()}else{StatusCode::NOT_FOUND.into_response()}
}
async fn stop(State(g):State<Guard>)->StatusCode{g.stop.notify_one();StatusCode::OK}
pub async fn run()->Result<(),Box<dyn std::error::Error>>{
 let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await?;let origin=format!("http://127.0.0.1:{}",listener.local_addr()?.port());
 let token=(0..32).map(|_|format!("{:02x}",rand::random::<u8>())).collect::<String>();let stop_signal=Arc::new(Notify::new());let guard=Guard{token:token.clone(),origin:origin.clone(),stop:stop_signal.clone()};
 let app=Router::new().route("/shutdown",post(stop)).with_state(guard.clone()).merge(super::trial_extraction::local_router()).route("/",axum::routing::get(asset)).fallback(asset).layer(middleware::from_fn_with_state(guard,gate));
 let url=format!("{origin}/?experiment=1&extraction=1&portable=1&opening=5&token={token}");
 println!("Meow: ensayo efimero local. Sin guardado. Anticamping apagado.\nCerrar con el boton Salir de Meow del navegador o Ctrl+C.\n{url}");
 if !std::env::args().any(|a|a=="--no-browser"){open_browser(&url);}
 axum::serve(listener,app).with_graceful_shutdown(async move{tokio::select!{_=stop_signal.notified()=>{},_=tokio::signal::ctrl_c()=>{}}}).await?;Ok(())
}
#[cfg(windows)]fn open_browser(url:&str){use std::os::windows::ffi::OsStrExt;let url:Vec<u16>=std::ffi::OsStr::new(url).encode_wide().chain(Some(0)).collect();let verb:Vec<u16>="open\0".encode_utf16().collect();#[link(name="shell32")]unsafe extern "system"{fn ShellExecuteW(hwnd:*mut std::ffi::c_void,operation:*const u16,file:*const u16,parameters:*const u16,directory:*const u16,show:i32)->isize;}unsafe{let result=ShellExecuteW(std::ptr::null_mut(),verb.as_ptr(),url.as_ptr(),std::ptr::null(),std::ptr::null(),1);if result<=32{eprintln!("No se pudo abrir navegador; abrir la direccion local indicada.");}}}
#[cfg(not(windows))]fn open_browser(url:&str){if let Err(e)=std::process::Command::new("xdg-open").arg(url).spawn(){eprintln!("Abrir manualmente la direccion local: {e}");}}
