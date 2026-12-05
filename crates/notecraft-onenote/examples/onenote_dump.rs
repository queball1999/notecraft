//! Developer tool behind `cargo xtask onenote-dump <file>`: prints the structure of a `.one` or
//! `.onetoc2` file (object spaces, JCIDs, property ids, types, sizes). Text content is not
//! printed unless `--text` is given; `--bytes` prints the first bytes of byte properties.
use notecraft_onenote::observed::dump::{dump, DumpOptions};

fn main() {
    let mut opts = DumpOptions::default();
    let mut path = None;
    let mut structure = false;
    let mut compare: Option<(String, String)> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--revision" => opts.revision = args.next().and_then(|v| v.parse().ok()),
            "--bytes" => opts.bytes = true,
            "--text" => opts.text = true,
            "--revisions" => opts.revisions = true,
            "--structure" => structure = true,
            "--compare" => {
                let a = args.next();
                let b = args.next();
                if let (Some(a), Some(b)) = (a, b) {
                    compare = Some((a, b));
                }
            }
            "--all-bytes" => {
                opts.bytes = true;
                opts.bytes_max = usize::MAX / 4;
            }
            _ => path = Some(a),
        }
    }
    if let Some((a, b)) = compare {
        match (std::fs::read(&a), std::fs::read(&b)) {
            (Ok(x), Ok(y)) => {
                print!(
                    "{}",
                    notecraft_onenote::observed::structure::compare(&x, &y)
                );
                return;
            }
            _ => {
                eprintln!("cannot read {a} or {b}");
                std::process::exit(1);
            }
        }
    }
    if structure {
        if let Some(p) = &path {
            match std::fs::read(p) {
                Ok(bytes) => {
                    let lines = notecraft_onenote::observed::structure::structure(&bytes);
                    print!("{}", notecraft_onenote::observed::structure::render(&lines));
                    return;
                }
                Err(e) => {
                    eprintln!("cannot read {p}: {e}");
                    std::process::exit(1);
                }
            }
        }
    }
    let Some(path) = path else {
        eprintln!("usage: onenote-dump [--structure] [--compare <a> <b>] [--bytes] [--all-bytes] [--text] [--revisions] [--revision N] <file.one|file.onetoc2>");
        std::process::exit(2);
    };
    match std::fs::read(&path) {
        Ok(bytes) => print!("{}", dump(&bytes, &opts)),
        Err(e) => {
            eprintln!("cannot read {path}: {e}");
            std::process::exit(1);
        }
    }
}
