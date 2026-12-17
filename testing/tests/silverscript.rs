//! The check of a crate's checked-in Silverscript reports what to check in.
//!
//! The sources are a copy of this crate's fixture contract, `contracts/open.ag`, in a fresh folder,
//! so the check finds no `generated` folder beside them.

use std::{fs, panic, path::Path};

use kaa_devkit_argent::Contracts;
use kaa_testing::assert_silverscript_current;

/// What the check reports for `contracts`: the message of its panic.
fn report(contracts: &Contracts) -> String {
    let caught = panic::catch_unwind(|| assert_silverscript_current(contracts, &["Open.sil"]));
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

    // Missing: the report holds the file. Written as reported, the check passes.
    let text = reported(&report(&contracts), &file).to_string();
    assert!(text.contains("contract Open("), "{text}");
    fs::create_dir(work.path().join("generated")).unwrap();
    fs::write(&file, &text).unwrap();
    assert_silverscript_current(&contracts, &["Open.sil"]);

    // Stale: the report holds the same text again.
    fs::write(&file, text.replacen("contract Open(", "contract Other(", 1)).unwrap();
    assert_eq!(reported(&report(&contracts), &file), text);
}
