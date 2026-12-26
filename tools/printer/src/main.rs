use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const BOOKER_TEMPLATE: &str = include_str!("../assets/booker_template.typ");
const BOOKER_FILTER: &str = include_str!("../assets/booker_filter.lua");

const HEADER_TEX: &str = r"\usepackage{fancyhdr}
\pagestyle{fancy}
\fancyhf{}
\fancyhead[LE,RO]{\small\thepage}
\fancyhead[RE]{\parbox[b]{0.9\textwidth}{\raggedleft\small\linespread{0.9}\selectfont\nouppercase{\leftmark}}}
\fancyhead[LO]{\parbox[b]{0.9\textwidth}{\raggedright\small\linespread{0.9}\selectfont\nouppercase{\rightmark}}}
\renewcommand{\headrulewidth}{0.4pt}
\usepackage{microtype}
\sloppy
\emergencystretch=1.5em
\setlength{\parskip}{0pt}
\setlength{\parindent}{1.5em}
";

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Result<Self, String> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = env::temp_dir().join(format!("printer_{prefix}_{}_{}", std::process::id(), nanos));
        fs::create_dir_all(&path).map_err(|e| format!("не удалось создать {}: {e}", path.display()))?;
        Ok(Self { path })
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn command_exists(program: &str) -> bool {
    Command::new("sh")
        .arg("-c")
        .arg(format!("command -v {program}"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn run_inherit(program: &str, args: &[String]) -> Result<(), String> {
    let status = Command::new(program)
        .args(args)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|e| format!("не удалось запустить {program}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} завершился с ошибкой: {status}"))
    }
}

fn run_quiet(program: &str, args: &[String]) -> Result<(), String> {
    let status = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("не удалось запустить {program}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} завершился с ошибкой: {status}"))
    }
}

fn usage() {
    println!(
        r#"printer — единый инструмент для подготовки книг к печати

Использование:
  printer install
      Установить зависимости (pandoc, typst, texlive/xelatex, pdfbook2/pdfjam, calibre, poppler и т.д.)

  printer a5 <файл> [--no-booklet] [-o <выход.pdf>]
      Сделать аккуратный A5 PDF из epub/fb2/mobi/azw3/pdf/djvu
      и (по умолчанию) сразу собрать печатные тетради <имя>_PRINT.pdf.
      Для epub/fb2/mobi/azw3 используется pandoc + xelatex,
      для pdf/djvu — pdfjam (djvu сначала через ddjvu).

  printer booklet <папка-с-md | файл.md | файл.epub | файл.fb2> [опции]
      Собрать книгу/буклет через pandoc -> typst -> pdfbook2/pdfjam.
      Опции:
        -t, --title <название>   Название книги (для папки по умолчанию — имя папки)
        -o, --output <файл.pdf>  Куда сохранить итоговый буклет
        --signature <N>          Размер тетради (по умолчанию: 16 для книг > 48 стр.)

  printer --help
      Показать эту справку
"#
    );
}

fn install_deps() -> Result<(), String> {
    println!("Устанавливаю зависимости...");
    if command_exists("pacman") {
        let pkgs = [
            "pandoc",
            "typst",
            "texlive-basic",
            "texlive-latex",
            "texlive-latexextra",
            "texlive-binextra",
            "texlive-fontsrecommended",
            "texlive-fontsextra",
            "texlive-xetex",
            "texlive-langcyrillic",
            "ghostscript",
            "djvulibre",
            "ttf-dejavu",
            "calibre",
            "poppler",
            "texlive-doc",
        ];
        let mut args: Vec<String> = vec!["-Sy".into(), "--needed".into(), "--noconfirm".into()];
        args.extend(pkgs.iter().map(|s| s.to_string()));
        run_inherit("sudo", &{
            let mut v = vec!["pacman".to_string()];
            v.extend(args);
            v
        })?;
        println!("Готово!");
        return Ok(());
    }
    if command_exists("apt") {
        run_inherit("sudo", &["apt".into(), "update".into()])?;
        let pkgs = [
            "pandoc",
            "typst",
            "texlive-xetex",
            "texlive-extra-utils",
            "texlive-latex-extra",
            "texlive-lang-cyrillic",
            "ghostscript",
            "djvulibre-bin",
            "fonts-dejavu",
            "calibre",
            "poppler-utils",
        ];
        let mut args: Vec<String> = vec!["apt".into(), "install".into(), "-y".into()];
        args.extend(pkgs.iter().map(|s| s.to_string()));
        run_inherit("sudo", &args)?;
        println!("Готово!");
        return Ok(());
    }
    Err("Не найден подходящий менеджер пакетов (pacman или apt).".into())
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("book")
        .to_string()
}

fn ext_lower(path: &Path) -> String {
    path.extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase()
}

fn absolute(path: &Path) -> Result<PathBuf, String> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        let cwd = env::current_dir().map_err(|e| e.to_string())?;
        Ok(cwd.join(path))
    }
}

fn count_pdf_pages(pdf: &Path) -> u32 {
    let out = match Command::new("pdfinfo").arg(pdf).output() {
        Ok(o) => o,
        Err(_) => return 0,
    };
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("Pages:") {
            if let Ok(n) = rest.trim().parse::<u32>() {
                return n;
            }
        }
    }
    0
}

fn make_booklet(
    pdf: &Path,
    output: &Path,
    signature: Option<u32>,
    short_edge: bool,
) -> Result<bool, String> {
    if command_exists("pdfbook2") {
        let mut args: Vec<String> = vec!["--no-crop".into()];
        if short_edge {
            args.push("--short-edge".into());
        }
        if let Some(sig) = signature {
            args.push(format!("--signature={sig}"));
        }
        args.extend([
            "--inner-margin".into(),
            "0".into(),
            "--outer-margin".into(),
            "0".into(),
            "--top-margin".into(),
            "0".into(),
            "--bottom-margin".into(),
            "0".into(),
            pdf.to_string_lossy().into_owned(),
        ]);
        let status = Command::new("pdfbook2")
            .args(&args)
            .stdin(Stdio::inherit())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .status()
            .map_err(|e| format!("не удалось запустить pdfbook2: {e}"))?;
        if !status.success() {
            return Err(format!("pdfbook2 завершился с ошибкой: {status}"));
        }
        let stem = file_stem(pdf);
        let produced = pdf
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(format!("{stem}-book.pdf"));
        if produced.exists() {
            if let Some(parent) = output.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            if output.exists() {
                let _ = fs::remove_file(output);
            }
            fs::rename(&produced, output).map_err(|e| {
                format!(
                    "не удалось переместить {} -> {}: {e}",
                    produced.display(),
                    output.display()
                )
            })?;
            return Ok(true);
        }
        return Err(format!("pdfbook2 не создал {}", produced.display()));
    }

    if command_exists("pdfjam") {
        let preamble = r"\usepackage{everyshi}\makeatletter\EveryShipout{\ifodd\c@page\pdfpageattr{/Rotate 180}\fi}\makeatother";
        let mut base_args: Vec<String> = vec!["--quiet".into(), "--landscape".into()];
        match signature {
            Some(sig) => {
                base_args.push("--signature".into());
                base_args.push(sig.to_string());
            }
            None => {
                base_args.push("--booklet".into());
                base_args.push("true".into());
            }
        }
        base_args.push("--outfile".into());
        base_args.push(output.to_string_lossy().into_owned());
        base_args.push(pdf.to_string_lossy().into_owned());

        let mut with_preamble = base_args.clone();
        let insert_at = 2;
        with_preamble.insert(insert_at, "--preamble".into());
        with_preamble.insert(insert_at + 1, preamble.into());
        if run_quiet("pdfjam", &with_preamble).is_ok() && output.exists() {
            return Ok(true);
        }
        if run_quiet("pdfjam", &base_args).is_ok() && output.exists() {
            return Ok(true);
        }
        return Err("pdfjam не смог создать буклет".into());
    }

    println!("ВНИМАНИЕ: pdfbook2 / pdfjam не найдены; буклет не собран.");
    Ok(false)
}

fn cmd_a5(args: &[String]) -> Result<(), String> {
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut booklet = true;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--no-booklet" => booklet = false,
            "-o" | "--output" => {
                i += 1;
                if i >= args.len() {
                    return Err("после -o нужен путь".into());
                }
                output = Some(PathBuf::from(&args[i]));
            }
            "-h" | "--help" => {
                usage();
                return Ok(());
            }
            arg if arg.starts_with('-') => return Err(format!("неизвестная опция: {arg}")),
            arg => {
                if input.is_some() {
                    return Err("можно указать только один входной файл".into());
                }
                input = Some(PathBuf::from(arg));
            }
        }
        i += 1;
    }
    let input = input.ok_or_else(|| "не указан входной файл".to_string())?;
    if !input.is_file() {
        return Err(format!("файл не найден: {}", input.display()));
    }

    let stem = file_stem(&input);
    let ext = ext_lower(&input);
    let a5_output = output.unwrap_or_else(|| PathBuf::from(format!("{stem}_A5.pdf")));
    let print_output = PathBuf::from(format!("{stem}_PRINT.pdf"));
    let header_tex = format!("{stem}_header.tex");
    fs::write(&header_tex, HEADER_TEX).map_err(|e| e.to_string())?;

    println!("======================================");
    println!("Исходный файл: {}", input.display());
    println!("======================================");

    let result = (|| -> Result<(), String> {
        match ext.as_str() {
            "epub" | "fb2" | "mobi" | "azw3" => {
                let mut target = input.clone();
                let temp_epub = format!("{stem}_temp.epub");
                if ext == "mobi" || ext == "azw3" {
                    if !command_exists("ebook-convert") {
                        return Err("не найден ebook-convert (пакет calibre)".into());
                    }
                    run_quiet(
                        "ebook-convert",
                        &[
                            input.to_string_lossy().into_owned(),
                            temp_epub.clone(),
                        ],
                    )?;
                    target = PathBuf::from(&temp_epub);
                }
                println!("Верстаю книгу с идеальными полями...");
                let args: Vec<String> = vec![
                    target.to_string_lossy().into_owned(),
                    "-o".into(),
                    a5_output.to_string_lossy().into_owned(),
                    "--pdf-engine=xelatex".into(),
                    "-V".into(),
                    "papersize=a5".into(),
                    "-V".into(),
                    "fontsize=11pt".into(),
                    "-V".into(),
                    "documentclass=book".into(),
                    "-V".into(),
                    "classoption=twoside".into(),
                    "-V".into(),
                    "geometry:inner=18mm,outer=8mm,top=14mm,bottom=8mm,includehead,headheight=24pt,headsep=14pt".into(),
                    "-V".into(),
                    "lang=ru-RU".into(),
                    "-V".into(),
                    "mainfont=DejaVu Serif".into(),
                    "-V".into(),
                    "linestretch=1.05".into(),
                    "-H".into(),
                    header_tex.clone(),
                ];
                run_inherit("pandoc", &args)?;
                if ext == "mobi" || ext == "azw3" {
                    let _ = fs::remove_file(&temp_epub);
                }
            }
            "djvu" | "pdf" => {
                println!("Формат: {ext}. Подгоняю рамки под А5...");
                let temp_raw = format!("{stem}_raw.pdf");
                let raw_input = if ext == "djvu" {
                    if !command_exists("ddjvu") {
                        return Err("не найден ddjvu (пакет djvulibre)".into());
                    }
                    run_quiet(
                        "ddjvu",
                        &[
                            "-format=pdf".into(),
                            input.to_string_lossy().into_owned(),
                            temp_raw.clone(),
                        ],
                    )?;
                    PathBuf::from(&temp_raw)
                } else {
                    input.clone()
                };
                let args: Vec<String> = vec![
                    "--twoside".into(),
                    "--trim".into(),
                    "12mm 15mm 12mm 15mm".into(),
                    "--clip".into(),
                    "true".into(),
                    "--scale".into(),
                    "1".into(),
                    "--offset".into(),
                    "5mm 0mm".into(),
                    "--paper".into(),
                    "a5paper".into(),
                    raw_input.to_string_lossy().into_owned(),
                    "--outfile".into(),
                    a5_output.to_string_lossy().into_owned(),
                ];
                run_inherit("pdfjam", &args)?;
                if ext == "djvu" {
                    let _ = fs::remove_file(&temp_raw);
                }
            }
            _ => return Err(format!("формат не поддерживается: {ext}")),
        }

        if a5_output.exists() {
            if booklet {
                println!("Создаю тетради для печати...");
                if make_booklet(&a5_output, &print_output, Some(16), true)? {
                    println!(
                        "ГОТОВО! ЭКРАН: {} | ПЕЧАТЬ: {}",
                        a5_output.display(),
                        print_output.display()
                    );
                }
            } else {
                println!("ГОТОВО! A5 PDF: {}", a5_output.display());
            }
        } else {
            return Err(format!("не создан {}", a5_output.display()));
        }
        Ok(())
    })();

    let _ = fs::remove_file(&header_tex);
    result
}

fn strip_frontmatter(text: &str) -> &str {
    if let Some(rest) = text.strip_prefix("---\n") {
        if let Some(end) = rest.find("\n---\n") {
            return &rest[end + 5..];
        }
    }
    if let Some(rest) = text.strip_prefix("---\r\n") {
        if let Some(end) = rest.find("\r\n---\r\n") {
            return &rest[end + 7..];
        }
    }
    text
}

fn fix_typst_calls(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '#' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        let name_start = i;
        while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
            i += 1;
        }
        if i > name_start && i < chars.len() && chars[i] == '[' {
            let mut k = i + 1;
            let mut depth = 1usize;
            while k < chars.len() && depth > 0 {
                match chars[k] {
                    '[' => depth += 1,
                    ']' => depth -= 1,
                    _ => {}
                }
                k += 1;
            }
            if k < chars.len() && chars[k] == '(' {
                out.extend(&chars[start..k]);
                out.push(' ');
                i = k;
                continue;
            }
        }
        out.push(chars[start]);
        i = start + 1;
    }
    out
}

fn cmd_booklet(args: &[String]) -> Result<(), String> {
    let mut input: Option<PathBuf> = None;
    let mut title: Option<String> = None;
    let mut output_opt: Option<PathBuf> = None;
    let mut forced_signature: Option<u32> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-t" | "--title" => {
                i += 1;
                if i >= args.len() {
                    return Err("после --title нужен текст".into());
                }
                title = Some(args[i].clone());
            }
            "-o" | "--output" => {
                i += 1;
                if i >= args.len() {
                    return Err("после --output нужен путь".into());
                }
                output_opt = Some(PathBuf::from(&args[i]));
            }
            "--signature" => {
                i += 1;
                if i >= args.len() {
                    return Err("после --signature нужно число".into());
                }
                forced_signature = Some(
                    args[i]
                        .parse::<u32>()
                        .map_err(|_| "некорректный --signature".to_string())?,
                );
            }
            "-h" | "--help" => {
                usage();
                return Ok(());
            }
            arg if arg.starts_with('-') => return Err(format!("неизвестная опция: {arg}")),
            arg => {
                if input.is_some() {
                    return Err("можно указать только один вход".into());
                }
                input = Some(PathBuf::from(arg));
            }
        }
        i += 1;
    }

    let input = input.ok_or_else(|| "не указан входной файл или папка".to_string())?;
    let tmp = TempDir::new("booklet")?;
    let template = tmp.path.join("booker_template.typ");
    let filter = tmp.path.join("booker_filter.lua");
    fs::write(&template, BOOKER_TEMPLATE).map_err(|e| e.to_string())?;
    fs::write(&filter, BOOKER_FILTER).map_err(|e| e.to_string())?;

    let (actual_input, stem, use_filter, default_title): (PathBuf, String, bool, Option<String>) =
        if input.is_dir() {
            let real = fs::canonicalize(&input).unwrap_or(input.clone());
            let dir_name = real
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("book")
                .to_string();
            let mut md_files: Vec<PathBuf> = fs::read_dir(&input)
                .map_err(|e| format!("не удалось прочитать {}: {e}", input.display()))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_file() && ext_lower(p) == "md")
                .collect();
            md_files.sort();
            if md_files.is_empty() {
                return Err(format!(
                    "в папке {} не найдено .md файлов",
                    input.display()
                ));
            }
            println!("==> Обнаружена папка со статьями: {}", input.display());
            let book_title = title.clone().unwrap_or_else(|| dir_name.clone());
            println!("==> Название сборника: '{}'", book_title);
            println!("==> Найдено статей: {}", md_files.len());
            for f in &md_files {
                println!("    • {}", f.file_name().unwrap_or_default().to_string_lossy());
            }
            let combined = tmp.path.join("combined.md");
            let mut body = format!(
                "---\ntitle: \"{}\"\nauthor: \"Сборник статей\"\nlang: \"ru\"\n---\n\n",
                book_title.replace('"', "\\\"")
            );
            for f in &md_files {
                let content = fs::read_to_string(f)
                    .map_err(|e| format!("не удалось прочитать {}: {e}", f.display()))?;
                let clean = strip_frontmatter(&content).trim();
                body.push_str(clean);
                body.push_str("\n\n");
            }
            fs::write(&combined, body).map_err(|e| e.to_string())?;
            (combined, dir_name, false, Some(book_title))
        } else if input.is_file() {
            let stem = file_stem(&input);
            let is_md = ext_lower(&input) == "md";
            (input.clone(), stem, !is_md, title.clone())
        } else {
            return Err(format!("файл или папка не найдены: {}", input.display()));
        };

    let intermediate_typ = tmp.path.join("book.typ");
    let media_dir = tmp.path.join("media");
    let template_arg = template.to_string_lossy().into_owned();
    let media_arg = media_dir.to_string_lossy().into_owned();
    let intermediate_arg = intermediate_typ.to_string_lossy().into_owned();
    let mut pandoc_args: Vec<String> = vec![
        actual_input.to_string_lossy().into_owned(),
        "--to=typst".into(),
        format!("--template={template_arg}"),
        "--wrap=none".into(),
        format!("--extract-media={media_arg}"),
    ];
    if use_filter {
        pandoc_args.push(format!("--lua-filter={}", filter.display()));
    }
    if let Some(t) = &default_title {
        pandoc_args.push("-V".into());
        pandoc_args.push(format!("title={t}"));
    }
    pandoc_args.push(format!("--output={intermediate_arg}"));
    println!("==> Конвертация {stem} через Pandoc...");
    run_inherit("pandoc", &pandoc_args)?;

    let raw_typ = fs::read_to_string(&intermediate_typ).map_err(|e| e.to_string())?;
    fs::write(&intermediate_typ, fix_typst_calls(&raw_typ)).map_err(|e| e.to_string())?;

    let a5_output = absolute(Path::new(&format!("{stem}.pdf")))?;
    let booklet_output = match output_opt {
        Some(p) => absolute(&p)?,
        None => absolute(Path::new(&format!("{stem}_booklet.pdf")))?,
    };
    if let Some(parent) = a5_output.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    println!("==> Компиляция A5 PDF через Typst...");
    let status = Command::new("typst")
        .args([
            "compile",
            intermediate_typ.to_string_lossy().as_ref(),
            a5_output.to_string_lossy().as_ref(),
        ])
        .current_dir(&tmp.path)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|e| format!("не удалось запустить typst: {e}"))?;
    if !status.success() {
        return Err(format!("typst завершился с ошибкой: {status}"));
    }

    println!("==> Спуск полос (создание книжных тетрадей для печати)...");
    let pages = count_pdf_pages(&a5_output);
    let signature = if let Some(sig) = forced_signature {
        Some(sig)
    } else if pages > 0 && pages <= 48 {
        println!(
            "==> Объем: {pages} стр. Верстка: единая брошюра со сгибом по центру (short-edge)"
        );
        None
    } else {
        if pages > 0 {
            println!(
                "==> Объем: {pages} стр. Верстка: книжные тетради по 16 страниц (short-edge)"
            );
        }
        Some(16)
    };

    if make_booklet(&a5_output, &booklet_output, signature, true)? {
        let sheets = count_pdf_pages(&booklet_output);
        println!("==========================================================");
        println!(" [✓] Успешно создан буклет!");
        println!("==========================================================");
        println!(
            " • A5 исходник:    {} ({pages} стр.)",
            a5_output.display()
        );
        println!(
            " • Готовый буклет: {} ({sheets} листов A4)",
            booklet_output.display()
        );
        println!();
        println!(" 🖨️  Инструкция по печати:");
        println!("   1. Откройте {} (или отправьте: lp {})", booklet_output.display(), booklet_output.display());
        println!("   2. В параметрах печати выберите: 'Двусторонняя печать по КОРОТКОМУ краю'");
        println!("   3. Сложите полученные листы пополам в тетради и сшейте.");
        println!("==========================================================");
    } else {
        println!("Сгенерирован обычный A5 PDF: {}", a5_output.display());
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        usage();
        return;
    };
    let rest = &args[1..];
    let result = match cmd {
        "-h" | "--help" => {
            usage();
            Ok(())
        }
        "install" => install_deps(),
        "a5" => cmd_a5(rest),
        "booklet" => cmd_booklet(rest),
        other => Err(format!("неизвестная команда: {other}")),
    };
    if let Err(e) = result {
        eprintln!("Ошибка: {e}");
        std::process::exit(1);
    }
}
