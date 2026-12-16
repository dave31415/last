//! `theo`: the program that runs Theo.
//!
//!     theo serve [--data DIR] [--state DIR] [--listen ADDRESS] [--web DIR] [--instructions FILE]
//!     theo st-server --data DIR --owner 0|1      (started by the AI agent, not by a person)
//!
//! `--data` is the folder with the library's index (default `data`). `--state` is where Theo's own
//! state is kept (default `state`): the store's file, and a folder for the agent. `--listen` is
//! the address for browsers (default `127.0.0.1:8088`, this machine only). `--web` is the built
//! front end to serve (the original Theo's `web/dist`); without it only the set-up page is shown.
//! `--instructions` is a file of instructions for the agent (the original's `study/CLAUDE.md`);
//! without it the agent has a short text of the host's own.

mod core;
mod outside;
mod st;
mod door;
mod door_admin;
mod door_aids;
mod door_books;
mod door_guard;
mod door_library;
mod door_names;
mod door_owner;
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
        Some("st-server") => st::serve(&PathBuf::from(option(&args, "--data", "data")), option(&args, "--owner", "0") == "1"),
        _ => Err("usage: theo serve [--data DIR] [--state DIR] [--listen ADDRESS]".to_string()),
    };
    if let Err(why) = done {
        eprintln!("theo: {why}");
        std::process::exit(1);
    }
}

fn serve(args: &[String]) -> Result<(), String> {
    let absolute = |p: String| std::path::absolute(&p).map_err(|e| format!("{p}: {e}"));
    let (data, state) = (absolute(option(args, "--data", "data"))?, absolute(option(args, "--state", "state"))?);
    std::fs::create_dir_all(&state).map_err(|e| format!("could not make {}: {e}", state.display()))?;

    let (library_at, state_file, without_unknown) = (data.clone(), state.join("theo-state.db"), args.iter().any(|a| a == "--without-unknown-parts"));
    let open = move || {
        let library = theo_library::IndexLibrary::open(&library_at)?;
        println!("theo: the library is build {}", library.build_id());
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
    let theo = core::Theo::start(open, move |to_theo| outside::Outside::new(to_theo, models, data, work))?;
    // The agent's instructions, if a file of them is given: the original Theo's `study/CLAUDE.md`.
    let study = match args.iter().position(|a| a == "--instructions").and_then(|at| args.get(at + 1)) {
        Some(file) => Some(std::fs::read_to_string(file).map_err(|e| format!("could not read the instructions in {file}: {e}"))?),
        None => None,
    };
    let _ = st::STUDY.set(study);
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
