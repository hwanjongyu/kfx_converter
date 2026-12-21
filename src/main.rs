//! CLI interface for the Rust KFX Converter (`kfx-conv`)

use clap::Parser;
use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
#[value(rename_all = "UPPER")]
enum CliContentType {
    Ebok,
    Pdoc,
}

impl CliContentType {
    fn as_str(self) -> &'static str {
        match self {
            Self::Ebok => "EBOK",
            Self::Pdoc => "PDOC",
        }
    }
}

#[derive(Parser, Debug)]
#[command(name = "kfx-conv")]
#[command(author = "hwanjongyu")]
#[command(version)]
#[command(about = "High-performance native EPUB to Amazon KFX converter", long_about = None)]
struct Args {
    /// Input EPUB or KFX file path
    #[arg(required_unless_present = "import_klld")]
    input: Option<PathBuf>,

    /// Output destination path
    #[arg(short, long)]
    output: Option<PathBuf>,

    /// Inspect / dump KFX container metadata and chunks
    #[arg(short, long, conflicts_with_all = ["output", "sync"])]
    inspect: bool,

    /// Automatically synchronize converted book to connected Kindle device
    #[arg(short, long)]
    sync: bool,

    /// Generate Word Wise sidecar (.kll) [default: true]
    #[arg(
        short = 'w',
        long = "word-wise",
        num_args = 0..=1,
        default_value_t = true,
        default_missing_value = "true",
        require_equals = true,
        action = clap::ArgAction::Set
    )]
    word_wise: bool,

    /// Explicit path to a Word Wise dictionary cache (.wwk1) or Kindle .klld database
    #[arg(
        long = "word-wise-dict",
        value_name = "PATH",
        conflicts_with_all = ["inspect", "import_klld"]
    )]
    word_wise_dict: Option<PathBuf>,

    /// Import lemma index metadata (no definitions) from a Kindle .klld file into the local WWK1 cache
    #[arg(
        long = "import-klld",
        value_name = "PATH",
        conflicts_with_all = ["inspect", "output", "sync", "word_wise_dict"]
    )]
    import_klld: Option<PathBuf>,

    /// Kindle content definition environment type (EBOK for books/lockscreen, PDOC for personal documents) [default: EBOK]
    #[arg(
        short = 'c',
        long = "content-type",
        value_enum,
        ignore_case = true,
        default_value_t = CliContentType::Ebok
    )]
    content_type: CliContentType,
}

/// Normalizes `-w true|false`, `--word-wise true|false`, `=`-joined case variants
/// (`--word-wise=FALSE`, `-w=TRUE`), and combined short flags (`-sw false`) before Clap
/// parsing while skipping option values (`-o`, `-c`) and arguments after `--`.
fn normalize_cli_args<I, S>(args: I) -> Vec<OsString>
where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
{
    let raw: Vec<OsString> = args.into_iter().map(Into::into).collect();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0usize;
    let mut after_double_dash = false;
    let mut skip_next_value = false;

    while i < raw.len() {
        let cur = &raw[i];
        if i == 0 || after_double_dash {
            out.push(cur.clone());
            i += 1;
            continue;
        }
        if skip_next_value {
            skip_next_value = false;
            out.push(cur.clone());
            i += 1;
            continue;
        }
        if cur == "--" {
            after_double_dash = true;
            out.push(cur.clone());
            i += 1;
            continue;
        }

        if let Some(flag_str) = cur.to_str() {
            if let Some((flag, val)) = flag_str.split_once('=') {
                if val.eq_ignore_ascii_case("true") || val.eq_ignore_ascii_case("false") {
                    if flag == "-w" || flag == "--word-wise" {
                        out.push(OsString::from(format!(
                            "{}={}",
                            flag,
                            val.to_ascii_lowercase()
                        )));
                        i += 1;
                        continue;
                    }
                    if let Some(short_body) = flag.strip_prefix('-')
                        && !short_body.starts_with('-')
                        && short_body.len() >= 2
                        && short_body.ends_with('w')
                        && short_body[..short_body.len() - 1]
                            .bytes()
                            .all(|b| matches!(b, b'i' | b's'))
                    {
                        out.push(OsString::from(format!(
                            "-{}",
                            &short_body[..short_body.len() - 1]
                        )));
                        out.push(OsString::from(format!("-w={}", val.to_ascii_lowercase())));
                        i += 1;
                        continue;
                    }
                }
                out.push(cur.clone());
                i += 1;
                continue;
            }

            if matches!(
                flag_str,
                "-o" | "--output" | "-c" | "--content-type" | "--word-wise-dict" | "--import-klld"
            ) {
                skip_next_value = true;
                out.push(cur.clone());
                i += 1;
                continue;
            }

            if (flag_str == "-w" || flag_str == "--word-wise")
                && let Some(next) = raw.get(i + 1).and_then(|s| s.to_str())
                && (next.eq_ignore_ascii_case("true") || next.eq_ignore_ascii_case("false"))
            {
                let mut combined = OsString::from(flag_str);
                combined.push("=");
                combined.push(next.to_ascii_lowercase());
                out.push(combined);
                i += 2;
                continue;
            }

            if let Some(short_body) = flag_str.strip_prefix('-')
                && !short_body.starts_with('-')
                && short_body.len() >= 2
            {
                let bytes = short_body.as_bytes();
                let mut handled_bundle = false;
                for (idx, &b) in bytes.iter().enumerate() {
                    if b == b'o' || b == b'c' {
                        if idx + 1 == bytes.len() {
                            skip_next_value = true;
                        }
                        break;
                    }
                    if b == b'w'
                        && idx + 1 == bytes.len()
                        && bytes[..idx].iter().all(|&p| matches!(p, b'i' | b's'))
                        && let Some(next) = raw.get(i + 1).and_then(|s| s.to_str())
                        && (next.eq_ignore_ascii_case("true") || next.eq_ignore_ascii_case("false"))
                    {
                        out.push(OsString::from(format!("-{}", &short_body[..idx])));
                        out.push(OsString::from(format!("-w={}", next.to_ascii_lowercase())));
                        i += 2;
                        handled_bundle = true;
                        break;
                    }
                }
                if handled_bundle {
                    continue;
                }
            }
        }

        out.push(cur.clone());
        i += 1;
    }

    out
}

fn parse_cli_args<I, S>(args: I) -> Result<Args, clap::Error>
where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
{
    use clap::{CommandFactory, FromArgMatches, parser::ValueSource};

    let mut cmd = Args::command();
    let matches = cmd.try_get_matches_from_mut(normalize_cli_args(args))?;
    let parsed = Args::from_arg_matches(&matches)?;
    if parsed.import_klld.is_some() {
        if parsed.input.is_some() {
            return Err(cmd.error(
                clap::error::ErrorKind::ArgumentConflict,
                "the argument '--import-klld' cannot be used with positional '<INPUT>'",
            ));
        }
        if matches.value_source("word_wise") == Some(ValueSource::CommandLine) {
            return Err(cmd.error(
                clap::error::ErrorKind::ArgumentConflict,
                "the argument '--import-klld' cannot be used with '--word-wise'",
            ));
        }
        if matches.value_source("content_type") == Some(ValueSource::CommandLine) {
            return Err(cmd.error(
                clap::error::ErrorKind::ArgumentConflict,
                "the argument '--import-klld' cannot be used with '--content-type'",
            ));
        }
    }
    if parsed.inspect {
        if matches.value_source("word_wise") == Some(ValueSource::CommandLine) {
            return Err(cmd.error(
                clap::error::ErrorKind::ArgumentConflict,
                "the argument '--inspect' cannot be used with '--word-wise'",
            ));
        }
        if matches.value_source("content_type") == Some(ValueSource::CommandLine) {
            return Err(cmd.error(
                clap::error::ErrorKind::ArgumentConflict,
                "the argument '--inspect' cannot be used with '--content-type'",
            ));
        }
    }
    Ok(parsed)
}

fn main() {
    let args = match parse_cli_args(std::env::args_os()) {
        Ok(a) => a,
        Err(e) => e.exit(),
    };

    println!("=== Rust KFX Converter v{} ===", env!("CARGO_PKG_VERSION"));

    if let Some(klld_path) = &args.import_klld {
        let cache_path = kfx_converter::enhancements::LemmaDictionary::default_cache_path();
        match kfx_converter::enhancements::import_klld_to_cache(klld_path, &cache_path) {
            Ok(count) => {
                println!(
                    "-> [SUCCESS] Imported {} lemma entries into {}",
                    count,
                    cache_path.display()
                );
                return;
            }
            Err(e) => {
                eprintln!("[ERROR] Failed to import .klld dictionary: {}", e);
                std::process::exit(1);
            }
        }
    }

    let input = args
        .input
        .as_deref()
        .expect("input is required unless --import-klld is provided");
    println!("Target: {:?}", input);

    if args.inspect {
        match kfx_converter::KfxContainer::open(input) {
            Ok(container) => {
                println!("Valid KFX Container:");
                println!("  Version: {}", container.header.version);
                println!("  Header Length: {} bytes", container.header.header_length);
                println!(
                    "  ContainerInfo Offset: {} bytes",
                    container.header.info_offset
                );
                println!(
                    "  ContainerInfo Length: {} bytes",
                    container.header.info_length
                );
                println!("  Total Chunks: {}", container.chunks.len());
                for (i, c) in container.chunks.iter().take(10).enumerate() {
                    let type_name =
                        kfx_converter::symbol_name(c.chunk_type as u64).unwrap_or("unknown");
                    println!(
                        "    [{}] ID: {}, Type: {} (${}), Offset: {}, Length: {} bytes",
                        i, c.entity_id, type_name, c.chunk_type, c.offset, c.length
                    );
                }
                if container.chunks.len() > 10 {
                    println!("    ... and {} more chunks", container.chunks.len() - 10);
                }
            }
            Err(e) => {
                eprintln!("[ERROR] Failed to inspect KFX container: {}", e);
                std::process::exit(1);
            }
        }
    } else {
        println!("-> Converting EPUB to KFX...");

        let options = kfx_converter::ConversionOptions {
            content_type: args.content_type.as_str().to_string(),
            word_wise: args.word_wise,
            word_wise_dict: args.word_wise_dict,
            auto_deploy: args.sync,
            device_root: None,
        };

        match kfx_converter::ConversionPipeline::run(
            input,
            args.output.as_deref(),
            &options,
            Some(|pct: f32, msg: &str| {
                println!("  [{:.0}%] {}", pct * 100.0, msg);
            }),
        ) {
            Ok(report) => {
                println!(
                    "  [EPUB] Title: '{}', Author(s): '{}', Sections: {}, Resources: {}",
                    report.book_title,
                    report.creators.join(", "),
                    report.sections_count,
                    report.resources_count
                );
                println!(
                    "-> [SUCCESS] KFX Created: {:?} ({:.2} KB in {:.2?})",
                    report.output_path,
                    (report.total_bytes as f64) / 1024.0,
                    report.duration
                );
                if report.cover_optimized {
                    println!("  [ENHANCEMENT] Cover normalized to baseline JPEG");
                }
                for warning in &report.warnings {
                    eprintln!("Warning: {warning}");
                }
                if let Some(err) = &report.word_wise_error {
                    eprintln!("Warning: Word Wise generation failed: {err}");
                }
                if let Some(err) = &report.sdr_error {
                    eprintln!("Warning: Companion .sdr sidecar deployment failed: {err}");
                }
                if report.word_wise_kll_emitted
                    && let Some(gloss_count) = report.word_wise_glosses
                    && gloss_count > 0
                {
                    println!(
                        "  [ENHANCEMENT] Word Wise sidecar generated ({} glosses)",
                        gloss_count
                    );
                }
                if report.synced_to_device {
                    if let Some(dest) = report.synced_device_path {
                        println!(
                            "-> [SYNC SUCCESS] Sideloaded to Kindle with lockscreen cover: {:?}",
                            dest
                        );
                    }
                } else if args.sync {
                    if let Some(err) = report.sync_error {
                        eprintln!("-> [SYNC ERROR] Failed to transfer to device: {}", err);
                    } else if let Some(usb) =
                        kfx_converter::KindleSync::probe_unmounted_usb_kindle()
                    {
                        eprintln!(
                            "-> [SYNC ERROR] Amazon Kindle USB hardware (1949:{}, '{}') detected, but no active filesystem mount was found.",
                            usb.product_id, usb.product_name
                        );
                        eprintln!(
                            "-> [TIP] In headless Linux or Docker, mount with 'jmtpfs /media/Kindle' or specify 'KINDLE_ROOT=/path/to/mount'."
                        );
                    } else {
                        eprintln!("-> [SYNC ERROR] No Kindle device detected (USB / MTP).");
                    }
                    std::process::exit(1);
                }
            }
            Err(e) => {
                eprintln!("[ERROR] Conversion failed: {}", e);
                std::process::exit(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_cli_args_word_wise_and_double_dash() {
        // 1. `-w book.epub` leaves book.epub untouched as positional input
        let args = Args::try_parse_from(normalize_cli_args(["kfx-conv", "-w", "book.epub"]))
            .expect("-w book.epub should parse cleanly");
        assert!(args.word_wise);
        assert_eq!(args.input, Some(PathBuf::from("book.epub")));
        assert_eq!(args.content_type, CliContentType::Ebok);

        // 2. `--word-wise false book.epub` folds into `--word-wise=false`
        let args_false = Args::try_parse_from(normalize_cli_args([
            "kfx-conv",
            "--word-wise",
            "false",
            "book.epub",
        ]))
        .expect("--word-wise false should parse cleanly");
        assert!(!args_false.word_wise);
        assert_eq!(args_false.input, Some(PathBuf::from("book.epub")));

        // 3. `-w FALSE` case-insensitive folding
        let args_short_false =
            Args::try_parse_from(normalize_cli_args(["kfx-conv", "book.epub", "-w", "FALSE"]))
                .expect("-w FALSE should parse cleanly");
        assert!(!args_short_false.word_wise);
        assert_eq!(args_short_false.input, Some(PathBuf::from("book.epub")));

        // 4. `--word-wise=false` explicit equals form
        let args_eq = Args::try_parse_from(normalize_cli_args([
            "kfx-conv",
            "book.epub",
            "--word-wise=false",
        ]))
        .expect("--word-wise=false should parse cleanly");
        assert!(!args_eq.word_wise);

        // 5. Stops normalization at `--`
        let norm_dash = normalize_cli_args(["kfx-conv", "--", "-w", "false"]);
        assert_eq!(
            norm_dash,
            vec![
                OsString::from("kfx-conv"),
                OsString::from("--"),
                OsString::from("-w"),
                OsString::from("false")
            ]
        );
    }

    #[test]
    fn test_cli_content_type_validation() {
        let pdoc =
            Args::try_parse_from(normalize_cli_args(["kfx-conv", "book.epub", "-c", "pdoc"]))
                .expect("-c pdoc should parse cleanly");
        assert_eq!(pdoc.content_type, CliContentType::Pdoc);
        assert_eq!(pdoc.content_type.as_str(), "PDOC");

        let ebok = Args::try_parse_from(normalize_cli_args([
            "kfx-conv",
            "book.epub",
            "--content-type",
            "EBOK",
        ]))
        .expect("--content-type EBOK should parse cleanly");
        assert_eq!(ebok.content_type, CliContentType::Ebok);
        assert_eq!(ebok.content_type.as_str(), "EBOK");

        assert!(
            Args::try_parse_from(normalize_cli_args([
                "kfx-conv",
                "book.epub",
                "-c",
                "INVALID",
            ]))
            .is_err(),
            "Invalid content type must fail at parse time"
        );
    }

    #[test]
    fn test_normalize_cli_args_equals_case_combined_short_and_value_skip() {
        let eq_upper_false =
            parse_cli_args(["kfx-conv", "book.epub", "--word-wise=FALSE"]).unwrap();
        assert!(!eq_upper_false.word_wise);

        let short_eq_false = parse_cli_args(["kfx-conv", "book.epub", "-w=FALSE"]).unwrap();
        assert!(!short_eq_false.word_wise);

        let eq_upper_true = parse_cli_args(["kfx-conv", "book.epub", "--word-wise=TRUE"]).unwrap();
        assert!(eq_upper_true.word_wise);

        let combined_sw = parse_cli_args(["kfx-conv", "book.epub", "-sw", "FALSE"]).unwrap();
        assert!(combined_sw.sync);
        assert!(!combined_sw.word_wise);

        // `-o -w` treats `-w` as `-o`'s output path, NOT as a word-wise flag
        let norm_skip = normalize_cli_args(["kfx-conv", "-o", "-w", "false", "book.epub"]);
        assert_eq!(
            norm_skip,
            vec![
                OsString::from("kfx-conv"),
                OsString::from("-o"),
                OsString::from("-w"),
                OsString::from("false"),
                OsString::from("book.epub"),
            ]
        );
    }

    #[test]
    fn test_cli_inspect_conflicts() {
        let ok = parse_cli_args(["kfx-conv", "book.kfx", "--inspect"])
            .expect("plain --inspect must succeed");
        assert!(ok.inspect);

        for bad in [
            vec!["kfx-conv", "book.kfx", "--inspect", "-o", "out.kfx"],
            vec!["kfx-conv", "book.kfx", "--inspect", "--sync"],
            vec!["kfx-conv", "book.kfx", "--inspect", "-c", "PDOC"],
            vec!["kfx-conv", "book.kfx", "--inspect", "-w", "false"],
            vec!["kfx-conv", "book.kfx", "--inspect", "--word-wise"],
        ] {
            let err = parse_cli_args(bad.clone()).expect_err("Conflicting flags must fail");
            assert_eq!(
                err.exit_code(),
                2,
                "Expected Clap conflict exit code 2 for {bad:?}"
            );
        }
    }

    #[test]
    fn test_cli_word_wise_dict_and_import_klld_flags() {
        let with_dict =
            parse_cli_args(["kfx-conv", "book.epub", "--word-wise-dict", "custom.wwk1"])
                .expect("--word-wise-dict should parse cleanly");
        assert_eq!(with_dict.word_wise_dict, Some(PathBuf::from("custom.wwk1")));
        assert_eq!(with_dict.input, Some(PathBuf::from("book.epub")));

        let import_only = parse_cli_args(["kfx-conv", "--import-klld", "kll.en.en.klld"])
            .expect("--import-klld alone should parse cleanly");
        assert_eq!(
            import_only.import_klld,
            Some(PathBuf::from("kll.en.en.klld"))
        );
        assert!(import_only.input.is_none());

        // Value skipping prevents rewriting values like "false" or "-w" after the new flags
        let norm_dict =
            normalize_cli_args(["kfx-conv", "--word-wise-dict", "-w", "false", "book.epub"]);
        assert_eq!(
            norm_dict,
            vec![
                OsString::from("kfx-conv"),
                OsString::from("--word-wise-dict"),
                OsString::from("-w"),
                OsString::from("false"),
                OsString::from("book.epub"),
            ]
        );
        let norm_klld = normalize_cli_args(["kfx-conv", "--import-klld", "false"]);
        assert_eq!(
            norm_klld,
            vec![
                OsString::from("kfx-conv"),
                OsString::from("--import-klld"),
                OsString::from("false"),
            ]
        );

        for bad in [
            vec!["kfx-conv", "book.epub", "--import-klld", "kll.klld"],
            vec!["kfx-conv", "--import-klld", "kll.klld", "-o", "out.kfx"],
            vec!["kfx-conv", "--import-klld", "kll.klld", "--sync"],
            vec!["kfx-conv", "--import-klld", "kll.klld", "--inspect"],
            vec![
                "kfx-conv",
                "--import-klld",
                "kll.klld",
                "--word-wise-dict",
                "d.wwk1",
            ],
            vec!["kfx-conv", "--import-klld", "kll.klld", "--word-wise=false"],
            vec!["kfx-conv", "--import-klld", "kll.klld", "-c", "PDOC"],
            vec![
                "kfx-conv",
                "book.kfx",
                "--inspect",
                "--word-wise-dict",
                "d.wwk1",
            ],
        ] {
            let err = parse_cli_args(bad.clone()).expect_err("Conflicting flags must fail");
            assert_eq!(
                err.exit_code(),
                2,
                "Expected Clap conflict exit code 2 for {bad:?}"
            );
        }
    }
}
