-- data/app.db: every table Theo keeps there. Run each time the database is opened
-- (theo.store.app.connect), so each statement must be safe to repeat. A column added to a
-- table since it was first made is added by theo.store.app._migrate, and is not listed here
-- unless it was there from the start.

-- Accounts (theo.accounts)
CREATE TABLE IF NOT EXISTS users (
  id INTEGER PRIMARY KEY, username TEXT NOT NULL UNIQUE COLLATE NOCASE, name TEXT NOT NULL,
  password TEXT NOT NULL, role TEXT NOT NULL, created TEXT NOT NULL, disabled INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS invites (
  token TEXT PRIMARY KEY, role TEXT NOT NULL, note TEXT NOT NULL DEFAULT '', created TEXT NOT NULL,
  expires TEXT NOT NULL, used_by INTEGER
);
CREATE TABLE IF NOT EXISTS logins (
  token TEXT PRIMARY KEY, user_id INTEGER NOT NULL, created TEXT NOT NULL, expires TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS chats (
  conversation TEXT PRIMARY KEY, user_id INTEGER NOT NULL, created TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS questions (
  user_id INTEGER NOT NULL, at TEXT NOT NULL, kind TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS questions_user ON questions(user_id, at);
CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS prefs (user_id INTEGER PRIMARY KEY, value TEXT NOT NULL, updated TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS auth_events (
  at TEXT NOT NULL, kind TEXT NOT NULL, address TEXT NOT NULL DEFAULT '', who TEXT NOT NULL DEFAULT '',
  detail TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS auth_events_at ON auth_events(at);

-- API calls and answers: cost and timing (theo.llm.costs)
CREATE TABLE IF NOT EXISTS api_calls (
  at TEXT NOT NULL, user_id INTEGER, chat TEXT, kind TEXT NOT NULL, model TEXT,
  input INTEGER, cache_write INTEGER, cache_read INTEGER, output INTEGER,
  cost REAL, cached INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS api_calls_at ON api_calls(at);
CREATE TABLE IF NOT EXISTS answer_times (
  at TEXT NOT NULL, user_id INTEGER, chat TEXT, kind TEXT NOT NULL,
  total REAL, start REAL, model REAL, tools REAL, turns INTEGER, tool_calls INTEGER,
  cost REAL, cached TEXT, outcome TEXT, error TEXT, session TEXT, saved INTEGER
);
CREATE INDEX IF NOT EXISTS answer_times_at ON answer_times(at);

-- Feedback (theo.routes.feedback)
CREATE TABLE IF NOT EXISTS feedback (
  id INTEGER PRIMARY KEY, at TEXT NOT NULL, user_id INTEGER, kind TEXT NOT NULL,
  rating TEXT, text TEXT NOT NULL DEFAULT '', question TEXT, answer TEXT, conversation TEXT
);
CREATE INDEX IF NOT EXISTS feedback_user ON feedback(user_id, at);

-- Public pages (theo.public)
CREATE TABLE IF NOT EXISTS public_pages (
  key TEXT PRIMARY KEY, question TEXT NOT NULL, answer TEXT NOT NULL, created TEXT NOT NULL,
  user_id INTEGER, conversation TEXT, views INTEGER NOT NULL DEFAULT 0, turns TEXT
);
CREATE INDEX IF NOT EXISTS public_by_user ON public_pages (user_id);

-- Chapter summaries (theo.scripture.summaries)
CREATE TABLE IF NOT EXISTS summaries (
  book TEXT NOT NULL, chapter INTEGER NOT NULL, text TEXT NOT NULL, sources TEXT NOT NULL,
  model TEXT NOT NULL, created TEXT NOT NULL, user_id INTEGER, hidden INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (book, chapter)
);

-- Introductions to the books of the Bible (theo.scripture.intros), written ahead of time by the
-- owner; version: intros.VERSION when written (raised when the prompt changes). problems: what
-- the check found wrong (JSON list), kept so the admin page can flag it.
CREATE TABLE IF NOT EXISTS book_intros (
  book TEXT NOT NULL, version INTEGER NOT NULL, text TEXT NOT NULL, sources TEXT NOT NULL,
  model TEXT NOT NULL, created TEXT NOT NULL, problems TEXT NOT NULL DEFAULT '[]',
  hidden INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (book, version)
);

-- Explanations of verses (theo.scripture.explain)
CREATE TABLE IF NOT EXISTS explanations (
  ref TEXT NOT NULL, variant TEXT NOT NULL, text TEXT NOT NULL, sources TEXT NOT NULL,
  model TEXT NOT NULL, created TEXT NOT NULL, user_id INTEGER,
  PRIMARY KEY (ref, variant)
);
CREATE TABLE IF NOT EXISTS explain_uses (user_id INTEGER NOT NULL, at TEXT NOT NULL);

-- Library searches, counted (no query text), so the owner sees whether the box is used (theo.search)
CREATE TABLE IF NOT EXISTS searches (user_id INTEGER NOT NULL, at TEXT NOT NULL);

-- Terse versions of answers (theo.chat.summarize)
CREATE TABLE IF NOT EXISTS terse_answers (
  conversation TEXT NOT NULL, question TEXT NOT NULL, text TEXT NOT NULL, unverified TEXT,
  created TEXT NOT NULL, PRIMARY KEY (conversation, question)
);

-- Search over saved conversations (theo.chat.search): one row per question and its answer, and
-- each conversation file as it was when indexed (stamp: its modification time, owner and how many
-- Terse versions it had), so that only what changed is indexed again.
CREATE VIRTUAL TABLE IF NOT EXISTS conversation_fts USING fts5(
  question, answer, sources,
  name UNINDEXED, turn UNINDEXED, user_id UNINDEXED, date UNINDEXED,
  tokenize='porter unicode61 remove_diacritics 2'
);
CREATE TABLE IF NOT EXISTS conversation_indexed (
  name TEXT PRIMARY KEY, stamp TEXT NOT NULL, title TEXT NOT NULL
);
