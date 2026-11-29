import Phaser from "phaser";

export interface Settings {
  music: number;
  sfx: number;
  ambient: number;
  muted: boolean;
}

export const DEFAULT_SETTINGS: Settings = {
  music: 70,
  sfx: 80,
  ambient: 50,
  muted: false,
};

export function clampVolume(vol: number): number {
  return Math.max(0, Math.min(100, vol));
}

export function formatHp(hp: number, maxHp: number): string {
  return `${hp}/${maxHp}`;
}

export function hpPercent(hp: number, maxHp: number): number {
  return Math.round((hp / maxHp) * 100);
}

export function formatApDots(current: number, max: number = 4): string {
  return "●".repeat(current) + "○".repeat(max - current);
}

export function formatCooldown(turns: number): string {
  return turns > 0 ? `${turns} turns` : "Ready";
}

export function isSkillDisabled(
  ap: number,
  cost: number,
  cooldown: number,
): boolean {
  return ap < cost || cooldown > 0;
}

export interface TutorialStep {
  step: number;
  title: string;
  instruction: string;
  highlightArea?: string;
  completed: boolean;
}

export const TUTORIAL_STEPS: TutorialStep[] = [
  {
    step: 1,
    title: "Movement",
    instruction: "Use WASD or Arrow Keys to move your unit.",
    highlightArea: "grid",
    completed: false,
  },
  {
    step: 2,
    title: "Attack",
    instruction: "Press SPACE to attack nearby enemies!",
    highlightArea: "enemy",
    completed: false,
  },
  {
    step: 3,
    title: "Skill Q",
    instruction: "Press Q to use your first skill!",
    highlightArea: "skillQ",
    completed: false,
  },
  {
    step: 4,
    title: "Skill E",
    instruction: "Press E to use your second skill!",
    highlightArea: "skillE",
    completed: false,
  },
  {
    step: 5,
    title: "Victory!",
    instruction: "Reduce enemy HP to 0 to win the match!",
    highlightArea: "enemy",
    completed: false,
  },
];

export const TIPS: Record<string, string> = {
  movement: "Try moving to an adjacent tile!",
  attack: "SPACE attacks nearby enemies",
  skillQ: "Q is your first skill - try it!",
  skillE: "E is your second skill - use it!",
  goal: "Reduce enemy HP to 0 to win!",
  ap: "Each action costs AP - plan wisely!",
  skills: "Skills are powerful but cost AP!",
};

export class HUDRenderer {
  private scene: Phaser.Scene;
  private hpText!: Phaser.GameObjects.Text;
  private apText!: Phaser.GameObjects.Text;
  private skillQContainer!: Phaser.GameObjects.Container;
  private skillEContainer!: Phaser.GameObjects.Container;
  private tooltipText!: Phaser.GameObjects.Text;

  constructor(scene: Phaser.Scene) {
    this.scene = scene;
    this.createHUD();
  }

  private createHUD(): void {
    const width = this.scene.cameras.main.width;

    // HP Bar Background
    this.scene.add
      .rectangle(width - 120, 20, 100, 20, 0x333333)
      .setOrigin(0, 0.5);

    // HP Bar Fill
    const hpBar = this.scene.add.rectangle(width - 120, 20, 100, 20, 0x00ff00);
    hpBar.setOrigin(0, 0.5);

    // HP Text
    this.hpText = this.scene.add.text(width - 130, 20, "100/100", {
      fontSize: "14px",
      color: "#ffffff",
    });
    this.hpText.setOrigin(1, 0.5);

    // AP Display
    this.apText = this.scene.add.text(width - 130, 50, "●●●●", {
      fontSize: "18px",
      color: "#00ffff",
      fontFamily: "Arial",
    });
    this.apText.setOrigin(1, 0.5);

    // Skill Buttons
    this.createSkillButton("Q", width - 130, 80);
    this.createSkillButton("E", width - 80, 80);

    // Tooltip
    this.tooltipText = this.scene.add.text(10, 10, "", {
      fontSize: "12px",
      color: "#ffffff",
      backgroundColor: "#000000aa",
      padding: { x: 8, y: 4 },
    });
    this.tooltipText.setVisible(false);
  }

  private createSkillButton(key: string, x: number, y: number): void {
    const container = this.scene.add.container(x, y);

    const bg = this.scene.add.rectangle(0, 0, 40, 40, 0x333333);
    bg.setStrokeStyle(2, 0x666666);

    const keyText = this.scene.add.text(0, 0, key, {
      fontSize: "20px",
      color: "#ffffff",
    });
    keyText.setOrigin(0.5);

    container.add([bg, keyText]);

    if (key === "Q") {
      this.skillQContainer = container;
    } else {
      this.skillEContainer = container;
    }
  }

  updateHp(hp: number, maxHp: number): void {
    const percent = hp / maxHp;
    const hpColor =
      percent > 0.5 ? 0x00ff00 : percent > 0.25 ? 0xffff00 : 0xff0000;
    this.hpText.setText(`${hp}/${maxHp}`);
    void hpColor; // Reserved for HP bar color update
  }

  updateAp(current: number): void {
    this.apText.setText(formatApDots(current));
  }

  showTooltip(text: string, x: number, y: number): void {
    this.tooltipText.setText(text);
    this.tooltipText.setPosition(x, y);
    this.tooltipText.setVisible(true);
  }

  hideTooltip(): void {
    this.tooltipText.setVisible(false);
  }

  destroy(): void {
    this.hpText.destroy();
    this.apText.destroy();
    this.skillQContainer.destroy();
    this.skillEContainer.destroy();
    this.tooltipText.destroy();
  }
}

export class MainMenuScene extends Phaser.Scene {
  private menuItems: string[] = ["Play", "Practice", "Settings", "Ranking"];
  private selectedIndex: number = 0;
  private menuTexts: Phaser.GameObjects.Text[] = [];
  private title!: Phaser.GameObjects.Text;
  private subtitle!: Phaser.GameObjects.Text;

  constructor() {
    super("MainMenuScene");
  }

  create(): void {
    this.cameras.main.setBackgroundColor(0x111122);

    // Title
    this.title = this.add.text(this.cameras.main.centerX, 100, "POLÍGONO", {
      fontSize: "64px",
      color: "#00ffff",
      fontFamily: "Arial Black",
    });
    this.title.setOrigin(0.5);

    // Subtitle
    this.subtitle = this.add.text(
      this.cameras.main.centerX,
      160,
      "TACTICAL ARENA",
      {
        fontSize: "24px",
        color: "#ff00ff",
      },
    );
    this.subtitle.setOrigin(0.5);

    // Menu Items
    this.createMenuItems();

    // Selection indicator
    this.updateSelection();

    // Input
    this.input.keyboard?.on("keydown-UP", () => {
      this.selectedIndex =
        (this.selectedIndex - 1 + this.menuItems.length) %
        this.menuItems.length;
      this.updateSelection();
    });

    this.input.keyboard?.on("keydown-DOWN", () => {
      this.selectedIndex = (this.selectedIndex + 1) % this.menuItems.length;
      this.updateSelection();
    });

    this.input.keyboard?.on("keydown-ENTER", () => {
      this.selectMenuItem(this.menuItems[this.selectedIndex]);
    });
  }

  private createMenuItems(): void {
    const startY = 250;
    const spacing = 60;

    this.menuItems.forEach((item, index) => {
      const text = this.add.text(
        this.cameras.main.centerX,
        startY + index * spacing,
        item,
        {
          fontSize: "32px",
          color: "#ffffff",
        },
      );
      text.setOrigin(0.5);
      this.menuTexts.push(text);
    });
  }

  private updateSelection(): void {
    this.menuTexts.forEach((text, index) => {
      if (index === this.selectedIndex) {
        text.setColor("#00ffff");
        text.setScale(1.1);
      } else {
        text.setColor("#888888");
        text.setScale(1);
      }
    });
  }

  private selectMenuItem(item: string): void {
    switch (item) {
      case "Play":
        this.scene.start("ArenaScene");
        break;
      case "Practice":
        this.scene.start("TutorialScene");
        break;
      case "Settings":
        this.scene.start("SettingsScene");
        break;
      case "Ranking":
        this.scene.start("RankingScene");
        break;
    }
  }
}

export class TutorialScene extends Phaser.Scene {
  private currentStep: number = 0;
  private stepText!: Phaser.GameObjects.Text;
  private instructionText!: Phaser.GameObjects.Text;
  private progressText!: Phaser.GameObjects.Text;

  constructor() {
    super("TutorialScene");
  }

  create(): void {
    this.cameras.main.setBackgroundColor(0x111122);

    // Step title
    this.stepText = this.add.text(this.cameras.main.centerX, 50, "", {
      fontSize: "36px",
      color: "#00ffff",
      fontFamily: "Arial Black",
    });
    this.stepText.setOrigin(0.5);

    // Instruction
    this.instructionText = this.add.text(this.cameras.main.centerX, 100, "", {
      fontSize: "20px",
      color: "#ffffff",
    });
    this.instructionText.setOrigin(0.5);

    // Progress
    this.progressText = this.add.text(this.cameras.main.centerX, 150, "", {
      fontSize: "16px",
      color: "#888888",
    });
    this.progressText.setOrigin(0.5);

    // Skip button
    const skipBtn = this.add
      .text(this.cameras.main.width - 20, 20, "Skip Tutorial", {
        fontSize: "14px",
        color: "#888888",
      })
      .setOrigin(1, 0);
    skipBtn.setInteractive();
    skipBtn.on("pointerdown", () => {
      this.scene.start("ArenaScene");
    });

    this.showStep(0);

    // Check for step completion
    this.input.keyboard?.on("keydown", () => {
      this.checkStepCompletion();
    });
  }

  private showStep(step: number): void {
    if (step >= TUTORIAL_STEPS.length) {
      this.scene.start("ArenaScene");
      return;
    }

    const stepData = TUTORIAL_STEPS[step];
    this.stepText.setText(`Step ${step + 1}: ${stepData.title}`);
    this.instructionText.setText(stepData.instruction);
    this.progressText.setText(
      `${step + 1} / ${TUTORIAL_STEPS.length} completed`,
    );
  }

  private checkStepCompletion(): void {
    // Simplified - in real implementation would check actual game actions
    const key = this.input.keyboard?.addKey("SPACE");
    if (key?.isDown) {
      this.currentStep++;
      this.showStep(this.currentStep);
    }
  }

  completeCurrentStep(): void {
    if (this.currentStep < TUTORIAL_STEPS.length) {
      TUTORIAL_STEPS[this.currentStep].completed = true;
      this.currentStep++;
      this.showStep(this.currentStep);
    }
  }
}

export class SettingsScene extends Phaser.Scene {
  private settings: Settings = { ...DEFAULT_SETTINGS };

  constructor() {
    super("SettingsScene");
  }

  create(): void {
    this.cameras.main.setBackgroundColor(0x111122);

    // Title
    this.add
      .text(this.cameras.main.centerX, 50, "SETTINGS", {
        fontSize: "36px",
        color: "#00ffff",
        fontFamily: "Arial Black",
      })
      .setOrigin(0.5);

    // Music slider
    this.createSlider("Music", 100, this.settings.music, (val) => {
      this.settings.music = val;
    });

    // SFX slider
    this.createSlider("SFX", 180, this.settings.sfx, (val) => {
      this.settings.sfx = val;
    });

    // Back button
    const backBtn = this.add
      .text(this.cameras.main.centerX, 300, "Back", {
        fontSize: "24px",
        color: "#00ffff",
      })
      .setOrigin(0.5);
    backBtn.setInteractive();
    backBtn.on("pointerdown", () => {
      this.scene.start("MainMenuScene");
    });
  }

  private createSlider(
    label: string,
    y: number,
    initial: number,
    onChange: (val: number) => void,
  ): void {
    const width = 200;
    const x = this.cameras.main.centerX - width / 2;

    // Label
    this.add.text(x - 80, y, label, {
      fontSize: "18px",
      color: "#ffffff",
    });

    // Track
    this.add.rectangle(x, y, width, 10, 0x333333);

    // Fill
    const fill = this.add.rectangle(
      x,
      y,
      (width * initial) / 100,
      10,
      0x00ffff,
    );
    fill.setOrigin(0, 0.5);

    // Handle
    const handle = this.add.rectangle(
      x + (width * initial) / 100,
      y,
      10,
      20,
      0xffffff,
    );
    handle.setInteractive();
    handle.on("drag", (_: unknown, dragX: number) => {
      const val = clampVolume(((dragX - x) / width) * 100);
      fill.width = (width * val) / 100;
      handle.x = x + (width * val) / 100;
      onChange(val);
    });
  }
}

