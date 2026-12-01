use crate::transport::HttpResponse;
use crate::wire::{encode_path_segment, id_value, WireRequest};

#[derive(Debug)]
pub enum ApiError {
    Transport(crate::transport::TransportError),
    Status {
        status: u16,
        message: String,
        body: serde_json::Value,
    },
    Unauthorized {
        body: serde_json::Value,
    },
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Transport(e) => write!(f, "{}", e),
            ApiError::Status {
                status, message, ..
            } => {
                write!(f, "HTTP {}: {}", status, message)
            }
            ApiError::Unauthorized { body } => {
                let detail = body
                    .get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("session is not valid");
                write!(f, "HTTP 401: {} (log in again)", detail)
            }
        }
    }
}

impl std::error::Error for ApiError {}

impl From<crate::transport::TransportError> for ApiError {
    fn from(e: crate::transport::TransportError) -> Self {
        ApiError::Transport(e)
    }
}

pub fn classify(
    resp: HttpResponse,
    had_token: bool,
    is_login: bool,
) -> Result<HttpResponse, ApiError> {
    let status = resp.status;
    if (200..300).contains(&status) {
        return Ok(resp);
    }
    if status == 401 && had_token && !is_login {
        return Err(ApiError::Unauthorized { body: resp.body });
    }
    let message = resp
        .body
        .get("error")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "通信に失敗しました".to_string());
    Err(ApiError::Status {
        status,
        message,
        body: resp.body,
    })
}

pub struct Api {
    pub app_version: String,
}

#[derive(Debug, Clone, Default)]
pub struct QuizDraft {
    pub title: String,
    pub description: String,
    pub options: Vec<(String, Option<u8>)>,
    pub closes_at: String,
    pub image_url: Option<String>,
    pub news_url: Option<String>,
    pub note: String,
}

#[allow(dead_code)]
impl Api {
    pub fn new(app_version: impl Into<String>) -> Self {
        Self {
            app_version: app_version.into(),
        }
    }

    pub fn config(&self) -> WireRequest {
        WireRequest::get("/config")
    }

    pub fn auth_social(
        &self,
        provider: &str,
        id_token: &str,
        nickname: Option<&str>,
        referral: Option<(&str, &str)>,
        device_key: Option<&str>,
    ) -> WireRequest {
        let mut body = serde_json::json!({
            "provider": provider,
            "id_token": id_token,
            "promo_v1": true,
        });
        if let Some(n) = nickname {
            body["nickname"] = serde_json::Value::String(n.to_string());
        }
        if let Some((code, via)) = referral {
            body["ref_code"] = serde_json::Value::String(code.to_string());
            body["ref_via"] = serde_json::Value::String(via.to_string());
        }
        if let Some(d) = device_key {
            body["device_key"] = serde_json::Value::String(d.to_string());
        }
        WireRequest::post("/auth/social").body(body)
    }

    pub fn logout(&self) -> WireRequest {
        WireRequest::post("/logout")
    }

    pub fn me(&self) -> WireRequest {
        WireRequest::get("/me").query("app_version", self.app_version.clone())
    }

    pub fn events(&self, ids: Option<&[String]>, trial: bool) -> WireRequest {
        let mut req = WireRequest::get("/events");
        if let Some(ids) = ids {
            if !ids.is_empty() {
                req = req.query("ids", ids.join(","));
            }
        }
        Self::with_trial(req, trial)
    }

    pub fn home(&self, trial: bool) -> WireRequest {
        Self::with_trial(WireRequest::get("/home"), trial)
    }

    pub fn categories(&self, trial: bool) -> WireRequest {
        Self::with_trial(WireRequest::get("/categories"), trial)
    }

    pub fn events_by_ids(&self, ids: &[String]) -> WireRequest {
        WireRequest::get("/events").query("ids", ids.join(","))
    }

    pub fn event(&self, id: &str) -> WireRequest {
        WireRequest::get(format!("/events/{}", encode_path_segment(id)))
    }

    fn with_trial(req: WireRequest, trial: bool) -> WireRequest {
        if trial {
            req.query("trial_ui", "1")
        } else {
            req
        }
    }

    pub fn event_history(&self, id: &str, period: &str) -> WireRequest {
        let path = format!("/events/{}/history", encode_path_segment(id));
        WireRequest::get(path).query("period", period)
    }

    pub fn live_board(&self) -> WireRequest {
        WireRequest::get("/live-board")
    }

    pub fn categories_plain(&self) -> WireRequest {
        WireRequest::get("/categories")
    }

    pub fn subcategories(&self, category: &str) -> WireRequest {
        WireRequest::get("/subcategories")
            .query("category", category)
            .query("groups", "1")
    }

    pub fn updown_symbol_for(subcategory: &str) -> Option<&'static str> {
        match subcategory {
            "ビットコイン" => Some("btc"),
            _ => None,
        }
    }

    pub fn updown(&self, id: &str, live: bool) -> WireRequest {
        let path = format!("/updown/{}", encode_path_segment(id));
        if live {
            WireRequest::get(path).query("live", "1")
        } else {
            WireRequest::get(path)
        }
    }

    pub fn btc1m(&self) -> WireRequest {
        WireRequest::get("/btc1m")
    }

    pub fn btc1m_place(&self, dir: &str, stake: u64, request_id: &str) -> WireRequest {
        WireRequest::post("/btc1m/rounds")
            .body(serde_json::json!({
                "dir": dir,
                "stake": stake,
                "request_id": request_id,
            }))
            .timeout_ms(20_000)
            .money()
    }

    pub fn btc1m_claim(&self, round_id: &str, currency: &str) -> WireRequest {
        let path = format!("/btc1m/rounds/{}/claim", encode_path_segment(round_id));
        WireRequest::post(path)
            .body(serde_json::json!({ "currency": currency }))
            .timeout_ms(15_000)
            .money()
    }

    pub fn btc1m_by_request(&self, request_id: &str) -> WireRequest {
        let path = format!(
            "/btc1m/rounds/by-request/{}",
            encode_path_segment(request_id)
        );
        WireRequest::get(path)
    }

    pub fn btc1m_ranking(&self, period: &str) -> WireRequest {
        WireRequest::get("/btc1m/ranking").query("period", period)
    }

    pub fn rankings(&self, period: &str) -> WireRequest {
        WireRequest::get("/rankings")
            .query("period", period)
            .query("kind", "profit")
    }

    pub fn user_profile(&self, user: &str, period: &str) -> WireRequest {
        let path = format!("/users/{}/profile", encode_path_segment(user));
        WireRequest::get(path).query("period", period)
    }

    pub fn positions(&self, tab: &str) -> WireRequest {
        WireRequest::get("/positions").query("tab", tab)
    }

    pub fn user_positions(&self, user: &str, tab: &str) -> WireRequest {
        let path = format!("/users/{}/positions", encode_path_segment(user));
        WireRequest::get(path).query("tab", tab)
    }

    pub fn missions(&self) -> WireRequest {
        WireRequest::get("/missions")
    }

    pub fn ledger(&self, currency: &str) -> WireRequest {
        WireRequest::get("/ledger").query("currency", currency)
    }

    pub fn notices(&self) -> WireRequest {
        WireRequest::get("/notices")
    }

    pub fn blocks(&self) -> WireRequest {
        WireRequest::get("/blocks")
    }

    pub fn buy(&self, event_id: &str, option_id: &str, stake: u64) -> WireRequest {
        let path = format!("/events/{}/buy", encode_path_segment(event_id));
        WireRequest::post(path)
            .body(serde_json::json!({
                "option_id": id_value(option_id),
                "stake": stake,
            }))
            .money()
    }

    pub fn sell(&self, position_id: &str) -> WireRequest {
        let path = format!("/positions/{}/sell", encode_path_segment(position_id));
        WireRequest::post(path).money()
    }

    pub fn claim_position(&self, position_id: &str, currency: &str) -> WireRequest {
        let path = format!("/positions/{}/claim", encode_path_segment(position_id));
        WireRequest::post(path)
            .body(serde_json::json!({ "currency": currency }))
            .money()
    }

    pub fn claim(&self, mission_id: &str) -> WireRequest {
        let path = format!("/missions/{}/claim", encode_path_segment(mission_id));
        WireRequest::post(path).money()
    }

    pub fn transfer(&self, to: &str, amount: u64, message: &str) -> WireRequest {
        WireRequest::post("/transfers")
            .body(serde_json::json!({
                "to": to.trim(),
                "amount": amount,
                "message": message.trim(),
            }))
            .money()
    }

    pub fn invite_claim(&self, code: &str) -> WireRequest {
        WireRequest::post("/invite/claim")
            .body(serde_json::json!({
                "code": code.trim(),
                "invite_v2": true,
                "promo_v1": true,
            }))
            .money()
    }

    pub fn gifts_exchange(&self, batch_id: &str, items: serde_json::Value) -> WireRequest {
        WireRequest::post("/gifts/exchange")
            .body(serde_json::json!({ "batch_id": batch_id, "items": items }))
            .money()
    }

    pub fn result_request(&self, event_id: &str, body: serde_json::Value) -> WireRequest {
        let path = format!("/events/{}/result-request", encode_path_segment(event_id));
        WireRequest::post(path).body(body).money()
    }

    pub fn ads_reward(&self) -> WireRequest {
        WireRequest::get("/ads/reward").query("device", "android")
    }

    pub fn minigame_start(&self, rules_version: u32) -> WireRequest {
        WireRequest::post("/minigame/wave/start")
            .body(serde_json::json!({
                "platform": "android",
                "app_version": self.app_version,
                "rules_version": rules_version,
            }))
            .timeout_ms(15_000)
            .money()
    }

    pub fn minigame_finish(&self, play_id: &str, taps: &[u64]) -> WireRequest {
        WireRequest::post("/minigame/wave/finish")
            .body(serde_json::json!({ "play_id": play_id, "taps": taps }))
            .timeout_ms(20_000)
            .money()
    }

    pub fn create_quiz(&self, quiz: &QuizDraft) -> WireRequest {
        let options: Vec<serde_json::Value> = quiz
            .options
            .iter()
            .map(|(label, prob)| {
                serde_json::json!({
                    "label": label.trim(),
                    "prob": prob,
                    "image_url": quiz.image_url.as_deref().map(str::trim),
                })
            })
            .collect();
        let closes = quiz.closes_at.trim();
        let note = quiz.note.trim();
        WireRequest::post("/quizzes")
            .body(serde_json::json!({
                "title": quiz.title.trim(),
                "description": quiz.description.trim(),
                "options": options,
                "image_url": quiz.image_url.as_deref().map(str::trim),
                "closes_at": closes,
                "news_url": quiz.news_url.as_deref().map(str::trim),
                "note": if note.is_empty() { serde_json::Value::Null }
                else { serde_json::Value::String(note.to_string()) },
            }))
            .money()
    }

    pub fn quizzes_mine(&self) -> WireRequest {
        WireRequest::get("/quizzes/mine")
    }

    pub fn profile_privacy(&self, positions_private: bool) -> WireRequest {
        WireRequest::post("/profile/privacy")
            .body(serde_json::json!({ "positions_private": positions_private }))
    }

    pub fn follow_notify(&self, user_id: &str, on: bool) -> WireRequest {
        let path = format!("/users/{}/follow/notify", encode_path_segment(user_id));
        WireRequest::post(path).body(serde_json::json!({ "on": on }))
    }

    pub fn follow(&self, user_id: &str, on: bool) -> WireRequest {
        let path = format!("/users/{}/follow", encode_path_segment(user_id));
        if on {
            WireRequest::delete(path)
        } else {
            WireRequest::post(path)
        }
    }

    pub fn block(&self, user_id: &str, on: bool) -> WireRequest {
        let path = format!("/users/{}/block", encode_path_segment(user_id));
        if on {
            WireRequest::delete(path)
        } else {
            WireRequest::post(path)
        }
    }

    pub fn support_inquiry(&self, category: &str, body_text: &str, email: &str) -> WireRequest {
        WireRequest::post("/support/inquiries").body(serde_json::json!({
            "category": category,
            "body": body_text,
            "email": email,
            "meta": {
                "app_version": self.app_version,
                "build": serde_json::Value::Null,
                "os": "android",
                "os_version": serde_json::Value::Null,
                "device": serde_json::Value::Null,
            },
        }))
    }
}

#[allow(dead_code)]
pub fn extract_token(resp: &HttpResponse) -> Result<String, String> {
    match resp.body.get("token") {
        Some(serde_json::Value::String(t)) if !t.trim().is_empty() => Ok(t.clone()),
        Some(serde_json::Value::String(_)) => Err("login returned an empty token".into()),
        Some(other) => Err(format!("login returned a non-string token: {}", other)),
        None => {
            let keys: Vec<&str> = resp
                .body
                .as_object()
                .map(|o| o.keys().map(|k| k.as_str()).collect())
                .unwrap_or_default();
            Err(format!(
                "login response has no 'token' field; top-level keys were {:?}",
                keys
            ))
        }
    }
}

pub fn btc1m_request_id() -> String {
    const ALPHABET: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut bytes = [0u8; 18];
    if getrandom::fill(&mut bytes).is_err() {
        return String::new();
    }
    bytes
        .iter()
        .map(|b| ALPHABET[(*b as usize) % ALPHABET.len()] as char)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resp(status: u16, body: serde_json::Value) -> HttpResponse {
        HttpResponse {
            status,
            body,
            raw: String::new(),
        }
    }

    #[test]
    fn the_request_id_is_18_lowercase_alphanumerics() {
        for _ in 0..8 {
            let id = btc1m_request_id();
            assert_eq!(id.len(), 18);
            assert!(id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()));
        }
    }

    #[test]
    fn two_request_ids_differ() {
        let a = btc1m_request_id();
        let b = btc1m_request_id();
        assert_ne!(a, b, "18 random characters should not repeat");
    }

    #[test]
    fn token_extraction_reads_the_documented_field() {
        let r = resp(200, serde_json::json!({"token": "abc", "user": {"id": 1}}));
        assert_eq!(extract_token(&r).unwrap(), "abc");
    }

    #[test]
    fn token_extraction_rejects_missing_field() {
        let r = resp(200, serde_json::json!({"ok": true}));
        let e = extract_token(&r).unwrap_err();
        assert!(e.contains("no 'token' field"), "{}", e);
        assert!(
            e.contains("ok"),
            "error should list the keys that were present"
        );
    }

    #[test]
    fn token_extraction_rejects_empty_string() {
        assert!(extract_token(&resp(200, serde_json::json!({"token": "   "}))).is_err());
    }

    #[test]
    fn classify_passes_2xx_through() {
        let r = classify(resp(200, serde_json::json!({"ok": true})), true, false).unwrap();
        assert_eq!(r.status, 200);
    }

    #[test]
    fn classify_treats_401_as_dead_session_only_with_a_token() {
        let e = classify(
            resp(401, serde_json::json!({"error": "ログインしてください"})),
            true,
            false,
        );
        assert!(matches!(e, Err(ApiError::Unauthorized { .. })));
        let e = classify(
            resp(401, serde_json::json!({"error": "ログインしてください"})),
            false,
            false,
        );
        assert!(matches!(e, Err(ApiError::Status { status: 401, .. })));
    }

    #[test]
    fn classify_uses_the_server_message_when_present() {
        let e = classify(
            resp(404, serde_json::json!({"error": "見つかりません"})),
            false,
            false,
        );
        match e {
            Err(ApiError::Status { message, .. }) => assert_eq!(message, "見つかりません"),
            other => panic!("expected status error, got {:?}", other),
        }
    }

    #[test]
    fn classify_falls_back_when_the_body_has_no_message() {
        let e = classify(resp(500, serde_json::json!({})), false, false);
        match e {
            Err(ApiError::Status { message, .. }) => assert_eq!(message, "通信に失敗しました"),
            other => panic!("expected status error, got {:?}", other),
        }
    }

    #[test]
    fn classify_does_not_treat_a_failed_login_as_an_expired_session() {
        let e = classify(
            resp(
                401,
                serde_json::json!({"error": "メールアドレスまたはパスワードが違います"}),
            ),
            true,
            true,
        );
        match e {
            Err(ApiError::Status {
                status, message, ..
            }) => {
                assert_eq!(status, 401);
                assert_eq!(message, "メールアドレスまたはパスワードが違います");
            }
            other => panic!("a /login 401 must be a status error, got {:?}", other),
        }
    }

    #[test]
    fn invite_claim_trims_the_code_like_the_app() {
        let api = Api::new("1.0.42");
        let body = api.invite_claim("  ABC123 \n").body.unwrap();
        assert_eq!(body["code"], "ABC123");
    }

    #[test]
    fn transfer_trims_recipient_and_message() {
        let api = Api::new("1.0.42");
        let body = api.transfer("  bob  ", 100, " hi ").body.unwrap();
        assert_eq!(body["to"], "bob");
        assert_eq!(body["message"], "hi");
        assert_eq!(body["amount"], 100);
    }

    #[test]
    fn social_login_sends_referral_fields_as_a_pair() {
        let api = Api::new("1.0.42");
        let body = api
            .auth_social(
                "google",
                "id-token",
                None,
                Some(("CODE", "instagram")),
                None,
            )
            .body
            .unwrap();
        assert_eq!(body["ref_code"], "CODE");
        assert_eq!(body["ref_via"], "instagram", "ref_via must not be dropped");
        assert_eq!(body["promo_v1"], true);
    }

    #[test]
    fn social_login_omits_referral_when_absent() {
        let api = Api::new("1.0.42");
        let body = api
            .auth_social("apple", "t", Some("nick"), None, None)
            .body
            .unwrap();
        assert!(body.get("ref_code").is_none());
        assert!(body.get("ref_via").is_none());
        assert_eq!(body["nickname"], "nick");
    }

    #[test]
    fn follow_and_block_share_the_same_polarity() {
        let api = Api::new("1.0.42");
        for (name, on_true, on_false) in [
            ("follow", api.follow("u1", true), api.follow("u1", false)),
            ("block", api.block("u1", true), api.block("u1", false)),
        ] {
            assert_eq!(
                on_true.method,
                crate::wire::Method::Delete,
                "{} with on=true must send DELETE (undo the current state)",
                name
            );
            assert_eq!(
                on_false.method,
                crate::wire::Method::Post,
                "{} with on=false must send POST (apply the state)",
                name
            );
        }
    }

    #[test]
    fn buy_sends_a_numeric_option_id() {
        let api = Api::new("1.0.42");
        let req = api.buy("44775", "59383", 100);
        assert_eq!(req.path, "/events/44775/buy");
        let body = req.body.unwrap();
        assert!(
            body["option_id"].is_number(),
            "option_id must be a number: {}",
            body
        );
        assert!(body["stake"].is_number());
        assert!(req.money, "buy must be flagged as money-moving");
    }

    #[test]
    fn position_claim_sends_the_currency_in_the_body() {
        let api = Api::new("1.0.43");
        let req = api.claim_position("145291", "point");
        assert_eq!(req.path, "/positions/145291/claim");
        let body = req.body.unwrap();
        assert_eq!(body["currency"], "point");
        assert!(req.money, "a payout claim moves points");
    }

    #[test]
    fn every_money_builder_sets_the_money_flag() {
        let api = Api::new("1.0.42");
        for req in [
            api.buy("e", "1", 1),
            api.sell("p"),
            api.claim("m"),
            api.transfer("u", 1, ""),
            api.invite_claim("c"),
            api.gifts_exchange("b", serde_json::json!([])),
            api.result_request("e", serde_json::json!({})),
            api.minigame_start(2),
            api.minigame_finish("p", &[1, 2]),
            api.claim_position("p", "point"),
            api.create_quiz(&QuizDraft::default()),
        ] {
            assert!(req.money, "{} must be flagged money", req.path);
        }
    }

    #[test]
    fn read_builders_are_not_flagged_as_money() {
        let api = Api::new("1.0.42");
        for req in [
            api.config(),
            api.me(),
            api.events(None, false),
            api.positions("open"),
            api.missions(),
            api.ledger("yen"),
            api.notices(),
            api.blocks(),
        ] {
            assert!(!req.money, "{} must not be flagged money", req.path);
        }
    }

    #[test]
    fn minigame_start_sends_a_numeric_rules_version() {
        let api = Api::new("1.0.42");
        let body = api.minigame_start(2).body.unwrap();
        assert_eq!(body["rules_version"], 2);
        assert!(body["rules_version"].is_number(), "must be numeric");
        assert_eq!(body["platform"], "android");
        assert_eq!(body["app_version"], "1.0.42");
    }

    #[test]
    fn invite_claim_sends_both_version_flags() {
        let api = Api::new("1.0.42");
        let body = api.invite_claim("ABC").body.unwrap();
        assert_eq!(body["invite_v2"], true);
        assert_eq!(body["promo_v1"], true);
        assert_eq!(body["code"], "ABC");
    }

    #[test]
    fn events_ids_are_comma_joined() {
        let api = Api::new("1.0.42");
        let req = api.events(Some(&["1".to_string(), "2".to_string()]), false);
        assert_eq!(req.query_string(), "?ids=1%2C2");
    }
}
