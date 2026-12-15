//! BBA Arcade Host Helper: tiny zero-account local server + free public Quick Tunnel.
//!
//! Double-click to run: opens a local room WebSocket hub, launches a free Cloudflare Quick Tunnel
//! (no account needed; `localhost.run` over SSH as fallback), and opens BBA Arcade in your browser
//! with the helper pre-connected. Works for every BBA Arcade game.
#![allow(clippy::print_stdout)]

mod hub;
mod tunnel;
mod ws;

use std::collections::hash_map::RandomState;
use std::env;
use std::hash::BuildHasher;
use std::io::{self, Write};
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

const DEFAULT_ARCADE: &str = "https://mahmoodkhalil57.github.io/bba-arcade/";

struct Opts {
    port: u16,
    local_only: bool,
    open_browser: bool,
    quiet: bool,
    arcade: String,
    secret: Option<String>,
}

fn parse_opts() -> Result<Opts, String> {
    let mut opts = Opts {
        port: 0,
        local_only: false,
        open_browser: true,
        quiet: false,
        arcade: DEFAULT_ARCADE.into(),
        secret: None,
    };
    let mut args = env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--local-only" => opts.local_only = true,
            "--no-open" => opts.open_browser = false,
            "--quiet" => opts.quiet = true,
            "--port" => {
                let v = args.next().ok_or("--port needs a number")?;
                opts.port = v.parse().map_err(|_| format!("invalid --port {v}"))?;
            }
            "--arcade" => {
                opts.arcade = args.next().ok_or("--arcade needs a URL")?;
            }
            "--secret" => {
                opts.secret = Some(args.next().ok_or("--secret needs a value")?);
            }
            "--help" | "-h" => {
                println!(
                    "BBA Arcade Host Helper\n\n\
                     Usage: bba-host [--port N] [--local-only] [--no-open] [--arcade URL]\n\n\
                     Opens a free public Quick Tunnel (no account needed) and launches BBA Arcade\n\
                     so friends can join your rooms from any network."
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown option: {other}")),
        }
    }
    Ok(opts)
}

/// 128-bit random hex host secret seeded by the OS CSPRNG via `RandomState`.
fn gen_secret() -> String {
    let a = RandomState::new().hash_one(1u64);
    let b = RandomState::new().hash_one(2u64);
    format!("{a:016x}{b:016x}")
}

fn open_in_browser(url: &str) {
    let res = if cfg!(windows) {
        Command::new("cmd")
            .args(["/C", "start", "", url])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    } else if cfg!(target_os = "macos") {
        Command::new("open").arg(url).spawn()
    } else {
        Command::new("xdg-open").arg(url).spawn()
    };
    let _ = res;
}

fn launch_url(arcade: &str, public_url: &str, secret: &str) -> String {
    let host_part = public_url.strip_prefix("https://").unwrap_or(public_url);
    let sep = if arcade.contains('?') { '&' } else { '?' };
    format!("{arcade}{sep}host={host_part}&k={secret}")
}

fn main() {
    if let Err(e) = run() {
        eprintln!("\nError: {e}");
        // Pause on Windows double-click so the player can actually read the error
        if cfg!(windows) && !env::args().any(|a| a == "--no-open" || a == "--local-only") {
            print!("\nPress Enter to close...");
            let _ = io::stdout().flush();
            let mut line = String::new();
            let _ = io::stdin().read_line(&mut line);
        }
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let opts = parse_opts()?;
    let secret = opts.secret.unwrap_or_else(gen_secret);

    println!("BBA Arcade Host Helper");
    println!("----------------------");

    let listener = TcpListener::bind(("127.0.0.1", opts.port))
        .map_err(|e| format!("could not bind local port: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("could not read local port: {e}"))?
        .port();

    let hub = Arc::new(Mutex::new(hub::Hub::new(secret.clone())));
    let arcade_url = Arc::new(opts.arcade.clone());
    let quiet = opts.quiet;

    // Accept loop runs on a background thread while the tunnel starts so `/status` is live immediately
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let h = hub.clone();
            let a = arcade_url.clone();
            thread::spawn(move || hub::handle_client(stream, h, a, quiet));
        }
    });

    let _tunnel: Option<tunnel::Tunnel>;
    let public_url = if opts.local_only {
        _tunnel = None;
        format!("http://127.0.0.1:{port}")
    } else {
        let t = tunnel::start(port)?;
        let u = t.url.clone();
        _tunnel = Some(t);
        u
    };

    let open_url = launch_url(&opts.arcade, &public_url, &secret);
    // Machine-readable readiness line for automated tests
    println!("READY {public_url} key={secret}");
    println!();
    println!("  Status:  READY (leave this window open while hosting)");
    println!("  Tunnel:  {public_url}");
    println!("  Link:    {open_url}");
    println!();
    println!("  Open any game in BBA Arcade and click \"Host co-op\".");
    println!("  Friends join with your 5-letter room code - no downloads or accounts needed.");
    println!("  Close this window (or press Ctrl+C) when you're done playing.");
    println!();
    let _ = io::stdout().flush();

    if opts.open_browser {
        open_in_browser(&open_url);
    }

    // Stay alive until terminated (dropping `_tunnel` on exit cleans up the child process)
    loop {
        thread::park();
    }
}
