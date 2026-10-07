use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use serde::{Deserialize, Serialize};

pub const IPC_PROTOCOL_VERSION: u16 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IpcEnvelope {
    pub version: u16,
    pub msg: DaemonMsg,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum DaemonMsg {
    SetStatic {
        colors: [String; 4],
        preset: String,
    },
    SetAnimated {
        preset: String,
    },
    SetCava {
        enabled: bool,
    },
    SetPower {
        enabled: bool,
    },
    GetTelemetry,
    Stop,
    Ping,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonReply {
    pub ok: bool,
    pub msg: String,
}

pub fn get_socket_path() -> PathBuf {
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
        if !dir.is_empty() {
            let p = PathBuf::from(dir).join("hyperx-rgb.sock");
            return p;
        }
    }

    if let Ok(sudo_u) = std::env::var("SUDO_USER") {
        if !sudo_u.is_empty() {
            let user_dir = PathBuf::from("/run/user/1000/hyperx-rgb.sock");
            if user_dir.parent().map(|p| p.exists()).unwrap_or(false) {
                return user_dir;
            }
        }
    }

    let user_1000 = PathBuf::from("/run/user/1000/hyperx-rgb.sock");
    if user_1000.parent().map(|p| p.exists()).unwrap_or(false) {
        return user_1000;
    }

    PathBuf::from("/tmp/hyperx-rgb.sock")
}

pub fn create_socket_listener() -> io::Result<UnixListener> {
    let path = get_socket_path();
    if path.exists() {
        if UnixStream::connect(&path).is_ok() {
            return Err(io::Error::new(
                io::ErrorKind::AddrInUse,
                "Socket already in use by running daemon",
            ));
        }
        let _ = fs::remove_file(&path);
    }

    let listener = UnixListener::bind(&path)?;
    listener.set_nonblocking(true)?;
    // Grant 0666 permissions so non-root or different UID sessions can communicate
    if let Ok(meta) = fs::metadata(&path) {
        let mut perms = meta.permissions();
        perms.set_mode(0o666);
        let _ = fs::set_permissions(&path, perms);
    }
    Ok(listener)
}

pub fn cleanup_socket() {
    let path = get_socket_path();
    let _ = std::fs::remove_file(path);
}

pub fn send_daemon_msg(msg: &DaemonMsg) -> io::Result<DaemonReply> {
    let path = get_socket_path();
    let mut stream = UnixStream::connect(&path)?;
    stream.set_read_timeout(Some(std::time::Duration::from_millis(200)))?;
    stream.set_write_timeout(Some(std::time::Duration::from_millis(200)))?;

    let envelope = IpcEnvelope {
        version: IPC_PROTOCOL_VERSION,
        msg: msg.clone(),
    };
    let json = serde_json::to_string(&envelope).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    writeln!(stream, "{}", json)?;
    stream.flush()?;

    let mut reader = BufReader::new(stream.take(1024));
    let mut resp = String::new();
    reader.read_line(&mut resp)?;

    serde_json::from_str::<DaemonReply>(&resp)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("Failed to parse daemon response: {}", e)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ipc_envelope_serialization() {
        let env = IpcEnvelope {
            version: IPC_PROTOCOL_VERSION,
            msg: DaemonMsg::Ping,
        };
        let s = serde_json::to_string(&env).unwrap();
        assert!(s.contains("\"version\":1"));
        assert!(s.contains("\"type\":\"Ping\""));

        let parsed: IpcEnvelope = serde_json::from_str(&s).unwrap();
        assert_eq!(parsed.version, 1);
    }

    #[test]
    fn test_ipc_envelope_version_check() {
        let json_v2 = r#"{"version":2,"msg":{"type":"Ping"}}"#;
        let parsed: IpcEnvelope = serde_json::from_str(json_v2).unwrap();
        assert_ne!(parsed.version, IPC_PROTOCOL_VERSION);
    }
}
