#!/usr/bin/env python3
import argparse
import json
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

BASELINE_NAME = ".comment-baseline.json"

C_LIKE = {
    ".cs", ".rs", ".proto", ".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".swift", ".go",
    ".c", ".h", ".cc", ".cpp", ".hpp", ".m", ".mm", ".java", ".kt", ".kts", ".zig",
}
SINGLE_QUOTE_STRINGS = {".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".proto"}
BACKTICK_STRINGS = {".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".go"}
NESTED_BLOCKS = {".rs", ".swift"}
MULTILINE_STRINGS = {".rs"}
HASH = {".py", ".sh", ".bash", ".ps1", ".psm1", ".toml", ".yaml", ".yml", ".rb"}
HASH_NAMES = {".gitignore", ".gitattributes", ".editorconfig", "Dockerfile", "Makefile"}
XML = {
    ".csproj", ".props", ".targets", ".slnx", ".xml", ".xaml", ".resx", ".vcxproj",
    ".manifest", ".plist", ".html", ".appxmanifest",
}
GENERATED_PARTS = {"bin", "obj", "target", "node_modules", ".artifacts", "TestResults"}
GENERATED_SUFFIXES = (".g.cs", ".g.i.cs", ".Designer.cs", ".pb.go")


@dataclass(frozen=True)
class Comment:
    line: int
    text: str
    whole_line: bool


def family(path: Path) -> str | None:
    if path.name in HASH_NAMES:
        return "hash"
    suffix = path.suffix.lower()
    if suffix in C_LIKE:
        return "c"
    if suffix in HASH:
        return "hash"
    if suffix in XML:
        return "xml"
    return None


def scan(path: Path, source: str) -> list[Comment]:
    kind = family(path)
    if kind == "c":
        spans = _scan_c_like(source, path.suffix.lower())
    elif kind == "hash":
        spans = _scan_hash(source, path)
    elif kind == "xml":
        spans = _scan_delimited(source, "<!--", "-->")
    else:
        return []
    return _to_comments(source, spans)


def _to_comments(source: str, spans: list[tuple[int, int]]) -> list[Comment]:
    lines = source.split("\n")
    starts = [0]
    for line in lines[:-1]:
        starts.append(starts[-1] + len(line) + 1)
    comment_chars: dict[int, list[tuple[int, int]]] = {}
    for begin, end in spans:
        line_index = _line_of(starts, begin)
        while begin < end:
            line_end = starts[line_index] + len(lines[line_index])
            piece_end = min(end, line_end)
            comment_chars.setdefault(line_index, []).append((begin, piece_end))
            begin = line_end + 1
            line_index += 1
    result = []
    for line_index in sorted(comment_chars):
        line_start = starts[line_index]
        line = lines[line_index]
        kept = list(line)
        text_parts = []
        for begin, end in comment_chars[line_index]:
            text_parts.append(source[begin:end])
            for offset in range(begin - line_start, end - line_start):
                kept[offset] = " "
        text = " ".join(part.strip() for part in text_parts).strip()
        if not text:
            continue
        result.append(Comment(line_index + 1, text, "".join(kept).strip() == ""))
    return result


def _line_of(starts: list[int], offset: int) -> int:
    low, high = 0, len(starts) - 1
    while low < high:
        middle = (low + high + 1) // 2
        if starts[middle] <= offset:
            low = middle
        else:
            high = middle - 1
    return low


def _scan_delimited(source: str, opener: str, closer: str) -> list[tuple[int, int]]:
    spans = []
    index = source.find(opener)
    while index != -1:
        end = source.find(closer, index + len(opener))
        end = len(source) if end == -1 else end + len(closer)
        spans.append((index, end))
        index = source.find(opener, end)
    return spans


def _scan_c_like(source: str, suffix: str) -> list[tuple[int, int]]:
    spans = []
    length = len(source)
    index = 0
    while index < length:
        char = source[index]
        pair = source[index:index + 2]
        if pair == "//":
            end = source.find("\n", index)
            end = length if end == -1 else end
            spans.append((index, end))
            index = end
        elif pair == "/*":
            end = _block_end(source, index, suffix in NESTED_BLOCKS)
            spans.append((index, end))
            index = end
        elif suffix == ".rs" and _rust_raw_string_start(source, index):
            index = _skip_rust_raw_string(source, index)
        elif suffix == ".cs" and char in "@$" and _cs_string_prefix(source, index):
            index = _skip_cs_prefixed_string(source, index)
        elif char == '"':
            if source.startswith('"""', index):
                index = _skip_raw_triple(source, index)
            else:
                index = _skip_escaped(source, index, '"', suffix in MULTILINE_STRINGS)
        elif char == "'" and suffix in SINGLE_QUOTE_STRINGS:
            index = _skip_escaped(source, index, "'")
        elif char == "'":
            index = _skip_char_literal(source, index)
        elif char == "`" and suffix in BACKTICK_STRINGS:
            index = _skip_escaped(source, index, "`")
        else:
            index += 1
    return spans


def _block_end(source: str, index: int, nested: bool) -> int:
    depth = 0
    length = len(source)
    while index < length:
        pair = source[index:index + 2]
        if pair == "/*":
            depth = depth + 1 if nested or depth == 0 else depth
            index += 2
        elif pair == "*/":
            depth -= 1
            index += 2
            if depth == 0:
                return index
        else:
            index += 1
    return length


def _skip_escaped(source: str, index: int, quote: str, multiline: bool = False) -> int:
    index += 1
    length = len(source)
    while index < length:
        char = source[index]
        if char == "\\":
            index += 2
        elif char == quote:
            return index + 1
        elif char == "\n" and quote != "`" and not multiline:
            return index
        else:
            index += 1
    return length


def _skip_raw_triple(source: str, index: int) -> int:
    run = 0
    while source.startswith('"', index + run):
        run += 1
    closer = '"' * run
    end = source.find(closer, index + run)
    return len(source) if end == -1 else end + run


def _skip_char_literal(source: str, index: int) -> int:
    if source.startswith("\\", index + 1):
        end = source.find("'", index + 2)
        newline = source.find("\n", index)
        if end != -1 and (newline == -1 or end < newline):
            return end + 1
        return index + 1
    if index + 2 < len(source) and source[index + 2] == "'":
        return index + 3
    return index + 1


def _cs_string_prefix(source: str, index: int) -> bool:
    head = source[index:index + 3]
    return head.startswith(('@"', '$"', '$@"', '@$"')) or head.startswith("$$")


def _skip_cs_prefixed_string(source: str, index: int) -> int:
    start = index
    while index < len(source) and source[index] in "@$":
        index += 1
    if not source.startswith('"', index):
        return start + 1
    if source.startswith('"""', index):
        return _skip_raw_triple(source, index)
    if "@" in source[start:index]:
        index += 1
        while index < len(source):
            if source.startswith('""', index):
                index += 2
            elif source[index] == '"':
                return index + 1
            else:
                index += 1
        return len(source)
    return _skip_escaped(source, index, '"')


def _rust_raw_string_start(source: str, index: int) -> bool:
    if index > 0 and (source[index - 1].isalnum() or source[index - 1] == "_"):
        return False
    cursor = index + 1 if source.startswith("b", index) else index
    if not source.startswith("r", cursor):
        return False
    cursor += 1
    while cursor < len(source) and source[cursor] == "#":
        cursor += 1
    return cursor < len(source) and source[cursor] == '"'


def _skip_rust_raw_string(source: str, index: int) -> int:
    cursor = index + 1 if source.startswith("b", index) else index
    cursor += 1
    hashes = 0
    while source[cursor] == "#":
        hashes += 1
        cursor += 1
    closer = '"' + "#" * hashes
    end = source.find(closer, cursor + 1)
    return len(source) if end == -1 else end + len(closer)


def _scan_hash(source: str, path: Path) -> list[tuple[int, int]]:
    spans = []
    length = len(source)
    python = path.suffix.lower() == ".py"
    powershell = path.suffix.lower() in {".ps1", ".psm1"}
    line_start_only = path.name in {".gitignore", ".gitattributes"}
    semicolon = path.name == ".editorconfig"
    index = 0
    if source.startswith("#!"):
        newline = source.find("\n")
        index = length if newline == -1 else newline
    while index < length:
        char = source[index]
        at_line_start = index == 0 or source[index - 1] == "\n"
        if powershell and source.startswith("<#", index):
            end = source.find("#>", index + 2)
            end = length if end == -1 else end + 2
            spans.append((index, end))
            index = end
        elif (char == "#" or (semicolon and char == ";" and at_line_start)) and _hash_starts_comment(
                source, index, python, line_start_only):
            end = source.find("\n", index)
            end = length if end == -1 else end
            spans.append((index, end))
            index = end
        elif line_start_only or semicolon:
            index += 1
        elif python and source.startswith(('"""', "'''"), index):
            end = source.find(source[index:index + 3], index + 3)
            index = length if end == -1 else end + 3
        elif char in "\"'":
            index = _skip_escaped(source, index, char)
        else:
            index += 1
    return spans


def _hash_starts_comment(source: str, index: int, python: bool, line_start_only: bool) -> bool:
    if line_start_only:
        line_begin = source.rfind("\n", 0, index) + 1
        return source[line_begin:index].strip() == ""
    if python or index == 0:
        return True
    return source[index - 1] in " \t\n;"


def repository_files(root: Path) -> list[Path]:
    output = subprocess.run(
        ["git", "ls-files", "--cached", "--others", "--exclude-standard", "-z"],
        cwd=root, check=True, capture_output=True).stdout.decode("utf-8")
    files = []
    for name in output.split("\0"):
        if not name:
            continue
        relative = Path(name)
        if GENERATED_PARTS.intersection(relative.parts) or name.endswith(GENERATED_SUFFIXES):
            continue
        if family(relative) and (root / relative).is_file():
            files.append(relative)
    return sorted(files)


def collect(root: Path) -> dict[str, list[Comment]]:
    found = {}
    for relative in repository_files(root):
        text = (root / relative).read_text(encoding="utf-8", errors="replace")
        comments = scan(relative, text)
        if comments:
            found[relative.as_posix()] = comments
    return found


def load_baseline(root: Path) -> dict[str, int]:
    path = root / BASELINE_NAME
    if not path.exists():
        return {}
    return dict(json.loads(path.read_text(encoding="utf-8"))["files"])


def save_baseline(root: Path, counts: dict[str, int]) -> None:
    document = {"version": 1, "files": {key: counts[key] for key in sorted(counts) if counts[key] > 0}}
    (root / BASELINE_NAME).write_text(json.dumps(document, indent=2) + "\n", encoding="utf-8")


def ratchet(counts: dict[str, int], baseline: dict[str, int]) -> tuple[list[str], list[str]]:
    grown = []
    loose = []
    for path in sorted(set(counts) | set(baseline)):
        actual = counts.get(path, 0)
        allowed = baseline.get(path, 0)
        if actual > allowed:
            grown.append(f"{path}: {actual} comment line(s), baseline allows {allowed}")
        elif actual < allowed:
            loose.append(f"{path}: baseline allows {allowed}, {actual} remain")
    return grown, loose


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description="Ratcheting ban on source comments.")
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parent.parent)
    parser.add_argument("scope", nargs="*", help="limit --list and --stats to these paths under the root")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--list", action="store_true", help="print every comment with its location")
    mode.add_argument("--stats", action="store_true", help="print comment and removable line totals")
    mode.add_argument("--tighten", action="store_true", help="lower baseline counts to what remains")
    mode.add_argument("--adopt", action="store_true",
                      help="record current counts as the baseline; only when first adopting the rule")
    arguments = parser.parse_args(argv)
    root = arguments.root.resolve()
    found = collect(root)
    counts = {path: len(comments) for path, comments in found.items()}
    if arguments.scope and not (arguments.list or arguments.stats):
        parser.error("scope paths only apply to --list and --stats; the ratchet always covers the whole tree")
    if arguments.scope:
        prefixes = [Path(item).as_posix().rstrip("/") for item in arguments.scope]
        found = {path: comments for path, comments in found.items()
                 if any(path == prefix or path.startswith(prefix + "/") for prefix in prefixes)}
        counts = {path: len(comments) for path, comments in found.items()}

    if arguments.list:
        for path, comments in found.items():
            for comment in comments:
                print(f"{path}:{comment.line}: {comment.text}")
        return 0
    if arguments.stats:
        comment_lines = sum(counts.values())
        removable = sum(1 for comments in found.values() for comment in comments if comment.whole_line)
        print(json.dumps({"files": len(found), "comment_lines": comment_lines,
                          "whole_line_comments": removable,
                          "trailing_comments": comment_lines - removable}, indent=2))
        return 0
    if arguments.adopt:
        save_baseline(root, counts)
        print(f"Baseline recorded: {sum(counts.values())} comment line(s) in {len(counts)} file(s).")
        return 0

    baseline = load_baseline(root)
    grown, loose = ratchet(counts, baseline)
    if arguments.tighten:
        if grown:
            print("Cannot tighten while comments exceed the baseline:", *grown, sep="\n  ")
            return 1
        save_baseline(root, {path: min(counts.get(path, 0), allowed) for path, allowed in baseline.items()})
        print(f"Baseline tightened for {len(loose)} file(s).")
        return 0
    if grown:
        print("New comments are banned. Delete them or move decisions into docs/adr:", *grown, sep="\n  ")
    if loose:
        print("Comments were removed. Lock in progress with scripts/comment_lint.py --tighten:", *loose,
              sep="\n  ")
    if grown or loose:
        return 1
    print(f"comment-lint: ok ({sum(counts.values())} baselined comment line(s) remain)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
