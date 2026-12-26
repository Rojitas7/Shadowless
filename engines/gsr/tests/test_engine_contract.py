"""Contract checks that need no audio server, GPU or desktop."""
import os, re, subprocess, unittest
from pathlib import Path

SRC = Path(os.environ["SHADOWLESS_GSR_SRC"]) if os.environ.get("SHADOWLESS_GSR_SRC") else None
HERE = Path(__file__).resolve().parents[1]


@unittest.skipUnless(SRC and SRC.is_dir(), "set SHADOWLESS_GSR_SRC")
class ContractTests(unittest.TestCase):
    def test_documented_environment_inputs_exist_in_source_and_in_the_contract(self):
        contract = (HERE / "ENGINE_CONTRACT.md").read_text()
        text = "\n".join(p.read_text(errors="replace") for p in SRC.rglob("*.c"))
        used = set(re.findall(r'"(SHADOWLESS_[A-Z_]+)"', text))
        self.assertTrue(used, "engine reads no SHADOWLESS_ variable")
        for name in sorted(used):
            self.assertIn(name, contract, f"{name} is read by the engine but not documented")

    def test_info_reports_every_capability_line_the_contract_lists(self):
        text = (SRC / "src/cli/commands.c").read_text()
        contract = (HERE / "ENGINE_CONTRACT.md").read_text()
        for key in re.findall(r'printf\("(shadowless_[a-z_]+)\|', text):
            self.assertIn(key, contract)

    def test_series_does_not_touch_privileged_helper_sources(self):
        for path in ("kms/client/kms_client.c", "kms/server/kms_server.c"):
            upstream = subprocess.run(["git", "-C", str(SRC), "diff", "--quiet", "663efa8d52ec9c4914d521be82f67769a456fdc7", "--", path])
            self.assertEqual(upstream.returncode, 0, f"{path} must stay stock (see deferred/0901)")

    @unittest.skipUnless(os.environ.get("SHADOWLESS_GSR_BIN"), "set SHADOWLESS_GSR_BIN to run --info")
    def test_built_binary_announces_the_contract(self):
        out = subprocess.run([os.environ["SHADOWLESS_GSR_BIN"], "--info"], capture_output=True, text=True, timeout=30).stdout
        self.assertIn("shadowless_engine_contract|1", out)


if __name__ == "__main__":
    unittest.main()
