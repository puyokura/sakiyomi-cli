use std::time::Duration;

use ureq::{Agent, Error as UreqError};

use crate::wire::WireRequest;

#[derive(Debug)]
pub struct HttpResponse {
    pub status: u16,
    pub body: serde_json::Value,
    #[allow(dead_code)]
    pub raw: String,
}

#[derive(Debug)]
pub enum TransportError {
    Network {
        message: String,
        raw_os_error: Option<i32>,
    },
    Timeout {
        #[allow(dead_code)]
        message: String,
        phase: String,
    },
    NotJson {
        status: u16,
        raw: String,
    },
}

const NOT_SENT_OS_CODES: &[i32] = &[10061, 10065, 10051, 11001, 111, 113, 101, 2];

impl TransportError {
    pub fn network(message: impl Into<String>) -> Self {
        TransportError::Network {
            message: message.into(),
            raw_os_error: None,
        }
    }

    pub fn definitely_not_sent(&self) -> bool {
        match self {
            TransportError::Network { raw_os_error, .. } => raw_os_error
                .map(|c| NOT_SENT_OS_CODES.contains(&c))
                .unwrap_or(false),
            TransportError::Timeout { phase, .. } => {
                phase.contains("connect") || phase.contains("resolve")
            }
            TransportError::NotJson { .. } => false,
        }
    }
}

impl std::fmt::Display for TransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TransportError::Network {
                message,
                raw_os_error,
            } => match raw_os_error {
                Some(c) => write!(f, "network error (os {}): {}", c, message),
                None => write!(f, "network error: {}", message),
            },
            TransportError::Timeout { phase, .. } => {
                if phase.contains("connect") || phase.contains("resolve") {
                    write!(f, "timeout during {} (nothing was sent)", phase)
                } else {
                    write!(
                        f,
                        "timeout during {} (the request may already have been sent)",
                        phase
                    )
                }
            }
            TransportError::NotJson { status, raw } => {
                write!(
                    f,
                    "HTTP {} returned a non-JSON body ({} bytes)",
                    status,
                    raw.len()
                )
            }
        }
    }
}

impl std::error::Error for TransportError {}

pub struct Transport {
    agent: Agent,
    base: String,
    token: Option<String>,
}

impl Transport {
    pub fn new(base: impl Into<String>, token: Option<String>, timeout: Duration) -> Self {
        let config = Agent::config_builder()
            .timeout_global(Some(timeout))
            .timeout_connect(Some(Duration::from_secs(10)))
            .http_status_as_error(false)
            .build();
        Self {
            agent: config.into(),
            base: base.into(),
            token,
        }
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn has_token(&self) -> bool {
        self.token.as_deref().is_some_and(|t| !t.is_empty())
    }

    #[allow(dead_code)]
    pub fn set_token(&mut self, token: Option<String>) {
        self.token = token;
    }

    pub fn send(&self, req: &WireRequest) -> Result<HttpResponse, TransportError> {
        let url = req.url(&self.base);
        let headers = req.headers(self.token.as_deref());
        let body_text = req
            .body
            .as_ref()
            .map(|b| serde_json::to_string(b).unwrap_or_else(|_| "{}".to_string()));

        let result = match req.method {
            crate::wire::Method::Get => {
                let mut b = self.agent.get(&url);
                for (k, v) in &headers {
                    b = b.header(k, v);
                }
                match req.timeout_ms {
                    Some(ms) => b
                        .config()
                        .timeout_global(Some(Duration::from_millis(ms)))
                        .build()
                        .call(),
                    None => b.call(),
                }
            }
            crate::wire::Method::Delete => {
                let mut b = self.agent.delete(&url);
                for (k, v) in &headers {
                    b = b.header(k, v);
                }
                match req.timeout_ms {
                    Some(ms) => b
                        .config()
                        .timeout_global(Some(Duration::from_millis(ms)))
                        .build()
                        .call(),
                    None => b.call(),
                }
            }
            crate::wire::Method::Post => {
                let mut b = self.agent.post(&url);
                for (k, v) in &headers {
                    b = b.header(k, v);
                }
                match body_text {
                    Some(payload) => match req.timeout_ms {
                        Some(ms) => b
                            .config()
                            .timeout_global(Some(Duration::from_millis(ms)))
                            .build()
                            .send(payload.as_str()),
                        None => b.send(payload.as_str()),
                    },
                    None => {
                        if let Some(ms) = req.timeout_ms {
                            b = b
                                .config()
                                .timeout_global(Some(Duration::from_millis(ms)))
                                .build();
                        }
                        b.send_empty()
                    }
                }
            }
        };

        let mut resp = match result {
            Ok(r) => r,
            Err(UreqError::Timeout(t)) => {
                let phase = format!("{:?}", t).to_ascii_lowercase();
                return Err(TransportError::Timeout {
                    message: format!("{:?}", t),
                    phase,
                });
            }
            Err(UreqError::Io(e)) => {
                return Err(TransportError::Network {
                    message: e.to_string(),
                    raw_os_error: e.raw_os_error(),
                });
            }
            Err(UreqError::HostNotFound) => {
                return Err(TransportError::Network {
                    message: "host not found".into(),
                    raw_os_error: Some(11001),
                })
            }
            Err(UreqError::ConnectionFailed) => {
                return Err(TransportError::Network {
                    message: "connection failed".into(),
                    raw_os_error: Some(10061),
                })
            }
            Err(e) => {
                return Err(TransportError::Network {
                    message: e.to_string(),
                    raw_os_error: None,
                })
            }
        };

        let status = resp.status().as_u16();
        let raw = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| TransportError::network(format!("reading body: {}", e)))?;

        let body = if raw.trim().is_empty() {
            serde_json::Value::Null
        } else {
            match serde_json::from_str(&raw) {
                Ok(v) => v,
                Err(_) => return Err(TransportError::NotJson { status, raw }),
            }
        };

        Ok(HttpResponse { status, body, raw })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::WireRequest;

    #[test]
    fn base_trailing_slash_is_normalised() {
        let t = Transport::new("https://example.test/api/", None, Duration::from_secs(5));
        let req = WireRequest::get("/config");
        assert_eq!(req.url(t.base()), "https://example.test/api/config");
    }

    #[test]
    fn token_presence_is_reported_without_leaking_it() {
        let t = Transport::new(
            "https://example.test/api",
            Some("secret".into()),
            Duration::from_secs(5),
        );
        assert!(t.has_token());
        let t = Transport::new(
            "https://example.test/api",
            Some(String::new()),
            Duration::from_secs(5),
        );
        assert!(!t.has_token());
        let t = Transport::new("https://example.test/api", None, Duration::from_secs(5));
        assert!(!t.has_token());
    }
}
