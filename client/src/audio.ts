export type SfxCategory = "combat" | "ui" | "environment" | "feedback";

export interface SfxConfig {
  category: SfxCategory;
  file: string;
  volume: number;
  loop: boolean;
  variation?: string[];
}

export const SFX_BANK: Record<string, SfxConfig> = {
  // Combat
  melee_whoosh: {
    category: "combat",
    file: "combat_melee_whoosh.wav",
    volume: 0.8,
    loop: false,
    variation: ["light", "heavy"],
  },
  melee_impact: {
    category: "combat",
    file: "combat_melee_impact.wav",
    volume: 1.0,
    loop: false,
    variation: ["light", "heavy", "critical"],
  },
  skill_filo_thrust: {
    category: "combat",
    file: "combat_skill_filo_thrust.wav",
    volume: 0.9,
    loop: false,
  },
  skill_filo_spin: {
    category: "combat",
    file: "combat_skill_filo_spin.wav",
    volume: 0.9,
    loop: false,
  },
  skill_placa_pulse: {
    category: "combat",
    file: "combat_skill_placa_pulse.wav",
    volume: 0.85,
    loop: false,
  },
  skill_orbe_warp: {
    category: "combat",
    file: "combat_skill_orbe_warp.wav",
    volume: 0.8,
    loop: false,
  },
  hit_react: {
    category: "feedback",
    file: "feedback_hit_react.wav",
    volume: 0.7,
    loop: false,
    variation: ["1", "2", "3"],
  },
  death: {
    category: "feedback",
    file: "feedback_death.wav",
    volume: 1.0,
    loop: false,
  },

  // UI
  button_click: {
    category: "ui",
    file: "ui_button_click.wav",
    volume: 0.6,
    loop: false,
  },
  menu_open: {
    category: "ui",
    file: "ui_menu_open.wav",
    volume: 0.5,
    loop: false,
  },
  menu_close: {
    category: "ui",
    file: "ui_menu_close.wav",
    volume: 0.5,
    loop: false,
  },
  match_found: {
    category: "ui",
    file: "ui_match_found.wav",
    volume: 0.8,
    loop: false,
  },
  countdown: {
    category: "ui",
    file: "ui_countdown_beep.wav",
    volume: 0.7,
    loop: false,
  },
  victory: {
    category: "ui",
    file: "ui_victory_fanfare.wav",
    volume: 1.0,
    loop: false,
  },
  defeat: {
    category: "ui",
    file: "ui_defeat_jingle.wav",
    volume: 0.8,
    loop: false,
  },

  // Environment
  tile_walk: {
    category: "environment",
    file: "env_tile_walk.wav",
    volume: 0.3,
    loop: false,
    variation: ["1", "2", "3", "4"],
  },
  hazard_fire: {
    category: "environment",
    file: "env_hazard_fire_loop.wav",
    volume: 0.4,
    loop: true,
  },
  hazard_water: {
    category: "environment",
    file: "env_hazard_water_loop.wav",
    volume: 0.4,
    loop: true,
  },
};

export type MusicState =
  | "menu"
  | "match_intro"
  | "match_combat"
  | "match_low_hp"
  | "match_victory"
  | "match_defeat";

export interface MusicTrack {
  file: string;
  bpm: number;
  crossfadeMs: number;
}

export const MUSIC_TRACKS: Record<MusicState, MusicTrack> = {
  menu: {
    file: "music_menu.mp3",
    bpm: 90,
    crossfadeMs: 2000,
  },
  match_intro: {
    file: "music_match_intro.mp3",
    bpm: 110,
    crossfadeMs: 1500,
  },
  match_combat: {
    file: "music_match_combat.mp3",
    bpm: 125,
    crossfadeMs: 1000,
  },
  match_low_hp: {
    file: "music_match_low_hp.mp3",
    bpm: 140,
    crossfadeMs: 800,
  },
  match_victory: {
    file: "music_match_victory.mp3",
    bpm: 140,
    crossfadeMs: 500,
  },
  match_defeat: {
    file: "music_match_defeat.mp3",
    bpm: 80,
    crossfadeMs: 2000,
  },
};

export interface AudioSettings {
  musicVolume: number;
  sfxVolume: number;
  ambientVolume: number;
  muted: boolean;
}

export const DEFAULT_AUDIO_SETTINGS: AudioSettings = {
  musicVolume: 70,
  sfxVolume: 80,
  ambientVolume: 50,
  muted: false,
};

export function clampVolume(vol: number): number {
  return Math.max(0, Math.min(100, vol));
}

export function volumeToDb(percent: number): number {
  if (percent === 0) return -Infinity;
  return 20 * Math.log10(percent / 100);
}

export function getMusicVolumeMultiplier(state: MusicState): number {
  switch (state) {
    case "match_combat":
      return 0.6;
    case "match_intro":
    case "match_victory":
      return 1.0;
    case "match_low_hp":
      return 0.8;
    default:
      return 0.7;
  }
}

export class AudioManager {
  private musicVolume: number;
  private sfxVolume: number;
  private ambientVolume: number;
  private muted: boolean;
  private currentMusic:
    | Phaser.Sound.NoAudioSound
    | Phaser.Sound.HTML5AudioSound
    | Phaser.Sound.WebAudioSound
    | null = null;
  private currentMusicState: MusicState = "menu";
  private scene: Phaser.Scene;

  constructor(scene: Phaser.Scene) {
    this.scene = scene;
    const settings = DEFAULT_AUDIO_SETTINGS;
    this.musicVolume = settings.musicVolume;
    this.sfxVolume = settings.sfxVolume;
    this.ambientVolume = settings.ambientVolume;
    this.muted = settings.muted;
  }

  setMusicVolume(volume: number): void {
    this.musicVolume = clampVolume(volume);
    if (this.currentMusic && !this.muted) {
      this.currentMusic.setVolume(this.calculateMusicVolume());
    }
  }

  setSfxVolume(volume: number): void {
    this.sfxVolume = clampVolume(volume);
  }

  setAmbientVolume(volume: number): void {
    this.ambientVolume = clampVolume(volume);
  }

  setMuted(muted: boolean): void {
    this.muted = muted;
    if (muted && this.currentMusic) {
      this.currentMusic.pause();
    } else if (!muted && this.currentMusic) {
      this.currentMusic.resume();
    }
  }

  private calculateMusicVolume(): number {
    if (this.muted) return 0;
    const multiplier = getMusicVolumeMultiplier(this.currentMusicState);
    return (this.musicVolume / 100) * multiplier;
  }

  private calculateSfxVolume(baseVolume: number = 1.0): number {
    if (this.muted) return 0;
    return (this.sfxVolume / 100) * baseVolume;
  }

  playMusic(state: MusicState, fade: boolean = true): void {
    if (state === this.currentMusicState && this.currentMusic) {
      return;
    }

    const track = MUSIC_TRACKS[state];

    if (this.currentMusic) {
      if (fade) {
        (
          this.currentMusic as unknown as { fadeOut: (ms: number) => void }
        ).fadeOut(track.crossfadeMs);
      } else {
        this.currentMusic.stop();
      }
    }

    const volume = this.calculateMusicVolume();
    const newMusic = this.scene.sound.add(track.file, {
      volume,
      loop: true,
    });

    if (fade) {
      newMusic.setVolume(0);
      (
        newMusic as unknown as { fadeIn: (volume: number, ms: number) => void }
      ).fadeIn(volume, track.crossfadeMs);
    }

    newMusic.play();
    this.currentMusic = newMusic;
    this.currentMusicState = state;
  }

  playSfx(key: string, variation?: string): void {
    if (this.muted) return;

    const config = SFX_BANK[key];
    if (!config) return;

    let file = config.file;
    if (variation && config.variation) {
      const variant =
        config.variation[Math.floor(Math.random() * config.variation.length)];
      file = file.replace(".wav", `_${variant}.wav`);
    } else if (config.variation) {
      const variant =
        config.variation[Math.floor(Math.random() * config.variation.length)];
      file = file.replace(".wav", `_${variant}.wav`);
    }

    const sfx = this.scene.sound.add(file, {
      volume: this.calculateSfxVolume(config.volume),
    });
    sfx.play();

    sfx.once("complete", () => {
      sfx.destroy();
    });
  }

  stopAll(): void {
    if (this.currentMusic) {
      this.currentMusic.stop();
      this.currentMusic = null;
    }
    this.scene.sound.stopAll();
  }

  getSettings(): AudioSettings {
    return {
      musicVolume: this.musicVolume,
      sfxVolume: this.sfxVolume,
      ambientVolume: this.ambientVolume,
      muted: this.muted,
    };
  }
}

export function getSfxForEvent(event: string): string[] {
  const eventMap: Record<string, string[]> = {
    attack: ["melee_whoosh", "melee_impact"],
    skill_q_filo: ["skill_filo_thrust"],
    skill_e_filo: ["skill_filo_spin"],
    skill_q_placa: ["skill_placa_pulse"],
    skill_e_placa: ["skill_placa_pulse"],
    skill_q_orbe: ["skill_orbe_warp"],
    skill_e_orbe: ["skill_orbe_warp"],
    hit: ["hit_react"],
    death: ["death"],
    move: ["tile_walk"],
    button: ["button_click"],
    menu_open: ["menu_open"],
    menu_close: ["menu_close"],
    match_found: ["match_found"],
    countdown: ["countdown"],
    victory: ["victory"],
    defeat: ["defeat"],
  };

  return eventMap[event] || [];
}

