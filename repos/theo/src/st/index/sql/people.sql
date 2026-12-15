-- The people the Bible names and their family links (st.index.people).
CREATE TABLE IF NOT EXISTS people (
  id TEXT PRIMARY KEY,            -- Theographic's ID: 'abraham_58'
  name TEXT,                      -- 'Abraham'
  title TEXT,                     -- told apart from others of the name: 'Joseph (Mary''s Husband)'
  aka TEXT,                       -- other names, comma-separated: 'Abram'
  gender TEXT,                    -- Male, Female, or ''
  verses INT                      -- how many verses name them
);
CREATE TABLE IF NOT EXISTS person_verses (person_id TEXT, book_ord INT, chapter INT, verse INT);
CREATE INDEX IF NOT EXISTS person_verses_ref ON person_verses(book_ord, chapter, verse);
CREATE INDEX IF NOT EXISTS person_verses_person ON person_verses(person_id);
CREATE TABLE IF NOT EXISTS person_links (
  kind TEXT,                      -- parent (a is b's parent), spouse, sibling
  a TEXT, b TEXT,                 -- spouse and sibling: a < b
  half INT,                       -- sibling: 1 half, 0 full, NULL unknown
  refs TEXT,                      -- JSON list of references: 'Genesis 20:12'
  given INT,                      -- 1: refs state the link (data/genealogy.yaml); 0: where both are named
  note TEXT
);
CREATE INDEX IF NOT EXISTS person_links_a ON person_links(a);
CREATE INDEX IF NOT EXISTS person_links_b ON person_links(b);
