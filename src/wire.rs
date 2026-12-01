pub const DEFAULT_BASE: &str = "https://sakiyomi.app/api";

pub const PROB_DISPLAY: &str = "100";

pub const OPTION_COLORS: &str = "8";

pub const APP_VERSION: &str = "1.0.45";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Delete,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Delete => "DELETE",
        }
    }
}

#[derive(Debug, Clone)]
pub struct WireRequest {
    pub method: Method,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub body: Option<serde_json::Value>,
    pub timeout_ms: Option<u64>,
    pub money: bool,
}

impl WireRequest {
    pub fn get(path: impl Into<String>) -> Self {
        Self {
            method: Method::Get,
            path: path.into(),
            query: Vec::new(),
            body: None,
            timeout_ms: None,
            money: false,
        }
    }

    pub fn post(path: impl Into<String>) -> Self {
        Self {
            method: Method::Post,
            path: path.into(),
            query: Vec::new(),
            body: None,
            timeout_ms: None,
            money: false,
        }
    }

    pub fn delete(path: impl Into<String>) -> Self {
        Self {
            method: Method::Delete,
            path: path.into(),
            query: Vec::new(),
            body: None,
            timeout_ms: None,
            money: false,
        }
    }

    pub fn query(mut self, key: &str, value: impl Into<String>) -> Self {
        self.query.push((key.to_string(), value.into()));
        self
    }

    pub fn body(mut self, body: serde_json::Value) -> Self {
        self.body = Some(body);
        self
    }

    pub fn timeout_ms(mut self, ms: u64) -> Self {
        self.timeout_ms = Some(ms);
        self
    }

    pub fn money(mut self) -> Self {
        self.money = true;
        self
    }

    pub fn query_string(&self) -> String {
        if self.query.is_empty() {
            return String::new();
        }
        let mut out = String::from("?");
        for (i, (k, v)) in self.query.iter().enumerate() {
            if i > 0 {
                out.push('&');
            }
            out.push_str(&encode(k));
            out.push('=');
            out.push_str(&encode(v));
        }
        out
    }

    pub fn url(&self, base: &str) -> String {
        let base = base.trim_end_matches('/');
        format!("{}{}{}", base, self.path, self.query_string())
    }

    pub fn headers(&self, token: Option<&str>) -> Vec<(String, String)> {
        let mut h = vec![
            ("content-type".to_string(), "application/json".to_string()),
            ("x-option-colors".to_string(), OPTION_COLORS.to_string()),
            ("x-prob-display".to_string(), PROB_DISPLAY.to_string()),
        ];
        if let Some(t) = token {
            h.push(("authorization".to_string(), format!("Bearer {}", t)));
        }
        h
    }
}

fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        let keep = matches!(b,
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9'
            | b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')');
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn encode_path_segment(s: &str) -> String {
    encode(s)
}

pub fn id_value(raw: &str) -> serde_json::Value {
    let trimmed = raw.trim();
    if !trimmed.is_empty() && trimmed.bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(n) = trimmed.parse::<u64>() {
            return serde_json::Value::Number(n.into());
        }
    }
    serde_json::Value::String(raw.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_ids_become_json_numbers() {
        assert_eq!(id_value("59383"), serde_json::json!(59383));
        assert_eq!(id_value(" 42 "), serde_json::json!(42));
    }

    #[test]
    fn non_numeric_ids_stay_strings() {
        assert_eq!(id_value("abc"), serde_json::json!("abc"));
        assert_eq!(id_value("12ab"), serde_json::json!("12ab"));
        assert_eq!(id_value(""), serde_json::json!(""));
    }

    #[test]
    fn headers_match_expected_shape() {
        let req = WireRequest::get("/config");
        let h = req.headers(None);
        assert_eq!(h[0], ("content-type".into(), "application/json".into()));
        assert_eq!(h[1], ("x-option-colors".into(), "8".into()));
        assert_eq!(h[2], ("x-prob-display".into(), "100".into()));
        assert_eq!(h.len(), 3, "no authorization header without a token");
    }

    #[test]
    fn authorization_is_bearer_prefixed() {
        let req = WireRequest::get("/me");
        let h = req.headers(Some("abc123"));
        let auth = h.iter().find(|(k, _)| k == "authorization").unwrap();
        assert_eq!(auth.1, "Bearer abc123");
    }

    #[test]
    fn url_concatenates_without_separator() {
        let req = WireRequest::get("/events");
        assert_eq!(
            req.url("https://sakiyomi.app/api"),
            "https://sakiyomi.app/api/events"
        );
        assert_eq!(
            req.url("https://sakiyomi.app/api/"),
            "https://sakiyomi.app/api/events"
        );
    }

    #[test]
    fn query_string_matches_encode_uri_component() {
        let req = WireRequest::get("/events").query("ids", "a,b");
        assert_eq!(req.query_string(), "?ids=a%2Cb");
        let req = WireRequest::get("/subcategories")
            .query("category", "soccer")
            .query("groups", "1");
        assert_eq!(req.query_string(), "?category=soccer&groups=1");
    }

    #[test]
    fn empty_query_produces_no_question_mark() {
        assert_eq!(WireRequest::get("/missions").query_string(), "");
    }

    #[test]
    fn path_segments_are_encoded() {
        assert_eq!(encode_path_segment("a b"), "a%20b");
        assert_eq!(encode_path_segment("user/1"), "user%2F1");
    }
}
