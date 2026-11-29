import type { Envelope } from "./messages";

export class SocketService {
  private socket: WebSocket | null = null;
  private listeners: ((env: Envelope) => void)[] = [];
  private messageQueue: string[] = [];

  private disconnected=false;
  private statusListeners:((connected:boolean)=>void)[]=[];
  private reconnect:boolean;
  constructor(url: string, options:{reconnect?:boolean}={}) {
    this.reconnect=options.reconnect!==false;
    this.connect(url);
  }

  private connect(url: string) {
    this.socket = new WebSocket(url);

    this.socket.onopen = () => {
      console.log("WebSocket connected");
      this.statusListeners.forEach(listener=>listener(true));
      while (this.messageQueue.length > 0) {
        const msg = this.messageQueue.shift();
        if (msg) this.socket?.send(msg);
      }
    };

    this.socket.onmessage = (event) => {
      try {
        const env: Envelope = JSON.parse(event.data);
        this.listeners.forEach((l) => l(env));
      } catch (e) {
        console.error("Error parsing WebSocket message:", e);
      }
    };

    this.socket.onclose = () => {
      this.disconnected=true;
      this.messageQueue=[];
      this.statusListeners.forEach(listener=>listener(false));
      if(this.reconnect)setTimeout(() => this.connect(url), 2000);
    };

    this.socket.onerror = (error) => {
      console.error("WebSocket error:", error);
    };
  }

  public close(){this.reconnect=false;this.disconnected=true;this.messageQueue=[];this.socket?.close();}

  public onMessage(listener: (env: Envelope) => void) {
    this.listeners.push(listener);
  }

  public onConnection(listener:(connected:boolean)=>void){this.statusListeners.push(listener);}
  public sendMessage(env: Envelope) {
    if(this.disconnected&&!this.reconnect)return;
    const msg = JSON.stringify(env);
    if (this.socket && this.socket.readyState === WebSocket.OPEN) {
      this.socket.send(msg);
    } else {
      this.messageQueue.push(msg);
    }
  }
}

