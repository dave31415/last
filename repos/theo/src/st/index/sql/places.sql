-- The places the Bible names (st.index.places).
CREATE TABLE IF NOT EXISTS places (
  id TEXT PRIMARY KEY,            -- OpenBible's slug: 'philippi', 'red-sea-1'
  name TEXT,                      -- 'Red Sea' (the slug's number dropped)
  kind TEXT,                      -- settlement, region, mountain, river, ...
  lon REAL, lat REAL,             -- best identification; NULL when it has none
  site TEXT,                      -- that identification's modern name: 'Tell Balata'
  score INT,                      -- its confidence, 0-1000 (1000: no real doubt)
  precision_m INT,                -- how exactly the point is known, in metres
  alternatives TEXT,              -- JSON [{site, lon, lat, score}] other proposals, best first
  verses INT                      -- how many verses name it
);
CREATE TABLE IF NOT EXISTS place_verses (place_id TEXT, book_ord INT, chapter INT, verse INT);
CREATE INDEX IF NOT EXISTS place_verses_ref ON place_verses(book_ord, chapter, verse);
CREATE INDEX IF NOT EXISTS place_verses_place ON place_verses(place_id);
