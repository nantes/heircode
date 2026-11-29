import type { GameMessage } from './messages';
type Report = Extract<GameMessage, { type: 'LabReport' }>['payload'];

const label = (id: string) => (/^\d+$/.test(id) ? '#' + id : id);

/** One line per recorded skill use: who used what on whom and the hp/position changes the server saw.
 * Observed facts only. Empty when the match has no recorded events (older matches). */
export function skillEventLines(report: Report): string[] {
  return (report.last_skill_events || []).map((e, i) => {
    const name = e.skill.replace(/^(Filo|Placa|Orbe)/, '');
    const target = e.target_id === e.caster_id ? 'sí mismo' : label(e.target_id);
    const changes = e.changes.map((c) => {
      const parts: string[] = [];
      if (c.hp_before !== c.hp_after) parts.push(`HP ${c.hp_before} → ${Math.max(0, c.hp_after)}`);
      if (c.from[0] !== c.to[0] || c.from[1] !== c.to[1])
        parts.push(`posición (${c.from[0] + 1},${c.from[1] + 1}) → (${c.to[0] + 1},${c.to[1] + 1})`);
      const gained = (c.buffs_after || []).filter((b) => !(c.buffs_before || []).some((o) => JSON.stringify(o) === JSON.stringify(b)));
      for (const b of gained) if (b.DefenseUp !== undefined) parts.push(`Defensa 50% activa, ${b.DefenseUp} turnos`);
      return `${label(c.entity_id)}: ${parts.join(', ')}`;
    });
    return `${i + 1}. ${label(e.caster_id)} usó ${name} sobre ${target}. ${changes.length ? changes.join('; ') : 'Sin cambio de HP, posición ni efecto de estado registrado.'}`;
  });
}
