"""Synthetic release contracts. Execute only in the authorized builder VM."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


SCRIPTS = Path(__file__).resolve().parents[1]
APP = "io.github.alexindigo.krtek"
REPO = "atmosphera-dev/krtek"
FAKE_TOOL = r'''#!/usr/bin/env python3
import json
import os
from pathlib import Path
import subprocess
import sys

def main():
    tool, args = Path(sys.argv[0]).name, sys.argv[1:]
    with open(os.environ["CALL_LOG"], "a") as log:
        log.write(json.dumps([tool, *args]) + "\n")
    if tool == "git":
        if args == ["status", "--porcelain"]:
            return 0
        if args[:3] == ["show-ref", "--verify", "--quiet"]:
            return 0 if (Path.cwd().parents[1] / ".git" / args[3]).is_file() else 1
        if args[:2] == ["diff", "--name-only"]:
            if not os.environ.get("VERSION_UNCHANGED"):
                print("dist-assets/android-version-name.txt")
            return 0
        if args[:2] in (["commit", "-S"], ["tag", "-s"]):
            return 0
        root = Path(args[1])
        if args[2:5] != ["rev-parse", "--verify", "--end-of-options"]:
            return 98
        ref = args[5]
        path = root / ".git" / ("HEAD" if ref == "HEAD^{commit}" else ref.removesuffix("^{commit}"))
        if not path.is_file():
            return 1
        print(path.read_text().strip())
    elif tool == "apkanalyzer":
        action = args[1]
        if os.environ.get("ANALYZER_FAIL") == action:
            return 1
        values = {
            "application-id": ("APK_ID", "io.github.alexindigo.krtek"),
            "print": ("APK_XML", '<manifest package="io.github.alexindigo.krtek"/>'),
            "version-name": ("APK_VERSION", "2026.12"),
            "debuggable": ("APK_DEBUGGABLE", "false"),
            "permissions": ("APK_PERMISSIONS", "android.permission.INTERNET"),
        }
        if action not in values:
            return 98
        key, default = values[action]
        print(os.environ.get(key, default))
    elif tool == "apksigner":
        if args[:2] != ["verify", "--verbose"]:
            return 98
        return int(os.environ.get("SIGNATURE_FAIL", "0"))
    elif tool == "direnv":
        if args[:3] != ["exec", ".", "gh"]:
            return 98
        return subprocess.run(args[2:], timeout=5).returncode
    elif tool == "gh":
        if os.environ.get("GH_FAIL"):
            return 1
        if args[:2] == ["release", "create"]:
            apk = Path(args[3])
            notes = Path(args[args.index("--notes-file") + 1])
            Path(os.environ["UPLOAD_RECEIPT"]).write_text(json.dumps({
                "name": apk.name, "apk": apk.read_text(), "notes": notes.read_text(),
                "cwd": str(Path.cwd()),
            }))
        elif args[:2] == ["release", "download"]:
            destination = Path(args[args.index("--dir") + 1])
            name = args[args.index("--pattern") + 1]
            if not os.environ.get("DOWNLOAD_MISSING"):
                (destination / name).write_text("synthetic signed APK")
            if os.environ.get("DOWNLOAD_COLLISION") == "directory":
                (destination.parent / name).mkdir()
            elif os.environ.get("DOWNLOAD_COLLISION") == "file":
                (destination.parent / name).write_text("concurrent writer")
        else:
            return 98
    elif tool == "cargo" and args == ["run", "-q", "--bin", "mullvad-version", "versionCode"]:
        print(os.environ["VERSION_CODE"])
    elif tool == "commit-relay-list":
        return 0
    else:
        return 99  # Tripwire for old network/signing/metadata paths.
    return 0

sys.exit(main())
'''


class ReleaseScriptsTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="krtek-release-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.repo = self.root / "fixture checkout"
        self.scripts = self.repo / "android/scripts"
        shutil.copytree(SCRIPTS / "release", self.scripts / "release")
        for name in ("android-sdk.sh", "apk-manifest.py", "check-changelog.sh", "prepare-release.sh"):
            shutil.copy2(SCRIPTS / name, self.scripts / name)
        self.version_file = self.repo / "dist-assets/android-version-name.txt"
        self.version_file.parent.mkdir()
        self.version_file.write_text("2026.12\n")
        self.notes = self.repo / "android/src/main/play/release-notes/en-US/default.txt"
        self.notes.parent.mkdir(parents=True)
        self.notes.write_text("Krtek release notes.\n")
        # Git calls are recorded against fixture refs. No commits, tags or signing.
        self.tag = self.repo / ".git/refs/tags/android/2026.12"
        self.tag.parent.mkdir(parents=True)
        self.tag.write_text("a" * 40)
        (self.repo / ".git/HEAD").write_text("a" * 40)
        self.bin = self.root / "bin"
        self.bin.mkdir()
        for name in ("git", "apkanalyzer", "apksigner", "gh", "direnv", "curl",
                      "ssh", "rsync", "cargo", "sq", "sqv"):
            tool = self.bin / name
            tool.write_text(FAKE_TOOL)
            tool.chmod(0o755)
        relay_tool = self.repo / "scripts/commit-relay-list"
        relay_tool.parent.mkdir()
        relay_tool.write_text(FAKE_TOOL)
        relay_tool.chmod(0o755)
        self.log = self.root / "calls.jsonl"
        self.receipt = self.root / "upload.json"
        self.scratch = self.root / "scratch"
        self.scratch.mkdir()
        self.apk = self.root / "signed inputs/Krtek-2026.12.apk"
        self.apk.parent.mkdir()
        self.apk.write_text("synthetic signed APK")
        self.env = {key: value for key, value in os.environ.items()
                    if key in ("PATH", "HOME", "LANG")}
        self.env.update(PATH=f"{self.bin}:{os.environ['PATH']}", TMPDIR=str(self.scratch),
                        CALL_LOG=str(self.log), UPLOAD_RECEIPT=str(self.receipt))

    def run_script(self, name, *args):
        self.log.unlink(missing_ok=True)
        return subprocess.run(
            ["bash", str(self.scripts / "release" / name), *map(str, args)],
            cwd=self.root, env=self.env, text=True, capture_output=True, timeout=15,
        )

    def calls(self):
        return [json.loads(line) for line in self.log.read_text().splitlines()] if self.log.exists() else []

    def assert_no_public_call(self, result):
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertFalse(any(call[0] in ("gh", "direnv", "curl", "ssh", "rsync", "cargo", "sq", "sqv")
                             for call in self.calls()), self.calls())
        self.assertEqual(list(self.scratch.iterdir()), [])

    def prepare_release(self, version, code):
        changelog = self.repo / "android/CHANGELOG.md"
        changelog.write_text(f"## [android/{version}] - 2026-12-18\n")
        self.env["VERSION_CODE"] = code
        self.log.unlink(missing_ok=True)
        return subprocess.run(
            ["bash", str(self.scripts / "prepare-release.sh"), version],
            cwd=self.root, env=self.env, text=True, capture_output=True, timeout=15,
        )

    def test_prepare_release_uses_the_same_tag_as_the_release_scripts(self):
        for version, code, tag in (
            ("0.1.1-beta1", "10151", "v0.1.1-beta1"),
            ("2026.13", "26139000", "android/2026.13"),
        ):
            with self.subTest(version=version):
                result = self.prepare_release(version, code)
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertIn(["git", "tag", "-s", tag, "-m", tag], self.calls())
                self.assertIn(["commit-relay-list", version], self.calls())
                self.assertIn(f"git push origin {tag}", result.stdout)
                self.assertEqual(self.version_file.read_text(), f"{version}\n")
                self.assertEqual(self.version_file.with_name("android-version-code.txt").read_text(),
                                 f"{code}\n")

    def test_prepare_release_can_tag_an_already_pinned_release(self):
        self.version_file.write_text("0.1.0\n")
        self.version_file.with_name("android-version-code.txt").write_text("10090\n")
        relays = self.version_file.parent / "relays/relays.json"
        relays.parent.mkdir()
        relays.write_text('{"snapshot": "pinned"}\n')
        self.env["VERSION_UNCHANGED"] = "1"

        result = self.prepare_release("0.1.0", "10090")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn(["git", "tag", "-s", "v0.1.0", "-m", "v0.1.0"], self.calls())
        self.assertFalse(any(call[:2] == ["git", "commit"] or call[0] == "commit-relay-list"
                             for call in self.calls()), self.calls())
        self.assertEqual(relays.read_text(), '{"snapshot": "pinned"}\n')

    def test_prepare_release_rejects_an_existing_tag_before_changes(self):
        (self.tag.parent.parent / "v0.1.0").write_text("a" * 40)
        result = self.prepare_release("0.1.0", "10090")
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertIn("Tag v0.1.0 already exists", result.stderr)
        self.assertEqual(self.version_file.read_text(), "2026.12\n")
        self.assertEqual(self.calls(), [
            ["git", "status", "--porcelain"],
            ["git", "show-ref", "--verify", "--quiet", "refs/tags/v0.1.0"],
        ])

    def test_draft_exact_asset_and_validated_tag_from_arbitrary_working_directory(self):
        result = self.run_script("github-release", self.apk)
        self.assertEqual(result.returncode, 0, result.stderr)
        calls = self.calls()
        self.assertEqual([call[-1] for call in calls if call[0] == "git"],
                         ["refs/tags/android/2026.12^{commit}", "HEAD^{commit}"])
        command = next(call for call in calls if call[0] == "gh")
        self.assertEqual(command[:4], ["gh", "release", "create", "android/2026.12"])
        self.assertEqual(command[5:9], ["--repo", REPO, "--verify-tag", "--draft"])
        self.assertIn("--notes-file", command)
        self.assertNotIn("--latest", command)
        self.assertNotIn("--prerelease", command)
        signature_index = next(i for i, call in enumerate(calls) if call[0] == "apksigner")
        self.assertLess(signature_index, calls.index(command))
        self.assertEqual(calls[signature_index][-1], command[4])
        self.assertFalse(any(c[0] in ("curl", "ssh", "rsync", "cargo", "sq", "sqv") for c in calls))
        self.assertEqual(json.loads(self.receipt.read_text()), {
            "name": self.apk.name, "apk": self.apk.read_text(),
            "notes": self.notes.read_text(), "cwd": str(self.repo),
        })
        self.assertEqual(list(self.scratch.iterdir()), [])

    def test_thin_wrapper_custom_notes_and_repo_scoped_direnv(self):
        # Synthetic marker only, not the real repository's .envrc.
        (self.repo / ".envrc").write_text("not shell code: must never be read by release script")
        notes = self.root / "custom notes.md"
        notes.write_text("Explicit notes\n")
        result = self.run_script("release", self.apk, notes)
        self.assertEqual(result.returncode, 0, result.stderr)
        gh = next(call for call in self.calls() if call[0] == "gh")
        self.assertIn(["direnv", "exec", ".", *gh], self.calls())
        self.assertEqual(json.loads(self.receipt.read_text())["notes"], notes.read_text())

    def test_alpha_and_beta_remain_prereleases(self):
        for version in ("2026.12-alpha1", "2026.12-beta2"):
            with self.subTest(version=version):
                self.version_file.write_text(version)
                self.tag.with_name(version).write_text("a" * 40)
                apk = self.apk.with_name(f"Krtek-{version}.apk")
                apk.write_text("synthetic signed APK")
                self.env["APK_VERSION"] = version
                result = self.run_script("github-release", apk)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertIn("--prerelease", next(c for c in self.calls() if c[0] == "gh"))

    def test_semver_drafts_use_v_tags_and_plain_apk_basenames(self):
        for version, prerelease in (("0.1.0", False), ("0.1.0-alpha1", True), ("0.1.0-beta1", True)):
            with self.subTest(version=version):
                tag_name = f"v{version}"
                self.version_file.write_text(version)
                self.tag.with_name(version).write_text("b" * 40)
                (self.tag.parent.parent / tag_name).write_text("a" * 40)
                apk = self.apk.with_name(f"Krtek-{version}.apk")
                apk.write_text("synthetic signed APK")
                self.env["APK_VERSION"] = version

                result = self.run_script("github-release", apk)
                self.assertEqual(result.returncode, 0, result.stderr)
                calls = self.calls()
                self.assertEqual([call[-1] for call in calls if call[0] == "git"],
                                 [f"refs/tags/{tag_name}^{{commit}}", "HEAD^{commit}"])
                command = next(call for call in calls if call[0] == "gh")
                self.assertEqual(command[:4], ["gh", "release", "create", tag_name])
                self.assertEqual(command[command.index("--title") + 1], tag_name)
                self.assertEqual(command.count("--prerelease"), int(prerelease))
                self.assertEqual(json.loads(self.receipt.read_text())["name"], apk.name)

    def test_semver_guard_rejects_missing_or_mismatched_v_tag(self):
        self.version_file.write_text("0.1.0")
        self.tag.with_name("0.1.0").write_text("a" * 40)
        self.assert_no_public_call(self.run_script("verify-version-is-release"))

        semver_tag = self.tag.parent.parent / "v0.1.0"
        semver_tag.write_text("b" * 40)
        self.assert_no_public_call(self.run_script("verify-version-is-release"))
        semver_tag.write_text("a" * 40)
        result = self.run_script("verify-version-is-release")
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_missing_or_wrong_tag_refused_before_publication(self):
        self.tag.unlink()
        self.assert_no_public_call(self.run_script("github-release", self.apk))
        self.tag.write_text("b" * 40)
        self.assert_no_public_call(self.run_script("github-release", self.apk))

    def test_version_guard_uses_same_existing_tag_contract(self):
        result = self.run_script("verify-version-is-release")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.tag.unlink()
        self.assert_no_public_call(self.run_script("verify-version-is-release"))

    def test_invalid_versions_and_artifact_names_refused(self):
        for version in (
            "2026.12-dev-abc", "2026.0", "2026.01", "2026.12-beta0",
            "0.1.0-dev-abcdef", "01.0.0", "0.01.0", "0.1.00", "0.1.0-rc1",
            "0.1.0-alpha0", "0.1.0-beta01", "0.1.0+metadata", "v0.1.0",
            "../escape", "2026.12\n2026.13", "", "--help",
        ):
            with self.subTest(version=version):
                self.version_file.write_text(version)
                self.assert_no_public_call(self.run_script("github-release", self.apk))
                self.assertEqual(self.calls(), [])
        self.version_file.write_text("2026.12")
        for name in ("MullvadVPN-2026.12.apk", "Krtek-2026.12.play.apk",
                     "Krtek-2026.12.stagemole.apk", "Krtek-2026.12.debug.apk"):
            with self.subTest(name=name):
                apk = self.apk.with_name(name)
                apk.write_text("fixture")
                self.assert_no_public_call(self.run_script("github-release", apk))

    def test_bad_apk_metadata_or_signature_refused_before_publication(self):
        for key, value in (("APK_ID", "net.mullvad.mullvadvpn"),
                           ("APK_ID", APP + ".stagemole"),
                           ("APK_XML", "bad XML"), ("APK_XML", '<manifest package="other"/>'),
                           ("APK_VERSION", "2026.11"), ("APK_DEBUGGABLE", "true"),
                           ("APK_PERMISSIONS", "com.android.vending.BILLING"),
                           ("SIGNATURE_FAIL", "1")):
            with self.subTest(key=key, value=value):
                self.env[key] = value
                self.assert_no_public_call(self.run_script("github-release", self.apk))
                del self.env[key]
        for action in ("application-id", "print", "version-name", "debuggable", "permissions"):
            with self.subTest(action=action):
                self.env["ANALYZER_FAIL"] = action
                self.assert_no_public_call(self.run_script("github-release", self.apk))

    def test_missing_inputs_and_bad_arity_refused(self):
        for args in ((), (self.apk, "absent notes"), (self.apk, self.notes, "extra")):
            with self.subTest(args=args):
                self.assert_no_public_call(self.run_script("github-release", *args))
        self.apk.unlink()
        self.assert_no_public_call(self.run_script("github-release", self.apk))

    def test_relative_paths_with_spaces_are_resolved_from_caller(self):
        notes = self.root / "custom notes.md"
        notes.write_text("Release body\n")
        result = self.run_script("github-release", self.apk.relative_to(self.root), notes.name)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(self.receipt.read_text())["notes"], notes.read_text())

    def test_build_tools_sdk_discovery_for_signer_and_path_fallback(self):
        for variable in ("ANDROID_SDK_ROOT", "ANDROID_HOME"):
            with self.subTest(variable=variable):
                sdk = self.root / variable
                signer = sdk / "build-tools/36.0.0/apksigner"
                signer.parent.mkdir(parents=True)
                signer.write_text(FAKE_TOOL)
                signer.chmod(0o755)
                self.env[variable] = str(sdk)
                (self.bin / "apksigner").write_text("#!/bin/sh\nexit 97\n")
                result = self.run_script("github-release", self.apk)
                self.assertEqual(result.returncode, 0, result.stderr)
                del self.env[variable]
        (self.bin / "apksigner").write_text(FAKE_TOOL)
        result = self.run_script("github-release", self.apk)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_missing_signer_reports_prerequisite(self):
        result = subprocess.run(
            ["bash", "-c", 'source "$1/android-sdk.sh"; PATH=/nonexistent; android_sdk_tool apksigner',
             "test", str(self.scripts)], env=self.env, text=True, capture_output=True, timeout=5,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("build-tools", result.stderr)

    def test_download_exact_asset_and_validate_before_installing_file(self):
        destination = self.root / "download destination"
        result = self.run_script("download-release-artifacts", "2026.12", destination)
        self.assertEqual(result.returncode, 0, result.stderr)
        calls = self.calls()
        command = next(c for c in calls if c[0] == "gh")
        self.assertEqual(command[:9], ["gh", "release", "download", "android/2026.12", "--repo",
                                      REPO, "--pattern", self.apk.name, "--dir"])
        self.assertEqual([p.name for p in destination.iterdir()], [self.apk.name])
        self.assertEqual((destination / self.apk.name).read_text(), "synthetic signed APK")
        self.assertLess(calls.index(command), next(i for i, c in enumerate(calls) if c[0] == "apksigner"))

    def test_semver_download_uses_v_tag_with_plain_basename(self):
        for version in ("0.1.0", "0.1.0-beta1"):
            with self.subTest(version=version):
                destination = self.root / f"download {version}"
                self.env["APK_VERSION"] = version
                result = self.run_script("download-release-artifacts", version, destination)
                self.assertEqual(result.returncode, 0, result.stderr)
                name = f"Krtek-{version}.apk"
                command = next(call for call in self.calls() if call[0] == "gh")
                self.assertEqual(command[:9], ["gh", "release", "download", f"v{version}", "--repo",
                                               REPO, "--pattern", name, "--dir"])
                self.assertEqual((destination / name).read_text(), "synthetic signed APK")

    def test_changelog_requires_an_exact_semver_or_legacy_heading(self):
        changelog = self.repo / "android/CHANGELOG.md"
        for version, heading, exit_code in (
            ("0.1.0", "## [v0.1.0]", 0),
            ("0.1.0", "## [android/0.1.0]", 0),
            ("2026.12", "## [android/2026.12]", 0),
            ("0.1.0", "## [v0x1x0]", 1),
            ("0.1.0", "text ## [v0.1.0]", 1),
        ):
            with self.subTest(version=version, heading=heading):
                changelog.write_text(f"{heading} - 2026-12-18\n")
                result = subprocess.run(
                    ["bash", str(self.scripts / "check-changelog.sh"), version],
                    cwd=self.root, env=self.env, text=True, capture_output=True, timeout=5,
                )
                self.assertEqual(result.returncode, exit_code, result.stdout + result.stderr)

    def test_download_never_reuses_or_overwrites_existing_asset(self):
        destination = self.root / "downloads"
        destination.mkdir()
        existing = destination / self.apk.name
        existing.write_text("keep this")
        self.assert_no_public_call(self.run_script("download-release-artifacts", "2026.12", destination))
        self.assertEqual(existing.read_text(), "keep this")

    def test_download_failure_leaves_no_unvalidated_asset_or_temporary_files(self):
        destination = self.root / "downloads"
        for key, value in (("APK_ID", "other"), ("APK_VERSION", "other"),
                           ("SIGNATURE_FAIL", "1"), ("GH_FAIL", "1"), ("DOWNLOAD_MISSING", "1")):
            with self.subTest(key=key):
                self.env[key] = value
                result = self.run_script("download-release-artifacts", "2026.12", destination)
                self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertEqual(list(destination.iterdir()), [])
                del self.env[key]

    def test_download_refuses_invalid_version_before_creating_destination(self):
        destination = self.root / "downloads"
        self.assert_no_public_call(self.run_script("download-release-artifacts", "../bad", destination))
        self.assertFalse(destination.exists())

    def test_download_collision_does_not_overwrite_or_descend_into_existing_directory(self):
        for kind in ("file", "directory"):
            with self.subTest(kind=kind):
                destination = self.root / kind
                self.env["DOWNLOAD_COLLISION"] = kind
                result = self.run_script("download-release-artifacts", "2026.12", destination)
                self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
                existing = destination / self.apk.name
                self.assertEqual(list(destination.iterdir()), [existing])
                if kind == "file":
                    self.assertEqual(existing.read_text(), "concurrent writer")
                else:
                    self.assertEqual(list(existing.iterdir()), [])

    def test_publication_failure_cleans_only_owned_scratch(self):
        self.env["GH_FAIL"] = "1"
        result = self.run_script("github-release", self.apk)
        self.assertNotEqual(result.returncode, 0)
        self.assertTrue(self.apk.is_file())
        self.assertEqual(list(self.scratch.iterdir()), [])

    def test_legacy_metadata_command_fails_without_any_tool_or_file_mutation(self):
        before = sorted(str(p.relative_to(self.root)) for p in self.root.rglob("*"))
        result = self.run_script("publish-metadata-to-api", "metadata", "host", "server")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("unsupported", result.stderr.lower())
        self.assertEqual(self.calls(), [])
        self.assertEqual(before, sorted(str(p.relative_to(self.root)) for p in self.root.rglob("*")))


if __name__ == "__main__":
    unittest.main()
