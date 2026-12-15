-- data/usage.db: what each answer was sent and what it used (theo.chat.usage).
CREATE TABLE IF NOT EXISTS answers (
    id INTEGER PRIMARY KEY, at TEXT, conversation TEXT, question TEXT, prefs TEXT,
    cost_usd REAL, report TEXT, wish TEXT, report_ok INTEGER, answer_chars INTEGER,
    report_asked INTEGER);
CREATE TABLE IF NOT EXISTS calls (
    answer_id INTEGER, call INTEGER, command TEXT, output_chars INTEGER);
CREATE TABLE IF NOT EXISTS chunks (
    answer_id INTEGER, node_id TEXT, work_id TEXT, kind TEXT, call INTEGER, rank INTEGER,
    chars INTEGER, reported_as TEXT, cited INTEGER, quotes INTEGER);
