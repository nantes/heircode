import { describe, it, expect, vi, afterEach } from "vitest";
import { renderHostedRoster, createHostedRoster } from "../hostedRoster";
afterEach(()=>{vi.unstubAllGlobals();document.body.replaceChildren();});
describe("hosted read-only roster",()=>{
 it("renders casualty and lost equipment as text, never HTML",()=>{
  const root=document.createElement("section");renderHostedRoster(root,{player:"alice",units:[{id:1,shape:"<img src=x onerror=alert(1)>",life:"dead"}],last:{id:"m1",outcome:{message:{type:"GameOver",payload:{winner_id:"bob"}}}},last_equipment:[{entity_id:1,chip_id:"c1",ability:"FiloEstocada",destroyed:true}]});
  expect(root.textContent).toContain("Baja permanente");expect(root.textContent).toContain("Chip perdido");expect(root.querySelector("button")).toBeNull();
  // Synthetic avatars are legitimate compositor-generated imgs; the guard is that unit data never becomes HTML.
  for (const img of root.querySelectorAll("img")) { expect(img.className).toMatch(/^meow-synth-/); expect(img.getAttribute("src") ?? "").not.toBe("x"); expect(img.hasAttribute("onerror")).toBe(false); }
 });
 it("rejects a different owner response instead of displaying it",async()=>{
  vi.stubGlobal("fetch",vi.fn().mockResolvedValue({ok:true,json:async()=>({player:"bob",units:[{id:9,shape:"triangle",life:"alive"}]})}));const load=createHostedRoster("alice",document.body);await load.load();expect(document.body.textContent).toContain("No se pudo confirmar");expect(document.body.textContent).not.toContain("#9");
 });
 it("marks cached roster unconfirmed after connection loss",async()=>{
  vi.stubGlobal("fetch",vi.fn().mockResolvedValue({ok:true,json:async()=>({player:"alice",units:[{id:1,shape:"triangle",life:"alive"}]})}));const roster=createHostedRoster("alice",document.body);await roster.load();roster.invalidate();expect(document.body.textContent).toContain("Plantel sin confirmar");expect(document.querySelector("[data-unit-id]")).toBeNull();
 });
 it("does not restore a late in-flight response after invalidation",async()=>{
  let resolve!:(value:unknown)=>void;vi.stubGlobal("fetch",vi.fn().mockReturnValue(new Promise(r=>resolve=r)));const roster=createHostedRoster("alice",document.body);const pending=roster.load();roster.invalidate();resolve({ok:true,json:async()=>({player:"alice",units:[{id:1,shape:"triangle",life:"alive"}]})});await pending;expect(document.body.textContent).toContain("Plantel sin confirmar");expect(document.querySelector("[data-unit-id]")).toBeNull();
 });
 it("shows a successful owner response and prevents concurrent fetches",async()=>{
  const fetcher=vi.fn().mockResolvedValue({ok:true,json:async()=>({player:"alice",units:[{id:1,shape:"triangle",life:"alive"}],club:{day:4,units:[]}})});vi.stubGlobal("fetch",fetcher);const load=createHostedRoster("alice",document.body);await Promise.all([load.load(),load.load()]);expect(fetcher).toHaveBeenCalledTimes(1);expect(document.body.textContent).toContain("#1");expect(document.body.textContent).toContain("Solo consulta");
 });
});
