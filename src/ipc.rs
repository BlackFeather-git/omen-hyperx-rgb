use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::io::AsRawFd;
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
    SetStatic { colors: [String; 4], preset: String },
    SetAnimated { preset: String },
    SetCava { enabled: bool },
    SetPower { enabled: bool },
    SetLocked { locked: bool },
    ForceRestore,
    GetTelemetry,
    Stop,
    Ping,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonReply {
    pub ok: bool,
    pub msg: String,
}

/// Dynamically resolves the socket path based on the actual User ID.
pub fn get_socket_path() -> PathBuf {
    // 1. Try XDG_RUNTIME_DIR first (standard for systemd user sessions)
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir).join("hyperx-rgb.sock");
        }
    }

    // 2. Fallback to dynamic /run/user/<uid> (No hardcoded 1000)
    let uid = unsafe { libc::getuid() };
    let run_user = PathBuf::from(format!("/run/user/{}", uid));
    if run_user.exists() {
        return run_user.join("hyperx-rgb.sock");
    }

    // 3. Last resort (e.g., running as root via sudo)
    PathBuf::from("/tmp/hyperx-rgb.sock")
}

pub fn create_socket_listener() -> io::Result<UnixListener> {
    let path = get_socket_path();

    // Check if socket is stale (exists but no one is listening)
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

    // Grant 0660 permissions (secure user/group access)
    if let Ok(meta) = fs::metadata(&path) {
        let mut perms = meta.permissions();
        perms.set_mode(0o660);
        let _ = fs::set_permissions(&path, perms);
    }

    Ok(listener)
}

/// Security check: Verifies the peer's UID matches ours (or they are root).
pub fn check_peer_credentials(stream: &UnixStream) -> io::Result<()> {
    let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;

    let res = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut cred as *mut _ as *mut libc::c_void,
            &mut len,
        )
    };

    if res != 0 {
        return Err(io::Error::last_os_error());
    }

    let my_uid = unsafe { libc::getuid() };
    if cred.uid != my_uid && cred.uid != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "IPC caller does not match daemon user UID",
        ));
    }

    Ok(())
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

    // Direct serialization to stream
    serde_json::to_writer(&mut stream, &envelope)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    writeln!(stream)?;
    stream.flush()?;

    let mut reader = BufReader::new(stream.take(2048));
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

    #[test]
    fn test_ipc_set_locked_and_force_restore() {
        let env_lock = IpcEnvelope {
            version: IPC_PROTOCOL_VERSION,
            msg: DaemonMsg::SetLocked { locked: true },
        };
        let s = serde_json::to_string(&env_lock).unwrap();
        assert!(s.contains("\"type\":\"SetLocked\""));
        assert!(s.contains("\"payload\":{\"locked\":true}"));

        let env_restore = IpcEnvelope {
            version: IPC_PROTOCOL_VERSION,
            msg: DaemonMsg::ForceRestore,
        };
        let s2 = serde_json::to_string(&env_restore).unwrap();
        assert!(s2.contains("\"type\":\"ForceRestore\""));
    }
}
