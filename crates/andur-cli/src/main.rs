//! `andur`: command-line translator and maintainer tool.

use andur_core::data::Sources;
use andur_core::{Andur, Kind, Options};
use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const HELP: &str = "\
andur: English ↔ Andurnsprāk

USAGE
  andur <english text>              translate English → Andouran
  andur gloss <andouran text>       word-by-word meaning of Andouran text (also: -g)
  andur word <english word>         show how one word is translated, step by step
  andur promote <english> [form]    make a generated/proposed word canon in data/lexicon.toml
  andur check                       check the data files and run the doc's example sentences

With no text, andur reads from stdin (handy for rofi or pipes).

OPTIONS
  --no-macrons      write sten instead of stēn
  --plain           no colours
  --data <dir>      use the data files in <dir>. Default: $ANDUR_DATA, then a data/
                    folder here or above, then the repo andur was installed from,
                    else the copies built into the binary
  --pos <pos>       promote: the word class (noun, verb, adj, …)
  --note <text>     promote: a note to store with the word
";

struct Args {
    cmd: String,
    rest: Vec<String>,
    no_macrons: bool,
    plain: bool,
    data: Option<PathBuf>,
    pos: Option<String>,
    note: Option<String>,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        cmd: String::new(),
        rest: vec![],
        no_macrons: false,
        plain: false,
        data: None,
        pos: None,
        note: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(x) = it.next() {
        match x.as_str() {
            "--no-macrons" => a.no_macrons = true,
            "--plain" => a.plain = true,
            "--data" => a.data = Some(it.next().ok_or("--data needs a directory")?.into()),
            "--pos" => a.pos = Some(it.next().ok_or("--pos needs a value")?),
            "--note" => a.note = Some(it.next().ok_or("--note needs a value")?),
            "-h" | "--help" | "help" if a.cmd.is_empty() && a.rest.is_empty() => {
                a.cmd = "help".into()
            }
            "-g" | "gloss" | "word" | "promote" | "check" | "translate"
                if a.cmd.is_empty() && a.rest.is_empty() =>
            {
                a.cmd = if x == "-g" { "gloss".into() } else { x }
            }
            _ => a.rest.push(x),
        }
    }
    if a.cmd.is_empty() {
        a.cmd = "translate".into();
    }
    Ok(a)
}

/// Find the data folder, in this order:
/// 1. --data <dir>
/// 2. $ANDUR_DATA
/// 3. a data/ folder in the current directory or one of its parents
/// 4. the repo `andur` was installed from (`cargo install --path` records it)
fn find_data(explicit: &Option<PathBuf>) -> Option<PathBuf> {
    if let Some(d) = explicit {
        return Some(d.clone());
    }
    let has_lexicon = |d: &Path| d.join("lexicon.toml").is_file();
    if let Some(d) = std::env::var_os("ANDUR_DATA").map(PathBuf::from) {
        if has_lexicon(&d) {
            return Some(d);
        }
    }
    if let Ok(mut dir) = std::env::current_dir() {
        loop {
            let cand = dir.join("data");
            if has_lexicon(&cand) {
                return Some(cand);
            }
            if !dir.pop() {
                break;
            }
        }
    }
    let built_from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    has_lexicon(&built_from).then(|| built_from.canonicalize().unwrap_or(built_from))
}

fn load(dir: &Path) -> Result<Sources, String> {
    let read = |f: &str| {
        std::fs::read_to_string(dir.join(f)).map_err(|e| format!("{}: {e}", dir.join(f).display()))
    };
    Ok(Sources {
        lexicon: read("lexicon.toml")?,
        grammar: read("grammar.toml")?,
        roots: read("roots.toml")?,
        loans: read("loans.toml")?,
        english: read("english.toml")?,
    })
}

struct Paint(bool);

impl Paint {
    fn kind(&self, k: Kind, s: &str) -> String {
        if !self.0 {
            return match k {
                k if k.flagged() => format!("{s}*"),
                _ => s.to_string(),
            };
        }
        let code = match k {
            Kind::Canon | Kind::Punct => return s.to_string(),
            Kind::Name => "1",
            Kind::Proposed => "36",
            Kind::Derived => "34",
            Kind::Generated => "33",
            Kind::Loan => "35",
            Kind::Provisional => "32",
            Kind::Unknown => "31",
            Kind::MaybeName => "1;31",
        };
        format!("\x1b[{code};4m{s}\x1b[0m")
    }
    fn dim(&self, s: &str) -> String {
        if self.0 {
            format!("\x1b[2m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    fn bold(&self, s: &str) -> String {
        if self.0 {
            format!("\x1b[1m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
}

fn input(args: &Args) -> Result<String, String> {
    if !args.rest.is_empty() {
        return Ok(args.rest.join(" "));
    }
    if std::io::stdin().is_terminal() {
        return Err("nothing to translate. Try: andur \"I see the stone.\"".into());
    }
    let mut s = String::new();
    std::io::stdin()
        .read_to_string(&mut s)
        .map_err(|e| e.to_string())?;
    Ok(s.trim().to_string())
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("andur: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<ExitCode, String> {
    let args = parse_args()?;
    if args.cmd == "help" {
        print!("{HELP}");
        return Ok(ExitCode::SUCCESS);
    }
    let data_dir = find_data(&args.data);
    let andur = match &data_dir {
        Some(d) => Andur::from_sources(&load(d)?)?,
        None => Andur::embedded(),
    };
    let paint = Paint(
        !args.plain && std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none(),
    );

    match args.cmd.as_str() {
        "translate" => {
            let text = input(&args)?;
            let t = andur.translate(
                &text,
                &Options {
                    no_macrons: args.no_macrons,
                },
            );
            let mut line = String::new();
            for p in &t.pieces {
                if !line.is_empty() && !p.glue {
                    line.push(' ');
                }
                line.push_str(&paint.kind(p.kind, &p.text));
            }
            println!("{line}");
            let flagged: Vec<_> = t.flagged().collect();
            if !flagged.is_empty() && std::io::stdout().is_terminal() {
                println!();
                for p in flagged {
                    let note = p.notes.first().cloned().unwrap_or_default();
                    println!(
                        "  {} {} {}",
                        paint.kind(p.kind, &p.text),
                        paint.dim(&format!("({}, {})", p.source, p.kind.label())),
                        note
                    );
                }
            }
        }
        "gloss" => {
            let text = input(&args)?;
            let g = andur.gloss(&text);
            for w in g.words.iter().filter(|w| !w.punct) {
                let tag = if w.tag.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", w.tag)
                };
                let alt = if w.alternatives.is_empty() {
                    String::new()
                } else {
                    paint.dim(&format!("   or: {}", w.alternatives.join(", ")))
                };
                println!("  {:<16} {}{}{}", paint.kind(w.kind, &w.an), w.en, tag, alt);
            }
            println!("\n{}", paint.bold(&g.readable));
        }
        "word" => {
            let w = args.rest.join(" ");
            if w.is_empty() {
                return Err("which word? Try: andur word wolf".into());
            }
            for line in andur.explain(&w) {
                println!("{line}");
            }
        }
        "promote" => return promote(&andur, &args, data_dir),
        "check" => {
            let problems = andur.check();
            for p in &problems {
                println!("  ✗ {p}");
            }
            println!(
                "{} words, {} roots, {} loans. {}",
                andur.words().len(),
                andur.roots().len(),
                andur.loans().len(),
                if problems.is_empty() {
                    "No problems found.".to_string()
                } else {
                    format!("{} problem(s).", problems.len())
                }
            );
            println!("\nThe doc's example sentences:");
            for (en, doc) in [
                ("I see the stone.", "Ik sē de stēn."),
                ("That house is big.", "Dat hūs is grōt."),
                ("You are a great friend.", "Dū bist mikil frend."),
                ("What are you doing?", "Wat makst dū?"),
                ("The sun shines over the sea.", "De sunne skīnt ofer sē."),
                ("I have seen a big ship.", "Ik havē gesēn en grōten schip."),
            ] {
                let got = andur.translate(en, &Options::default()).text;
                let mark = if got == doc { "=" } else { "≈" };
                println!(
                    "  {en:<30} {mark} {got:<32} {}",
                    paint.dim(&format!("doc: {doc}"))
                );
            }
            if !problems.is_empty() {
                return Ok(ExitCode::FAILURE);
            }
        }
        _ => unreachable!(),
    }
    Ok(ExitCode::SUCCESS)
}

fn toml_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    // days → civil date (Howard Hinnant's algorithm)
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

fn promote(andur: &Andur, args: &Args, data_dir: Option<PathBuf>) -> Result<ExitCode, String> {
    let dir = data_dir.ok_or(
        "promote can't find the andurnsprak repo. Run it inside the repo, set ANDUR_DATA=<repo>/data, or pass --data <dir>.",
    )?;
    let (en, form) = match args.rest.as_slice() {
        [en] => (en.to_lowercase(), None),
        [en, form] => (en.to_lowercase(), Some(form.clone())),
        _ => return Err("usage: andur promote <english> [andouran form] [--pos noun]".into()),
    };
    let path = dir.join("lexicon.toml");
    let original = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let resolved = andur.resolve(&en, args.pos.as_deref());
    let date = today();

    let new_text = match &resolved {
        Some(r) if r.kind == Kind::Canon && form.as_ref().is_none_or(|f| f == &r.word.an) => {
            println!("'{en}' is already canon: {}", r.word.an);
            return Ok(ExitCode::SUCCESS);
        }
        // A proposed lexicon entry: flip its source in place.
        Some(r) if r.kind == Kind::Proposed && form.as_ref().is_none_or(|f| f == &r.word.an) => {
            flip_proposed(&original, &en, &r.word.pos, &date).ok_or_else(|| {
                format!("couldn't find the proposed entry for '{en}' in lexicon.toml")
            })?
        }
        _ => {
            let (an, pos, root) = match (&resolved, &form) {
                (_, Some(f)) => (
                    f.clone(),
                    args.pos.clone().or(resolved.as_ref().map(|r| r.word.pos.clone())).unwrap_or("noun".into()),
                    resolved.as_ref().and_then(|r| r.word.root.clone()),
                ),
                (Some(r), None) => (r.word.an.clone(), r.word.pos.clone(), r.word.root.clone()),
                (None, None) => {
                    return Err(format!(
                        "'{en}' can't be generated. Give the form yourself: andur promote {en} <andouran> --pos noun"
                    ))
                }
            };
            let mut block = format!(
                "\n[[word]]\nen = {}\nan = {}\npos = {}\nsource = \"promoted\"\ndate = {}\n",
                toml_str(&en),
                toml_str(&an),
                toml_str(&pos),
                toml_str(&date)
            );
            if let Some(g) = resolved.as_ref().and_then(|r| r.word.gender.clone()) {
                block.push_str(&format!("gender = {}\n", toml_str(&g)));
            }
            if let Some(root) = root {
                block.push_str(&format!("root = {}\n", toml_str(&root)));
            }
            if let Some(n) = &args.note {
                block.push_str(&format!("note = {}\n", toml_str(n)));
            }
            let mut t = original.clone();
            if !t.ends_with('\n') {
                t.push('\n');
            }
            t + &block
        }
    };

    // Make sure the file still parses before writing it.
    let mut src = load(&dir)?;
    src.lexicon = new_text.clone();
    Andur::from_sources(&src)
        .map_err(|e| format!("not written, the result wouldn't parse: {e}"))?;
    std::fs::write(&path, new_text).map_err(|e| e.to_string())?;

    let check = Andur::from_sources(&src)?.resolve(&en, args.pos.as_deref());
    if let Some(r) = check {
        println!(
            "Promoted: {en} → {} ({}), now canon.",
            r.word.an, r.word.pos
        );
    }
    println!("\nTo publish it:");
    println!("  git commit -am \"Promote {en}\"");
    println!("  git push");
    Ok(ExitCode::SUCCESS)
}

/// Change `source = "proposed"` to `"promoted"` in the [[word]] block for `en`/`pos`.
fn flip_proposed(text: &str, en: &str, pos: &str, date: &str) -> Option<String> {
    let mut blocks: Vec<String> = Vec::new();
    let mut cur = String::new();
    for line in text.split_inclusive('\n') {
        if line.trim() == "[[word]]" && !cur.is_empty() {
            blocks.push(std::mem::take(&mut cur));
        }
        cur.push_str(line);
    }
    blocks.push(cur);
    let en_line = format!("en = {}", toml_str(en));
    let pos_line = format!("pos = {}", toml_str(pos));
    let idx = blocks.iter().position(|b| {
        b.lines().any(|l| l.trim() == en_line)
            && b.lines().any(|l| l.trim() == pos_line)
            && b.lines().any(|l| l.trim() == "source = \"proposed\"")
    })?;
    blocks[idx] = blocks[idx].replacen(
        "source = \"proposed\"",
        &format!("source = \"promoted\"\ndate = {}", toml_str(date)),
        1,
    );
    Some(blocks.concat())
}
