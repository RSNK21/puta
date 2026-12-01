use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use clap::{Args, Parser, Subcommand};
use puta_convert::export::export_to_path;
use puta_convert::open::{default_fonts, open_with, read_raw};
use puta_convert::smart_open::{survey, SmartOpenOptions, SmartOpenReport};
use puta_legacy_fonts::{self as lf, Scheme, Script};
use puta_text::FontSystem;

/// Puta command-line tools: open and convert publications and legacy-font text.
#[derive(Parser)]
#[command(name = "puta", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
struct OpenArgs {
    /// Keep legacy-font text as it is (no smart-open conversion).
    #[arg(long)]
    no_smart: bool,
    /// Keep the original sizes of converted legacy text.
    #[arg(long)]
    keep_size: bool,
    /// Replacement font per script, e.g. `kannada=Noto Serif Kannada`.
    #[arg(long = "font", value_name = "SCRIPT=FAMILY")]
    fonts: Vec<String>,
    /// Extra directory of fonts for layout and measuring.
    #[arg(long, value_name = "DIR")]
    fonts_dir: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Command {
    /// Open any supported file and save it as .puta.
    Open {
        /// Input file.
        input: PathBuf,
        /// Output .puta file.
        #[arg(long, short)]
        out: PathBuf,
        #[command(flatten)]
        open: OpenArgs,
    },
    /// Convert between formats (in: puta, PageMaker, IDML, INDD, INX, DOCX, RTF,
    /// Tagged Text, TXT; out by extension: .puta .pdf .idml .html .tag .txt).
    Convert {
        /// Input file.
        input: PathBuf,
        /// Output file.
        output: PathBuf,
        #[command(flatten)]
        open: OpenArgs,
    },
    /// Report the fonts of a file and how smart open would convert legacy ones.
    Fonts {
        /// Input file.
        input: PathBuf,
        /// Extra directory of fonts for measuring.
        #[arg(long, value_name = "DIR")]
        fonts_dir: Option<PathBuf>,
    },
    /// Legacy-font text conversion.
    Text {
        #[command(subcommand)]
        command: TextCommand,
    },
    /// Transliterate between scripts and romanisations (stdin/stdout by default).
    Translit {
        /// Source scheme (devanagari, kannada, telugu, iast, iso15919, itrans, baraha, rts).
        #[arg(long)]
        from: String,
        /// Target scheme.
        #[arg(long)]
        to: String,
        /// Input file (UTF-8); `-` or absent for stdin.
        input: Option<PathBuf>,
        /// Output file; absent for stdout.
        output: Option<PathBuf>,
    },
    /// List the page size catalogue.
    Sizes {
        /// Only this family (iso, us, book-uk-india, …).
        #[arg(long)]
        family: Option<String>,
    },
    /// List legacy font encodings.
    Encodings,
    /// Dump the records of a PageMaker file.
    Dump {
        /// PageMaker file.
        input: PathBuf,
    },
}

#[derive(Subcommand)]
enum TextCommand {
    /// Convert a text file between a legacy encoding and Unicode (or another encoding).
    Convert {
        /// Source encoding id (nudi, praja, anu7, chanakya, …) or `unicode`.
        #[arg(long)]
        from: String,
        /// Target: `unicode` (default) or an encoding id.
        #[arg(long, default_value = "unicode")]
        to: String,
        /// Input file (raw legacy bytes, or UTF-8 when --from unicode).
        input: PathBuf,
        /// Output file.
        output: PathBuf,
    },
}

fn script_by_name(s: &str) -> Option<Script> {
    match s.trim().to_ascii_lowercase().as_str() {
        "kannada" | "kn" => Some(Script::Kannada),
        "telugu" | "te" => Some(Script::Telugu),
        "devanagari" | "hindi" | "hi" | "mr" => Some(Script::Devanagari),
        "latin" => Some(Script::Latin),
        _ => None,
    }
}

impl OpenArgs {
    fn options(&self) -> Result<SmartOpenOptions> {
        let mut o = SmartOpenOptions {
            convert: !self.no_smart,
            adjust_size: !self.keep_size,
            ..SmartOpenOptions::default()
        };
        for f in &self.fonts {
            let (s, fam) = f
                .split_once('=')
                .ok_or_else(|| anyhow!("--font expects SCRIPT=FAMILY, got {f:?}"))?;
            let script = script_by_name(s).ok_or_else(|| anyhow!("unknown script {s:?}"))?;
            o.fonts.insert(script, fam.trim().to_string());
        }
        Ok(o)
    }
}

fn fonts(dir: Option<&Path>) -> FontSystem {
    let mut f = default_fonts();
    if let Some(d) = dir {
        f.load_fonts_dir(d);
    }
    f
}

fn print_report(r: &SmartOpenReport) {
    if r.fonts.is_empty() {
        println!("no legacy fonts");
    }
    for f in &r.fonts {
        println!(
            "{:<28} {:<12} {:<11} runs {:>4}  chars {:>6}  -> {} at {:.0}%{}",
            f.legacy_name,
            f.encoding,
            format!("{:?}", f.script),
            f.runs,
            f.chars,
            f.suggested_font,
            f.suggested_size_ratio * 100.0,
            if f.measured { "" } else { " (estimated)" }
        );
    }
    for u in &r.unknown_codes {
        println!("unknown code 0x{:02X} in {} ({}x)", u.code, u.font, u.count);
    }
    if !r.unicode_fonts.is_empty() {
        println!("unicode fonts: {}", r.unicode_fonts.join(", "));
    }
    if r.converted {
        println!("legacy text converted to Unicode");
    }
}

fn read_input(p: Option<&Path>) -> Result<Vec<u8>> {
    match p {
        Some(p) if p != Path::new("-") => {
            std::fs::read(p).with_context(|| format!("reading {}", p.display()))
        }
        _ => {
            let mut v = Vec::new();
            std::io::stdin().read_to_end(&mut v)?;
            Ok(v)
        }
    }
}

fn encoding(id: &str) -> Result<&'static lf::Encoding> {
    lf::encoding(id)
        .or_else(|| lf::detect_encoding(id))
        .ok_or_else(|| anyhow!("unknown encoding {id:?} (see `puta encodings`)"))
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Open { input, out, open } => {
            let fs = fonts(open.fonts_dir.as_deref());
            let (p, report) = open_with(&input, &open.options()?, &fs)
                .with_context(|| format!("opening {}", input.display()))?;
            p.save(&out)
                .with_context(|| format!("writing {}", out.display()))?;
            print_report(&report);
            println!(
                "{} -> {} ({} pages, {} stories)",
                input.display(),
                out.display(),
                p.pages.len(),
                p.stories.len()
            );
        }
        Command::Convert {
            input,
            output,
            open,
        } => {
            let fs = fonts(open.fonts_dir.as_deref());
            let (p, report) = open_with(&input, &open.options()?, &fs)
                .with_context(|| format!("opening {}", input.display()))?;
            print_report(&report);
            let fmt = export_to_path(&p, &output, &fs)
                .with_context(|| format!("writing {}", output.display()))?;
            println!("{} -> {} ({fmt:?})", input.display(), output.display());
        }
        Command::Fonts { input, fonts_dir } => {
            let fs = fonts(fonts_dir.as_deref());
            let (p, fmt) = read_raw(&input)?;
            println!("{} ({})", input.display(), fmt.name());
            print_report(&survey(&p, Some(&fs)));
        }
        Command::Text {
            command:
                TextCommand::Convert {
                    from,
                    to,
                    input,
                    output,
                },
        } => {
            let data = read_input(Some(&input))?;
            let unicode = if from.eq_ignore_ascii_case("unicode") {
                String::from_utf8(data).context("input is not UTF-8")?
            } else {
                let c = lf::decode(encoding(&from)?, &data);
                if !c.unknown.is_empty() {
                    eprintln!("{} unknown byte(s)", c.unknown.len());
                }
                c.text
            };
            let bytes = if to.eq_ignore_ascii_case("unicode") {
                unicode.into_bytes()
            } else {
                let c = lf::encode(encoding(&to)?, &unicode);
                if !c.unknown.is_empty() {
                    eprintln!("{} character(s) with no glyph dropped", c.unknown.len());
                }
                c.text
            };
            std::fs::write(&output, bytes)?;
        }
        Command::Translit {
            from,
            to,
            input,
            output,
        } => {
            let f = Scheme::from_name(&from).ok_or_else(|| anyhow!("unknown scheme {from:?}"))?;
            let t = Scheme::from_name(&to).ok_or_else(|| anyhow!("unknown scheme {to:?}"))?;
            let text =
                String::from_utf8(read_input(input.as_deref())?).context("input is not UTF-8")?;
            let out = lf::transliterate(f, t, &text);
            match output {
                Some(o) => std::fs::write(o, out)?,
                None => std::io::stdout().write_all(out.as_bytes())?,
            }
        }
        Command::Sizes { family } => {
            let sizes: Vec<_> = match &family {
                Some(f) => puta_core::page_sizes::by_family(f),
                None => puta_core::page_sizes::all().iter().collect(),
            };
            if sizes.is_empty() {
                bail!(
                    "no sizes; families: {}",
                    puta_core::page_sizes::families().join(", ")
                );
            }
            for s in sizes {
                println!(
                    "{:<24} {:<16} {:>7.2} x {:>7.2} pt  {:>6.1} x {:>6.1} mm  {}",
                    s.id, s.family, s.width_pt, s.height_pt, s.width_mm, s.height_mm, s.name
                );
            }
        }
        Command::Encodings => {
            for e in lf::encodings() {
                println!(
                    "{:<22} {:<11} {:<9} {}",
                    e.id,
                    format!("{:?}", e.script),
                    format!("{:?}", e.completeness),
                    e.display_name
                );
            }
        }
        Command::Dump { input } => {
            let data = std::fs::read(&input)?;
            print!("{}", puta_pagemaker::dump(&data)?);
        }
    }
    Ok(())
}

fn main() {
    env_logger::init();
    if let Err(e) = run(Cli::parse()) {
        eprintln!("puta: {e:#}");
        std::process::exit(1);
    }
}
