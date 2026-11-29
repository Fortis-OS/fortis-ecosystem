//! Optional wake-up push through Firebase Cloud Messaging (architecture §5.11).
//!
//! Some Android builds (Transsion XOS) freeze the app seconds after it leaves the screen, which
//! kills the events WebSocket. FCM is the one path that freezer lets through, so phone-facing
//! requests are also sent as a high-priority data message carrying the same signed frame. The
//! phone verifies the agent signature as for the stream; Google only relays.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use ring::rand::SystemRandom;
use ring::signature::{RSA_PKCS1_SHA256, RsaKeyPair};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::hub::sign_frame;
use crate::state::Shared;

const SCOPE: &str = "https://www.googleapis.com/auth/firebase.messaging";
const DEFAULT_TOKEN_URI: &str = "https://oauth2.googleapis.com/token";
const HTTP_TIMEOUT: Duration = Duration::from_secs(10);
/// Longest FCM registration token accepted from a phone.
pub const MAX_TOKEN_LEN: usize = 4096;
/// FCM allows 4096 bytes of data; keep headroom for the key and JSON.
const MAX_FRAME_LEN: usize = 3800;

/// How an event goes out as a push.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wake {
    /// Shows a notification on the phone (Android throttles high priority that doesn't).
    High { ttl_secs: u64 },
    /// Changes nothing visible (e.g. dismissing a notification).
    Normal { ttl_secs: u64 },
}

#[derive(Deserialize)]
struct ServiceAccountFile {
    project_id: String,
    client_email: String,
    private_key: String,
    #[serde(default)]
    token_uri: Option<String>,
}

struct Sender {
    project_id: String,
    client_email: String,
    token_uri: String,
    key: RsaKeyPair,
    /// Cached OAuth access token and when to stop using it.
    access: Mutex<Option<(String, Instant)>>,
}

/// The wake-up push; `Push::default()` (no service account) is off.
#[derive(Default)]
pub struct Push(Option<Sender>);

enum Outcome {
    Sent,
    /// FCM says the token is gone (app uninstalled or token rotated).
    Unregistered,
    Failed(String),
}

impl Push {
    /// Off when `path` is None; logs why and stays off when the key file is unusable.
    pub fn load(path: Option<&Path>) -> Self {
        let Some(path) = path else {
            return Self(None);
        };
        match Sender::load(path) {
            Ok(s) => {
                log::info!("wake-up push on (FCM project {})", s.project_id);
                Self(Some(s))
            }
            Err(e) => {
                log::warn!("wake-up push off: {}: {e}", path.display());
                Self(None)
            }
        }
    }

    pub fn enabled(&self) -> bool {
        self.0.is_some()
    }
}

impl Sender {
    fn load(path: &Path) -> Result<Self, String> {
        let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
        if meta.permissions().mode() & 0o077 != 0 {
            log::warn!("tightening permissions of {} to 600", path.display());
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
                .map_err(|e| e.to_string())?;
        }
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let f: ServiceAccountFile =
            serde_json::from_str(&text).map_err(|e| format!("not a service-account key: {e}"))?;
        let der = pem_to_der(&f.private_key)?;
        let key = RsaKeyPair::from_pkcs8(&der).map_err(|e| format!("private key rejected: {e}"))?;
        Ok(Self {
            project_id: f.project_id,
            client_email: f.client_email,
            token_uri: f.token_uri.unwrap_or_else(|| DEFAULT_TOKEN_URI.into()),
            key,
            access: Mutex::new(None),
        })
    }

    /// RS256 JWT asking Google for an FCM-scoped access token.
    fn assertion(&self, now: u64) -> Result<String, String> {
        let head = URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256","typ":"JWT"}"#);
        let claims = URL_SAFE_NO_PAD.encode(
            json!({
                "iss": self.client_email,
                "scope": SCOPE,
                "aud": self.token_uri,
                "iat": now,
                "exp": now + 600,
            })
            .to_string(),
        );
        let input = format!("{head}.{claims}");
        let mut sig = vec![0u8; self.key.public().modulus_len()];
        self.key
            .sign(
                &RSA_PKCS1_SHA256,
                &SystemRandom::new(),
                input.as_bytes(),
                &mut sig,
            )
            .map_err(|_| "signing failed".to_string())?;
        Ok(format!("{input}.{}", URL_SAFE_NO_PAD.encode(sig)))
    }

    fn access_token(&self) -> Result<String, String> {
        let mut g = self.access.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((t, until)) = g.as_ref()
            && Instant::now() < *until
        {
            return Ok(t.clone());
        }
        let jwt = self.assertion(fortis_core::unix_now().max(0) as u64)?;
        let resp: Value = ureq::post(&self.token_uri)
            .timeout(HTTP_TIMEOUT)
            .send_form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"),
                ("assertion", &jwt),
            ])
            .map_err(|e| format!("token request: {}", http_error(e)))?
            .into_json()
            .map_err(|e| format!("token response: {e}"))?;
        let token = resp["access_token"]
            .as_str()
            .ok_or("token response has no access_token")?
            .to_string();
        let ttl = resp["expires_in"].as_u64().unwrap_or(3600);
        *g = Some((
            token.clone(),
            Instant::now() + Duration::from_secs(ttl.saturating_sub(300)),
        ));
        Ok(token)
    }

    fn send(&self, token: &str, frame: &str, wake: Wake) -> Outcome {
        let access = match self.access_token() {
            Ok(a) => a,
            Err(e) => return Outcome::Failed(e),
        };
        let url = format!(
            "https://fcm.googleapis.com/v1/projects/{}/messages:send",
            self.project_id
        );
        match ureq::post(&url)
            .timeout(HTTP_TIMEOUT)
            .set("Authorization", &format!("Bearer {access}"))
            .send_json(message_json(token, frame, wake))
        {
            Ok(_) => Outcome::Sent,
            Err(ureq::Error::Status(404, _)) => Outcome::Unregistered,
            Err(ureq::Error::Status(401, r)) => {
                *self.access.lock().unwrap_or_else(|p| p.into_inner()) = None;
                Outcome::Failed(format!("401 {}", body_snippet(r)))
            }
            Err(e) => Outcome::Failed(http_error(e)),
        }
    }
}

/// The FCM v1 message for one device (api §4).
pub fn message_json(token: &str, frame: &str, wake: Wake) -> Value {
    let (priority, ttl) = match wake {
        Wake::High { ttl_secs } => ("HIGH", ttl_secs),
        Wake::Normal { ttl_secs } => ("NORMAL", ttl_secs),
    };
    json!({
        "message": {
            "token": token,
            "android": { "priority": priority, "ttl": format!("{}s", ttl.max(1)) },
            "data": { "frame": frame },
        }
    })
}

/// A push token as FCM issues them: printable, no spaces, bounded.
pub fn valid_token(t: &str) -> bool {
    !t.is_empty()
        && t.len() <= MAX_TOKEN_LEN
        && t.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b":_-.".contains(&c))
}

fn pem_to_der(pem: &str) -> Result<Vec<u8>, String> {
    let b64: String = pem
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("-----"))
        .collect();
    STANDARD
        .decode(b64)
        .map_err(|e| format!("private key is not PEM: {e}"))
}

fn http_error(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, r) => format!("{code} {}", body_snippet(r)),
        ureq::Error::Transport(t) => t.to_string(),
    }
}

fn body_snippet(r: ureq::Response) -> String {
    let s = r.into_string().unwrap_or_default();
    s.chars().filter(|c| !c.is_control()).take(200).collect()
}

/// Publish `msg` on the events stream and, when the push is set up, send the same signed
/// frame through FCM to every paired device that registered a token. The agent can't tell a
/// live socket from one whose app was just frozen, so it pushes regardless; the phone drops
/// a request it already shows.
pub fn phone_event(st: &Shared, msg: &Value, wake: Wake) {
    let frame = sign_frame(&st.agent_key, msg);
    st.events.publish_frame(frame.clone());
    if !st.push.enabled() {
        return;
    }
    let kind = msg["type"].as_str().unwrap_or("event").to_string();
    if frame.len() > MAX_FRAME_LEN {
        log::warn!("not pushing {kind}: frame is {} bytes", frame.len());
        return;
    }
    let targets: Vec<(Uuid, String)> = st
        .devices
        .list()
        .into_iter()
        .filter_map(|d| d.push_token.map(|t| (d.device_id, t)))
        .collect();
    if targets.is_empty() {
        return;
    }
    let Ok(rt) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let st = st.clone();
    rt.spawn_blocking(move || {
        let Some(sender) = st.push.0.as_ref() else {
            return;
        };
        for (id, token) in targets {
            match sender.send(&token, &frame, wake) {
                Outcome::Sent => log::info!("pushed {kind} to {id}"),
                Outcome::Unregistered => {
                    log::warn!("push token of {id} is no longer valid; cleared");
                    if let Err(e) = st.devices.set_push_token(&id, None) {
                        log::warn!("could not clear push token: {e}");
                    }
                }
                Outcome::Failed(e) => log::warn!("push of {kind} to {id} failed: {e}"),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_shape() {
        let m = message_json("tok", "{\"msg\":\"x\"}", Wake::High { ttl_secs: 30 });
        assert_eq!(m["message"]["token"], "tok");
        assert_eq!(m["message"]["android"]["priority"], "HIGH");
        assert_eq!(m["message"]["android"]["ttl"], "30s");
        assert_eq!(m["message"]["data"]["frame"], "{\"msg\":\"x\"}");
        let n = message_json("tok", "f", Wake::Normal { ttl_secs: 0 });
        assert_eq!(n["message"]["android"]["priority"], "NORMAL");
        assert_eq!(n["message"]["android"]["ttl"], "1s", "ttl is at least 1 s");
    }

    #[test]
    fn token_rules() {
        assert!(valid_token("fNfMQaYCTCy6WKc8ZFZCwQ:APA91bF-abc_DEF.1"));
        assert!(!valid_token(""));
        assert!(!valid_token("has space"));
        assert!(!valid_token("quote\""));
        assert!(!valid_token(&"a".repeat(MAX_TOKEN_LEN + 1)));
    }

    #[test]
    fn unusable_key_file_leaves_push_off() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!Push::load(None).enabled());
        assert!(!Push::load(Some(&dir.path().join("missing.json"))).enabled());
        let bad = dir.path().join("sa.json");
        std::fs::write(
            &bad,
            r#"{"project_id":"p","client_email":"e","private_key":"-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----\n"}"#,
        )
        .unwrap();
        std::fs::set_permissions(&bad, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(!Push::load(Some(&bad)).enabled());
        assert_eq!(
            std::fs::metadata(&bad).unwrap().permissions().mode() & 0o777,
            0o600,
            "a readable key file is tightened even if it's unusable"
        );
    }
}
