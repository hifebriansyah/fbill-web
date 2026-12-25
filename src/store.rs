//! The D1 database. Every question about a bill has the owner in it.
use crate::bill::{Content, Item, jakarta_date};
use crate::session::Person;
use serde::{Deserialize, Serialize};
use worker::wasm_bindgen::JsValue;
use worker::*;

#[derive(Serialize, Deserialize)]
pub struct Bill {
    pub id: String,
    pub status: String,
    pub shop: String,
    pub date: String,
    pub total: i64,
    #[serde(deserialize_with = "flag")]
    pub photo: bool,
    pub created: i64,
    #[serde(default)]
    pub items: Vec<Item>,
}

fn flag<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<bool, D::Error> {
    Ok(i64::deserialize(d)? != 0)
}

#[derive(Serialize, Deserialize)]
pub struct Month {
    month: String,
    total: i64,
    count: i64,
}

const BILL: &str = "SELECT id, status, shop, date, total, photo, created FROM bill";

pub struct Store {
    db: D1Database,
    photos: Bucket,
    now: i64,
    /// The day of the free neurons: they start again at 00:00 UTC, 07:00 in Jakarta.
    day: i64,
    limits: [(&'static str, i64, i64); 2],
}

macro_rules! values {
    ($($v:expr),* $(,)?) => { &[$(JsValue::from($v)),*] };
}

impl Store {
    pub fn new(env: &Env, now: i64) -> Result<Self> {
        let limit = |name: &str| -> Result<i64> { env.var(name)?.to_string().parse().map_err(|_| Error::RustError(format!("{name} is not a number"))) };
        Ok(Self {
            db: env.d1("DB")?,
            photos: env.bucket("PHOTOS")?,
            now,
            day: now / 86_400_000,
            limits: [("scan", limit("SCANS_A_DAY")?, limit("SCANS_A_DAY_EACH")?), ("photo", limit("PHOTOS_A_DAY")?, limit("PHOTOS_A_DAY_EACH")?)],
        })
    }

    fn ask(&self, sql: impl Into<String>, values: &[JsValue]) -> Result<D1PreparedStatement> {
        self.db.prepare(sql).bind(values)
    }

    /// Runs a change and says whether a row changed.
    async fn change(&self, sql: &str, values: &[JsValue]) -> Result<bool> {
        Ok(self.ask(sql, values)?.run().await?.meta()?.and_then(|m| m.changes).unwrap_or(0) > 0)
    }

    // ---- bills

    pub async fn add(&self, owner: &str, photo: bool) -> Result<String> {
        let id = crate::session::random();
        self.change("INSERT INTO bill (id, owner, status, date, photo, created) VALUES (?, ?, 'waiting', ?, ?, ?)",
            values![id.as_str(), owner, jakarta_date(self.now), photo as i32, self.now as f64]).await?;
        Ok(id)
    }

    pub async fn bill(&self, owner: &str, id: &str) -> Result<Option<Bill>> {
        let Some(mut bill) = self.ask(format!("{BILL} WHERE id = ? AND owner = ?"), values![id, owner])?.first::<Bill>(None).await? else { return Ok(None) };
        bill.items = self.ask("SELECT name, quantity, amount FROM item WHERE bill = ? ORDER BY position", values![id])?.all().await?.results()?;
        Ok(Some(bill))
    }

    pub async fn month(&self, owner: &str, month: &str) -> Result<Vec<Bill>> {
        self.ask(format!("{BILL} WHERE owner = ? AND date >= ? AND date <= ? ORDER BY date DESC, created DESC"),
            values![owner, format!("{month}-01"), format!("{month}-31")])?.all().await?.results()
    }

    pub async fn search(&self, owner: &str, q: &str) -> Result<Vec<Bill>> {
        let like = format!("%{}%", q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        self.ask(format!("{BILL} WHERE owner = ?1 AND (shop LIKE ?2 ESCAPE '\\' OR EXISTS (SELECT 1 FROM item WHERE bill = bill.id AND name LIKE ?2 ESCAPE '\\')) ORDER BY date DESC, created DESC LIMIT 200"),
            values![owner, like])?.all().await?.results()
    }

    /// The photos that still wait for a scan, the oldest first.
    pub async fn waiting(&self, owner: &str) -> Result<Vec<Bill>> {
        self.ask(format!("{BILL} WHERE owner = ? AND status = 'waiting' ORDER BY created LIMIT 50"), values![owner])?.all().await?.results()
    }

    pub async fn months(&self, owner: &str) -> Result<Vec<Month>> {
        self.ask("SELECT substr(date, 1, 7) AS month, sum(total) AS total, count(*) AS count FROM bill WHERE owner = ? GROUP BY 1 ORDER BY 1 DESC", values![owner])?.all().await?.results()
    }

    /// What a person typed or corrected. False when the bill is not there.
    pub async fn save(&self, owner: &str, id: &str, content: &Content) -> Result<bool> {
        self.write(owner, id, content, "status <> ''").await
    }

    /// What was scanned: not when the person was quicker and filled the bill in by hand.
    pub async fn save_scan(&self, owner: &str, id: &str, content: &Content) -> Result<bool> {
        self.write(owner, id, content, "status <> 'read'").await
    }

    async fn write(&self, owner: &str, id: &str, content: &Content, only_if: &str) -> Result<bool> {
        let open = self.ask(format!("SELECT id FROM bill WHERE id = ? AND owner = ? AND {only_if}"), values![id, owner])?.first::<String>(Some("id")).await?;
        if open.is_none() {
            return Ok(false);
        }
        // one batch: all of it, or nothing
        let mut all = vec![self.ask("DELETE FROM item WHERE bill = ?", values![id])?];
        for (i, items) in content.items.chunks(20).enumerate() {
            let rows = vec!["(?, ?, ?, ?, ?)"; items.len()].join(", ");
            let values: Vec<JsValue> = items.iter().enumerate().flat_map(|(j, item)| {
                [id.into(), ((i * 20 + j) as f64).into(), item.name.as_str().into(), item.quantity.into(), (item.amount as f64).into()]
            }).collect();
            all.push(self.ask(format!("INSERT INTO item (bill, position, name, quantity, amount) VALUES {rows}"), &values)?);
        }
        all.push(self.ask("UPDATE bill SET status = 'read', shop = ?, date = ?, total = ? WHERE id = ? AND owner = ?",
            values![content.shop.as_str(), content.date.as_str(), content.total as f64, id, owner])?);
        self.db.batch(all).await?;
        Ok(true)
    }

    pub async fn failed(&self, owner: &str, id: &str) -> Result<bool> {
        self.change("UPDATE bill SET status = 'failed' WHERE id = ? AND owner = ? AND status = 'waiting'", values![id, owner]).await
    }

    pub async fn remove(&self, owner: &str, id: &str) -> Result<bool> {
        let gone = self.ask("SELECT id FROM bill WHERE id = ? AND owner = ?", values![id, owner])?.first::<String>(Some("id")).await?.is_some();
        if gone {
            self.db.batch(vec![self.ask("DELETE FROM item WHERE bill = ?", values![id])?, self.ask("DELETE FROM bill WHERE id = ? AND owner = ?", values![id, owner])?]).await?;
        }
        Ok(gone)
    }

    /// Deletes everything of a person. The photos go first: if that stops halfway, it can be done again.
    pub async fn forget(&self, owner: &str) -> Result<()> {
        loop {
            let found = self.photos.list().prefix(format!("{owner}/")).execute().await?;
            let keys: Vec<String> = found.objects().iter().map(|o| o.key()).collect();
            if keys.is_empty() {
                break;
            }
            self.photos.delete_multiple(keys).await?;
        }
        self.db.batch(vec![
            self.ask("DELETE FROM item WHERE bill IN (SELECT id FROM bill WHERE owner = ?)", values![owner])?,
            self.ask("DELETE FROM bill WHERE owner = ?", values![owner])?,
            self.ask("DELETE FROM device WHERE owner = ?", values![owner])?,
            self.ask("DELETE FROM code WHERE owner = ?", values![owner])?,
        ]).await?;
        Ok(())
    }

    // ---- how much is used on a day

    /// Counts one more, for everybody and for this person. False when one of the two limits is reached.
    pub async fn take(&self, what: &str, owner: &str) -> Result<bool> {
        let (_, all, each) = self.limits.into_iter().find(|l| l.0 == what).expect("a known limit");
        let own = format!("{what}:{owner}");
        if !self.count(&own, each).await? {
            return Ok(false);
        }
        if !self.count(what, all).await? {
            self.uncount(&own).await?;
            return Ok(false);
        }
        self.change("DELETE FROM used WHERE day < ?", values![(self.day - 7) as f64]).await?;
        Ok(true)
    }

    pub async fn give_back(&self, what: &str, owner: &str) -> Result<()> {
        self.uncount(&format!("{what}:{owner}")).await?;
        self.uncount(what).await
    }

    // one statement, so two requests at the same time cannot both take the last one
    async fn count(&self, what: &str, limit: i64) -> Result<bool> {
        self.change("INSERT INTO used (day, what, times) SELECT ?1, ?2, 1 WHERE ?3 > 0 ON CONFLICT (day, what) DO UPDATE SET times = times + 1 WHERE times < ?3",
            values![self.day as f64, what, limit as f64]).await
    }

    async fn uncount(&self, what: &str) -> Result<()> {
        self.change("UPDATE used SET times = times - 1 WHERE day = ? AND what = ? AND times > 0", values![self.day as f64, what]).await?;
        Ok(())
    }

    async fn times(&self, what: &str) -> Result<i64> {
        Ok(self.ask("SELECT times FROM used WHERE day = ? AND what = ?", values![self.day as f64, what])?.first::<i64>(Some("times")).await?.unwrap_or(0))
    }

    /// The scans this person can still do today, and how many a day are allowed.
    pub async fn scans_left(&self, owner: &str) -> Result<(i64, i64)> {
        let (_, all, each) = self.limits[0];
        let left = (all - self.times("scan").await?).min(each - self.times(&format!("scan:{owner}")).await?);
        Ok((left.max(0), each.min(all)))
    }

    // ---- phones

    pub async fn add_code(&self, hash: &str, challenge: &str, person: &Person, expires: i64) -> Result<()> {
        self.change("DELETE FROM code WHERE expires < ?", values![self.now as f64]).await?;
        self.change("INSERT INTO code (hash, challenge, owner, email, name, expires) VALUES (?, ?, ?, ?, ?, ?)",
            values![hash, challenge, person.owner.as_str(), person.email.as_str(), person.name.as_str(), expires as f64]).await?;
        Ok(())
    }

    /// A code works once, and only for the app that started the sign-in: it knows the verifier of the challenge.
    pub async fn take_code(&self, hash: &str, challenge: &str) -> Result<Option<Person>> {
        self.ask("DELETE FROM code WHERE hash = ? AND challenge = ? AND expires > ? RETURNING owner, email, name", values![hash, challenge, self.now as f64])?.first(None).await
    }

    pub async fn add_device(&self, hash: &str, person: &Person) -> Result<()> {
        self.change("INSERT INTO device (hash, owner, email, name, created) VALUES (?, ?, ?, ?, ?)",
            values![hash, person.owner.as_str(), person.email.as_str(), person.name.as_str(), self.now as f64]).await?;
        Ok(())
    }

    pub async fn device(&self, hash: &str) -> Result<Option<Person>> {
        self.ask("SELECT owner, email, name FROM device WHERE hash = ?", values![hash])?.first(None).await
    }

    pub async fn remove_device(&self, hash: &str) -> Result<()> {
        self.change("DELETE FROM device WHERE hash = ?", values![hash]).await?;
        Ok(())
    }
}
