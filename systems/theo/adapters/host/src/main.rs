//! `theo`: the program that runs Theo.
//!
//!     theo serve [--data DIR] [--state DIR] [--listen ADDRESS] [--web DIR] [--instructions FILE] [--skill FILE] [--countries FILE]
//!     theo intros write [--data DIR] [--state DIR] BOOK...   (with Theo stopped)
//!     theo st-server --port N --key KEY          (started by the AI agent, not by a person)
//!
//! `--data` is the folder with the library's index (default `data`). `--state` is where Theo's own
//! state is kept (default `state`): the store's file, and a folder for the agent. `--listen` is
//! the address for browsers (default `127.0.0.1:8088`, this machine only). `--web` is the built
//! front end to serve (the original Theo's `web/dist`); without it only the set-up page is shown.
//! `--instructions` is a file of instructions for the agent (the original's `study/CLAUDE.md`);
//! without it the agent has a short text of the host's own. `--skill` is the original's
//! `research-question` skill (`study/.claude/skills/research-question/SKILL.md`), given to the
//! agent as a skill of the Claude program; without it the agent is told to do that work itself.
//! `--countries` is DB-IP's country database, as the original keeps it (default
//! `dbip-country-lite.csv.gz` in the `--data` folder); without it no country is known, and nobody
//! is refused for where they are. What readers send as feedback is also written, for the
//! developer, to `feedback.md` in the `--state` folder, as the original writes it in its data folder.
//!
//! `theo intros write` has the books' introductions written ahead of time, for the Bible reader,
//! as the original's `theo intros write` does: readers never have one written. It is asked as the
//! owner, of the same part that keeps them, and needs the state file to itself.

mod core;
mod countries;
mod outside;
mod st;
mod lookups;
mod door;
mod door_accounts;
mod door_admin;
mod door_aids;
mod door_books;
mod door_guard;
mod door_library;
mod door_names;
mod door_owner;
mod door_pictures;
mod door_public;
mod http;
mod own_page;
mod status;

use std::path::PathBuf;

fn option(args: &[String], name: &str, default: &str) -> String {
    args.iter().position(|a| a == name).and_then(|at| args.get(at + 1)).cloned().unwrap_or_else(|| default.to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match args.first().map(String::as_str) {
        Some("serve") => serve(&args),
        Some("intros") if args.get(1).is_some_and(|a| a == "write") => intros(&args[2..]),
        Some("st-server") => st::serve(option(&args, "--port", "0").parse().unwrap_or(0), &option(&args, "--key", "")),
        _ => Err("usage: theo serve [--data DIR] [--state DIR] [--listen ADDRESS]".to_string()),
    };
    if let Err(why) = done {
        eprintln!("theo: {why}");
        std::process::exit(1);
    }
}

/// Write the introductions to these books, one after another, and say how each went.
fn intros(args: &[String]) -> Result<(), String> {
    let books: Vec<&String> = args.iter().enumerate().filter(|(i, a)| !a.starts_with("--") && (*i == 0 || !args[i - 1].starts_with("--"))).map(|(_, a)| a).collect();
    if books.is_empty() {
        return Err("usage: theo intros write [--data DIR] [--state DIR] BOOK...".into());
    }
    let (theo, _) = start(args)?;
    let mut failed = false;
    for book in books {
        let (book, owner) = (book.clone(), shared::Reader { id: 0, owner: true });
        let op = shared::IntroductionOp::Write { book: book.clone() };
        match theo.other(|id, now| system::RootIn::IntroductionRequests(shared::IntroductionRequest { id, now, reader: owner, op })) {
            Ok(shared::Answer::Study(shared::StudyAnswer::Aid(aid))) => println!("{book}: written, {} words", aid.text.split_whitespace().count()),
            Ok(_) => println!("{book}: written"),
            Err(why) => {
                println!("{book}: failed ({why})");
                failed = true;
            }
        }
    }
    if failed { Err("some introductions were not written".into()) } else { Ok(()) }
}

/// Theo, started from its library and its state file, with the outside it asks for work.
fn start(args: &[String]) -> Result<(std::sync::Arc<core::Theo>, PathBuf), String> {
    let absolute = |p: String| std::path::absolute(&p).map_err(|e| format!("{p}: {e}"));
    let (data, state) = (absolute(option(args, "--data", "data"))?, absolute(option(args, "--state", "state"))?);
    std::fs::create_dir_all(&state).map_err(|e| format!("could not make {}: {e}", state.display()))?;

    let countries = option(args, "--countries", &data.join(countries::NAME).to_string_lossy());
    let _ = countries::FILE.set(absolute(countries)?);
    let _ = door_library::FEEDBACK_FILE.set(state.join("feedback.md"));
    let (library_at, state_file, without_unknown) = (data.clone(), state.join("theo-state.db"), args.iter().any(|a| a == "--without-unknown-parts"));
    let open = move || {
        let mut library = theo_library::IndexLibrary::open(&library_at)?;
        println!("theo: the library is build {}", library.build_id());
        // The agent's `topic` and `search --rerank` ask Jev, as the original's do, when there is a key.
        let jev = theo_library::jev::Settings::from_env();
        match jev.credentials.key() {
            Ok(_) => println!("theo: the agent's topic and search --rerank ask Jev"),
            Err(why) => println!("theo: Jev cannot be asked yet ({why}); topic and search --rerank do without it and say so"),
        }
        library.ask_jev(jev);
        // Search by meaning reads its vectors and model now, so that the first search waits for nothing.
        let began = std::time::Instant::now();
        match library.meaning() {
            Some(m) => println!("theo: search by meaning is ready ({} MB, read in {:.1} s)", m.size() / 1_000_000, began.elapsed().as_secs_f64()),
            None => println!("theo: search is by words only (the vectors or the model are not in the library's folder, or are of another build)"),
        }
        let store = theo_store::Store::open(&state_file)?;
        // The state file was in another layout than this Theo declares, and has been moved to it.
        for moved in store.moved() {
            println!("theo: the state file was laid out anew. {moved}");
        }
        let mut sys = system::System::new(Box::new(library));
        let loaded = store.load(&mut sys)?;
        // State kept for a part this Theo does not have means a part was renamed or removed. What it
        // held is not in the running system, so a person must look before anyone is served.
        if !loaded.unknown.is_empty() && !without_unknown {
            return Err(format!("the state file holds parts this Theo does not have: {}. Start with --without-unknown-parts to serve without them.", loaded.unknown.join(", ")));
        }
        println!("theo: {} parts were given back what they held", loaded.restored.len());
        Ok((sys, store))
    };

    let models = outside::Models {
        agent: std::env::var("THEO_AGENT_MODEL").unwrap_or_else(|_| "claude-sonnet-5-5".into()),
        small: std::env::var("THEO_SMALL_MODEL").unwrap_or_else(|_| "claude-haiku-5-5".into()),
        notes: std::env::var("THEO_NOTES_MODEL").unwrap_or_else(|_| "claude-sonnet-5-5".into()),
    };
    let work = state.join("agent");
    let theo = core::Theo::start(open, move |to_theo| outside::Outside::new(to_theo, models, work))?;
    Ok((theo, state))
}

fn serve(args: &[String]) -> Result<(), String> {
    let (theo, state) = start(args)?;
    // The agent's instructions, if a file of them is given: the original Theo's `study/CLAUDE.md`.
    let study = match args.iter().position(|a| a == "--instructions").and_then(|at| args.get(at + 1)) {
        Some(file) => Some(std::fs::read_to_string(file).map_err(|e| format!("could not read the instructions in {file}: {e}"))?),
        None => None,
    };
    let _ = st::STUDY.set(study);
    // The original's `research-question` skill, if its file is given: put where the Claude
    // program looks for a folder's own skills, in the folder the agent runs in.
    let skill = match args.iter().position(|a| a == "--skill").and_then(|at| args.get(at + 1)) {
        Some(file) => {
            let text = std::fs::read_to_string(file).map_err(|e| format!("could not read the skill in {file}: {e}"))?;
            let folder = state.join("agent/.claude/skills/research-question");
            std::fs::create_dir_all(&folder).and_then(|_| std::fs::write(folder.join("SKILL.md"), &text)).map_err(|e| format!("could not put the skill in {}: {e}", folder.display()))?;
            Some(text)
        }
        None => None,
    };
    let _ = st::SKILL.set(skill);
    // The built front end, if there is one: the original Theo's `web/dist`.
    let web = args.iter().position(|a| a == "--web").and_then(|at| args.get(at + 1)).map(PathBuf::from);
    if let Some(web) = &web {
        if !web.join("index.html").is_file() {
            return Err(format!("{} has no index.html: build the front end first, or leave --web out", web.display()));
        }
    }
    let _ = door_public::WEB.set(web.clone());
    http::serve(theo, http::Site { web }, &option(args, "--listen", "127.0.0.1:8088"), 16, door::door)
}
