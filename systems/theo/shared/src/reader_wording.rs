// The fixed wording the agent is told about a reader, chosen by the reader's settings.
//
// COPIED from the original Theo, whose snapshot and licence are in this repository under
// `repos/theo` (`COPIED_FROM.md`, `LICENSE`). The texts are those of its `study/reader.yaml`
// (not in the snapshot; taken from the original at commit f6f9820), of `src/theo/chat/options.py`
// (READER and the note on texts that stand in) and of `src/theo/reader/prefs.py`; the shelf
// names are the `prompt` lines of its `catalog.yaml`. The original is Copyright (c) 2026 Dryfe
// Sands, LLC, all rights reserved: that licence travels with this copy, and nothing here grants
// any right to use it apart from the original.
//
// It is data, kept here as constants because a part reads nothing from outside and the wording
// decides what a model is told. Ids and labels are those of the Settings page. It is in the shared
// crate because more than one part chooses among it: `briefing` (what the agent is told),
// `chats` (the settings shown under each answer) and `verse_explanations` (what the writer of a
// quick explanation is told). Like every helper here, it is pure: the settings only choose.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use crate::Settings;

/// (id, label on the Settings page, text added).
pub type Choice = (&'static str, &'static str, &'static str);

pub const READER: &str = "# Who you are answering

The reader is a member of the church using Theo, not a developer. Answer in the terms of the
library and its books only: never mention commands, tools, node IDs, files, the index, Claude Code,
or how Theo works inside. If something can't be found, say so plainly (\"the library has nothing on
this\") rather than describing the search. Cite as usual.";

pub const AUDIENCES: [Choice; 7] = [
    ("christian", "A Christian who wants to understand the faith better", ""),
    ("other", "Other", ""),
    ("child", "A child, with a parent", "The reader is a child, reading with a parent. Use short sentences and everyday words, and keep the answer short. Where a children's catechism answers the question, start there: the Catechism for Young Children, or under another lens that tradition's own catechism if the library has it. Treat hard subjects (hell, judgment, death, violence in Scripture) gently and briefly, and suggest talking them over with a parent. Keep citations, but few."),
    ("young", "A young person", "The reader is a young person, roughly 12 to 18. Write clearly and directly, without talking down. Explain theological terms the first time, use a concrete example where it helps, and keep the answer fairly short."),
    ("student", "A student of theology, or a serious reader", "The reader studies theology. Use the technical vocabulary freely, set out the historical positions and the arguments for them, and give the Latin, Greek or Hebrew where it matters."),
    ("pastor", "A pastor or teacher", "The reader is a pastor or teacher. Use the technical vocabulary, give the exegetical reasoning, and where it helps, note what bears on preaching or teaching the point."),
    ("exploring", "Exploring, and not a Christian", "The reader is exploring and isn't a Christian. Assume no shared belief and explain any church language. Set out what Christians believe and why, in their own words, without pressing the reader to agree. Hard questions are welcome: answer them directly."),
];

/// (id, label, text). `own` has {name} and {standards} filled in from the reader's tradition.
pub const LENSES: [Choice; 3] = [
    ("reformed", "Reformed theology", ""),
    ("balanced", "Balanced Christianity", "**This reader's lens: Balanced Christianity.** Lean towards what Christians broadly hold in common: Scripture and the ecumenical creeds (Apostles', Nicene, Chalcedon) lead. Where the traditions differ, give each main position in its own words, without ranking them, and attribute each (\"Reformed theology holds…\", \"Catholic teaching is…\"). The Westminster Standards are cited as the Reformed position."),
    ("own", "My own tradition", "**This reader's lens: {name}.** Lean towards {name} teaching: its standards ({standards}) are the reference point, and where the library's Reformed sources differ, say so fairly."),
];

/// A church background: (id, label, name in a sentence, its standards, whether it is the
/// tradition answers centre on unless told otherwise). One with neither standards nor that is
/// not a tradition answers can centre on.
pub struct Tradition {
    pub id: &'static str,
    pub label: &'static str,
    pub name: &'static str,
    pub standards: &'static str,
    pub reformed: bool,
}

const fn tradition(id: &'static str, label: &'static str, name: &'static str, standards: &'static str) -> Tradition {
    Tradition { id, label, name, standards, reformed: false }
}

pub const TRADITIONS: [Tradition; 14] = [
    Tradition { id: "presbyterian", label: "Presbyterian or Reformed", name: "Presbyterian and Reformed", standards: "", reformed: true },
    tradition("reformed-baptist", "Reformed Baptist", "Reformed Baptist", "the Second London Baptist Confession (1689)"),
    tradition("baptist", "Baptist or evangelical", "Baptist and evangelical", "Baptist confessions such as the Second London (1689) and the New Hampshire Confession"),
    tradition("anglican", "Anglican or Episcopal", "Anglican", "the Thirty-Nine Articles, the Book of Common Prayer and the Homilies"),
    tradition("lutheran", "Lutheran", "Lutheran", "the Book of Concord, with the Augsburg Confession and Luther's Small and Large Catechisms"),
    tradition("methodist", "Methodist or Wesleyan", "Methodist and Wesleyan", "the Articles of Religion, and Wesley's Sermons and Notes on the New Testament"),
    tradition("pentecostal", "Pentecostal or charismatic", "Pentecostal and charismatic", "Pentecostal statements of faith, such as the Assemblies of God Statement of Fundamental Truths"),
    tradition("catholic", "Roman Catholic", "Roman Catholic", "the councils, including Trent and Vatican II, and the Catechism of the Catholic Church"),
    tradition("orthodox", "Eastern Orthodox", "Eastern Orthodox", "the seven ecumenical councils, the Fathers, and confessions such as Dositheus and Philaret's catechism"),
    tradition("other", "Other", "another tradition", ""),
    tradition("non-christian", "Non-Christian", "not a Christian", ""),
    tradition("none", "No church background", "no church background", ""),
    tradition("unsure", "Not sure", "not sure", ""),
    tradition("private", "Prefer not to say", "not given", ""),
];

/// The reader holds a tradition other than the one answers centre on, or isn't a Christian.
pub const VOICE_OUTSIDE: &str = "The reader doesn't hold the tradition answers centre on. Attribute doctrinal claims (\"Reformed theology holds…\", \"the Westminster Confession teaches…\") rather than presenting one tradition's view as simply what Christians believe.";
/// The reader's own tradition differs from the lens. {name} is the tradition's.
pub const VOICE_BACKGROUND: &str = "The reader's own background is {name}. Where the answer differs from {name} teaching, note it briefly and fairly, without arguing the reader out of it.";

pub const BIBLES: [Choice; 2] = [
    ("kjv", "King James Version", ""),
    ("bsb", "Berean Standard Bible", "**This reader's Bible: the Berean Standard Bible (BSB).** When you quote a verse yourself, look it up in the BSB (`uv run st verse \"…\" -v bsb`) and cite it as `Rom. 3:24 (BSB)`. This changes only Scripture you bring in: quotations from an author, a confession or a catechism stay exactly as written, in that author's Bible, and when you discuss a verse an author argues from, keep the author's wording. When an argument turns on a word the BSB renders differently (Rom. 3:25 \"atoning sacrifice\", where the KJV and the Reformed writers have \"propitiation\"), show both and the Greek or Hebrew. If the BSB leaves a verse out (Acts 8:37, 1 John 5:7's Trinitarian clause), quote the KJV and say the BSB omits it."),
];

/// A shelf, and how the agent is told the reader favours it.
pub const SHELVES: [(&str, &str); 11] = [
    ("standards", "the standards (confessions, catechisms, church order)"),
    ("theology", "the systematic theologies and monographs"),
    ("commentaries", "the commentaries"),
    ("reference", "the reference works"),
    ("background", "biblical background (history, geography, customs and archaeology)"),
    ("apologetics", "apologetics"),
    ("fathers", "the Church Fathers"),
    ("history", "church history"),
    ("practical", "practical divinity"),
    ("ministry", "ministry"),
    ("sermons", "the sermons (Spurgeon)"),
];

pub const SHELVES_BEFORE: &str = "**Shelves the reader wants more of:** ";
pub const SHELVES_AFTER: &str = ". When they bear on the question, search them as well and draw on them where they help. This adds to the \"Which shelf leads\" table and the weight of sources; it doesn't replace them.";

pub const STAND_INS_HEAD: &str = "# Texts in this library";
pub const STAND_INS_BEFORE: &str = "Some works named in these instructions aren't available here; use the text listed in their place, with the same numbering";
pub const MISSING_BEFORE: &str = "These works named in these instructions aren't in this library at all: ";
pub const MISSING_AFTER: &str = ". Don't search for them or cite them. If the reader asks for one, say it isn't available here and answer from the library's other books.";

/// The kinds a note for the developers may have.
pub const NOTE_KINDS: [&str; 6] = ["slow-lookup", "user-unhappy", "author-missed", "tool-gap", "repeated-procedure", "data-problem"];

// ---------------------------------------------------------------- choosing among the wording

/// A reader's settings as choices among the fixed wording. A choice that is not known is the
/// default, as the original's: "christian", no church background, "reformed", "kjv".
pub struct Chosen {
    pub audience: &'static Choice,
    pub tradition: Option<&'static Tradition>,
    pub lens: &'static Choice,
    pub bible: &'static Choice,
    /// The shelves the reader wants more of, as the agent is told them, each once.
    pub shelves: Vec<&'static str>,
}

/// The value of the first settings row with one of these names.
fn row<'a>(settings: &'a Settings, names: &[&str]) -> &'a str {
    settings.0.iter().find(|(name, _)| names.contains(&name.as_str())).map(|(_, value)| value.trim()).unwrap_or("")
}

/// The choices a reader's settings name. A row may name a choice by the Settings page's key and
/// id (`audience`: `student`), as a browser sends them, or by its label and the label of the
/// choice (`About you`: `A student of theology, or a serious reader`), as they are shown under an
/// answer; so settings described once are chosen again the same.
pub fn chosen(settings: &Settings) -> Chosen {
    let find = |all: &'static [Choice], said: &str, default: usize| all.iter().find(|(id, label, _)| *id == said || *label == said).unwrap_or(&all[default]);
    let audience = find(&AUDIENCES, row(settings, &["audience", "About you"]), 0);
    let background = row(settings, &["tradition", "Background", "Church background"]);
    let tradition = TRADITIONS.iter().find(|t| t.id == background || t.label == background);
    // "My own tradition (Lutheran)" under an answer is the lens "own".
    let perspective = row(settings, &["lens", "Perspective", "Answers centre on"]);
    let lens = LENSES.iter().find(|(id, label, _)| *id == perspective || perspective.starts_with(label)).unwrap_or(&LENSES[0]);
    let bible = find(&BIBLES, row(settings, &["bible", "Bible"]), 0);
    let mut shelves: Vec<&'static str> = Vec::new();
    for said in row(settings, &["shelves", "More attention to"]).split(';').map(str::trim) {
        if let Some((_, prompt)) = SHELVES.iter().find(|(id, prompt)| *id == said || *prompt == said) {
            if !shelves.contains(prompt) {
                shelves.push(prompt);
            }
        }
    }
    Chosen { audience, tradition, lens, bible, shelves }
}

impl Chosen {
    /// A tradition, not "none" or "not sure".
    fn real(&self) -> bool {
        self.tradition.is_some_and(|t| !t.standards.is_empty() || t.reformed)
    }

    /// Which lens answers really lean towards: "own" only for a tradition with standards of its
    /// own; otherwise "balanced" or "reformed".
    pub fn leaning(&self) -> &'static str {
        match (self.lens.0, self.tradition) {
            ("own", Some(t)) if !t.standards.is_empty() => "own",
            ("balanced", _) => "balanced",
            _ => "reformed",
        }
    }

    /// "# The reader": who the reader is and what answers lean towards, or "" when the choices
    /// add nothing. `with_bible`: the Bible's own note too (a quick explanation leaves it out,
    /// as the original's does).
    pub fn section(&self, with_bible: bool) -> String {
        let mut parts: Vec<String> = vec![self.audience.2.to_string()];
        let leaning = self.leaning();
        match (leaning, self.tradition) {
            ("own", Some(t)) => parts.push(LENSES[2].2.replace("{name}", t.name).replace("{standards}", t.standards)),
            ("balanced", _) => parts.push(LENSES[1].2.to_string()),
            _ => {}
        }
        // The balanced lens already attributes every view.
        if leaning != "balanced" {
            let inside = leaning == "own" || self.tradition.is_some_and(|t| t.id == "presbyterian");
            if self.tradition.is_some_and(|t| t.id == "non-christian") || self.audience.0 == "exploring" || (self.real() && !inside) {
                parts.push(VOICE_OUTSIDE.to_string());
            }
            if let Some(t) = self.tradition.filter(|_| self.real() && !inside) {
                parts.push(VOICE_BACKGROUND.replace("{name}", t.name));
            }
        }
        if with_bible {
            parts.push(self.bible.2.to_string());
        }
        parts.retain(|p| !p.is_empty());
        if parts.is_empty() { String::new() } else { format!("# The reader\n\n{}", parts.join("\n\n")) }
    }

    /// The settings in the Settings page's own words, as the original shows them under each
    /// answer: about you, church background, what answers centre on, the Bible, and the shelves
    /// wanted more of if any. "My own tradition" says when answers fell back to Reformed theology.
    pub fn describe(&self) -> Settings {
        let mut lens = self.lens.1.to_string();
        if self.lens.0 == "own" {
            lens = format!("{lens} ({})", self.tradition.map_or("none chosen", |t| t.label));
            if self.leaning() != "own" && !self.tradition.is_some_and(|t| t.reformed) {
                lens = format!("{lens}, so {}", LENSES[0].1);
            }
        }
        let mut rows = vec![
            ("About you".to_string(), self.audience.1.to_string()),
            ("Church background".to_string(), self.tradition.map_or("Not set", |t| t.label).to_string()),
            ("Answers centre on".to_string(), lens),
            ("Bible".to_string(), self.bible.1.to_string()),
        ];
        if !self.shelves.is_empty() {
            rows.push(("More attention to".to_string(), self.shelves.join("; ")));
        }
        Settings(rows)
    }
}
