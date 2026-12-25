//! Sign in with ChatGPT, and questions to GPT-6 Luna on the person's own plan.
use crate::{config, store::now};
use anyhow::{Context, Result, anyhow, bail};
use base64::{Engine, engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD}};
use futures_util::StreamExt;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf, sync::LazyLock, time::Duration};
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, sync::Mutex};

const AUTH: &str = "https://auth.openai.com";
const API: &str = "https://api.openai.com/v1";
pub const CALLBACK: &str = "http://127.0.0.1:1455/auth/callback";
const MODEL: &str = "gpt-6-luna";

/// Problems that call for something other than trying again in a minute.
#[derive(Debug)]
pub enum Trouble {
    SignedOut,
    Limit,
    /// ChatGPT refused this question or gave an answer that makes no sense.
    Answer(String),
}

impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Trouble::SignedOut => write!(f, "ChatGPT sign-in is needed. Run: strata login"),
            Trouble::Limit => write!(f, "Your ChatGPT limit is used up for now"),
            Trouble::Answer(why) => write!(f, "ChatGPT gave no usable answer: {why}"),
        }
    }
}
impl std::error::Error for Trouble {}

pub static HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    let client = reqwest::Client::builder().connect_timeout(Duration::from_secs(10)).read_timeout(Duration::from_secs(60));
    client.build().expect("cannot set up HTTPS")
});

fn file() -> PathBuf {
    config::dir().join("chatgpt.json")
}

pub fn signed_in() -> bool {
    file().exists()
}

pub fn random() -> String {
    URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>())
}

fn random_uuid() -> String {
    let n = rand::random::<u128>() & !(0xf << 76) & !(0x3 << 62) | (4 << 76) | (2 << 62);
    let h = format!("{n:032x}");
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

async fn token(form: &[(&str, &str)]) -> Result<Value> {
    let url = format!("{AUTH}/api/accounts/oauth/token");
    let answer = HTTP.post(url).form(form).timeout(Duration::from_secs(30)).send().await?;
    let status = answer.status();
    let body: Value = answer.json().await?;
    match body["access_token"].is_string() {
        true => Ok(body),
        false if status.is_client_error() && status != 429 => Err(Trouble::SignedOut.into()),
        false => bail!("ChatGPT sign-in is not reachable ({status})"),
    }
}

pub async fn login() -> Result<()> {
    let (verifier, state, nonce) = (random(), random(), random());
    let host = format!("urn:uuid:{}", random_uuid());
    let challenge = challenge(&verifier);
    let page = url::Url::parse_with_params(&format!("{AUTH}/api/accounts/authorize"), &[
        ("client_id", "dynamic_agent_client"),
        ("agent_name_hint", "Strata"),
        ("ext_agent_host_id", &host),
        ("response_type", "code"),
        ("redirect_uri", CALLBACK),
        ("scope", "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct"),
        ("resource", API),
        ("state", &state),
        ("nonce", &nonce),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
    ])?;
    let back = browser(&page, "ChatGPT").await?;
    let get = |key: &str| back.query_pairs().find(|(k, _)| k == key).map(|(_, v)| v.to_string());
    if get("state").as_deref() != Some(&state) {
        bail!("the answer belongs to another sign-in; try again");
    }
    if let Some(error) = get("error") {
        bail!("ChatGPT refused the sign-in: {error}");
    }
    let client = get("client_id").context("ChatGPT sent no client id")?;
    let code = get("code").context("ChatGPT sent no code")?;
    let got = token(&[
        ("grant_type", "authorization_code"), ("client_id", &client), ("code", &code), ("code_verifier", &verifier),
        ("redirect_uri", CALLBACK), ("resource", API),
    ]).await?;
    let claims = got["id_token"].as_str().and_then(|t| t.split('.').nth(1)).context("ChatGPT sent no identity")?;
    let claims: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(claims)?)?;
    if claims["nonce"] != nonce.as_str() {
        bail!("the answer belongs to another sign-in; try again");
    }
    save(&client, &got, None)?;
    println!("Signed in.");
    Ok(())
}

pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// Opens a page to sign in and returns the address the browser comes back to.
pub async fn browser(page: &url::Url, place: &str) -> Result<url::Url> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:1455").await
        .context("another program is waiting for a sign-in; finish or close that one first")?;
    println!("Sign in with {place} in the browser window that opens. If none opens, use this address:\n\n{page}\n");
    crate::setup::open_page(page.as_str());
    tokio::time::timeout(Duration::from_secs(1500), callback(listener)).await.context("nobody signed in within 25 minutes")?
}

/// Waits for the browser to come back with the result.
async fn callback(listener: tokio::net::TcpListener) -> Result<url::Url> {
    loop {
        let (mut stream, _) = listener.accept().await?;
        let mut buf = vec![0u8; 16384];
        // Browsers open spare connections that stay silent, so none may hold up the next one.
        let Ok(Ok(n)) = tokio::time::timeout(Duration::from_secs(2), stream.read(&mut buf)).await else { continue };
        let request = String::from_utf8_lossy(&buf[..n]).into_owned();
        let path = request.split(' ').nth(1).unwrap_or("/");
        let hit = path.starts_with("/auth/callback?");
        let (status, body) = if hit { ("200 OK", "Done. You can close this tab.") } else { ("404 Not Found", "") };
        let head = format!("HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
        let _ = stream.write_all((head + body).as_bytes()).await;
        if hit {
            return Ok(url::Url::parse(&format!("http://127.0.0.1{path}"))?);
        }
    }
}

fn save(client: &str, got: &Value, old_refresh: Option<&Value>) -> Result<()> {
    let refresh = if got["refresh_token"].is_string() { &got["refresh_token"] } else { old_refresh.unwrap_or(&Value::Null) };
    let kept = json!({
        "client_id": client, "access_token": got["access_token"], "refresh_token": refresh,
        "expires": now() + got["expires_in"].as_i64().unwrap_or(600),
    });
    config::write_private(&file(), kept.to_string().as_bytes())
}

pub async fn logout() -> Result<()> {
    let Ok(bytes) = fs::read(file()) else { return Ok(println!("You are not signed in.")) };
    let kept: Value = serde_json::from_slice(&bytes)?;
    let revoke = async {
        let about: Value = HTTP.get(format!("{AUTH}/.well-known/openid-configuration")).send().await?.json().await?;
        let url = about["revocation_endpoint"].as_str().context("no address")?;
        let form = [("token", kept["refresh_token"].as_str().unwrap_or("")), ("token_type_hint", "refresh_token"),
            ("client_id", kept["client_id"].as_str().unwrap_or(""))];
        HTTP.post(url).form(&form).send().await?.error_for_status()?;
        anyhow::Ok(())
    };
    let revoked = revoke.await;
    fs::remove_file(file())?;
    match revoked {
        Ok(()) => println!("Signed out."),
        Err(_) => println!("Signed out here, but ChatGPT could not be told. You can remove Strata in ChatGPT's settings."),
    }
    Ok(())
}

/// A working access token. One caller at a time, because each refresh token works once.
async fn access(refresh: bool) -> Result<String> {
    static ONE: Mutex<()> = Mutex::const_new(());
    let _one = ONE.lock().await;
    let kept: Value = serde_json::from_slice(&fs::read(file()).map_err(|_| Trouble::SignedOut)?)?;
    let text = |key: &str| kept[key].as_str().map(str::to_string).ok_or(Trouble::SignedOut);
    if !refresh && kept["expires"].as_i64().unwrap_or(0) > now() + 60 {
        return Ok(text("access_token")?);
    }
    let (client, old) = (text("client_id")?, text("refresh_token")?);
    let got = token(&[("grant_type", "refresh_token"), ("client_id", &client), ("refresh_token", &old), ("resource", API)]).await?;
    save(&client, &got, Some(&kept["refresh_token"]))?;
    Ok(got["access_token"].as_str().unwrap_or_default().to_string())
}

/// Asks Luna, without thinking, and returns the JSON object in the answer and how much of the plan it took, in tokens. ChatGPT only promises valid JSON when the question names it.
pub async fn ask(instructions: &str, text: &str, jpegs: &[&[u8]], last: &str) -> Result<(Value, i64)> {
    let mut content = vec![json!({"type": "input_text", "text": format!("{text}\n\nAnswer in JSON.")})];
    for jpeg in jpegs {
        let data = format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg));
        content.push(json!({"type": "input_image", "image_url": data}));
    }
    let mut input = vec![json!({"role": "user", "content": content})];
    if !last.is_empty() {
        input.push(json!({"role": "developer", "content": [{"type": "input_text", "text": last}]}));
    }
    let body = json!({
        "model": MODEL, "reasoning": {"effort": "none"}, "store": false, "stream": true,
        "instructions": instructions, "input": input, "text": {"format": {"type": "json_object"}},
    });
    let mut answer = send(&body, false).await?;
    if answer.status() == 401 {
        answer = send(&body, true).await?;
    }
    let status = answer.status();
    // Trouble on their side passes by itself, like a lost connection.
    if status.is_server_error() {
        answer.error_for_status_ref()?;
    }
    if !status.is_success() {
        let why = answer.text().await.unwrap_or_default();
        return Err(match status.as_u16() {
            401 | 403 => Trouble::SignedOut.into(),
            429 => Trouble::Limit.into(),
            400..500 => Trouble::Answer(format!("{status} {}", why.chars().take(300).collect::<String>())).into(),
            _ => anyhow!("ChatGPT is not available ({status})"),
        });
    }
    let (out, spent) = read(answer).await?;
    let json = out.find('{').zip(out.rfind('}')).and_then(|(a, b)| out.get(a..=b));
    let json = json.and_then(|j| serde_json::from_str(j).ok()).ok_or_else(|| Trouble::Answer("not JSON".into()))?;
    Ok((json, spent))
}

/// Sends one question. An answer may take five minutes: ChatGPT can keep a connection busy for ever without saying anything.
async fn send(body: &Value, refresh: bool) -> Result<reqwest::Response> {
    let question = HTTP.post(format!("{API}/responses")).bearer_auth(access(refresh).await?).timeout(Duration::from_secs(300));
    Ok(question.json(body).send().await?)
}

/// Collects the text of a streamed answer.
async fn read(answer: reqwest::Response) -> Result<(String, i64)> {
    let (mut stream, mut buf, mut out) = (answer.bytes_stream(), Vec::new(), String::new());
    while let Some(bytes) = stream.next().await {
        buf.extend_from_slice(&bytes?);
        while let Some(end) = buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buf.drain(..=end).collect();
            let Some(event) = line.strip_prefix(b"data: ").and_then(|d| serde_json::from_slice::<Value>(d).ok()) else { continue };
            match event["type"].as_str().unwrap_or("") {
                "response.output_text.delta" => out.push_str(event["delta"].as_str().unwrap_or("")),
                "response.completed" => return Ok((out, event["response"]["usage"]["total_tokens"].as_i64().unwrap_or(0))),
                "response.failed" | "response.incomplete" | "error" => {
                    let error = [&event["error"], &event["response"]["error"]].into_iter().find(|e| e.is_object()).unwrap_or(&event);
                    let code = error["code"].as_str().unwrap_or("");
                    if code.contains("limit") || code.contains("quota") {
                        return Err(Trouble::Limit.into());
                    }
                    if code.contains("server") || code.contains("overloaded") {
                        bail!("ChatGPT is not available ({code})");
                    }
                    return Err(Trouble::Answer(format!("{code} {}", error["message"].as_str().unwrap_or(""))).into());
                }
                _ => {}
            }
        }
    }
    bail!("ChatGPT stopped in the middle of an answer")
}
