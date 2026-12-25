//! How two devices that know each other meet again without a server of anyone's.
//!
//! Each one writes down where it is, in the address book that BitTorrent programs keep together. Only the other one knows
//! which page to open and can read it. Both then call each other at the same moment, which opens the way through both routers.
//! The computer and the phone share this file.

use anyhow::{Context as _, Result, ensure};
use chacha20poly1305::{KeyInit as _, XChaCha20Poly1305, XNonce, aead::Aead as _};
use futures_util::StreamExt as _;
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMode, SecretKey, endpoint::presets};
use n0_mainline::{Dht, MutableItem, SigningKey};
use std::{
    net::{IpAddr, SocketAddr, SocketAddrV4},
    time::{Duration, SystemTime},
};
use tokio::time::timeout;

/// A page of the book holds 1000 bytes, and more addresses only make a call slower.
const MOST: usize = 16;

/// What two paired devices know and nobody else does: it follows from their keys, so it never has to be sent.
pub fn secret(mine: &SecretKey, theirs: &EndpointId) -> [u8; 32] {
    (mine.as_signing_key().to_scalar() * theirs.as_verifying_key().to_montgomery()).to_bytes()
}

/// The same for two that are only just meeting: one shows a code, the other scanned it.
pub fn code(code: &str) -> [u8; 32] {
    *blake3::hash(code.as_bytes()).as_bytes()
}

/// The page that one of the two writes and the other reads.
pub struct Page {
    place: SigningKey,
    seal: XChaCha20Poly1305,
}

impl Page {
    pub fn new(secret: &[u8; 32], writer: &[u8]) -> Self {
        let key = |what| blake3::derive_key(what, &[secret.as_slice(), writer].concat());
        Self {
            place: SigningKey::from_bytes(&key("strata 2026-12-25 place in the address book")),
            seal: XChaCha20Poly1305::new(&key("strata 2026-12-25 seal of the address book").into()),
        }
    }
}

pub struct Book(Dht);

/// What a page says. The computer looks at the first, the phone at the second.
#[allow(dead_code)]
pub struct Found {
    pub when: i64,
    /// The date of the page that this one answers.
    pub answers: i64,
    /// Where its writer is.
    pub at: EndpointAddr,
}

impl Book {
    /// Whoever kept the book the last time is asked first, so it opens faster and also when the public starting points are silent.
    pub async fn open(keepers: &[String]) -> Result<Self> {
        Self::at(0, keepers).await
    }

    async fn at(port: u16, keepers: &[String]) -> Result<Self> {
        let mut book = Dht::builder();
        book.extra_bootstrap(keepers);
        if port != 0 {
            book.port(port);
        }
        let book = book.build()?;
        let open = timeout(Duration::from_secs(10), book.bootstrapped()).await.context("no internet")??;
        ensure!(open, "no internet");
        Ok(Self(book))
    }

    /// Where others see this device.
    pub async fn outside(&self) -> Option<SocketAddrV4> {
        self.0.info().await.ok()?.public_address()
    }

    /// Others who keep the book, to open it with the next time.
    pub async fn keepers(&self) -> Vec<String> {
        self.0.to_bootstrap().await.unwrap_or_default().into_iter().take(40).collect()
    }

    /// Writes where we are. `answers` is the date of the other's page that this answers. Returns the date of ours.
    pub async fn write(&self, page: &Page, me: EndpointId, at: &[SocketAddr], answers: i64) -> Result<i64> {
        let mut text = [me.as_bytes().as_slice(), &answers.to_be_bytes()].concat();
        for at in at.iter().take(MOST) {
            match at.ip() {
                IpAddr::V4(ip) => text.extend([&[4], ip.octets().as_slice()].concat()),
                IpAddr::V6(ip) => text.extend([&[6], ip.octets().as_slice()].concat()),
            }
            text.extend(at.port().to_be_bytes());
        }
        let nonce = SecretKey::generate().to_bytes();
        let nonce = &nonce[..24];
        let sealed = page.seal.encrypt(&XNonce::try_from(nonce)?, text.as_slice()).ok().context("cannot seal")?;
        let when = now();
        let item = MutableItem::new(&page.place, &[nonce, &sealed].concat(), when, None);
        timeout(Duration::from_secs(8), self.0.put_mutable(item, None)).await??;
        Ok(when)
    }

    pub async fn read(&self, page: &Page) -> Option<Found> {
        let mut answers = self.0.get_mutable(page.place.verifying_key().as_bytes(), None, None).await.ok()?;
        let (mut newest, mut patience) = (None::<MutableItem>, Duration::from_secs(5));
        // Someone who keeps the page may still have an older one, so a moment more goes to the others.
        while let Ok(Some(item)) = timeout(patience, answers.next()).await {
            patience = Duration::from_millis(400);
            if newest.as_ref().is_none_or(|newest| newest.seq() < item.seq()) {
                newest = Some(item);
            }
        }
        let item = newest?;
        let (nonce, sealed) = item.value().split_at_checked(24)?;
        let text = page.seal.decrypt(&XNonce::try_from(nonce).ok()?, sealed).ok()?;
        let (id, rest) = text.split_first_chunk::<32>()?;
        let (answers, mut rest) = rest.split_first_chunk::<8>()?;
        let mut at = EndpointAddr::new(EndpointId::from_bytes(id).ok()?);
        while let Some((kind, after)) = rest.split_first() {
            let (ip, after): (IpAddr, _) = if *kind == 4 {
                let (ip, after) = after.split_first_chunk::<4>()?;
                ((*ip).into(), after)
            } else {
                let (ip, after) = after.split_first_chunk::<16>()?;
                ((*ip).into(), after)
            };
            let (port, after) = after.split_first_chunk::<2>()?;
            at = at.with_ip_addr((ip, u16::from_be_bytes(*port)).into());
            rest = after;
        }
        Some(Found { when: item.seq(), answers: i64::from_be_bytes(*answers), at })
    }
}

/// A line for a single meeting, where it can be reached, and others who keep the book.
/// It has a port of its own, because routers remember who knocked on a port before and then hand out another one.
pub async fn line(key: SecretKey, protocol: &[u8], keepers: &[String]) -> Result<(Endpoint, Vec<SocketAddr>, Vec<String>)> {
    let [high, low, ..] = SecretKey::generate().to_bytes();
    let port = 20_000 + u16::from_be_bytes([high, low]) % 40_000;
    // The port has to be looked at before it is in use.
    let first = Book::at(port, keepers).await?;
    let (outside, keepers) = (first.outside().await, first.keepers().await);
    drop(first);
    let line = Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled).secret_key(key).alpns(vec![protocol.to_vec()]);
    let line = line.clear_ip_transports().bind_addr(format!("0.0.0.0:{port}"))?.bind_addr(format!("[::]:{port}"))?.bind().await?;
    let mut at: Vec<SocketAddr> = outside.map(SocketAddr::from).into_iter().collect();
    at.extend(line.addr().ip_addrs());
    at.dedup();
    Ok((line, at, keepers))
}

fn now() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |time| time.as_secs() as i64)
}
