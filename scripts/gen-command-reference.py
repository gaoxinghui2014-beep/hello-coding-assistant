#!/usr/bin/env python3
"""gen-command-reference.py — render the localized slash-command quick reference.

`coding-assistant docs-manifest` is the source of truth: the CLI prints every listed
built-in command with its name, aliases, usage, English description, the
MessageId key of that description and the group that registers it. This script
joins each entry with a locale pack and writes one Markdown table per command
group, so the table cannot drift from the command registry or the translations.

    python scripts/gen-command-reference.py                  # regenerate
    python scripts/gen-command-reference.py --check          # fail on drift
    python scripts/gen-command-reference.py --locale zh-Hant --output <file>
    python scripts/gen-command-reference.py --manifest dump.json --output -

`--check` re-renders from the same inputs and compares the result with the
committed file. A command, alias, usage line or translation that changed
without a regeneration is reported as drift.
"""

import argparse
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LOCALES_DIR = ROOT / "crates" / "localization" / "locales"
DOCS_DIR = ROOT / "docs" / "update-20261223"
GROUP_ORDER = ["core", "session", "config", "debug", "project", "skills", "memory", "plugins", "utility"]
REQUIRED_FIELDS = ("name", "aliases", "usage", "description", "description_key", "discovery", "group")

TEXT = {
    "zh-Hans": {
        "title": "Coding Assistant 命令速查表",
        "columns": ["命令", "别名", "用法", "说明", "级别"],
        "levels": {"primary": "常用", "advanced": "进阶"},
        "groups": {
            "core": "核心",
            "session": "会话",
            "config": "配置",
            "debug": "调试",
            "project": "项目",
            "skills": "技能",
            "memory": "记忆",
            "plugins": "插件",
            "utility": "工具",
        },
        "summary": "共 {count} 条命令（常用 {primary} / 进阶 {advanced}）。",
        "untranslated": "（暂无译文）",
    },
    "zh-Hant": {
        "title": "Coding Assistant 指令速查表",
        "columns": ["指令", "別名", "用法", "說明", "等級"],
        "levels": {"primary": "常用", "advanced": "進階"},
        "groups": {
            "core": "核心",
            "session": "工作階段",
            "config": "設定",
            "debug": "偵錯",
            "project": "專案",
            "skills": "技能",
            "memory": "記憶",
            "plugins": "外掛",
            "utility": "工具",
        },
        "summary": "共 {count} 條指令（常用 {primary} / 進階 {advanced}）。",
        "untranslated": "（暫無譯文）",
    },
}
FALLBACK = {
    "title": "Coding Assistant command reference",
    "columns": ["Command", "Aliases", "Usage", "Description", "Level"],
    "levels": {"primary": "primary", "advanced": "advanced"},
    "groups": {},
    "summary": "{count} commands ({primary} primary / {advanced} advanced).",
    "untranslated": "(untranslated)",
}


def load_manifest(args):
    if args.manifest:
        return json.loads(Path(args.manifest).read_text(encoding="utf-8"))
    binary = Path(args.binary) if args.binary else find_binary()
    if binary is None:
        raise SystemExit("coding-assistant binary not found; build it or pass --binary/--manifest")
    result = subprocess.run(
        [str(binary), "docs-manifest"], capture_output=True, text=True, encoding="utf-8", check=False
    )
    if result.returncode != 0:
        raise SystemExit("`%s docs-manifest` failed with exit code %d" % (binary, result.returncode))
    return json.loads(result.stdout)


def find_binary():
    for profile in ("release", "debug"):
        for name in ("coding-assistant.exe", "coding-assistant"):
            candidate = ROOT / "target" / profile / name
            if candidate.is_file():
                return candidate
    return None


def cell(text):
    return str(text).replace("|", "\\|").replace("\n", " ")


def render(manifest, locale):
    text = TEXT.get(locale, FALLBACK)
    pack = json.loads((LOCALES_DIR / ("%s.json" % locale)).read_text(encoding="utf-8"))
    commands = manifest["slash_commands"]
    for command in commands:
        missing = [field for field in REQUIRED_FIELDS if field not in command]
        if missing:
            raise SystemExit(
                "docs-manifest entry %r lacks %s; rebuild coding-assistant from the current source"
                % (command.get("name"), ", ".join(missing))
            )

    group_order = [group for group in GROUP_ORDER if any(c["group"] == group for c in commands)]
    group_order += sorted({c["group"] for c in commands if c["group"] and c["group"] not in GROUP_ORDER})
    without_group = [c["name"] for c in commands if not c["group"]]
    if without_group:
        raise SystemExit("commands without a group: %s" % ", ".join(without_group))

    primary = sum(1 for c in commands if c["discovery"] == "primary")
    advanced = len(commands) - primary
    lines = [
        "# %s（%s）" % (text["title"], locale),
        "",
        "> 本文件由 `scripts/gen-command-reference.py` 从 `coding-assistant docs-manifest` 和 "
        "`crates/localization/locales/%s.json` 自动生成，请勿手工修改。" % locale,
        "> 重新生成：`python scripts/gen-command-reference.py`；漂移检查：`python scripts/gen-command-reference.py --check`。",
        "> 数据源：命令注册表（含拼音别名）与语言包，共 %d 条命令。" % len(commands),
        "",
        text["summary"].format(count=len(commands), primary=primary, advanced=advanced),
        "",
    ]
    untranslated = []
    for group in group_order:
        members = sorted((c for c in commands if c["group"] == group), key=lambda c: c["name"])
        label = text["groups"].get(group, group)
        lines.append("## %s（%s，%d 条）" % (label, group, len(members)))
        lines.append("")
        lines.append("| %s |" % " | ".join(text["columns"]))
        lines.append("| %s |" % " | ".join("---" for _ in text["columns"]))
        for command in members:
            translated = pack.get(command["description_key"])
            if translated is None:
                untranslated.append(command["name"])
                translated = "%s%s" % (command["description"], text["untranslated"])
            aliases = " ".join("`/%s`" % alias for alias in command["aliases"])
            lines.append(
                "| `/%s` | %s | `%s` | %s | %s |"
                % (
                    command["name"],
                    aliases,
                    cell(command["usage"]),
                    cell(translated),
                    text["levels"].get(command["discovery"], command["discovery"]),
                )
            )
        lines.append("")
    return "\n".join(lines).rstrip("\n") + "\n", untranslated


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--binary", help="coding-assistant binary to run `docs-manifest` on")
    parser.add_argument("--manifest", help="read a saved `coding-assistant docs-manifest` JSON instead of running the binary")
    parser.add_argument("--locale", default="zh-Hans")
    parser.add_argument("--output", help="output file, `-` for stdout")
    parser.add_argument("--check", action="store_true", help="compare with the output file and exit 1 on drift")
    args = parser.parse_args()

    output = Path(args.output) if args.output else DOCS_DIR / ("command-reference.%s.md" % args.locale)
    rendered, untranslated = render(load_manifest(args), args.locale)
    if untranslated:
        print("warning: %d command(s) without a %s translation: %s" % (len(untranslated), args.locale, ", ".join(untranslated)), file=sys.stderr)

    if str(output) == "-":
        sys.stdout.write(rendered)
        return 0
    if args.check:
        if not output.is_file():
            print("drift: %s does not exist; run gen-command-reference.py" % output)
            return 1
        current = output.read_text(encoding="utf-8").replace("\r\n", "\n")
        if current != rendered:
            print("drift: %s is out of date; run `python scripts/gen-command-reference.py`" % output)
            return 1
        print("up to date: %s" % output)
        return 0
    output.parent.mkdir(parents=True, exist_ok=True)
    with open(output, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(rendered)
    print("wrote %s" % output)
    return 0


if __name__ == "__main__":
    sys.exit(main())
