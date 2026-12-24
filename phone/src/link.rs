//! The lines to the computers: from device to device, with our own relay for when they can't see each other.

use crate::store::{Host, Line, Store, Wanted, Wish};
use anyhow::{Context as _, Result, bail};
use iroh::{
    Endpoint, EndpointAddr, RelayMode, SecretKey,
    endpoint::{Connection, presets},
};
use iroh_relay::{RelayConfig, RelayMap, RelayQuicConfig};
use n0_future::{task::JoinSet, time::{sleep, timeout}};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    slice,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};
use tokio::sync::{Notify, watch};

const PROTOCOL: &[u8] = b"strata/1";

const fn seconds(count: u64) -> Duration {
    Duration::from_secs(count)
}

/// What the code on a computer's screen says.
pub struct Invite {
    pub host: Host,
    pub code: String,
}

impl Invite {
    /// Reads the code, or the web address below it, which says the same behind its `#`.
    pub fn read(link: &str) -> Option<Self> {
        let link = url::Url::parse(link.trim()).ok()?;
        let said = if link.scheme() == "strata" && link.host_str() == Some("pair") { link.query() } else { link.fragment() }?;
        let mut said: HashMap<String, String> = url::form_urlencoded::parse(said.as_bytes()).into_owned().collect();
        said.retain(|_, value| !value.is_empty());
        let host = Host {
            id: said.remove("id")?,
            relay: said.remove("relay").filter(|relay| relay.starts_with("https://"))?,
            token: said.remove("token").unwrap_or_default(),
            name: said.remove("name").unwrap_or("Computer".into()),
            ..Host::default()
        };
        Some(Self { host, code: said.remove("code")? })
    }
}

/// Which computers answer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lines {
    pub connected: HashSet<String>,
    /// Computers whose chats can be opened from here.
    pub chats: HashSet<String>,
    /// Computers that can list what was asked for in a chat.
    pub tasks: HashSet<String>,
    /// Computers that no longer know this phone.
    pub refused: HashSet<String>,
}

pub struct Link {
    store: Arc<Store>,
    /// What the computers call this phone.
    name: String,
    pub lines: watch::Sender<Lines>,
    open: Mutex<HashMap<String, Connection>>,
    /// The app is on the screen.
    on: watch::Sender<bool>,
    pairing: watch::Sender<bool>,
    moved: Notify,
    halted: Notify,
    /// Only one endpoint at a time: two with the same key would push each other off the relay.
    seat: tokio::sync::Mutex<()>,
}

/// Which lines to hold, and what must be said on them right away.
type Told = Vec<(String, String, Option<(Option<Wish>, Vec<Wanted>)>)>;

impl Link {
    pub fn new(store: Arc<Store>, name: String) -> Arc<Self> {
        Arc::new(Self {
            store,
            name,
            lines: watch::Sender::default(),
            open: Mutex::default(),
            on: watch::Sender::new(false),
            pairing: watch::Sender::new(false),
            moved: Notify::new(),
            halted: Notify::new(),
            seat: tokio::sync::Mutex::new(()),
        })
    }

    /// Whether the app is on the screen.
    pub fn show(&self, on: bool) {
        self.on.send_if_modified(|was| std::mem::replace(was, on) != on);
    }

    /// The phone changed from one network to another.
    pub fn network(&self) {
        self.moved.notify_waiters();
    }

    /// Ends what [`Link::sync`] is doing.
    pub fn halt(&self) {
        self.halted.notify_waiters();
    }

    fn open(&self) -> MutexGuard<'_, HashMap<String, Connection>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn endpoint(&self, hosts: &[Host]) -> Result<Endpoint> {
        let relay = |host: &Host| -> Result<RelayConfig> {
            let relay = RelayConfig::new(host.relay.parse()?, Some(RelayQuicConfig::new(7842)));
            Ok(if host.token.is_empty() { relay } else { relay.with_auth_token(&*host.token) })
        };
        let relays = hosts.iter().map(relay).collect::<Result<RelayMap>>()?;
        let key = SecretKey::from_bytes(&self.store.key()?);
        Ok(Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Custom(relays)).secret_key(key).bind().await?)
    }

    fn told(&self, hosts: &[Host]) -> Result<Told> {
        let news = (self.store.wish()?, self.store.wanted()?);
        Ok(hosts.iter().map(|host| (host.id.clone(), host.relay.clone(), host.wish.as_ref().map(|_| news.clone()))).collect())
    }

    /// Holds a line to every computer while the app is on the screen. Never ends.
    pub async fn live(self: Arc<Self>) {
        let (mut on, mut pairing, mut changes) = (self.on.subscribe(), self.pairing.subscribe(), self.store.changes.subscribe());
        loop {
            changes.borrow_and_update();
            let hosts = self.store.hosts().unwrap_or_default();
            if !*on.borrow_and_update() || *pairing.borrow_and_update() || hosts.is_empty() {
                tokio::select! { _ = on.changed() => {} _ = pairing.changed() => {} _ = changes.changed() => {} }
                continue;
            }
            let seat = self.seat.lock().await;
            let (endpoint, told) = match (self.endpoint(&hosts).await, self.told(&hosts)) {
                (Ok(endpoint), Ok(told)) => (endpoint, told),
                (Err(error), _) | (_, Err(error)) => {
                    log::warn!("no line: {error:#}");
                    drop(seat);
                    sleep(seconds(2)).await;
                    continue;
                }
            };
            let mut all = JoinSet::new();
            for host in hosts {
                all.spawn(self.clone().hold(endpoint.clone(), host));
            }
            loop {
                tokio::select! {
                    _ = on.changed() => break,
                    _ = pairing.changed() => break,
                    _ = self.moved.notified() => break,
                    _ = changes.changed() => if self.store.hosts().and_then(|hosts| self.told(&hosts)).ok() != Some(told.clone()) { break },
                }
            }
            all.shutdown().await;
            for id in std::mem::take(&mut *self.open()).keys() {
                _ = self.store.seen(id);
            }
            _ = timeout(seconds(2), endpoint.close()).await;
            self.lines.send_modify(|lines| lines.connected.clear());
        }
    }

    /// Holds the line to one computer, and opens it again whenever it breaks.
    async fn hold(self: Arc<Self>, endpoint: Endpoint, host: Host) {
        let mut pause = 1;
        loop {
            let end = self.talk(&endpoint, &host, None, None).await;
            if self.open().remove(&host.id).is_some() {
                pause = 1;
                _ = self.store.seen(&host.id);
            }
            let refused = end.is_err_and(|error| refused(&error));
            self.lines.send_modify(|lines| {
                lines.connected.remove(&host.id);
                if refused {
                    lines.refused.insert(host.id.clone());
                }
            });
            sleep(seconds(if refused { 60 } else { pause })).await;
            pause = (pause * 2).min(60);
        }
    }

    /// Opens a line to a computer and saves what it says: until it has been quiet for a while, or for as long as the line holds.
    /// With a code, it only asks the computer to know this phone. True when the computer said anything.
    async fn talk(&self, endpoint: &Endpoint, host: &Host, code: Option<&str>, quiet: Option<Duration>) -> Result<bool> {
        let address = EndpointAddr::new(host.id.parse()?).with_relay_url(host.relay.parse()?);
        let line = timeout(seconds(20), endpoint.connect(address, PROTOCOL)).await.context("no answer")??;
        let (mut send, mut receive) = line.open_bi().await?;
        let mut hello = if host.wish.is_some() { self.store.news(&host.id)? } else { Default::default() };
        hello.insert("have".into(), self.store.have(&host.id).unwrap_or(0).into());
        hello.insert("name".into(), self.name.clone().into());
        if let Some(code) = code {
            hello.insert("code".into(), code.into());
        }
        send.write_all(&serde_json::to_vec(&hello)?).await?;
        send.finish()?;
        let (mut said, mut part, mut heard) = (Vec::new(), vec![0; 1 << 16], false);
        loop {
            let read = receive.read(&mut part);
            let read = match quiet {
                Some(quiet) => match timeout(quiet, read).await {
                    Ok(read) => read,
                    Err(_) => break,
                },
                None => read.await,
            };
            let Some(count) = read? else { break };
            said.extend_from_slice(&part[..count]);
            let Some(end) = said.iter().rposition(|byte| *byte == b'\n') else { continue };
            if code.is_some() {
                return Ok(true);
            }
            let lines = said[..end].split(|byte| *byte == b'\n').map(serde_json::from_slice).collect::<Result<Vec<Line>, _>>()?;
            said.drain(..=end);
            let (chats, tasks) = (lines.iter().any(Line::chats), lines.iter().any(Line::tasks));
            self.store.take(&host.id, &lines)?;
            if !std::mem::replace(&mut heard, true) {
                self.open().insert(host.id.clone(), line.clone());
                self.lines.send_modify(|lines| {
                    lines.connected.insert(host.id.clone());
                    lines.chats.remove(&host.id);
                    lines.chats.extend(chats.then(|| host.id.clone()));
                    lines.tasks.remove(&host.id);
                    lines.tasks.extend(tasks.then(|| host.id.clone()));
                    lines.refused.remove(&host.id);
                });
            }
        }
        Ok(heard)
    }

    /// Makes a computer and this phone know each other.
    pub async fn pair(&self, invite: &Invite) -> Result<()> {
        self.pairing.send_replace(true);
        let paired = self.greet(invite).await;
        self.pairing.send_replace(false);
        paired
    }

    async fn greet(&self, Invite { host, code }: &Invite) -> Result<()> {
        let _seat = self.seat.lock().await;
        let endpoint = self.endpoint(slice::from_ref(host)).await?;
        let known = self.talk(&endpoint, host, Some(code), Some(seconds(10))).await;
        _ = timeout(seconds(2), endpoint.close()).await;
        if !known? {
            bail!("no answer");
        }
        self.lines.send_modify(|lines| _ = lines.refused.remove(&host.id));
        self.store.add(host)
    }

    /// Fetches once what is new at every computer, for when the app is not on the screen.
    pub async fn sync(self: Arc<Self>) -> Result<()> {
        let mut on = self.on.subscribe();
        let hosts = self.store.hosts()?;
        if *on.borrow_and_update() || hosts.is_empty() {
            return Ok(());
        }
        let _seat = self.seat.lock().await;
        let endpoint = self.endpoint(&hosts).await?;
        let mut all = JoinSet::new();
        for host in hosts {
            let (link, endpoint) = (self.clone(), endpoint.clone());
            all.spawn(async move { link.talk(&endpoint, &host, None, Some(seconds(2))).await });
        }
        tokio::select! {
            _ = async { while all.join_next().await.is_some() {} } => {}
            // The app opened, and fetches everything itself.
            _ = on.changed() => {}
            _ = self.halted.notified() => {}
        }
        all.shutdown().await;
        self.open().clear();
        _ = timeout(seconds(2), endpoint.close()).await;
        self.lines.send_modify(|lines| lines.connected.clear());
        Ok(())
    }

    /// Asks a computer for something that it doesn't send by itself, such as a whole conversation.
    pub async fn ask(&self, host: &str, question: &Value) -> Result<Vec<u8>> {
        let mut lines = self.lines.subscribe();
        let line = async {
            loop {
                if let Some(line) = self.open().get(host) {
                    return line.clone();
                }
                _ = lines.changed().await;
            }
        };
        let line = timeout(seconds(20), line).await.context("not connected")?;
        let (mut send, mut receive) = line.open_bi().await?;
        send.write_all(question.to_string().as_bytes()).await?;
        send.finish()?;
        Ok(timeout(seconds(30), receive.read_to_end(1 << 26)).await.context("no answer")??)
    }
}

/// The computer does not know this phone.
pub fn refused(error: &anyhow::Error) -> bool {
    format!("{error:#}").contains("not paired")
}
