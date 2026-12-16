//! A study aid written by a small model, with its words sent on to Theo as they are written, so
//! that a reader can watch. The finished piece follows as the reply to Theo's request, as for any
//! other piece of writing.

use super::{Outside, claude};
use serde_json::Value;
use shared::*;
use std::io::{BufRead, BufReader, Read, Write};
use system::RootIn;

impl Outside {
    /// Have the model for study aids write one piece. Its words go to Theo as they come; then
    /// the whole piece, what it cost and which model wrote it, or why it could not be written.
    pub fn write_aloud(&self, request: WritingRequest) {
        let to_theo = self.to_theo.clone();
        let model = match request.kind {
            WritingKind::ShortVersion | WritingKind::FindPassage => self.models.small.clone(),
            WritingKind::ChapterSummary | WritingKind::Explanation | WritingKind::Introduction => self.models.notes.clone(),
        };
        let work = self.work.clone();
        std::thread::spawn(move || {
            let id = request.id;
            let words = |text: &str| {
                let _ = to_theo.send(RootIn::WriterWords(WritingWords { id, text: text.to_string() }));
            };
            let mut c = claude();
            c.current_dir(&work).args(["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages"]).args(["--model", &model, "--system-prompt", &request.instructions]).args(["--tools", "", "--strict-mcp-config", "--no-session-persistence"]);
            let result = (|| {
                let mut child = c.spawn().map_err(|e| format!("The model could not be started: {e}"))?;
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(request.passages.as_bytes());
                }
                let (stdout, mut stderr) = (child.stdout.take().expect("the model's output"), child.stderr.take().expect("the model's errors"));
                // What has been sent on so far, what the model said in whole messages, and its last word on the matter.
                let (mut sent, mut said, mut ending) = (String::new(), String::new(), None);
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                    match v["type"].as_str() {
                        Some("stream_event") if v["event"]["delta"]["type"] == "text_delta" => {
                            let text = v["event"]["delta"]["text"].as_str().unwrap_or("");
                            sent.push_str(text);
                            words(text);
                        }
                        Some("assistant") => said.extend(v["message"]["content"].as_array().into_iter().flatten().filter_map(|b| b["text"].as_str())),
                        Some("result") => ending = Some(v),
                        _ => {}
                    }
                }
                let _ = child.wait();
                let Some(v) = ending else {
                    let mut why = String::new();
                    let _ = stderr.read_to_string(&mut why);
                    return Err(format!("The model gave no answer. {}", why.lines().last().unwrap_or("")));
                };
                // The piece is what the model says it is at the end; failing that, what it said on the way.
                let text = [v["result"].as_str().unwrap_or(""), &said, &sent].into_iter().find(|t| !t.trim().is_empty()).unwrap_or("").to_string();
                if v["is_error"].as_bool().unwrap_or(false) || text.trim().is_empty() {
                    return Err(if text.trim().is_empty() { "The model wrote nothing.".into() } else { text });
                }
                Ok(Written { text, cost_micros: (v["total_cost_usd"].as_f64().unwrap_or(0.0) * 1_000_000.0).round() as u64, model })
            })();
            let _ = to_theo.send(RootIn::WriterReply(WritingResult { id, result }));
        });
    }
}
