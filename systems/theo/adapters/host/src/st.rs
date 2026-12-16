//! The agent's lookups in the library, as the Claude program sees them. The agent is given one
//! tool, `st`, and each call is one command, in the wording the original Theo's agent uses
//! (`read wcf.11.1`, `search "..."`), which Theo's `directing` part knows how to describe to the
//! reader.
//!
//! The tool is served by a small server of its own that the Claude program starts for each
//! question (`theo st-server`), speaking the tool protocol (MCP) over its input and output. That
//! server looks nothing up and decides nothing: it passes each command to the host (`lookups.rs`),
//! which puts it to Theo. What the agent may be given is decided inside Theo, by `briefing`.

use serde_json::{Value, json};
use std::io::{BufRead, Write};

/// The agent's standing orders. `told`: what Theo adds for this chat and its reader.
pub fn instructions(told: &str) -> String {
    let standing = match STUDY.get().and_then(|s| s.as_ref()) {
        Some(study) => format!("{study}\n\n{BRIDGE}{}", if SKILL.get().is_some_and(|s| s.is_some()) { SKILL_BRIDGE } else { NO_SKILL }),
        None => PLAIN.to_string(),
    };
    if told.is_empty() { standing } else { format!("{standing}\n\n{told}") }
}

/// The standing orders when the host was started without the original's instructions.
const PLAIN: &str = "You are Theo, a study assistant for a church's theological library: Bibles, confessions, theology books, commentaries and sermons. You answer a reader's question from that library.

You have one tool, `st`. Each call takes one command:
- `search \"words\"` finds passages in the books by their words. Add `-w WORK` to search one work, `-c SHELF` for one shelf.
- `read PLACE` gives a passage in full. A PLACE is the identifier printed in backticks by other commands, such as `wcf.11.1`.
- `find \"words\" -i PLACE` finds the paragraphs of a work or a part of it that have these words.
- `toc WORK` lists the parts of a work or of a place in it.
- `verse \"Romans 8:28-30\"` gives Bible verses. Add `-v asv` for another Bible than the KJV.
- `commentary \"Romans 8:28\"` lists the commentaries and sermons on a passage; `cited \"Romans 8:28\"` lists where the books cite it.
- `bible-search \"words\"` finds verses by their words.
- `works` lists the works in the library.
- `sources PLACE PLACE ...` prints the source line for each place you cite.

How to answer:
1. Look things up before you answer. Read the passages you rely on with `read`; do not answer from a search excerpt alone, and never from memory of what a book says.
2. Write the answer in plain prose, quoting the books briefly where their words matter, and naming author and work when you draw on them.
3. Before you finish, call `sources` once with every place you relied on, and end your answer with a section headed `## Sources` that holds the lines it printed, each as a bullet, unchanged.";

/// The original Theo's study instructions, when the host was started with `--instructions FILE`;
/// and whether it was given the original's skill (`--skill FILE`).
pub static STUDY: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
pub static SKILL: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

/// Said after the original's instructions, which were written for an agent with a shell.
const BRIDGE: &str = "# How lookups are made here

You have no shell and no files. You look things up with one tool, `st`. Wherever these instructions write `uv run st COMMAND ...`, call the tool `st` with the command `COMMAND ...` (without `uv run st`). One command a call: no pipes, no `head`, no `&&`.

This library has these commands: search, topic, works, toc, read, find, near, sources, cite, term, verse, commentary, cited, proofs, intros, bible-search, bibles, places, place, people, person, events, event, log-improvement. They take the options the instructions give.

Three things differ from what the instructions describe, and the tool says so itself when it matters:
- There is no judging service: `search --rerank` searches as without `--rerank`. (`search` finds by words and by meaning, as the instructions describe; if the library lacks what search by meaning needs, the tool says it searched by words only.)
- `topic NAME` lists the passages found for the topic, as candidates; none has been judged, so read before relying on one.
- `harmony` and `xref` are not in this library. Compare confessions by reading each one's section; use `cited` for where a verse is cited.

Never mention any of this to the reader.

End every answer with a section headed `## Sources`, holding the lines `sources` printed for the places you relied on, each as a bullet, unchanged.";

const SKILL_BRIDGE: &str = "\n\nThe `research-question` skill is here: use it as the instructions say, making its lookups with the `st` tool. Other skills, files and folders the instructions name are not here.";
const NO_SKILL: &str = "\n\nSkills, files and folders the instructions name are not here. Where they call for the `research-question` skill, do its work yourself: search each shelf that bears on the question, read what you rely on, and say what the library lacks.";

/// Serve the `st` tool to the Claude program over this process's input and output, until the
/// input ends. One line in, one line out, as the tool protocol has it.
/// `port` and `key`: where the host takes lookups, and this chat's key to it.
pub fn serve(port: u16, key: &str) -> Result<(), String> {
    let (stdin, mut stdout) = (std::io::stdin(), std::io::stdout());
    for line in stdin.lock().lines().map_while(Result::ok) {
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(id) = msg.get("id").cloned() else { continue }; // a notice, which wants no reply
        let result = match msg["method"].as_str().unwrap_or("") {
            "initialize" => json!({
                "protocolVersion": msg["params"]["protocolVersion"].as_str().unwrap_or("2024-11-05"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "library", "version": "1" },
            }),
            "tools/list" => json!({ "tools": [{
                "name": "st",
                "description": "Look something up in the library. One command a call, without a leading `st`: search \"words\" | read PLACE | find \"words\" -i PLACE | near PLACE | toc WORK | works | topic [NAME] | term [TERM] | verse \"Romans 8:28\" | commentary REF | cited REF | proofs PLACE | intros BOOK | bible-search \"words\" | bibles | places REF | place NAME | people REF | person NAME | events QUERY | event ID | sources PLACE... | cite PLACE | log-improvement --kind KIND --what TEXT.",
                "inputSchema": { "type": "object", "properties": { "command": { "type": "string", "description": "The command, without a leading `st`." } }, "required": ["command"] },
            }] }),
            "tools/call" => json!({ "content": [{ "type": "text", "text": crate::lookups::ask(port, key, msg["params"]["arguments"]["command"].as_str().unwrap_or("")).unwrap_or_else(|why| format!("Error: The lookup could not be made: {why}.\n")) }] }),
            "ping" => json!({}),
            _ => {
                let reply = json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "no such method" } });
                writeln!(stdout, "{reply}").and_then(|_| stdout.flush()).map_err(|e| e.to_string())?;
                continue;
            }
        };
        writeln!(stdout, "{}", json!({ "jsonrpc": "2.0", "id": id, "result": result })).and_then(|_| stdout.flush()).map_err(|e| e.to_string())?;
    }
    Ok(())
}
