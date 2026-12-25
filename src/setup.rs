//! `strata setup`: asks the few questions there are, installs the program, starts it at login and pairs a phone.
use crate::{chatgpt, config::{self, Config, home}, conversations, link, store::{Store, now}};
use anyhow::{Context, Result, bail};
use std::{fs, io::{BufRead, Write}, path::{Path, PathBuf}, process::{Command, Stdio}, time::Duration};

#[cfg(target_os = "macos")]
const ID: &str = "com.octaviantocan.strata";

pub fn open_page(address: &str) {
    let program = if cfg!(target_os = "macos") { "/usr/bin/open" } else { "xdg-open" };
    let page = Command::new(program).arg(address).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    // The system keeps a program that has ended in its list until somebody asks how it went.
    std::thread::spawn(|| page.map(|mut page| page.wait()));
}

/// The running program holds a lock for as long as it lives.
pub fn running() -> bool {
    fs::File::create(config::dir().join("lock")).is_ok_and(|f| f.try_lock().is_err())
}

fn ask(question: &str, usual: &str) -> Result<String> {
    let hint = if usual.is_empty() { String::new() } else { format!(" [{usual}]") };
    print!("{question}{hint}: ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line)? == 0 {
        bail!("setup needs answers, so run it in a terminal");
    }
    let line = line.trim();
    Ok(if line.is_empty() { usual } else { line }.to_string())
}

fn run(program: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(program).args(args).stdin(Stdio::null()).output().with_context(|| format!("cannot start {program}"))?;
    if !out.status.success() {
        bail!("{program} {}: {}", args.first().unwrap_or(&""), String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub async fn setup() -> Result<()> {
    let old = Config::load().ok();
    if !chatgpt::signed_in() {
        chatgpt::login().await?;
    }

    let own = |c: fn(&Config) -> &String| old.as_ref().map(c).cloned();
    let host = run("uname", &["-n"]).unwrap_or_default().trim().trim_end_matches(".local").to_string();
    let name = ask("\nName of this computer on your phone", &own(|c| &c.name).unwrap_or(host))?;
    // Strata needs no server. A build for a group of people who have a relay can carry it.
    let relay = own(|c| &c.relay).or(option_env!("STRATA_RELAY").map(str::to_string)).unwrap_or_default();
    let relay_token = own(|c| &c.relay_token).or(option_env!("STRATA_RELAY_TOKEN").map(str::to_string)).unwrap_or_default();

    let programs = conversations::available();
    let mut chosen = Vec::new();
    let mut since = old.as_ref().map_or(0, |c| c.conversations_since);
    if !programs.is_empty() {
        println!("\nStrata can add your conversations with coding agents to the timeline. Their text goes to ChatGPT to be summarized, without passwords and keys.");
        for (id, name) in &programs {
            let usual = if old.as_ref().is_none_or(|c| c.reads(id)) { "yes" } else { "no" };
            if ask(&format!("Read {name}?"), usual)?.to_lowercase().starts_with('y') {
                chosen.push(id.to_string());
            }
        }
        if !chosen.is_empty() && since == 0 {
            let days = ask("How many days back? A number, or \"all\"", "30")?;
            since = days.parse::<i64>().map_or(1, |d| now() - d * 86400);
        }
    }
    let config = Config {
        name, relay, relay_token, screen: old.as_ref().map_or(cfg!(target_os = "macos"), |c| c.screen),
        hide_apps: old.map_or_else(|| config::HIDE_APPS.iter().map(|s| s.to_string()).collect(), |c| c.hide_apps),
        conversations: chosen, conversations_since: since,
    };
    config.save()?;
    link::key()?;

    let program = install()?;
    for _ in 0..50 {
        if running() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    if !running() {
        bail!("Strata was installed but did not start. Run: strata run");
    }
    println!("\nStrata is running and starts by itself when you log in.");
    if config.screen {
        allow_screen(&program).await?;
    }
    let store = Store::open()?;
    if store.phones()?.is_empty() {
        println!();
        link::pair(&store, &config).await?;
    }
    println!("\nAll set. See how it is doing at any time with: strata status");
    if !std::env::var("PATH").unwrap_or_default().split(':').any(|p| Path::new(p) == home().join(".local/bin")) {
        println!("Your terminal does not look in ~/.local/bin yet, so use ~/.local/bin/strata, or add that folder to your PATH.");
    }
    Ok(())
}

/// Opens the right page of System Settings and waits for the switch.
async fn allow_screen(program: &Path) -> Result<()> {
    let store = Store::open()?;
    let waiting = |s: &Store| anyhow::Ok(s.note("trouble screen")?.is_some_and(|t| t.contains("may not record")));
    tokio::time::sleep(Duration::from_secs(2)).await;
    if !waiting(&store)? {
        return Ok(());
    }
    println!("\nOne switch is left: turn on Strata in the list that opens (Screen & System Audio Recording).");
    println!("If Strata is not in the list, press + and choose {}.", program.display());
    open_page("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture");
    let end = now() + 600;
    while now() < end {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if !waiting(&store)? {
            return Ok(println!("Thank you, Strata can see the screen now."));
        }
    }
    println!("Still not allowed. You can turn it on later; Strata notices by itself.");
    Ok(())
}

fn copy_program(me: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to.parent().context("no folder")?)?;
    if to.canonicalize().is_ok_and(|t| t == me) {
        return Ok(());
    }
    // Replacing the file in one step also works while the old one is running.
    let new = to.with_extension("new");
    fs::copy(me, &new)?;
    Ok(fs::rename(new, to)?)
}

// ---- Linux: a systemd service of this user ----

#[cfg(not(target_os = "macos"))]
fn unit() -> PathBuf {
    home().join(".config/systemd/user/strata.service")
}

#[cfg(not(target_os = "macos"))]
fn install() -> Result<PathBuf> {
    let program = home().join(".local/bin/strata");
    copy_program(&std::env::current_exe()?.canonicalize()?, &program)?;
    fs::create_dir_all(unit().parent().context("no folder")?)?;
    fs::write(unit(), "\
[Unit]
Description=Strata timeline

[Service]
ExecStart=%h/.local/bin/strata run
Restart=always
RestartSec=2

[Install]
WantedBy=default.target
")?;
    run("systemctl", &["--user", "daemon-reload"])?;
    run("systemctl", &["--user", "enable", "strata"])?;
    run("systemctl", &["--user", "restart", "strata"])?;
    Ok(program)
}

#[cfg(not(target_os = "macos"))]
fn remove() -> Result<()> {
    let _ = run("systemctl", &["--user", "disable", "--now", "strata"]);
    let _ = fs::remove_file(unit());
    let _ = fs::remove_file(home().join(".local/bin/strata"));
    run("systemctl", &["--user", "daemon-reload"]).map(drop)
}

// ---- Mac: a small app without a window, started at login ----
//
// macOS gives the screen permission to an app with a steady signature. So the program lives in an app, signed on this
// Mac with a certificate that stays the same, and the permission survives updates.

#[cfg(target_os = "macos")]
fn app() -> PathBuf {
    home().join("Applications/Strata.app")
}

#[cfg(target_os = "macos")]
fn agent() -> PathBuf {
    home().join(format!("Library/LaunchAgents/{ID}.plist"))
}

#[cfg(target_os = "macos")]
fn domain() -> Result<String> {
    Ok(format!("gui/{}", run("/usr/bin/id", &["-u"])?.trim()))
}

#[cfg(target_os = "macos")]
fn plist(rows: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n{rows}\n</dict></plist>\n")
}

#[cfg(target_os = "macos")]
fn install() -> Result<PathBuf> {
    let me = std::env::current_exe()?.canonicalize()?;
    let program = app().join("Contents/MacOS/strata");
    copy_program(&me, &program)?;
    fs::write(app().join("Contents/Info.plist"), plist(&format!("\
<key>CFBundleIdentifier</key><string>{ID}</string>
<key>CFBundleName</key><string>Strata</string>
<key>CFBundleExecutable</key><string>strata</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>{}</string>
<key>LSUIElement</key><true/>
<key>NSScreenCaptureUsageDescription</key><string>Strata turns what you work on into timeline entries. Pictures are never saved.</string>", env!("CARGO_PKG_VERSION"))))?;
    if let Ok(me) = me.with_file_name("strata-phone").canonicalize() {
        install_window(&me)?;
    }
    sign(&app())?;
    let command = home().join(".local/bin/strata");
    fs::create_dir_all(command.parent().context("no folder")?)?;
    let _ = fs::remove_file(&command);
    std::os::unix::fs::symlink(&program, &command)?;

    fs::create_dir_all(agent().parent().context("no folder")?)?;
    let log = config::dir().join("log");
    fs::write(agent(), plist(&format!("\
<key>Label</key><string>{ID}</string>
<key>ProgramArguments</key><array><string>{}</string><string>run</string></array>
<key>AssociatedBundleIdentifiers</key><string>{ID}</string>
<key>RunAtLoad</key><true/>
<key>KeepAlive</key><true/>
<key>ThrottleInterval</key><integer>5</integer>
<key>LimitLoadToSessionType</key><string>Aqua</string>
<key>StandardOutPath</key><string>{log}</string>
<key>StandardErrorPath</key><string>{log}</string>", program.display(), log = log.display())))?;
    let _ = run("/bin/launchctl", &["bootout", &format!("{}/{ID}", domain()?)]);
    let agent = agent().display().to_string();
    // The old copy may need a moment to leave.
    for _ in 0..20 {
        if run("/bin/launchctl", &["bootstrap", &domain()?, &agent]).is_ok() {
            return Ok(app());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    run("/bin/launchctl", &["bootstrap", &domain()?, &agent]).map(|_| app())
}

/// The app that shows the timeline. It lies inside the one that records, so there is only one Strata to keep, and macOS still knows that one and what it may do.
#[cfg(target_os = "macos")]
pub fn window() -> PathBuf {
    app().join("Contents/Helpers/Strata.app")
}

#[cfg(target_os = "macos")]
fn install_window(program: &Path) -> Result<()> {
    let inside = window().join("Contents");
    copy_program(program, &inside.join("MacOS/strata-window"))?;
    fs::create_dir_all(inside.join("Resources"))?;
    fs::write(inside.join("Resources/strata.icns"), include_bytes!("../icon/strata.icns"))?;
    fs::write(inside.join("Info.plist"), plist(&format!("\
<key>CFBundleIdentifier</key><string>{ID}.window</string>
<key>CFBundleName</key><string>Strata</string>
<key>CFBundleExecutable</key><string>strata-window</string>
<key>CFBundleIconFile</key><string>strata</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>{}</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSCameraUsageDescription</key><string>Strata reads the code on another computer with the camera.</string>
<key>NSLocalNetworkUsageDescription</key><string>Strata connects to your other computers directly when they are on the same network.</string>", env!("CARGO_PKG_VERSION"))))?;
    sign(&window())
}

/// Signs the app with a certificate made once on this Mac. It lives in its own keychain, which no other program uses.
#[cfg(target_os = "macos")]
fn sign(app: &Path) -> Result<()> {
    const NAME: &str = "Strata on this Mac";
    let folder = config::dir().join("signing");
    let path = |name: &str| folder.join(name).display().to_string();
    let (keychain, word) = (path("strata.keychain-db"), path("password"));
    if !folder.join("password").exists() {
        fs::create_dir_all(&folder)?;
        let password: String = rand::random::<[u8; 16]>().iter().map(|b| format!("{b:02x}")).collect();
        let (config, key, certificate, both) = (path("config"), path("key.pem"), path("cert.pem"), path("both.p12"));
        fs::write(&config, format!("\
[req]\ndistinguished_name=name\nx509_extensions=use\nprompt=no\n[name]\nCN={NAME}\n[use]\nbasicConstraints=critical,CA:false\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=critical,codeSigning\n"))?;
        let openssl = "/usr/bin/openssl";
        run(openssl, &["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "7300", "-keyout", &key, "-out", &certificate, "-config", &config])?;
        run(openssl, &["pkcs12", "-export", "-inkey", &key, "-in", &certificate, "-out", &both, "-passout", &format!("pass:{password}")])?;
        let _ = fs::remove_file(&keychain);
        let security = "/usr/bin/security";
        run(security, &["create-keychain", "-p", &password, &keychain])?;
        run(security, &["set-keychain-settings", &keychain])?;
        run(security, &["unlock-keychain", "-p", &password, &keychain])?;
        run(security, &["import", &both, "-k", &keychain, "-P", &password, "-T", "/usr/bin/codesign"])?;
        run(security, &["set-key-partition-list", "-S", "apple-tool:,apple:", "-s", "-k", &password, &keychain])?;
        for file in [&config, &key, &certificate, &both] {
            fs::remove_file(file)?;
        }
        config::write_private(Path::new(&word), password.as_bytes())?;
    }
    let password = fs::read_to_string(&word)?;
    run("/usr/bin/security", &["unlock-keychain", "-p", &password, &keychain])?;
    let found = run("/usr/bin/security", &["find-certificate", "-c", NAME, "-Z", &keychain])?;
    let print = found.lines().find_map(|l| l.strip_prefix("SHA-1 hash: ")).context("the signing certificate is gone")?;
    run("/usr/bin/codesign", &["-f", "-s", print.trim(), "--keychain", &keychain, &app.display().to_string()]).map(drop)
}

#[cfg(target_os = "macos")]
fn remove() -> Result<()> {
    let _ = run("/bin/launchctl", &["bootout", &format!("{}/{ID}", domain()?)]);
    let _ = fs::remove_file(agent());
    let _ = fs::remove_file(home().join(".local/bin/strata"));
    let _ = fs::remove_dir_all(app());
    Ok(())
}

pub fn uninstall() -> Result<()> {
    remove()?;
    println!("Strata is removed. Your timeline and memory files are still in ~/.strata; delete that folder if you do not want them.");
    if chatgpt::signed_in() {
        println!("You are still signed in to ChatGPT there. Strata also appears in ChatGPT's settings, where you can remove it.");
    }
    Ok(())
}

pub fn status() -> Result<()> {
    let (config, store) = (Config::load()?, Store::open()?);
    let yes = |b: bool| if b { "yes" } else { "no" };
    let ago = |t: i64| match (now() - t) / 60 { 0..=1 => "now".to_string(), m @ 2..=119 => format!("{m} minutes ago"), m if m < 2880 => format!("{} hours ago", m / 60), m => format!("{} days ago", m / 1440) };
    println!("Running:        {}", yes(running()));
    println!("ChatGPT:        {}", if chatgpt::signed_in() { "signed in" } else { "not signed in" });
    let (questions, day) = (store.questions()?, now() / 86400);
    let sum = |from: i64| questions.iter().filter(|q| q.0 >= from).fold((0, 0), |all, q| (all.0 + q.1, all.1 + q.2));
    let (today, week) = (sum(day), sum(day - 6));
    println!("Asked ChatGPT:  {} times today ({} thousand tokens), {} times in seven days ({} thousand)", today.0, today.1 / 1000, week.0, week.1 / 1000);
    println!("Screen:         {}", if !config.screen { "off" } else if store.paused() { "paused" } else { "on" });
    println!("Conversations:  {}", if config.conversations.is_empty() { "none".into() } else { config.conversations.join(", ") });
    let today = store.between(now() - 86400, now() + 60)?.len();
    let waiting = store.waiting(0, i64::MAX)?;
    println!("Timeline:       {today} entries in the last 24 hours{}", if waiting > 0 { format!(", {waiting} stretches of conversation still to read") } else { String::new() });
    for phone in store.phones()? {
        println!("Phone:          {}, last here {}", phone.name, ago(phone.seen));
    }
    for trouble in store.troubles()? {
        println!("Needs a look:   {trouble}");
    }
    Ok(())
}
