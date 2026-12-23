import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

import quality


class SourcePrivacyIntegrationTest(unittest.TestCase):
    def test_source_privacy_scan_checks_additions_and_destination_paths(self):
        identifier = "ses_" + "A" * 20
        with TemporaryDirectory() as directory:
            root = Path(directory)
            git_local_vars = subprocess.check_output(["git", "rev-parse", "--local-env-vars"],
                                                     text=True).splitlines()
            env = {name: value for name, value in os.environ.items() if name not in git_local_vars}

            def git(*args):
                return subprocess.check_output(["git", *args], cwd=root, env=env)

            def commit():
                git("add", "--all")
                git("-c", "user.name=Test", "-c", "user.email=test@example.org",
                    "-c", "commit.gpgsign=false", "commit", "--quiet", "-m", "Fixture")

            def check_source(target):
                return subprocess.run(
                    [sys.executable, "-B", str(Path(quality.__file__).resolve()), "source"],
                    cwd=root, env={**env, "BASE_SHA": target}, capture_output=True,
                )

            def assert_privacy_failure(target="HEAD^"):
                result = check_source(target)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(b"Potential private identifier", result.stderr)

            git("init", "--quiet")
            artwork = root / "artwork.svg"
            artwork.write_text(f"{identifier}\n{identifier}\n")
            legacy = root / (identifier + ".txt")
            legacy.write_text("text\n")
            commit()

            artwork.write_text(f"{identifier}\n")
            clean = legacy.rename(root / "clean.txt")
            commit()
            base = git("rev-parse", "HEAD").decode().strip()
            result = check_source("HEAD^")
            self.assertEqual(result.returncode, 0, result.stderr)

            # A rename can introduce a matching destination without any added lines.
            clean.rename(legacy)
            commit()
            assert_privacy_failure(base)

            artwork.write_text(f"{identifier}\n++ {identifier}\n")
            commit()
            assert_privacy_failure()

            artwork.write_text(f"{identifier}\n++ {identifier}\n{identifier}\n")
            commit()
            assert_privacy_failure()

            (root / (identifier + ".empty")).touch()
            commit()
            assert_privacy_failure()
