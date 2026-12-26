use std::env;
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::unix::fs::FileTypeExt;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const RED: &str = "\x1b[0;31m";
const GREEN: &str = "\x1b[0;32m";
const YELLOW: &str = "\x1b[1;33m";
const CYAN: &str = "\x1b[0;36m";
const NC: &str = "\x1b[0m";

struct Reporter {
    report: File,
}

impl Reporter {
    fn new(path: &str) -> io::Result<Self> {
        Ok(Self {
            report: File::create(path)?,
        })
    }

    fn emit(&mut self, text: &str) {
        print!("{text}");
        let _ = io::stdout().flush();
        let _ = self.report.write_all(strip_ansi(text).as_bytes());
    }

    fn line(&mut self, text: &str) {
        self.emit(&format!("{text}\n"));
    }

    fn header(&mut self, title: &str) {
        self.line(&format!(
            "\n{CYAN}===================================================================={NC}"
        ));
        self.line(&format!("{CYAN}  {title}{NC}"));
        self.line(&format!(
            "{CYAN}===================================================================={NC}"
        ));
    }

    fn output(&mut self, out: &Output) {
        let stdout = String::from_utf8_lossy(&out.stdout);
        if !stdout.is_empty() {
            self.emit(&stdout);
            if !stdout.ends_with('\n') {
                self.emit("\n");
            }
        }
        let stderr = String::from_utf8_lossy(&out.stderr);
        if !stderr.is_empty() {
            self.emit(&stderr);
            if !stderr.ends_with('\n') {
                self.emit("\n");
            }
        }
    }
}

fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_escape = false;
    for ch in text.chars() {
        if in_escape {
            if ch.is_ascii_alphabetic() {
                in_escape = false;
            }
        } else if ch == '\x1b' {
            in_escape = true;
        } else {
            out.push(ch);
        }
    }
    out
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

fn run(program: &str, args: &[&str]) -> Option<Output> {
    Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .ok()
}

fn run_filtered(reporter: &mut Reporter, out: &Output, patterns: &[&str]) {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    for line in stdout.lines().chain(stderr.lines()) {
        if patterns.iter().any(|p| line.contains(p)) {
            reporter.line(line);
        }
    }
}

fn prompt(message: &str) -> String {
    let mut stdout = io::stdout();
    let _ = write!(stdout, "{message}");
    let _ = stdout.flush();
    let mut line = String::new();
    let _ = io::stdin().read_line(&mut line);
    line.trim().to_string()
}

fn euid_is_root() -> bool {
    Command::new("id")
        .arg("-u")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "0")
        .unwrap_or(false)
}

fn usage() {
    eprintln!("{RED}Запустите скрипт через sudo: sudo check_ssd /dev/sdX{NC}");
    eprintln!("{YELLOW}Использование: sudo check_ssd /dev/sdX{NC}");
    eprintln!("Доступные диски:");
    if let Some(out) = run(
        "lsblk",
        &["-d", "-o", "NAME,TRAN,SIZE,MODEL,SERIAL"],
    ) {
        print!("{}", String::from_utf8_lossy(&out.stdout));
    }
}

fn main() {
    if !euid_is_root() {
        usage();
        std::process::exit(1);
    }

    let args: Vec<String> = env::args().collect();
    if args.len() != 2 {
        usage();
        std::process::exit(1);
    }

    let dev = &args[1];
    let dev_path = Path::new(dev);
    let is_block = fs::metadata(dev_path)
        .map(|m| m.file_type().is_block_device())
        .unwrap_or(false);
    if !is_block {
        eprintln!("{RED}Ошибка: {dev} не является блочным устройством.{NC}");
        std::process::exit(1);
    }

    let dev_name = dev_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("disk");
    let stamp = run("date", &["+%Y%m%d_%H%M%S"])
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "unknown".to_string());
    let report_path = format!("ssd_report_{dev_name}_{stamp}.txt");

    let mut r = match Reporter::new(&report_path) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{RED}Не удалось создать отчёт {report_path}: {e}{NC}");
            std::process::exit(1);
        }
    };

    r.header("1. БАЗОВАЯ ИНФОРМАЦИЯ И ТОПОЛОГИЯ USB");
    if let Some(out) = run(
        "lsblk",
        &[
            "-d",
            "-o",
            "NAME,TRAN,SIZE,PHY-SEC,LOG-SEC,ROTA,MODEL,REV,SERIAL",
            dev,
        ],
    ) {
        r.output(&out);
    }

    let mut tran = "unknown".to_string();
    if let Some(out) = run("lsblk", &["-dn", "-o", "TRAN", dev]) {
        let t = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !t.is_empty() {
            tran = t;
        }
    }
    r.line(&format!("\nТип подключения: {YELLOW}{tran}{NC}"));
    if tran == "usb" {
        r.line("\nДерево USB (ищите Driver=uas — это UASP, он быстрее; usb-storage — старый BOT):");
        if let Some(out) = run("lsusb", &["-t"]) {
            r.output(&out);
        }
    } else {
        r.line(&format!(
            "{YELLOW}Внимание: диск определился не как USB ({tran}). Будьте осторожны с тестами записи!{NC}"
        ));
    }

    r.header("2. ИДЕНТИФИКАЦИЯ (СЕРИЙНИК, ПРОШИВКА, ВОЗМОЖНОСТИ ATA)");
    r.line(&format!("{YELLOW}--- udevadm ---{NC}"));
    if let Some(out) = run("udevadm", &["info", "--query=property", "--name", dev]) {
        run_filtered(
            &mut r,
            &out,
            &[
                "ID_MODEL",
                "ID_SERIAL",
                "ID_REVISION",
                "ID_USB_DRIVER",
                "ID_VENDOR",
            ],
        );
    }

    r.line(&format!("\n{YELLOW}--- hdparm -I (ATA Identify) ---{NC}"));
    if command_exists("hdparm") {
        if let Some(out) = run("hdparm", &["-I", dev]) {
            let mut matched = false;
            let stdout = String::from_utf8_lossy(&out.stdout);
            for line in stdout.lines() {
                if [
                    "Model Number",
                    "Serial Number",
                    "Firmware Revision",
                    "Transport",
                    "SATA",
                    "TRIM",
                    "Nominal Media Rotation",
                    "device size with M = 1000",
                ]
                .iter()
                .any(|p| line.contains(p))
                {
                    r.line(line);
                    matched = true;
                }
            }
            if !matched {
                r.line("hdparm не смог прочитать ATA-данные через этот USB-мост.");
            }
        } else {
            r.line("hdparm не смог прочитать ATA-данные через этот USB-мост.");
        }
    } else {
        r.line("hdparm не установлен.");
    }

    r.header("3. SMART, ЗДОРОВЬЕ И ИСПОЛЬЗОВАННЫЙ РЕСУРС");
    let mut smart_opts: Option<&str> = None;
    let mut smart_ok = false;
    for opt in [None, Some("-d sat"), Some("-d usbjmicron")] {
        let ok = match opt {
            None => run("smartctl", &["-i", dev])
                .map(|o| o.status.success())
                .unwrap_or(false),
            Some(prefix) => {
                let mut parts = prefix.split_whitespace();
                let d = parts.next().unwrap_or("");
                let mode = parts.next().unwrap_or("");
                run("smartctl", &[d, mode, "-i", dev])
                    .map(|o| o.status.success())
                    .unwrap_or(false)
            }
        };
        if ok {
            smart_ok = true;
            smart_opts = opt;
            if opt == Some("-d sat") {
                r.line(&format!(
                    "{GREEN}Обнаружен SAT-мост: используется флаг -d sat{NC}"
                ));
            } else if opt == Some("-d usbjmicron") {
                r.line(&format!(
                    "{GREEN}Обнаружен мост JMicron: используется флаг -d usbjmicron{NC}"
                ));
            }
            break;
        }
    }

    if !smart_ok {
        r.line(&format!(
            "{RED}Не удалось прочитать SMART. Возможно, USB-переходник не поддерживает трансляцию SMART (SAT).{NC}"
        ));
    } else {
        let base: Vec<&str> = match smart_opts {
            None => vec![],
            Some(s) => s.split_whitespace().collect(),
        };
        for (title, flag) in [
            ("Общая информация SMART", "-i"),
            ("Статус здоровья", "-H"),
            ("Ключевые атрибуты (ресурс, наработка, ошибки, температура)", "-A"),
        ] {
            r.line(&format!("\n{YELLOW}--- {title} ---{NC}"));
            let mut cmd_args = base.clone();
            cmd_args.push(flag);
            cmd_args.push(dev);
            if let Some(out) = run("smartctl", &cmd_args) {
                r.output(&out);
            }
        }
    }

    r.header("4. ПОДСКАЗКИ ПО КОНТРОЛЛЕРУ И NAND");
    r.line("В Linux нет универсальной утилиты для чтения ID флеш-памяти через USB-SATA.");
    r.line("Обратите внимание на поля 'Firmware Revision' и 'Model Number' выше:");
    r.line("  - Прошивки вида SBFM / SBFK / SBM... часто указывают на Phison (S11 / S12).");
    r.line("  - Прошивки вида R0... / S0... / V0... часто указывают на Silicon Motion (SM2258XT / SM2259XT).");
    r.line("  - Для точного определения банок памяти и контроллера используйте утилиты VLO (flash_id) под Windows.");

    r.header("5. ПРОВЕРКА РЕАЛЬНОГО ОБЪЕМА (f3probe)");
    let mounted: Vec<String> = run("lsblk", &["-no", "MOUNTPOINT", dev])
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if !mounted.is_empty() {
        r.line(&format!(
            "{RED}Диск смонтирован ({}). Размонтируйте разделы перед тестами записи!{NC}",
            mounted.join(", ")
        ));
    }

    if command_exists("f3probe") {
        r.line(&format!(
            "{YELLOW}f3probe проверяет реальный объем диска (выявляет фейковые SSD).{NC}"
        ));
        r.line(&format!(
            "{RED}ВНИМАНИЕ: тест перезаписывает сектора и УНИЧТОЖИТ данные на {dev}!{NC}"
        ));
        let answer = prompt(&format!(
            "Запустить f3probe --destructive --time-ops {dev}? (введите YES для запуска): "
        ));
        if answer == "YES" {
            if !mounted.is_empty() {
                r.line(&format!(
                    "{RED}Отмена: сначала размонтируйте все разделы на {dev}.{NC}"
                ));
            } else if let Some(out) = run("f3probe", &["--destructive", "--time-ops", dev]) {
                r.output(&out);
            }
        } else {
            r.line("Проверка f3probe пропущена.");
        }
    } else {
        r.line(&format!(
            "{YELLOW}f3probe не найден. Установите пакет 'f3' из AUR для проверки реального объема.{NC}"
        ));
    }

    r.header("6. БЕНЧМАРКИ СКОРОСТИ (fio)");
    if !command_exists("fio") {
        r.line(&format!(
            "{RED}fio не установлен. Пропускаем тесты скорости.{NC}"
        ));
        r.line(&format!(
            "\n{GREEN}Полный отчёт сохранён в файл: {report_path}{NC}"
        ));
        return;
    }

    r.line(&format!(
        "{GREEN}Запуск безопасных тестов ЧТЕНИЯ (direct=1, в обход кэша RAM)...{NC}"
    ));
    r.line("Учтите: USB 3.0 (5 Gbps) обычно ограничивает линейную скорость на уровне ~400–450 МБ/с.");

    let run_fio = |r: &mut Reporter, name: &str, rw: &str, bs: &str, iodepth: &str, numjobs: &str| {
        r.line(&format!(
            "\n{YELLOW}>>> Тест: {name} (rw={rw}, bs={bs}, QD={iodepth}, jobs={numjobs}){NC}"
        ));
        let args = [
            format!("--name={name}"),
            format!("--filename={dev}"),
            "--ioengine=libaio".to_string(),
            "--direct=1".to_string(),
            format!("--rw={rw}"),
            format!("--bs={bs}"),
            format!("--iodepth={iodepth}"),
            format!("--numjobs={numjobs}"),
            "--size=1G".to_string(),
            "--runtime=15".to_string(),
            "--time_based".to_string(),
            "--group_reporting".to_string(),
            "--output-format=normal".to_string(),
        ];
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        if let Some(out) = run("fio", &refs) {
            run_filtered(r, &out, &["READ:", "WRITE:", "IOPS=", "lat (", "clat ("]);
        }
    };

    run_fio(&mut r, "SEQ_READ_1M_QD1", "read", "1M", "1", "1");
    run_fio(&mut r, "SEQ_READ_1M_QD32", "read", "1M", "32", "1");
    run_fio(&mut r, "RAND_READ_4K_QD1", "randread", "4k", "1", "1");
    run_fio(&mut r, "RAND_READ_4K_QD32", "randread", "4k", "32", "4");

    r.line(&format!(
        "\n{RED}ВНИМАНИЕ: Тесты ЗАПИСИ напрямую на {dev} ПОЛНОСТЬЮ УНИЧТОЖАТ таблицу разделов и данные!{NC}"
    ));
    let write_answer =
        prompt("Запустить деструктивные тесты ЗАПИСИ (Seq 1M, Rand 4K)? (введите YES для запуска): ");
    if write_answer == "YES" {
        if !mounted.is_empty() {
            r.line(&format!(
                "{RED}Отмена: диск смонтирован. Размонтируйте разделы на {dev} и повторите.{NC}"
            ));
        } else {
            run_fio(&mut r, "SEQ_WRITE_1M_QD1", "write", "1M", "1", "1");
            run_fio(&mut r, "SEQ_WRITE_1M_QD32", "write", "1M", "32", "1");
            run_fio(&mut r, "RAND_WRITE_4K_QD1", "randwrite", "4k", "1", "1");
            run_fio(&mut r, "RAND_WRITE_4K_QD32", "randwrite", "4k", "32", "4");
        }
    } else {
        r.line("Тесты записи пропущены.");
    }

    r.header("ГОТОВО");
    r.line(&format!(
        "{GREEN}Полный отчёт сохранён в файл: {report_path}{NC}"
    ));
}
