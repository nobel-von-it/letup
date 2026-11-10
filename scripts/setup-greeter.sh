#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
LETUP_DIR="$(dirname "$SCRIPT_DIR")"
GREETD_SRC="$LETUP_DIR/configs/greetd"
GREETD_DEST="/etc/greetd"

if command -v pacman &>/dev/null; then
    MISSING_PKGS=()
    for pkg in greetd greetd-regreet; do
        if ! pacman -Qi "$pkg" &>/dev/null; then
            MISSING_PKGS+=("$pkg")
        fi
    done

    if [ ${#MISSING_PKGS[@]} -gt 0 ]; then
        sudo pacman -S --needed "${MISSING_PKGS[@]}"
    fi
fi

sudo mkdir -p "$GREETD_DEST" /var/log/regreet /var/lib/regreet

FILES=(
    "$GREETD_SRC/config.toml:$GREETD_DEST/config.toml"
    "$GREETD_SRC/niri.kdl:$GREETD_DEST/niri.kdl"
    "$GREETD_SRC/regreet.toml:$GREETD_DEST/regreet.toml"
    "$GREETD_SRC/regreet.css:$GREETD_DEST/regreet.css"
    "$LETUP_DIR/wallpaper.jpg:$GREETD_DEST/wallpaper.jpg"
)

for item in "${FILES[@]}"; do
    src="${item%%:*}"
    dst="${item##*:}"
    if [ -f "$src" ]; then
        sudo rm -f "$dst"
        sudo cp "$src" "$dst"
    fi
done

if id "greeter" &>/dev/null; then
    sudo usermod -aG video,input greeter
    sudo chown -R greeter:greeter "$GREETD_DEST" /var/log/regreet /var/lib/regreet
    sudo chmod -R 755 "$GREETD_DEST" /var/log/regreet /var/lib/regreet
fi

sudo systemctl enable greetd.service
