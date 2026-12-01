use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Estimate {
    pub buy_prob: f64,
    pub shares: u64,
    pub weight: f64,
    pub total_weight: f64,
}

pub fn buy_estimate(event: &Value, option_id: &str, stake: u64) -> Option<Estimate> {
    let total_weight = event.get("total_weight")?.as_f64()?;
    let options = event.get("options")?.as_array()?;

    let chosen = options.iter().find(|o| {
        o.get("id")
            .and_then(|v| {
                v.as_i64()
                    .map(|n| n.to_string())
                    .or_else(|| v.as_str().map(str::to_string))
            })
            .is_some_and(|id| id == option_id)
    })?;

    let weight = match chosen.get("weight").and_then(|w| w.as_f64()) {
        Some(w) => w,
        None => match chosen.get("raw_weight").and_then(|w| w.as_f64()) {
            Some(w) => w,
            None => chosen.get("prob")?.as_f64()? * total_weight,
        },
    };

    let stake = stake as f64;
    let total = total_weight + stake;
    if total <= 0.0 {
        return None;
    }
    let buy_prob = (weight + stake) / total;
    if !(0.0..=1.0).contains(&buy_prob) || buy_prob <= 0.0 {
        return None;
    }
    Some(Estimate {
        buy_prob,
        shares: (stake / buy_prob).floor() as u64,
        weight,
        total_weight,
    })
}

pub fn annotate_event(event: &mut Value, stake: u64) -> usize {
    let total_weight = match event.get("total_weight").and_then(|v| v.as_f64()) {
        Some(t) if t > 0.0 => t,
        _ => return 0,
    };
    let Some(options) = event.get_mut("options").and_then(|v| v.as_array_mut()) else {
        return 0;
    };
    let stake_f = stake as f64;
    let mut n = 0;
    for option in options.iter_mut() {
        let weight = match option.get("weight").and_then(|w| w.as_f64()) {
            Some(w) => w,
            None => match option.get("raw_weight").and_then(|w| w.as_f64()) {
                Some(w) => w,
                None => match option.get("prob").and_then(|p| p.as_f64()) {
                    Some(p) => p * total_weight,
                    None => continue,
                },
            },
        };
        let total = total_weight + stake_f;
        let buy_prob = (weight + stake_f) / total;
        if !(0.0..=1.0).contains(&buy_prob) || buy_prob <= 0.0 {
            continue;
        }
        if let Some(obj) = option.as_object_mut() {
            obj.insert("buy_prob".to_string(), serde_json::json!(buy_prob));
            obj.insert(
                "shares".to_string(),
                serde_json::json!((stake_f / buy_prob).floor() as u64),
            );
            n += 1;
        }
    }
    n
}

pub fn annotate_events(body: &mut Value, stake: u64) -> usize {
    if let Some(events) = body.get_mut("events").and_then(|v| v.as_array_mut()) {
        return events.iter_mut().map(|e| annotate_event(e, stake)).sum();
    }
    if let Some(event) = body.get_mut("event") {
        return annotate_event(event, stake);
    }
    0
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn board() -> Value {
        json!({
            "id": 88013,
            "total_weight": 134283,
            "reward_multiplier": 1,
            "options": [
                {"id": 106459, "weight": 16114, "prob": 0.12},
                {"id": 106460, "weight": 128862, "prob": 0.9596},
                {"id": 106461, "weight": 5372, "prob": 0.04}
            ]
        })
    }

    #[test]
    fn matches_the_documented_formula() {
        let e = buy_estimate(&board(), "106459", 100).expect("option exists");
        assert!(
            (e.buy_prob - 0.120655).abs() < 0.000001,
            "got {}",
            e.buy_prob
        );
        assert_eq!(e.shares, 828); // floor(100 / 0.120655…)
    }

    #[test]
    fn a_larger_stake_moves_the_probability() {
        let small = buy_estimate(&board(), "106461", 100).unwrap();
        let large = buy_estimate(&board(), "106461", 10_000).unwrap();
        assert!(large.buy_prob > small.buy_prob, "stake raises own share");
        assert!(large.shares > small.shares);
    }

    #[test]
    fn falls_back_to_prob_when_weight_is_absent() {
        let only_prob = json!({
            "total_weight": 1000,
            "options": [{"id": 1, "prob": 0.25}]
        });
        let e = buy_estimate(&only_prob, "1", 100).unwrap();
        assert!(
            (e.buy_prob - 0.3181818).abs() < 0.000001,
            "got {}",
            e.buy_prob
        );
    }

    #[test]
    fn an_unknown_option_is_not_guessed() {
        assert!(buy_estimate(&board(), "999999", 100).is_none());
    }

    #[test]
    fn a_board_without_weights_is_refused() {
        let empty = json!({"id": 1, "options": []});
        assert!(buy_estimate(&empty, "1", 100).is_none());
        let no_total = json!({"options": [{"id": 1, "weight": 10}]});
        assert!(buy_estimate(&no_total, "1", 100).is_none());
    }

    #[test]
    fn annotating_keeps_the_server_prob_and_adds_the_buy_fields() {
        let mut board = board();
        let n = annotate_event(&mut board, 100);
        assert_eq!(n, 3, "every option with numbers is annotated");
        let first = &board["options"][0];
        assert_eq!(first["prob"], 0.12);
        assert!((first["buy_prob"].as_f64().unwrap() - 0.120655).abs() < 0.000001);
        assert_eq!(first["shares"], 828);
    }

    #[test]
    fn annotating_a_list_touches_every_event() {
        let mut body = json!({
            "events": [board(), board()],
            "next_ids": [1, 2]
        });
        let n = annotate_events(&mut body, 100);
        assert_eq!(n, 6, "two events x three options");
        assert_eq!(body["events"][0]["options"][0]["shares"], 828);
        assert_eq!(body["next_ids"][0], 1, "other fields are left alone");
    }

    #[test]
    fn annotating_a_single_event_reply_works() {
        let mut body = json!({"event": board(), "series": {}});
        assert_eq!(annotate_events(&mut body, 100), 3);
    }

    #[test]
    fn a_board_without_weights_is_left_untouched() {
        let mut body = json!({"events": [{"id": 1, "options": []}]});
        assert_eq!(annotate_events(&mut body, 100), 0);
        assert_eq!(body["events"][0]["options"].as_array().unwrap().len(), 0);
    }
}
