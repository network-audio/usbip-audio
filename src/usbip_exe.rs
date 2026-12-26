//! Attaching and detaching with the installed usbip-win2 client (`usbip.exe`).
//!
//! Applications sharing the driver must only detach the ports they attached: never `detach --all`.

use std::path::PathBuf;
use std::process::Command;

/// The usbip-win2 client: `USBIP_EXE` if set, else its default install locations.
pub fn find() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("USBIP_EXE") {
        return Some(path.into());
    }
    ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|base| PathBuf::from(base).join("USBip").join("usbip.exe"))
        .find(|path| path.is_file())
}

/// From this version on, usbip-win2's low-latency receive mode takes transfers of any size (0.9.8.0, the first to
/// have it, drops a device whose first large transfer arrives in one piece).
const LOW_LATENCY_SINCE: [u32; 4] = [0, 9, 8, 1];

/// The version `usbip.exe --version` prints.
fn parse_version(text: &str) -> Option<Vec<u32>> {
    text.trim().split('.').map(|part| part.parse().ok()).collect()
}

fn has_low_latency(usbip: &std::path::Path) -> bool {
    let output = Command::new(usbip).arg("--version").output();
    let version = output.ok().and_then(|o| parse_version(&String::from_utf8_lossy(&o.stdout)));
    version.is_some_and(|v| v.as_slice() >= LOW_LATENCY_SINCE.as_slice())
}

/// Attaches `busid` of the server on `127.0.0.1:port`; returns the usbip-win2 port it was attached to.
///
/// In usbip-win2's low-latency receive mode, if it has it. In the default one (zero-copy) a thread of the driver,
/// at normal priority, takes the server's replies: with every core busy it runs late, and so does the audio.
pub fn attach(usbip: &std::path::Path, port: u16, busid: &str) -> Result<u32, String> {
    let receive_mode: &[&str] = if has_low_latency(usbip) { &["--receive-mode", "low-latency"] } else { &[] };
    let output = Command::new(usbip)
        .args(["--tcp-port", &port.to_string(), "attach", "--remote", "127.0.0.1", "--bus-id", busid])
        .args(["--once", "--terse"])
        .args(receive_mode)
        .output()
        .map_err(|e| format!("could not run {}: {e}", usbip.display()))?;
    if !output.status.success() {
        return Err(format!(
            "usbip attach failed: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.trim().parse().map_err(|_| format!("usbip attach returned no port: {text:?}"))
}

/// Detaches a port this application attached.
pub fn detach(usbip: &std::path::Path, port: u32) -> Result<(), String> {
    let status = Command::new(usbip)
        .args(["detach", "--port", &port.to_string()])
        .status()
        .map_err(|e| format!("could not run {}: {e}", usbip.display()))?;
    status.success().then_some(()).ok_or_else(|| format!("usbip detach of port {port} failed: {status}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_latency_mode_by_version() {
        let has = |text: &str| parse_version(text).is_some_and(|v| v.as_slice() >= LOW_LATENCY_SINCE.as_slice());
        assert!(has("0.9.8.1\r\n") && has("0.9.9") && has("0.10.0.0") && has("1.0"));
        assert!(!has("0.9.8.0\r\n") && !has("0.9.7.8") && !has("") && !has("usbip 0.9.8.1-beta"));
    }
}
