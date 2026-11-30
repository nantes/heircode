# Meow: propuesta de temporadas y banda A (borrador para Ivan)

Estado: PROPUESTA. Nada implementado. Todos los números son provisionales y NO están simulados todavía; la sección 5 dice cómo los verifico.

Nota (Ivan, via Main): las temporadas son infinitas. El cierre y el reinicio se repiten sin fin; las 6 temporadas del simulador son solo el largo de la prueba.

## 1. Qué hacen otros juegos (fuentes leídas)
- League of Legends: la liga se reinicia en cada ciclo anual con "soft reset": la posición inicial baja al menos 4 divisiones, y el MMR oculto se conserva. https://wiki.leagueoflegends.com/en-us/Rank
- Rocket League: rangos con divisiones; en su Temporada 2 buscó quitar peso a una victoria o derrota suelta y premiar la constancia. https://www.rocketleague.com/news/in-depth-look-at-season-2 . Cambió el sistema para frenar el "smurfing involuntario" (jugadores con rango muy por debajo de su nivel real). https://www.rocketleague.com/news/changes-to-rocket-leagues-competitive-rank-system-for-better-matches
- Valorant: 9 rangos, mismas reglas que el modo no clasificado, más apuestas. https://wiki.playvalorant.com/en-us/Competitive
- Glicko-2 (lo que Meow ya usa en rating.rs): el jugador que no juega solo gana incertidumbre (RD), no pierde rating. https://glicko.net/glicko/glicko2.pdf
Patrones comunes: (a) el rango visible cambia por temporada o por umbrales con colchón, no por una partida; (b) partidas de colocación al entrar; (c) al cerrar la temporada se comprime el rating hacia el centro; (d) ascenso/descenso por posición relativa, no solo por número fijo, cuando la población es pequeña. Esto último es mi lectura, no una cita de esas páginas.

## 2. Reglas propuestas
1. Una temporada dura 8 semanas (56 días), con fecha fija de cierre en UTC, un domingo. Un "campeonato" futuro puede ser el cierre de temporada; no hace falta definirlo ahora.
2. Durante la temporada la banda NO cambia. El rating sí se mueve. El jugador ve su banda y "proyección: sería A / sería B si la temporada cerrara hoy".
3. Una victoria nunca sube de banda. Se acabó el caso 1500 -> 1662 -> A.
4. Elegibilidad para cambio de banda al cierre: al menos 10 partidas ranked humanas en la temporada. Quien no llega mantiene su banda esa temporada; con 2 temporadas seguidas sin llegar, un jugador de A baja a B.
5. Cierre. Se ordenan los elegibles por rating:
   - Entra a A (desde B) quien esté en el top 20% de elegibles Y tenga rating >= band_a_min (1600, valor experimental actual).
   - Se queda en A quien esté en el top 35% de elegibles. Baja si queda fuera (colchón anti vaivén).
   - Si hay menos de 30 elegibles (ajustado tras simular, antes 10), no hay cambios de banda (con poca gente el porcentaje no significa nada).
6. Soft reset al cierre: rating nuevo = 1500 + 0.75 x (rating - 1500); RD sube a al menos 150, para que las primeras partidas de la temporada nueva muevan más.
7. Jugador nuevo: entra en B con 1500 y RD 350 (partidas de colocación implícitas: las primeras mueven mucho por el RD alto). Puede jugar desde el día uno, pero no ser promovido hasta el cierre. Si entra en los últimos 14 días, no es elegible ese cierre y su rating se conserva. Su ranking se ve como "colocación, N/10".
8. Aviso al jugador al abrir la temporada: "Subiste a A", "Bajaste a B", "Sigues en A/B" y por qué (posición y partidas).
9. Sin premios nuevos. Solo la insignia de banda. No invento recompensas.
10. Gancho de mercado: el historial de temporada es una tabla de solo añadir (season_id, jugador, rating, banda, posición); el rating sigue en el jugador. Compatible con lo que Ivan fijó.

## 3. Ejemplo
Jugador nuevo gana 8 de 10: rating sube a ~1650, banda B, "proyección: A" si es top 20%. En el cierre, si es top 20% y >= 1600, pasa a A; luego soft reset a ~1612. Si pierde su primer mes, no pasa a nada hasta el cierre.

## 4. Qué cambia en el código si se aprueba
- rating.rs: `season_close(entries, cfg)` pura y determinista (sin I/O), con cfg: season_days, min_matches, promo_pct, keep_pct, reset_factor, rd_floor.
- rating_store: `band` se lee de una columna por jugador (hoy se calcula con band_a_min sobre el rating); tabla `season_history`; cierre en UNA transacción, idempotente por season_id, con bloqueo asesor para que dos instancias no cierren dos veces.
- Cierre disparado por fecha en el runner; recuperable tras caída.
- Cliente: texto de proyección y aviso de temporada.
- Migración: jugadores existentes conservan su banda actual y entran con RD alto.

## 5. Cómo lo verifico (antes de pedir aprobación de números)
Simulación local, determinista, usando el Glicko-2 real de rating.rs (no una copia), población sintética con habilidad normal, emparejamiento por cercanía de rating, partidas con resultado probabilístico según habilidad. Escenarios: 6, 20, 100 y 500 jugadores; 6 temporadas; jugadores nuevos entrando cada semana; un fuerte oculto; un débil con suerte; jugadores inactivos.
Métricas y umbral objetivo (propuestos, a discutir):
- Tamaño de A entre 15% y 30% de los elegibles.
- Cambios de banda por temporada <= 25% de A (sin vaivén).
- Un jugador fuerte nuevo (top 5% real) llega a A en <= 2 temporadas en >= 80% de las corridas.
- Un jugador débil (mediana o menos) llega a A por suerte en < 2% de las corridas.
- Con N<10 no hay cambios. Cierre repetido no cambia nada (idempotencia). Test PG del cierre con caída a mitad.
Entregables: la función pura con tests, el simulador con CSV de resultados y la tabla de métricas. Si las métricas fallan, ajusto porcentajes y te muestro el antes y después.

## 6. Decisiones que quedan para Ivan
1. ¿Temporada de 8 semanas con cierre en fecha fija, o más corta/larga?
2. ¿Ascenso relativo (top 20%) más suelo 1600, como propongo, o solo relativo?
3. ¿Aceptas que nadie cambie de banda a mitad de temporada, ni siquiera con una racha muy fuerte?
Si no responde, no implemento.

## Implementation status (local, not deployed, not wired to a timer)
- `season.rs`: pure `season_close` plus ignored simulator (min_eligible 30 after simulating).
- `rating_store.rs`: migration (band, season_matches, inactive_seasons, season_closes, season_history; existing players keep the band their rating implied at migration time); `settle_pair_in_tx` counts a season match; `close_season` (advisory lock + marker + row locks, one transaction, idempotent); `close_due_season` (closes only the latest finished season); `read_display` now reads the stored band, so one win no longer shows band A.
- Tests (fresh PG): concurrent close (6 closers, one wins), replay changes nothing, top 20% with floor, soft reset, inactivity drop, a win keeps band B.
- Not done: scheduler call to `close_due_season`, client "projected band" text and season-change notice.
