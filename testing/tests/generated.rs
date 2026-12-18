//! The check of what a crate checks in of the compiler's output reports what to check in, and what
//! this crate checks in of its own fixture, the open controller, is current.
//!
//! For the report, the sources are a copy of the fixture contract, `contracts/open.ag`, in a fresh
//! folder, so the check finds no `generated` folder beside them.

use std::{fs, panic, path::Path};

use kaa_testing::{Contracts, assert_generated_current};

/// What the check reports for `contracts`: the message of its panic.
fn report(contracts: &Contracts) -> String {
    let caught = panic::catch_unwind(|| assert_generated_current(contracts, &["Open.sil"]));
    *caught.unwrap_err().downcast::<String>().unwrap()
}

/// The text `report` holds for the file at `path`: what stands between the line that names the file
/// and the end line.
fn reported<'a>(report: &'a str, path: &Path) -> &'a str {
    let start = format!("----- {} -----\n", path.display());
    let from = report.find(&start).unwrap() + start.len();
    let to = from + report[from..].find("----- end -----").unwrap();
    &report[from..to]
}

#[test]
fn a_missing_or_stale_file_is_reported_with_what_the_compiler_writes() {
    // With the variable set the check writes the files itself and has nothing to report.
    if std::env::var_os("KAA_UPDATE_GENERATED").is_some() {
        return;
    }
    let work = tempfile::tempdir().unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts/open.ag");
    fs::copy(source, work.path().join("open.ag")).unwrap();
    // The sources of a crate are named by a path that lives as long as the program.
    let folder: &'static str = work.path().to_str().unwrap().to_string().leak();
    let contracts = Contracts { folder, sources: &["open.ag"] };
    let file = work.path().join("generated").join("Open.sil");
    let artifact = work.path().join("generated").join("artifact.json");

    // Missing: the report holds both files. Written as reported, the check passes.
    let missing = report(&contracts);
    let text = reported(&missing, &file).to_string();
    assert!(text.contains("contract Open("), "{text}");
    let json = reported(&missing, &artifact).to_string();
    assert!(json.contains(APP), "{json}");
    fs::create_dir(work.path().join("generated")).unwrap();
    fs::write(&file, &text).unwrap();
    fs::write(&artifact, &json).unwrap();
    assert_generated_current(&contracts, &["Open.sil"]);

    // Stale: the report holds the text of the one file that differs, and not the other.
    fs::write(&file, text.replacen("contract Open(", "contract Other(", 1)).unwrap();
    let stale = report(&contracts);
    assert_eq!(reported(&stale, &file), text);
    assert!(!stale.contains(&artifact.display().to_string()), "{stale}");
    fs::write(&file, &text).unwrap();

    // An artifact that differs only in where its sources were is current. One that differs in
    // anything else is stale.
    let moved = json.replacen("\"root\": \"", "\"root\": \"elsewhere", 1);
    assert_ne!(moved, json);
    fs::write(&artifact, &moved).unwrap();
    assert_generated_current(&contracts, &["Open.sil"]);
    fs::write(&artifact, json.replacen(APP, "\"app\": \"Other\"", 1)).unwrap();
    let stale = report(&contracts);
    assert_eq!(reported(&stale, &artifact), json);
    assert!(!stale.contains(&file.display().to_string()), "{stale}");
}

/// Set `KAA_UPDATE_GENERATED=1` to rewrite `contracts/generated/` instead of comparing against it.
#[test]
fn the_generated_files_are_current() {
    assert_generated_current(&CONTRACTS, &["Open.sil"]);
}

/// The line of the fixture's artifact that names its app.
const APP: &str = "\"app\": \"KaaOpenType\"";

/// The Argent source of the open controller.
const CONTRACTS: Contracts =
    Contracts { folder: concat!(env!("CARGO_MANIFEST_DIR"), "/contracts"), sources: &["open.ag"] };
