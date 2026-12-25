#!/usr/bin/env python3
"""Check that app discovery does not start the separately staged Home fixture."""

import os
from pathlib import Path
import shlex
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
HOME_FIXTURE = 'net.mullvad.mullvadvpn.talpid.HomeTunnelInstrumentedTest'


class HomeDiscovery(unittest.TestCase):
    def test_gradle_app_discovery_excludes_home_fixture(self):
        gradle = (ROOT / 'android/app/build.gradle.kts').read_text()
        self.assertRegex(gradle, r'testInstrumentationRunnerArguments\["notClass"\]\s*=\s*'
                                 r'file\("[^"]*/config/staged-instrumented-tests\.txt"\)')
        staged = (ROOT / 'android/config/staged-instrumented-tests.txt').read_text().split()
        self.assertIn(HOME_FIXTURE, staged)

    def test_shell_app_discovery_excludes_home_fixture(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            adb = root / 'adb'
            adb.write_text('''#!/usr/bin/env bash
set -eu
if [[ "$*" == logcat ]]; then
    exec sleep 30
fi
if [[ "$1" == shell && "${2-}" =~ ^[[:space:]]*am[[:space:]]+instrument ]]; then
    printf '%s\n' "$2" > "$ADB_CAPTURE"
    echo 'OK (1 test)'
fi
''')
            adb.chmod(0o700)
            report = root / 'report'
            report.mkdir()
            capture = root / 'arguments'
            subprocess.run(['bash', ROOT / 'android/scripts/run-instrumented-tests.sh',
                            '--test-type', 'app', '--infra-flavor', 'prod', '--billing-flavor', 'oss'],
                           env={**os.environ, 'PATH': f'{root}:{os.environ["PATH"]}',
                                'REPORT_DIR': str(report), 'ADB_CAPTURE': str(capture)},
                           timeout=20, check=True, capture_output=True, text=True)
            args = shlex.split(capture.read_text())
            self.assertIn('notClass', args)
            self.assertIn(HOME_FIXTURE, args[args.index('notClass') + 1].split(','))


if __name__ == '__main__':
    unittest.main()
