# fbill

Take a photo of a bill: fbill reads the shop, the date, the items and the total, and keeps them online with the photo. This is the website and the server,
made for https://fbill.situs.id. The apps are [fbill-android](https://github.com/hifebriansyah/fbill-android) (`../fbill-android`) and
[fbill-ios](https://github.com/hifebriansyah/fbill-ios) (`../fbill-ios`).

One Cloudflare Worker in Rust serves the page and the API. Bills are in D1, photos in R2 (private), and a model on Workers AI reads them.

## What it does

- **Add**: take a photo, choose or drop or paste photos (also several at once), or type a bill. The browser makes a photo smaller before it is sent (longest side
  2000 pixels), which also removes the place where it was taken.
- **Bills by month** with the sum, and **search** in shops and items. Tap a bill to see the photo and to correct everything that was read.
- **Sign in with Google** through [auth.situs.id](https://auth.situs.id) (`../auth`). Everybody can sign in and sees only their own bills.
- **Your account**: sign out, or delete everything.
- A photo that shows no bill is kept as "Could not be read": scan it again, fill it in, or delete it.

## Limits

| Setting in `wrangler.toml` | Now | What |
|---|---|---|
| `SCANS_A_DAY` | 100 | scans a day of everybody together |
| `SCANS_A_DAY_EACH` | 30 | scans a day of one person, so one person cannot use them all |
| `PHOTOS_A_DAY`, `PHOTOS_A_DAY_EACH` | 400, 60 | photos kept a day, also the ones that wait |

A day starts at 07:00 in Jakarta, when Cloudflare's free neurons start again. When no scans are left, photos are still saved. They are scanned when the person
opens fbill on another day.

## Reading a bill

The model is `@cf/google/gemma-4-26b-a4b-it`, the cheapest one on Workers AI that read all test bills right (December 2026): 8 to 29 neurons a bill,
so 100 bills are at most about 2,900 of the 10,000 free neurons a day, which all projects of the account share. Others were dearer (about 50 to 114) or made mistakes.

It is asked to copy the lines under the items too (subtotal, tax, total, cash, change). Without that it sometimes took the cash (TUNAI) as the total.
The test bills were four invented ones; what is read can be wrong, so every bill can be corrected.

## API

A browser is signed in with the `situs_session` cookie, an app with `Authorization: Bearer <key>`. An error is `{"error": "text to show"}`.

| | |
|---|---|
| `GET /api/me`, `DELETE /api/me` | who is signed in and how many scans are left; delete everything of this person |
| `GET /api/bills?month=2026-12` or `?q=milk` | the bills, and the months that have some; without either: the photos that wait for a scan |
| `POST /api/bills` | a photo (`image/jpeg`, at most 3 MB), or a typed bill as JSON |
| `GET`, `PUT`, `DELETE /api/bills/<id>` | one bill |
| `GET /api/bills/<id>/photo`, `POST /api/bills/<id>/scan` | its photo; read it with the model |
| `GET /app/login?challenge=&state=` | the sign-in of an app: comes back to `fbill://signin?code=&state=` |
| `POST /api/token`, `POST /api/logout` | code and verifier for a key (PKCE); drop the key |

## Files

| | |
|---|---|
| `src/lib.rs` | the routes |
| `src/bill.rs` | the question to the model, and how its answer becomes a bill |
| `src/reader.rs`, `src/store.rs`, `src/session.rs` | the model, the database and photos, who is signed in |
| `migrations/` | the tables |
| `web/` | the page, without a framework or a build step |
| `tools/make_icons.py` | the Lucide icons and the app icon |

## Run it here

Needs Rust from rustup (`brew install rustup`, then `rustup target add wasm32-unknown-unknown`), `cargo install worker-build`, and Node. A scan uses the real model,
so `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID` have to be set. Bills and photos stay on this computer (`.wrangler/`).

```bash
echo 'SESSION_SECRET=local-test-secret' > .dev.vars
npx wrangler@4.177.0 d1 migrations apply fbill --local
npx wrangler@4.177.0 dev --port 8787 --ip 127.0.0.1
```

Google sign-in does not work on this local address: `tools/check_api.py` shows how a test session is made.

```bash
cargo test
python3 tools/check_api.py --scan
```

## Deploy

```bash
tools/deploy.sh
```

The first run makes the database and the photo storage and writes the database's id into `wrangler.toml`. The secret that reads the sign-in comes from `../auth/.env`.
