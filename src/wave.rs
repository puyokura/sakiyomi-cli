use serde_json::Value;

const PAD: f64 = 120.0;
const PIER_X: f64 = 180.0;
const FIELD_W: f64 = 360.0;
const EDGE: f64 = 18.0;
const ROWS: usize = 8;
const LIMIT_MS: f64 = 30_000.0;
const JUMP_MS: f64 = 220.0;
const LAND_TOL: f64 = 6.0;

#[derive(Debug, Clone)]
struct Island {
    x0: f64,
    w: f64,
    crumble_ms: Option<f64>,
}

#[derive(Debug, Clone)]
struct Row {
    dir: f64,
    speed: f64,
    period: f64,
    islands: Vec<Island>,
}

#[derive(Debug, Clone)]
pub struct Level {
    rows: Vec<Row>,
    tier: Option<f64>,
}

impl Level {
    pub fn from_start(body: &Value) -> Option<Self> {
        let level = body.get("level")?;
        let raw = level.get("rows")?.as_array()?;
        let mut rows = Vec::with_capacity(raw.len());
        for r in raw {
            let mut islands = Vec::new();
            for i in r.get("islands")?.as_array()? {
                islands.push(Island {
                    x0: i.get("x0")?.as_f64()?,
                    w: i.get("w")?.as_f64()?,
                    crumble_ms: i.get("crumble_ms").and_then(|c| c.as_f64()),
                });
            }
            if islands.is_empty() {
                return None;
            }
            rows.push(Row {
                dir: r.get("dir")?.as_f64()?,
                speed: r.get("speed")?.as_f64()?,
                period: r.get("period")?.as_f64()?,
                islands,
            });
        }
        if rows.is_empty() {
            return None;
        }
        Some(Self {
            rows,
            tier: level.get("tier").and_then(|t| t.as_f64()),
        })
    }

    fn tolerance(&self) -> f64 {
        match self.tier {
            Some(tier) => 5.0 - tier,
            None => LAND_TOL,
        }
    }

    fn island_left(&self, row: &Row, i: usize, t: f64) -> f64 {
        let p = row.islands[i].x0 + PAD + row.dir * row.speed * t / 1000.0;
        (p % row.period + row.period) % row.period - PAD
    }

    fn stand_off(w: f64, off: f64) -> f64 {
        let m = (w / 2.0).min(14.0);
        off.max(m).min(w - m)
    }

    fn tako_x(&self, s: &State, t: f64) -> f64 {
        match s.mode {
            Mode::Stand => {
                if s.row == 0 || s.isl < 0 {
                    s.off
                } else {
                    self.island_left(&self.rows[s.row - 1], s.isl as usize, t) + s.off
                }
            }
            Mode::Jump if s.hit => {
                let p = ((t - s.t0) / JUMP_MS).clamp(0.0, 1.0);
                let to = self.island_left(&self.rows[s.row - 1], s.isl as usize, t) + s.off;
                s.x0 + (to - s.x0) * p
            }
            _ => s.x0,
        }
    }

    fn landing_island(&self, row_idx: usize, x: f64, t: f64) -> Option<usize> {
        if row_idx >= self.rows.len() {
            return None;
        }
        let row = &self.rows[row_idx];
        let tol = self.tolerance();
        for (i, island) in row.islands.iter().enumerate() {
            let left = self.island_left(row, i, t);
            if x >= left - tol && x <= left + island.w + tol {
                return Some(i);
            }
        }
        None
    }

    fn drift_at(&self, r: usize, i: usize, off: f64, t0: f64) -> Option<f64> {
        if r < 1 {
            return None;
        }
        let row = &self.rows[r - 1];
        let x = self.island_left(row, i, t0) + off;
        let bound = if row.dir > 0.0 { FIELD_W - EDGE } else { EDGE };
        let dist = (bound - x) * row.dir;
        if dist <= 0.0 {
            return None;
        }
        Some(t0 + (dist * 1000.0 / row.speed).ceil())
    }

    fn tap(&self, s: &State, t: f64) -> State {
        if s.mode != Mode::Stand || t >= LIMIT_MS || s.row >= ROWS {
            return s.clone();
        }
        let x = self.tako_x(s, t);
        let island = self.landing_island(s.row, x, t);
        let mut next = State {
            mode: Mode::Jump,
            t0: t,
            until: t + JUMP_MS,
            x0: x,
            row: s.row,
            isl: s.isl,
            off: s.off,
            hit: island.is_some(),
            best: s.best,
        };
        next.row = s.row + 1;
        match island {
            None => next.isl = -1,
            Some(i) => {
                let row = &self.rows[s.row];
                let left = self.island_left(row, i, t);
                next.off = Self::stand_off(row.islands[i].w, x - left);
                next.isl = i as i32;
            }
        }
        next
    }

    fn advance(&self, s0: &State, t: f64) -> State {
        let mut s = s0.clone();
        for _ in 0..1000 {
            match s.mode {
                Mode::Clear | Mode::Over => return s,
                Mode::Jump => {
                    if s.until > t {
                        return s;
                    }
                    let at = s.until;
                    if !s.hit {
                        s.mode = Mode::Over;
                        return s;
                    }
                    s.best = s.best.max(s.row);
                    if s.row >= ROWS {
                        s.mode = Mode::Clear;
                        s.t0 = at;
                        return s;
                    }
                    let isl = match s.isl {
                        i if i >= 0 => i as usize,
                        _ => {
                            s.mode = Mode::Over;
                            return s;
                        }
                    };
                    s.mode = Mode::Stand;
                    s.t0 = at;
                    let drift = self.drift_at(s.row, isl, s.off, at);
                    let crumble = self.rows[s.row - 1].islands[isl].crumble_ms;
                    let deadline = match (drift, crumble) {
                        (Some(d), Some(c)) => Some(d.min(at + c)),
                        (Some(d), None) => Some(d),
                        (None, Some(c)) => Some(at + c),
                        (None, None) => None,
                    };
                    match deadline {
                        Some(d) if d > at => s.until = d,
                        _ => {
                            s.mode = Mode::Over;
                            return s;
                        }
                    }
                }
                Mode::Stand => {
                    if s.until > t {
                        return s;
                    }
                    s.mode = Mode::Over;
                    return s;
                }
            }
        }
        s
    }

    pub fn solve(&self) -> Option<Vec<u64>> {
        let mut s = State::default();
        let mut taps: Vec<u64> = Vec::new();
        let mut from = 0.0f64;
        while s.mode == Mode::Stand && s.row < ROWS && from < LIMIT_MS {
            let mut tap_t = from + 1.0;
            let mut landed = None;
            while tap_t < LIMIT_MS {
                let cand = self.tap(&s, tap_t);
                if cand.hit {
                    landed = Some((tap_t, cand));
                    break;
                }
                tap_t += 2.0;
            }
            let (t, cand) = landed?;
            taps.push(t as u64);
            s = self.advance(&cand, cand.until);
            from = cand.until;
            if s.mode == Mode::Clear {
                break;
            }
            if s.mode != Mode::Stand {
                return None;
            }
        }
        if s.mode == Mode::Clear || s.row >= ROWS {
            Some(taps)
        } else {
            None
        }
    }

    pub fn settle_ms(taps: &[u64]) -> u64 {
        let last = taps.last().copied().unwrap_or(0);
        last + JUMP_MS as u64 + 1
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Stand,
    Jump,
    Clear,
    Over,
}

#[cfg_attr(not(test), allow(dead_code))]
impl Mode {
    pub fn code(self) -> u8 {
        match self {
            Mode::Stand => 0,
            Mode::Jump => 1,
            Mode::Clear => 3,
            Mode::Over => 4,
        }
    }

    pub const FALL_CODE: u8 = 2;
}

#[derive(Debug, Clone)]
pub struct State {
    mode: Mode,
    row: usize,
    isl: i32,
    off: f64,
    t0: f64,
    until: f64,
    x0: f64,
    hit: bool,
    best: usize,
}

impl Default for State {
    fn default() -> Self {
        Self {
            mode: Mode::Stand,
            row: 0,
            isl: -1,
            off: PIER_X,
            t0: 0.0,
            until: 0.0,
            x0: PIER_X,
            hit: false,
            best: 0,
        }
    }
}
#[cfg(test)]
mod tests {

    use super::*;

    fn fixture() -> Level {
        let body: Value = serde_json::from_str(
        r#"{"play_id":1,"rules_version":1,"limit_ms":30000,"rows":8,
        "level":{"v":1,"day":"2026-11-26","tier":3,"rows":[
        {"dir":1,"speed":47,"period":841,"islands":[{"x0":561,"w":98},{"x0":2,"w":99},{"x0":275,"w":84}]},
        {"dir":-1,"speed":45,"period":746,"islands":[{"x0":32,"w":82},{"x0":247,"w":76},{"x0":449,"w":78}]},
        {"dir":1,"speed":62,"period":837,"islands":[{"x0":494,"w":87},{"x0":-48,"w":77},{"x0":204,"w":85}]},
        {"dir":-1,"speed":62,"period":781,"islands":[{"x0":213,"w":77},{"x0":500,"w":90},{"x0":-43,"w":78}]},
        {"dir":1,"speed":62,"period":777,"islands":[{"x0":-119,"w":81},{"x0":157,"w":82},{"x0":404,"w":86}]},
        {"dir":-1,"speed":71,"period":819,"islands":[{"x0":-27,"w":82},{"x0":216,"w":77},{"x0":555,"w":74}]},
        {"dir":1,"speed":75,"period":736,"islands":[{"x0":-80,"w":69},{"x0":182,"w":80},{"x0":462,"w":80}]},
        {"dir":-1,"speed":87,"period":821,"islands":[{"x0":324,"w":75},{"x0":542,"w":62},{"x0":-12,"w":71}]}]}}"#,
    )
    .expect("fixture is valid JSON");
        Level::from_start(&body).expect("fixture has a usable level")
    }

    #[test]
    fn parses_the_rows_and_islands_of_a_real_reply() {
        let level = fixture();
        assert_eq!(level.rows.len(), ROWS);
        assert!(level.tier.is_some());
        for row in &level.rows {
            assert_eq!(row.islands.len(), 3);
            assert!(row.period > 0.0);
            assert!(row.speed > 0.0);
        }
    }

    #[test]
    fn a_reply_without_a_level_is_not_invented() {
        assert!(Level::from_start(&serde_json::json!({"play_id": 1})).is_none());
        assert!(Level::from_start(&serde_json::json!({"level": {"rows": []}})).is_none());
        assert!(Level::from_start(&serde_json::json!({"level": {"rows": [{"dir": 1}]}})).is_none());
    }

    #[test]
    fn the_solver_clears_the_captured_level() {
        let taps = fixture().solve().expect("this level is clearable");
        assert_eq!(taps.len(), ROWS, "one tap per row");
        assert!(
            taps.windows(2).all(|w| w[1] > w[0]),
            "taps must be strictly increasing: {:?}",
            taps
        );
        let last = *taps.last().unwrap();
        assert!(
            last < LIMIT_MS as u64,
            "the last tap must be inside the limit, got {}",
            last
        );
    }

    #[test]
    fn settle_time_covers_the_last_tap() {
        let taps = [100u64, 500];
        assert!(Level::settle_ms(&taps) > 500, "must pass the last tap");
        assert_eq!(Level::settle_ms(&[]), JUMP_MS as u64 + 1);
    }

    #[test]
    fn mode_codes_are_distinct() {
        assert_eq!(Mode::Stand.code(), 0);
        assert_eq!(Mode::Jump.code(), 1);
        assert_eq!(Mode::Clear.code(), 3);
        assert_eq!(Mode::Over.code(), 4);
        assert_eq!(Mode::FALL_CODE, 2);
    }
}
