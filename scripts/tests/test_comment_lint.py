import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from comment_lint import ratchet, scan


def texts(name: str, source: str) -> list[str]:
    return [comment.text for comment in scan(Path(name), source)]


class CSharpTests(unittest.TestCase):
    def test_line_and_doc_comments_are_found(self):
        source = "/// <summary>x</summary>\nint a = 1; // trailing\n"
        self.assertEqual(texts("a.cs", source), ["/// <summary>x</summary>", "// trailing"])

    def test_slashes_inside_strings_are_code(self):
        source = 'var a = "diag://x";\nvar b = @"//server/share";\nvar c = $"{a}//";\nvar d = """//raw""";\n'
        self.assertEqual(texts("a.cs", source), [])

    def test_verbatim_string_doubled_quote(self):
        self.assertEqual(texts("a.cs", 'var a = @"say ""//hi""";\n'), [])

    def test_char_literals(self):
        self.assertEqual(texts("a.cs", "var a = '/'; var b = '\\''; // c\n"), ["// c"])

    def test_block_comment_counts_each_line(self):
        found = scan(Path("a.cs"), "int a; /* one\ntwo */ int b;\n")
        self.assertEqual([comment.line for comment in found], [1, 2])
        self.assertEqual([comment.whole_line for comment in found], [False, False])


class RustTests(unittest.TestCase):
    def test_lifetimes_do_not_open_strings(self):
        self.assertEqual(texts("a.rs", "fn f<'a>(x: &'a str) {} // c\n"), ["// c"])

    def test_raw_strings(self):
        self.assertEqual(texts("a.rs", 'let a = r#"// "quoted" "#;\nlet b = br"//";\n'), [])

    def test_strings_may_span_lines(self):
        source = 'const USAGE: &str = "line one\n  see http://127.0.0.1:9222 // not a comment\n";\n'
        self.assertEqual(texts("a.rs", source), [])
        self.assertEqual(texts("a.rs", 'let a = "x\ny"; // real\n'), ["// real"])

    def test_nested_block_comments(self):
        self.assertEqual(len(scan(Path("a.rs"), "/* a /* b */ c */ fn f() {}\n")), 1)


class OtherLanguageTests(unittest.TestCase):
    def test_proto(self):
        self.assertEqual(texts("a.proto", "string a = 1; // x\noption b = '//';\n"), ["// x"])

    def test_xml(self):
        self.assertEqual(texts("a.csproj", "<a>\n<!-- x\ny -->\n</a>\n"), ["<!-- x", "y -->"])

    def test_gitignore_only_line_start(self):
        self.assertEqual(texts(".gitignore", "# header\nfoo#bar\n"), ["# header"])

    def test_shell_hash_needs_word_boundary(self):
        self.assertEqual(texts("a.sh", "#!/bin/sh\necho ${#x} $# 'a # b' # real\n"), ["# real"])

    def test_python(self):
        self.assertEqual(texts("a.py", 'x = "#no"  # yes\ny = """\n# no\n"""\n'), ["# yes"])

    def test_powershell_block(self):
        self.assertEqual(len(scan(Path("a.ps1"), "<# a\nb #>\nWrite-Host 'x'\n")), 2)

    def test_unknown_types_are_ignored(self):
        self.assertEqual(texts("a.md", "<!-- x -->\n"), [])


class RatchetTests(unittest.TestCase):
    def test_growth_fails(self):
        grown, loose = ratchet({"a.cs": 2}, {"a.cs": 1})
        self.assertEqual(len(grown), 1)
        self.assertEqual(loose, [])

    def test_new_file_with_comment_fails(self):
        grown, _ = ratchet({"b.cs": 1}, {})
        self.assertEqual(len(grown), 1)

    def test_removal_requires_tightening(self):
        grown, loose = ratchet({}, {"a.cs": 3})
        self.assertEqual(grown, [])
        self.assertEqual(len(loose), 1)

    def test_equal_passes(self):
        self.assertEqual(ratchet({"a.cs": 3}, {"a.cs": 3}), ([], []))


if __name__ == "__main__":
    unittest.main()
