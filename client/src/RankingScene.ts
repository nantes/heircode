import Phaser from "phaser";

interface RankingEntry {
  player_id: string;
  score: number;
  season: number;
}

export class RankingScene extends Phaser.Scene {
  constructor() {
    super("RankingScene");
  }

  create() {
    const { width, height } = this.scale;

    this.add
      .text(width / 2, 50, "RANKING DE TEMPORADA", {
        fontSize: "32px",
        color: "#ffffff",
        fontStyle: "bold",
      })
      .setOrigin(0.5);

    this.fetchRankings();

    const backButton = this.add
      .text(width / 2, height - 50, "VOLVER", {
        fontSize: "24px",
        color: "#00ff00",
        backgroundColor: "#222222",
        padding: { x: 10, y: 5 },
      })
      .setOrigin(0.5)
      .setInteractive({ useHandCursor: true });

    backButton.on("pointerdown", () => {
      this.scene.start("ArenaScene");
    });

    backButton.on("pointerover", () =>
      backButton.setStyle({ color: "#ffffff" }),
    );
    backButton.on("pointerout", () =>
      backButton.setStyle({ color: "#00ff00" }),
    );
  }

  async fetchRankings() {
    try {
      const response = await fetch("http://localhost:3000/rankings");
      const data: RankingEntry[] = await response.json();
      this.displayRankings(data);
    } catch (error) {
      console.error("Error fetching rankings:", error);
      this.add
        .text(this.scale.width / 2, 200, "Error al cargar rankings", {
          fontSize: "20px",
          color: "#ff0000",
        })
        .setOrigin(0.5);
    }
  }

  displayRankings(rankings: RankingEntry[]) {
    const { width } = this.scale;
    let yPos = 120;

    const header = `POS   JUGADOR          SCORE   S.`;
    this.add.text(width / 2 - 180, yPos, header, {
      fontSize: "18px",
      color: "#aaaaaa",
      fontFamily: "monospace",
    });
    yPos += 30;

    rankings.forEach((entry, index) => {
      const pos = (index + 1).toString().padStart(2, " ");
      const name = entry.player_id.substring(0, 15).padEnd(15, " ");
      const score = entry.score.toString().padStart(7, " ");
      const season = entry.season.toString().padStart(2, " ");

      const row = `${pos}    ${name}  ${score}  ${season}`;

      this.add.text(width / 2 - 180, yPos, row, {
        fontSize: "18px",
        color: index === 0 ? "#ffff00" : "#ffffff",
        fontFamily: "monospace",
      });
      yPos += 25;
    });

    if (rankings.length === 0) {
      this.add
        .text(width / 2, 250, "No hay datos disponibles", {
          fontSize: "20px",
          color: "#888888",
        })
        .setOrigin(0.5);
    }
  }
}

