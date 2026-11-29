/** Private owner login. Password goes only in a POST body, is cleared on submit, never stored or put in a URL, never retried. */
export function mountPrivatePassword(root:HTMLElement,onSuccess:()=>void){
 const form=document.createElement("form");form.autocomplete="on";
 const l1=document.createElement("label");l1.textContent="Cuenta privada";
 const account=document.createElement("input");account.type="text";account.name="username";account.autocomplete="username";account.maxLength=64;account.required=true;l1.append(account);
 const l2=document.createElement("label");l2.textContent="Contraseña";
 const pw=document.createElement("input");pw.type="password";pw.name="password";pw.autocomplete="current-password";pw.maxLength=128;pw.required=true;l2.append(pw);
 const button=document.createElement("button");button.type="submit";button.textContent="Entrar";
 const status=document.createElement("p");status.setAttribute("role","status");status.textContent="Acceso privado. No crea cuenta ni partida.";
 for(const el of [account,pw])Object.assign(el.style,{display:"block",minHeight:"44px",width:"100%",boxSizing:"border-box",font:"inherit"});Object.assign(button.style,{minHeight:"48px",font:"inherit",marginTop:"16px"});for(const l of [l1,l2])Object.assign(l.style,{display:"block",marginTop:"12px"});form.append(l1,l2,button,status);root.append(form);
 form.onsubmit=async event=>{event.preventDefault();if(button.disabled)return;const account_id=account.value.trim();const password=pw.value;pw.value="";if(!account_id||password.length<12){status.textContent="Cuenta o contraseña con formato inválido.";return;}
 button.disabled=true;status.textContent="Comprobando…";
 try{const response=await fetch("/session/login",{method:"POST",credentials:"same-origin",cache:"no-store",headers:{"Content-Type":"application/json"},body:JSON.stringify({account_id,password}),signal:AbortSignal.timeout(10_000)});
 if(response.status===204){onSuccess();return;}
 status.textContent=response.status===404?"El acceso con contraseña no está habilitado en este servidor.":response.status===429?"Demasiados intentos. Esperá antes de probar otra vez.":response.status===401?"Cuenta o contraseña incorrectas, o cuenta bloqueada unos minutos.":"No se confirmó el acceso. No se reintentó automáticamente.";
 }catch{status.textContent="No se confirmó el acceso. No se reintentó automáticamente.";}finally{button.disabled=false;}
 };
}
