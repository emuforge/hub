//! Makes the API of every emulator's compatibility database:
//! `hub DATABASES OUT`. DATABASES has a folder for each, and OUT is served
//! as `/hub/`.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

mod docs;

use forge_lab::api::{Detail, Entry, Everything, Result as Found, Status, Summary};
use forge_lab::data::{self, Database};
use forge_lab::report::{Stage, Who};
use serde::Serialize;

/// The most results shown of a title. All of them stay in the database.
const RESULTS: usize = 20;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [databases, out] = &args[..] else {
        eprintln!("usage: hub DATABASES OUT");
        return ExitCode::from(2);
    };
    match run(Path::new(databases), Path::new(out)) {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

fn run(databases: &Path, out: &Path) -> Result<String, String> {
    let mut folders = Vec::new();
    for entry in fs::read_dir(databases).map_err(|e| format!("{}: {e}", databases.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.join("emulator.json").is_file() {
            folders.push(path);
        }
    }
    folders.sort();
    let mut all = BTreeMap::new();
    for folder in folders {
        // One emulator's bad database does not take the others down, but
        // it must not go unseen either: the run fails, and what was
        // published last stays.
        let db = data::load(&folder)
            .map_err(|wrong| format!("{}:\n{}", folder.display(), wrong.join("\n")))?;
        let id = db.emulator.id.clone();
        if all.insert(id.clone(), everything(&db)).is_some() {
            return Err(format!("{}: another database is about {id}", folder.display()));
        }
    }
    let all: Vec<Everything> = all.into_values().collect();
    let api = out.join("api/v1");
    for e in &all {
        let dir = api.join(&e.summary.emulator.id);
        for title in &e.titles {
            write(&dir.join("titles").join(format!("{}.json", title.entry.id)), title)?;
        }
        write(&dir.join("titles.json"), &e.titles.iter().map(|t| &t.entry).collect::<Vec<_>>())?;
    }
    write(&api.join("emulators.json"), &all.iter().map(|e| &e.summary).collect::<Vec<_>>())?;
    write(&api.join("site.json"), &all)?;
    let titles: usize = all.iter().map(|e| e.titles.len()).sum();
    let (date, time) = forge_lab::report::now();
    let status = Status {
        made: format!("{date}T{time}Z"),
        emulators: all.len(),
        titles,
        batches: all.iter().map(|e| e.summary.batches).sum(),
        updated: all.iter().filter_map(|e| e.summary.updated.clone()).max(),
    };
    write(&api.join("status.json"), &status)?;
    let openapi = forge_lab::api::openapi(SERVER);
    write(&api.join("openapi.json"), &openapi)?;
    // A title with results, to link to a real file of each endpoint
    let example = all.iter().find_map(|e| {
        let t = e.titles.iter().find(|t| !t.results.is_empty())?;
        Some((e.summary.emulator.id.clone(), t.entry.id.clone()))
    });
    let examples = |path: &str| {
        example
            .as_ref()
            .map(|(emulator, id)| path.replace("{emulator}", emulator).replace("{id}", id))
    };
    let index = docs::page(&openapi, &status, &examples);
    fs::write(out.join("index.html"), index).map_err(|e| e.to_string())?;
    Ok(format!("{} emulators, {titles} titles", all.len()))
}

/// Where the API is served.
const SERVER: &str = "https://emuforge.org/hub/api/v1";

fn write(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let fail = |e: String| format!("{}: {e}", path.display());
    let text = serde_json::to_vec(value).map_err(|e| fail(e.to_string()))?;
    let dir = path.parent().unwrap_or(path);
    fs::create_dir_all(dir).and_then(|()| fs::write(path, text)).map_err(|e| fail(e.to_string()))
}

fn everything(db: &Database) -> Everything {
    let mut results: BTreeMap<&str, Vec<Found>> = BTreeMap::new();
    for batch in db.batches.iter().rev() {
        for run in &batch.runs {
            results.entry(&run.title).or_default().push(Found {
                batch: batch.id.clone(),
                date: batch.date.clone(),
                commit: batch.commit.clone(),
                host: batch.host.clone(),
                run: run.clone(),
            });
        }
    }
    let mut pictures: BTreeMap<&str, Vec<Release>> = BTreeMap::new();
    let shown = db.shown();
    for batch in db.batches.iter().rev() {
        for run in &batch.runs {
            let folder = run.folder();
            if run.pictures > 0 && shown.get(&folder).is_some_and(|(b, _)| b.id == batch.id) {
                let of_run = data::chosen(run.pictures.into())
                    .map(|n| format!("{}media/{folder}/{n}", db.emulator.media))
                    .collect();
                pictures.entry(&run.title).or_default().push((folder, of_run));
            }
        }
    }
    let mut titles: Vec<Detail> = db
        .titles
        .values()
        .map(|title| {
            let results = results.remove(title.id.as_str()).unwrap_or_default();
            let pictures = pictures.remove(title.id.as_str()).unwrap_or_default();
            let pictures = of_one_release(&results, pictures);
            let newest = results.first().map(|r| &r.run);
            let entry = Entry {
                id: title.id.clone(),
                name: title.name.clone(),
                aliases: title.aliases.clone(),
                publisher: title.publisher.clone(),
                stage: stage(&results),
                outcome: newest.map(|run| run.outcome),
                reason: newest.map(|run| run.reason.clone()).unwrap_or_default(),
                broke: broke(&results),
                // The first one that the title's page shows.
                picture: pictures.first().cloned(),
                // A front end shows none of its pictures from anywhere when they may not be.
                pictures: title.pictures,
                date: results.first().map(|r| r.date.clone()),
            };
            let results = results.into_iter().take(RESULTS).collect();
            Detail { entry, known: title.known.clone(), pictures, results }
        })
        .collect();
    titles.sort_by_key(|t| (t.entry.name.to_lowercase(), t.entry.id.clone()));
    let count = |test: fn(&Entry) -> bool| titles.iter().filter(|t| test(&t.entry)).count();
    let newest = db.batches.last();
    let summary = Summary {
        emulator: db.emulator.clone(),
        titles: titles.len(),
        tested: count(|e| e.stage.is_some()),
        lasted: count(|e| {
            e.stage > Some(Stage::Nothing)
                && e.outcome == Some(forge_lab::report::Outcome::Running)
                && !e.broke
        }),
        broke: count(|e| e.broke),
        batches: db.batches.len(),
        updated: newest.map(|b| b.date.clone()),
        commit: newest.map(|b| b.commit.clone()),
    };
    Everything { summary, titles }
}

/// A release's folder, and its pictures.
type Release = (String, Vec<String>);

/// The pictures of the release that got furthest, or else of the first one here. Releases of a
/// title mostly look the same, so the pictures of all of them looked like the same ones twice.
fn of_one_release(results: &[Found], releases: Vec<Release>) -> Vec<String> {
    let furthest = |(folder, _): &Release| {
        results.iter().filter(|r| r.run.folder() == *folder).map(|r| r.run.stage).max()
    };
    // The last of several that are equal would win.
    let best = releases.into_iter().rev().max_by_key(furthest);
    best.map(|(_, pictures)| pictures).unwrap_or_default()
}

/// The runs that can be compared with each other: those of one release, backend and kind of
/// host. `results` has the newest first, and so does each group.
fn alike(results: &[Found]) -> Vec<Vec<&Found>> {
    let mut groups = BTreeMap::<_, Vec<&Found>>::new();
    for r in results {
        let key = (r.run.folder(), &r.run.backend, &r.host.os, &r.host.arch);
        groups.entry(key).or_default().push(r);
    }
    groups.into_values().collect()
}

/// Whether the newest of runs that are alike did worse than the one before it. **What a person
/// played counts until a newer run proves that it broke:** no picture, or no longer running.
/// A person's session that stopped after its game showed a picture proves nothing of the kind,
/// as a person plays far longer than a sweep runs a game, and what they found is an issue.
fn worse(runs: &[&Found]) -> bool {
    matches!(runs, [newest, before, ..] if newest.run.broke_since(&before.run)
        && !(newest.run.method == Who::Person && newest.run.stage > Stage::Nothing))
}

/// Whether any release of a title did worse in its newest run than in the one before, on the
/// same backend and kind of host. Another release that still runs does not hide it.
fn broke(results: &[Found]) -> bool {
    alike(results).iter().any(|runs| worse(runs))
}

/// How far a title gets: the furthest of its runs, since not every run
/// measures its controls, or has somebody who saw its game. Of runs that are
/// alike and got worse, only the newest counts.
fn stage(results: &[Found]) -> Option<Stage> {
    let groups = alike(results);
    let counted = groups.iter().flat_map(|runs| if worse(runs) { &runs[..1] } else { &runs[..] });
    counted.map(|r| r.run.stage).max()
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_lab::data::{Host, Run};
    use forge_lab::report::Outcome;

    fn found(stage: Stage, outcome: Outcome) -> Found {
        Found {
            batch: "b".into(),
            date: "2026-01-01".into(),
            commit: "0123456789ab".into(),
            host: Host {
                os: "linux".into(),
                arch: "x86_64".into(),
                cpu: String::new(),
                gpu: String::new(),
            },
            run: Run {
                title: "1".into(),
                release: "1".into(),
                backend: "kvm".into(),
                method: Who::Unattended,
                stage,
                outcome,
                reason: String::new(),
                seconds: 45.0,
                first_picture: None,
                scenes: 1,
                control: None,
                vouched: None,
                movie: None,
                pictures: 0,
            },
        }
    }

    #[test]
    fn a_run_nobody_watched_does_not_lower_what_an_agent_reached() {
        let sweep = found(Stage::Picture, Outcome::Running);
        let agent = found(Stage::InGame, Outcome::Running);
        assert_eq!(stage(&[sweep.clone(), agent.clone()]), Some(Stage::InGame));
        assert_eq!(stage(&[agent, sweep]), Some(Stage::InGame));
        assert_eq!(stage(&[]), None);
    }

    #[test]
    fn what_a_person_played_counts_until_a_newer_run_proves_that_it_broke() {
        let person = |stage, outcome| {
            let mut found = found(stage, outcome);
            (found.run.method, found.run.vouched) = (Who::Person, Some(Who::Person));
            found
        };
        let played = person(Stage::Playable, Outcome::Running);
        let sweep = found(Stage::Picture, Outcome::Running);
        assert_eq!(stage(&[sweep.clone(), played.clone()]), Some(Stage::Playable));
        assert!(!broke(&[sweep.clone(), played.clone()]));
        // A sweep after it in which it stops, or shows nothing, proves that it broke.
        for newer in
            [found(Stage::Picture, Outcome::Fatal), found(Stage::Nothing, Outcome::Running)]
        {
            assert_eq!(stage(&[newer.clone(), played.clone()]), Some(newer.run.stage));
            assert!(broke(&[newer, played.clone()]));
        }
        // A person who saw it stop after an hour of play did not see it break.
        let stopped = person(Stage::InGame, Outcome::Fatal);
        assert!(!broke(&[stopped.clone(), sweep.clone()]));
        assert_eq!(stage(&[stopped, sweep.clone()]), Some(Stage::InGame));
        // Nor one who saw no picture at all: that is a run that broke.
        assert!(broke(&[person(Stage::Nothing, Outcome::Running), sweep]));
    }

    #[test]
    fn a_title_that_broke_is_where_its_newest_run_says() {
        let fine = found(Stage::InGame, Outcome::Running);
        let black = found(Stage::Nothing, Outcome::Running);
        let fatal = found(Stage::Picture, Outcome::Fatal);
        assert_eq!(stage(&[black, fine.clone()]), Some(Stage::Nothing));
        assert!(broke(&[fatal.clone(), fine.clone()]));
        assert!(!broke(&[fine, fatal.clone()]) && !broke(&[fatal]));
    }

    #[test]
    fn a_release_that_broke_is_not_hidden_by_another_one_that_runs() {
        let run = |release: &str, stage, outcome| {
            let mut found = found(stage, outcome);
            found.run.release = release.into();
            found
        };
        let europe = run("europe", Stage::InGame, Outcome::Running);
        let usa = run("usa", Stage::Playable, Outcome::Running);
        let stops = run("usa", Stage::Picture, Outcome::Fatal);
        // In either order, as a batch has both. What the others reached still counts.
        for newest in [[europe.clone(), stops.clone()], [stops.clone(), europe.clone()]] {
            let results = [&newest[..], &[europe.clone(), usa.clone()]].concat();
            assert!(broke(&results));
            assert_eq!(stage(&results), Some(Stage::InGame));
        }
        // It runs again in a later batch, and two releases are not compared with each other.
        assert!(!broke(&[usa.clone(), europe.clone(), stops.clone(), usa]));
        assert!(!broke(&[stops, europe]));
    }

    #[test]
    fn a_title_has_the_pictures_of_the_release_that_got_furthest_and_of_no_other() {
        let run = |release: &str, stage| {
            let mut found = found(stage, Outcome::Running);
            found.run.release = release.into();
            found
        };
        // The newest run of the second release says less than its older one.
        let results = [
            run("a", Stage::Responds),
            run("b", Stage::Picture),
            run("c", Stage::Responds),
            run("b", Stage::InGame),
        ];
        let shown = |names: &[&str]| {
            let releases = names.iter().map(|name| {
                (
                    run(name, Stage::Nothing).run.folder(),
                    vec![format!("{name}0"), format!("{name}1")],
                )
            });
            of_one_release(&results, releases.collect())
        };
        assert_eq!(shown(&["a", "b", "c"]), ["b0", "b1"]);
        assert_eq!(shown(&["c", "a"]), ["c0", "c1"], "the first of those that are equal");
        assert!(shown(&[]).is_empty());
    }

    #[test]
    fn another_kind_of_host_is_not_compared() {
        let fine = found(Stage::Picture, Outcome::Running);
        let mut other = found(Stage::Nothing, Outcome::Fatal);
        other.host.arch = "aarch64".into();
        assert!(!broke(&[other, fine.clone()]));
        let mut translator = found(Stage::Nothing, Outcome::Fatal);
        translator.run.backend = "x64".into();
        assert!(!broke(&[translator, fine]));
    }
}
