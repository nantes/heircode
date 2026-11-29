import type { Envelope, GameMessage } from "./messages";
import { SocketService } from "./socket";

export type AdmissionReason="session_inactive"|"writes_blocked"|"no_database"|"lookup_failed"|"not_loaded"|"multiple_active";
const ADMISSION_REASONS:readonly string[]=["session_inactive","writes_blocked","no_database","lookup_failed","not_loaded","multiple_active"];
export class HostedAdmissionError extends Error {
  readonly state:"waiting"|"other_instance"|"unavailable";
  readonly reason?:AdmissionReason;
  constructor(state:"waiting"|"other_instance"|"unavailable",reason?:AdmissionReason) { super(`Admission: ${state}`);this.state=state;this.reason=reason; }
}
/** Only conditions that can clear on their own are retried; a blocked writer or an unknown reason is not. */
export function admissionRetryable(error:unknown):boolean{
  if(!(error instanceof HostedAdmissionError))return false;
  if(error.state==="other_instance")return true;
  return error.state==="unavailable"&&(error.reason==="lookup_failed"||error.reason==="not_loaded"||error.reason===undefined);
}
export const ADMISSION_RETRY_DELAYS_MS:readonly number[]=[2000,5000,10000];
export function admissionMessage(error:HostedAdmissionError):string{
  if(error.state==="waiting")return "Todavía no tenés un encuentro asignado. No se creó ninguna partida.";
  if(error.state==="other_instance")return "Tu encuentro está en otro servidor. No se abrió una conexión de juego.";
  switch(error.reason){
    case "writes_blocked":return "El servidor frenó los guardados. No se abrió conexión de juego. No podemos confirmar el estado de la partida desde acá.";
    case "lookup_failed":return "El servidor no pudo consultar tu partida a tiempo. No se abrió conexión de juego. No se cambió nada desde este navegador.";
    case "not_loaded":return "Tu partida existe pero el servidor todavía no la cargó. No se abrió conexión de juego.";
    case "multiple_active":return "Hay más de un encuentro activo en tu cuenta. No se abrió conexión de juego.";
    case "no_database":return "El servidor no tiene base de datos disponible. No se abrió conexión de juego.";
    default:return "No se pudo comprobar tu encuentro. No se abrió conexión de juego.";
  }
}
export type HostedPhase = "connecting" | "syncing" | "idle" | "ready" | "pending" | "finished" | "disconnected";
interface Transport {
  close?():void;
  sendMessage(env: Envelope): void;
  onMessage(listener: (env: Envelope) => void): void;
  onConnection(listener: (connected: boolean) => void): void;
}

/** One authenticated connection. Never retries a mutation after an uncertain reply. */
export class HostedSession {
  private matchId: string | null = null;
  private tick: number | null = null;
  private phase: HostedPhase = "connecting";
  private messages: ((env: Envelope) => void)[] = [];
  private phases: ((phase: HostedPhase) => void)[] = [];
  private connections: ((connected: boolean) => void)[] = [];
  readonly playerId: string;
  private transport: Transport;
  private expectedMatchId:string|null;
  constructor(playerId: string, transport: Transport,expectedMatchId:string|null=null) {
    this.expectedMatchId=expectedMatchId;
    this.playerId=playerId; this.transport=transport;
    this.setPhase("connecting");
    transport.onConnection((connected) => {
      if (this.phase === "disconnected" && connected) return;
      this.matchId = null;
      this.tick = null;
      this.setPhase(connected ? "syncing" : "disconnected");
      this.connections.forEach((listener) => listener(connected));
      if (connected) this.send({ type: "LabInspect", payload: null });
    });
    transport.onMessage((env) => this.receive(env));
  }
  static async open(page: Pick<Location, "origin" | "protocol" | "host">): Promise<HostedSession> {
    if (page.protocol !== "https:" && page.protocol !== "http:") throw new Error("HTTP origin required");
    const response = await fetch(`${page.origin}/me`, { credentials: "same-origin", cache: "no-store", signal: AbortSignal.timeout(10_000) });
    if (!response.ok) throw new Error(response.status === 401 ? "Session required" : "Account check failed");
    const body: unknown = await response.json();
    if (!body || typeof body !== "object" || !("player_id" in body) || typeof body.player_id !== "string" || !body.player_id.trim()) {
      throw new Error("Invalid account response");
    }
    const admissionResponse=await fetch(`${page.origin}/me/match`,{credentials:"same-origin",cache:"no-store",signal:AbortSignal.timeout(10_000)});
    if(admissionResponse.status===401)throw new Error("Session required");
    if(!admissionResponse.ok)throw new HostedAdmissionError("unavailable");
    const admission:unknown=await admissionResponse.json();
    if(admission&&typeof admission==="object"&&"state" in admission&&admission.state==="unavailable"&&"reason" in admission&&admission.reason==="session_inactive")throw new Error("Session required");
    if(!admission||typeof admission!=="object"||!("state" in admission))throw new HostedAdmissionError("unavailable");
    if(admission.state!=="ready"){const reason=("reason" in admission&&typeof admission.reason==="string"&&ADMISSION_REASONS.includes(admission.reason))?admission.reason as AdmissionReason:undefined;throw new HostedAdmissionError(admission.state==="waiting"||admission.state==="other_instance"?admission.state:"unavailable",admission.state==="unavailable"?reason:undefined);}
    if(!("match_id" in admission)||typeof admission.match_id!=="string"||!admission.match_id.trim())throw new HostedAdmissionError("unavailable");
    const url = `${page.protocol === "https:" ? "wss:" : "ws:"}//${page.host}/ws`;
    return new HostedSession(body.player_id, new SocketService(url, { reconnect: false }),admission.match_id);
  }
  private buffered: Envelope[] = [];
  onMessage(listener: (env: Envelope) => void) {
    this.messages.push(listener);
    const buffered = this.buffered.splice(0);
    queueMicrotask(() => buffered.forEach((env) => listener(env)));
  }
  onConnection(listener: (connected: boolean) => void) { this.connections.push(listener); }
  onPhase(listener: (phase: HostedPhase) => void) { this.phases.push(listener); listener(this.phase); }
  getPhase(): HostedPhase { return this.phase; }
  private deadline: ReturnType<typeof setTimeout> | null = null;
  private setPhase(phase: HostedPhase) {
    if (this.deadline) clearTimeout(this.deadline);
    this.deadline = null;
    this.phase = phase;
    if (phase === "connecting" || phase === "pending" || phase === "syncing") this.deadline = setTimeout(() => {
      // A missing reply is uncertain, never a reason to replay a mutation.
      this.setPhase("disconnected");
    }, 10_000);
    this.phases.forEach((listener) => listener(phase));
  }
  private send(message: GameMessage) { this.transport.sendMessage({ sender_id: this.playerId, message }); }
  sendMessage(env: Envelope): boolean {
    // The authenticated account, never a URL/form/random client id, owns the envelope.
    if (env.sender_id !== this.playerId) return false;
    if (env.message.type === "LabInspect") {
      if (this.phase === "connecting" || this.phase === "disconnected") return false;
      this.setPhase("syncing"); this.send(env.message); return true;
    }
    if (this.phase !== "ready") return false;
    if (env.message.type === "Action") {
      if (!this.matchId || this.tick === null) return false;
      this.setPhase("pending");
      this.send({ type: "TurnAction", payload: { match_id: this.matchId, expected_tick: this.tick, action: env.message.payload } });
      return true;
    }
    // Do not expose legacy queue, surrender or roster mutations until their own
    // confirmation/retry contracts have been integrated. Inspection is safe.
    return false;
  }
  private receive(env: Envelope) {
    const message = env.message;
    if (this.phase === "disconnected") return;
    if (message.type === "match_found") {
      if (env.sender_id !== this.playerId) return;
      if(this.expectedMatchId&&message.payload.session_id!==this.expectedMatchId){this.setPhase("disconnected");this.transport.close?.();return;}
      this.matchId = message.payload.session_id;
      this.tick = null;
      this.setPhase("syncing");
    } else if (message.type === "GameState") {
      if (!this.matchId || env.sender_id !== this.matchId || !Number.isSafeInteger(message.payload.tick) || message.payload.tick < 0) return;
      if (this.tick !== null && message.payload.tick < this.tick) return;
      // A repeated snapshot at the same tick does not acknowledge a pending action.
      const advanced = this.tick === null || message.payload.tick > this.tick;
      this.tick = message.payload.tick;
      if (advanced || this.phase === "syncing") this.setPhase("ready");
    } else if (message.type === "ActionRejected") {
      if (env.sender_id !== this.playerId) return;
      this.setPhase("syncing"); this.send({ type: "LabInspect", payload: null });
    } else if (message.type === "LabReport") {
      if (env.sender_id !== this.playerId) return;
      if (message.payload && typeof message.payload === "object" && "error" in message.payload) this.setPhase("disconnected");
      else if (!this.matchId) this.setPhase(message.payload.last ? "finished" : "idle"); // Roster UI integration is a separate gate.
    } else if (message.type === "GameOver" || message.type === "MatchDraw") {
      if (!this.matchId || env.sender_id !== this.matchId) return;
      this.matchId = null; this.tick = null; this.setPhase("finished");
    } else return;
    if (!this.messages.length) this.buffered = [...this.buffered.slice(-7), env];
    this.messages.forEach((listener) => listener(env));
  }
}
