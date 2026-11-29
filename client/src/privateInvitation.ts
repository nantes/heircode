/** Private one-use entry. No URL credential, storage, analytics or automatic retry. */
export function mountPrivateInvitation(root:HTMLElement,onSuccess:()=>void){
 const form=document.createElement("form");form.autocomplete="off";
 const label=document.createElement("label");label.textContent="Invitación privada";
 const input=document.createElement("input");input.type="password";input.name="invitation";input.autocomplete="off";input.spellcheck=false;input.maxLength=64;input.required=true;label.append(input);
 const button=document.createElement("button");button.type="submit";button.textContent="Entrar con invitación";
 const status=document.createElement("p");status.setAttribute("role","status");status.textContent="Sólo para una invitación ya asignada. No crea cuenta ni partida.";
 Object.assign(input.style,{display:"block",minHeight:"44px",width:"100%",boxSizing:"border-box",font:"inherit"});Object.assign(button.style,{minHeight:"48px",font:"inherit",marginTop:"12px"});form.append(label,button,status);root.append(form);
 form.onsubmit=async event=>{event.preventDefault();if(button.disabled)return;const credential=input.value;input.value="";if(!/^[0-9a-f]{64}$/.test(credential)){status.textContent="La invitación no tiene el formato esperado.";return;}
 button.disabled=true;status.textContent="Comprobando invitación…";
 try{const response=await fetch("/session/exchange",{method:"POST",credentials:"same-origin",cache:"no-store",headers:{"Content-Type":"application/json"},body:JSON.stringify({credential}),signal:AbortSignal.timeout(10_000)});
 if(response.status===204){onSuccess();return;}
 status.textContent=response.status===404?"El acceso por invitación no está habilitado en este servidor.":response.status===429?"Demasiados intentos. Esperá antes de probar otra vez.":response.status===401?"Invitación inválida, vencida o ya usada.":"No se confirmó el acceso. No se reintentó automáticamente.";
 }catch{status.textContent="No se confirmó el acceso. La invitación podría haberse usado. No se reintentó automáticamente.";}finally{button.disabled=false;}
 };
}
