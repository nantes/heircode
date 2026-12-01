import { effectiveMoveRange, longStride } from "./mutationLabel";
import { hostedSkillInfo, hostedSkillSummary } from "./hostedSkillInfo";
import { mountPrivatePassword } from "./privatePassword";
import { createHostedRoster } from "./hostedRoster";
import { HostedSession, HostedAdmissionError, admissionRetryable, admissionMessage, ADMISSION_RETRY_DELAYS_MS } from "./hostedSession";
import { fetchHostedRoster, mountHostedPreparation } from "./hostedPreparation";
import { renderClubPreparationPanel } from "./clubPreparationPanel";
import { addLastMatchReceipt } from "./lastMatchReceipt";
import { socketEndpoint } from "./webEndpoint";
import Phaser from "phaser";
import {clubModeLabel} from "./clubWorkspace";
import {ExtractionSocket} from "./extractionSocket";
import {skillDescriptions,skillRulesNote} from "./skillDescriptions";
import{abilityPreview,abilityRules,combatAvailability,displacementPreview,displacementLabel}from"./preview";
import{observedChanges,alliedConsequences}from"./observations";
import {readTrialChoices,readTrialOrder} from "./preparation";
import type { GameMessage, GameState, SkillType } from "./messages";
import { SocketService } from "./socket";
import { RankingScene } from "./RankingScene";
import { syntheticAvatarElement, registerSyntheticAtlas } from "./syntheticAvatar";

const GRID_SIZE = 48;
const MAP_WIDTH = 12;
const MAP_HEIGHT = 10;
const AUTHENTICATED_CLIENT=import.meta.env.VITE_MEOW_HOSTED==="1"||new URLSearchParams(location.search).get("hosted")==="1";
// Feature flag (OFF by default): arena sprites from the synthetic atlas. Ivan turns it on with ?arenaSynth=1 (persisted in localStorage).
const SYNTH_ARENA=(()=>{try{const on=new URLSearchParams(location.search).get("arenaSynth")==="1"||localStorage.getItem("meow.arenaSynth")==="1";if(new URLSearchParams(location.search).get("arenaSynth")==="1")localStorage.setItem("meow.arenaSynth","1");return on;}catch{return false;}})();
let authenticatedSession:HostedSession|null=null;
const PREVIEW_BUILD=import.meta.env.VITE_MEOW_PREVIEW==="1";
const SAME_ORIGIN_BUILD=PREVIEW_BUILD||import.meta.env.VITE_MEOW_HOSTED==="1";
const LOADOUT_EXPERIMENT=!AUTHENTICATED_CLIENT&&(PREVIEW_BUILD||window.location.hostname === "127.0.0.1") && new URLSearchParams(window.location.search).get("experiment") === "1";
const EXTRACTION_TRIAL=LOADOUT_EXPERIMENT&&window.location.hostname==="127.0.0.1"&&new URLSearchParams(location.search).get("extraction")==="1"&&!new URLSearchParams(location.search).has("saved_trial");
const MOBILE_TRIAL=LOADOUT_EXPERIMENT && window.innerWidth<700;
const SAVED_TRIAL=LOADOUT_EXPERIMENT && new URLSearchParams(window.location.search).get("saved_trial")==="1";
const PORTABLE_PRACTICE=SAVED_TRIAL&&new URLSearchParams(location.search).get("portable_lab")==="1";
const TACTICAL_SCENARIO=window.location.hostname === "127.0.0.1" && new URLSearchParams(window.location.search).get("scenario") === "fortress";

// --- SHADER ---
const fragShader = `
precision mediump float;
uniform sampler2D uMainSampler;
uniform float uFillLevel;
uniform vec3 uFillColor;
varying vec2 outTexCoord;
void main() {
    vec4 textureColor = texture2D(uMainSampler, outTexCoord);
    float threshold = 1.0 - uFillLevel;
    if (textureColor.a > 0.1) {
        if (outTexCoord.y > threshold) {
            gl_FragColor = vec4(uFillColor, textureColor.a);
        } else {
            gl_FragColor = vec4(uFillColor * 0.3, textureColor.a * 0.4);
        }
    } else {
        gl_FragColor = textureColor;
    }
}
`;

export class LiquidPipeline
  extends Phaser.Renderer.WebGL.Pipelines.PostFXPipeline
{
  private _fillLevel: number = 1.0;
  private _fillColor: Phaser.Display.Color = new Phaser.Display.Color(
    255,
    255,
    255,
  );

  constructor(game: Phaser.Game) {
    super({ game, renderTarget: true, fragShader });
  }

  onPreRender() {
    this.set1f("uFillLevel", this._fillLevel);
    this.set3f(
      "uFillColor",
      this._fillColor.redGL,
      this._fillColor.greenGL,
      this._fillColor.blueGL,
    );
  }

  set fillLevel(value: number) {
    this._fillLevel = value;
  }
  set fillColor(color: Phaser.Display.Color) {
    this._fillColor = color;
  }
}

// --- ENTITY SYSTEM ---

type ShapeType = "triangle" | "square" | "circle";

interface Stats {
  hp: number;
  speed: number;
  power: number;
  energy: number;
}

const BASE_STATS: Record<ShapeType, Stats> = {
  triangle: { hp: 80, speed: 140, power: 130, energy: 70 },
  square: { hp: 150, speed: 60, power: 70, energy: 100 },
  circle: { hp: 90, speed: 100, power: 120, energy: 150 },
};

class Entity extends Phaser.GameObjects.Sprite {
  public id: string;
  public shapeType: ShapeType;
  public stats: Stats;
  public currentHp: number;
  public ap: number = 4;
  public gridX: number;
  public gridY: number;
  public progress: number = 0;
  private fx: LiquidPipeline | null = null;
  private canvasHp: Phaser.GameObjects.Graphics | null = null;

  constructor(
    scene: Phaser.Scene,
    id: string,
    gridX: number,
    gridY: number,
    type: ShapeType,
    synth?: { key: string; frame: string } | null,
  ) {
    const texture = synth ? synth.key : `${type}_tex`;
    const x = gridX * GRID_SIZE + GRID_SIZE / 2;
    const y = gridY * GRID_SIZE + GRID_SIZE / 2;
    super(scene, x, y, texture, synth?.frame);

    this.id = id;
    this.shapeType = type;
    this.gridX = gridX;
    this.gridY = gridY;
    this.stats = { ...BASE_STATS[type] };
    this.currentHp = this.stats.hp;

    scene.add.existing(this);
    this.setInteractive();
    if (synth) this.setDisplaySize(GRID_SIZE * 0.9, GRID_SIZE * 0.9);

    if(!synth&&scene.game.renderer.type===Phaser.WEBGL){
      this.setPostPipeline(LiquidPipeline);
      this.fx = this.getPostPipeline(LiquidPipeline) as LiquidPipeline;
      const colors = { triangle: 0xff5555, square: 0x55ff55, circle: 0x5555ff };
      this.fx.fillColor = Phaser.Display.Color.IntegerToColor(colors[type]);
    }else{
      this.canvasHp=scene.add.graphics().setDepth(76);
      this.once("destroy",()=>{this.canvasHp?.destroy();this.canvasHp=null;});
    }
    this.updateVisualHp();
  }

  takeDamage(amount: number) {
    this.currentHp = Math.max(0, this.currentHp - amount);
    this.updateVisualHp();

    // Flash blanco
    this.setTint(0xffffff);
    this.scene.time.delayedCall(100, () => this.clearTint());

    // Hit spark particles
    for (let i = 0; i < 5; i++) {
      const spark = this.scene.add.circle(
        this.x + (Math.random() - 0.5) * 30,
        this.y + (Math.random() - 0.5) * 30,
        Phaser.Math.Between(2, 4),
        0xffffff,
      );
      this.scene.tweens.add({
        targets: spark,
        alpha: 0,
        scale: 0,
        duration: 150,
        onComplete: () => spark.destroy(),
      });
    }

    // Screen shake
    this.scene.cameras.main.shake(80, 0.008);

    if (this.currentHp <= 0) {
      // Death explosion
      for (let i = 0; i < 20; i++) {
        const particle = this.scene.add.circle(
          this.x + (Math.random() - 0.5) * 40,
          this.y + (Math.random() - 0.5) * 40,
          Phaser.Math.Between(3, 8),
          [0xff0000, 0xff6600, 0xffff00][Phaser.Math.Between(0, 2)],
        );
        this.scene.tweens.add({
          targets: particle,
          alpha: 0,
          scale: 0,
          duration: 400,
          onComplete: () => particle.destroy(),
        });
      }
      this.scene.cameras.main.shake(150, 0.015);
      this.scene.cameras.main.flash(100, 0xff0000, 0.4);

      this.scene.tweens.add({
        targets: this,
        alpha: 0,
        scale: 1.5,
        duration: 500,
        onComplete: () => this.destroy(),
      });
    }
  }

  updateVisualHp() {
    const ratio=Phaser.Math.Clamp(this.currentHp / this.stats.hp,0,1);
    if(this.fx)this.fx.fillLevel = ratio;
    if(this.canvasHp){this.canvasHp.clear();if(this.currentHp>0){this.canvasHp.fillStyle(0x111111).fillRect(-21,-29,42,7).fillStyle(0xeeeeee).fillRect(-20,-28,40*ratio,5);}}
  }

  preUpdate(time:number,delta:number){super.preUpdate(time,delta);this.canvasHp?.setPosition(this.x,this.y).setVisible(this.visible&&this.active&&this.currentHp>0);}


  moveTo(gridX: number, gridY: number, spendAp: boolean = true) {
    if (gridX < 0 || gridX >= MAP_WIDTH || gridY < 0 || gridY >= MAP_HEIGHT)
      return false;

    // Solo movemos si la posición realmente cambia para evitar jitter
    if (this.gridX === gridX && this.gridY === gridY) return true;

    if (!spendAp || this.ap > 0) {
      this.gridX = gridX;
      this.gridY = gridY;
      if (spendAp) this.ap--;
      this.scene.tweens.add({
        targets: this,
        x: gridX * GRID_SIZE + GRID_SIZE / 2,
        y: gridY * GRID_SIZE + GRID_SIZE / 2,
        duration: 200,
      });
      return true;
    }
    return false;
  }
}

// --- SCENE ---

export class ArenaScene extends Phaser.Scene {
  private entities: Entity[] = [];
  private synthAtlasKey: string | null = null;

  /** Feature-flagged (OFF by default): arena sprites from the synthetic atlas. Ivan turns it on with ?arenaSynth=1 (or localStorage meow.arenaSynth=1). No effect without combat_genes. */
  private synthFrameFor(id: string): { key: string; frame: string } | null {
    if (!SYNTH_ARENA || !this.synthAtlasKey) return null;
    const frame = `unit-${id}`;
    try {
      if (!this.textures.get(this.synthAtlasKey)?.has(frame)) return null;
    } catch {
      return null;
    }
    return { key: this.synthAtlasKey, frame };
  }

  private ensureSynthAtlas(state: GameState): void {
    if (!SYNTH_ARENA || this.synthAtlasKey || !state.combat_genes) return;
    const units = state.entities
      .filter((s) => state.combat_genes?.[s.id])
      .map((s) => {
        const g = state.combat_genes![s.id];
        return {
          id: s.id,
          shape: s.shape.toLowerCase(),
          genes: { hp: g.hp_gen, speed: g.speed_gen, power: g.power_gen, energy: g.energy_gen },
          chipEquipped: true, // ranked/hosted combat admits equipped adults only
          mutation: g.mutation ?? null,
          stage: "adult" as const,
        };
      });
    if (!units.length) return;
    this.synthAtlasKey = `synth-arena-${units.map((u) => u.id).join("-")}`;
    registerSyntheticAtlas(this, this.synthAtlasKey, units, 96);
  }
  private activeEntity: Entity | null = null;
  private socketService!: SocketService|ExtractionSocket|HostedSession;
  private portalGraphic:Phaser.GameObjects.Graphics|null=null;
  private extractionNote="";
  private recordedExtractions=new Set<string>();
  private extractionDraft:{choices:[SkillType,SkillType,SkillType];order:[number,number,number]}={choices:["FiloEstocada","PlacaFortaleza","OrbeSingularidad"],order:[0,1,2]};
  private clientId: string = (window.location.hostname === "127.0.0.1" ? new URLSearchParams(window.location.search).get("lab_player") : null) || Math.random().toString(36).substring(2, 9);
  public sessionId: string | null = null;
  private waitingForMatch: boolean = true;
  private rivalAway: boolean = false;
  private hostedControlRefresh: Array<()=>void> = [];
  private practiceMode=false;
  private clubReport:Extract<GameMessage,{type:"LabReport"}>["payload"]|null=null;
  private combo: number = 0;
  private comboTimer: Phaser.Time.TimerEvent | null = null;

  private apDots: Phaser.GameObjects.Arc[] = [];
  private pulseIcons: Phaser.GameObjects.Sprite[] = [];
  private instructionText!: Phaser.GameObjects.Text;
  private waitingText!: Phaser.GameObjects.Text;

  // Team panel elements
  private teamPanel!: Phaser.GameObjects.Container;
  private teamUnitCards: Phaser.GameObjects.Container[] = [];
  private synergyIndicators: Phaser.GameObjects.Text[] = [];
  private switchButton!: Phaser.GameObjects.Container;
  private synergyChains!: Phaser.GameObjects.Graphics;

  // Current team info
  private playerUnits: Entity[] = [];
  private teamName(st:any=this.authoritativeState):string{const t=(st?.teams||[]).find((t:any)=>t.entities.some((e:any)=>e.id===st.current_turn));return t&&t.player_id===this.clientId?"Equipo A":"Equipo B";}
  private perspective(st:any=this.authoritativeState):string{if(import.meta.env.VITE_MEOW_HOTSEAT!=="1"||!st)return this.clientId;const t=(st.teams||[]).find((t:any)=>t.entities.some((e:any)=>e.id===st.current_turn));return t?t.player_id:this.clientId;}
  private authoritativeState: GameState | null = null;
  private clockText!: Phaser.GameObjects.Text;
  private scenarioText!: Phaser.GameObjects.Text;
  private targetId: string | null = null;
  private terrainTarget:{x:number;y:number}|null=null;
  private wallLayer:Phaser.GameObjects.Graphics|null=null;
  private targetText!: Phaser.GameObjects.Text;
  private targetRing!: Phaser.GameObjects.Graphics;
  private pitLayer:Phaser.GameObjects.Graphics|null=null;
  private terrainConsequence:Phaser.GameObjects.Text|null=null;
  private terrainDeaths=new Set<string>();
  private previewLayer:Phaser.GameObjects.Graphics|null=null;
  private previewText:Phaser.GameObjects.Text|null=null;
  private previewLabel="";
  private teamMarkers:Phaser.GameObjects.Graphics|null=null;
  private unitLabels=new Map<string,Phaser.GameObjects.Text>();
  private observationEntries:string[]=[];
  private observationList:HTMLOListElement|null=null;
  private labView = window.location.hostname === "127.0.0.1" && new URLSearchParams(window.location.search).get("lab_view") === "1";

  constructor() {
    super("ArenaScene");
  }

  create() {
    this.drawGrid();
    this.createShapeTextures();
    this.synergyChains = this.add.graphics();

    // Socket init
    if(authenticatedSession)this.clientId=authenticatedSession.playerId;
    this.socketService = authenticatedSession??(EXTRACTION_TRIAL?new ExtractionSocket():new SocketService(
      socketEndpoint(window.location,SAME_ORIGIN_BUILD),
      {reconnect:!LOADOUT_EXPERIMENT},
    ));
    if(LOADOUT_EXPERIMENT)this.socketService.onConnection(connected=>{
      if(connected)return;
      this.waitingForMatch=true;this.sessionId=null;
      document.getElementById("loadout-editor")?.remove();document.getElementById("saved-trial-editor")?.remove();document.getElementById("trial-waiting")?.remove();
      const panel=document.createElement("section");panel.id="connection-lost";Object.assign(panel.style,{position:"fixed",inset:"24px",maxWidth:"480px",height:"fit-content",zIndex:"200",background:"#f4efec",color:"#251f21",padding:"24px",font:"18px sans-serif",borderRadius:"12px"});
      const title=document.createElement("h2");title.textContent="Se cortó la conexión";const note=document.createElement("p");note.textContent="Controles detenidos. Este ensayo no recupera una partida activa. Recargar no confirma una rendición ni garantiza que el encuentro anterior terminó.";const button=document.createElement("button");button.textContent="Recargar para consultar de nuevo";button.type="button";Object.assign(button.style,{minHeight:"48px",padding:"12px"});button.onclick=()=>window.location.reload();panel.append(title,note,button);document.body.append(panel);
    });
    this.setupSocketListeners();
    if(authenticatedSession){
      const panel=document.createElement("section");panel.id="hosted-game-status";panel.setAttribute("role","status");Object.assign(panel.style,{padding:"12px 14px",background:"#1a2333",color:"white",font:"15px/1.45 system-ui",maxWidth:"576px",width:"100%",boxSizing:"border-box",borderRadius:"10px",border:"1px solid #2c3a52"});
      const turnbar=document.createElement("div");turnbar.id="hosted-turn-bar";Object.assign(turnbar.style,{display:"flex",alignItems:"center",gap:"10px"});
      const text=document.createElement("p");text.style.cssText="margin:0;font-weight:700;font-size:16px;flex:1";
      const pips=document.createElement("span");pips.id="hosted-turn-pips";pips.style.cssText="color:#e8c25a;font-size:15px;letter-spacing:3px;flex-shrink:0";
      const reload=document.createElement("button");reload.textContent="\u27F3";reload.title="Consultar cuenta y partida de nuevo";reload.setAttribute("aria-label","Consultar cuenta y partida de nuevo");Object.assign(reload.style,{width:"44px",height:"44px",minWidth:"44px",minHeight:"44px",padding:"0",font:"20px/1 system-ui",background:"#223052",color:"#9fb4dd",border:"1px solid #33456b",borderRadius:"8px",cursor:"pointer",flexShrink:"0"});reload.onclick=()=>location.reload();
      turnbar.append(text,pips,reload);
      const bars=document.createElement("div");bars.id="hosted-game-bars";Object.assign(bars.style,{display:"grid",gridTemplateColumns:"repeat(auto-fit,minmax(150px,1fr))",gap:"8px",marginTop:"10px"});
      panel.append(turnbar,bars);document.getElementById("app")?.prepend(panel);
      authenticatedSession.onPhase(phase=>{text.textContent=({connecting:"Conectando cuenta…",syncing:"Consultando la partida confirmada…",idle:"Sin partida activa.",ready:"Partida confirmada.",pending:"Esperando confirmación…",finished:"Encuentro terminado. Consultá las consecuencias abajo.",disconnected:"Sin conexión. Controles detenidos."})[phase];if(phase!=="ready")pips.textContent="";});
    }

    if(AUTHENTICATED_CLIENT){ /* The session inspects after socket authentication. */ }
    else if(SAVED_TRIAL)this.socketService.sendMessage({sender_id:this.clientId,message:{type:"LabInspect",payload:null}});
    else if (LOADOUT_EXPERIMENT && !this.labView) this.showLoadoutEditor();
    else this.socketService.sendMessage({sender_id:this.clientId,message:this.labView ? {type:"LabInspect",payload:null} : {type:"matchmaking_join",payload:{mode:"season"}}});

    this.setupUI();
    if(authenticatedSession){const details=document.createElement("details");const summary=document.createElement("summary");summary.textContent="Ver plantel guardado (solo consulta)";summary.style.cursor="pointer";Object.assign(details.style,{padding:"12px",background:"#202833",width:"100%",boxSizing:"border-box"});details.append(summary);document.getElementById("app")!.append(details);const roster=createHostedRoster(this.clientId,details);void roster.load();authenticatedSession.onPhase(phase=>{if(phase==="finished")void roster.load();if(phase==="disconnected"){roster.invalidate();this.targetText?.setText("Último tablero recibido, sin confirmar conexión. Controles detenidos.");for(const b of document.querySelectorAll<HTMLButtonElement>("#hosted-game-targets button"))b.disabled=true;}});}
    if(AUTHENTICATED_CLIENT){this.waitingText?.setText("SIN PARTIDA CONFIRMADA");
      const help=document.createElement("section");help.id="hosted-skill-help";Object.assign(help.style,{padding:"10px 12px",font:"15px/1.5 system-ui",boxSizing:"border-box",width:"100%",overflowWrap:"anywhere",background:"#1a2333",border:"1px solid #2c3a52",borderRadius:"10px",color:"#e8ecf4",marginTop:"8px"});
      const refreshHelp=()=>{const info=hostedSkillSummary(this.authoritativeState,this.perspective(),this.targetId);help.replaceChildren();
        if(info.name){const title=document.createElement("div");title.textContent=info.name;title.style.cssText="font-weight:700;font-size:15px;margin-bottom:6px";
        const badges=document.createElement("div");Object.assign(badges.style,{display:"flex",gap:"6px",flexWrap:"wrap",marginBottom:"6px"});
        for(const btext of [`${info.cost} AP`,`alcance ${info.range??"propio"}`,...(info.cooldownTurns?[`espera ${info.cooldownTurns}`]:[])]){const badge=document.createElement("span");badge.textContent=btext;Object.assign(badge.style,{background:"#223052",border:"1px solid #33456b",color:"#9fb4dd",borderRadius:"6px",padding:"1px 8px",fontSize:"12px"});badges.append(badge);}
        const skillStatus=document.createElement("div");skillStatus.textContent=info.status;skillStatus.style.cssText="font-size:13px;color:#93a4c4;margin-bottom:4px";
        const det=document.createElement("details");const sum=document.createElement("summary");sum.textContent="Detalle completo";sum.style.cssText="cursor:pointer;font-size:13px;color:#9fb4dd";const full=document.createElement("p");full.textContent=info.full;full.style.cssText="margin:6px 0 0;font-size:13px;color:#93a4c4";det.append(sum,full);
        help.append(title,badges,skillStatus,det);}
        else {const line=document.createElement("p");line.textContent=info.full;line.style.cssText="margin:0;font-size:13px;color:#93a4c4";help.append(line);}};authenticatedSession?.onMessage(refreshHelp);help.addEventListener("meow:refresh-skill",()=>refreshHelp());
      const controls=document.createElement("section");controls.id="hosted-game-controls";Object.assign(controls.style,{display:"flex",flexDirection:"column",gap:"8px",padding:"10px 12px",boxSizing:"border-box",width:"100%"});
      const combatBtns:Record<string,HTMLButtonElement>={};
      for(const [label,key] of [["↑","ArrowUp"],["↓","ArrowDown"],["←","ArrowLeft"],["→","ArrowRight"],["Atacar"," "],["Q","q"],["E","e"],["Terminar turno","Enter"]]){const b=document.createElement("button");const lbl=document.createElement("span");lbl.className="btn-label";lbl.textContent=label;b.append(lbl);if(key==="q"||key==="e"){const badge=document.createElement("span");badge.className="btn-badge";Object.assign(badge.style,{float:"right",background:"#e8c25a",color:"#231d10",borderRadius:"6px",padding:"1px 6px",fontSize:"12px",fontWeight:"700",visibility:"hidden"});b.append(badge);}Object.assign(b.style,{minWidth:"48px",minHeight:"48px",font:"16px system-ui"});b.onclick=()=>this.handleCombatKey(key);const refresh=()=>{b.disabled=authenticatedSession?.getPhase()!=="ready"||!this.authoritativeState?.teams?.some(t=>t.player_id===this.perspective()&&t.entities.some(u=>u.id===this.authoritativeState?.current_turn&&u.hp>0))||this.rivalAway;if(this.rivalAway)b.title="Rival desconectado: encuentro en pausa";if(key==="q"||key==="e"){const skill=this.authoritativeState?.equipped_skills?.[this.authoritativeState?.current_turn||""];const equippedKey=skill?.endsWith("Torbellino")||skill?.endsWith("Pulso")||skill?.endsWith("Teleport")?"e":"q";lbl.textContent=skill&&key===equippedKey?`${key.toUpperCase()} · ${skill.replace(/^(Filo|Placa|Orbe)/,"")}`:`${key.toUpperCase()} · sin habilidad`;const badgeEl=b.querySelector<HTMLElement>(".btn-badge");if(badgeEl){const showBadge=!!skill&&key===equippedKey;badgeEl.style.visibility=showBadge?"visible":"hidden";if(showBadge)badgeEl.textContent=`${abilityRules[skill!].cost} AP`;}if(!skill||key!==equippedKey)b.disabled=true;else{const actor=this.authoritativeState?.entities.find(u=>u.id===this.authoritativeState?.current_turn);const cooldown=actor?.skill_cooldowns?.[skill]||0;const cost=abilityRules[skill].cost;b.title=`${skill}: ${cost} AP · alcance ${abilityRules[skill].range??"propio"}${cooldown?` · espera ${cooldown} turno(s)`:""}`;if(cooldown>0||!actor||actor.ap<cost)b.disabled=true;}}};authenticatedSession?.onPhase(refresh);authenticatedSession?.onMessage(refresh);this.hostedControlRefresh.push(refresh);refresh();combatBtns[key]=b;}
      {const moveLabel=document.createElement("div");moveLabel.textContent="MOVIMIENTO";moveLabel.style.cssText="font-size:11px;letter-spacing:2px;color:#8fa3c8;font-weight:700;text-align:center";
      const dpad=document.createElement("div");Object.assign(dpad.style,{display:"grid",gridTemplateColumns:"repeat(3,56px)",gap:"6px",justifyContent:"center"});
      const dpadGap=()=>document.createElement("span");dpad.append(dpadGap(),combatBtns["ArrowUp"],dpadGap(),combatBtns["ArrowLeft"],combatBtns["ArrowDown"],combatBtns["ArrowRight"]);
      for(const k of ["ArrowUp","ArrowDown","ArrowLeft","ArrowRight"])Object.assign(combatBtns[k].style,{background:"#223052",color:"#dbe4f5",border:"1px solid #33456b",borderRadius:"8px",width:"56px",height:"48px"});
      const attack=combatBtns[" "];Object.assign(attack.style,{width:"100%",minHeight:"56px",background:"#e8c25a",color:"#231d10",fontWeight:"700",fontSize:"17px",border:"none",borderRadius:"10px"});
      const caption=document.createElement("div");caption.id="hosted-target-caption";caption.style.cssText="text-align:center;color:#93a4c4;font-size:13px;min-height:16px";caption.textContent="Click rival: elegir objetivo";
      const updCap=()=>{const st=this.authoritativeState;if(this.terrainTarget){const t=this.terrainTarget,w=st?.trial_walls?.find(w=>w.x===t.x&&w.y===t.y&&w.hp>0);caption.textContent=w?`Muro (${w.x},${w.y}) · HP ${w.hp}/30`:"Muro destruido.";}else if(this.targetId){const u=st?.entities.find(e=>e.id===this.targetId);caption.textContent=u&&u.hp>0?`Objetivo #${u.id} · ${u.hp} HP`:"Click rival: elegir objetivo";}else caption.textContent="Click rival: elegir objetivo";};authenticatedSession?.onPhase(updCap);authenticatedSession?.onMessage(updCap);this.hostedControlRefresh.push(updCap);updCap();
      const skillsRow=document.createElement("div");Object.assign(skillsRow.style,{display:"flex",gap:"8px"});
      for(const k of ["q","e"]){const skillBtn=combatBtns[k];Object.assign(skillBtn.style,{flex:"1",background:"#223052",color:"#dbe4f5",border:"1px solid #33456b",borderRadius:"10px",textAlign:"left",padding:"10px 12px",whiteSpace:"nowrap",fontSize:"14px"});skillsRow.append(skillBtn);}
      const endTurn=combatBtns["Enter"];Object.assign(endTurn.style,{width:"100%",background:"transparent",color:"#9fb4dd",border:"1px solid #33456b",borderRadius:"10px"});
      controls.append(moveLabel,dpad,attack,caption,skillsRow,endTurn);}
      document.getElementById("app")?.style.setProperty("overflow","visible","important");const dock=document.createElement("div");dock.id="hosted-game-dock";Object.assign(dock.style,{background:"#161b22",width:"100%",maxWidth:"576px",alignSelf:"center"});const layDock=()=>{const wide=window.innerWidth>=1220;Object.assign(dock.style,wide?{position:"fixed",top:"126px",left:`${Math.round((window.innerWidth+576)/2)+8}px`,width:`${Math.min(360,Math.round((window.innerWidth-576)/2)-16)}px`,maxWidth:"360px",alignSelf:"auto"}:{position:"static",top:"",left:"",width:"100%",maxWidth:"576px",alignSelf:"center"});};layDock();window.addEventListener("resize",layDock);{const guide=document.createElement("section");guide.id="hosted-game-guide";guide.setAttribute("aria-live","polite");Object.assign(guide.style,{background:"#1a2333",color:"#f4efec",font:"14px/1.4 system-ui",padding:"10px 12px",maxWidth:"576px",width:"100%",boxSizing:"border-box",borderRadius:"10px",border:"1px solid #2c3a52"});const goal=document.createElement("p");goal.id="hosted-game-goal";goal.style.margin="0 0 4px";const goalMark=document.createElement("span");goalMark.textContent="◎ ";goalMark.style.color="#e8c25a";const goalText=document.createElement("span");goalText.textContent=import.meta.env.VITE_MEOW_HOTSEAT==="1"?"Prueba local: eliminá a todas las unidades del otro equipo (A o B) antes de perder las tuyas.":"Derrotá a todas las unidades rivales (R) antes de que derroten a las tuyas (T).";goal.append(goalMark,goalText);const how=document.createElement("details");how.id="hosted-game-how";how.open=false;const sum=document.createElement("summary");sum.textContent="Cómo se juega";sum.style.cursor="pointer";const hp=document.createElement("p");hp.style.margin="4px 0 0";hp.textContent="Cada unidad tiene puntos de acción (AP) por turno. Flechas del teclado o botones de flecha: mover 1 casilla (1 AP). Hacé clic en un rival, o usá un botón Objetivo #, para marcarlo. Espacio o Atacar: ataque básico (2 AP, alcance 1). Q / E: habilidad equipada. Enter o Terminar turno: terminar el turno. Los botones de abajo hacen lo mismo.";how.append(sum,hp);guide.append(goal,how);dock.append(guide);}
dock.append(controls,help);document.getElementById("app")?.append(dock);{const hint=document.createElement("p");hint.id="long-move-help";hint.hidden=true;Object.assign(hint.style,{color:"#f4efec",font:"14px system-ui",maxWidth:"576px",margin:"4px 12px"});document.getElementById("app")?.append(hint);const upd=()=>{const id=this.authoritativeState?.current_turn;const n=id&&this.playerUnits.some(u=>u.id===id)?longStride(this.authoritativeState?.combat_genes?.[id]):0;const can=!!id&&effectiveMoveRange(this.authoritativeState?.combat_genes?.[id])>=2;hint.hidden=!can;if(can)hint.textContent=`Mantené Shift y pulsá una flecha para mover ${n} casillas en línea recta (cuesta 1 AP). Sin Shift, 1 casilla.`;};authenticatedSession?.onPhase(upd);authenticatedSession?.onMessage(upd);upd();}
    }
    if(SAVED_TRIAL&&new URLSearchParams(location.search).get("portable_lab")==="1"){const exit=document.createElement("button");exit.id="portable-lab-exit";exit.textContent="Guardar y salir de Meow";exit.style.minHeight="44px";exit.onclick=async()=>{if(exit.dataset.confirm!=="yes"){exit.dataset.confirm="yes";exit.textContent="Confirmar: rendir vivos y cerrar";return;}exit.disabled=true;try{const r=await fetch('/shutdown',{method:'POST',headers:{'X-Meow-Token':new URLSearchParams(location.search).get('token')||''}});if(!r.ok)throw Error();document.body.replaceChildren(Object.assign(document.createElement('p'),{textContent:'Meow cerrado. Datos de prueba conservados. Podés cerrar esta pestaña.'}));}catch{exit.disabled=false;exit.textContent="No se pudo cerrar. Reintentar";}};document.getElementById('app')!.append(exit);}
    if(EXTRACTION_TRIAL&&new URLSearchParams(location.search).get("portable")==="1"){const exit=document.createElement("button");exit.id="portable-exit";exit.textContent="Salir de Meow";exit.style.minHeight="44px";exit.onclick=async()=>{await fetch('/shutdown',{method:'POST',headers:{'X-Meow-Token':new URLSearchParams(location.search).get('token')||''}});document.body.replaceChildren(Object.assign(document.createElement('p'),{textContent:'Meow cerrado. Nada guardado. Podés cerrar esta pestaña.'}));};document.getElementById('app')!.append(exit);}
    if(EXTRACTION_TRIAL){const panel=document.createElement("section");panel.id="extraction-controls";Object.assign(panel.style,{background:"#32263d",color:"white",padding:"12px",maxWidth:"576px",boxSizing:"border-box",font:"16px system-ui"});const note=document.createElement("p");note.id="extraction-status";note.textContent="Extracción efímera: sin guardado. Apertura5/8 experimental; anticamping desactivado.";panel.append(note);for(const[label,run]of[["Salir por portal · 1AP",()=> (this.socketService as ExtractionSocket).extract()],["Paso del rival de práctica",()=> (this.socketService as ExtractionSocket).rival()]]as const){const b=document.createElement("button");b.textContent=label;b.style.minHeight="48px";b.onclick=run;panel.append(b)}document.getElementById("app")!.append(panel);}
    if(LOADOUT_EXPERIMENT)this.setupObservationLog();
    this.clockText=this.add.text(10,MAP_HEIGHT * GRID_SIZE + (LOADOUT_EXPERIMENT ? 78 : 29),"Reloj: turnos propios de cada unidad",{fontSize:"12px",color:"#9cdeff",backgroundColor:"#111111"}).setDepth(80);
    this.targetRing=this.add.graphics().setDepth(80);
    this.targetText=this.add.text(10,MAP_HEIGHT * GRID_SIZE + 8,"Click rival: elegir objetivo",{fontSize:"13px",color:"#ffffff",backgroundColor:"#111111",wordWrap:{width:550}}).setDepth(80);
    this.input.on("gameobjectdown", (_pointer:Phaser.Input.Pointer, obj:Phaser.GameObjects.GameObject) => {
      if (!(obj instanceof Entity) || obj.currentHp<=0 || this.playerUnits.some(e=>e.id===obj.id) || this.waitingForMatch) return;
      this.terrainTarget=null;this.targetId=obj.id;this.targetText.setText(`Objetivo: ${obj.id} | HP ${obj.currentHp}`);const capClick=document.getElementById("hosted-target-caption");if(capClick)capClick.textContent=`Objetivo #${obj.id} · ${obj.currentHp} HP`;
      this.targetRing.clear().lineStyle(3,0xffffff).strokeCircle(obj.x,obj.y,21);
    });

    if(LOADOUT_EXPERIMENT)this.input.on("pointerdown",(pointer:Phaser.Input.Pointer)=>{
      const x=Math.floor(pointer.worldX/GRID_SIZE),y=Math.floor(pointer.worldY/GRID_SIZE);const wall=this.authoritativeState?.trial_walls?.find(w=>w.hp>0&&w.x===x&&w.y===y);if(!wall)return;
      this.terrainTarget={x,y};this.targetId=null;this.targetText.setText(`Muro (${x},${y}) · HP ${wall.hp}/30 · Ataque:2AP, daño20`);this.targetRing.clear().lineStyle(3,0xffffff).strokeRect(x*GRID_SIZE+2,y*GRID_SIZE+2,GRID_SIZE-4,GRID_SIZE-4);
    });
    const rankingBtn = this.add
      .text((TACTICAL_SCENARIO || LOADOUT_EXPERIMENT) ? 600 : MAP_WIDTH * GRID_SIZE - 70, LOADOUT_EXPERIMENT ? 810 : TACTICAL_SCENARIO ? 490 : 20, "RANKING", {
        fontSize: "14px",
        color: "#ffff00",
        backgroundColor: "#222222",
        padding: { x: 5, y: 3 },
      })
      .setInteractive({ useHandCursor: true });

    if(PREVIEW_BUILD||AUTHENTICATED_CLIENT)rankingBtn.setVisible(false).disableInteractive();
    rankingBtn.on("pointerdown", () => {
      this.scene.start("RankingScene");
    });

    const surrenderBtn = this.add.text((TACTICAL_SCENARIO || LOADOUT_EXPERIMENT) ? 750 : 420, LOADOUT_EXPERIMENT ? 810 : TACTICAL_SCENARIO ? 490 : 54, "RENDIRSE", {
      fontSize: "14px", color: "#ffffff", backgroundColor: "#713232", padding: { x: 8, y: 5 },
    }).setInteractive({ useHandCursor: true }).setDepth(90);
    surrenderBtn.on("pointerdown", () => {
      if (this.waitingForMatch || !this.sessionId) return;
      if (window.confirm(LOADOUT_EXPERIMENT ? (SAVED_TRIAL ? "Rendirse termina el encuentro local. Solo sobreviven los vivos; se guarda el resultado en el laboratorio. Sin premios ni penalización de recompensas. ¿Rendirse?" : "Rendirse termina este ensayo. No modifica criaturas guardadas ni concede premios o penalizaciones. ¿Rendirse?") : "Rendirse salva solo a los vivos. Los muertos no vuelven.\nPrototipo: roster sin persistir y penalización de recompensas pendiente de balance. ¿Rendirse?")) {
        this.socketService.sendMessage({sender_id: this.clientId, message: {type: "Surrender", payload: null}});
      }
    });

    this.input.keyboard?.on("keydown", (event: KeyboardEvent) => {
      if(event.repeat) return;
      if(event.target instanceof HTMLElement&&event.target.closest("button,input,select,textarea,[contenteditable=true]"))return;
      if(["ArrowUp","ArrowDown","ArrowLeft","ArrowRight"," "].includes(event.key))event.preventDefault();
      this.handleCombatKey(event.shiftKey&&event.key.startsWith("Arrow")?"Long"+event.key:event.key);
    });
    if(MOBILE_TRIAL)this.setupMobileControls(surrenderBtn);
    if(EXTRACTION_TRIAL||AUTHENTICATED_CLIENT)surrenderBtn.setVisible(false).disableInteractive();
  }

  handleCombatKey(pressedKey:string){
      if(AUTHENTICATED_CLIENT&&authenticatedSession?.getPhase()!=="ready")return;
      if (this.waitingForMatch || !this.activeEntity || !this.playerUnits.some(e => e.id === this.activeEntity!.id)) return;

      if(pressedKey.startsWith("Long")&&this.authoritativeState){const reason=combatAvailability(this.authoritativeState,this.activeEntity.id,this.targetId,pressedKey);if(reason){this.targetText.setText(reason);return;}}
      const longMove=pressedKey.startsWith("Long");if(longMove)pressedKey=pressedKey.slice(4);const stride=longMove?longStride(this.authoritativeState?.combat_genes?.[this.activeEntity.id]):1;
      let moved = false;
      let newX = this.activeEntity.gridX;
      let newY = this.activeEntity.gridY;

      if (pressedKey === "ArrowUp") {
        newY-=stride;
        moved = (LOADOUT_EXPERIMENT||AUTHENTICATED_CLIENT) ? true : this.activeEntity.moveTo(newX, newY);
      }
      if (pressedKey === "ArrowDown") {
        newY+=stride;
        moved = (LOADOUT_EXPERIMENT||AUTHENTICATED_CLIENT) ? true : this.activeEntity.moveTo(newX, newY);
      }
      if (pressedKey === "ArrowLeft") {
        newX-=stride;
        moved = (LOADOUT_EXPERIMENT||AUTHENTICATED_CLIENT) ? true : this.activeEntity.moveTo(newX, newY);
      }
      if (pressedKey === "ArrowRight") {
        newX+=stride;
        moved = (LOADOUT_EXPERIMENT||AUTHENTICATED_CLIENT) ? true : this.activeEntity.moveTo(newX, newY);
      }

      if (moved) {
        this.updateUI();
        this.socketService.sendMessage({
          sender_id: this.clientId,
          message: {
            type: "Action",
            payload: {
              entity_id: this.activeEntity.id,
              action_type: { kind: "Move", data: { x: newX, y: newY } },
            },
          },
        });
      }

      if (pressedKey === "Enter") {
        const entityId = this.activeEntity.id;
        this.socketService.sendMessage({
          sender_id: this.clientId,
          message: {
            type: "Action",
            payload: {
              entity_id: entityId,
              action_type: { kind: "EndTurn", data: null },
            },
          },
        });
      }

      const key=pressedKey.toLowerCase();
      if (key === " " || key === "q" || key === "e") {
        const actor=this.activeEntity;
        if(key===" "&&this.terrainTarget){const {x,y}=this.terrainTarget;this.socketService.sendMessage({sender_id:this.clientId,message:{type:"Action",payload:{entity_id:actor.id,action_type:{kind:"AttackTerrain",data:{x,y}}}}});return;}
        const shape=actor.shapeType;
        const pairs:Record<string,[SkillType,SkillType]>={triangle:["FiloEstocada","FiloTorbellino"],square:["PlacaFortaleza","PlacaPulso"],circle:["OrbeSingularidad","OrbeTeleport"]};
        const requested=key===" "?null:pairs[shape][key==="q"?0:1];
        const equipped=this.authoritativeState?.equipped_skills?.[actor.id];
        if(requested && equipped && requested!==equipped){this.targetText.setText("Habilidad no equipada. No se envió acción.");return;}
        const ownEffect=requested==="PlacaFortaleza"||requested==="FiloTorbellino";
        const target=ownEffect?actor:this.entities.find(e=>e.id===this.targetId && e.currentHp>0 && !this.playerUnits.some(u=>u.id===e.id));
        if (!target) {this.targetText.setText("Elegí un rival vivo con click. No se envió acción.");return;}
        const cost=requested?abilityRules[requested].cost:2;
        const range=requested?abilityRules[requested].range:1;
        const distance=Math.abs(actor.gridX-target.gridX)+Math.abs(actor.gridY-target.gridY);
        if (actor.ap<cost || (range!==null && distance>range)) {
          this.targetText.setText(`No enviado: coste ${cost} AP, rango ${range===null ? "propio" : range}. Objetivo ${target.id}`);return;
        }
        this.socketService.sendMessage({sender_id:this.clientId,message:{type:"Action",payload:{entity_id:actor.id,action_type:key === " " ? {kind:"Attack",data:{target_id:target.id}} : {kind:key === "q" ? "SkillQ" : "SkillE",data:{target_id:target.id}}}}});
        this.targetText.setText(`Solicitado ${key === " " ? "ataque" : key.toUpperCase()}: ${target.id} (${cost} AP)`);
      }
  }

  setupMobileControls(surrenderBtn:Phaser.GameObjects.Text){
    surrenderBtn.setVisible(false);
    const panel=document.createElement("section");panel.id="mobile-combat";Object.assign(panel.style,{color:"#f4efec",background:"#171717",padding:"12px",font:"15px system-ui",lineHeight:"1.5",maxWidth:"576px",boxSizing:"border-box"});
    const status=document.createElement("div");status.id="mobile-combat-status";status.setAttribute("aria-live","polite");panel.append(status);
    const receipt=document.createElement("section");receipt.id="allied-consequence-receipt";receipt.hidden=true;receipt.setAttribute("aria-live","polite");Object.assign(receipt.style,{borderLeft:"4px solid #8ee9ff",padding:"8px 12px",margin:"12px 0",background:"#253239",whiteSpace:"pre-line"});panel.append(receipt);
    const controls=document.createElement("div");Object.assign(controls.style,{display:"grid",gridTemplateColumns:"repeat(3,1fr)",gap:"8px",marginTop:"12px"});
    for(const[key,label]of[["ArrowUp","Arriba"],["ArrowLeft","Izquierda"],["ArrowRight","Derecha"],["ArrowDown","Abajo"],[" ","Ataque"],["q","Q · habilidad"],["e","E · habilidad"],["Enter","Ceder turno"]]){const button=document.createElement("button");button.type="button";button.textContent=label;button.dataset.combatKey=key;Object.assign(button.style,{minHeight:"48px",font:"14px system-ui",touchAction:"manipulation"});button.onclick=()=>this.handleCombatKey(key);controls.append(button)}for(const[key,label]of[["LongArrowUp","↑ 2"],["LongArrowLeft","← 2"],["LongArrowRight","→ 2"],["LongArrowDown","↓ 2"]]){const b=document.createElement("button");b.textContent=label;b.dataset.longMove="1";b.dataset.longKey=key;b.style.minHeight="44px";b.onclick=()=>this.handleCombatKey(key);controls.append(b)}panel.append(controls);
    const note=document.createElement("p");note.textContent="Tocá un rival en el tablero para elegir objetivo. Ataque:2AP, alcance1, daño20. Q/E: solo la habilidad equipada. Ensayo local sin premios.";note.id="mobile-combat-help";panel.append(note);
    const units=document.createElement("div");units.id="mobile-combat-units";panel.append(units);
    const surrender=document.createElement("button");surrender.type="button";surrender.textContent="Rendirse";Object.assign(surrender.style,{minHeight:"48px",marginTop:"16px",padding:"12px"});surrender.onclick=()=>surrenderBtn.emit("pointerdown");if(!EXTRACTION_TRIAL)panel.append(surrender);
    document.getElementById("app")!.append(panel);this.events.once("shutdown",()=>panel.remove());
  }

  updateMobileControls(){
    if(!MOBILE_TRIAL)return;
    if(document.getElementById("trial-result")){const units=document.getElementById("mobile-combat-units");if(units)units.textContent=this.scenarioText?.text||"";const help=document.getElementById("mobile-combat-help");if(help)help.hidden=true;const status=document.getElementById("mobile-combat-status");if(status)status.textContent="Encuentro terminado. Controles detenidos.";document.querySelectorAll<HTMLButtonElement>("[data-combat-key]").forEach(b=>b.disabled=true);return;}
    document.querySelectorAll<HTMLButtonElement>('[data-long-move]').forEach(b=>{b.hidden=!this.activeEntity||(effectiveMoveRange(this.authoritativeState?.combat_genes?.[this.activeEntity.id])<2);b.disabled=!this.activeEntity||!this.authoritativeState||!!combatAvailability(this.authoritativeState,this.activeEntity.id,this.targetId,b.dataset.longKey!);});
    const actor=this.activeEntity;const own=!!actor&&this.playerUnits.some(e=>e.id===actor.id);const status=document.getElementById("mobile-combat-status");if(status)status.textContent=[actor?`${import.meta.env.VITE_MEOW_HOTSEAT==="1"?"Mueve "+this.teamName():own?"Tu turno":"Turno rival"}: #${actor.id} · AP ${actor.ap} · ${this.authoritativeState?.equipped_skills?.[actor.id]||""}`:"Esperando rival",this.targetText?.text==="Click rival: elegir objetivo"?"Tocá un rival: elegir objetivo":this.targetText?.text,this.clockText?.text,this.terrainConsequence?.text,this.previewLabel].filter(Boolean).join(" · ");
    const genes=actor&&this.authoritativeState?.combat_genes?.[actor.id];const help=document.getElementById("mobile-combat-help");if(help&&genes)help.textContent=`Ataque:2AP, alcance1, daño base ${Math.round(20*genes.power_percent/100)} antes de defensa/cobertura. Potencia ${genes.power_percent}%. Movimiento1AP: hasta ${genes.move_range} casillas rectas sin saltar obstáculos ni pozos. Energía: ${genes.max_ap}AP por activación. Q/E: habilidad equipada.`;
    const wallNote=this.authoritativeState?.trial_walls?.length?" Muro: bloquear,30HP; tocar y atacar2AP/20. Escombro: cobertura30%. Empuje contra muro: rompe, daño extra50%. En ensayo.":"";if(status)status.textContent+=wallNote;
    if(status)status.textContent+=" · Tablero: T=tuyo, R=rival, número=orden; *=activo.";
    const terrain=this.authoritativeState?.trial_pits?.length?" · Pozo: X negra. Entrar o ser desplazado allí mata.":"";if(status)status.textContent+=terrain;
    const units=document.getElementById("mobile-combat-units");if(units)units.textContent=this.scenarioText?.text||"Esperando rival local";
    if(units)units.style.whiteSpace="pre-line";
    const enabled=!this.waitingForMatch&&!!this.sessionId&&!!this.activeEntity&&this.playerUnits.some(e=>e.id===this.activeEntity!.id);
    document.querySelectorAll<HTMLButtonElement>("[data-combat-key]").forEach(b=>{
      const key=b.dataset.combatKey!;let reason=enabled&&this.authoritativeState&&actor?combatAvailability(this.authoritativeState,actor.id,this.targetId,key):"No es tu turno";if(this.rivalAway)reason="Rival desconectado: encuentro en pausa";
      if(enabled&&key===" "&&this.terrainTarget&&actor)reason=actor.ap<2?"AP insuficientes":Math.abs(actor.gridX-this.terrainTarget.x)+Math.abs(actor.gridY-this.terrainTarget.y)!==1?"Fuera de alcance":null;
      b.disabled=!!reason;b.title=reason||"Disponible";
      if(key==="q"||key==="e"){const skill=this.authoritativeState?.equipped_skills?.[actor?.id||""];const equippedKey=skill?.endsWith("Torbellino")||skill?.endsWith("Pulso")||skill?.endsWith("Teleport")?"e":"q";b.textContent=skill&&key===equippedKey?`${key.toUpperCase()} · ${skill.replace(/^(Filo|Placa|Orbe)/,"")}`:`${key.toUpperCase()} · no equipada`;}
    });
  }

  update(){if(MOBILE_TRIAL)this.scale.updateBounds();this.updateAbilityPreview();this.updateMobileControls();this.updateTrialIdentity();
    if(AUTHENTICATED_CLIENT){const help=document.getElementById("hosted-skill-help");const text=hostedSkillInfo(this.authoritativeState,this.perspective(),this.targetId);if(help&&help.dataset.rendered!==text){help.dataset.rendered=text;help.dispatchEvent(new Event("meow:refresh-skill"));}}
    // Selection follows the animated target, including a position exchange.
    if(LOADOUT_EXPERIMENT&&this.targetId){const target=this.entities.find(e=>e.id===this.targetId&&e.currentHp>0);this.targetRing?.clear();if(target)this.targetRing?.lineStyle(3,0xffffff).strokeCircle(target.x,target.y,21);}
  }

  updateTrialIdentity(){
    if((!LOADOUT_EXPERIMENT&&!AUTHENTICATED_CLIENT)||!this.authoritativeState)return;
    this.teamMarkers??=this.add.graphics().setDepth(70);this.teamMarkers.clear();
    for(const team of this.authoritativeState.teams||[]){const own=import.meta.env.VITE_MEOW_HOTSEAT==="1"?team.player_id===this.clientId:team.player_id===this.perspective();
      team.entities.forEach((unit,index)=>{const sprite=this.entities.find(e=>e.id===unit.id);if(!sprite)return;
        let label=this.unitLabels.get(unit.id);if(!label){label=this.add.text(0,0,"",{fontSize:"14px",fontFamily:"Arial",fontStyle:"bold",color:own?"#8ee9ff":"#ffc486",backgroundColor:"#111111",padding:{x:2,y:0}}).setDepth(75);this.unitLabels.set(unit.id,label)}
        label.setVisible(sprite.currentHp>0);if(sprite.currentHp<=0)return;
        const active=unit.id===this.authoritativeState!.current_turn&&!this.waitingForMatch;
        this.teamMarkers!.lineStyle(active?3:1,active?0xffdf70:own?0x8ee9ff:0xffc486,1).strokeRect(sprite.x-21,sprite.y-21,42,42);
        label.setText(`${import.meta.env.VITE_MEOW_HOTSEAT==="1"?(own?"A":"B"):own?"T":"R"}${AUTHENTICATED_CLIENT?"#"+unit.id:EXTRACTION_TRIAL?unit.id.split("_unit")[1]:index+1}${active?"*":""}`).setPosition(sprite.x-20,sprite.y+10);
      });
    }
  }

  updateAbilityPreview(){
    if(!LOADOUT_EXPERIMENT)return;
    if(this.terrainTarget){this.previewLayer?.clear();this.previewText?.setText("");this.previewLabel="";return;}
    this.previewLayer??=this.add.graphics().setDepth(1);this.previewLayer.clear();
    if(!this.previewText)this.previewText=this.add.text(10,670,"",{fontSize:"12px",color:"#d7cbaa",wordWrap:{width:550},lineSpacing:3}).setDepth(90);
    const preview=this.authoritativeState&&this.activeEntity&&this.playerUnits.some(e=>e.id===this.activeEntity!.id)?abilityPreview(this.authoritativeState,this.activeEntity.id,this.targetId):null;
    if(!preview||this.waitingForMatch){this.previewLabel="";this.previewText.setText("");return;}
    for(const[x,y]of preview.cells)this.previewLayer.lineStyle(2,preview.reason?0x888888:0xc6ac80,.85).strokeRect(x*GRID_SIZE+3,y*GRID_SIZE+3,GRID_SIZE-6,GRID_SIZE-6);
    const displacement=displacementPreview(this.authoritativeState!,this.activeEntity!.id,this.targetId);
    if(displacement){const color=displacement.pit?0xff6666:0x80e9e1;const line=(from:[number,number],to:[number,number])=>{this.previewLayer!.lineStyle(4,color,.95).lineBetween((from[0]+.5)*GRID_SIZE,(from[1]+.5)*GRID_SIZE,(to[0]+.5)*GRID_SIZE,(to[1]+.5)*GRID_SIZE);this.previewLayer!.lineStyle(3,color,1).strokeCircle((to[0]+.5)*GRID_SIZE,(to[1]+.5)*GRID_SIZE,13);};let previous=displacement.from;for(const cell of displacement.path){line(previous,cell);previous=cell;}if(!displacement.path.length)line(displacement.from,displacement.to);if(displacement.swapFrom&&displacement.swapTo)line(displacement.swapFrom,displacement.swapTo);}
    this.previewLabel=`${preview.skill} · ${preview.cost}AP · ${preview.range===null?"propia":`alcance${preview.range}`} · ${preview.reason||"Alcance y recursos disponibles"}${preview.skill==="OrbeTeleport"&&this.targetId?" · Intercambia las posiciones de quien actúa y el objetivo":""}${preview.allies?.length?` · Incluye aliados: ${preview.allies.join(", ")}`:""}. ${displacementLabel(displacement)} Vista de área y posición, no de daño final.`;
    this.previewText.setText(this.previewLabel);
  }

  setupObservationLog(){
    const panel=document.createElement("details");panel.id="trial-observations";
    Object.assign(panel.style,{maxWidth:"576px",padding:"16px",boxSizing:"border-box",background:"#202020",color:"#f4efec",font:"15px system-ui",lineHeight:"1.5"});
    const summary=document.createElement("summary");summary.textContent="Registro de cambios del encuentro";Object.assign(summary.style,{minHeight:"48px",cursor:"pointer"});
    const note=document.createElement("p");note.textContent="Datos confirmados por el servidor. Posiciones: columna,fila desde 1. No atribuye combos ni recomienda jugadas. Guarda hasta 30 pasos solo durante este encuentro.";
    const list=document.createElement("ol");list.id="trial-observation-list";this.observationList=list;panel.append(summary,note,list);document.getElementById("app")!.append(panel);this.events.once("shutdown",()=>panel.remove());
  }

  recordObservedState(state:GameState){
    const allied=alliedConsequences(this.authoritativeState,state,this.clientId);const receipt=document.getElementById("allied-consequence-receipt");if(receipt&&allied.length){receipt.hidden=false;receipt.textContent=`Tu equipo · último cambio confirmado · paso ${state.tick}\n${allied.join("\n")}\nHechos del estado, sin atribuir causa.`;}
    const changes=observedChanges(this.authoritativeState,state,this.clientId,EXTRACTION_TRIAL);if(!changes.length)return;
    this.observationEntries.unshift(`Paso ${state.tick}. ${changes.join(". ")}`);this.observationEntries=this.observationEntries.slice(0,30);
    this.observationList?.replaceChildren(...this.observationEntries.map(text=>{const item=document.createElement("li");item.textContent=text;item.style.marginBottom="12px";return item}));
  }

  showTrialWaiting(){
    document.getElementById("trial-waiting")?.remove();
    const panel=document.createElement("section");panel.id="trial-waiting";panel.setAttribute("role","status");
    Object.assign(panel.style,{position:"fixed",inset:"20px",maxWidth:"480px",height:"fit-content",zIndex:"100",background:"#f4efec",color:"#251f21",padding:"20px",font:"17px system-ui",borderRadius:"12px"});
    const title=document.createElement("h2");title.textContent="Esperando al otro jugador local";
    const note=document.createElement("p");note.textContent="Abrí otra ventana en esta computadora, elegí habilidades y confirmá en ella. No hay búsqueda de jugadores por internet. Para jugar solo, volvé y elegí práctica automática.";
    const cancel=document.createElement("button");cancel.type="button";cancel.textContent="Cancelar búsqueda y volver a preparar";Object.assign(cancel.style,{minHeight:"48px",padding:"12px",font:"16px system-ui"});
    cancel.onclick=()=>{this.socketService.sendMessage({sender_id:this.clientId,message:{type:"matchmaking_leave",payload:null}});window.location.reload();};
    panel.append(title,note,cancel);document.body.append(panel);cancel.focus({preventScroll:true});this.events.once("shutdown",()=>panel.remove());
  }

  private prepareNextExtraction(){
    const receipt=document.getElementById("allied-consequence-receipt");if(receipt){receipt.hidden=true;receipt.textContent="";}
    this.waitingForMatch=true;this.sessionId=null;this.activeEntity=null;this.playerUnits=[];this.authoritativeState=null;
    this.targetId=null;this.terrainTarget=null;this.previewLabel="";this.terrainDeaths.clear();
    this.tweens.killAll();for(const e of this.entities)e.destroy();this.entities=[];
    for(const label of this.unitLabels.values())label.destroy();this.unitLabels.clear();
    this.targetRing?.clear();this.previewLayer?.clear();this.portalGraphic?.clear();this.teamMarkers?.clear();this.synergyChains?.clear();
    this.scenarioText?.setText("");this.clockText?.setText("");this.targetText?.setText("Click rival: elegir objetivo");this.previewText?.setText("");this.terrainConsequence?.setText("");
    this.recordedExtractions.clear();this.observationEntries=[];this.observationList?.replaceChildren();document.getElementById("observation-back")?.remove();const log=document.querySelector<HTMLDetailsElement>("#trial-observations");if(log)log.open=false;
    const note=document.getElementById("extraction-status");if(note)note.textContent="Preparando otro ensayo. Sin encuentro activo en el cliente. Habilidades y orden conservados; estado anterior descartado al comenzar.";
    const help=document.getElementById("mobile-combat-help");if(help)help.hidden=false;
    this.showLoadoutEditor();this.updateMobileControls();
  }

  showLoadoutEditor() {
    const panel=document.createElement("section");panel.id="loadout-editor";
    Object.assign(panel.style,{position:"fixed",inset:"16px",maxWidth:"540px",maxHeight:"90vh",overflowY:"auto",zIndex:"100",background:"#f4efec",color:"#251f21",padding:"20px",font:"16px sans-serif",borderRadius:"12px"});
    const title=document.createElement("h2");title.textContent="Meow · elegí y experimentá";panel.append(title);
    const note=document.createElement("p");note.textContent=EXTRACTION_TRIAL?"Extracción efímera aislada. Elegí habilidades y orden para probar ayuda y salida. Sin roster guardado, premios ni chips. Anticamping desactivado. Apertura experimental: "+(new URLSearchParams(location.search).get("opening")||"5")+"; la alternativa es5/8.":"Ensayo local de habilidades por individuo. Descubrí las interacciones jugando. No es el sistema final de chips ni modifica criaturas guardadas. El rival ve tus elecciones al comenzar.";panel.append(note);
    let saved:string|null=null;if(!EXTRACTION_TRIAL)try{saved=sessionStorage.getItem("meow-trial-choices")}catch{}
    const choices=EXTRACTION_TRIAL?([...this.extractionDraft.choices]as[SkillType,SkillType,SkillType]):readTrialChoices(saved);const remember=()=>{if(EXTRACTION_TRIAL)return;try{sessionStorage.setItem("meow-trial-choices",JSON.stringify(choices))}catch{}};
    let savedOrder:string|null=null;if(!EXTRACTION_TRIAL)try{savedOrder=sessionStorage.getItem("meow-trial-order")}catch{}
    let order=EXTRACTION_TRIAL?[...this.extractionDraft.order]as[number,number,number]:readTrialOrder(savedOrder);
    const persistence=document.createElement("p");persistence.textContent=EXTRACTION_TRIAL?"Al preparar otro ensayo se conservan habilidades y orden en memoria. Cada encuentro empieza sano y sin efectos anteriores. Recargar o cerrar descarta esta preparación; no usa la preparación del juego guardado ni la de otros ensayos.":"Se recuerdan tus elecciones temporales en esta pestaña para seguir experimentando. No son chips ni criaturas guardadas.";panel.append(persistence);
    const rows:[string,SkillType,SkillType,string,string][]=[
      ["Filo","FiloEstocada","FiloTorbellino",skillDescriptions.FiloEstocada,skillDescriptions.FiloTorbellino],
      ["Placa","PlacaFortaleza","PlacaPulso",skillDescriptions.PlacaFortaleza,skillDescriptions.PlacaPulso],
      ["Orbe","OrbeSingularidad","OrbeTeleport",skillDescriptions.OrbeSingularidad,skillDescriptions.OrbeTeleport]];
    const rules=document.createElement("details");const rulesTitle=document.createElement("summary");rulesTitle.textContent="Reglas de alcance, daño y esperas";rulesTitle.style.minHeight="44px";const rulesText=document.createElement("p");rulesText.textContent=skillRulesNote;rules.append(rulesTitle,rulesText);panel.append(rules);
    const individualName=(i:number)=>`Individuo ${i+1}`;
    const groupFor=(skill:SkillType)=>rows.find(row=>row[1]===skill||row[2]===skill)!;
    rows.forEach((_row,i)=>{
      const field=document.createElement("fieldset");const legend=document.createElement("legend");legend.textContent=individualName(i);field.append(legend);
      const label=document.createElement("label");label.textContent="Forma temporal ";const shape=document.createElement("select");shape.setAttribute("aria-label",`Forma ${individualName(i)}`);Object.assign(shape.style,{minHeight:"44px",padding:"8px"});
      rows.forEach(([name])=>{const option=document.createElement("option");option.value=name;option.textContent=name;shape.append(option)});shape.value=groupFor(choices[i])[0];label.append(shape);field.append(label);
      const options=document.createElement("div");field.append(options);
      const renderSkills=()=>{options.replaceChildren();const[,q,e,qd,ed]=groupFor(choices[i]);[q,e].forEach((skill,j)=>{const label=document.createElement("label");Object.assign(label.style,{display:"block",padding:"12px",lineHeight:"1.4"});const input=document.createElement("input");input.type="radio";input.name="skill-"+i;input.value=skill;input.checked=choices[i]===skill;input.addEventListener("change",()=>{choices[i]=skill;remember()});label.append(input,document.createTextNode(" "+[qd,ed][j]));options.append(label)})};
      if(EXTRACTION_TRIAL)shape.disabled=true;
      shape.onchange=()=>{choices[i]=rows.find(row=>row[0]===shape.value)![1];remember();renderSkills()};renderSkills();panel.append(field);
    });
    if(EXTRACTION_TRIAL){const warning=document.createElement("p");warning.textContent="Extracción efímera aislada. Formas fijas Filo/Placa/Orbe en este corte; elegí habilidades y orden. Apertura de portal: "+(new URLSearchParams(location.search).get("opening")||"5")+" (hipótesis, alternativa5/8). No conecta roster guardado. Usá Comenzar extracción local.";panel.append(warning);}
    const compositionNote=document.createElement("p");compositionNote.textContent=EXTRACTION_TRIAL?"Formas fijas en esta variante aislada.100HPy4AP, sin guardado ni bonos de equipo.":"Podés repetir formas. Todos parten con100HPy4AP, sin bonos automáticos de composición. Estas unidades son temporales: no cambian individuos guardados, genes ni chips.";panel.append(compositionNote);
    const orderPanel=document.createElement("section");orderPanel.id="trial-order";
    const renderOrder=()=>{
      orderPanel.replaceChildren();const title=document.createElement("h3");title.textContent="Orden de activación y salida";orderPanel.append(title);
      const note=document.createElement("p");note.textContent="Actúan tus tres personajes en este orden y después los del rival. También asigna las tres posiciones de salida. Las habilidades siguen en su personaje. El orden queda fijo durante el encuentro.";orderPanel.append(note);
      order.forEach((id,slot)=>{const row=document.createElement("div");Object.assign(row.style,{display:"grid",gridTemplateColumns:"1fr 1fr",gap:"8px",alignItems:"center",marginBottom:"18px",paddingBottom:"12px",borderBottom:"1px solid #c8c0bb"});const label=document.createElement("span");label.style.gridColumn="1 / -1";label.textContent=`${slot+1}. ${individualName(id)} · ${groupFor(choices[id])[0]} · ${choices[id]}`;row.append(label);
        for(const[delta,text]of[[-1,"Antes"],[1,"Después"]]as const){const move=document.createElement("button");move.type="button";move.textContent=text;move.setAttribute("aria-label",`${text} ${individualName(id)}`);move.disabled=slot+delta<0||slot+delta>2;Object.assign(move.style,{minHeight:"44px",padding:"10px"});move.onclick=()=>{const next=[...order]as[number,number,number];[next[slot],next[slot+delta]]=[next[slot+delta],next[slot]];order=next;if(!EXTRACTION_TRIAL)try{sessionStorage.setItem("meow-trial-order",JSON.stringify(order))}catch{}renderOrder()};row.append(move)}orderPanel.append(row);
      });
    };panel.append(orderPanel);renderOrder();panel.addEventListener("change",renderOrder);
    const button=document.createElement("button");button.type="button";button.textContent=EXTRACTION_TRIAL?"Comenzar extracción local":"Confirmar y buscar rival local";Object.assign(button.style,{minHeight:"48px",padding:"12px",marginTop:"16px"});button.onclick=()=>{if(EXTRACTION_TRIAL)this.extractionDraft={choices:[...choices],order:[...order]};this.socketService.sendMessage({sender_id:this.clientId,message:{type:"matchmaking_join",payload:{mode:"experiment",loadout:choices,order}}});panel.remove();if(!EXTRACTION_TRIAL)this.showTrialWaiting();};panel.append(button);
    const practice=document.createElement("button");practice.type="button";practice.textContent="Practicar contra rival automático local";Object.assign(practice.style,{minHeight:"48px",padding:"12px",marginTop:"12px"});practice.onclick=()=>{this.socketService.sendMessage({sender_id:this.clientId,message:{type:"PracticeJoin",payload:{loadout:choices,order}}});panel.remove();};if(!EXTRACTION_TRIAL)panel.append(practice);const practiceNote=document.createElement("p");practiceNote.textContent=EXTRACTION_TRIAL?"Rival por pasos con el botón del ensayo. No sabe extraerse. Podés cambiar de variante5/8 en la dirección del ensayo; no son reglas aprobadas.":"Práctica opcional de unidades temporales, sin guardado. Rival simple, mismas reglas y recursos. No prueba balancePvP.";panel.append(practiceNote);document.body.append(panel);
    this.events.once("shutdown",()=>panel.remove());
  }

  updateClubResult(report:Extract<GameMessage,{type:"LabReport"}>["payload"]){
    const section=document.getElementById("club-result-consequences");if(!section||!report.club)return;
    section.replaceChildren();const title=document.createElement("h3");title.textContent=`Plantel guardado · día ${report.club.day}`;section.append(title);
    for(const c of report.last_equipment||[]){const p=document.createElement("p");const unit=report.units?.find(u=>u.id===c.entity_id);p.textContent=`#${c.entity_id}: ${unit?.life==="alive"?"sobrevive":"baja permanente"} · chip ${c.destroyed?"destruido":"conservado"}`;section.append(p);}
    const next=document.createElement("p");next.textContent=`Próximo: ${clubModeLabel(report)} · ${report.club.competition.points===1?"1 punto":report.club.competition.points+" puntos"}. Revisá quién está disponible antes de volver a jugar.`;section.append(next);
    const history=document.createElement("details");const summary=document.createElement("summary");summary.textContent="Cambios recientes del plantel";history.append(summary);for(const line of report.club.journal.slice(0,4)){const p=document.createElement("p");p.textContent=line;history.append(p);}section.append(history);
  }

  showSavedTrialEditor(report:Extract<GameMessage,{type:"LabReport"}>["payload"]){
    const panel = renderClubPreparationPanel(document.body, this.clientId, report, {
      mode: PORTABLE_PRACTICE ? "portable_club" : "local_trial",
      onInspect: () => { this.socketService.sendMessage({ sender_id: this.clientId, message: { type: "LabInspect", payload: null } }); },
      onEquip: (entity_id, chip_id, ability) => {
        this.socketService.sendMessage({ sender_id: this.clientId, message: { type: "LabEquip", payload: { entity_id, chip_id, ability } } });
      },
      onClubAction: (payload) => {
        this.socketService.sendMessage({ sender_id: this.clientId, message: { type: "ClubAction", payload } });
      },
      onSaveLineup: (expected_day, choices) => {
        this.socketService.sendMessage({ sender_id: this.clientId, message: { type: "SaveLineup", payload: { expected_day, choices } } });
      },
      onStartPractice: (choices) => {
        this.socketService.sendMessage({ sender_id: this.clientId, message: { type: "LabPractice", payload: { choices } } });
      },
      onStartTrialJoin: (choices) => {
        this.socketService.sendMessage({ sender_id: this.clientId, message: { type: "TrialJoin", payload: { choices } } });
      },
      onExitPortable: () => document.getElementById("portable-lab-exit")?.click(),
    });
    this.events.once("shutdown",()=>panel.remove());
  }

  setupSocketListeners() {
    this.socketService.onMessage((envelope) => {
      const msg = envelope.message;
      if(msg.type==="ExtractionReport"){
        const r=msg.payload;for(const unit of Object.values(r.extracted)){if(!this.recordedExtractions.has(unit.id)){this.recordedExtractions.add(unit.id);this.observationEntries.unshift(`${unit.id}: extraído con ${unit.hp}HP. Fuera del tablero, no es una baja.`);this.observationEntries=this.observationEntries.slice(0,30);this.observationList?.replaceChildren(...this.observationEntries.map(text=>{const item=document.createElement("li");item.textContent=text;item.style.marginBottom="12px";return item}));}}this.extractionNote=`Extracción efímera · Ronda ${r.round} · Portal ${r.open?"abierto":"cerrado"}. Llegar no extrae: salir cuesta1AP. Anticamping desactivado. Sin guardado. ${r.error?"Rechazado: "+r.error:""} ${Object.values(r.extracted).map(e=>`Extraído ${e.id}: ${e.hp}HP`).join(" · ")}`;
        const note=document.getElementById("extraction-status");if(note)note.textContent=this.extractionNote;
        this.portalGraphic??=this.add.graphics().setDepth(3);this.portalGraphic.clear().lineStyle(4,r.open?0xcfa3ff:0x665577).strokeRect(5*48+5,4*48+5,38,38);
        if(r.receipt){this.waitingForMatch=true;this.activeEntity=null;this.sessionId=null;const result=document.createElement("section");result.id="trial-result";Object.assign(result.style,{position:"fixed",inset:"20px",background:"#211a27",color:"white",padding:"20px",zIndex:"180",overflowY:"auto",font:"17px system-ui"});const title=document.createElement("h2");title.textContent="Ensayo de extracción terminado";const text=document.createElement("p");text.textContent="Sin ganador ni premio automático por salida. Nada guardado. "+r.receipt.units.map(u=>`${u.id}: ${{extracted:"extraído",casualty:"baja",survivor:"superviviente"}[u.classification]||u.classification}, ${u.final_hp}HP`).join(" · ");const b=document.createElement("button");b.textContent="Preparar otro ensayo";b.onclick=()=>{result.remove();this.prepareNextExtraction();};result.append(title,text);const review=document.createElement("button");review.textContent="Revisar cambios de este encuentro";Object.assign(review.style,{minHeight:"48px",marginRight:"8px",marginBottom:"12px"});review.onclick=()=>{const log=document.querySelector<HTMLDetailsElement>("#trial-observations");if(!log)return;result.hidden=true;log.open=true;let back=document.getElementById("observation-back");if(!back){const button=document.createElement("button");button.id="observation-back";button.textContent="Volver al resultado";button.style.minHeight="48px";button.onclick=()=>{result.hidden=false;log.open=false;button.remove();review.focus({preventScroll:true});};log.insertBefore(button,this.observationList);back=button;}log.scrollIntoView({block:"start"});back.focus({preventScroll:true});};result.append(review,b);const exit=document.getElementById("portable-exit");if(exit){const close=document.createElement("button");close.textContent="Salir de Meow";close.style.marginLeft="12px";close.onclick=()=>exit.click();result.append(close);}document.body.append(result);}return;
      }
      if(msg.type==="WallConsequence"){
        if(!this.terrainConsequence)this.terrainConsequence=this.add.text(10,610,"",{fontSize:"14px",color:"#ff9db6",wordWrap:{width:550},lineSpacing:4}).setDepth(90);
        const p=msg.payload;this.terrainConsequence.setText(`Muro (${p.x},${p.y}): ${p.hp>0?`${p.hp}/30HP`:"destruido, queda escombro"}.\n${p.cause==="push"?"Choque por empuje. Daño extra al objetivo.":"Ataque directo al terreno."}`);return;
      }
      if(msg.type==="TerrainConsequence"){
        if(!this.terrainConsequence)this.terrainConsequence=this.add.text(10,610,"",{fontSize:"14px",color:"#ff9db6",wordWrap:{width:550},lineSpacing:4}).setDepth(90);
        const p=msg.payload;this.terrainDeaths.add(p.entity_id);this.terrainConsequence.setText(`#${p.entity_id} cayó en pozo (${p.x},${p.y}).\n${p.cause==="movement"?"Entró al moverse":p.cause==="teleport"?"Llegó por intercambio":"Llegó por desplazamiento"}. Baja por terreno.`);return;
      }
      if(msg.type==="ActionRejected"){
        const code=msg.payload.code;
        if(code==="OpponentDisconnected"||code==="OpponentReconnected"||code==="MatchVoided"||code==="MatchVoidedRestart"){
          const text=code==="OpponentDisconnected"?"Tu rival se desconectó. El encuentro está en pausa: si no vuelve a tiempo, se rinde y ganás vos. Si también faltás vos, se anula sin cambios de ranking.":code==="OpponentReconnected"?"Tu rival volvió. El encuentro sigue.":code==="MatchVoidedRestart"?"Encuentro anulado: el servidor se reinició y no volvieron los dos a tiempo. Sin cambios de ranking.":"Encuentro anulado: ninguno de los dos volvió a tiempo. Sin cambios de ranking.";
          let n=document.getElementById("hosted-rival-notice");if(!n){n=document.createElement("p");n.id="hosted-rival-notice";n.setAttribute("role","status");n.style.cssText="margin:6px 0 0;color:#ffd479;font:15px/1.4 system-ui";document.getElementById("hosted-game-status")?.append(n);}
          n.textContent=code==="OpponentReconnected"?"":text;if(code==="OpponentDisconnected"||code==="OpponentReconnected"||code==="MatchVoided"||code==="MatchVoidedRestart"){this.rivalAway=code!=="OpponentReconnected";this.hostedControlRefresh.forEach(f=>f());}this.targetText?.setText(text);return;
        }
        if(SAVED_TRIAL && msg.payload.entity_id==="preparation"){this.socketService.sendMessage({sender_id:this.clientId,message:{type:"LabInspect",payload:null}});}
        const reasons:Record<string,string>={CheckpointUnavailable:"No se pudo confirmar el guardado. Partida pausada: cerrá el proceso y reabrí para recuperar el último paso durable",PreparationChanged:"Cambió la disponibilidad. Revisá la selección",NotEquipped:"Habilidad no equipada",WrongShape:"La forma no permite esa habilidad",InsufficientAP:"AP insuficientes",OutOfRange:"Objetivo fuera de alcance",InvalidTarget:"Objetivo no válido",NotYourTurn:"No es su turno",EntityDead:"El individuo cayó",TargetDead:"El objetivo cayó",NotYourTurnOrDead:"No es su turno o el individuo cayó",BlockedOrOutside:"Casilla ocupada o fuera del tablero",InvalidMoveOrAP:"Movimiento no válido o AP insuficientes"};
        this.targetText?.setText(`Rechazado #${msg.payload.entity_id}: ${reasons[code]||(code.startsWith("OnCooldown")?"Habilidad en espera":"Acción no válida")}. Sin gasto.`);return;
      }

      if(msg.type==="LabReport"&&AUTHENTICATED_CLIENT){const outcome=msg.payload.last?.outcome.message;if(outcome?.type==="GameOver")this.handleGameOver({winner_id:outcome.payload.winner_id,score:0});else if(outcome?.type==="MatchDraw")this.handleGameOver({winner_id:"",score:0},true);return;}
      if(msg.type==="LabReport" && SAVED_TRIAL && !this.labView){this.clubReport=msg.payload;if(document.getElementById("trial-result")){this.updateClubResult(msg.payload);return;}if(this.sessionId&&!this.waitingForMatch){this.targetText?.setText(msg.payload.equipment_error||"Terminá el encuentro antes de gestionar el plantel");return;}this.showSavedTrialEditor(msg.payload);return;}
      if (msg.type === "LabReport" && this.labView) {
        this.waitingText?.setVisible(false);
        const r=msg.payload;
        const lines=r.error ? ["No se pudo consultar",r.error] : [
          "LABORATORIO · SOLO CONSULTA",`Jugador: ${r.player}`,"Sin cola ni unidades nuevas", "",
          ...(r.units || []).map(u=>`#${u.id} ${u.shape}: ${u.life === "dead" ? "MUERTO" : "VIVO"}`),"",
          r.last ? `Último resultado: ${r.last.outcome.message.type==="MatchDraw"?"EMPATE":r.last.outcome.message.payload.winner_id === this.clientId ? "VICTORIA" : "DERROTA"}` : "Sin resultado confirmado",
          r.last?.outcome.message.payload.surrender ? "Final por rendición" : "",
          `Encuentros activos: ${r.active_matches || 0}`,
          "No reanuda combate activo. No es login.",
        ];
        this.add.rectangle(288,240,560,460,0x111111,1).setDepth(110);
        this.add.text(24,32,lines.join("\n"),{fontSize:"16px",color:"#ffffff",lineSpacing:7,wordWrap:{width:530}}).setDepth(111);
      }
      if (msg.type === "match_found") {
        document.getElementById("saved-trial-editor")?.remove();
        document.getElementById("trial-waiting")?.remove();
        document.getElementById("club-combat-heading")?.remove();if(PORTABLE_PRACTICE&&this.clubReport){const h=document.createElement("p");h.id="club-combat-heading";h.textContent=clubModeLabel(this.clubReport);Object.assign(h.style,{padding:"12px",font:"bold 18px system-ui",background:"#e2ebdf",color:"#203527",margin:"0"});document.getElementById("app")?.prepend(h);}
        this.practiceMode=msg.payload.opponent_name==="Práctica automática local"||msg.payload.opponent_name==="Práctica con equipo guardado";
        if(PORTABLE_PRACTICE&&!MOBILE_TRIAL&&!document.getElementById("club-desktop-surrender")){const b=document.createElement("button");b.id="club-desktop-surrender";b.textContent="Rendirse";Object.assign(b.style,{minHeight:"48px",padding:"12px",margin:"12px",font:"16px system-ui"});b.onclick=()=>{if(!this.waitingForMatch&&window.confirm("Rendirse termina este encuentro. Los vivos sobreviven, las bajas no vuelven y pasa un día para todo el plantel. ¿Rendirse?"))this.socketService.sendMessage({sender_id:this.clientId,message:{type:"Surrender",payload:null}});};document.getElementById("app")?.append(b);}
        this.sessionId = msg.payload.session_id;
        this.waitingForMatch = false;
        if (this.waitingText) this.waitingText.setVisible(false);

        // The authoritative snapshot creates every entity and establishes the turn.
      }

      if (msg.type === "GameState") {
        const state = msg.payload;
        if(LOADOUT_EXPERIMENT)this.recordObservedState(state);
        this.authoritativeState=state;
        if(AUTHENTICATED_CLIENT){
          let targets=document.getElementById("hosted-game-targets");if(!targets){targets=document.createElement("section");targets.id="hosted-game-targets";Object.assign(targets.style,{padding:"12px",display:"flex",gap:"8px",flexWrap:"wrap"});document.getElementById("app")?.append(targets);}
          const buttons=state.entities.filter(u=>u.hp>0&&!state.teams?.find(t=>t.player_id===this.perspective(state))?.entities.some(own=>own.id===u.id)).map(unit=>{const b=document.createElement("button");b.textContent=`Objetivo #${unit.id} · ${unit.hp} HP`;Object.assign(b.style,{minHeight:"48px",font:"16px system-ui",background:"#223052",color:"#dbe4f5",border:"1px solid #33456b",borderRadius:"8px",padding:"8px 12px"});b.setAttribute("aria-pressed",String(this.targetId===unit.id));b.onclick=()=>{this.targetId=unit.id;this.terrainTarget=null;this.targetText?.setText(`Objetivo: ${unit.id} | HP ${unit.hp} · Estado confirmado`);const cap=document.getElementById("hosted-target-caption");if(cap)cap.textContent=`Objetivo #${unit.id} · ${unit.hp} HP`;for(const item of targets!.querySelectorAll("button"))item.setAttribute("aria-pressed",String(item===b));};return b;});targets.replaceChildren(...buttons);
        }
        if(AUTHENTICATED_CLIENT){document.documentElement.dataset.meowConfirmedTick=String(state.tick);const status=document.querySelector("#hosted-game-status p");const mineTurn=state.teams?.some(t=>t.player_id===this.perspective()&&t.entities.some(u=>u.id===state.current_turn));if(status)status.textContent=mineTurn?(import.meta.env.VITE_MEOW_HOTSEAT==="1"?"Mueve "+this.teamName(state):`Tu turno · unidad #${state.current_turn}`):(import.meta.env.VITE_MEOW_HOTSEAT==="1"?"Mueve "+this.teamName(state):`Turno del rival · #${state.current_turn}`);
          const reloadBtn=document.querySelector<HTMLButtonElement>("#hosted-turn-bar button");if(reloadBtn)reloadBtn.title=`Paso confirmado ${state.tick} · Consultar cuenta y partida de nuevo`;
          const pipsEl=document.getElementById("hosted-turn-pips");if(pipsEl){const cur=state.entities.find(u=>u.id===state.current_turn&&u.hp>0);if(mineTurn&&cur){const curMaxAp=state.combat_genes?.[cur.id]?.max_ap??cur.ap;pipsEl.textContent="●".repeat(Math.max(0,cur.ap))+"○".repeat(Math.max(0,curMaxAp-cur.ap));}else pipsEl.textContent="";}
          const bars=document.getElementById("hosted-game-bars");
          if(bars){const ownIds=(state.teams?.find(t=>t.player_id===this.perspective(state))?.entities||[]).map(e=>e.id);
            const ordered=[...state.entities].sort((a,b)=>(ownIds.includes(b.id)?1:0)-(ownIds.includes(a.id)?1:0));
            bars.replaceChildren(...ordered.map(u=>{const g=state.combat_genes?.[u.id];const maxHp=g?.max_hp??Math.max(u.hp,1);const maxAp=g?.max_ap??Math.max(u.ap,0);const active=u.id===state.current_turn;
              const card=document.createElement("div");Object.assign(card.style,{background:"#141c2c",border:active?"2px solid #e8c25a":"1px solid #26334c",borderRadius:"10px",padding:"8px 10px",opacity:u.hp>0?"1":"0.45"});
              const head=document.createElement("div");Object.assign(head.style,{display:"flex",justifyContent:"space-between",alignItems:"baseline",fontSize:"13px",marginBottom:"6px",gap:"6px"});
              if(g){head.append(syntheticAvatarElement({id:String(u.id),shape:u.shape,genes:{hp:g.hp_gen,speed:g.speed_gen,power:g.power_gen,energy:g.energy_gen},chipEquipped:true,mutation:g.mutation??null,stage:"adult"},36));}
              const name=document.createElement("span");name.textContent=(active?"▸ ":"")+`#${u.id}`;if(active)name.style.fontWeight="700";
              const hpText=document.createElement("span");hpText.textContent=`${u.hp}/${maxHp} HP`;hpText.style.color="#93a4c4";
              head.append(name,hpText);
              const track=document.createElement("span");Object.assign(track.style,{display:"block",height:"8px",background:"#3a4250",borderRadius:"4px",overflow:"hidden"});
              const fill=document.createElement("span");Object.assign(fill.style,{display:"block",height:"8px",background:"#5ad48a",width:`${Math.max(0,Math.min(100,(u.hp/maxHp)*100))}%`});track.appendChild(fill);
              const apPips=document.createElement("span");apPips.textContent="●".repeat(Math.max(0,u.ap))+"○".repeat(Math.max(0,maxAp-u.ap));apPips.style.cssText="display:block;color:#e8c25a;font-size:12px;letter-spacing:2px;margin-top:6px";
              card.append(head,track,apPips);return card;}));}}
        if(EXTRACTION_TRIAL){const removed=this.entities.filter(e=>!state.entities.some(u=>u.id===e.id));for(const e of removed){this.unitLabels.get(e.id)?.destroy();this.unitLabels.delete(e.id);e.destroy();}this.entities=this.entities.filter(e=>state.entities.some(u=>u.id===e.id));}
        if(LOADOUT_EXPERIMENT){if(!this.pitLayer)this.pitLayer=this.add.graphics().setDepth(-1);this.pitLayer.clear();for(const[x,y]of state.trial_pits||[]){this.pitLayer.fillStyle(0x050505,1).fillRect(x*GRID_SIZE+2,y*GRID_SIZE+2,GRID_SIZE-4,GRID_SIZE-4);this.pitLayer.lineStyle(3,0xcc5577,1).strokeRect(x*GRID_SIZE+5,y*GRID_SIZE+5,GRID_SIZE-10,GRID_SIZE-10);this.pitLayer.lineBetween(x*GRID_SIZE+10,y*GRID_SIZE+10,(x+1)*GRID_SIZE-10,(y+1)*GRID_SIZE-10);this.pitLayer.lineBetween((x+1)*GRID_SIZE-10,y*GRID_SIZE+10,x*GRID_SIZE+10,(y+1)*GRID_SIZE-10);}}
        if(LOADOUT_EXPERIMENT){this.wallLayer??=this.add.graphics().setDepth(0);this.wallLayer.clear();for(const[x,y]of state.trial_debris||[]){this.wallLayer.fillStyle(0x665d49,.7).fillRect(x*48+4,y*48+4,40,40);this.wallLayer.lineStyle(2,0xa49371).lineBetween(x*48+8,y*48+8,x*48+34,y*48+34);}for(const w of state.trial_walls||[]){if(w.hp<=0)continue;this.wallLayer.fillStyle(0x887b65).fillRect(w.x*48+3,w.y*48+3,42,42);this.wallLayer.fillStyle(0xd9c7a0).fillRect(w.x*48+6,w.y*48+35,36*w.hp/30,6);this.wallLayer.lineStyle(2,0xddd0b4).strokeRect(w.x*48+3,w.y*48+3,42,42);}}
        this.ensureSynthAtlas(state);
        state.entities.forEach((s) => {
          let e = this.entities.find((ent) => ent.id === s.id);
          if (!e) {
            e = new Entity(this, s.id, s.x, s.y, s.shape.toLowerCase() as ShapeType, this.synthFrameFor(s.id));
            e.stats.hp = state.combat_genes?.[s.id]?.max_hp??s.hp;
            e.currentHp = s.hp;
            this.entities.push(e);
          }
          if (e) {
            e.stats.hp=state.combat_genes?.[s.id]?.max_hp??e.stats.hp;
            e.moveTo(s.x, s.y, false);
            if (e.currentHp > s.hp) {
              const terrainDeath=this.terrainDeaths.has(s.id);
              const damage = e.currentHp - s.hp;
              e.takeDamage(damage);

              // Damage popup
              const popup = this.add.text(e.x, e.y - 30, this.terrainDeaths.has(s.id)?"POZO":`-${damage}`, {
                fontSize: "24px",
                color: "#ff4444",
                stroke: "#000000",
                strokeThickness: 3,
                fontFamily: "Arial Black",
              });
              this.terrainDeaths.delete(s.id);
              popup.setOrigin(0.5);
              this.tweens.add({
                targets: popup,
                alpha: 0,
                y: e.y - 60,
                duration: 600,
                onComplete: () => popup.destroy(),
              });

              // Combo tracking
              if(!terrainDeath&&!LOADOUT_EXPERIMENT){
              this.combo++;
              if (this.comboTimer) this.comboTimer.remove();
              this.comboTimer = this.time.delayedCall(2000, () => {
                this.combo = 0;
              });

              // Combo popup for milestones
              if ([3, 5, 10, 25, 50].includes(this.combo)) {
                const comboPopup = this.add.text(
                  e.x,
                  e.y - 80,
                  `${this.combo} HIT!`,
                  {
                    fontSize: "28px",
                    color: "#ff00ff",
                    stroke: "#000000",
                    strokeThickness: 4,
                    fontFamily: "Arial Black",
                  },
                );
                comboPopup.setOrigin(0.5);
                this.tweens.add({
                  targets: comboPopup,
                  alpha: 0,
                  scale: 1.3,
                  y: e.y - 120,
                  duration: 800,
                  onComplete: () => comboPopup.destroy(),
                });
              }
              }
            }
            e.currentHp = s.hp;
            e.ap = s.ap;
            e.updateVisualHp();
          }
        });

        const ownTeam = state.teams?.find(team => team.player_id === this.perspective(state));
        if(import.meta.env.VITE_MEOW_HOTSEAT==="1"){let hb=document.getElementById("hotseat-banner");if(!hb){hb=document.createElement("p");hb.id="hotseat-banner";Object.assign(hb.style,{background:"#2b2b6b",color:"#fff",font:"16px system-ui",padding:"8px 12px",margin:"0"});document.body.prepend(hb);}hb.textContent=`PRUEBA LOCAL, dos equipos: elegís las acciones de ambos. A=tu cuenta, B=rival. Ahora mueve ${ownTeam?.player_id===this.clientId?"Equipo A (tu cuenta)":"Equipo B (rival)"} (${state.current_turn}).`;}
        this.playerUnits = this.entities.filter(e => ownTeam?.entities.some(unit => unit.id === e.id));
        const active = this.entities.find((e) => e.id === state.current_turn);
        if (active && this.activeEntity !== active) {
          this.activeEntity = active;
        }
        const selected=this.entities.find(e=>e.id===this.targetId && e.currentHp>0);
        this.targetRing?.clear();
        if (selected) {
          this.targetRing.lineStyle(3,0xffffff).strokeCircle(selected.x,selected.y,21);
          const confirmed=state.entities.find(e=>e.id===selected.id)!;
          this.targetText.setText(`Objetivo: ${selected.id} | HP ${confirmed.hp} | posición (${confirmed.x+1},${confirmed.y+1}) · Estado confirmado`);
        }
        else if(this.terrainTarget){const t=this.terrainTarget,w=state.trial_walls?.find(w=>w.x===t.x&&w.y===t.y&&w.hp>0);if(w){this.targetText.setText(`Muro (${w.x},${w.y}) · HP ${w.hp}/30 · Ataque:2AP, daño20`);this.targetRing.lineStyle(3,0xffffff).strokeRect(w.x*48+2,w.y*48+2,44,44);}else{this.terrainTarget=null;this.targetText.setText("Muro destruido: escombro transitable, cobertura30%.");}}
        else {this.targetId=null;this.targetText?.setText("Click rival: elegir objetivo");}
        this.updateUI();
      }

      if(msg.type==="MatchDraw"){this.handleGameOver({winner_id:"",score:0},true);return;}
      if (msg.type === "GameOver") {
        this.handleGameOver(msg.payload);
      }
    });
  }

  private handleGameOver(payload: Extract<GameMessage, {type: "GameOver"}>["payload"],draw=false) {
    // The pause notice about the rival no longer applies once the result is final; the result panel says what happened.
    const staleRivalNotice=document.getElementById("hosted-rival-notice");if(staleRivalNotice)staleRivalNotice.textContent="";
    if (this.waitingText) this.waitingText.setVisible(false);

    const { winner_id, score } = payload;
    const isWinner = winner_id === this.clientId;document.getElementById("hotseat-banner")?.remove();if(import.meta.env.VITE_MEOW_HOTSEAT==="1"){void fetch("/me/lab/rival-roster",{credentials:"same-origin",cache:"no-store"}).then(r=>r.ok?r.json():Promise.reject(r.status)).then((rep:any)=>{const box=document.getElementById("hotseat-rival")||document.createElement("section");box.id="hotseat-rival";box.setAttribute("style","background:#2b2b6b;color:#fff;font:15px system-ui;padding:10px 12px;margin:8px auto;max-width:576px;border-radius:6px");const lines=(rep.units||[]).map((u:any)=>`#${u.id} ${u.shape}: ${u.life==="alive"?"sobrevive":"baja permanente"}`);box.textContent=rep.latest_match_free_practice===true?`Práctica sin consecuencias: el Equipo B (${rep.player}) no cambió por esta partida. Su estado guardado, sin cambios: ${lines.join(" · ")}.`:`Laboratorio, Equipo B (${rep.player}), estado guardado tras este encuentro: ${lines.join(" · ")}. Etiqueta de prueba: la muerte en este laboratorio es la regla del juego actual aplicada a ambos lados; no es una promesa de partida sin riesgo ni de reglas finales de PvP.`;const card=document.getElementById("app")||document.body;card.prepend(box)}).catch(()=>{});}
    const text = draw?"EMPATE":isWinner ? "VICTORIA" : "DERROTA";
    const color = isWinner ? "#ffff00" : "#ff0000";

    if(AUTHENTICATED_CLIENT){
      this.waitingForMatch=true;this.activeEntity=null;this.sessionId=null;
      this.instructionText?.setText(text);this.targetText?.setText("Encuentro terminado. Controles detenidos.");
      document.documentElement.dataset.meowOutcome=draw?"draw":isWinner?"win":"loss";
      const status=document.querySelector("#hosted-game-status p");
      if(status)status.textContent=`${text}. Resultado confirmado por el servidor. No se inicia otra partida automáticamente.`;
      document.getElementById("hosted-result")?.remove();
      const resultPanel=document.createElement("section");
      resultPanel.id="hosted-result";
      resultPanel.setAttribute("role","region");
      resultPanel.setAttribute("aria-label","Resultado del encuentro");
      Object.assign(resultPanel.style,{background:"#202833",border:"2px solid #8ee9ff",borderRadius:"10px",padding:"16px",margin:"12px 0",boxSizing:"border-box",width:"100%",color:"#f1f3f6",font:"16px/1.5 system-ui"});
      const h=document.createElement("h2");h.style.marginTop="0";h.textContent=text;
      const summary=document.createElement("p");
      summary.textContent=draw?"Empate confirmado por el servidor. Los supervivientes y bajas permanecen guardados.":payload.surrender?(payload.surrender.player_id===this.clientId?`Encuentro cerrado: te rendiste o quedaste sin conexión. Resultado confirmado para ${this.clientId}.`:`Encuentro cerrado: tu rival se rindió o quedó sin conexión. Resultado confirmado para ${this.clientId}.`):`Encuentro cerrado por eliminación. Resultado confirmado para ${this.clientId}.`;
      // Rating line (read-only). Only meaningful after a ranked encounter; the server settles it, this just reports it.
      const ratingLine=document.createElement("p");ratingLine.id="hosted-result-rating";ratingLine.hidden=true;
      void fetch("/me/rating",{credentials:"same-origin",cache:"no-store"}).then(r=>r.ok?r.json():null).then((v:any)=>{if(v&&v.state==="ok"&&typeof v.rating==="number"){const se=v.season;let st="";if(se&&typeof se.matches==="number"){const fin=new Date(se.ends_at_utc*1000).toISOString().slice(0,10);const need=Math.max(0,se.min_matches-se.matches);st=` Temporada: ${se.matches}/${se.min_matches} partidas, cierra el ${fin} (UTC). `+(need>0?`Te faltan ${need} para poder cambiar de banda.`:(se.projected_band?`Si cerrara hoy, quedarías en banda ${se.projected_band}.`:`Aún no hay suficientes jugadores clasificados (${se.eligible}/${se.min_eligible}) para cambiar bandas.`));}
let ln="";const ls=se&&se.last_season;if(ls){ln=ls.band_before==="B"&&ls.band_after==="A"?"Al cerrar la temporada anterior subiste a la banda A. ":ls.band_before==="A"&&ls.band_after==="B"?"Al cerrar la temporada anterior bajaste a la banda B. ":`Al cerrar la temporada anterior seguiste en la banda ${ls.band_after}. `;}
ratingLine.textContent=ln+`Ranking: ${v.rating} · banda ${v.band}. La banda solo cambia al cierre de temporada.${st} Si el encuentro era ranked, ya está aplicado.`;ratingLine.hidden=false;}}).catch(()=>{});
      const queueLink=document.createElement("a");queueLink.id="hosted-result-queue-link";queueLink.href="/ranked-queue.html";queueLink.textContent="Ir a la cola de ranking";queueLink.style.cssText="display:inline-block;margin:8px 0;color:#8ee9ff";
      const consequences=document.createElement("div");consequences.id="hosted-result-consequences";consequences.textContent="Consultando estado guardado…";
      const returnBtn=document.createElement("button");returnBtn.id="hosted-return-to-club";returnBtn.type="button";returnBtn.textContent="Volver al plantel y preparar próximo encuentro";
      Object.assign(returnBtn.style,{display:"block",width:"100%",minHeight:"48px",padding:"12px 16px",marginTop:"12px",background:"#245f47",color:"white",font:"inherit",fontWeight:"700",borderRadius:"8px",border:"1px solid #81786c",cursor:"pointer"});
      returnBtn.onclick=()=>location.reload();
      resultPanel.append(h,summary,ratingLine,consequences,queueLink,returnBtn);
      const statusEl=document.getElementById("hosted-game-status");
      if(statusEl)statusEl.after(resultPanel);else document.getElementById("app")?.prepend(resultPanel);
      void fetchHostedRoster(this.clientId).then(report=>{
        consequences.replaceChildren();
        if((report as {latest_match_free_practice?:boolean}).latest_match_free_practice===true){
          const p=document.createElement("p");p.dataset.freePracticeResult="true";p.textContent="Práctica sin consecuencias: este resultado no cambió tu plantel, tus chips, el día, los puntos ni las habilidades. Ni tu equipo ni el rival perdieron nada por esta partida.";consequences.append(p);
          return;
        }
        if(report.club){
          const line=document.createElement("p");line.textContent=report.last_ranked?`Plantel guardado · día ${report.club.day} · Encuentro de ranking: no cuenta para liga ni copa; bajas y supervivientes quedan guardados.`:`Plantel guardado · día ${report.club.day} · Próximo: ${clubModeLabel(report)} · ${report.club.competition.points===1?"1 punto":report.club.competition.points+" puntos"}.`;consequences.append(line);
        }
        for(const c of report.last_equipment||[]){
          const unit=report.units?.find(u=>u.id===c.entity_id);
          const p=document.createElement("p");p.textContent=`#${c.entity_id}: ${unit?.life==="alive"?"sobrevive":"baja permanente"} · chip #${c.chip_id} ${c.destroyed?"destruido":"conservado"}`;
          consequences.append(p);
        }
        addLastMatchReceipt(consequences,report);
      }).catch(()=>{
        consequences.textContent="No se pudo consultar el resumen actualizado ahora. Usá el botón para volver y consultar el plantel guardado.";
      });
      return;
    }
    if(LOADOUT_EXPERIMENT){
      document.getElementById("club-desktop-surrender")?.remove();this.waitingForMatch=true;this.activeEntity=null;this.sessionId=null;
      this.scenarioText?.setText((this.scenarioText?.text||"").split("\n\nClick rival:")[0]);
      this.instructionText?.setText("ENCUENTRO TERMINADO");this.targetText?.setText("Controles detenidos. Resultado confirmado.");this.clockText?.setText("");this.previewText?.setText("");this.previewLayer?.clear();
      const panel=document.createElement("section");panel.id="trial-result";panel.setAttribute("role","dialog");panel.setAttribute("aria-modal","true");panel.setAttribute("aria-label","Resultado del ensayo");Object.assign(panel.style,{position:"fixed",inset:"20px",maxWidth:"480px",height:"fit-content",maxHeight:"85vh",overflowY:"auto",background:"#191919",color:"#f4efec",border:"2px solid #c6ac80",padding:"20px",boxSizing:"border-box",font:"17px system-ui",lineHeight:"1.5",zIndex:"150"});
      const heading=document.createElement("h2");heading.textContent=text;panel.append(heading);
      const detail=document.createElement("p");const surrender=payload.surrender;detail.textContent=draw?"Sin ganador: eliminación simultánea o límite de 600 acciones confirmadas. Los vivos sobreviven y las bajas se conservan.":surrender?`${surrender.player_id===this.clientId?"Te rendiste":"El rival se rindió"}. Equipo rendido: ${surrender.survivors.length} vivos / ${surrender.casualties.length} bajas. ${surrender.roster_persisted?"Roster guardado (laboratorio).":"Sin cambios en criaturas guardadas."}`:`Encuentro terminado por eliminación completa de ${isWinner?"el equipo rival":"tu equipo"}. Resultado confirmado por el servidor.`;panel.append(detail);
      const note=document.createElement("p");note.textContent=PORTABLE_PRACTICE?"Resultado guardado. Pasó un día para todo el plantel. No se inicia otro encuentro automáticamente.":"Ensayo sin premios ni penalización de recompensas. No se busca otro rival automáticamente.";panel.append(note);
      const review=document.createElement("button");review.type="button";review.textContent="Revisar cambios de este encuentro";Object.assign(review.style,{minHeight:"48px",padding:"12px",marginBottom:"12px",font:"16px system-ui"});review.onclick=()=>{
        const log=document.querySelector<HTMLDetailsElement>("#trial-observations");if(!log)return;panel.hidden=true;if(PORTABLE_PRACTICE)panel.style.display="none";log.open=true;
        let back=document.getElementById("observation-back");if(!back){const b=document.createElement("button");b.id="observation-back";b.type="button";b.textContent="Volver al resultado";Object.assign(b.style,{minHeight:"48px",padding:"12px",font:"16px system-ui"});b.onclick=()=>{panel.hidden=false;if(PORTABLE_PRACTICE)panel.style.display="flex";panel.scrollIntoView({block:"start"});review.focus({preventScroll:true})};log.insertBefore(b,this.observationList);back=b;}log.scrollIntoView({block:"start"});back.focus({preventScroll:true});
      };panel.append(review);
      const button=document.createElement("button");button.type="button";button.textContent=SAVED_TRIAL?"Consultar roster y preparar otro ensayo":"Preparar otro ensayo";Object.assign(button.style,{minHeight:"48px",padding:"12px",font:"16px system-ui"});button.onclick=()=>window.location.reload();if(PORTABLE_PRACTICE)button.textContent="Volver al plantel y preparar equipo";panel.append(button);document.body.append(panel);if(PORTABLE_PRACTICE){const summary=document.createElement("section");summary.id="club-result-consequences";summary.textContent="Consultando el plantel guardado…";const content=document.createElement("div");content.id="club-result-scroll";Object.assign(content.style,{flex:"1 1 auto",overflowY:"auto",minHeight:"0",padding:"20px",overscrollBehavior:"contain"});while(panel.firstChild)content.append(panel.firstChild);content.insertBefore(summary,review);button.remove();const footer=document.createElement("footer");footer.id="club-result-actions";Object.assign(footer.style,{padding:"12px 16px",borderTop:"1px solid #6d6251",background:"#191919",flexShrink:"0"});Object.assign(button.style,{width:"100%",margin:"0"});footer.append(button);Object.assign(panel.style,{display:"flex",flexDirection:"column",padding:"0",height:"auto",maxHeight:"none",bottom:"max(12px, env(safe-area-inset-bottom))",top:"12px",left:"12px",right:"12px",width:"calc(100% - 24px)",maxWidth:"600px",overflow:"hidden",font:"16px system-ui",lineHeight:"1.4"});heading.style.marginTop="0";panel.append(content,footer);this.socketService.sendMessage({sender_id:this.clientId,message:{type:"LabInspect",payload:null}});}button.focus({preventScroll:true});this.events.once("shutdown",()=>panel.remove());return;
    }

    const resultBackdrop = payload.surrender ? this.add.rectangle(288, 240, 540, 250, 0x111111, 0.97).setDepth(99) : null;
    const surrenderedSelf = payload.surrender?.player_id === this.clientId;
    const resultText = this.add
      .text(
        (MAP_WIDTH * GRID_SIZE) / 2,
        (MAP_HEIGHT * GRID_SIZE) / 2,
        payload.surrender ? `${text}\n${surrenderedSelf ? "Te rendiste" : "El rival se rindió"}\nEquipo rendido: ${payload.surrender.survivors.length} vivos / ${payload.surrender.casualties.length} bajas\n${payload.surrender.roster_persisted ? "Roster guardado (laboratorio)" : "Roster sin persistir"}\n${LOADOUT_EXPERIMENT ? "Ensayo sin premios\nSin penalización de recompensas" : "Penalización: recompensas, por probar"}` : `${text}\nSCORE: ${score}`,
        {
          fontSize: payload.surrender ? "21px" : "64px",
          color: color,
          align: "center",
          stroke: "#000000",
          strokeThickness: 6,
        },
      )
      .setOrigin(0.5)
      .setDepth(100);

    this.waitingForMatch = true;
    this.activeEntity = null;

    // Remove text after 5 seconds and show "search" again
    this.time.delayedCall(5000, () => {
      resultText.destroy();
      resultBackdrop?.destroy();
      this.entities.forEach((e) => e.destroy());
      this.entities = [];
      if (this.waitingText) this.waitingText.setVisible(true);
    });
  }

  setupUI() {
    if(AUTHENTICATED_CLIENT){this.instructionText=this.add.text(0,0,"").setVisible(false);this.waitingText=this.add.text(12,12,"Esperando partida confirmada",{fontSize:"18px",backgroundColor:"#111111"});return;} 
    if(TACTICAL_SCENARIO || LOADOUT_EXPERIMENT) {
      this.instructionText=this.add.text(600,12,"",{fontSize:"16px",color:"#ffffff",wordWrap:{width:310}});
      this.waitingText=this.add.text(600,110,"Esperando segundo jugador de laboratorio",{fontSize:"14px",wordWrap:{width:300}});
      this.scenarioText=this.add.text(600,LOADOUT_EXPERIMENT ? 170 : 125,"",{fontSize:"12px",color:"#dddddd",lineSpacing:2,wordWrap:{width:310}});
      this.createSwitchButton();this.hideSwitchButton();return;
    }
    // AP Dots
    for (let i = 0; i < 4; i++) {
      const dot = this.add.arc(
        20 + i * 15,
        MAP_HEIGHT * GRID_SIZE - 20,
        5,
        0,
        360,
        false,
        0xffff00,
      );
      this.apDots.push(dot);
    }

    // Pulse Line
    this.add.rectangle((MAP_WIDTH * GRID_SIZE) / 2, 30, 400, 4, 0x555555);
    this.add.text((MAP_WIDTH * GRID_SIZE) / 2 - 210, 20, "PULSO", {
      fontSize: "12px",
    });

    this.instructionText = this.add.text(10, 60, "", {
      fontSize: "14px",
      color: "#ffffff",
    });

    this.waitingText = this.add
      .text(
        (MAP_WIDTH * GRID_SIZE) / 2,
        (MAP_HEIGHT * GRID_SIZE) / 2,
        "BUSCANDO OPONENTE...",
        {
          fontSize: "32px",
          color: "#ffffff",
          fontStyle: "bold",
        },
      )
      .setOrigin(0.5);

    // Create team panel (bottom left)
    this.createTeamPanel();

    // Create switch button
    this.createSwitchButton();
  }

  createTeamPanel(): void {
    const panelX = 10;
    const panelY = MAP_HEIGHT * GRID_SIZE - 120;

    // Panel background
    const bg = this.add.rectangle(
      panelX + 100,
      panelY + 40,
      200,
      80,
      0x222222,
      0.9,
    );
    bg.setOrigin(0.5);

    this.teamPanel = this.add.container(0, 0, [bg]);

    // Title
    const title = this.add.text(panelX + 100, panelY - 10, "TU EQUIPO", {
      fontSize: "14px",
      color: "#00ffff",
      fontFamily: "Arial",
    });
    title.setOrigin(0.5);
    this.teamPanel.add(title);

    // Unit cards will be created when match starts
  }

  updateTeamPanel(units: Entity[], activeUnit: Entity | null): void {
    // Clear existing cards
    this.teamUnitCards.forEach((card) => card.destroy());
    this.teamUnitCards = [];

    const startX = 20;
    const startY = MAP_HEIGHT * GRID_SIZE - 115;
    const cardWidth = 60;
    const cardSpacing = 5;

    units.forEach((unit, index) => {
      const cardX = startX + index * (cardWidth + cardSpacing);
      const cardY = startY;

      const card = this.add.container(cardX, cardY);

      // Card background
      const isActive = activeUnit && unit.id === activeUnit.id;
      const isDead = unit.currentHp <= 0;
      const bgColor = isDead ? 0x333333 : isActive ? 0x00ff00 : 0x444444;
      const bg = this.add.rectangle(
        0,
        0,
        cardWidth,
        50,
        bgColor,
        isDead ? 0.5 : 0.9,
      );
      bg.setStrokeStyle(isActive ? 2 : 1, isActive ? 0xffff00 : 0x666666);

      // Shape icon
      const iconScale = 0.3;
      const icon = this.add.sprite(15, 15, `${unit.shapeType}_tex`);
      icon.setScale(iconScale);
      if (isDead) icon.setAlpha(0.3);

      // HP bar background
      const hpBg = this.add.rectangle(20, 10, 35, 6, 0x000000);

      // HP bar fill
      const hpPercent = Math.max(0, unit.currentHp / unit.stats.hp);
      const hpColor =
        hpPercent > 0.5 ? 0x00ff00 : hpPercent > 0.25 ? 0xffff00 : 0xff0000;
      const hpFill = this.add.rectangle(20, 10, 35 * hpPercent, 6, hpColor);
      hpFill.setOrigin(0, 0.5);

      // HP text
      const hpText = this.add.text(
        20,
        25,
        `${unit.currentHp}/${unit.stats.hp}`,
        {
          fontSize: "10px",
          color: isDead ? "#666666" : "#ffffff",
          fontFamily: "Arial",
        },
      );

      // AP dots
      const apText = this.add.text(
        20,
        38,
        "●".repeat(unit.ap) + "○".repeat(4 - unit.ap),
        {
          fontSize: "8px",
          color: isDead ? "#666666" : "#ffff00",
          fontFamily: "Arial",
        },
      );

      // Dead overlay
      if (isDead) {
        const deadText = this.add.text(cardWidth / 2, 25, "KO", {
          fontSize: "16px",
          color: "#ff0000",
          fontFamily: "Arial",
        });
        deadText.setOrigin(0.5);
        card.add(deadText);
      }

      // Active indicator
      if (isActive && !isDead) {
        const activeIndicator = this.add.text(cardWidth / 2, -5, "▼", {
          fontSize: "12px",
          color: "#ffff00",
          fontFamily: "Arial",
        });
        activeIndicator.setOrigin(0.5);
        card.add(activeIndicator);
      }

      card.add([bg, icon, hpBg, hpFill, hpText, apText]);

      // Make card interactive for unit switching
      if (!isDead && activeUnit && unit.id !== activeUnit.id) {
        bg.setInteractive({ useHandCursor: true });
        bg.on("pointerdown", () => {
          this.requestUnitSwitch(unit.id);
        });
      }

      this.teamUnitCards.push(card);
      this.teamPanel.add(card);
    });
  }

  updateSynergyIndicators(bonuses: {
    damage: number;
    defense: number;
    speed: number;
    ap: number;
  }): void {
    // Clear existing indicators
    this.synergyIndicators.forEach((ind) => ind.destroy());
    this.synergyIndicators = [];

    const indicators: { icon: string; value: number; type: string }[] = [];

    if (bonuses.damage > 0) {
      indicators.push({ icon: "⚔️", value: bonuses.damage, type: "damage" });
    }
    if (bonuses.defense > 0) {
      indicators.push({ icon: "🛡️", value: bonuses.defense, type: "defense" });
    }
    if (bonuses.speed > 0) {
      indicators.push({ icon: "⚡", value: bonuses.speed, type: "speed" });
    }
    if (bonuses.ap > 0) {
      indicators.push({ icon: "✨", value: bonuses.ap, type: "ap" });
    }

    const startX = 10;
    const startY = MAP_HEIGHT * GRID_SIZE - 140;

    indicators.forEach((ind, index) => {
      const text = this.add.text(
        startX + index * 50,
        startY,
        `${ind.icon}+${ind.value}${ind.type==="defense"?"% menos daño":ind.type==="damage"?" potencia":ind.type==="ap"?" AP":" vel"}`,
        {
          fontSize: "12px",
          color: "#ffff00",
          fontFamily: "Arial",
        },
      );
      this.synergyIndicators.push(text);
      this.teamPanel.add(text);
    });
  }

  createSwitchButton(): void {
    const btnX = 10;
    const btnY = MAP_HEIGHT * GRID_SIZE - 35;

    const bg = this.add.rectangle(btnX + 40, btnY, 80, 25, 0x5555ff, 0.8);
    const text = this.add.text(btnX + 40, btnY, "CAMBIAR", {
      fontSize: "12px",
      color: "#ffffff",
      fontFamily: "Arial",
    });
    text.setOrigin(0.5);

    this.switchButton = this.add.container(0, 0, [bg, text]);
    this.switchButton.setVisible(false);

    bg.setInteractive({ useHandCursor: true });
    bg.on("pointerdown", () => {
      this.showUnitSwitcher();
    });
  }

  showSwitchButton(): void {
    if (this.switchButton) {
      this.switchButton.setVisible(true);
    }
  }

  hideSwitchButton(): void {
    if (this.switchButton) {
      this.switchButton.setVisible(false);
    }
  }

  showUnitSwitcher(): void {
    // Find units that can act (have AP and are alive)
    const switchableUnits = this.playerUnits.filter(
      (u) => u.currentHp > 0 && u.ap > 0 && u.id !== this.activeEntity?.id,
    );

    if (switchableUnits.length === 0) return;

    // For now, switch to the first available unit
    this.requestUnitSwitch(switchableUnits[0].id);
  }

  requestUnitSwitch(_unitId: string): void {
    if (!this.activeEntity || !this.playerUnits.some(e => e.id === this.activeEntity!.id)) return;
    // Send end turn for current unit and switch
    this.socketService.sendMessage({
      sender_id: this.clientId,
      message: {
        type: "Action",
        payload: {
          entity_id: this.activeEntity!.id,
          action_type: { kind: "EndTurn", data: null },
        },
      },
    });

    // Note: In a full implementation, we'd have a "SwitchUnit" action
    // For now, the server will handle this when the next unit's turn comes
  }

  calculatePlayerSynergies(): {
    damage: number;
    defense: number;
    speed: number;
    ap: number;
  } {
    const shapes = this.playerUnits
      .filter((u) => u.currentHp > 0)
      .map((u) => u.shapeType);

    let damage = 0;
    let defense = 0;
    let speed = 0;
    let ap = 0;

    // Same shape bonuses
    const triangleCount = shapes.filter((s) => s === "triangle").length;
    const squareCount = shapes.filter((s) => s === "square").length;
    const circleCount = shapes.filter((s) => s === "circle").length;

    if (triangleCount >= 3) damage += 15;
    if (squareCount >= 3) defense += 20;
    if (circleCount >= 3) ap += 1;

    // Cross-shape combos
    if (triangleCount >= 1 && circleCount >= 1) {
      damage += 5;
      speed += 5;
    }
    if (triangleCount >= 1 && squareCount >= 1) {
      damage += 10;
    }
    if (squareCount >= 1 && circleCount >= 1) {
      ap += 1;
    }

    return { damage, defense, speed, ap };
  }

  private drawSynergyChains(): void {
    this.synergyChains.clear();

    const aliveUnits = this.entities.filter((e) => e.currentHp > 0 && e.active);
    if (aliveUnits.length < 2) return;

    for (let i = 0; i < aliveUnits.length; i++) {
      for (let j = i + 1; j < aliveUnits.length; j++) {
        const e1 = aliveUnits[i];
        const e2 = aliveUnits[j];

        const dx = Math.abs(e1.gridX - e2.gridX);
        const dy = Math.abs(e1.gridY - e2.gridY);

        if (dx <= 1 && dy <= 1 && dx + dy <= 1) {
          const color = this.getSynergyColor(e1.shapeType, e2.shapeType);
          this.synergyChains.lineStyle(3, color, 0.6);

          this.synergyChains.beginPath();
          this.synergyChains.moveTo(e1.x, e1.y);
          this.synergyChains.lineTo(e2.x, e2.y);
          this.synergyChains.strokePath();
        }
      }
    }
  }

  private getSynergyColor(shape1: ShapeType, shape2: ShapeType): number {
    if (shape1 === shape2) {
      switch (shape1) {
        case "triangle":
          return 0xff5555;
        case "square":
          return 0x55ff55;
        case "circle":
          return 0x5555ff;
      }
    }
    if (
      (shape1 === "triangle" && shape2 === "circle") ||
      (shape1 === "circle" && shape2 === "triangle")
    ) {
      return 0xff55ff;
    }
    if (
      (shape1 === "triangle" && shape2 === "square") ||
      (shape1 === "square" && shape2 === "triangle")
    ) {
      return 0xffff55;
    }
    return 0x55ffff;
  }

  updateUI() {
    if (!this.activeEntity) return;

    if(TACTICAL_SCENARIO || LOADOUT_EXPERIMENT) {
      const s=this.authoritativeState;
      const rows=(s?.entities || []).map(e=>{const own=this.playerUnits.some(u=>u.id===e.id);const def=e.buffs?.find(b=>b.DefenseUp!==undefined)?.DefenseUp || 0;return `${own ? "TU" : "RIVAL"} #${e.id} ${e.shape}\nHP ${e.hp}/${s?.combat_genes?.[e.id]?.max_hp??this.entities.find(unit=>unit.id===e.id)?.stats.hp??100} · AP ${e.ap}${s?.combat_genes?.[e.id]?`/${s.combat_genes[e.id].max_ap} · Pot${s.combat_genes[e.id].power_percent}% · Paso${s.combat_genes[e.id].move_range}`:""} · DEF50% ${def}t${s?.equipped_skills?.[e.id] ? "\n"+s.equipped_skills[e.id] : ""}`;});
      this.scenarioText?.setText([LOADOUT_EXPERIMENT?(this.practiceMode?"PRÁCTICA · RIVAL AUTOMÁTICO LOCAL":"HABILIDADES ELEGIDAS · 2 JUGADORES"):"ESCENARIO FIJO · 2 JUGADORES", this.practiceMode?"Rival simple, mismas reglas. No prueba balancePvP.":"Ensayo local, sin premios ni bonos de equipo.",...rows,"", "Click rival: objetivo", "Espacio: ataque 2AP / daño20", "Q: primera opción · E: segunda", "Solo funciona la habilidad equipada.", "Flechas: mover1AP · Enter: ceder", "Reloj por turnos propios.", "Sinergias por descubrir jugando.",...(LOADOUT_EXPERIMENT?["T=tuyo · R=rival · número=orden.","*=personaje activo."]:[]),...(s?.trial_walls?.length?["Muro: bloquea, HP30.","Click muro + Espacio: 2AP/20daño.","Empuje contra muro: rompe,+50%daño.","Escombro: transitable,cobertura30%."]:[]),...(s?.trial_pits?.length?["Pozo: casilla negra con X.","Entrar o ser desplazado allí mata.","Mapa experimental, no terreno final."]:[])].join("\n"));
    }
    this.apDots.forEach((dot, i) => {
      dot.setVisible(i < this.activeEntity!.ap);
    });

    const current=this.authoritativeState?.entities.find(e=>e.id===this.activeEntity?.id);
    const cooldowns=Object.entries(current?.skill_cooldowns || {}).map(([name,n])=>`${name}:${n}`).join(" ") || "sin espera";
    const defense=current?.buffs?.find(b=>b.DefenseUp!==undefined)?.DefenseUp || 0;
    this.clockText?.setText(`Turnos propios | Defensa50%: ${defense} | ${cooldowns}`);
    const turnLabel = this.activeEntity.shapeType.toUpperCase();
    this.instructionText.setText([
      `TURNO: ${this.playerUnits.some(u=>u.id===this.activeEntity?.id) ? "TU" : "RIVAL"} #${this.activeEntity.id} ${turnLabel}`,
      `AP: ${this.activeEntity.ap}`,
      `MOV: Flechas | ATK: Espacio | FIN: Enter`,
      ...(this.authoritativeState?.equipped_skills?.[this.activeEntity.id] ? [`Equipada: ${this.authoritativeState.equipped_skills[this.activeEntity.id]}`] : []),
    ]);

    if(AUTHENTICATED_CLIENT || TACTICAL_SCENARIO || LOADOUT_EXPERIMENT) return;
    this.pulseIcons.forEach((icon) => icon.destroy());
    this.pulseIcons = [];

    // Ordenar por progreso (quién está más cerca de su próximo turno)
    const sorted = [...this.entities.filter((e) => e.active)].sort(
      (a, b) => b.progress - a.progress,
    );
    sorted.forEach((e, i) => {
      const icon = this.add
        .sprite(
          (MAP_WIDTH * GRID_SIZE) / 2 - 180 + i * 40,
          30,
          `${e.shapeType}_tex`,
        )
        .setScale(0.4);
      if (e === this.activeEntity) icon.setTint(0xffff00);
      this.pulseIcons.push(icon);
    });

    // Update team panel
    if (this.playerUnits.length > 0) {
      this.updateTeamPanel(this.playerUnits, this.activeEntity);

      // Update synergy indicators
      const synergies = this.calculatePlayerSynergies();
      this.updateSynergyIndicators(synergies);

      // Show/hide switch button based on active unit
      if (this.activeEntity && this.playerUnits.includes(this.activeEntity)) {
        if (this.activeEntity.ap === 0) {
          this.showSwitchButton();
        } else {
          this.hideSwitchButton();
        }
      }
    }

    // Draw synergy chains between adjacent units
    this.drawSynergyChains();
  }

  nextTurn() {
    this.entities = this.entities.filter((e) => e.active);
    if (this.entities.length === 0) return;

    while (true) {
      for (const e of this.entities) {
        e.progress += e.stats.speed;
        if (e.progress >= 1000) {
          this.activeEntity = e;
          e.progress -= 1000;
          e.ap = 4;
          this.updateUI();
          return;
        }
      }
    }
  }

  createShapeTextures() {
    const size = GRID_SIZE * 0.8;
    const shapes: ShapeType[] = ["triangle", "square", "circle"];
    shapes.forEach((type) => {
      // Create graphics, generate texture, then destroy to avoid adding to scene
      const g = this.add.graphics();
      g.fillStyle(this.game.renderer.type===Phaser.CANVAS?({triangle:0xff5555,square:0x55ff55,circle:0x5555ff}[type]):0xffffff);
      if (type === "triangle")
        g.fillPoints(
          [
            { x: size / 2, y: 0 },
            { x: size, y: size },
            { x: 0, y: size },
          ],
          true,
        );
      else if (type === "square") g.fillRect(0, 0, size, size);
      else if (type === "circle") g.fillCircle(size / 2, size / 2, size / 2);
      g.generateTexture(`${type}_tex`, size, size);
      g.destroy();
    });
  }

  drawGrid() {
    const graphics = this.add.graphics();
    graphics.lineStyle(1, 0x333333, 0.8);
    for (let i = 0; i <= MAP_WIDTH; i++) {
      graphics.moveTo(i * GRID_SIZE, 0);
      graphics.lineTo(i * GRID_SIZE, MAP_HEIGHT * GRID_SIZE);
    }
    for (let j = 0; j <= MAP_HEIGHT; j++) {
      graphics.moveTo(0, j * GRID_SIZE);
      graphics.lineTo(MAP_WIDTH * GRID_SIZE, j * GRID_SIZE);
    }
    graphics.strokePath();
  }

  findNearestEnemy(): Entity | null {
    if (!this.activeEntity) return null;

    let nearest: Entity | null = null;
    let minDist = Infinity;

    this.entities.forEach((e) => {
      if (e !== this.activeEntity && e.active && e.currentHp > 0 && !this.playerUnits.some(unit => unit.id === e.id)) {
        const dist = Phaser.Math.Distance.Between(
          e.gridX,
          e.gridY,
          this.activeEntity!.gridX,
          this.activeEntity!.gridY,
        );
        if (dist < minDist) {
          minDist = dist;
          nearest = e;
        }
      }
    });

    return nearest;
  }

  playSkillAnimation(entity: Entity, skillKey: "Q" | "E") {
    const skillColor = skillKey === "Q" ? 0x00ffff : 0xff00ff;

    // Skill ring effect
    const flash = this.add.circle(
      entity.x,
      entity.y,
      GRID_SIZE * 0.6,
      skillColor,
      0.6,
    );

    this.tweens.add({
      targets: flash,
      alpha: 0,
      scale: 2,
      duration: 300,
      ease: "Power2",
      onComplete: () => flash.destroy(),
    });

    // Skill particles
    for (let i = 0; i < 8; i++) {
      const particle = this.add.circle(entity.x, entity.y, 4, skillColor);
      const angle = (Math.PI * 2 * i) / 8;
      this.tweens.add({
        targets: particle,
        x: entity.x + Math.cos(angle) * 60,
        y: entity.y + Math.sin(angle) * 60,
        alpha: 0,
        duration: 300,
        onComplete: () => particle.destroy(),
      });
    }

    // Skill text
    const text = this.add
      .text(entity.x, entity.y - GRID_SIZE, skillKey, {
        fontSize: "24px",
        color: "#ffffff",
        stroke: "#000000",
        strokeThickness: 3,
      })
      .setOrigin(0.5);

    this.tweens.add({
      targets: text,
      alpha: 0,
      y: entity.y - GRID_SIZE * 1.5,
      duration: 500,
      ease: "Power2",
      onComplete: () => text.destroy(),
    });

    // Screen shake for skill
    this.cameras.main.shake(120, 0.01);

    this.cameras.main.shake(100, 0.01);
  }
}

const config: Phaser.Types.Core.GameConfig = {
  type: Phaser.AUTO,
  width: MAP_WIDTH * GRID_SIZE + ((!MOBILE_TRIAL && (TACTICAL_SCENARIO || LOADOUT_EXPERIMENT)) ? 350 : 0),
  ...(AUTHENTICATED_CLIENT?{scale:{mode:Phaser.Scale.FIT,autoCenter:Phaser.Scale.NO_CENTER,width:576,height:536}}:{}),
  ...(MOBILE_TRIAL?{scale:{mode:Phaser.Scale.FIT,autoCenter:Phaser.Scale.NO_CENTER,width:576,height:480}}:{}),
  height: MOBILE_TRIAL ? 480 : LOADOUT_EXPERIMENT ? 850 : MAP_HEIGHT * GRID_SIZE + 56,
  parent: "app",
  backgroundColor: "#111111",
  scene: [ArenaScene, RankingScene],
  pipeline: { LiquidPipeline: LiquidPipeline } as any,
};

if(MOBILE_TRIAL){document.body.style.margin="0";document.body.style.background="#171717";const app=document.getElementById("app")!;app.style.width="100%";app.style.maxWidth="576px";}
if(AUTHENTICATED_CLIENT){document.body.style.margin="0";document.body.style.background="#171b22";const app=document.getElementById("app")!;app.style.width="100%";app.style.maxWidth="576px";app.style.margin="0 auto";app.style.color="#f1f3f6";app.style.font="16px system-ui";app.style.lineHeight="1.5";}
function startGame(){
 const game=new Phaser.Game(config);
 game.events.once(Phaser.Core.Events.READY,()=>{document.documentElement.dataset.meowRenderer=game.renderer.type===Phaser.CANVAS?"canvas":"webgl";});
}
if(AUTHENTICATED_CLIENT){
 const app=document.getElementById("app")!;app.textContent="Comprobando sesión antes de abrir el juego…";
 const openBounded=async():Promise<HostedSession>=>{
  for(let attempt=0;;attempt++){
   try{return await HostedSession.open(location);}
   catch(error){
    if(!admissionRetryable(error)||attempt>=ADMISSION_RETRY_DELAYS_MS.length)throw error;
    app.textContent=`Tu encuentro todavía no está disponible. Reintentando ${attempt+1}/${ADMISSION_RETRY_DELAYS_MS.length}… No se abrió conexión de juego.`;
    await new Promise(r=>setTimeout(r,ADMISSION_RETRY_DELAYS_MS[attempt]));
   }
  }
 };
 void openBounded().then(session=>{
  authenticatedSession=session;app.style.maxWidth="576px";app.textContent="";startGame();
 }).catch(async error=>{
  if(error instanceof HostedAdmissionError&&error.state==="waiting"){
   // The ranking is the first screen of a browser session when there is no match to resume; the roster stays one link away (?roster=1).
   {let landed=true;try{landed=sessionStorage.getItem("meow-landed")==="1";if(!landed)sessionStorage.setItem("meow-landed","1");}catch{landed=true;}
    if(!landed&&!new URLSearchParams(location.search).has("roster")){location.replace("/ranked-queue.html");return;}}
   try{
    const meResp=await fetch("/me",{credentials:"same-origin",cache:"no-store",signal:AbortSignal.timeout(10_000)});
    if(!meResp.ok)throw new Error(meResp.status===401?"Session required":"Account check failed");
    const meBody:unknown=await meResp.json();
    if(!meBody||typeof meBody!=="object"||!("player_id" in meBody)||typeof meBody.player_id!=="string"||!meBody.player_id.trim())throw new Error("Invalid account response");
    app.style.maxWidth="1100px";
    await mountHostedPreparation(app,meBody.player_id,()=>location.reload());
    {const q=document.createElement("a");q.id="hosted-ranked-queue-link";q.href="/ranked-queue.html";q.textContent="Ranking: buscar rival humano de nivel parecido (usa tu alineación guardada)";q.style.cssText="display:block;margin:12px auto;max-width:900px;padding:14px 16px;background:#16324a;color:#bff2ff;border:2px solid #8ee9ff;border-radius:8px;font:700 17px system-ui;text-align:center;text-decoration:none;box-sizing:border-box";app.prepend(q);}
    return;
   }catch(prepErr){
    error=prepErr;
   }
  }
  app.textContent=error instanceof HostedAdmissionError?admissionMessage(error):error instanceof Error&&error.message!=="Session required"?error.message:"No se pudo comprobar la sesión. No se abrió conexión de juego.";
  app.style.boxSizing="border-box";app.style.padding="24px";
  const retry=document.createElement("button");retry.textContent="Volver a consultar sesión";Object.assign(retry.style,{display:"block",minHeight:"48px",marginTop:"20px",font:"inherit"});retry.onclick=()=>location.reload();
  app.append(retry);
  if(error instanceof Error&&error.message==="Session required"){app.textContent="Acceso privado. Ingresá con tu cuenta y tu contraseña.";retry.remove();mountPrivatePassword(app,()=>location.reload());}
 });
}else startGame();

