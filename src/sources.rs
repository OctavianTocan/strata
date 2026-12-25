//! Conversations from other apps, such as meetings and messages, read through Executor.
//! Nothing here knows a certain app. Luna writes a small program (a recipe) once for each app, and that program then runs without AI.
//! What it returns is kept as conversation files, which are read like the ones coding agents write.
use crate::{chatgpt::{self, Trouble}, config::{self, Config}, model, store::{Store, now}};
use anyhow::{Context, Result, anyhow, bail};
use chrono::DateTime;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fs, io::Write, path::{Path, PathBuf}, sync::Arc, time::Duration};
use url::Url;

/// The first reading goes this far back.
const BACK: i64 = 30 * 86400;
/// One run covers at most this much time.
const WINDOW: i64 = 3 * 86400;
/// Meetings are often written down hours after they end, so each run looks at this much again.
const AGAIN: i64 = 12 * 3600;

const PICK: &str = "\
Below are the apps a person connected, each with its tools. Find those that hold what the person said, wrote, heard or attended at a certain time: messages, mail, meetings, calls, recordings, calendar events, notes.
Leave out apps for design, code, servers, statistics, tasks, documents and devices, and leave out coding agents.
For each one name the few tools that are needed to read it: to list what happened between two times, to get the words of one conversation, and to learn who the person is.
Only choose tools that read. Never choose one that sends, writes, changes, marks, joins, uploads or deletes. When an app has several parts, such as mail and a calendar, each part is an app of its own. When two apps hold the same data, choose the better one.
Copy the paths exactly. The name is what people call the app. Answer only with JSON: {\"apps\":[{\"name\":\"\",\"tools\":[\"tools.example.list\"]}]}";

const WRITE: &str = "\
You write one JavaScript program that reads a person's conversations from an app. It has no imports, no fetch, no timers and no console. Its only way out are the tools below, async functions that take one object.
`from` and `to` are given: ISO times. Return every conversation, meeting or event that has something between them, and only its messages from that time:
[{\"id\":\"the app's own id\",\"name\":\"title, or the people in it\",\"link\":\"web address if there is one\",\"lines\":[{\"id\":\"\",\"at\":\"ISO time\",\"who\":\"name\",\"me\":true,\"text\":\"\"}]}]
- \"me\" is true only for what the person themselves said or wrote. Find out who the person is with a tool when that is needed.
- When the person attended a meeting, a call or an event, its first line has \"me\":true and the text \"Attended: \" with the title. A meeting's other lines are what was said, each with its real time.
- Leave out newsletters, advertising, automatic messages, and groups in which the person wrote nothing between the two times.
- Write each tool exactly as its path, directly followed by its arguments, such as tools.example.list({}). Never put `tools` or a tool into a variable. Use only the tools below.
- At most 90 calls. Go through further pages when there are any. One failing conversation must not end the program, but a failing list must.
- A tool from a remote server returns {content, structuredContent, isError}: the answer is in structuredContent, or as text in content[0].text.
You may first look at real answers. Answer only with JSON, one of these two:
{\"look\":\"program body that returns a small sample\"}
{\"program\":\"program body that returns the list described above\"}";

#[derive(Serialize, Deserialize, Clone)]
struct Recipe {
    tools: Vec<String>,
    program: String,
    /// Everything before this time has been read.
    until: i64,
    /// When the program was last written or tried to be.
    written: i64,
}

/// What `strata connect` keeps, readable for this person only.
#[derive(Serialize, Deserialize, Clone)]
struct Access {
    address: String,
    token_address: String,
    resource: String,
    client: String,
    token: String,
    refresh: Option<String>,
    expires: i64,
}

fn access_file() -> PathBuf {
    config::dir().join("executor.json")
}

/// The folder with one folder per app.
pub fn folder() -> PathBuf {
    config::dir().join("sources")
}

pub fn connected() -> bool {
    access_file().exists()
}

/// The app a conversation file belongs to, if it came from here.
pub fn app(path: &Path) -> Option<String> {
    let app = path.strip_prefix(folder()).ok()?.parent()?;
    Some(app.to_string_lossy().into_owned())
}

pub async fn watch(store: Arc<Store>, config: Arc<Config>) -> Result<()> {
    loop {
        if connected() && chatgpt::signed_in() {
            let looked = look(&store, &config).await;
            model::report(&store, "other apps", &looked);
        }
        tokio::time::sleep(Duration::from_secs(600)).await;
    }
}

async fn look(store: &Store, config: &Config) -> Result<()> {
    let mut executor = Executor::open().await?;
    let found = find(store, &mut executor).await;
    let mut trouble = found.err();
    for place in fs::read_dir(folder()).into_iter().flatten().flatten().map(|item| item.path()) {
        let name = place.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let Ok(bytes) = fs::read(place.join("recipe.json")) else { continue };
        let recipe: Recipe = serde_json::from_slice(&bytes)?;
        if let Err(e) = read(store, config, &mut executor, &place, &name, recipe).await {
            trouble.get_or_insert(e.context(name));
        }
    }
    trouble.map_or(Ok(()), Err)
}

/// Once a day: are there apps that were not there before?
async fn find(store: &Store, executor: &mut Executor) -> Result<()> {
    let file = folder().join("apps.json");
    let kept: Value = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if kept["looked"].as_i64().unwrap_or(0) > now() - 86400 {
        return Ok(());
    }
    let list = executor.run("const apps={};let q={limit:100};for(let n=0;q&&n<90;n++){const r=await tools.search(q);\
        for(const i of r.items){const app=i.path.split(/[.\\[]/)[1];(apps[app]??=[]).push(i.path)}q=r.next}return apps").await?;
    let apps = list.as_object().context("Executor sent no list of apps")?;
    let known: HashSet<&str> = kept["apps"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let new: Vec<_> = apps.iter().filter(|(app, _)| !known.contains(app.as_str())).collect();
    if !new.is_empty() {
        let text: String = new.iter().map(|(app, tools)| {
            let tools: Vec<_> = tools.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            format!("{app}: {}\n", tools.join(" "))
        }).collect();
        let answer = model::ask(store, PICK, &text, &[]).await?;
        for app in answer["apps"].as_array().ok_or_else(|| Trouble::Answer("no apps".into()))? {
            let tools: Vec<String> = app["tools"].as_array().into_iter().flatten().filter_map(Value::as_str)
                .filter(|tool| only_reads(tool) && new.iter().any(|(_, all)| all.as_array().is_some_and(|all| all.iter().any(|t| t == tool))))
                .map(str::to_string).take(20).collect();
            let name: String = model::text(app, "name").chars().filter(|c| c.is_alphanumeric() || " -".contains(*c)).take(40).collect();
            let place = folder().join(name.trim());
            let taken = ["Codex", "Claude", "T3 Code", "Screen"].contains(&name.trim());
            if tools.is_empty() || name.trim().is_empty() || taken || place.exists() {
                continue;
            }
            keep(&place, &Recipe { tools, program: String::new(), until: 0, written: 0 })?;
        }
    }
    let known: Vec<&String> = apps.keys().collect();
    config::write_private(&file, json!({ "looked": now(), "apps": known }).to_string().as_bytes())
}

/// Executor should only be given reading tools. This is a second check on the words of a tool's name.
fn only_reads(tool: &str) -> bool {
    const WRITES: &[&str] = &["send", "create", "update", "delete", "remove", "add", "set", "post", "reply", "forward", "write", "edit", "move", "trash",
        "mark", "share", "upload", "join", "invite", "cancel", "archive", "apply", "revoke", "draft", "publish", "import", "poll", "react", "label"];
    let mut words = vec![String::new()];
    for c in tool.chars() {
        if !c.is_alphanumeric() || c.is_uppercase() {
            words.push(String::new());
        }
        if c.is_alphanumeric() {
            words.last_mut().unwrap().extend(c.to_lowercase());
        }
    }
    !words.iter().any(|word| WRITES.contains(&word.as_str()))
}

/// A program may name nothing but its own tools, and only to call them.
fn check(program: &str, tools: &[String]) -> Result<()> {
    let name = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    for (at, _) in program.match_indices("tools") {
        let rest = &program[at..];
        if program[..at].ends_with(name) || rest[5..].starts_with(name) {
            continue;
        }
        if !tools.iter().any(|tool| rest.strip_prefix(tool.as_str()).is_some_and(|after| after.trim_start().starts_with('('))) {
            bail!("the program uses `{}`, which is not a call of one of its tools", rest.chars().take(50).collect::<String>());
        }
    }
    if ["globalThis", "eval", "Function", "constructor", "\\u", "\\x"].iter().any(|word| program.contains(word)) {
        bail!("the program uses something other than its tools");
    }
    Ok(())
}

async fn read(store: &Store, config: &Config, executor: &mut Executor, place: &Path, name: &str, mut recipe: Recipe) -> Result<()> {
    if recipe.program.is_empty() {
        if recipe.written > now() - 86400 {
            return Ok(());
        }
        // Noted before asking, so that an app nobody can read costs a few questions a day and not more.
        let written = write(store, executor, name, &recipe.tools).await;
        if written.as_ref().err().is_some_and(|e| e.downcast_ref::<Trouble>().is_some_and(|t| matches!(t, Trouble::Limit | Trouble::SignedOut))) {
            return written.map(drop);
        }
        recipe.written = now();
        recipe.program = written.as_deref().unwrap_or_default().to_string();
        keep(place, &recipe)?;
        written?;
    }
    let begin = (now() - BACK).max(config.conversations_since);
    loop {
        let from = if recipe.until == 0 { begin } else { (recipe.until - AGAIN).max(begin) };
        let to = now().min(from + AGAIN + WINDOW);
        match run(executor, &recipe, from, to).await {
            Ok(all) => save(place, &all)?,
            Err(e) => {
                // It worked before, so the app has changed. The next day a new program is written.
                if e.downcast_ref::<Failed>().is_some() && recipe.written < now() - 86400 {
                    recipe.program.clear();
                    keep(place, &recipe)?;
                }
                return Err(e);
            }
        }
        recipe.until = to;
        keep(place, &recipe)?;
        if to >= now() - 60 {
            return Ok(());
        }
    }
}

/// Luna writes the program for one app, tries it, and corrects it.
async fn write(store: &Store, executor: &mut Executor, name: &str, tools: &[String]) -> Result<String> {
    let about = executor.run(&format!("return (await tools.search.describe({{paths:{}}})).items", json!(tools))).await?;
    let mut text = format!("App: {name}\nNow: {}\nTools:\n", iso(now()));
    for tool in about.as_array().into_iter().flatten() {
        text += &format!("{}\n{}\n{}\n\n", model::text(tool, "path"), short(&model::text(tool, "description"), 1500), short(&model::text(tool, "signature"), 4000));
    }
    let mut last = anyhow!("no program was written");
    for _ in 0..7 {
        let answer = model::ask(store, WRITE, &text, &[]).await?;
        let (program, sample) = match (answer["program"].as_str(), answer["look"].as_str()) {
            (Some(program), _) => (program, false),
            (_, Some(program)) => (program, true),
            _ => return Err(Trouble::Answer("no program".into()).into()),
        };
        text += &format!("You wrote:\n{program}\n");
        if let Err(e) = check(program, tools) {
            text += &format!("It was not run: {e}\n\n");
            last = e;
            continue;
        }
        if sample {
            let seen = match executor.run(&timed(program, now() - 7 * 86400, now())).await {
                Ok(value) => value.to_string(),
                Err(e) if e.downcast_ref::<Failed>().is_some() => format!("it failed: {e}"),
                Err(e) => return Err(e),
            };
            text += &format!("It returned:\n{}\n\n", short(&seen, 6000));
            continue;
        }
        let recipe = Recipe { tools: tools.to_vec(), program: program.to_string(), until: 0, written: 0 };
        match run(executor, &recipe, now() - 7 * 86400, now()).await {
            Ok(all) if !all.is_empty() || text.contains("It returned nothing for the last seven days") => return Ok(recipe.program),
            Ok(_) => {
                last = anyhow!("the program returned nothing");
                text += "It returned nothing for the last seven days. Look at real answers to make sure that this is right, then answer with the program again.\n\n";
            }
            Err(e) if e.downcast_ref::<Failed>().is_some() => {
                text += &format!("It failed: {}\n\n", short(&e.to_string(), 2000));
                last = e;
            }
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

struct Conversation {
    id: String,
    name: String,
    link: String,
    lines: Vec<Line>,
}

struct Line {
    id: String,
    at: i64,
    who: String,
    me: bool,
    text: String,
}

async fn run(executor: &mut Executor, recipe: &Recipe, from: i64, to: i64) -> Result<Vec<Conversation>> {
    check(&recipe.program, &recipe.tools)?;
    let answer = executor.run(&timed(&recipe.program, from, to)).await?;
    let wrong = |what: &str| anyhow::Error::from(Failed(what.to_string()));
    let mut all = Vec::new();
    for one in answer.as_array().ok_or_else(|| wrong("the result is not a list"))? {
        let mut lines = Vec::new();
        for line in one["lines"].as_array().ok_or_else(|| wrong("a conversation has no \"lines\""))? {
            let at = line["at"].as_str().and_then(|at| DateTime::parse_from_rfc3339(at).ok())
                .ok_or_else(|| wrong(&format!("\"at\" is not an ISO time with a zone: {}", line["at"])))?.timestamp();
            let text = model::text(line, "text");
            // An event that is still to come is not part of anyone's day yet.
            if text.is_empty() || at < from || at > to {
                continue;
            }
            let who = model::text(line, "who");
            let id = match &line["id"] {
                Value::String(id) if !id.is_empty() => id.clone(),
                Value::Number(id) => id.to_string(),
                _ => plain(&format!("{at}{who}{text}"), 0),
            };
            lines.push(Line { id, at, who, me: line["me"] == true, text });
        }
        lines.sort_by_key(|line| line.at);
        let id = match &one["id"] { Value::Number(id) => id.to_string(), id => id.as_str().unwrap_or_default().to_string() };
        if id.is_empty() {
            return Err(wrong("a conversation has no \"id\""));
        }
        if !lines.is_empty() {
            all.push(Conversation { id: plain(&id, 60), name: model::text(one, "name"), link: model::text(one, "link"), lines });
        }
    }
    Ok(all)
}

/// Adds what is new to the files, in the form Claude's own files have.
fn save(place: &Path, all: &[Conversation]) -> Result<()> {
    for one in all {
        let path = place.join(format!("{}.jsonl", one.id));
        let old = fs::read_to_string(&path).unwrap_or_default();
        let known: HashSet<String> = old.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()?["uuid"].as_str().map(str::to_string)).collect();
        let mut new = String::new();
        if old.is_empty() {
            new += &format!("{}\n", json!({ "customTitle": one.name, "link": one.link }));
        }
        for line in one.lines.iter().filter(|line| !known.contains(&line.id)) {
            let text = if line.me || line.who.is_empty() { line.text.clone() } else { format!("{}: {}", line.who, line.text) };
            let kind = if line.me { "user" } else { "assistant" };
            new += &format!("{}\n", json!({ "type": kind, "uuid": line.id, "timestamp": iso(line.at), "message": { "content": text } }));
        }
        if new.is_empty() {
            continue;
        }
        if old.is_empty() {
            config::write_private(&path, new.as_bytes())?;
        } else {
            fs::OpenOptions::new().append(true).open(&path)?.write_all(new.as_bytes())?;
        }
    }
    Ok(())
}

fn keep(place: &Path, recipe: &Recipe) -> Result<()> {
    fs::create_dir_all(place)?;
    config::write_private(&place.join("recipe.json"), &serde_json::to_vec_pretty(recipe)?)
}

fn iso(time: i64) -> String {
    DateTime::from_timestamp(time, 0).unwrap_or_default().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn timed(program: &str, from: i64, to: i64) -> String {
    format!("const from={},to={};\n{program}", json!(iso(from)), json!(iso(to)))
}

fn short(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((at, _)) => format!("{} ...", &text[..at]),
        None => text.to_string(),
    }
}

/// An id that can be a file's name. One with other signs, or longer than `most`, becomes a short sum of itself.
fn plain(id: &str, most: usize) -> String {
    if id.len() <= most && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return id.to_string();
    }
    Sha256::digest(id.as_bytes()).iter().take(10).map(|b| format!("{b:02x}")).collect()
}

// ---- Executor ----

/// The program itself went wrong, not the way to Executor.
#[derive(Debug)]
struct Failed(String);

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Failed {}

struct Executor {
    access: Access,
    session: Option<String>,
    count: u64,
}

impl Executor {
    async fn open() -> Result<Self> {
        let access: Access = serde_json::from_slice(&fs::read(access_file())?)?;
        let mut new = Self { access, session: None, count: 0 };
        new.ask("initialize", json!({
            "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "Strata", "version": env!("CARGO_PKG_VERSION") },
        })).await?;
        new.post(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await?;
        Ok(new)
    }

    /// Runs a program and returns what it returned.
    async fn run(&mut self, program: &str) -> Result<Value> {
        let answer = self.ask("tools/call", json!({ "name": "execute", "arguments": { "code": program } })).await?;
        let text = answer["content"].as_array().into_iter().flatten().find_map(|c| c["text"].as_str()).unwrap_or_default();
        let result = if answer["structuredContent"].is_object() { answer["structuredContent"].clone() } else { serde_json::from_str(text).unwrap_or_default() };
        let done = &result["execution"];
        match result["status"].as_str() {
            Some("completed") if done["ok"] == true => Ok(done["value"].clone()),
            Some("completed") => Err(Failed(done["error"].to_string()).into()),
            // Nobody is asked, so a program that needs a yes is a wrong program.
            Some(other @ ("approval-required" | "input-required")) => Err(Failed(format!("a tool stopped with {other}; only use tools that read")).into()),
            other => bail!("Executor did not run the program: {}", other.unwrap_or(&short(text, 200))),
        }
    }

    async fn ask(&mut self, method: &str, params: Value) -> Result<Value> {
        self.count += 1;
        let id = self.count;
        let text = self.post(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).await?;
        // The answer is either one JSON object or a stream of them.
        let all = text.lines().filter_map(|line| line.strip_prefix("data:")).chain([text.as_str()]);
        let answer = all.filter_map(|one| serde_json::from_str::<Value>(one).ok()).find(|v| v["id"] == id).context("Executor sent no answer")?;
        match answer["error"]["message"].as_str() {
            Some(error) => bail!("Executor: {error}"),
            None => Ok(answer["result"].clone()),
        }
    }

    async fn post(&mut self, body: &Value) -> Result<String> {
        if self.access.expires < now() + 60 {
            self.renew().await?;
        }
        for again in [true, false] {
            let mut question = chatgpt::HTTP.post(&self.access.address).bearer_auth(&self.access.token).json(body)
                .header("Accept", "application/json, text/event-stream").timeout(Duration::from_secs(330));
            if let Some(session) = &self.session {
                question = question.header("Mcp-Session-Id", session).header("MCP-Protocol-Version", "2025-06-18");
            }
            let answer = question.send().await?;
            if answer.status() == 401 && again {
                self.renew().await?;
                continue;
            }
            if let Some(session) = answer.headers().get("mcp-session-id") {
                self.session = Some(session.to_str()?.to_string());
            }
            return Ok(answer.error_for_status()?.text().await?);
        }
        bail!("Executor needs a new sign-in: strata connect {}", self.access.address)
    }

    async fn renew(&mut self) -> Result<()> {
        let signed_out = || anyhow!("Executor needs a new sign-in: strata connect {}", self.access.address);
        let refresh = self.access.refresh.clone().ok_or_else(signed_out)?;
        let form = [("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", &self.access.client), ("resource", &self.access.resource)];
        let answer = chatgpt::HTTP.post(&self.access.token_address).form(&form).timeout(Duration::from_secs(30)).send().await?;
        if answer.status().is_client_error() && answer.status() != 429 {
            return Err(signed_out());
        }
        let got: Value = answer.error_for_status()?.json().await?;
        take(&mut self.access, &got)
    }
}

fn take(access: &mut Access, got: &Value) -> Result<()> {
    access.token = got["access_token"].as_str().context("Executor sent no access")?.to_string();
    if let Some(refresh) = got["refresh_token"].as_str() {
        access.refresh = Some(refresh.to_string());
    }
    access.expires = now() + got["expires_in"].as_i64().unwrap_or(3600);
    config::write_private(&access_file(), &serde_json::to_vec(access)?)
}

/// Signs in at an Executor in the browser. Its address says where.
pub async fn connect(address: &str) -> Result<()> {
    let http = &*chatgpt::HTTP;
    let address = Url::parse(address).context("name the whole address, such as https://executor.sh/mcp")?;
    let get = async |url: Url| -> Result<Value> { Ok(http.get(url).timeout(Duration::from_secs(30)).send().await?.error_for_status()?.json().await?) };

    let first = http.post(address.clone()).json(&json!({})).timeout(Duration::from_secs(30)).send().await?;
    let says = first.headers().get("www-authenticate").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
    let part = |key: &str| says.split_once(&format!("{key}=\"")).and_then(|(_, rest)| rest.split_once('"')).map(|(value, _)| value.to_string());
    let about = get(Url::parse(&part("resource_metadata").context("this address does not offer a sign-in")?)?).await?;
    let resource = about["resource"].as_str().unwrap_or(address.as_str()).to_string();
    let issuer = Url::parse(about["authorization_servers"][0].as_str().context("this address names no place to sign in")?)?;
    let mut found = Value::Null;
    for path in [format!("/.well-known/oauth-authorization-server{}", issuer.path().trim_end_matches('/')), "/.well-known/oauth-authorization-server".into()] {
        found = get(issuer.join(&path)?).await.unwrap_or_default();
        if found["token_endpoint"].is_string() {
            break;
        }
    }
    let place = |key: &str| found[key].as_str().map(str::to_string).with_context(|| format!("the sign-in has no {key}"));
    let (authorize, token_address, register) = (place("authorization_endpoint")?, place("token_endpoint")?, place("registration_endpoint")?);
    let scope = part("scope").unwrap_or_default();

    let registered: Value = http.post(register).timeout(Duration::from_secs(30)).json(&json!({
        "client_name": "Strata", "redirect_uris": [chatgpt::CALLBACK], "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"], "token_endpoint_auth_method": "none", "scope": scope,
    })).send().await?.error_for_status()?.json().await?;
    let client = registered["client_id"].as_str().context("Executor sent no client id")?.to_string();

    let (verifier, state) = (chatgpt::random(), chatgpt::random());
    let page = Url::parse_with_params(&authorize, &[
        ("response_type", "code"), ("client_id", &client), ("redirect_uri", chatgpt::CALLBACK), ("scope", &scope), ("resource", &resource),
        ("state", &state), ("code_challenge", &chatgpt::challenge(&verifier)), ("code_challenge_method", "S256"),
    ])?;
    println!("Allow Strata only the tools that read. Everything else stays out of its reach then.");
    let back = chatgpt::browser(&page, "Executor").await?;
    let get = |key: &str| back.query_pairs().find(|(k, _)| k == key).map(|(_, v)| v.to_string());
    if get("state").as_deref() != Some(&state) {
        bail!("the answer belongs to another sign-in; try again");
    }
    let code = get("code").with_context(|| format!("Executor refused the sign-in: {}", get("error").unwrap_or_default()))?;
    let form = [("grant_type", "authorization_code"), ("client_id", &client), ("code", &code), ("code_verifier", &verifier),
        ("redirect_uri", chatgpt::CALLBACK), ("resource", &resource)];
    let got: Value = http.post(&token_address).form(&form).timeout(Duration::from_secs(30)).send().await?.error_for_status()?.json().await?;
    let mut access = Access { address: address.to_string(), token_address, resource, client, token: String::new(), refresh: None, expires: 0 };
    take(&mut access, &got)?;
    let _ = fs::remove_file(folder().join("apps.json"));
    println!("Connected. Strata now looks for apps with messages, meetings and mail, and reads them every few minutes.");
    Ok(())
}

/// Forgets the sign-in. What was read stays on the timeline.
pub fn disconnect() -> Result<()> {
    match fs::remove_file(access_file()) {
        Ok(()) => println!("Strata no longer reads other apps. You can also remove it in Executor's settings."),
        Err(_) => println!("No Executor is connected."),
    }
    Ok(())
}
