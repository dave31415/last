-- The glossary: terms with definitions quoted from the library (data/glossary.yaml; st.index.glossary).
CREATE TABLE IF NOT EXISTS glossary (
  id TEXT PRIMARY KEY,            -- 'infralapsarianism'
  term TEXT,                      -- as shown: 'Infralapsarianism'
  aka TEXT,                       -- JSON list of other forms: ["infralapsarian", "sublapsarianism"]
  grp TEXT,                       -- theology, bible, church, latin
  underline INT,                  -- 1: marked in answers; 0: an everyday word (grace), found only on the Glossary page
  short INT,                      -- which definition (its ord) the hover card shows
  related TEXT                    -- JSON list of term IDs
);
CREATE TABLE IF NOT EXISTS glossary_defs (
  term_id TEXT,
  node_id TEXT,                   -- where the quotation is: 'berkhof.part1.d2.ch2.e'
  quote TEXT,                     -- the author's exact words
  page TEXT,                      -- the page the quotation starts on, if the work has pages
  ord INT
);
CREATE INDEX IF NOT EXISTS glossary_defs_term ON glossary_defs(term_id);
