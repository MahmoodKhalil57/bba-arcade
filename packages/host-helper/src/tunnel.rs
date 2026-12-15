//! Zero-account public HTTPS/WSS tunnel launcher.
//!
//! Primary: Cloudflare Quick Tunnel (`cloudflared tunnel --url http://127.0.0.1:<port>`), downloaded once to the
//! user's local cache directory using the OS built-in `curl` if not already installed.
//! Fallback: `localhost.run` over the OS built-in `ssh` client.
#![allow(clippy::print_stdout)]

use std::env;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

pub struct Tunnel {
    pub url: String,
    child: Child,
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Start a free, no-account public HTTPS/WSS tunnel pointing at `127.0.0.1:<port>`.
pub fn start(port: u16) -> Result<Tunnel, String> {
    match start_cloudflared(port) {
        Ok(t) => Ok(t),
        Err(cf_err) => {
            println!("  Cloudflare Quick Tunnel unavailable ({cf_err}). Trying SSH fallback...");
            start_localhost_run(port).map_err(|ssh_err| {
                format!("could not open a public tunnel.\n  - Cloudflare: {cf_err}\n  - localhost.run: {ssh_err}")
            })
        }
    }
}

fn cloudflared_name() -> &'static str {
    if cfg!(windows) { "cloudflared.exe" } else { "cloudflared" }
}

fn cloudflared_download() -> Result<(&'static str, bool), String> {
    match (env::consts::OS, env::consts::ARCH) {
        ("windows", "x86_64") => Ok(("https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-windows-amd64.exe", false)),
        ("windows", "x86") => Ok(("https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-windows-386.exe", false)),
        ("macos", "aarch64") => Ok(("https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-darwin-arm64.tgz", true)),
        ("macos", "x86_64") => Ok(("https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-darwin-amd64.tgz", true)),
        ("linux", "x86_64") => Ok(("https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-amd64", false)),
        ("linux", "aarch64") => Ok(("https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-arm64", false)),
        (os, arch) => Err(format!("no prebuilt cloudflared for {os}/{arch}")),
    }
}

fn cache_dir() -> PathBuf {
    if let Ok(local) = env::var("LOCALAPPDATA") && !local.is_empty() {
        return PathBuf::from(local).join("bba-host");
    }
    if let Ok(home) = env::var("HOME") && !home.is_empty() {
        return PathBuf::from(home).join(".cache").join("bba-host");
    }
    env::temp_dir().join("bba-host")
}

fn curl_bin() -> &'static str {
    if cfg!(windows) { "curl.exe" } else { "curl" }
}

fn find_or_download_cloudflared() -> Result<PathBuf, String> {
    // 1. Next to bba-host binary
    if let Ok(exe) = env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let beside = dir.join(cloudflared_name());
        if beside.is_file() {
            return Ok(beside);
        }
    }
    // 2. Cached download
    let dir = cache_dir();
    let cached = dir.join(cloudflared_name());
    if cached.is_file() {
        return Ok(cached);
    }
    // 3. System PATH
    if Command::new(cloudflared_name())
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
    {
        return Ok(PathBuf::from(cloudflared_name()));
    }
    // 4. First-run automatic download (official Cloudflare release on GitHub)
    let (url, is_tgz) = cloudflared_download()?;
    fs::create_dir_all(&dir).map_err(|e| format!("can't create cache folder: {e}"))?;
    println!("  First run: downloading Cloudflare Quick Tunnel (no account needed)...");
    let tmp = dir.join(if is_tgz { "cloudflared.tgz.tmp" } else { "cloudflared.tmp" });
    let _ = fs::remove_file(&tmp);
    let status = Command::new(curl_bin())
        .args(["-fSL", "--retry", "2", "--progress-bar", "-o"])
        .arg(&tmp)
        .arg(url)
        .status()
        .map_err(|e| format!("failed to run curl: {e}"))?;
    if !status.success() {
        let _ = fs::remove_file(&tmp);
        return Err("download failed".into());
    }
    if is_tgz {
        let tar_ok = Command::new("tar")
            .arg("-xzf")
            .arg(&tmp)
            .arg("-C")
            .arg(&dir)
            .status()
            .is_ok_and(|s| s.success());
        let _ = fs::remove_file(&tmp);
        if !tar_ok || !cached.is_file() {
            return Err("failed to unpack cloudflared archive".into());
        }
    } else {
        fs::rename(&tmp, &cached).map_err(|e| format!("can't save cloudflared: {e}"))?;
    }
    make_executable(&cached);
    Ok(cached)
}

#[cfg(unix)]
fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = fs::metadata(path) {
        let mut p = meta.permissions();
        p.set_mode(0o755);
        let _ = fs::set_permissions(path, p);
    }
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) {}

fn start_cloudflared(port: u16) -> Result<Tunnel, String> {
    let bin = find_or_download_cloudflared()?;
    println!("  Starting Cloudflare Quick Tunnel...");
    let mut child = Command::new(&bin)
        .args(["tunnel", "--no-autoupdate", "--url", &format!("http://127.0.0.1:{port}")])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not launch cloudflared: {e}"))?;

    let (tx, rx) = mpsc::channel::<String>();
    if let Some(out) = child.stdout.take() {
        drain_for_url(out, ".trycloudflare.com", tx.clone());
    }
    if let Some(err) = child.stderr.take() {
        drain_for_url(err, ".trycloudflare.com", tx);
    }

    let url = wait_for_url(&rx, &mut child, Duration::from_secs(25))?;
    // Query 1.1.1.1 over DoH first so we don't poison the OS / router DNS cache with a negative NXDOMAIN
    // during the ~5-10s before Cloudflare publishes the brand-new trycloudflare.com record.
    if let Some(host) = url.strip_prefix("https://") {
        println!("  Waiting for tunnel DNS to go live...");
        wait_for_doh(host, Duration::from_secs(25));
        thread::sleep(Duration::from_millis(1200));
    }
    wait_until_reachable(&url, Duration::from_secs(20))?;
    Ok(Tunnel { url, child })
}

fn start_localhost_run(port: u16) -> Result<Tunnel, String> {
    let known = if cfg!(windows) { "UserKnownHostsFile=NUL" } else { "UserKnownHostsFile=/dev/null" };
    let mut child = Command::new("ssh")
        .args([
            "-o", "StrictHostKeyChecking=no",
            "-o", known,
            "-o", "BatchMode=yes",
            "-o", "ServerAliveInterval=30",
            "-R", &format!("80:127.0.0.1:{port}"),
            "nokey@localhost.run",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not launch ssh: {e}"))?;

    let (tx, rx) = mpsc::channel::<String>();
    if let Some(out) = child.stdout.take() {
        drain_for_url(out, ".lhr.life", tx.clone());
    }
    if let Some(err) = child.stderr.take() {
        drain_for_url(err, ".lhr.life", tx);
    }

    let url = wait_for_url(&rx, &mut child, Duration::from_secs(20))?;
    wait_until_reachable(&url, Duration::from_secs(20))?;
    Ok(Tunnel { url, child })
}

/// Continuously drain a child output pipe (so the child never stalls on a full buffer) and forward the first matching URL.
fn drain_for_url<R: std::io::Read + Send + 'static>(pipe: R, suffix: &'static str, tx: mpsc::Sender<String>) {
    thread::spawn(move || {
        let mut sent = false;
        let reader = BufReader::new(pipe);
        for line in reader.lines().map_while(Result::ok) {
            if !sent && let Some(url) = extract_https_url(&line, suffix) {
                let _ = tx.send(url);
                sent = true;
            }
        }
    });
}

fn extract_https_url(line: &str, suffix: &str) -> Option<String> {
    let start = line.find("https://")?;
    let rest = &line[start..];
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, ':' | '/' | '.' | '-' | '_')))
        .unwrap_or(rest.len());
    let candidate = rest[..end].trim_end_matches('/');
    let host = candidate.strip_prefix("https://")?;
    if host.ends_with(suffix) && host.len() > suffix.len() {
        Some(candidate.to_string())
    } else {
        None
    }
}

fn wait_for_url(rx: &mpsc::Receiver<String>, child: &mut Child, timeout: Duration) -> Result<String, String> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(url) = rx.recv_timeout(Duration::from_millis(200)) {
            return Ok(url);
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!("tunnel exited early ({status})"));
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("timed out waiting for tunnel URL".into());
        }
    }
}

/// Poll Cloudflare's DoH resolver (`1.1.1.1`) until `host` has an A record, avoiding OS negative DNS caching.
fn wait_for_doh(host: &str, timeout: Duration) {
    let doh = format!("https://1.1.1.1/dns-query?name={host}&type=A");
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Ok(out) = Command::new(curl_bin())
            .args(["-fsS", "--max-time", "3", "-H", "Accept: application/dns-json", &doh])
            .output()
            && out.status.success()
        {
            let body = String::from_utf8_lossy(&out.stdout);
            if body.contains(r#""Status":0"#) && body.contains(r#""Answer":"#) {
                return;
            }
        }
        thread::sleep(Duration::from_millis(500));
    }
}

/// Wait until the brand-new tunnel subdomain resolves via DNS and reaches our own `/status` handler.
fn wait_until_reachable(base_url: &str, timeout: Duration) -> Result<(), String> {
    let status_url = format!("{base_url}/status");
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Ok(out) = Command::new(curl_bin())
            .args(["-fsS", "--max-time", "3", &status_url])
            .output()
            && out.status.success()
            && String::from_utf8_lossy(&out.stdout).contains(r#""ok":true"#)
        {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(400));
    }
    Err("tunnel DNS did not become reachable in time".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_tunnel_urls_from_log_lines() {
        let cf = "2026-12-15 INF |  https://gentle-river-beaver-42.trycloudflare.com  |";
        assert_eq!(
            extract_https_url(cf, ".trycloudflare.com").as_deref(),
            Some("https://gentle-river-beaver-42.trycloudflare.com")
        );
        let lhr = "tunneled with tls termination, https://abc123def.lhr.life";
        assert_eq!(
            extract_https_url(lhr, ".lhr.life").as_deref(),
            Some("https://abc123def.lhr.life")
        );
        assert_eq!(extract_https_url("https://api.trycloudflare.com/x", ".trycloudflare.com"), None);
    }
}
