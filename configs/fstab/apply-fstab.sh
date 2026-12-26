#!/usr/bin/env bash
set -euo pipefail

if [[ $EUID -ne 0 ]]; then
    echo "apply-fstab.sh должен запускаться через sudo" >&2
    exit 1
fi

ENTRIES_FILE="${1:?Использование: apply-fstab.sh <fstab.entries>}"
FSTAB="/etc/fstab"

if [[ ! -f "$FSTAB" ]]; then
    echo "Файл $FSTAB не найден" >&2
    exit 1
fi

if [[ ! -f "$ENTRIES_FILE" ]]; then
    echo "Файл с записями $ENTRIES_FILE не найден" >&2
    exit 1
fi

tmp="$(mktemp)"
trap 'rm -f "$tmp" "${tmp}.new"' EXIT
cp "$FSTAB" "$tmp"

while IFS= read -r line || [[ -n "$line" ]]; do
    # Пропускаем пустые строки и комментарии
    [[ -z "${line//[[:space:]]/}" || "$line" =~ ^[[:space:]]*# ]] && continue

    mountpoint="$(awk '{print $2}' <<<"$line")"
    [[ -n "$mountpoint" ]] || continue

    if awk -v mp="$mountpoint" '$1 !~ /^#/ && $2 == mp {found=1} END{exit !found}' "$tmp"; then
        # Заменяем существующую запись для этой точки монтирования
        awk -v mp="$mountpoint" -v line="$line" '
            BEGIN { replaced = 0 }
            $1 !~ /^#/ && $2 == mp {
                if (!replaced) {
                    print line
                    replaced = 1
                }
                next
            }
            { print }
        ' "$tmp" > "${tmp}.new"
        mv "${tmp}.new" "$tmp"
    else
        printf '%s\n' "$line" >> "$tmp"
    fi
done < "$ENTRIES_FILE"

if cmp -s "$FSTAB" "$tmp"; then
    echo "fstab уже актуален"
else
    backup="${FSTAB}.bak.$(date +%Y%m%d_%H%M%S)"
    cp "$FSTAB" "$backup"
    install -m 644 "$tmp" "$FSTAB"
    echo "fstab обновлён (backup: $backup)"
fi
