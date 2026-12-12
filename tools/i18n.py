#!/usr/bin/env python3
"""Translation helper for Circuitelier.

  python tools/i18n.py check            # list missing / unused keys per language
  python tools/i18n.py check de         # only German
  python tools/i18n.py template de      # write i18n/de.missing.json with the missing keys
  python tools/i18n.py merge de         # merge i18n/de.missing.json back into i18n/de.json

Keys are the English source strings, exactly as written inside t("...") and tf!("...") in src/.
"""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LANGS = ["tr", "de", "es", "fr", "pt"]
CALL = re.compile(r'(?<![A-Za-z0-9_])(?:t|tf!)\(\s*"((?:[^"\\]|\\.)*)"', re.S)
PLACEHOLDER = re.compile(r"(?<!\{)\{([A-Za-z_][A-Za-z0-9_]*)(?::[^}]*)?\}")


def unescape(s: str) -> str:
    out, i = [], 0
    while i < len(s):
        c = s[i]
        if c == "\\" and i + 1 < len(s):
            n = s[i + 1]
            if n == "\n":  # line continuation: skip the newline and leading spaces
                i += 2
                while i < len(s) and s[i] in " \t":
                    i += 1
                continue
            mapping = {"n": "\n", "t": "\t", "r": "\r", "\\": "\\", '"': '"', "'": "'", "0": "\0"}
            if n in mapping:
                out.append(mapping[n])
                i += 2
                continue
            if n == "u" and s[i + 2:i + 3] == "{":
                end = s.index("}", i)
                out.append(chr(int(s[i + 3:end], 16)))
                i = end + 1
                continue
        out.append(c)
        i += 1
    return "".join(out)


LITERAL = re.compile(r'"((?:[^"\\]|\\.)*)"', re.S)


def all_literals() -> set:
    """Every string literal in src/: texts translated at run time with t(variable) count as used."""
    out = set()
    for f in (ROOT / "src").rglob("*.rs"):
        for m in LITERAL.finditer(f.read_text(encoding="utf-8")):
            out.add(unescape(m.group(1)))
    return out


def source_keys() -> dict:
    keys = {}
    for f in sorted((ROOT / "src").rglob("*.rs")):
        if f.name == "i18n.rs":
            continue
        text = f.read_text(encoding="utf-8")
        for m in CALL.finditer(text):
            k = unescape(m.group(1))
            line = text.count("\n", 0, m.start()) + 1
            keys.setdefault(k, f"{f.relative_to(ROOT).as_posix()}:{line}")
    return keys


def load(lang: str) -> dict:
    p = ROOT / "i18n" / f"{lang}.json"
    return json.loads(p.read_text(encoding="utf-8")) if p.exists() else {}


def save(lang: str, data: dict, suffix: str = "") -> Path:
    p = ROOT / "i18n" / f"{lang}{suffix}.json"
    p.write_text(json.dumps(dict(sorted(data.items(), key=lambda kv: kv[0].lower())), ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return p


def placeholders(s: str) -> set:
    return set(PLACEHOLDER.findall(s))


def check(langs) -> int:
    keys = source_keys()
    bad = 0
    print(f"{len(keys)} translatable strings in src/")
    for lang in langs:
        table = {k: v for k, v in load(lang).items() if not k.startswith("_")}
        missing = [k for k in keys if not table.get(k)]
        lits = all_literals()
        unused = [k for k in table if k not in keys and k not in lits]
        wrong = [k for k, v in table.items() if k in keys and v and placeholders(k) != placeholders(v)]
        print(f"\n[{lang}] {len(keys) - len(missing)}/{len(keys)} translated, {len(missing)} missing, {len(unused)} unused, {len(wrong)} placeholder mismatches")
        for k in missing[:15]:
            print(f"  missing  {keys[k]}  {k!r}")
        if len(missing) > 15:
            print(f"  ... {len(missing) - 15} more")
        for k in unused[:10]:
            print(f"  unused   {k!r}")
        for k in wrong:
            print(f"  placeholders differ: {k!r} -> {table[k]!r}")
        bad += len(missing) + len(wrong)
    return 1 if bad else 0


def main():
    args = sys.argv[1:] or ["check"]
    cmd, rest = args[0], args[1:]
    if cmd == "check":
        sys.exit(check(rest or LANGS))
    elif cmd == "template":
        keys = source_keys()
        for lang in rest or LANGS:
            table = load(lang)
            miss = {k: "" for k in keys if not table.get(k)}
            print(save(lang, miss, ".missing"), len(miss), "keys")
    elif cmd == "merge":
        for lang in rest or LANGS:
            p = ROOT / "i18n" / f"{lang}.missing.json"
            add = {k: v for k, v in json.loads(p.read_text(encoding="utf-8")).items() if v}
            table = load(lang)
            table.update(add)
            save(lang, table)
            print(f"{lang}: merged {len(add)} entries")
    else:
        print(__doc__)


if __name__ == "__main__":
    main()
