import { describe, it, expect, vi, afterEach } from "vitest";
import { HostedSession, HostedAdmissionError, admissionRetryable, admissionMessage, ADMISSION_RETRY_DELAYS_MS } from "../hostedSession";
import type { Envelope, GameState } from "../messages";
class Wire {
  sent: Envelope[] = []; connected!: (connected: boolean) => void; received!: (env: Envelope) => void;
  sendMessage(env: Envelope) { this.sent.push(env); }
  onConnection(listener: (connected: boolean) => void) { this.connected = listener; }
  onMessage(listener: (env: Envelope) => void) { this.received = listener; }
}
const snapshot = (tick: number): Envelope => ({ sender_id: "match-a", message: { type: "GameState", payload: { tick, entities: [], current_turn: "a" } as GameState } });
function fixture() {
  const wire = new Wire(); const session = new HostedSession("alice", wire);
  const ready = () => { wire.connected(true); wire.received({ sender_id: "alice", message: { type: "match_found", payload: { session_id: "match-a", opponent_name: "bob" } } }); wire.received(snapshot(7)); };
  return { wire, session, ready };
}
const action: Envelope = { sender_id: "alice", message: { type: "Action", payload: { entity_id: "a", action_type: { kind: "EndTurn", data: null } } } };
afterEach(() => { vi.unstubAllGlobals(); vi.useRealTimers(); });
describe("authenticated hosted client", () => {
  it("reads account before opening a socket and refuses missing sessions", async () => {
    const fetcher = vi.fn().mockResolvedValue({ ok: false, status: 401 }); vi.stubGlobal("fetch", fetcher);
    const socket = vi.fn(); vi.stubGlobal("WebSocket", socket);
    await expect(HostedSession.open({ origin: "https://meow.example", protocol: "https:", host: "meow.example" })).rejects.toThrow("Session required");
    expect(socket).not.toHaveBeenCalled(); expect(fetcher.mock.calls[0][1]).toMatchObject({ credentials: "same-origin", cache: "no-store", signal: expect.any(AbortSignal) });
  });
  it("never sends action before confirmed snapshot or for another identity", () => {
    const { wire, session, ready } = fixture(); expect(session.sendMessage(action)).toBe(false); ready();
    expect(session.sendMessage({ ...action, sender_id: "bob" })).toBe(false); expect(wire.sent).toHaveLength(1);
  });
  it("uses confirmed match/tick and blocks double-click until newer state", () => {
    const { wire, session, ready } = fixture(); ready(); expect(session.sendMessage(action)).toBe(true); expect(session.sendMessage(action)).toBe(false);
    expect(wire.sent[1]).toMatchObject({ sender_id: "alice", message: { type: "TurnAction", payload: { match_id: "match-a", expected_tick: 7 } } });
    wire.received(snapshot(7)); expect(session.getPhase()).toBe("pending"); wire.received(snapshot(8)); expect(session.getPhase()).toBe("ready");
  });
  it("disconnect discards uncertain state and requires a fresh session instead of retrying", () => {
    const { wire, session, ready } = fixture(); ready(); session.sendMessage(action); wire.connected(false);
    expect(session.sendMessage(action)).toBe(false); wire.connected(true);
    expect(wire.sent.map((e) => e.message.type)).toEqual(["LabInspect", "TurnAction"]); expect(session.getPhase()).toBe("disconnected");
  });
  it("ignores another match and lower ticks", () => {
    const { wire, session, ready } = fixture(); ready(); session.sendMessage(action);
    wire.received({ ...snapshot(99), sender_id: "match-b" }); wire.received(snapshot(6)); expect(session.getPhase()).toBe("pending");
  });
  it("rejection queries confirmed state instead of replaying", () => {
    const { wire, session, ready } = fixture(); ready(); session.sendMessage(action);
    wire.received({ sender_id: "alice", message: { type: "ActionRejected", payload: { entity_id: "a", code: "StaleTick" } } });
    expect(wire.sent.at(-1)?.message.type).toBe("LabInspect"); expect(session.getPhase()).toBe("syncing"); wire.received(snapshot(7)); expect(session.getPhase()).toBe("ready");
  });
  it("times out an uncertain action without replay and ignores late state", () => {
    vi.useFakeTimers(); const { session, wire, ready } = fixture(); ready(); session.sendMessage(action);
    vi.advanceTimersByTime(10_000); expect(session.getPhase()).toBe("disconnected");
    wire.received(snapshot(8)); expect(session.getPhase()).toBe("disconnected"); expect(wire.sent).toHaveLength(2);
  });
  it("keeps a confirmed terminal outcome stable without a reply timeout", () => {
    vi.useFakeTimers(); const { session, wire, ready } = fixture(); ready();
    wire.received({sender_id:"match-a",message:{type:"GameOver",payload:{winner_id:"alice",score:1}}});
    expect(session.getPhase()).toBe("finished"); vi.advanceTimersByTime(30_000);expect(session.getPhase()).toBe("finished");expect(session.sendMessage(action)).toBe(false);
  });
  it("retains a saved terminal report without enabling a new match", () => {
    const {session,wire}=fixture();wire.connected(true);wire.received({sender_id:"alice",message:{type:"LabReport",payload:{last:{id:"finished-a",outcome:{message:{type:"GameOver",payload:{winner_id:"alice"}}}}}}});expect(session.getPhase()).toBe("finished");expect(session.sendMessage(action)).toBe(false);
  });
  it("bounds connection and inspection waits without reopening", () => {
    vi.useFakeTimers(); const { session, wire } = fixture(); vi.advanceTimersByTime(10_000);
    expect(session.getPhase()).toBe("disconnected"); wire.connected(true); expect(wire.sent).toHaveLength(0);
    const next=fixture(); next.wire.connected(true); vi.advanceTimersByTime(10_000); expect(next.session.getPhase()).toBe("disconnected");
  });
  it("shows no-match state only for successful owner reports", () => {
    const { session, wire } = fixture(); wire.connected(true);
    wire.received({ sender_id: "alice", message: { type: "LabReport", payload: {} } }); expect(session.getPhase()).toBe("idle");
    wire.received({ sender_id: "alice", message: { type: "LabReport", payload: { error: "unavailable" } } }); expect(session.getPhase()).toBe("disconnected");
  });
  it("does not silently expose unintegrated mutations", () => {
    const { session, ready } = fixture(); ready(); expect(session.sendMessage({ sender_id: "alice", message: { type: "Surrender", payload: null } })).toBe(false);
  });
});

describe("read-only admission before transport",()=>{
 for(const state of ["waiting","other_instance","unavailable"]){it(`opens no socket for ${state}`,async()=>{const fetcher=vi.fn().mockResolvedValueOnce({ok:true,json:async()=>({player_id:"alice"})}).mockResolvedValueOnce({ok:true,json:async()=>({state})});vi.stubGlobal("fetch",fetcher);const socket=vi.fn();vi.stubGlobal("WebSocket",socket);await expect(HostedSession.open({origin:"https://meow.example",protocol:"https:",host:"meow.example"})).rejects.toMatchObject({state});expect(socket).not.toHaveBeenCalled();expect(fetcher.mock.calls.map(c=>c[0])).toEqual(["https://meow.example/me","https://meow.example/me/match"]);expect(fetcher.mock.calls.every(c=>!c[1].method||c[1].method==="GET")).toBe(true);});}
 it("rejects ready without durable match ID",async()=>{vi.stubGlobal("fetch",vi.fn().mockResolvedValueOnce({ok:true,json:async()=>({player_id:"alice"})}).mockResolvedValueOnce({ok:true,json:async()=>({state:"ready"})}));const socket=vi.fn();vi.stubGlobal("WebSocket",socket);await expect(HostedSession.open({origin:"https://meow.example",protocol:"https:",host:"meow.example"})).rejects.toMatchObject({state:"unavailable"});expect(socket).not.toHaveBeenCalled();});
});

it("pins inspected match to admission and refuses a different recovered match",()=>{const wire=new Wire();const session=new HostedSession("alice",wire,"admitted-match");wire.connected(true);wire.received({sender_id:"alice",message:{type:"match_found",payload:{session_id:"other-match",opponent_name:"bob"}}});expect(session.getPhase()).toBe("disconnected");expect(wire.sent.map(e=>e.message.type)).toEqual(["LabInspect"]);});

it("opens exactly same-origin transport only after ready admission",async()=>{vi.useFakeTimers();const fetcher=vi.fn().mockResolvedValueOnce({ok:true,json:async()=>({player_id:"alice"})}).mockResolvedValueOnce({ok:true,json:async()=>({state:"ready",match_id:"admitted"})});vi.stubGlobal("fetch",fetcher);const sockets:string[]=[];class BrowserWire{static OPEN=1;readyState=1;onopen:unknown;onmessage:unknown;onclose:unknown;onerror:unknown;constructor(url:string){sockets.push(url);}send(){}close(){}}vi.stubGlobal("WebSocket",BrowserWire);await HostedSession.open({origin:"https://meow.example",protocol:"https:",host:"meow.example"});expect(sockets).toEqual(["wss://meow.example/ws"]);expect(fetcher).toHaveBeenCalledTimes(2);});

describe("admission reasons and bounded retry",()=>{
  const page={origin:"https://meow.example",protocol:"https:",host:"meow.example"};
  const me={ok:true,json:async()=>({player_id:"alice"})};
  const admission=(status:number,body:unknown)=>({ok:status>=200&&status<300,status,json:async()=>body});
  it("keeps the reason from the server and opens no socket",async()=>{
    vi.stubGlobal("fetch",vi.fn().mockResolvedValueOnce(me).mockResolvedValueOnce(admission(200,{state:"unavailable",reason:"not_loaded"})));const socket=vi.fn();vi.stubGlobal("WebSocket",socket);
    const error=await HostedSession.open(page).catch(e=>e);expect(error).toBeInstanceOf(HostedAdmissionError);expect(error.reason).toBe("not_loaded");expect(socket).not.toHaveBeenCalled();
  });
  it("ignores an unknown reason instead of echoing it",async()=>{
    vi.stubGlobal("fetch",vi.fn().mockResolvedValueOnce(me).mockResolvedValueOnce(admission(200,{state:"unavailable",reason:"<script>x</script>"})));
    const error=await HostedSession.open(page).catch(e=>e);expect(error.reason).toBeUndefined();expect(admissionMessage(error)).not.toContain("script");
  });
  it("tells an expired session apart from a temporarily unavailable match",async()=>{
    vi.stubGlobal("fetch",vi.fn().mockResolvedValueOnce(me).mockResolvedValueOnce(admission(401,null)));
    await expect(HostedSession.open(page)).rejects.toThrow("Session required");
    vi.stubGlobal("fetch",vi.fn().mockResolvedValueOnce(me).mockResolvedValueOnce(admission(200,{state:"unavailable",reason:"session_inactive"})));
    await expect(HostedSession.open(page)).rejects.toThrow("Session required");
  });
  it("retries only conditions that can clear, never a blocked writer or a login problem",()=>{
    expect(admissionRetryable(new HostedAdmissionError("other_instance"))).toBe(true);
    expect(admissionRetryable(new HostedAdmissionError("unavailable","lookup_failed"))).toBe(true);
    expect(admissionRetryable(new HostedAdmissionError("unavailable","not_loaded"))).toBe(true);
    expect(admissionRetryable(new HostedAdmissionError("unavailable","writes_blocked"))).toBe(false);
    expect(admissionRetryable(new HostedAdmissionError("unavailable","multiple_active"))).toBe(false);
    expect(admissionRetryable(new HostedAdmissionError("waiting"))).toBe(false);
    expect(admissionRetryable(new Error("Session required"))).toBe(false);
  });
  it("retry budget is finite and short",()=>{expect(ADMISSION_RETRY_DELAYS_MS.length).toBeLessThanOrEqual(3);expect(ADMISSION_RETRY_DELAYS_MS.reduce((a,b)=>a+b,0)).toBeLessThanOrEqual(20000);});
  it("gives a distinct message per reason without naming an unproven cause",()=>{
    const msgs=new Set(["writes_blocked","lookup_failed","not_loaded","multiple_active","no_database"].map(r=>admissionMessage(new HostedAdmissionError("unavailable",r as never))));expect(msgs.size).toBe(5);
    for(const m of msgs){expect(m).toContain("No se abrió conexión de juego");expect(m).not.toMatch(/intact|no se tocó|sin pérdida|a salvo|guardad[ao] (bien|correctamente)/i);}
  });
});
