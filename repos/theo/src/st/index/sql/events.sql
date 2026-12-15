-- Events in the Bible and in church history, and periods, for timelines (st.index.events).
CREATE TABLE IF NOT EXISTS events (
  id TEXT PRIMARY KEY,            -- 'exodus-from-egypt' (Theographic's title as a slug), 'council-of-nicaea'
  title TEXT,                     -- 'Exodus from Egypt'
  kind TEXT,                      -- bible | church | period
  year INT, end_year INT,         -- negative for BC, no year 0; end_year NULL for a point
  about INT,                      -- 1: printed "c."
  lo INT, hi INT,                 -- the range of the disputed proposals (= year, end_year when none)
  proposals TEXT,                 -- JSON [{year, label, basis, about}] where scholars differ
  weight INT,                     -- 1 minor … 3 major: which labels stay when zoomed out
  seq INT,                        -- order: Theographic's, then by date
  sources TEXT,                   -- JSON node IDs in the library (church history); NULL: not cited
  note TEXT                       -- a one-line description, or a note on the date
);
CREATE INDEX IF NOT EXISTS events_year ON events(year);
CREATE TABLE IF NOT EXISTS event_verses (event_id TEXT, book_ord INT, chapter INT, verse INT);
CREATE INDEX IF NOT EXISTS event_verses_ref ON event_verses(book_ord, chapter, verse);
CREATE INDEX IF NOT EXISTS event_verses_event ON event_verses(event_id);
CREATE TABLE IF NOT EXISTS event_people (event_id TEXT, person_id TEXT);
CREATE INDEX IF NOT EXISTS event_people_person ON event_people(person_id);
CREATE INDEX IF NOT EXISTS event_people_event ON event_people(event_id);
CREATE TABLE IF NOT EXISTS event_places (event_id TEXT, place_id TEXT);
CREATE INDEX IF NOT EXISTS event_places_place ON event_places(place_id);
CREATE INDEX IF NOT EXISTS event_places_event ON event_places(event_id);
