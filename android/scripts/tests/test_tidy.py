import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


SCRIPTS = Path(__file__).resolve().parents[1]
MIXED_TEXT = """<resources>
    <string name="warning"><b>Attention:</b> The <i>app</i> will <u>close</u>.<br />Next line</string>
    <string name="format">Fichier : &#160;%1$s\\u0020\\n</string>
    <string name="cdata"><![CDATA[Keep this trailing space\x20\x20\x20
and this <b>literal</b>.]]></string>
    <item type="string" name="alias">@string/warning</item>
    <string-array name="labels"><item><b>First:</b> Label</item></string-array>
    <plurals name="days"><item quantity="other"><b>%1$d</b> days</item></plurals>
</resources>
""".encode()


class TidyTest(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.android = Path(temporary.name) / "android"
        scripts = self.android / "scripts"
        scripts.mkdir(parents=True)
        for name in ("tidy.sh", "xml-format-select.py"):
            if (SCRIPTS / name).is_file():
                shutil.copy2(SCRIPTS / name, scripts / name)
        self.script = scripts / "tidy.sh"

    def source(self, relative, content):
        path = self.android / "feature with spaces/src" / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content)
        return path

    def run_tidy(self, *args):
        return self.run_command("format", *args)

    def run_command(self, *args, env=None):
        return subprocess.run(
            ["bash", self.script, *args],
            cwd=self.android,
            capture_output=True,
            text=True,
            timeout=30,
            env=env,
        )

    def test_text_resources_keep_their_bytes_and_drawable_is_formatted(self):
        fixtures = [
            self.source("main/res/values/strings.xml", MIXED_TEXT),
            self.source("main/res/values-fr/strings.xml", MIXED_TEXT),
            self.source("debug/res/values/split_dns.xml", MIXED_TEXT),
            self.source(
                "main/res/values/aliases.xml",
                b'<resources><item type="string" name="alias">@string/warning</item></resources>  \n',
            ),
            self.source(
                "main/res/values/arrays.xml",
                b'<resources><string-array name="labels"><item> Label </item></string-array></resources>  \n',
            ),
            self.source(
                "main/res/values/quantities.xml",
                b'<resources><plurals name="days"><item quantity="other"><b>%1$d</b> days</item></plurals></resources>  \n',
            ),
        ]
        originals = [path.read_bytes() for path in fixtures]
        drawable_xml = b'<shape><solid color="#333333"/></shape>\n'
        drawable = self.source("main/res/drawable/shape.xml", drawable_xml)

        result = self.run_tidy()

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual([path.read_bytes() for path in fixtures], originals)
        self.assertNotEqual(drawable.read_bytes(), drawable_xml)
        self.assertIn(b'\n    <solid color="#333333" />', drawable.read_bytes())

    def test_missing_explicit_path_fails(self):
        result = self.run_tidy(str(self.android / "missing.xml"))

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("missing.xml", result.stderr)

    def test_malformed_values_file_fails_without_rewriting_it(self):
        original = b'<resources><string name="warning">Broken</resources>'
        broken = self.source("main/res/values/split_dns.xml", original)

        result = self.run_tidy()

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("split_dns.xml", result.stderr)
        self.assertEqual(broken.read_bytes(), original)

    def test_check_reports_drawable_drift_without_writing(self):
        original = b'<shape><solid color="#333333"/></shape>\n'
        drawable = self.source("main/res/drawable/shape.xml", original)

        result = self.run_command("formatAndCheckDiff")

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("shape.xml: XML needs formatting", result.stderr)
        self.assertEqual(drawable.read_bytes(), original)

    def test_formatter_errors_and_empty_output_leave_drawable_unchanged(self):
        original = b"<shape/>\n"
        drawable = self.source("main/res/drawable/shape.xml", original)
        fake_tidy = self.android / "tidy"
        fake_tidy.touch(mode=0o755)
        environment = {**os.environ, "PATH": f"{self.android}{os.pathsep}{os.environ['PATH']}"}
        for body, message in (
            ("exit 0", "empty output"),
            ("echo '<shape/>'; echo error >&2; exit 2", "Tidy failed (exit 2): error"),
            ("echo '<shape>'; exit 0", "no element found"),
        ):
            with self.subTest(body=body):
                fake_tidy.write_text(f"#!/bin/sh\n{body}\n")
                result = self.run_command("format", env=environment)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(message, result.stderr)
                self.assertEqual(drawable.read_bytes(), original)


if __name__ == "__main__":
    unittest.main()
