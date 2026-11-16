#!/usr/bin/env python3
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

BASE_DIR = Path(__file__).resolve().parent
CONFIGS_DIR = BASE_DIR / "configs"
SNIPPETS_SRC = CONFIGS_DIR / "obsidian" / "snippets"

def get_vault_path() -> Path:
    if len(sys.argv) > 1 and sys.argv[1].strip():
        return Path(sys.argv[1]).expanduser().resolve()
    
    env_path = os.getenv("MO_BASE_PATH")
    if env_path and Path(env_path).exists():
        return Path(env_path).expanduser().resolve()

    obsidian_config_json = Path.home() / ".config" / "obsidian" / "obsidian.json"
    if obsidian_config_json.exists():
        try:
            with open(obsidian_config_json, "r", encoding="utf-8") as f:
                data = json.load(f)
                vaults = data.get("vaults", {})
                for v in vaults.values():
                    p = Path(v.get("path", "")).expanduser()
                    if p.exists() and "MagnumOpus" in p.name:
                        return p.resolve()
                if vaults:
                    first_vault = next(iter(vaults.values()))
                    p = Path(first_vault.get("path", "")).expanduser()
                    if p.exists():
                        return p.resolve()
        except Exception as e:
            print(f"⚠️  Ошибка чтения obsidian.json: {e}")

    default_path = Path.home() / "Documents" / "MagnumOpus"
    return default_path.resolve()

def setup_git_config(vault_path: Path) -> None:
    git_dir = vault_path / ".git"
    if git_dir.exists():
        print("  -> Настройка Git: отключение GPG-подписи в хранилище...")
        subprocess.run(["git", "-C", str(vault_path), "config", "commit.gpgsign", "false"], check=False)
        print("     ✅ commit.gpgsign = false установлен")
    else:
        print("  ⚠️  Папка .git не найдена в хранилище, пропускаем настройку локального Git")

def setup_css_snippets(vault_path: Path) -> None:
    print("  -> Настройка CSS сниппетов...")
    obsidian_dir = vault_path / ".obsidian"
    obsidian_dir.mkdir(parents=True, exist_ok=True)

    snippets_dest = obsidian_dir / "snippets"
    if snippets_dest.is_symlink():
        snippets_dest.unlink()
    elif snippets_dest.is_dir():
        shutil.rmtree(snippets_dest)

    try:
        snippets_dest.symlink_to(SNIPPETS_SRC.resolve(), target_is_directory=True)
        print(f"     ✅ Сниппеты залинкованы из {SNIPPETS_SRC}")
    except OSError:
        shutil.copytree(SNIPPETS_SRC, snippets_dest, dirs_exist_ok=True)
        print(f"     ✅ Сниппеты скопированы из {SNIPPETS_SRC}")

    snippet_names = [f.stem for f in SNIPPETS_SRC.glob("*.css")]
    app_json_path = obsidian_dir / "app.json"
    app_data = {}
    if app_json_path.exists():
        try:
            with open(app_json_path, "r", encoding="utf-8") as f:
                app_data = json.load(f)
        except Exception:
            app_data = {}

    current_snippets = set(app_data.get("enabledCssSnippets", []))
    current_snippets.update(snippet_names)
    app_data["enabledCssSnippets"] = sorted(list(current_snippets))

    with open(app_json_path, "w", encoding="utf-8") as f:
        json.dump(app_data, f, indent=2, ensure_ascii=False)
    print(f"     ✅ Включены сниппеты в app.json: {', '.join(sorted(snippet_names))}")

def setup_obsidian_git(vault_path: Path) -> None:
    print("  -> Настройка плагина Obsidian Git...")
    obsidian_dir = vault_path / ".obsidian"
    plugin_dir = obsidian_dir / "plugins" / "obsidian-git"
    plugin_dir.mkdir(parents=True, exist_ok=True)

    data_json_path = plugin_dir / "data.json"
    git_settings = {
        "commitVaultName": False,
        "autoSaveInterval": 10,
        "autoPushInterval": 10,
        "autoPullInterval": 10,
        "autoPullOnBoot": True,
        "disablePush": False,
        "pullBeforePush": True,
        "disablePopups": True,
        "listChangedFilesInStatusBar": True,
        "updateSubmodules": False,
        "syncMethod": "merge",
        "customMessageOnAutoBackup": False,
        "autoBackupAfterFileChange": False,
        "treeStructure": False,
        "differentIntervalCommitAndPush": False,
        "changedFilesInStatusBar": True,
        "showBranchStatusBar": True,
        "showStatusBar": True,
        "commitMessage": "vault backup: {{date}}",
        "submoduleSyncMethod": "merge"
    }

    if data_json_path.exists():
        try:
            with open(data_json_path, "r", encoding="utf-8") as f:
                existing = json.load(f)
            existing.update(git_settings)
            git_settings = existing
        except Exception:
            pass

    with open(data_json_path, "w", encoding="utf-8") as f:
        json.dump(git_settings, f, indent=2, ensure_ascii=False)
    print("     ✅ Сгенерирован конфиг data.json (автосохранение каждые 10 мин, тихий режим, автопулл)")

    cp_json_path = obsidian_dir / "community-plugins.json"
    plugins = []
    if cp_json_path.exists():
        try:
            with open(cp_json_path, "r", encoding="utf-8") as f:
                plugins = json.load(f)
        except Exception:
            plugins = []
    if "obsidian-git" not in plugins:
        plugins.append("obsidian-git")
    with open(cp_json_path, "w", encoding="utf-8") as f:
        json.dump(plugins, f, indent=2, ensure_ascii=False)
    print("     ✅ Плагин 'obsidian-git' активирован в community-plugins.json")

def setup_scripts(vault_path: Path) -> None:
    print("  -> Настройка пользовательских скриптов...")
    scripts_dest = vault_path / "Resources" / "Scripts"
    scripts_dest.mkdir(parents=True, exist_ok=True)

    mo_scripts_dir = BASE_DIR / "mo-scripts"
    for script_name in ["create-game-project.js", "create-project.js"]:
        src = mo_scripts_dir / script_name
        dest = scripts_dest / script_name
        if src.exists():
            if dest.exists() or dest.is_symlink():
                dest.unlink()
            try:
                dest.hardlink_to(src)
                print(f"     ✅ Скрипт {script_name} привязан (hardlink)")
            except (OSError, AttributeError):
                shutil.copy2(src, dest)
                print(f"     ✅ Скрипт {script_name} скопирован")

def main():
    vault_path = get_vault_path()
    print(f"🚀 Настройка Obsidian для хранилища: {vault_path}")
    if not vault_path.exists():
        print(f"❌ Ошибка: директория хранилища '{vault_path}' не существует!")
        sys.exit(1)

    setup_git_config(vault_path)
    setup_css_snippets(vault_path)
    setup_obsidian_git(vault_path)
    setup_scripts(vault_path)
    print("\n🎉 Все настройки Obsidian и плагина Git успешно применены!")

if __name__ == "__main__":
    main()
