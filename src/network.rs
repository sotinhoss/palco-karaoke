use crate::media;
use std::{io, process::Command, sync::atomic::AtomicBool, time::Duration};

pub fn wifi(cancel: &AtomicBool) -> io::Result<String> {
    media::run(
        Command::new("nmcli").args([
            "-t",
            "-f",
            "SSID,SIGNAL,SECURITY",
            "device",
            "wifi",
            "list",
            "--rescan",
            "yes",
        ]),
        cancel,
        Duration::from_secs(15),
    )
}

pub fn connect(ssid: &str, password: &str, cancel: &AtomicBool) -> io::Result<String> {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    if password.contains(['\n', '\r']) {
        return Err(io::Error::other("Senha inválida"));
    }
    let mut file = tempfile::NamedTempFile::new()?;
    file.as_file()
        .set_permissions(std::fs::Permissions::from_mode(0o600))?;
    writeln!(file, "802-11-wireless-security.psk:{password}")?;
    // Create a profile without activating it. Activation reads the secret from a private file.
    media::run(
        Command::new("nmcli").args([
            "connection",
            "add",
            "type",
            "wifi",
            "ifname",
            "*",
            "con-name",
            ssid,
            "ssid",
            ssid,
            "connection.autoconnect",
            "yes",
            "wifi-sec.key-mgmt",
            "wpa-psk",
        ]),
        cancel,
        Duration::from_secs(15),
    )?;
    media::run(
        Command::new("nmcli")
            .args(["connection", "up", "id", ssid, "passwd-file"])
            .arg(file.path()),
        cancel,
        Duration::from_secs(30),
    )
}

pub fn names(output: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in output.lines() {
        let mut name = String::new();
        let mut escaped = false;
        for c in line.chars() {
            if escaped {
                name.push(c);
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == ':' {
                break;
            } else {
                name.push(c);
            }
        }
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}
