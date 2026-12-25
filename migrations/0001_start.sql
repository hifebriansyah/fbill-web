CREATE TABLE bill (
  id TEXT PRIMARY KEY,
  owner TEXT NOT NULL,            -- the "sub" of the Google account
  status TEXT NOT NULL,           -- waiting (not scanned yet), read, failed (the photo could not be read)
  shop TEXT NOT NULL DEFAULT '',
  date TEXT NOT NULL,             -- YYYY-MM-DD; the day it was added until the bill is read
  total INTEGER NOT NULL DEFAULT 0, -- rupiah
  photo INTEGER NOT NULL,         -- 1: the photo is in R2 as <owner>/<id>.jpg
  created INTEGER NOT NULL        -- milliseconds
);
CREATE INDEX bill_owner_date ON bill (owner, date);
CREATE TABLE item (
  bill TEXT NOT NULL REFERENCES bill (id) ON DELETE CASCADE,
  position INTEGER NOT NULL,
  name TEXT NOT NULL,
  quantity REAL NOT NULL,
  amount INTEGER NOT NULL,        -- rupiah, of the whole line
  PRIMARY KEY (bill, position)
) WITHOUT ROWID;
-- A phone that is signed in. Only the hash of its key is kept.
CREATE TABLE device (
  hash TEXT PRIMARY KEY,
  owner TEXT NOT NULL,
  email TEXT NOT NULL,
  name TEXT NOT NULL,
  created INTEGER NOT NULL
);
CREATE INDEX device_owner ON device (owner);
-- The one-time code that takes a sign-in from the browser to the app.
CREATE TABLE code (
  hash TEXT PRIMARY KEY,
  challenge TEXT NOT NULL,
  owner TEXT NOT NULL,
  email TEXT NOT NULL,
  name TEXT NOT NULL,
  expires INTEGER NOT NULL
);
-- How often something was done on a day: 'scan', 'scan:<owner>', 'photo', 'photo:<owner>'.
CREATE TABLE used (
  day INTEGER NOT NULL,
  what TEXT NOT NULL,
  times INTEGER NOT NULL,
  PRIMARY KEY (day, what)
) WITHOUT ROWID;
