use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const DEFAULT_CONFIG: &str = "/etc/amnezia/amneziawg/usa1.conf";
const METRIC: &str = "555";

const DOMAINS: &[&str] = &[
    "github.com",
    "api.github.com",
    "github.io",
    "raw.githubusercontent.com",
    "codeberg.org",
    "v2.codeberg.org",
    "aur.archlinux.org",
    "archlinux.org",
    "pkgbuild.com",
    "elibrary.ru",
    "www.elibrary.ru",
    "reddit.com",
    "www.reddit.com",
    "old.reddit.com",
    "out.reddit.com",
    "gql.reddit.com",
    "gateway.reddit.com",
    "oauth.reddit.com",
    "sh.reddit.com",
    "i.redd.it",
    "v.redd.it",
    "preview.redd.it",
    "redd.it",
    "www.redditstatic.com",
    "redditmedia.com",
    "styles.redditmedia.com",
    "b.thumbs.redditmedia.com",
    "a.thumbs.redditmedia.com",
    "ozon.ru",
    "www.ozon.ru",
    "m.ozon.ru",
    "seller.ozon.ru",
    "api.ozon.ru",
    "api-seller.ozon.ru",
    "cdn.ozon.ru",
    "travel.ozon.ru",
    "fresh.ozon.ru",
    "bank.ozon.ru",
    "finance.ozon.ru",
    "ozon.st",
    "www.ozon.st",
];

const STATIC_CIDRS: &[&str] = &[
    "140.82.112.0/20",
    "192.30.252.0/22",
    "185.199.108.0/22",
    "143.55.64.0/21",
    "217.197.84.140/32",
    "95.216.144.15/32",
    "195.209.52.65/32",
    "195.209.52.70/32",
    "151.101.1.140/32",
    "151.101.65.140/32",
    "151.101.129.140/32",
    "151.101.193.140/32",
    "185.73.192.0/22",
    "194.9.210.0/23",
    "31.130.140.0/22",
];

const CODEBERG_IPS: &[&str] = &["217.197.84.140", "209.126.35.78", "209.126.35.79"];
const ELIBRARY_IPS: &[&str] = &["195.209.52.65", "195.209.52.70"];
const REDDIT_IPS: &[&str] = &[
    "151.101.1.140",
    "151.101.65.140",
    "151.101.129.140",
    "151.101.193.140",
];
const FALLBACK_GITHUB: &[&str] = &[
    "140.82.112.0/20",
    "192.30.252.0/22",
    "185.199.108.0/22",
    "143.55.64.0/21",
];

fn usage() {
    println!(
        r#"vpn — AmneziaWG bypass и управление маршрутами в одном бинарнике

Использование:
  vpn setup [config]   Добавить PostUp/PostDown хуки в конфиг AmneziaWG
                       (по умолчанию: $AMNEZIA_CONFIG или /etc/amnezia/amneziawg/usa1.conf)
  vpn add              Добавить bypass-маршруты и policy rules (нужен root)
  vpn del              Удалить bypass-маршруты по metric 555 и правила 998-1002 (нужен root)
  vpn clean            Агрессивно очистить старые bypass-маршруты/rules (нужен root)
  vpn test             Показать IPv4-адреса, в которые резолвятся домены bypass
  vpn install          Установить amneziawg через apt (PPA amnezia/ppa)
  vpn help             Эта справка
"#
    );
}

fn is_root() -> bool {
    Command::new("id")
        .arg("-u")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "0")
        .unwrap_or(false)
}

fn require_root() {
    if !is_root() {
        eprintln!("Эта команда требует root: запустите через sudo.");
        std::process::exit(1);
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

fn log(message: &str) {
    println!("[Bypass] {message}");
    let _ = Command::new("logger")
        .args(["-t", "amneziawg-bypass", message])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn run_inherit(program: &str, args: &[&str]) -> Result<(), String> {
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

fn capture(program: &str, args: &[&str]) -> Option<String> {
    Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
}

fn ip_ok(args: &[&str]) -> bool {
    Command::new("ip")
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn is_valid_ipv4_literal(value: &str) -> bool {
    if let Some((ip, prefix)) = value.split_once('/') {
        if ip.parse::<Ipv4Addr>().is_err() {
            return false;
        }
        matches!(prefix.parse::<u8>(), Ok(p) if p <= 32)
    } else {
        value.parse::<Ipv4Addr>().is_ok()
    }
}

fn resolve_domains(domains: &[&str]) -> BTreeSet<String> {
    let mut ips = BTreeSet::new();
    for domain in domains {
        if let Ok(addrs) = (*domain, 80).to_socket_addrs() {
            for addr in addrs {
                if let IpAddr::V4(v4) = addr.ip() {
                    ips.insert(v4.to_string());
                }
            }
        }
    }
    ips
}

fn extract_ipv4_literals(json: &str) -> Vec<String> {
    let mut out = BTreeSet::new();
    let bytes = json.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'"' {
            i += 1;
            continue;
        }
        let start = i + 1;
        i += 1;
        while i < bytes.len() && bytes[i] != b'"' {
            if bytes[i] == b'\\' {
                i += 2;
            } else {
                i += 1;
            }
        }
        if i < bytes.len() {
            let value = &json[start..i];
            if is_valid_ipv4_literal(value) {
                out.insert(value.to_string());
            }
            i += 1;
        }
    }
    out.into_iter().collect()
}

fn fetch_github_ips(connect_timeout: &str, max_time: Option<&str>) -> Vec<String> {
    let mut args: Vec<&str> = vec!["-s"];
    args.push("--connect-timeout");
    args.push(connect_timeout);
    if let Some(max) = max_time {
        args.push("--max-time");
        args.push(max);
    }
    args.push("https://api.github.com/meta");
    match capture("curl", &args) {
        Some(body) if !body.is_empty() => extract_ipv4_literals(&body),
        _ => vec![],
    }
}

fn parse_default_route(line: &str) -> Option<(String, String)> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let gw = tokens.iter().position(|t| *t == "via").and_then(|i| tokens.get(i + 1))?;
    let dev = tokens.iter().position(|t| *t == "dev").and_then(|i| tokens.get(i + 1))?;
    Some((gw.to_string(), dev.to_string()))
}

fn detect_main_gateway(wg_iface: &str, avoid_vpn: bool) -> Option<(String, String)> {
    if let Some(out) = capture("ip", &["route", "show", "table", "main", "default"]) {
        for line in out.lines() {
            if let Some(pair) = parse_default_route(line) {
                return Some(pair);
            }
        }
    }
    let mut args = vec!["route", "get", "8.8.8.8"];
    let _ = &mut args;
    if let Some(out) = capture("ip", &args) {
        for line in out.lines() {
            if avoid_vpn
                && (line.contains(wg_iface)
                    || line.contains("neth")
                    || line.contains("usa")
                    || line.contains("awg")
                    || line.contains("tun")
                    || line.contains("tap"))
            {
                continue;
            }
            if let Some(pair) = parse_default_route(line) {
                return Some(pair);
            }
        }
    }
    if avoid_vpn {
        if let Some(out) = capture("ip", &["route", "show", "default"]) {
            for line in out.lines() {
                if ["usa", "neth", "awg", "tun", "tap"].iter().any(|m| line.contains(m)) {
                    continue;
                }
                if let Some(pair) = parse_default_route(line) {
                    return Some(pair);
                }
            }
        }
    }
    None
}

fn detect_real_ip(dev: &str) -> Option<String> {
    let out = capture("ip", &["-4", "addr", "show", "dev", dev])?;
    for line in out.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("inet ") {
            if let Some(token) = rest.split_whitespace().next() {
                return Some(token.split('/').next().unwrap_or(token).to_string());
            }
        }
    }
    None
}

fn check_requirements() {
    for tool in ["ip", "curl"] {
        if !command_exists(tool) {
            log(&format!(
                "ERROR: Required tool '{tool}' is missing. Aborting for safety."
            ));
            std::process::exit(1);
        }
    }
}

fn del_routes() {
    log(&format!("Cleaning up routes (Metric {METRIC})..."));
    if let Some(out) = capture("ip", &["route", "show"]) {
        for line in out.lines() {
            if line.contains(&format!("metric {METRIC}")) {
                if let Some(ip) = line.split_whitespace().next() {
                    ip_ok(&["route", "del", ip, "metric", METRIC]);
                }
            }
        }
    }
    for prio in ["998", "999", "1000", "1001", "1002"] {
        while ip_ok(&["rule", "del", "priority", prio]) {}
    }
    log("Cleanup complete.");
}

struct RealNet {
    gw: String,
    dev: String,
    ip: String,
}

fn get_real_networking(wg_iface: &str) -> Result<RealNet, String> {
    let (gw, dev) = detect_main_gateway(wg_iface, true)
        .ok_or_else(|| "CRITICAL: Physical gateway detection failed. Safety abort.".to_string())?;
    let ip = detect_real_ip(&dev).unwrap_or_default();
    if command_exists("ping") {
        let ok = Command::new("ping")
            .args(["-c", "1", "-W", "1", &gw])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            log(&format!(
                "WARNING: Gateway {gw} not responding to ping, but we will proceed with caution."
            ));
        }
    }
    Ok(RealNet { gw, dev, ip })
}

fn torrent_ports() -> BTreeSet<String> {
    let mut ports = BTreeSet::new();
    let mut configs: Vec<PathBuf> = Vec::new();
    if let Ok(home) = env::var("HOME") {
        configs.push(
            Path::new(&home)
                .join(".config/qBittorrent/qBittorrent.conf"),
        );
    }
    if let Ok(homes) = fs::read_dir("/home") {
        for entry in homes.flatten() {
            configs.push(
                entry
                    .path()
                    .join(".config/qBittorrent/qBittorrent.conf"),
            );
        }
    }
    for conf in configs {
        if let Ok(text) = fs::read_to_string(conf) {
            for line in text.lines() {
                let lower = line.to_lowercase();
                if lower.contains("session\\port=") {
                    if let Some((_, value)) = line.split_once('=') {
                        let p = value.trim();
                        if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) {
                            ports.insert(p.to_string());
                        }
                    }
                }
            }
        }
    }
    for p in ["45088", "51413", "6881"] {
        ports.insert(p.to_string());
    }
    ports
}

fn cmd_add() {
    require_root();
    check_requirements();
    let wg_iface = env::var("WG_IFACE").unwrap_or_else(|_| {
        let cfg = env::var("AMNEZIA_CONFIG").unwrap_or_else(|_| DEFAULT_CONFIG.to_string());
        Path::new(&cfg)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("usa1")
            .to_string()
    });

    del_routes();
    let net = match get_real_networking(&wg_iface) {
        Ok(n) => n,
        Err(e) => {
            log(&e);
            std::process::exit(1);
        }
    };
    let gw = &net.gw;
    let dev = &net.dev;
    let real_ip = &net.ip;
    log(&format!(
        "Injecting bypass via {gw} on {dev} (IP: {})...",
        if real_ip.is_empty() { "unknown" } else { real_ip }
    ));

    let mut all_ips: BTreeSet<String> = STATIC_CIDRS.iter().map(|s| s.to_string()).collect();
    let resolved = resolve_domains(DOMAINS);
    if !resolved.is_empty() {
        log("Resolved domains successfully");
        all_ips.extend(resolved);
    }
    let gh_meta = fetch_github_ips("2", None);
    if !gh_meta.is_empty() {
        log("Fetched GitHub Meta API successfully");
        all_ips.extend(gh_meta);
    }

    let mut added_count = 0usize;
    for ip in &all_ips {
        if is_valid_ipv4_literal(ip)
            && ip_ok(&["route", "add", ip, "via", gw.as_str(), "dev", dev.as_str(), "metric", METRIC])
        {
            added_count += 1;
        }
    }

    ip_ok(&["rule", "add", "oif", dev.as_str(), "table", "main", "priority", "1000"]);
    log(&format!(
        "Added interface bypass rule for oif {dev} (priority 1000)"
    ));
    if !real_ip.is_empty() {
        ip_ok(&["rule", "add", "from", real_ip.as_str(), "table", "main", "priority", "999"]);
        log(&format!(
            "Added source IP bypass rule for from {real_ip} (priority 999)"
        ));
    }
    ip_ok(&["rule", "add", "iif", dev.as_str(), "table", "main", "priority", "998"]);

    for port in torrent_ports() {
        if port.chars().all(|c| c.is_ascii_digit()) {
            ip_ok(&["rule", "add", "ipproto", "tcp", "sport", port.as_str(), "table", "main", "priority", "1001"]);
            ip_ok(&["rule", "add", "ipproto", "udp", "sport", port.as_str(), "table", "main", "priority", "1001"]);
            ip_ok(&["rule", "add", "ipproto", "tcp", "dport", port.as_str(), "table", "main", "priority", "1002"]);
            ip_ok(&["rule", "add", "ipproto", "udp", "dport", port.as_str(), "table", "main", "priority", "1002"]);
            log(&format!(
                "Added port bypass rules for torrent port {port} (priorities 1001-1002)"
            ));
        }
    }
    log(&format!(
        "Successfully injected {added_count} bypass routes."
    ));
}

fn cmd_del() {
    require_root();
    del_routes();
}

fn del_route(ip: &str, gw: &str, dev: &str) {
    if let Some(out) = capture("ip", &["route", "show", ip]) {
        if out.lines().any(|l| l.contains(dev)) {
            println!("Deleting route: {ip}");
            ip_ok(&["route", "del", ip, "via", gw, "dev", dev]);
        }
    }
}

fn cmd_clean() {
    require_root();
    println!("Checking for bypass routes to clean...");

    let (gw, dev) = match detect_main_gateway("usa1", true) {
        Some(v) => v,
        None => {
            eprintln!("Could not detect default gateway. Please check your connection.");
            std::process::exit(1);
        }
    };
    println!("Detected default gateway: {gw} on {dev}");

    for ip in CODEBERG_IPS {
        del_route(ip, &gw, &dev);
    }

    let arch_domains = ["aur.archlinux.org", "archlinux.org"];
    for ip in resolve_domains(&arch_domains) {
        del_route(&ip, &gw, &dev);
    }

    println!("Attempting to fetch GitHub IPs (timeout 5s)...");
    let gh_ips = fetch_github_ips("5", Some("10"));
    if !gh_ips.is_empty() {
        for ip in gh_ips {
            del_route(&ip, &gw, &dev);
        }
    } else {
        println!("GitHub API unreachable, skipping dynamic cleanup. Using fallback ranges...");
        for ip in FALLBACK_GITHUB {
            del_route(ip, &gw, &dev);
        }
    }

    for ip in ELIBRARY_IPS {
        del_route(ip, &gw, &dev);
    }
    for ip in resolve_domains(&["elibrary.ru", "www.elibrary.ru"]) {
        del_route(&ip, &gw, &dev);
    }

    for ip in REDDIT_IPS {
        del_route(ip, &gw, &dev);
    }
    for ip in resolve_domains(&[
        "reddit.com", "www.reddit.com", "old.reddit.com", "out.reddit.com",
        "gql.reddit.com", "gateway.reddit.com", "oauth.reddit.com", "sh.reddit.com",
        "i.redd.it", "v.redd.it", "preview.redd.it", "redd.it",
        "www.redditstatic.com", "redditmedia.com", "styles.redditmedia.com",
        "b.thumbs.redditmedia.com", "a.thumbs.redditmedia.com",
    ]) {
        del_route(&ip, &gw, &dev);
    }

    for cidr in ["185.73.192.0/22", "194.9.210.0/23", "31.130.140.0/22"] {
        del_route(cidr, &gw, &dev);
    }
    for ip in resolve_domains(&[
        "ozon.ru", "www.ozon.ru", "m.ozon.ru", "seller.ozon.ru",
        "api.ozon.ru", "api-seller.ozon.ru", "cdn.ozon.ru",
        "travel.ozon.ru", "fresh.ozon.ru", "bank.ozon.ru", "finance.ozon.ru",
        "ozon.st", "www.ozon.st",
    ]) {
        del_route(&ip, &gw, &dev);
    }

    println!("Searching for remaining 'garbage' host routes via {gw}...");
    if let Some(out) = capture("ip", &["route", "show"]) {
        for line in out.lines() {
            if line.contains(&format!("via {gw}")) && !line.contains("default") {
                if let Some(ip) = line.split_whitespace().next() {
                    if ip.parse::<Ipv4Addr>().is_ok() {
                        println!("Found garbage IPv4: {ip}");
                        del_route(ip, &gw, &dev);
                    }
                }
            }
        }
    }

    let gw6 = capture("ip", &["-6", "route", "show", "default"]).and_then(|out| {
        out.lines()
            .filter(|l| !l.contains("usa1"))
            .find_map(parse_default_route)
    });
    if let Some((gw6, dev6)) = gw6 {
        println!("Searching for remaining 'garbage' IPv6 host routes via {gw6}...");
        if let Some(out) = capture("ip", &["-6", "route", "show"]) {
            for line in out.lines() {
                if line.contains(&format!("via {gw6}")) && !line.contains("default") {
                    if let Some(ip) = line.split_whitespace().next() {
                        println!("Found garbage IPv6: {ip}");
                        ip_ok(&["-6", "route", "del", ip, "via", &gw6, "dev", &dev6]);
                    }
                }
            }
        }
    }

    for prio in ["998", "999", "1000", "1001", "1002"] {
        while ip_ok(&["rule", "del", "priority", prio]) {}
    }

    println!("Cleanup finished.");
    if let Some(out) = capture("ip", &["route", "show"]) {
        for line in out.lines() {
            if line.contains(&format!("via {gw}")) && !line.contains("default") {
                println!("{line}");
            }
        }
    }
}

fn cmd_test() {
    for ip in resolve_domains(DOMAINS) {
        println!("{ip}");
    }
}

fn cmd_setup(args: &[String]) {
    require_root();
    check_requirements();
    let config = args
        .first()
        .cloned()
        .or_else(|| env::var("AMNEZIA_CONFIG").ok())
        .unwrap_or_else(|| DEFAULT_CONFIG.to_string());
    let config_path = Path::new(&config);
    if !config_path.is_file() {
        log(&format!("ERROR: Config {config} not found."));
        std::process::exit(1);
    }
    let exe = env::current_exe()
        .ok()
        .map(|p| fs::canonicalize(&p).unwrap_or(p))
        .unwrap_or_else(|| PathBuf::from("vpn"));
    let exe_str = exe.to_string_lossy().to_string();

    let content = match fs::read_to_string(config_path) {
        Ok(c) => c,
        Err(e) => {
            log(&format!("ERROR: Cannot read {config}: {e}"));
            std::process::exit(1);
        }
    };

    let mut lines: Vec<String> = content
        .lines()
        .filter(|line| {
            let trimmed = line.trim();
            let is_hook = trimmed.starts_with("PostUp") || trimmed.starts_with("PostDown");
            let is_ours = line.contains("amneziawg-bypass.sh")
                || line.contains(&format!("{exe_str} add"))
                || line.contains(&format!("{exe_str} del"));
            !(is_hook && is_ours)
        })
        .map(ToOwned::to_owned)
        .collect();

    let Some(iface_idx) = lines.iter().position(|l| l.trim() == "[Interface]") else {
        log("ERROR: Could not find [Interface] section in config.");
        std::process::exit(1);
    };

    lines.insert(iface_idx + 1, format!("PostUp = {exe_str} add"));
    lines.insert(iface_idx + 2, format!("PostDown = {exe_str} del"));

    let mut new_content = lines.join("\n");
    new_content.push('\n');
    if let Err(e) = fs::write(config_path, new_content) {
        log(&format!("ERROR: Cannot write {config}: {e}"));
        std::process::exit(1);
    }
    log(&format!("Hooks installed successfully to {config}."));
}

fn cmd_install() {
    println!("Устанавливаю amneziawg через apt (PPA amnezia/ppa)...");
    if let Err(e) = run_inherit(
        "sudo",
        &["add-apt-repository", "ppa:amnezia/ppa"],
    ) {
        eprintln!("{e}");
        std::process::exit(1);
    }
    if let Err(e) = run_inherit("sudo", &["apt", "update"]) {
        eprintln!("{e}");
        std::process::exit(1);
    }
    if let Err(e) = run_inherit(
        "sudo",
        &[
            "apt",
            "install",
            "-y",
            "amneziawg-dkms",
            "amneziawg-tools",
        ],
    ) {
        eprintln!("{e}");
        std::process::exit(1);
    }
    println!("Готово!");
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        usage();
        return;
    };
    match cmd {
        "help" | "-h" | "--help" => usage(),
        "add" => cmd_add(),
        "del" => cmd_del(),
        "clean" => cmd_clean(),
        "test" => cmd_test(),
        "setup" => cmd_setup(&args[1..]),
        "install" | "install-deps" => cmd_install(),
        other => {
            eprintln!("Неизвестная команда: {other}");
            usage();
            std::process::exit(1);
        }
    }
}
