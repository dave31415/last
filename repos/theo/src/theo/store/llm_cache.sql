-- data/llm_cache.db: the API response cache (theo.llm.llmcache).
CREATE TABLE IF NOT EXISTS responses (
    key TEXT PRIMARY KEY, model TEXT, content_type TEXT, body BLOB,
    created TEXT, hits INTEGER DEFAULT 0, last_hit TEXT, chat TEXT, conversation TEXT);
