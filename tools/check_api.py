#!/usr/bin/env python3
"""Checks the API of a copy of fbill that runs on this computer (see "Run it here" in README.md), as two invented people.

    python3 tools/check_api.py          everything but the scan
    python3 tools/check_api.py --scan   also scans tools/bill.jpg (an invented bill), which uses about 10 of the free neurons
"""
import base64
import hashlib
import hmac
import json
import re
import secrets
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASE = "http://localhost:8787"
SECRET = re.search(r"^SESSION_SECRET=(.*)$", (ROOT / ".dev.vars").read_text(), re.M)[1].encode()
PHOTO = (ROOT / "tools/bill.jpg").read_bytes()
b64 = lambda raw: base64.urlsafe_b64encode(raw).decode().rstrip("=")
run = secrets.token_hex(4)  # new people every time
failures = 0


class Stay(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *_):
        return None


opener = urllib.request.build_opener(Stay)


def cookie(owner, **more):
    body = b64(json.dumps({"sub": owner, "email": f"{owner}@example.com", "name": "<b>Ani</b>", "exp": int(time.time()) + 600} | more).encode())
    return "situs_session=" + body + "." + b64(hmac.new(SECRET, body.encode(), hashlib.sha256).digest())


def call(method, path, body=None, who=None, key=None, origin="own", kind="application/json"):
    headers = {"Content-Type": kind} if body is not None else {}
    if who:
        headers["Cookie"] = who
    if key:
        headers["Authorization"] = "Bearer " + key
    if origin and method != "GET":
        headers["Origin"] = BASE if origin == "own" else origin
    data = body if isinstance(body, (bytes, type(None))) else json.dumps(body).encode()
    try:
        with opener.open(urllib.request.Request(BASE + path, data, headers, method=method), timeout=90) as r:
            status, head, raw = r.status, r.headers, r.read()
    except urllib.error.HTTPError as e:
        status, head, raw = e.code, e.headers, e.read()
    try:
        return status, json.loads(raw), head
    except ValueError:
        return status, raw, head


def check(name, ok, seen=""):
    global failures
    failures += not ok
    print(("ok    " if ok else "WRONG ") + name + ("" if ok else f"   {str(seen)[:300]}"))


ani, budi = cookie("ani" + run), cookie("budi" + run)
typed = {"shop": "Toko 100%", "date": "2026-11-30", "total": 25500, "items": [{"name": f"Teh {i}", "quantity": 1.5, "amount": 500 + i} for i in range(45)]}

check("not signed in", call("GET", "/api/me")[0] == 401)
check("a session that is too old", call("GET", "/api/me", who=cookie("x", exp=1))[0] == 401)
check("a changed session", call("GET", "/api/me", who=ani[:-3] + "abc")[0] == 401)
check("signed in", (r := call("GET", "/api/me", who=ani))[0] == 200 and r[1]["scans_left"] == 30, r)
check("another website cannot write", call("POST", "/api/bills", typed, ani, origin="https://evil.situs.id")[0] == 403)
check("a write without Origin", call("POST", "/api/bills", typed, ani, origin=None)[0] == 403)

status, bill, _ = call("POST", "/api/bills", typed, ani)
check("type a bill with 45 items", status == 200 and bill["status"] == "read" and bill["items"] == typed["items"] and bill["total"] == 25500, bill)
check("a wrong date", call("POST", "/api/bills", typed | {"date": "2026-02-30"}, ani)[0] == 400)
check("not a photo", call("POST", "/api/bills", b"<html>", ani, kind="image/jpeg")[0] == 400)
check("too big", call("POST", "/api/bills", b"\xff\xd8\xff" + bytes(3 << 20), ani, kind="image/jpeg")[0] == 413)
status, photo, _ = call("POST", "/api/bills", PHOTO, ani, kind="image/jpeg")
check("add a photo", status == 200 and photo["status"] == "waiting" and photo["photo"] is True, photo)
check("it waits", [b["id"] for b in call("GET", "/api/bills", who=ani)[1]["bills"]] == [photo["id"]])
status, raw, head = call("GET", f"/api/bills/{photo['id']}/photo", who=ani)
check("get the photo back", raw == PHOTO and head["Content-Type"] == "image/jpeg", status)

for method, path, body in [("GET", "", None), ("GET", "/photo", None), ("PUT", "", typed), ("POST", "/scan", b"")]:
    check(f"somebody else: {method} {path}", call(method, f"/api/bills/{photo['id']}{path}", body, budi)[0] == 404)
call("DELETE", f"/api/bills/{photo['id']}", who=budi)
check("somebody else cannot delete", call("GET", f"/api/bills/{photo['id']}/photo", who=ani)[0] == 200)
check("somebody else sees nothing", call("GET", "/api/bills?month=2026-11", who=budi)[1] == {"bills": [], "months": []})

month = call("GET", "/api/bills?month=2026-11", who=ani)[1]
check("a month", [b["id"] for b in month["bills"]] == [bill["id"]] and {"month": "2026-11", "total": 25500, "count": 1} in month["months"], month)
search = lambda q: len(call("GET", "/api/bills?q=" + urllib.parse.quote(q), who=ani)[1]["bills"])
check("search", (search("teh 44"), search("100%"), search("0%%"), search("T_ko"), search("' OR 1=1 --")) == (1, 1, 0, 0, 0))
status, changed, _ = call("PUT", f"/api/bills/{bill['id']}", typed | {"shop": "Lain", "items": []}, ani)
check("correct a bill", status == 200 and changed["shop"] == "Lain" and changed["items"] == [], changed)
check("a bill that was read is not scanned again", call("POST", f"/api/bills/{bill['id']}/scan", b"", ani)[1]["shop"] == "Lain")

# the sign-in of an app
verifier, state = secrets.token_urlsafe(32), secrets.token_urlsafe(32)
login = "/app/login?" + urllib.parse.urlencode({"challenge": b64(hashlib.sha256(verifier.encode()).digest()), "state": state})
status, _, head = call("GET", login)
check("the app's sign-in goes to Google first", status == 302 and head["Location"].startswith("https://auth.situs.id/login?return=http"), head.get("Location"))
check("a sign-in with a bad state", call("GET", login + "%22", who=ani)[0] == 400)
status, page, _ = call("GET", login, who=ani)
check("it asks first", status == 200 and f"ani{run}@example.com".encode() in page and b"{" not in page, page)
check("another website cannot press Continue", call("POST", login, b"", ani, origin="https://evil.situs.id")[0] == 403)


def code():
    status, _, head = call("POST", login, b"", ani)
    query = urllib.parse.parse_qs(urllib.parse.urlsplit(head["Location"]).query)
    return query["code"][0] if status == 303 and head["Location"].startswith("fbill://signin?") and query["state"] == [state] else None


first = code()
check("a code for the app", bool(first))
check("a stolen code is no use", call("POST", "/api/token", {"code": first, "verifier": secrets.token_urlsafe(32)}, origin=None)[0] == 401)
status, answer, _ = call("POST", "/api/token", {"code": first, "verifier": verifier}, origin=None)
key = answer.get("key")
check("a key for the code", status == 200 and bool(key), answer)
check("a code works once", call("POST", "/api/token", {"code": first, "verifier": verifier}, origin=None)[0] == 401)
check("the app sees the same bills", call("GET", "/api/bills?month=2026-11", key=key)[1]["bills"][0]["id"] == bill["id"])
check("a wrong key, even with a cookie", call("GET", "/api/me", who=ani, key="x" * 43)[0] == 401)
check("sign the app out", call("POST", "/api/logout", b"", key=key, origin=None)[0] == 200 and call("GET", "/api/me", key=key)[0] == 401)

if "--scan" in sys.argv:
    start = time.time()
    status, read, _ = call("POST", f"/api/bills/{photo['id']}/scan", b"", ani)
    check(f"scan ({time.time() - start:.1f} s)", status == 200 and (read["status"], read["shop"], read["date"], read["total"], len(read["items"])) == ("read", "TOKO MAJU SEJAHTERA", "2026-12-17", 102000, 5), read)
    check("the scan is counted", call("GET", "/api/me", who=ani)[1]["scans_left"] == 29)

call("POST", "/api/bills", typed, budi)
key = call("POST", "/api/token", {"code": code(), "verifier": verifier}, origin=None)[1]["key"]
check("delete everything", call("DELETE", "/api/me", who=ani)[0] == 200 and call("GET", "/api/bills?month=2026-11", who=ani)[1]["months"] == [])
check("the photo is gone too", call("GET", f"/api/bills/{photo['id']}/photo", who=ani)[0] == 404)
check("and the phones are signed out", call("GET", "/api/me", key=key)[0] == 401)
check("others keep theirs", len(call("GET", "/api/bills?month=2026-11", who=budi)[1]["bills"]) == 1)
for path, kind in {"/": "text/html", "/app.js": "text/javascript", "/style.css": "text/css", "/icon.svg": "image/svg+xml", "/icon.png": "image/png", "/manifest.json": "application/manifest+json", "/privacy": "text/html"}.items():
    status, _, head = call("GET", path)
    check(f"page {path}", status == 200 and head["Content-Type"].startswith(kind) and "default-src 'none'" in head["Content-Security-Policy"])
sys.exit(f"{failures} wrong" if failures else "all right" and 0)
