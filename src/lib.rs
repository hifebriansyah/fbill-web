//! fbill: photos of bills, read by a model and kept online. The API, the web page and the sign-in of the phones.
mod bill;
mod reader;
mod session;
mod store;

use bill::Content;
use serde::Deserialize;
use serde_json::json;
use store::Store;
use worker::*;

const LOGIN: &str = "https://auth.situs.id/login";
const MAX_PHOTO: usize = 3 << 20;
const CODE_MS: i64 = 120_000;

#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    let mut response = match answer(req, &env).await {
        Ok(response) => response,
        Err(e) => {
            console_error!("{e}");
            say(500, "Something went wrong here. Please try again.")?
        }
    };
    // what an answer set itself stays (the page that goes back to the app)
    let headers = response.headers_mut();
    for (name, value) in [
        ("Content-Security-Policy", "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob: data:; connect-src 'self' https://auth.situs.id; manifest-src 'self'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'"),
        ("Cache-Control", "no-store"),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        ("Strict-Transport-Security", "max-age=31536000"),
    ] {
        if !headers.has(name)? {
            headers.set(name, value)?;
        }
    }
    Ok(response)
}

fn say(status: u16, error: &str) -> Result<Response> {
    Ok(Response::from_json(&json!({ "error": error }))?.with_status(status))
}

fn file(kind: &str, body: impl Into<Vec<u8>>) -> Result<Response> {
    // not from_bytes: that sets its own Content-Type
    Ok(Response::builder().with_header("Content-Type", kind)?.with_header("Cache-Control", "no-cache")?.fixed(body.into()))
}

async fn answer(mut req: Request, env: &Env) -> Result<Response> {
    let url = req.url()?;
    let path = url.path().to_string();
    let method = req.method();
    if method == Method::Get {
        match path.as_str() {
            "/" => return file("text/html; charset=utf-8", include_str!("../web/index.html")),
            "/app.js" => return file("text/javascript; charset=utf-8", include_str!("../web/app.js")),
            "/style.css" => return file("text/css; charset=utf-8", include_str!("../web/style.css")),
            "/icon.svg" => return file("image/svg+xml", include_str!("../web/icon.svg")),
            "/icon.png" => return file("image/png", &include_bytes!("../web/icon.png")[..]),
            "/manifest.json" => return file("application/manifest+json", include_str!("../web/manifest.json")),
            "/privacy" => return file("text/html; charset=utf-8", include_str!("../web/privacy.html")),
            _ => {}
        }
    }
    let ip = req.headers().get("CF-Connecting-IP")?.unwrap_or_default();
    if !env.rate_limiter("LIMITER")?.limit(ip).await?.success {
        return say(429, "Too many requests. Please wait a minute.");
    }

    let now = Date::now().as_millis() as i64;
    let store = Store::new(env, now)?;
    let secret = env.secret("SESSION_SECRET")?.to_string();
    let cookies = req.headers().get("Cookie")?.unwrap_or_default();
    let browser = session::cookie(&cookies, "situs_session").and_then(|value| session::read(value, &secret, now));
    let origin = url.origin().ascii_serialization();
    // A browser sends its cookie along with requests that another website makes: those have another Origin.
    let from_our_page = req.headers().get("Origin")?.is_some_and(|o| o == origin);

    // ---- a phone signs in: the app opens /app/login in the browser and gets a code back, which it changes for a key
    if path == "/app/login" {
        #[derive(Deserialize)]
        struct Ask {
            challenge: String,
            state: String,
        }
        let Some(ask) = req.query::<Ask>().ok().filter(|a| session::is_token(&a.challenge) && session::is_token(&a.state)) else {
            return say(400, "Please start the sign-in from the app.");
        };
        let mut login = Url::parse(LOGIN)?;
        login.query_pairs_mut().append_pair("return", url.as_str());
        let Some(person) = browser else {
            return Ok(Response::builder().with_status(302).with_header("Location", login.as_str())?.empty());
        };
        return match method {
            Method::Get => {
                let page = include_str!("../web/app-login.html").replace("{email}", &escape(&person.email)).replace("{other}", &escape(login.as_str()));
                Response::builder()
                    // "fbill:" because the answer to the form goes on to the app
                    .with_header("Content-Security-Policy", "default-src 'none'; style-src 'self'; img-src 'self'; form-action 'self' fbill:; base-uri 'none'; frame-ancestors 'none'")?
                    // the form's Origin header is "null" under no-referrer
                    .with_header("Referrer-Policy", "same-origin")?
                    .from_html(page)
            }
            Method::Post if from_our_page => {
                let code = session::random();
                store.add_code(&session::hash(&code), &ask.challenge, &person, now + CODE_MS).await?;
                Ok(Response::builder().with_status(303).with_header("Location", &format!("fbill://signin?code={code}&state={}", ask.state))?.empty())
            }
            _ => say(403, "Not allowed."),
        };
    }
    if path == "/api/token" && method == Method::Post {
        #[derive(Deserialize)]
        struct Swap {
            code: String,
            verifier: String,
        }
        let Ok(swap) = req.json::<Swap>().await else { return say(400, "Not understood.") };
        let Some(person) = store.take_code(&session::hash(&swap.code), &session::hash(&swap.verifier)).await? else {
            return say(401, "This sign-in is too old. Please try again.");
        };
        let key = session::random();
        store.add_device(&session::hash(&key), &person).await?;
        return Response::from_json(&json!({ "key": key }));
    }

    // ---- everything else needs somebody who is signed in
    let key = req.headers().get("Authorization")?.and_then(|h| h.strip_prefix("Bearer ").map(session::hash));
    let person = match &key {
        Some(hash) => store.device(hash).await?,
        None if method == Method::Get || from_our_page => browser,
        None => return say(403, "Not allowed."),
    };
    let Some(person) = person else { return say(401, "Please sign in.") };
    let owner = person.owner.as_str();
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();

    match (method, parts.as_slice()) {
        (Method::Get, ["api", "me"]) => {
            let (left, a_day) = store.scans_left(owner).await?;
            Response::from_json(&json!({ "email": person.email, "name": person.name, "scans_left": left, "scans_a_day": a_day }))
        }
        // everything of this person: bills, photos, phones
        (Method::Delete, ["api", "me"]) => {
            store.forget(owner).await?;
            Response::from_json(&json!({ "ok": true }))
        }
        (Method::Post, ["api", "logout"]) => {
            if let Some(hash) = &key {
                store.remove_device(hash).await?;
            }
            Response::from_json(&json!({ "ok": true }))
        }
        (Method::Get, ["api", "bills"]) => {
            #[derive(Deserialize)]
            struct Ask {
                month: Option<String>,
                q: Option<String>,
            }
            let ask: Ask = req.query()?;
            let bills = match (ask.q.as_deref().map(str::trim).filter(|q| !q.is_empty()), ask.month) {
                (Some(q), _) => store.search(owner, q).await?,
                (None, Some(month)) => store.month(owner, &month).await?,
                (None, None) => store.waiting(owner).await?,
            };
            Response::from_json(&json!({ "bills": bills, "months": store.months(owner).await? }))
        }
        (Method::Post, ["api", "bills"]) => {
            if req.headers().get("Content-Type")?.is_some_and(|t| t.starts_with("application/json")) {
                let Some(content) = req.json::<Content>().await.ok().and_then(Content::checked) else { return say(400, "Please check the date and the amounts.") };
                if !store.take("photo", owner).await? {
                    return say(429, "That is enough for one day. Please go on tomorrow.");
                }
                let id = store.add(owner, false).await?;
                store.save(owner, &id, &content).await?;
                return Response::from_json(&store.bill(owner, &id).await?);
            }
            let size = req.headers().get("Content-Length")?.and_then(|n| n.parse::<usize>().ok());
            if size.is_none_or(|n| n > MAX_PHOTO) {
                return say(413, "This photo is too big.");
            }
            let photo = req.bytes().await?;
            if !photo.starts_with(&[0xFF, 0xD8, 0xFF]) || photo.len() > MAX_PHOTO {
                return say(400, "This is not a JPEG photo.");
            }
            if !store.take("photo", owner).await? {
                return say(429, "That is enough for one day. Please go on tomorrow.");
            }
            let id = store.add(owner, true).await?;
            if let Err(e) = env.bucket("PHOTOS")?.put(photo_key(owner, &id), photo).execute().await {
                store.remove(owner, &id).await?;
                return Err(e);
            }
            Response::from_json(&store.bill(owner, &id).await?)
        }
        (Method::Get, ["api", "bills", id]) => match store.bill(owner, id).await? {
            Some(bill) => Response::from_json(&bill),
            None => say(404, "This bill is not here any more."),
        },
        (Method::Put, ["api", "bills", id]) => {
            let Some(content) = req.json::<Content>().await.ok().and_then(Content::checked) else { return say(400, "Please check the date and the amounts.") };
            if !store.save(owner, id, &content).await? {
                return say(404, "This bill is not here any more.");
            }
            Response::from_json(&store.bill(owner, id).await?)
        }
        (Method::Delete, ["api", "bills", id]) => {
            if store.remove(owner, id).await? {
                env.bucket("PHOTOS")?.delete(photo_key(owner, id)).await?;
            }
            Response::from_json(&json!({ "ok": true }))
        }
        (Method::Get, ["api", "bills", id, "photo"]) => {
            // the owner is in the key, so another person's photo is never found
            match env.bucket("PHOTOS")?.get(photo_key(owner, id)).execute().await? {
                Some(photo) => match photo.body() {
                    Some(body) => Ok(Response::builder().with_header("Content-Type", "image/jpeg")?.with_header("Cache-Control", "private, max-age=31536000, immutable")?.fixed(body.bytes().await?)),
                    None => say(404, "No photo."),
                },
                None => say(404, "No photo."),
            }
        }
        (Method::Post, ["api", "bills", id, "scan"]) => scan(env, &store, owner, id, now).await,
        _ => say(404, "Not found."),
    }
}

fn photo_key(owner: &str, id: &str) -> String {
    format!("{owner}/{id}.jpg")
}

async fn scan(env: &Env, store: &Store, owner: &str, id: &str, now: i64) -> Result<Response> {
    let Some(before) = store.bill(owner, id).await? else { return say(404, "This bill is not here any more.") };
    if before.status == "read" || !before.photo {
        return Response::from_json(&before); // never write over what a person may have corrected
    }
    let Some(photo) = env.bucket("PHOTOS")?.get(photo_key(owner, id)).execute().await? else { return say(404, "No photo.") };
    let Some(body) = photo.body() else { return say(404, "No photo.") };
    let photo = body.bytes().await?;
    if !store.take("scan", owner).await? {
        return say(429, "No scans left today. The photo is saved and is scanned after 07:00 (Jakarta).");
    }
    match reader::read(env, &photo).await {
        Ok(text) => {
            match bill::parse(&text, &bill::jakarta_date(now)) {
                Some(content) => store.save_scan(owner, id, &content).await?,
                None => store.failed(owner, id).await?,
            };
            Response::from_json(&store.bill(owner, id).await?)
        }
        Err(e) => {
            console_error!("scan: {e}");
            store.give_back("scan", owner).await?;
            say(503, "The scanner is busy. The photo is saved and is scanned later.")
        }
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
