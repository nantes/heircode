import type {SkillType} from './messages';
// Mirrors the current experimental engine, not the wider design document.
export const skillDescriptions:Record<SkillType,string>={
 FiloEstocada:'Estocada: 2 AP, alcance 1, daño base 35; +20% si rival está bajo 50% de su máximo de combate (sin genética, umbral 50 HP), empuja hasta 1 casilla, espera 2 turnos propios',
 FiloTorbellino:'Torbellino: 3 AP, vecinos cardinales a 1 casilla de quien actúa, daño base 25 también a aliados, espera 3 turnos propios',
 PlacaFortaleza:'Fortaleza: 2 AP, reduce a la mitad el daño recibido por quien actúa hasta el inicio de su segunda activación siguiente, espera 3 turnos propios',
 PlacaPulso:'Pulso: 3 AP, alcance 2, daño base 20 al rival y sus vecinos cardinales, también a aliados y a quien actúa si está en el área; empuja solo al objetivo hasta 1 casilla por eje, espera 3 turnos propios',
 OrbeSingularidad:'Singularidad: 3 AP, alcance 3, daño base 40, atrae hasta 2 casillas por eje, espera 4 turnos propios',
 OrbeTeleport:'Teleport: 2 AP, alcance 4, intercambia posiciones con un rival vivo, sin daño directo, espera 3 turnos propios',
};
export const skillRulesNote='Alcance: distancia en horizontal más vertical. El daño base se escala por la potencia genética del atacante, se redondea y luego cambia por defensa o terreno. Estocada añade 20% al estar bajo la mitad del máximo del encuentro. Empujes y atracción se detienen ante unidades vivas, bordes o muros; empujar contra un muro lo rompe y añade daño. Las esperas bajan al comenzar la siguiente activación del mismo individuo. Teleport intercambia los extremos, no recorre las casillas intermedias.';
