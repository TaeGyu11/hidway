//! Tailscale status from `tailscale status --json`.

use serde::{Deserialize, Serialize};

use super::runner::Runner;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum TailscaleStatus {
    /// The CLI is not installed or not in PATH.
    NotInstalled,
    /// Installed but not logged in or stopped (BackendState other than Running).
    Stopped { backend: String },
    Running {
        /// This PC's first Tailscale IP.
        self_ip: String,
        /// The tablet's device name if the configured host is a Tailscale peer.
        peer_name: Option<String>,
        /// Whether that peer is currently online, when known.
        peer_online: Option<bool>,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Raw {
    backend_state: String,
    #[serde(rename = "Self")]
    me: Option<RawPeer>,
    #[serde(default)]
    peer: std::collections::HashMap<String, RawPeer>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawPeer {
    #[serde(default)]
    host_name: String,
    #[serde(default, rename = "TailscaleIPs")]
    tailscale_ips: Vec<String>,
    #[serde(default)]
    online: Option<bool>,
}

pub fn program() -> &'static str {
    if cfg!(windows) {
        let default = r"C:\Program Files\Tailscale\tailscale.exe";
        if std::path::Path::new(default).exists() {
            return default;
        }
    }
    "tailscale"
}

pub fn query(runner: &dyn Runner, host: &str) -> TailscaleStatus {
    let out = match runner.run(program(), &["status", "--json"]) {
        Ok(o) => o,
        Err(_) => return TailscaleStatus::NotInstalled,
    };
    match serde_json::from_str::<Raw>(&out.stdout) {
        Ok(raw) => parse(raw, host),
        Err(_) => TailscaleStatus::Stopped { backend: out.error_line() },
    }
}

fn parse(raw: Raw, host: &str) -> TailscaleStatus {
    if raw.backend_state != "Running" {
        return TailscaleStatus::Stopped { backend: raw.backend_state };
    }
    let self_ip = raw.me.and_then(|m| m.tailscale_ips.into_iter().next()).unwrap_or_default();
    let peer = raw.peer.values().find(|p| p.tailscale_ips.iter().any(|ip| ip == host));
    TailscaleStatus::Running {
        self_ip,
        peer_name: peer.map(|p| p.host_name.clone()),
        peer_online: peer.and_then(|p| p.online),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
      "BackendState": "Running",
      "Self": {"HostName": "desktop", "TailscaleIPs": ["100.64.0.2", "fd7a::2"]},
      "Peer": {
        "nodekey:abc": {"HostName": "Y700", "TailscaleIPs": ["100.101.24.7"], "Online": true}
      }
    }"#;

    #[test]
    fn finds_peer_by_ip() {
        let raw: Raw = serde_json::from_str(SAMPLE).unwrap();
        assert_eq!(
            parse(raw, "100.101.24.7"),
            TailscaleStatus::Running { self_ip: "100.64.0.2".into(), peer_name: Some("Y700".into()), peer_online: Some(true) }
        );
    }

    #[test]
    fn lan_host_is_not_a_peer() {
        let raw: Raw = serde_json::from_str(SAMPLE).unwrap();
        let TailscaleStatus::Running { peer_name, .. } = parse(raw, "192.168.0.5") else { panic!() };
        assert_eq!(peer_name, None);
    }

    #[test]
    fn stopped_state() {
        let raw: Raw = serde_json::from_str(r#"{"BackendState":"NeedsLogin"}"#).unwrap();
        assert_eq!(parse(raw, "x"), TailscaleStatus::Stopped { backend: "NeedsLogin".into() });
    }
}
