# vpn

AmneziaWG bypass и управление маршрутами в одном Rust-бинарнике (замена
`amneziawg-bypass.sh`, `cleanup-routes.sh`, `test_routes.sh`, `setup.sh`).

> **Статус: не тестировалось в реальном AmneziaWG.** Автор сейчас использует VLESS,
> поэтому проверены только сборка и `vpn test` (DNS-резолв). Команды `setup`, `add`,
> `del`, `clean` и `install` требуют проверки на живой конфигурации AmneziaWG.

## Команды

```bash
vpn help
vpn install                 # Установить amneziawg-dkms/amneziawg-tools через apt (PPA amnezia/ppa)
vpn setup [config]          # Добавить PostUp/PostDown хуки в конфиг AmneziaWG (нужен root)
vpn add                     # Добавить bypass-маршруты и policy rules (нужен root)
vpn del                     # Удалить bypass-маршруты по metric 555 и правила 998-1002 (нужен root)
vpn clean                   # Агрессивно вычистить старые bypass-маршруты/rules (нужен root)
vpn test                    # Показать IPv4-адреса, в которые резолвятся домены bypass
```

По умолчанию конфиг AmneziaWG берётся из `$AMNEZIA_CONFIG` или
`/etc/amnezia/amneziawg/usa1.conf`. Имя интерфейса — из `$WG_IFACE` или имени
файла конфига без `.conf`.

`vpn setup` записывает в `[Interface]`:

```ini
PostUp = /path/to/vpn add
PostDown = /path/to/vpn del
```

## Что перенесено из старых скриптов

- `add` / `del` / `setup` — из `amneziawg-bypass.sh`: статические CIDR, DNS-резолв
  доменов, GitHub Meta API через `curl`, маршруты с metric 555, policy rules
  998–1002, обход для torrent-портов qBittorrent.
- `clean` — из `cleanup-routes.sh`: безопасное удаление известных IP/CIDR и
  доменов, агрессивная чистка «мусорных» IPv4/IPv6 host-маршрутов через основной
  шлюз, снятие policy rules 998–1002.
- `test` — из `test_routes.sh`: DNS-резолв доменов (IPv4).
- `install` — из `setup.sh`: apt PPA `amnezia/ppa`, установка `amneziawg-dkms` и
  `amneziawg-tools`.

Внешние зависимости: `ip`, `curl`; для `vpn setup/add/del/clean` нужен root.
