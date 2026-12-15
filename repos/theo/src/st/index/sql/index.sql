-- The library and the Bibles: works, their nodes and chunks, and verses (st.index.build).
CREATE TABLE works (
  id TEXT PRIMARY KEY, author TEXT, title TEXT, year INT, tradition TEXT,
  levels TEXT, page_note TEXT, category TEXT, short TEXT, tags TEXT
);
CREATE TABLE nodes (
  id TEXT PRIMARY KEY,
  work_id TEXT REFERENCES works,
  parent_id TEXT,
  ord INT, seq INT, depth INT,
  level TEXT, number TEXT, title TEXT, heading TEXT,
  text TEXT,
  own_words INT, total_words INT,
  page_start TEXT, page_end TEXT,
  summary TEXT,
  kind TEXT,
  file TEXT
);
CREATE INDEX nodes_parent ON nodes(parent_id, ord);
CREATE INDEX nodes_work_seq ON nodes(work_id, seq);
-- search joins every matching chunk to its node for work_id and kind; with this index it doesn't
-- read the node row, whose kind column comes after the (long) text
CREATE INDEX nodes_meta ON nodes(id, work_id, kind);
CREATE TABLE chunks (
  id INTEGER PRIMARY KEY,
  node_id TEXT REFERENCES nodes,
  ord INT, text TEXT, page TEXT
);
CREATE INDEX chunks_node ON chunks(node_id);
CREATE VIRTUAL TABLE chunks_fts USING fts5(
  path_titles, text,
  tokenize='porter unicode61 remove_diacritics 2'
);
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT);
CREATE TABLE verses (
  id INTEGER PRIMARY KEY,
  version TEXT, book_ord INT, book TEXT, chapter INT, verse INT, text TEXT
);
CREATE UNIQUE INDEX verses_ref ON verses(version, book_ord, chapter, verse);
CREATE VIRTUAL TABLE verses_fts USING fts5(
  text, content='verses', content_rowid='id',
  tokenize='porter unicode61 remove_diacritics 2'
);
