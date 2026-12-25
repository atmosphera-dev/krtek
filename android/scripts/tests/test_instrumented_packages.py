"""Synthetic runner coverage. Execute only in the authorized builder VM."""

import json
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import unittest


SCRIPTS = Path(__file__).resolve().parents[1]
RUNNER = SCRIPTS / "run-instrumented-tests.sh"
APP = "io.github.alexindigo.krtek"
RUNNER_CLASS = "androidx.test.runner.AndroidJUnitRunner"
FAKE_TOOL = r'''#!/usr/bin/env python3
import json
import os
from pathlib import Path
import signal
import sys

def main():
    tool = Path(sys.argv[0]).name
    args = sys.argv[1:]
    with open(os.environ["CALL_LOG"], "a") as log:
        log.write(json.dumps([tool, *args]) + "\n")
    if tool == "apkanalyzer":
        if os.environ.get("ANALYZER_FAIL") == args[1]:
            return 1
        apk = Path(args[2])
        suffix = ".id" if args[1] == "application-id" else ".xml"
        print(Path(str(apk) + suffix).read_text())
    elif tool == "adb":
        if args == ["logcat"]:
            while True:
                signal.pause()
        if args[0] == "shell" and "am instrument" in args[1]:
            print("OK (1 test)")
        hung = Path(os.environ["HUNG_APP"])
        if args[:3] == ["shell", "dumpsys", "window"] and hung.exists():
            print(f"  Window #1 Window{{1a u0 Application Not Responding: {hung.read_text()}}}:")
        if args[:4] == ["shell", "dumpsys", "activity", "processes"]:
            print("  *APP* UID 10001 ProcessRecord{1a 11:com.example.other/u0a1}")
            print("    packageList={com.example.other}")
            print("  *APP* UID 10002 ProcessRecord{2b 22:example.process.shared/u0a2}")
            print("    user #0 uid=10002 gids={50002, 20002}")
            print("    packageList={com.example.contacts, com.example.calls}")
        if args == ["shell", "am", "force-stop", "com.example.calls"]:
            if os.environ.get("HANGS_AGAIN") != "true":
                hung.unlink()
        if args == ["shell", "settings", "get", "global", "hide_error_dialogs"]:
            print(os.environ.get("HIDE_ERROR_DIALOGS", "null"))
    else:
        return 99  # No network tools may be used by these fixtures.
    return 0

sys.exit(main())
'''


def manifest(package, target=None, runner=RUNNER_CLASS):
    instrumentation = (
        f'<instrumentation android:name="{runner}" android:targetPackage="{target}"/>'
        if target is not None else ""
    )
    return (
        '<manifest xmlns:android="http://schemas.android.com/apk/res/android" '
        f'package="{package}">{instrumentation}</manifest>'
    )


class InstrumentedPackagesTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="instrumented-packages-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.bin = self.root / "bin"
        self.bin.mkdir()
        for tool in ("adb", "apkanalyzer", "curl"):
            path = self.bin / tool
            path.write_text(FAKE_TOOL)
            path.chmod(0o755)
        self.log = self.root / "calls.jsonl"
        self.report = self.root / "reports"
        self.report.mkdir()
        self.env = {
            key: value for key, value in os.environ.items()
            if key in ("PATH", "HOME", "TMPDIR", "LANG")
        }
        self.env.update(
            PATH=f"{self.bin}:{os.environ['PATH']}",
            CALL_LOG=str(self.log),
            HUNG_APP=str(self.root / "hung-app"),
            APK_BASE_DIR=str(self.root / "apk inputs"),
            REPORT_DIR=str(self.report),
            AUTO_FETCH_TEST_HELPER_APKS="false",
            ORCHESTRATOR_APK_PATH=str(self.root / "orchestrator.apk"),
            TEST_SERVICES_APK_PATH=str(self.root / "test-services.apk"),
            PARTNER_AUTH="synthetic-partner",
            INVALID_TEST_ACCOUNT_NUMBER="synthetic-invalid",
            IPERF_USERNAME="synthetic-user",
            IPERF_PASSWORD="synthetic-password",
        )

    def fixtures(self, kind="app", infra="prod", billing="oss"):
        base = Path(self.env["APK_BASE_DIR"])
        variant = billing + infra.capitalize()
        app = base / f"app/build/outputs/apk/{variant}/debug/app-{billing}-{infra}-debug.apk"
        if kind == "app":
            test = base / f"app/build/outputs/apk/androidTest/{variant}/debug/app-{billing}-{infra}-debug-androidTest.apk"
        elif kind == "mockapi":
            test = base / f"test/mockapi/build/outputs/apk/{billing}/debug/mockapi-{billing}-debug.apk"
        elif kind == "e2e":
            test = base / f"test/e2e/build/outputs/apk/{variant}/debug/e2e-{billing}-{infra}-debug.apk"
        else:
            test = base / f"test/benchmark/build/outputs/apk/{infra}/debug/benchmark-{infra}-debug.apk"
        app_id = APP + ("" if infra == "prod" else f".{infra}")
        test_id = APP + ".test" if kind == "app" else f"net.mullvad.mullvadvpn.test.{kind}"
        for apk, package, target in ((app, app_id, None), (test, test_id, app_id)):
            apk.parent.mkdir(parents=True, exist_ok=True)
            apk.touch()
            Path(str(apk) + ".id").write_text(package)
            Path(str(apk) + ".xml").write_text(manifest(package, target))
        return app, test, app_id, test_id

    def run_runner(self, kind="app", infra="prod", billing="oss"):
        self.log.unlink(missing_ok=True)
        process = subprocess.Popen(
            ["bash", str(RUNNER), "--test-type", kind, "--infra-flavor", infra,
             "--billing-flavor", billing],
            env=self.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            text=True, start_new_session=True,
        )
        try:
            stdout, stderr = process.communicate(timeout=15)
            return subprocess.CompletedProcess(process.args, process.returncode, stdout, stderr)
        finally:
            # Also reap fake logcat if a broken runner exits early or times out.
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            process.wait(timeout=5)

    def calls(self):
        return [json.loads(line) for line in self.log.read_text().splitlines()] if self.log.exists() else []

    def assert_refused(self, result):
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertFalse(any(call[0] == "adb" for call in self.calls()), self.calls())

    def test_supported_combinations_validate_before_adb_and_use_expected_ids(self):
        combinations = (
            ("app", "prod", "oss"), ("mockapi", "prod", "oss"),
            ("e2e", "prod", "oss"), ("e2e", "stagemole", "play"),
            ("benchmark", "stagemole", "oss"), ("benchmark", "stagemole", "play"),
        )
        for kind, infra, billing in combinations:
            with self.subTest(kind=kind, infra=infra, billing=billing):
                app, test, app_id, test_id = self.fixtures(kind, infra, billing)
                result = self.run_runner(kind, infra, billing)
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                calls = self.calls()
                self.assertEqual(calls[:4], [
                    ["apkanalyzer", "manifest", action, str(apk)]
                    for apk in (app, test) for action in ("application-id", "print")
                ])
                uninstalls = [call[2] for call in calls if call[:2] == ["adb", "uninstall"]]
                self.assertEqual(uninstalls, [app_id, test_id, "androidx.test.services", "androidx.test.orchestrator"] * 2)
                self.assertIn(["adb", "install", "-t", str(app)], calls)
                self.assertIn(["adb", "install", str(test)], calls)
                command = next(call[2] for call in calls if call[:2] == ["adb", "shell"] and "am instrument" in call[2])
                self.assertIn(f"{test_id}/{RUNNER_CLASS}", command)
                self.assertIn("-e runnerBuilder de.mannodermaus.junit5.AndroidJUnit5Builder", command)
                if kind == "app":
                    staged = (SCRIPTS.parent / "config/staged-instrumented-tests.txt").read_text().split()
                    self.assertIn(f"-e notClass {','.join(staged)} ", command)
                else:
                    self.assertIn("-e clearPackageData true", command)
                    self.assertIn("androidx.test.orchestrator/androidx.test.orchestrator.AndroidTestOrchestrator", command)
                if kind in ("e2e", "benchmark"):
                    self.assertIn(f"-e mullvad.test.e2e.{infra}.partnerAuth synthetic-partner", command)
                if kind == "e2e":
                    self.assertIn(f"-e mullvad.test.e2e.{infra}.accountNumber.invalid synthetic-invalid", command)
                    self.assertIn("-e mullvad.test.e2e.config.raas.enable false", command)
                if kind == "benchmark":
                    self.assertIn("-e mullvad.test.benchmark.target.username synthetic-user", command)
                    self.assertIn("-e mullvad.test.benchmark.target.password synthetic-password", command)
                self.assertFalse(any(call[0] == "curl" for call in calls))

    def test_packages_of_a_hung_process_are_stopped_before_the_tests(self):
        self.fixtures()
        Path(self.env["HUNG_APP"]).write_text("example.process.shared")
        result = self.run_runner()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        calls = self.calls()
        stops = [i for i, call in enumerate(calls) if call[:4] == ["adb", "shell", "am", "force-stop"]]
        self.assertEqual([calls[i][4] for i in stops], ["com.example.contacts", "com.example.calls"])
        tests = next(i for i, call in enumerate(calls) if call[:2] == ["adb", "shell"] and "am instrument" in call[2])
        self.assertLess(stops[-1], tests)

    def test_dialog_that_stays_fails_the_run_before_the_tests(self):
        self.fixtures()
        Path(self.env["HUNG_APP"]).write_text("example.process.shared")
        self.env["HANGS_AGAIN"] = "true"
        result = self.run_runner()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("example.process.shared keeps showing", result.stdout)
        self.assertFalse(any("am instrument" in arg for call in self.calls() for arg in call))
        self.assertEqual(self.calls()[-1], ["adb", "shell", "settings", "delete", "global", "hide_error_dialogs"])

    def test_error_dialogs_setting_is_restored(self):
        for previous, restore in (("null", ["delete", "global", "hide_error_dialogs"]),
                                  ("0", ["put", "global", "hide_error_dialogs", "0"])):
            with self.subTest(previous=previous):
                self.fixtures()
                self.env["HIDE_ERROR_DIALOGS"] = previous
                self.assertEqual(self.run_runner().returncode, 0)
                settings = [call[3:] for call in self.calls() if call[:3] == ["adb", "shell", "settings"]]
                self.assertEqual(settings, [
                    ["get", "global", "hide_error_dialogs"],
                    ["put", "global", "hide_error_dialogs", "1"], restore,
                ])

    def test_wrong_application_id_in_either_apk_is_refused(self):
        for index in (0, 1):
            with self.subTest(apk=index):
                apks = self.fixtures()
                Path(str(apks[index]) + ".id").write_text("net.mullvad.mullvadvpn")
                self.assert_refused(self.run_runner())

    def test_bad_manifest_is_refused_before_adb(self):
        for text in (
            "not XML", manifest(APP + ".test"),
            manifest(APP + ".test", "net.mullvad.mullvadvpn"),
            manifest(APP + ".test", APP, "wrong.Runner"),
            manifest("wrong.package", APP),
            '<manifest package="io.github.alexindigo.krtek.test"><instrumentation/></manifest>',
            manifest(APP + ".test", APP).replace(
                '</manifest>', f'<instrumentation android:name="{RUNNER_CLASS}" '
                'android:targetPackage="wrong.package"/></manifest>'
            ),
        ):
            with self.subTest(xml=text):
                _, test, _, _ = self.fixtures()
                Path(str(test) + ".xml").write_text(text)
                self.assert_refused(self.run_runner())

    def test_app_printed_manifest_is_checked(self):
        app, _, _, _ = self.fixtures()
        Path(str(app) + ".xml").write_text(manifest("wrong.package"))
        self.assert_refused(self.run_runner())

    def test_xml_prefix_and_attribute_order_do_not_change_identity(self):
        _, test, _, _ = self.fixtures()
        Path(str(test) + ".xml").write_text(
            f'<manifest package="{APP}.test" '
            'xmlns:a="http://schemas.android.com/apk/res/android">'
            f'<instrumentation a:targetPackage="{APP}" a:name="{RUNNER_CLASS}"/>'
            '</manifest>'
        )
        result = self.run_runner()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_missing_apk_and_analyzer_failure_are_refused(self):
        for index in (0, 1):
            with self.subTest(missing=index):
                apks = self.fixtures()
                apks[index].unlink()
                self.assert_refused(self.run_runner())
        self.fixtures()
        for action in ("application-id", "print"):
            with self.subTest(failure=action):
                self.env["ANALYZER_FAIL"] = action
                self.assert_refused(self.run_runner())

    def test_unsupported_combinations_still_fail_before_adb(self):
        for kind, infra, billing in (
            ("app", "stagemole", "oss"), ("app", "prod", "play"),
            ("mockapi", "prod", "play"), ("e2e", "stagemole", "oss"),
            ("e2e", "prod", "play"), ("benchmark", "prod", "oss"),
            ("e2e", "devmole", "oss"),
        ):
            with self.subTest(kind=kind, infra=infra, billing=billing):
                self.assert_refused(self.run_runner(kind, infra, billing))

    def test_sdk_discovery_uses_configured_root_or_home(self):
        self.fixtures()
        for variable, subdirectory in (
            ("ANDROID_SDK_ROOT", "cmdline-tools/latest/bin"),
            ("ANDROID_HOME", "cmdline-tools/19.0/bin"),
        ):
            with self.subTest(variable=variable):
                sdk = self.root / variable
                tool = sdk / subdirectory / "apkanalyzer"
                tool.parent.mkdir(parents=True)
                tool.write_text(FAKE_TOOL)
                tool.chmod(0o755)
                self.env[variable] = str(sdk)
                # A failing PATH candidate proves the configured SDK takes priority.
                (self.bin / "apkanalyzer").write_text("#!/bin/sh\nexit 97\n")
                result = self.run_runner()
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                del self.env[variable]

    def test_named_mapping_includes_devmole_without_expanding_runner_support(self):
        result = subprocess.run(
            ["bash", "-c", 'source "$1/instrumented-packages.sh"; instrumented_app_package devmole',
             "test", str(SCRIPTS)],
            env=self.env, capture_output=True, text=True, timeout=5,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.strip(), APP + ".devmole")

    def test_missing_sdk_tool_reports_prerequisite(self):
        result = subprocess.run(
            ["bash", "-c", 'source "$1/android-sdk.sh"; PATH=/nonexistent; android_sdk_tool apkanalyzer',
             "test", str(SCRIPTS)],
            env=self.env, capture_output=True, text=True, timeout=5,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Android SDK command-line tools", result.stderr)

    def test_named_mappings_reject_unknown_selections(self):
        for function in ("instrumented_app_package", "instrumented_test_package"):
            with self.subTest(function=function):
                result = subprocess.run(
                    ["bash", "-c", 'source "$1/instrumented-packages.sh"; "$2" unknown',
                     "test", str(SCRIPTS), function],
                    env=self.env, capture_output=True, text=True, timeout=5,
                )
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(result.stdout, "")


if __name__ == "__main__":
    unittest.main()
