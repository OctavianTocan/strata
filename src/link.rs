//! The private link to the phone. Phones call; this side answers only phones that were paired.
//!
//! The phone opens one stream and sends one line: `{"have": <last seq it has>, "name": "...", "code": "<only when pairing>"}`.
//! With `"work"` and `"projects"` it passes on what is going on at the person's other computers, and with `"words"` what the
//! person wants Luna to know about how to write. `"wanted"` has the projects they asked for. It only does so when the status
//! had `words` in it.
//! This side then sends lines for as long as the phone stays: `{"status": {...}}`, `{"entry": {...}}`, `{"work": {...}}` and
//! `{"project": {...}}`.
use crate::{book::{Book, Page, secret}, config::{self, Config}, model, store::{Store, now}};
use anyhow::{Context, Result, bail};
use iroh::{Endpoint, RelayMap, RelayMode, RelayUrl, SecretKey, endpoint::{Incoming, SendStream, presets}};
use iroh_relay::{RelayConfig, RelayQuicConfig};
use serde_json::{Value, json};
use std::{collections::HashMap, net::{IpAddr, SocketAddr}, num::NonZeroU16, sync::Arc, time::{Duration, Instant}};

const PROTOCOL: &[u8] = b"strata/1";
const PAIRING_SECONDS: i64 = 600;

/// This computer's identity. The phone recognises the computer by its public half. Setup calls this first, so the
/// program and setup never make a key at the same time.
pub fn key() -> Result<SecretKey> {
    let path = config::dir().join("key");
    if let Ok(bytes) = std::fs::read(&path) {
        let bytes: [u8; 32] = bytes.try_into().ok().context("~/.strata/key is damaged")?;
        return Ok(SecretKey::from_bytes(&bytes));
    }
    let key = SecretKey::from_bytes(&rand::random());
    config::write_private(&path, &key.to_bytes())?;
    Ok(key)
}

pub async fn serve(store: Arc<Store>, config: Arc<Config>) -> Result<()> {
    let relay = if config.relay.is_empty() {
        RelayMode::Disabled
    } else {
        let url: RelayUrl = config.relay.parse().context("the relay address in ~/.strata/config.json is not valid")?;
        RelayMode::Custom(RelayMap::from(RelayConfig::new(url, Some(RelayQuicConfig::new(7842))).with_auth_token(config.relay_token.clone())))
    };
    let key = key()?;
    let endpoint = || Endpoint::builder(presets::Minimal).relay_mode(relay.clone()).secret_key(key.clone()).alpns(vec![PROTOCOL.to_vec()]);
    // Always the same port, so that an address the phone remembers stays right.
    let port = 20_000 + u16::from_be_bytes([key.public().as_bytes()[0], key.public().as_bytes()[1]]) % 40_000;
    let usual = endpoint().clear_ip_transports().bind_addr(format!("0.0.0.0:{port}"))?.bind_addr(format!("[::]:{port}"))?.bind().await;
    let endpoint = match usual {
        Ok(endpoint) => endpoint,
        Err(_) => endpoint().bind().await?,
    };
    tokio::spawn(reach(endpoint.clone(), key, store.clone(), config.clone()));
    while let Some(incoming) = endpoint.accept().await {
        let (store, config) = (store.clone(), config.clone());
        tokio::spawn(async move { talk(incoming, &store, &config).await });
    }
    bail!("the phone link stopped")
}

async fn talk(incoming: Incoming, store: &Arc<Store>, config: &Config) {
    if let Err(e) = answer(incoming, store, config).await {
        eprintln!("phone: {e:#}");
    }
}

/// Calls a phone that looks for this computer. Nobody answers this call. It opens our router for the one that the phone makes next.
async fn meet(line: Endpoint, phone: iroh::EndpointAddr, store: Arc<Store>, config: Arc<Config>) {
    let call = async {
        _ = tokio::time::timeout(Duration::from_secs(20), line.connect(phone, PROTOCOL)).await;
        tokio::time::sleep(Duration::from_secs(40)).await;
    };
    tokio::select! {
        Some(incoming) = line.accept() => talk(incoming, &store, &config).await,
        () = call => {}
    }
    line.close().await;
}

/// Keeps this computer findable for its phones, wherever they are, and calls a phone back that looks for it.
async fn reach(endpoint: Endpoint, key: SecretKey, store: Arc<Store>, config: Arc<Config>) {
    let port = endpoint.bound_sockets().iter().find(|at| at.is_ipv4()).map_or(0, SocketAddr::port);
    // Some routers open a way in when they are asked.
    let router = portmapper::Client::new(portmapper::Config::default());
    if let Some(port) = NonZeroU16::new(port) {
        router.update_local_port(port);
        router.procure_mapping();
    }
    let opened = router.watch_external_address();
    let mut book: Option<Book> = None;
    let mut opened_at = Instant::now();
    let mut shown = None;
    let mut written: HashMap<[u8; 32], (i64, Vec<SocketAddr>)> = HashMap::new();
    let mut seen: HashMap<[u8; 32], i64> = HashMap::new();
    loop {
        let mut at: Vec<SocketAddr> = endpoint.addr().ip_addrs().copied().filter(|at| !inside(at)).collect();
        at.extend(opened.borrow().map(SocketAddr::from));
        if let Some(outside) = match &book { Some(book) => Book::outside(book).await, None => None } {
            at.push((*outside.ip(), port).into());
        }
        at.sort_by_key(|at| (at.is_ipv6(), *at));
        at.dedup();
        _ = store.set_note("at", &json!(at).to_string());

        // Late replies make this library wait longer and longer, and it never recovers. So it starts afresh every few minutes,
        // and right away when a code comes on the screen.
        let code = store.note("pairing").ok().flatten();
        if book.is_none() || opened_at.elapsed() > Duration::from_secs(300) || (code.is_some() && code != shown) {
            let keepers = match &book { Some(book) => book.keepers().await, None => Vec::new() };
            if let Ok(fresh) = Book::open(&keepers).await {
                (book, opened_at) = (Some(fresh), Instant::now());
            }
        }
        shown = code;
        if let Some(book) = &book {
            let ids = store.phone_ids().unwrap_or_default();
            let mut phones: Vec<([u8; 32], Vec<u8>)> =
                ids.iter().filter_map(|id| id.parse().ok()).map(|id| (secret(&key, &id), id.as_bytes().to_vec())).collect();
            // While a code is on the screen, whoever scanned it knows the code and nothing else.
            if let Some(note) = &shown {
                phones.push((crate::book::code(note.split(' ').next().unwrap_or_default()), b"phone".to_vec()));
            }
            futures_util::future::join_all(phones.iter().map(async |(secret, phone)| {
                let mine = if phone == b"phone" { b"computer".to_vec() } else { key.public().as_bytes().to_vec() };
                let last = seen.get(secret).copied();
                let found = book.read(&Page::new(secret, phone)).await;
                let mut here = at.clone();
                let mut looks = None;
                if let Some(found) = found.filter(|found| found.when > last.unwrap_or(now() - 120))
                    && let Ok((line, own, _)) = crate::book::line(key.clone(), PROTOCOL, &book.keepers().await).await
                {
                    here.splice(0..0, own.into_iter().filter(|at| !inside(at)));
                    looks = Some(found.when);
                    tokio::spawn(meet(line, found.at, store.clone(), config.clone()));
                }
                // An answer tells the phone that it is its turn.
                let due = looks.is_some() || written.get(secret).is_none_or(|(when, what)| *when < now() - 3600 || *what != at);
                let answers = looks.or(last).unwrap_or(0);
                let wrote = due && book.write(&Page::new(secret, &mine), key.public(), &here, answers).await.is_ok();
                (*secret, wrote, looks)
            }))
            .await
            .into_iter()
            .for_each(|(secret, wrote, looks)| {
                if wrote {
                    written.insert(secret, (now(), at.clone()));
                }
                // Without an answer the phone would wait, so an unwritten one is tried again.
                if let Some(when) = looks.filter(|_| wrote) {
                    seen.insert(secret, when);
                }
            });
        }
        for second in 0..15 {
            tokio::time::sleep(Duration::from_secs(1)).await;
            // Someone is waiting in front of the screen.
            if second > 2 && matches!(store.note("pairing"), Ok(Some(_))) {
                break;
            }
        }
    }
}

/// An address that only containers and virtual machines on this computer can use.
fn inside(at: &SocketAddr) -> bool {
    match at.ip() {
        IpAddr::V4(ip) => ip.is_loopback() || ip.is_private() && ip.octets()[3] == 1,
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unicast_link_local(),
    }
}

async fn answer(incoming: Incoming, store: &Arc<Store>, config: &Config) -> Result<()> {
    let connection = tokio::time::timeout(Duration::from_secs(15), incoming).await??;
    let (mut send, mut recv) = tokio::time::timeout(Duration::from_secs(15), connection.accept_bi()).await??;
    let hello = tokio::time::timeout(Duration::from_secs(15), recv.read_to_end(100_000)).await??;
    let hello: Value = serde_json::from_slice(&hello)?;
    let phone = connection.remote_id().to_string();
    if let Some(code) = hello["code"].as_str()
        && use_code(store, code)?
    {
        let name = hello["name"].as_str().unwrap_or("Phone").chars().filter(|c| !c.is_control()).take(60).collect::<String>();
        store.add_phone(&phone, &name)?;
        store.set_note("paired", &name)?;
        println!("paired with {name}");
    }
    if !store.phone_seen(&phone)? {
        connection.close(1u32.into(), b"not paired");
        return Ok(());
    }

    for (key, note) in [("work", "others"), ("projects", "elsewhere")] {
        if hello[key].as_array().is_some_and(|w| !w.is_empty()) {
            store.set_note(note, &hello[key].to_string())?;
        }
    }
    for p in hello["wanted"].as_array().into_iter().flatten() {
        store.ask_for(&model::text(p, "id"), &model::text(p, "about"))?;
    }
    if hello["words"]["at"].as_i64() > model::words(store)?["at"].as_i64() {
        store.set_note("words", &hello["words"].to_string())?;
    }

    let mut have = hello["have"].as_i64().unwrap_or(0);
    let mut changes = store.changes();
    let mut told = String::new();
    loop {
        changes.borrow_and_update();
        let status = status(store, config)?;
        if status != told {
            send.write_all(format!("{status}\n").as_bytes()).await?;
            told = status;
        }
        loop {
            let changes = store.after(have)?;
            let Some(last) = changes.last() else { break };
            have = last.0;
            let lines: String = changes.iter().map(|(_, line)| format!("{line}\n")).collect();
            send.write_all(lines.as_bytes()).await?;
        }
        tokio::select! {
            changed = changes.changed() => changed?,
            asked = connection.accept_bi() => {
                let (mut send, mut recv) = asked?;
                let question = tokio::time::timeout(Duration::from_secs(15), recv.read_to_end(1_000_000)).await??;
                let question: Value = serde_json::from_slice(&question)?;
                if let Some(conversation) = question["list"].as_str() {
                    tokio::spawn(listed(store.clone(), conversation.to_string(), send));
                    continue;
                }
                let said = tokio::task::block_in_place(|| crate::chat::answer(store, &question));
                let said = said.unwrap_or_else(|e| json!({"error": format!("{e:#}")}));
                send.write_all(said.to_string().as_bytes()).await?;
                send.finish()?;
            }
            _ = connection.closed() => return Ok(()),
            // `strata forget` runs in another process, so look again now and then.
            _ = tokio::time::sleep(Duration::from_secs(30)) => {}
        }
        if !store.phone_seen(&phone)? {
            connection.close(1u32.into(), b"not paired");
            return Ok(());
        }
    }
}

/// Has the tasks of a conversation read, and says so when the phone has them or it takes too long.
async fn listed(store: Arc<Store>, conversation: String, mut send: SendStream) -> Result<()> {
    let mut changes = store.changes();
    store.wish(&conversation)?;
    let ready = async {
        while !store.listed(&conversation)? {
            changes.changed().await?;
        }
        anyhow::Ok(())
    };
    let ready = tokio::time::timeout(Duration::from_secs(90), ready).await.is_ok();
    send.write_all(json!({"listed": ready}).to_string().as_bytes()).await?;
    Ok(send.finish()?)
}

/// What the phone shows about this computer besides its entries.
fn status(store: &Store, config: &Config) -> Result<String> {
    let next: Value = store.note("next")?.and_then(|n| serde_json::from_str(&n).ok()).unwrap_or(json!([]));
    let at: Value = store.note("at")?.and_then(|n| serde_json::from_str(&n).ok()).unwrap_or(json!([]));
    Ok(json!({"status": {"name": config.name, "at": at, "next": next, "trouble": store.troubles()?, "words": model::words(store)?, "chats": true, "tasks": true}}).to_string())
}

/// True when this is the code on the screen right now. A code works once, and a wrong guess ends it too.
fn use_code(store: &Store, code: &str) -> Result<bool> {
    let Some(note) = store.take_note("pairing")? else { return Ok(false) };
    let (expected, made) = note.split_once(' ').context("bad pairing note")?;
    Ok(expected == code && now() < made.parse::<i64>()? + PAIRING_SECONDS)
}

/// Shows a code for the phone and waits until a phone has used it.
pub async fn pair(store: &Store, config: &Config) -> Result<()> {
    if !crate::setup::running() {
        bail!("Strata is not running on this computer. Run: strata setup");
    }
    let code: String = rand::random::<[u8; 16]>().iter().map(|b| format!("{b:02x}")).collect();
    for _ in 0..50 {
        if store.note("at")?.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let at: Vec<String> = store.note("at")?.and_then(|n| serde_json::from_str(&n).ok()).unwrap_or_default();
    let mut address = url::Url::parse_with_params("strata://pair", &[
        ("id", key()?.public().to_string().as_str()), ("code", &code), ("name", &config.name), ("at", &at[..at.len().min(6)].join(",")),
    ])?;
    if !config.relay.is_empty() {
        address.query_pairs_mut().append_pair("relay", &config.relay).append_pair("token", &config.relay_token);
    }
    store.take_note("paired")?;
    store.set_note("pairing", &format!("{code} {}", now()))?;
    let picture = qrcode::QrCode::with_error_correction_level(address.as_str(), qrcode::EcLevel::L).map_err(|e| anyhow::anyhow!("{e}"))?;
    use qrcode::render::unicode::Dense1x2;
    println!("{}", picture.render::<Dense1x2>().dark_color(Dense1x2::Light).light_color(Dense1x2::Dark).build());
    println!("Open Strata on your phone and scan this code. It works once, for ten minutes.");
    if config.relay.is_empty() {
        println!("On another computer, paste this address into Strata: {address}");
    } else {
        let mut page = url::Url::parse(&config.relay)?.join("/app/")?;
        page.set_fragment(address.query());
        println!("On another computer, open this address in a browser or paste it into Strata: {page}");
    }
    let started = now();
    while now() < started + PAIRING_SECONDS {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if store.note("pairing")?.is_none() {
            // The code was used. Pairing is stored right after, so give it a moment.
            for _ in 0..20 {
                if let Some(phone) = store.take_note("paired")? {
                    return Ok(println!("Paired with {phone}."));
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            bail!("a device tried a wrong code, so this one no longer works. Run: strata pair");
        }
    }
    store.take_note("pairing")?;
    bail!("the code ran out. Run: strata pair")
}
