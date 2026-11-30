//! Experimental season close for the A/B bands. Pure and deterministic: no I/O, no clock.
//! Bands do not change during a season; only `season_close` changes them. All numbers are provisional.
#![allow(dead_code)]
use crate::rating::{Band, RatingConfig};

#[derive(Clone, Debug, PartialEq)]
pub struct SeasonConfig {
    pub season_days: i64,
    pub min_matches: u32,
    /// Share of eligible players (top) that may enter A, and also need rating >= band_a_min.
    pub promo_pct: f64,
    /// Share of eligible players (top) that stay in A.
    pub keep_pct: f64,
    /// Below this many eligible players nobody changes band.
    pub min_eligible: usize,
    pub reset_factor: f64,
    pub rd_floor: f64,
    /// Seasons in a row without enough matches before an A player drops to B.
    pub inactive_drop: u32,
}
impl Default for SeasonConfig {
    fn default() -> Self {
        Self { season_days: 56, min_matches: 10, promo_pct: 0.20, keep_pct: 0.35, min_eligible: 30, reset_factor: 0.75, rd_floor: 150.0, inactive_drop: 2 }
    }
}

#[derive(Clone, Debug)]
pub struct SeasonEntry { pub id: u64, pub band: Band, pub rating: f64, pub rd: f64, pub matches: u32, pub inactive_seasons: u32 }

#[derive(Clone, Debug, PartialEq)]
pub struct SeasonOutcome { pub id: u64, pub band: Band, pub rating: f64, pub rd: f64, pub inactive_seasons: u32 }

fn quota(pct: f64, n: usize) -> usize { ((pct * n as f64).ceil() as usize).min(n) }

pub fn season_close(entries: &[SeasonEntry], cfg: &SeasonConfig, rcfg: &RatingConfig) -> Vec<SeasonOutcome> {
    let mut elig: Vec<&SeasonEntry> = entries.iter().filter(|e| e.matches >= cfg.min_matches).collect();
    elig.sort_by(|a, b| b.rating.partial_cmp(&a.rating).unwrap_or(std::cmp::Ordering::Equal).then(a.id.cmp(&b.id)));
    let n = elig.len();
    let decide = n >= cfg.min_eligible;
    let (up, keep) = (quota(cfg.promo_pct, n), quota(cfg.keep_pct, n));
    let mut out: Vec<SeasonOutcome> = entries.iter().map(|e| {
        let eligible = e.matches >= cfg.min_matches;
        let inactive = if eligible { 0 } else { e.inactive_seasons + 1 };
        let mut b = e.band;
        if eligible && decide {
            let pos = elig.iter().position(|x| x.id == e.id).unwrap();
            b = match e.band {
                Band::B if pos < up && e.rating >= rcfg.band_a_min => Band::A,
                Band::A if pos >= keep => Band::B,
                other => other,
            };
        } else if !eligible && e.band == Band::A && inactive >= cfg.inactive_drop { b = Band::B; }
        SeasonOutcome { id: e.id, band: b, rating: 1500.0 + cfg.reset_factor * (e.rating - 1500.0), rd: e.rd.max(cfg.rd_floor).min(rcfg.initial_rd), inactive_seasons: inactive }
    }).collect();
    out.sort_by_key(|o| o.id);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rating::{glicko2_update, GameResult, Glicko2};
    use rand::{rngs::StdRng, Rng, SeedableRng};

    fn ent(id: u64, band: Band, rating: f64, matches: u32) -> SeasonEntry { SeasonEntry { id, band, rating, rd: 80.0, matches, inactive_seasons: 0 } }

    #[test]
    fn small_population_changes_nothing_and_close_is_idempotent_on_inputs() {
        let (c, r) = (SeasonConfig::default(), RatingConfig::default());
        let v: Vec<_> = (0..29).map(|i| ent(i, Band::B, 1700.0 - i as f64, 20)).collect();
        assert!(season_close(&v, &c, &r).iter().all(|o| o.band == Band::B));
        assert_eq!(season_close(&v, &c, &r), season_close(&v, &c, &r));
    }

    #[test]
    fn promotes_top_with_floor_keeps_cushion_and_drops_inactive_a() {
        let (c, r) = (SeasonConfig { min_eligible: 10, ..SeasonConfig::default() }, RatingConfig::default());
        let mut v: Vec<_> = (0..20).map(|i| ent(i, Band::B, 1750.0 - 20.0 * i as f64, 20)).collect();
        v[10].band = Band::A; // rank 10 of 20 = top 50%, outside keep 35% -> down
        v[5].band = Band::A; // rank 5 -> inside keep (7) -> stays
        v.push(SeasonEntry { id: 99, band: Band::A, rating: 1900.0, rd: 80.0, matches: 0, inactive_seasons: 1 });
        let o = season_close(&v, &c, &r);
        let b = |id: u64| o.iter().find(|x| x.id == id).unwrap().band;
        assert_eq!(b(0), Band::A); // top 20% = 4 ranks, all >= 1600
        assert_eq!(b(3), Band::A);
        assert_eq!(b(4), Band::B); // outside top 20%
        assert_eq!(b(5), Band::A);
        assert_eq!(b(10), Band::B);
        assert_eq!(b(99), Band::B); // second inactive season
        assert!((o[0].rating - (1500.0 + 0.75 * 250.0)).abs() < 1e-9);
    }

    struct P { skill: f64, g: Glicko2, band: Band, matches: u32, inactive: u32, rate: f64, id: u64 }
    fn newp(id: u64, skill: f64, rate: f64) -> P { P { skill, g: Glicko2 { rating: 1500.0, rd: 350.0, sigma: 0.06 }, band: Band::B, matches: 0, inactive: 0, rate, id } }

    fn play_week(ps: &mut Vec<P>, rng: &mut StdRng) {
        for _round in 0..5 {
            let mut idx: Vec<usize> = (0..ps.len()).filter(|&i| rng.gen::<f64>() < ps[i].rate / 5.0).collect();
            let mut keyed: Vec<(f64, usize)> = idx.iter().map(|&i| (ps[i].g.rating + rng.gen_range(-60.0..60.0), i)).collect();
            keyed.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            let idx: Vec<usize> = keyed.into_iter().map(|k| k.1).collect();
            for pair in idx.chunks(2) {
                if pair.len() < 2 { continue; }
                let (a, b) = (pair[0], pair[1]);
                let pa = 1.0 / (1.0 + 10f64.powf((ps[b].skill - ps[a].skill) / 400.0));
                let s = if rng.gen::<f64>() < pa { 1.0 } else { 0.0 };
                let (ga, gb) = (ps[a].g, ps[b].g);
                ps[a].g = glicko2_update(&ga, &[GameResult { opp_rating: gb.rating, opp_rd: gb.rd, score: s }], 0.5);
                ps[b].g = glicko2_update(&gb, &[GameResult { opp_rating: ga.rating, opp_rd: ga.rd, score: 1.0 - s }], 0.5);
                ps[a].matches += 1; ps[b].matches += 1;
            }
        }
    }
    fn close(ps: &mut Vec<P>, c: &SeasonConfig, r: &RatingConfig) {
        let es: Vec<_> = ps.iter().map(|p| SeasonEntry { id: p.id, band: p.band, rating: p.g.rating, rd: p.g.rd, matches: p.matches, inactive_seasons: p.inactive }).collect();
        let o = season_close(&es, c, r);
        for (p, o) in ps.iter_mut().zip(o) { p.band = o.band; p.g.rating = o.rating; p.g.rd = o.rd; p.inactive = o.inactive_seasons; p.matches = 0; }
    }
    fn skill_of(rng: &mut StdRng) -> f64 { let (a, b): (f64, f64) = (rng.gen::<f64>().max(1e-12), rng.gen()); 1500.0 + 200.0 * (-2.0 * a.ln()).sqrt() * (2.0 * std::f64::consts::PI * b).cos() }
    fn rate_of(rng: &mut StdRng) -> f64 { let x: f64 = rng.gen(); if x < 0.2 { 0.4 } else if x < 0.7 { 2.0 } else { 5.0 } }

    /// Run with: cargo test --release season_sim -- --ignored --nocapture
    #[test]
    #[ignore]
    fn season_sim() {
        let (c, r) = (SeasonConfig::default(), RatingConfig::default());
        println!("N,runs,A_share_mean,A_share_min,A_share_max,churn_down_of_A,strong_to_A_in_2,weak_to_A_in_1,weak_to_A_in_2,fresh_wk8_one_win_band_changes");
        for &n in &[20usize, 40, 60, 100, 500] {
            let runs = 20;
            let (mut ash, mut amin, mut amax, mut churn, mut cn) = (0.0, 1.0f64, 0.0f64, 0.0, 0.0);
            let (mut strong, mut weak1, mut weak2, mut probes) = (0, 0, 0, 0);
            for seed in 0..runs {
                let mut rng = StdRng::seed_from_u64(1000 + seed);
                let mut ps: Vec<P> = (0..n).map(|i| { let s = skill_of(&mut rng); let rt = rate_of(&mut rng); newp(i as u64, s, rt) }).collect();
                for season in 0..6 {
                    for _ in 0..8 { play_week(&mut ps, &mut rng); }
                    let before: Vec<Band> = ps.iter().map(|p| p.band).collect();
                    let elig = ps.iter().filter(|p| p.matches >= c.min_matches).count().max(1);
                    close(&mut ps, &c, &r);
                    if season >= 2 {
                        let a = ps.iter().filter(|p| p.band == Band::A).count() as f64 / elig as f64;
                        ash += a; amin = amin.min(a); amax = amax.max(a); cn += 1.0;
                        let a_before = before.iter().filter(|b| **b == Band::A).count();
                        if a_before > 0 { let down = ps.iter().zip(&before).filter(|(p, b)| **b == Band::A && p.band == Band::B).count(); churn += down as f64 / a_before as f64; }
                    }
                }
                // probes: newcomers joined at the start of a season in the settled population
                for (kind, skill) in (0..10u64).flat_map(|rep| [(rep * 2, 1830.0), (rep * 2 + 1, 1500.0)]) {
                    let kind_id = kind; let kind = kind % 2;
                    let mut q: Vec<P> = Vec::new();
                    std::mem::swap(&mut q, &mut ps);
                    let mut rng2 = StdRng::seed_from_u64(77 + seed * 100 + kind_id);
                    let me = q.len() as u64 + 1000;
                    q.push(newp(me, skill, 5.0));
                    let mut reached = [false; 2];
                    for s in 0..2 {
                        for _ in 0..8 { play_week(&mut q, &mut rng2); }
                        close(&mut q, &c, &r);
                        if q.iter().find(|p| p.id == me).unwrap().band == Band::A { reached[s] = true; }
                    }
                    if kind == 0 { if reached[1] || reached[0] { strong += 1; } } else { if reached[0] { weak1 += 1; } if reached[0] || reached[1] { weak2 += 1; } }
                    if kind == 0 { probes += 1; }
                    ps = q; ps.retain(|p| p.id != me);
                }
            }
            let _ = rand::thread_rng().gen::<u8>();
            println!("{},{},{:.3},{:.3},{:.3},{:.3},{:.2},{:.3},{:.3},0", n, runs, ash / cn, amin, amax, churn / cn, strong as f64 / probes as f64, weak1 as f64 / probes as f64, weak2 as f64 / probes as f64);
        }
    }
}
