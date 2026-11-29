//! Experimental per-user rating time model. Pure functions of (stored state, UTC clock): no database,
//! no matchmaking, not wired into play. Values come from `RatingConfig` (experimental, not final).
//!
//! Published method used: Glicko-2 time update for rating periods without games (Glickman, "Example of the
//! Glicko-2 system", https://www.glicko.net/glicko/glicko2.pdf): deviation phi grows as phi' = sqrt(phi^2 + sigma^2)
//! per idle period (verified against the PDF, Step 6 and its note on players who do not compete: only the deviation changes; scale 173.7178; unrated start 1500/350; default volatility 0.06, "depends on the particular application"; period length at the administrator's discretion; the PDF advises about 10-15 games per player per period, which a 7-day period will not meet here). n idle periods have the closed form sqrt(phi^2 + n sigma^2). The cap at the initial deviation is NOT in this PDF: it is our own experimental choice.
//! The rating-period length, grace, decay step, decay cap and floor are NOT from Glicko: they are explicit
//! experimental policy values. The game-result update itself is out of scope here.
#![allow(dead_code)]

const GLICKO_SCALE: f64 = 173.7178;
const SECS_PER_DAY: i64 = 86_400;

#[derive(Clone, Debug, PartialEq)]
pub struct RatingConfig {
    /// Days without a valid ranked match before visible decay can start (experimental).
    pub grace_days: i64,
    /// Visible points lost per day after the grace (experimental).
    pub decay_per_day: f64,
    /// Maximum visible points lost in one absence (experimental).
    pub decay_cap: f64,
    /// Visible decay never goes below this value and never raises anyone who is already below it (experimental).
    pub floor: Option<f64>,
    /// Initial deviation on the Glicko scale (Glicko-2 default 350) and its cap.
    pub initial_rd: f64,
    /// Glicko-2 volatility sigma (published default 0.06), on the Glicko-2 internal scale.
    pub volatility: f64,
    /// Length of one rating period in days. Heuristic: The PDF leaves it to the administrator.
    pub period_days: i64,
    /// Deviation above which the rating is shown as provisional (Lichess documents 110 for its own system).
    pub provisional_rd: f64,
    /// Visible rating at or above which the displayed band is A, below it B (experimental; A/B are bands, no fixtures).
    pub band_a_min: f64,
}

impl Default for RatingConfig {
    fn default() -> Self {
        Self { grace_days: 42, decay_per_day: 5.0, decay_cap: 120.0, floor: Some(1100.0), initial_rd: 350.0, volatility: 0.06, period_days: 7, provisional_rd: 110.0, band_a_min: 1600.0 }
    }
}

/// Stored state. `visible` is the displayed rating as of the last valid ranked match; `rd` the deviation then.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredRating {
    pub visible: f64,
    pub rd: f64,
    /// UTC seconds of the last completed valid ranked match.
    pub last_valid_match_utc: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Projection {
    pub visible: f64,
    pub rd: f64,
    pub provisional: bool,
    pub days_absent: i64,
    pub grace_days_left: i64,
    pub decayed: f64,
}

/// Whole idle days. A clock that went backwards counts as 0 days (never negative, never panics).
pub fn days_absent(last_utc: i64, now_utc: i64) -> i64 {
    if now_utc <= last_utc { 0 } else { (now_utc - last_utc) / SECS_PER_DAY }
}

/// Glicko-2 deviation after `periods` idle rating periods, capped at the initial deviation.
pub fn idle_rd(rd: f64, periods: i64, cfg: &RatingConfig) -> f64 {
    let phi = rd / GLICKO_SCALE;
    let phi_n = (phi * phi + periods.max(0) as f64 * cfg.volatility * cfg.volatility).sqrt();
    (phi_n * GLICKO_SCALE).min(cfg.initial_rd)
}

/// Pure and idempotent: the same (stored, now) always gives the same projection; nothing is mutated.
pub fn project(stored: &StoredRating, now_utc: i64, cfg: &RatingConfig) -> Projection {
    let days = days_absent(stored.last_valid_match_utc, now_utc);
    let over = (days - cfg.grace_days).max(0) as f64;
    let wanted = (over * cfg.decay_per_day).min(cfg.decay_cap);
    let allowed = match cfg.floor { Some(f) => (stored.visible - f).max(0.0), None => f64::INFINITY };
    let decayed = wanted.min(allowed);
    let rd = idle_rd(stored.rd, days / cfg.period_days.max(1), cfg);
    Projection { visible: stored.visible - decayed, rd, provisional: rd > cfg.provisional_rd, days_absent: days, grace_days_left: (cfg.grace_days - days).max(0), decayed }
}

/// Any completed valid ranked match restarts the absence clock, whoever the opponent was (abuse such as
/// rematch farming or colluding accounts is a separate rule). The projected values become the new stored base,
/// so the decay already shown is not undone by playing. The Glicko game update is applied by the caller.
pub fn record_valid_match(stored: &StoredRating, now_utc: i64, cfg: &RatingConfig) -> StoredRating {
    let p = project(stored, now_utc, cfg);
    StoredRating { visible: p.visible, rd: p.rd, last_valid_match_utc: stored.last_valid_match_utc.max(now_utc) }
}

/// Provisional state text for the UI: states the reason, never mixes rating and deviation in one number.
pub fn provisional_text(p: &Projection) -> Option<&'static str> {
    if p.provisional { Some("Rating provisional: pocas partidas recientes, puede moverse más rápido hasta estabilizarse.") } else { None }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Band { A, B }

/// Displayed band derived from the visible rating only (no fixtures).
pub fn band(visible: f64, cfg: &RatingConfig) -> Band {
    if visible >= cfg.band_a_min { Band::A } else { Band::B }
}

/// One game result against an opponent, from the player's point of view: score 1.0 win, 0.5 draw, 0.0 loss.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GameResult { pub opp_rating: f64, pub opp_rd: f64, pub score: f64 }

/// Glicko-2 state on the Glicko scale (rating, deviation) plus volatility sigma.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glicko2 { pub rating: f64, pub rd: f64, pub sigma: f64 }

fn g_fn(phi: f64) -> f64 { 1.0 / (1.0 + 3.0 * phi * phi / (std::f64::consts::PI * std::f64::consts::PI)).sqrt() }
fn e_fn(mu: f64, mu_j: f64, phi_j: f64) -> f64 { 1.0 / (1.0 + (-g_fn(phi_j) * (mu - mu_j)).exp()) }

/// Full Glicko-2 rating update for one rating period (Glickman, Steps 1-8; `tau` is the system constant, the PDF
/// suggests 0.3 to 1.2). With no results only the deviation grows (Step 6 note). Pure, no clock, no I/O.
pub fn glicko2_update(p: &Glicko2, results: &[GameResult], tau: f64) -> Glicko2 {
    let mu = (p.rating - 1500.0) / GLICKO_SCALE;
    let phi = p.rd / GLICKO_SCALE;
    if results.is_empty() {
        let phi_star = (phi * phi + p.sigma * p.sigma).sqrt();
        return Glicko2 { rating: p.rating, rd: phi_star * GLICKO_SCALE, sigma: p.sigma };
    }
    let (mut v_inv, mut delta_sum) = (0.0, 0.0);
    for r in results {
        let mu_j = (r.opp_rating - 1500.0) / GLICKO_SCALE;
        let phi_j = r.opp_rd / GLICKO_SCALE;
        let (g, e) = (g_fn(phi_j), e_fn(mu, mu_j, phi_j));
        v_inv += g * g * e * (1.0 - e);
        delta_sum += g * (r.score - e);
    }
    let v = 1.0 / v_inv;
    let delta = v * delta_sum;
    let a = (p.sigma * p.sigma).ln();
    let f = |x: f64| {
        let ex = x.exp();
        ex * (delta * delta - phi * phi - v - ex) / (2.0 * (phi * phi + v + ex).powi(2)) - (x - a) / (tau * tau)
    };
    let mut big_a = a;
    let mut big_b = if delta * delta > phi * phi + v {
        (delta * delta - phi * phi - v).ln()
    } else {
        let mut k = 1.0;
        while f(a - k * tau) < 0.0 { k += 1.0; }
        a - k * tau
    };
    let (mut fa, mut fb) = (f(big_a), f(big_b));
    let mut guard = 0;
    while (big_b - big_a).abs() > 1e-6 && guard < 200 {
        let c = big_a + (big_a - big_b) * fa / (fb - fa);
        let fc = f(c);
        if fc * fb <= 0.0 { big_a = big_b; fa = fb; } else { fa /= 2.0; }
        big_b = c; fb = fc; guard += 1;
    }
    let sigma_new = (big_a / 2.0).exp();
    let phi_star = (phi * phi + sigma_new * sigma_new).sqrt();
    let phi_new = 1.0 / (1.0 / (phi_star * phi_star) + 1.0 / v).sqrt();
    let mu_new = mu + phi_new * phi_new * delta_sum;
    Glicko2 { rating: mu_new * GLICKO_SCALE + 1500.0, rd: phi_new * GLICKO_SCALE, sigma: sigma_new }
}

#[cfg(test)]
mod tests {
    use super::*;
    const T0: i64 = 1_800_000_000;
    fn st(v: f64) -> StoredRating { StoredRating { visible: v, rd: 50.0, last_valid_match_utc: T0 } }
    fn at(days: i64) -> i64 { T0 + days * SECS_PER_DAY }

    #[test]
    fn grace_edges_42_43_and_the_decay_step() {
        let c = RatingConfig::default();
        assert_eq!(project(&st(1500.0), at(41), &c).visible, 1500.0);
        assert_eq!(project(&st(1500.0), at(42), &c).visible, 1500.0);
        assert_eq!(project(&st(1500.0), at(43), &c).visible, 1495.0);
        assert_eq!(project(&st(1500.0), at(42), &c).grace_days_left, 0);
        assert_eq!(project(&st(1500.0), at(41), &c).grace_days_left, 1);
        // a partial day does not count
        assert_eq!(project(&st(1500.0), at(43) - 1, &c).visible, 1500.0);
    }

    #[test]
    fn the_cap_and_a_very_long_absence() {
        let c = RatingConfig::default();
        assert_eq!(project(&st(1500.0), at(42 + 24), &c).visible, 1380.0);
        assert_eq!(project(&st(1500.0), at(42 + 25), &c).visible, 1380.0);
        assert_eq!(project(&st(1500.0), at(3650), &c).visible, 1380.0);
    }

    #[test]
    fn the_floor_never_raises_anyone_and_stops_decay() {
        let c = RatingConfig::default();
        assert_eq!(project(&st(1090.0), at(400), &c).visible, 1090.0, "below the floor: unchanged, not raised");
        assert_eq!(project(&st(1100.0), at(400), &c).visible, 1100.0);
        assert_eq!(project(&st(1200.0), at(400), &c).visible, 1100.0);
        let none = RatingConfig { floor: None, ..c };
        assert_eq!(project(&st(1000.0), at(400), &none).visible, 880.0);
    }

    #[test]
    fn projection_is_idempotent_and_the_clock_never_goes_backwards_into_a_loss() {
        let c = RatingConfig::default();
        let s = st(1500.0);
        assert_eq!(project(&s, at(60), &c), project(&s, at(60), &c));
        let back = project(&s, T0 - 5 * SECS_PER_DAY, &c);
        assert_eq!(back.days_absent, 0);
        assert_eq!(back.visible, 1500.0);
        assert_eq!(record_valid_match(&s, T0 - 99, &c).last_valid_match_utc, T0, "clock skew cannot move the last match earlier");
    }

    #[test]
    fn deviation_follows_the_published_glicko2_time_update() {
        let c = RatingConfig::default();
        // iterating one period at a time equals the closed form
        let mut phi = 50.0 / GLICKO_SCALE;
        for _ in 0..10 { phi = (phi * phi + c.volatility * c.volatility).sqrt(); }
        let closed = idle_rd(50.0, 10, &c);
        assert!((phi * GLICKO_SCALE - closed).abs() < 1e-9);
        // zero periods leaves it unchanged; monotone; capped at the initial deviation
        assert_eq!(idle_rd(50.0, 0, &c), 50.0);
        assert!(idle_rd(50.0, 20, &c) > idle_rd(50.0, 10, &c));
        assert_eq!(idle_rd(50.0, 100_000, &c), 350.0);
    }

    #[test]
    fn provisional_flag_has_an_explained_text_and_no_shared_unit() {
        let c = RatingConfig::default();
        let fresh = project(&st(1500.0), at(1), &c);
        assert!(!fresh.provisional && provisional_text(&fresh).is_none());
        let long = project(&st(1500.0), at(900), &c);
        assert!(long.provisional);
        assert!(provisional_text(&long).unwrap().contains("provisional"));
    }

    #[test]
    fn any_valid_match_restarts_the_clock_and_keeps_decay_already_shown() {
        let c = RatingConfig::default();
        let s = st(1500.0);
        let after = record_valid_match(&s, at(60), &c);
        assert_eq!(after.visible, 1410.0, "decay shown at 60 days is not undone by playing");
        assert_eq!(after.last_valid_match_utc, at(60));
        assert_eq!(project(&after, at(60 + 42), &c).visible, 1410.0);
        assert_eq!(project(&after, at(60 + 43), &c).visible, 1405.0);
        // a rival far from the player's rating is still a valid match: no rival-gap rule
        let _ = record_valid_match(&s, at(10), &c);
    }

    // Independent reference values: Glickman, "Example of the Glicko-2 system", section "Example calculation":
    // player 1500/RD200/sigma 0.06, tau 0.5, results vs 1400/30 (win), 1550/100 (loss), 1700/300 (loss)
    // gives r'=1464.06, RD'=151.52, sigma'=0.05999. Values copied from the PDF, not computed from this code.
    #[test]
    fn glicko2_matches_the_published_worked_example() {
        let p = Glicko2 { rating: 1500.0, rd: 200.0, sigma: 0.06 };
        let rs = [GameResult { opp_rating: 1400.0, opp_rd: 30.0, score: 1.0 }, GameResult { opp_rating: 1550.0, opp_rd: 100.0, score: 0.0 }, GameResult { opp_rating: 1700.0, opp_rd: 300.0, score: 0.0 }];
        let n = glicko2_update(&p, &rs, 0.5);
        assert!((n.rating - 1464.06).abs() < 0.01, "{n:?}");
        assert!((n.rd - 151.52).abs() < 0.01, "{n:?}");
        assert!((n.sigma - 0.05999).abs() < 0.00001, "{n:?}");
    }
    #[test]
    fn glicko2_no_games_only_grows_deviation_and_matches_idle_rd_uncapped() {
        let p = Glicko2 { rating: 1600.0, rd: 100.0, sigma: 0.06 };
        let n = glicko2_update(&p, &[], 0.5);
        assert_eq!(n.rating, 1600.0);
        assert!(n.rd > 100.0);
        let cfg = RatingConfig { initial_rd: 1e9, ..RatingConfig::default() };
        assert!((n.rd - idle_rd(100.0, 1, &cfg)).abs() < 1e-9);
    }
    #[test]
    fn glicko2_playing_shrinks_deviation_and_win_beats_loss() {
        let p = Glicko2 { rating: 1500.0, rd: 350.0, sigma: 0.06 };
        let opp = |s| [GameResult { opp_rating: 1500.0, opp_rd: 100.0, score: s }];
        let (w, l) = (glicko2_update(&p, &opp(1.0), 0.5), glicko2_update(&p, &opp(0.0), 0.5));
        assert!(w.rd < 350.0 && l.rd < 350.0);
        assert!(w.rating > 1500.0 && l.rating < 1500.0);
        assert!(((w.rating - 1500.0) + (l.rating - 1500.0)).abs() < 1e-6, "equal opponents: symmetric move");
    }
    #[test]
    fn no_matches_means_band_b_and_a_win_near_the_edge_crosses_into_a() {
        let c = RatingConfig::default();
        // unrated start is the Glicko-2 default 1500: below band_a_min, so B ("siempre se empieza desde B")
        assert_eq!(band(project(&st(1500.0), at(0), &c).visible, &c), Band::B);
        let before = Glicko2 { rating: 1590.0, rd: 60.0, sigma: 0.06 };
        let after = glicko2_update(&before, &[GameResult { opp_rating: 1700.0, opp_rd: 60.0, score: 1.0 }], 0.5);
        assert!(after.rating >= c.band_a_min, "{}", after.rating);
        assert_eq!(band(after.rating, &c), Band::A);
        // and a loss from just above the edge falls back to B (relegation is the same band rule)
        let down = glicko2_update(&Glicko2 { rating: 1610.0, rd: 60.0, sigma: 0.06 }, &[GameResult { opp_rating: 1100.0, opp_rd: 60.0, score: 0.0 }], 0.5);
        assert_eq!(band(down.rating, &c), Band::B);
    }
    #[test]
    fn band_is_derived_from_visible_rating_only_with_edge_inclusive_for_a() {
        let c = RatingConfig::default();
        assert_eq!(band(1599.99, &c), Band::B);
        assert_eq!(band(1600.0, &c), Band::A);
    }

    // Rating rows of docs/decay_sim_output.txt reproduced against this module. Uncertainty/bank columns of that
    // simulation use its own older model and are NOT reproduced here. The "weak rival, rule ON" row is intentionally
    // not reproduced: the current policy has no rival-gap rule (any valid ranked match resets grace).
    fn rating_after_absence(start: f64, days: i64) -> f64 { project(&st(start), at(days), &RatingConfig::default()).visible }
    fn rating_when_playing_every(start: f64, every: i64, total: i64) -> f64 {
        let cfg = RatingConfig::default();
        let mut s = st(start);
        let mut d = every;
        while d <= total { s = record_valid_match(&s, at(d), &cfg); d += every; }
        project(&s, at(total), &cfg).visible
    }
    #[test]
    fn decay_sim_rating_rows_are_reproduced() {
        assert_eq!(rating_after_absence(1500.0, 14), 1500.0);
        assert_eq!(rating_after_absence(1500.0, 28), 1500.0);
        assert_eq!(rating_after_absence(1500.0, 60), 1410.0);
        assert_eq!(rating_after_absence(1500.0, 180), 1380.0);
        assert_eq!(rating_after_absence(1200.0, 180), 1100.0);
        assert_eq!(rating_when_playing_every(1500.0, 20, 200), 1500.0);
        assert_eq!(rating_when_playing_every(1500.0, 40, 200), 1500.0);
    }
}
