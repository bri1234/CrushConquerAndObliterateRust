//! Optional offline layout importer. Neither client links this binary.
mod container;
mod convert;
#[cfg(test)]
mod tests;

use cco_core::landscape::{Kind, Landscape};
use serde::Serialize;
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

/// One row per source, including failures. Paths are relative to the selected root.
#[derive(Serialize)]
struct Record {
    source: PathBuf,
    #[serde(flatten)]
    outcome: Outcome,
}

/// Successful exports are validated independently of failed neighbors.
#[derive(Serialize)]
#[serde(untagged)]
enum Outcome {
    Imported {
        map: PathBuf,
        width: u8,
        height: u8,
        starts: usize,
        oil: usize,
        ground_regions: Vec<usize>,
    },
    Failed {
        error: String,
    },
}

/// Discover mission and multiplayer containers without following directory links.
fn collect(root: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    if root.is_dir() {
        for entry in fs::read_dir(root)? {
            let item = entry?;
            if !item.file_type()?.is_symlink() {
                collect(&item.path(), files)?;
            }
        }
    } else if root.is_file()
        && root
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("lps") || s.eq_ignore_ascii_case("lpm"))
    {
        files.push(root.to_owned());
    }
    Ok(())
}

/// Write a new layout, then reopen the file through the standalone reader.
fn export(path: &Path, output: &Path) -> io::Result<Outcome> {
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(container::LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > container::LIMIT {
        return Err(container::invalid("input exceeds 32 MiB"));
    }
    let layout = convert::convert(&bytes)?;
    let mode = if path.extension().unwrap().eq_ignore_ascii_case("lpm") {
        "multiplayer"
    } else {
        "singleplayer"
    };
    let map = Path::new(mode)
        .join(path.file_name().unwrap())
        .with_extension("json");
    let dest = output.join(&map);
    fs::File::create_new(&dest)?.write_all(&layout.document())?;
    if Landscape::parse(&fs::read(dest)?)? != layout {
        return Err(container::invalid("map round trip failed"));
    }
    let [width, height] = layout.dimensions();
    let starts = layout
        .landmarks()
        .iter()
        .filter(|m| m.kind == Kind::Start)
        .count();
    Ok(Outcome::Imported {
        map,
        width,
        height,
        starts,
        oil: layout.landmarks().len() - starts,
        ground_regions: layout.regions(1),
    })
}

/// Always retain the report for partial conversions and return failure to scripts.
fn run(source: &Path, output: &Path) -> io::Result<()> {
    let mut files = vec![];
    collect(source, &mut files)?;
    if files.is_empty() {
        return Err(container::invalid("expected .lps or .lpm files"));
    }
    files.sort();
    fs::create_dir(output)?;
    for folder in ["singleplayer", "multiplayer"] {
        fs::create_dir(output.join(folder))?;
    }
    let mut report = vec![];
    let mut failed = 0;
    for path in files {
        let outcome = export(&path, output).unwrap_or_else(|e| {
            failed += 1;
            eprintln!("{}: {e}", path.display());
            Outcome::Failed {
                error: e.to_string(),
            }
        });
        let name = if source.is_dir() {
            path.strip_prefix(source).unwrap().to_owned()
        } else {
            PathBuf::from(path.file_name().unwrap())
        };
        report.push(Record {
            source: name,
            outcome,
        });
    }
    let dest = output.join("report.json");
    fs::File::create_new(&dest)?.write_all(&serde_json::to_vec_pretty(&report)?)?;
    println!(
        "Imported {} of {} layouts. Report: {}",
        report.len() - failed,
        report.len(),
        dest.display()
    );
    if failed != 0 {
        return Err(container::invalid("some layouts could not be imported"));
    }
    Ok(())
}

/// Accept one level or a levels directory and a fresh destination.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [source, output] = args.as_slice() else {
        return Err("usage: cco_import LEVEL_FILE_OR_DIRECTORY NEW_DIRECTORY".into());
    };
    Ok(run(Path::new(source), Path::new(output))?)
}
