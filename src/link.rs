//! The private link to the phone. Phones call; this side answers only phones that were paired.
//!
//! The phone opens one stream and sends one line: `{"have": <last seq it has>, "name": "...", "code": "<only when pairing>"}`.
//! With `"work"` and `"projects"` it passes on what is going on at the person's other computers, and with `"words"` what the
//! person wants Luna to know about how to write. `"wanted"` has the projects they asked for. It only does so when the status
//! had `words` in it.
//! This side then sends lines for as long as the phone stays: `{"status": {...}}`, `{"entry": {...}}`, `{"work": {...}}` and
//! `{"project": {...}}`.
use crate::{config::{self, Config}, model, store::{Store, now}};
use anyhow::{Context, Result, bail};
use iroh::{Endpoint, RelayMap, RelayMode, RelayUrl, SecretKey, endpoint::{Incoming, SendStream, presets}};
use iroh_relay::{RelayConfig, RelayQuicConfig};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};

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
    let url: RelayUrl = config.relay.parse().context("the relay address in ~/.strata/config.json is not valid")?;
    let relay = RelayConfig::new(url, Some(RelayQuicConfig::new(7842))).with_auth_token(config.relay_token.clone());
    let endpoint = Endpoint::builder(presets::Minimal)
        .relay_mode(RelayMode::Custom(RelayMap::from(relay)))
        .secret_key(key()?)
        .alpns(vec![PROTOCOL.to_vec()])
        .bind()
        .await?;
    while let Some(incoming) = endpoint.accept().await {
        let (store, config) = (store.clone(), config.clone());
        tokio::spawn(async move {
            if let Err(e) = answer(incoming, &store, &config).await {
                eprintln!("phone: {e:#}");
            }
        });
    }
    bail!("the phone link stopped")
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
    Ok(json!({"status": {"name": config.name, "next": next, "trouble": store.troubles()?, "words": model::words(store)?, "chats": true, "tasks": true}}).to_string())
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
    let address = url::Url::parse_with_params("strata://pair", &[
        ("id", key()?.public().to_string().as_str()), ("relay", &config.relay), ("token", &config.relay_token),
        ("code", &code), ("name", &config.name),
    ])?;
    store.take_note("paired")?;
    store.set_note("pairing", &format!("{code} {}", now()))?;
    let picture = qrcode::QrCode::with_error_correction_level(address.as_str(), qrcode::EcLevel::L).map_err(|e| anyhow::anyhow!("{e}"))?;
    use qrcode::render::unicode::Dense1x2;
    println!("{}", picture.render::<Dense1x2>().dark_color(Dense1x2::Light).light_color(Dense1x2::Dark).build());
    let mut page = url::Url::parse(&config.relay)?.join("/app/")?;
    page.set_fragment(address.query());
    println!("Open Strata on your phone and scan this code. It works once, for ten minutes.");
    println!("Or open Strata in a browser with this address: {page}");
    let started = now();
    while now() < started + PAIRING_SECONDS {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if store.note("pairing")?.is_none() {
            // The code was used. Pairing is stored right after, so give it a moment.
            tokio::time::sleep(Duration::from_secs(1)).await;
            return match store.take_note("paired")? {
                Some(phone) => Ok(println!("Paired with {phone}.")),
                None => bail!("a device tried a wrong code, so this one no longer works. Run: strata pair"),
            };
        }
    }
    store.take_note("pairing")?;
    bail!("the code ran out. Run: strata pair")
}
