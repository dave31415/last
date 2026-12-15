-- Which nodes are on which Bible passage (st.index.passages).
CREATE TABLE IF NOT EXISTS passages (
  node_id TEXT, work_id TEXT, kind TEXT,          -- kind: commentary | sermon | translation
  book_ord INT, start INT, stop INT,              -- chapter*1000 + verse; whole chapter = 0..999
  span TEXT
);
CREATE INDEX IF NOT EXISTS passages_book ON passages(book_ord, start, stop);
