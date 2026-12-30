"""utils/launch_agent.sh against stand-in launchers, akao and curl in a scratch HOME."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib
import unittest

ROOT = Path(__file__).resolve().parents[1]
LAUNCH = ROOT / "utils/launch_agent.sh"
KEY = "sk-test-0123456789abcdef"
ENV_SEEN = ["AKAO_CONTROLLER", "AKAO_REPO_ROOT", "CLAUDE_CODE_DISABLE_AUTO_MEMORY", "ANTHROPIC_MODEL",
            "CLAUDE_CODE_SESSION_ID", "GROK_MODEL", "GEMINI_NEON_MODEL"]
SID = "01a2c4c7-e6b5-7c03-a999-97a8f14981de"


class LaunchAgentTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(subprocess.run, ["rm", "-rf", str(self.tmp)])
        self.bin = self.tmp / ".local/bin"
        self.bin.mkdir(parents=True)
        self.out = self.tmp / "started.json"
        record = (f"#!{sys.executable} -I\nimport json, os, sys\n"
                  f"json.dump({{'argv': sys.argv[1:], 'cwd': os.getcwd(), 'path': os.environ['PATH'],\n"
                  f"  'env': {{k: os.environ[k] for k in {ENV_SEEN!r} if k in os.environ}}}},\n"
                  f"  open({str(self.out)!r}, 'w'))\n")
        for h in ("claude", "codex", "grok", "gemini-neon"):
            self.script(h, record)
        # akao: the record root follows the name; an all-digit name is refused, as in akao.
        self.script("akao", '#!/bin/bash\ncase ${AKAO_CONTROLLER:-} in\n'
                    '  12) echo "akao: 12 is not a controller name" >&2; exit 1 ;;\n'
                    f'  "") echo "# artifact root {self.tmp}/rec (derived)" ;;\n'
                    f'  *) echo "# artifact root {self.tmp}/rec/$AKAO_CONTROLLER (AKAO_CONTROLLER)" ;;\nesac\n')
        # curl for probe_gateway.sh: the n-th call answers with the n-th line "<code> <served>".
        self.probes = self.tmp / "probes"
        self.calls = self.tmp / "calls"
        # A served name starting with "msg:" comes as a message, without a model.
        self.script("curl", '#!/bin/bash\nwhile [ $# -gt 0 ]; do [ "$1" = -o ] && out=$2; shift; done\n'
                    f'echo x >>{self.calls}\nread -r code served < <(sed -n "$(wc -l <{self.calls})p" {self.probes})\n'
                    'k=model; case $served in msg:*) k=message; served=${served#msg:} ;; esac\n'
                    'printf \'{"%s":"%s"}\' "$k" "$served" >"$out"; printf %s "$code"\n')
        self.answer(*["200 a-gpt-6.2-sol"] * 12)
        codex = self.tmp / ".codex"
        codex.mkdir()
        for p, provider in (("gpt61sol", "gpt61sol_gateway"), ("gpt62sol", "gpt62sol_gateway"),
                            ("o3", "amd_gateway"), ("claude", "babel_gateway"), ("gemini", "babel_gateway")):
            (codex / f"{p}.config.toml").write_text(f'model_provider = "{provider}"\n')
        self.ledger = self.tmp / "ledger"
        self.ledger.mkdir()
        self.env = {"PATH": "/usr/local/bin:/usr/bin:/bin", "HOME": str(self.tmp), "AMD_LLM_API_KEY": KEY,
                    "AKAO_LEDGER_CLONE": str(self.ledger)}

    def script(self, name, text):
        (self.bin / name).write_text(text)
        (self.bin / name).chmod(0o755)

    def answer(self, *lines):
        self.probes.write_text("".join(f"{line}\n" for line in lines))

    def run_it(self, *args, ok=True, env=None):
        self.out.unlink(missing_ok=True)
        self.calls.unlink(missing_ok=True)
        p = subprocess.run(["bash", str(LAUNCH), *args], capture_output=True, text=True,
                           env={**self.env, **(env or {})})
        self.assertEqual(p.returncode == 0, ok, p.stdout + p.stderr)
        self.assertNotIn(KEY, p.stdout + p.stderr)
        return p

    def started(self, *args, env=None):
        self.run_it(*args, env=env)
        return json.loads(self.out.read_text())

    def profile(self, *args):
        argv = self.started(*args)["argv"]
        return argv[argv.index("--profile") + 1]

    # role

    def test_a_named_controller_gets_its_name_root_message_and_path(self):
        for harness in ("claude", "codex", "grok", "gemini-neon"):
            with self.subTest(harness):
                s = self.started(harness, "ann")
                self.assertEqual(s["env"]["AKAO_CONTROLLER"], "ann")
                self.assertEqual(s["env"]["AKAO_REPO_ROOT"], str(ROOT))
                self.assertEqual(s["cwd"], str(ROOT))
                self.assertTrue(s["path"].startswith(f"{self.bin}:"))
                self.assertTrue((self.tmp / "rec/ann").is_dir())
                self.assertIn("You are controller ann.", s["argv"][-1])
                self.assertIn(f"{self.tmp}/rec/ann", s["argv"][-1])

    def test_the_name_may_come_from_the_environment_or_be_absent(self):
        self.assertIn("controller bob.", self.started("claude", env={"AKAO_CONTROLLER": "bob"})["argv"][-1])
        s = self.started("claude")
        self.assertNotIn("AKAO_CONTROLLER", s["env"])
        self.assertIn("You are the controller.", s["argv"][-1])

    def test_no_role_starts_a_plain_agent(self):
        s = self.started("--no-role", "claude", env={"AKAO_CONTROLLER": "bob"})
        self.assertNotIn("AKAO_CONTROLLER", s["env"])
        self.assertEqual(s["argv"], ["--permission-mode", "auto"])
        self.assertFalse((self.tmp / "rec").exists())

    # codex

    def test_codex_uses_62_only_while_twelve_probes_name_one_deployment(self):
        self.assertEqual(self.profile("codex", "ann"), "gpt62sol")
        self.assertEqual(self.calls.read_text().count("x"), 12)
        a = "200 a-gpt-6.2-sol"
        for lines in ([a] * 11 + ["200 b-gpt-6.2-sol"], [a, "404 none"], ["000 "], ["200 "] * 12,
                      ["200 msg:gpt-6.2-sol"] * 12, ["200 a-gpt-6.1-sol"] * 12):
            with self.subTest(lines):
                self.answer(*lines)
                self.assertEqual(self.profile("codex", "ann"), "gpt61sol")

    def test_a_named_profile_skips_the_probe_and_must_exist(self):
        self.assertEqual(self.profile("--model", "gpt61sol", "codex", "ann"), "gpt61sol")
        self.assertFalse(self.calls.exists())
        self.assertIn("no Codex profile", self.run_it("--model", "nope", "codex", "ann", ok=False).stderr)

    def test_setup_writes_an_astra_profile_with_its_matching_gateway(self):
        p = subprocess.run(["bash", "-c",
                            'source "$1"; setup_codex_model_catalog() { :; }; setup_codex_config',
                            "bash", str(ROOT / "utils/agent.sh")],
                           capture_output=True, text=True, env=self.env)
        self.assertEqual(p.returncode, 0, p.stdout + p.stderr)
        codex = self.tmp / ".codex"
        cfg = tomllib.loads((codex / "config.toml").read_text())
        profile = tomllib.loads((codex / "gpt63astra.config.toml").read_text())
        self.assertEqual(profile["model"], "gpt-6.3-astra")
        provider = cfg["model_providers"][profile["model_provider"]]
        self.assertEqual(provider["base_url"], f'https://llm-api.amd.com/openai/{profile["model"]}')
        self.assertEqual(provider["wire_api"], "responses")
        self.assertEqual(provider["query_params"], {"api-version": "2025-04-01-preview"})
        self.assertEqual(provider["env_http_headers"], {"Ocp-Apim-Subscription-Key": "AMD_LLM_API_KEY"})
        self.assertEqual(cfg["model"], "gpt-6.1-sol")
        self.assertEqual(self.profile("--model", "gpt-6.3-astra", "codex", "ann"), "gpt63astra")
        self.assertEqual(self.profile("--model", "gpt63astra", "codex", "ann"), "gpt63astra")
        self.assertFalse(self.calls.exists())
        self.saved(profile["model_provider"])
        self.assertEqual(self.profile("--resume", SID, "codex", "ann"), "gpt63astra")
        self.assertEqual(self.profile("--resume", SID, "--model", "gpt-6.3-astra", "codex", "ann"), "gpt63astra")
        self.assertFalse(self.calls.exists())

    def test_codex_flags_and_writable_roots(self):
        argv = self.started("codex", "ann")["argv"]
        for flag in ("allow_login_shell=false", "--no-daemon", "--approve-for-me"):
            self.assertIn(flag, argv)
        self.assertEqual(argv[argv.index("--disable") + 1], "memories")
        self.assertIn(f'sandbox_workspace_write.writable_roots=["{self.tmp}/rec/ann", "{self.ledger}"]', argv)
        # Stated either way: a saved network_access = true must not decide.
        net = "sandbox_workspace_write.network_access="
        self.assertEqual([a for a in argv if a.startswith(net)], [net + "false"])
        argv = self.started("--network", "codex", "ann")["argv"]
        self.assertEqual([a for a in argv if a.startswith(net)], [net + "true"])

    def saved(self, provider):
        day = self.tmp / ".codex/sessions/2026/12/30"
        day.mkdir(parents=True, exist_ok=True)
        (day / f"rollout-2026-12-30T02-29-26-{SID}.jsonl").write_text(
            json.dumps({"type": "session_meta", "payload": {"model_provider": provider}}) + "\n")

    def test_codex_resume_takes_the_profile_with_the_conversations_provider(self):
        self.saved("amd_gateway")
        self.assertEqual(self.profile("--resume", SID, "codex", "ann"), "o3")
        self.saved("gpt62sol_gateway")
        self.assertEqual(self.profile("--resume", SID, "--model", "gpt62sol", "codex", "ann"), "gpt62sol")
        p = self.run_it("--resume", SID, "--model", "gpt61sol", "codex", "ann", ok=False)
        self.assertIn("used gpt62sol_gateway", p.stderr)
        self.saved("babel_gateway")  # two profiles share it
        self.assertIn("name its profile", self.run_it("--resume", SID, "codex", "ann", ok=False).stderr)
        self.assertEqual(self.profile("--resume", SID, "--model", "gemini", "codex", "ann"), "gemini")
        self.saved(None)
        self.run_it("--resume", SID, "codex", "ann", ok=False)
        self.assertFalse(self.out.exists())

    def test_an_unrelated_broken_profile_does_not_block_a_resume(self):
        self.saved("gpt62sol_gateway")
        broken = self.tmp / ".codex/unused.config.toml"
        broken.write_text("model_provider = [\n")
        self.assertEqual(self.profile("--resume", SID, "--model", "gpt62sol", "codex", "ann"), "gpt62sol")
        self.assertEqual(self.profile("--resume", SID, "codex", "ann"), "gpt62sol")
        p = self.run_it("--resume", SID, "--model", "unused", "codex", "ann", ok=False)
        self.assertIn("cannot read", p.stderr)

    def test_codex_resume_command(self):
        self.saved("gpt62sol_gateway")
        self.answer("200 a-gpt-6.2-sol", "200 b-gpt-6.2-sol")  # a fresh launch would take 6.1
        argv = self.started("--resume", SID, "codex", "ann")["argv"]
        self.assertEqual(argv[0], "resume")
        self.assertEqual(argv[argv.index("--profile") + 1], "gpt62sol")
        self.assertEqual(argv[-1], SID)  # no opening message
        self.assertNotIn("--add-dir", argv)  # `codex resume` refuses it
        self.assertFalse(self.calls.exists())
        self.assertIn("no Codex conversation", self.run_it("--resume", "none", "codex", "ann", ok=False).stderr)

    # claude and the proxies

    def test_claude_takes_the_saved_model_unless_one_is_named(self):
        (self.tmp / ".claude").mkdir()
        (self.tmp / ".claude/settings.json").write_text('{"model": "saved"}')
        argv = self.started("claude", "ann")["argv"]
        self.assertEqual(argv[argv.index("--model") + 1], "saved")
        argv = self.started("--model", "named", "claude", "ann")["argv"]
        self.assertEqual(argv[argv.index("--model") + 1], "named")
        s = self.started("claude", "ann", env={"ANTHROPIC_MODEL": "mine"})
        self.assertNotIn("--model", s["argv"])
        self.assertEqual(s["env"]["ANTHROPIC_MODEL"], "mine")
        self.assertNotIn("--model", self.started("grok", "ann")["argv"])

    def test_claude_code_has_memory_off_and_the_message_is_not_a_directory(self):
        s = self.started("claude", "ann")
        self.assertEqual(s["env"]["CLAUDE_CODE_DISABLE_AUTO_MEMORY"], "1")
        self.assertEqual(s["argv"][:4], ["--add-dir", f"{self.tmp}/rec/ann", "--permission-mode", "auto"])
        self.assertNotIn(str(self.ledger), s["argv"])  # it would ask for trust at every start

    def test_a_parent_claude_session_does_not_leak(self):
        s = self.started("claude", "ann", env={"CLAUDECODE": "1", "CLAUDE_CODE_SESSION_ID": "x",
                                               "ANTHROPIC_MODEL": "parent"})
        self.assertNotIn("CLAUDE_CODE_SESSION_ID", s["env"])
        self.assertNotIn("ANTHROPIC_MODEL", s["env"])

    def test_model_names_reach_the_proxy_launchers(self):
        self.assertEqual(self.started("--model", "grok-4.6", "grok", "ann")["env"]["GROK_MODEL"], "grok-4.6")
        self.assertEqual(self.started("--model", "g", "gemini-neon", "ann")["env"]["GEMINI_NEON_MODEL"], "g")

    # general

    def test_claude_resume_sends_no_message_and_extra_arguments_go_last(self):
        argv = self.started("--resume", "abc", "claude", "ann", "--", "--effort", "max")["argv"]
        self.assertEqual(argv[-4:], ["--resume", "abc", "--effort", "max"])

    def test_dry_run_starts_and_creates_nothing(self):
        p = self.run_it("--dry-run", "claude", "ann")
        self.assertIn("export AKAO_CONTROLLER=ann", p.stdout)
        self.assertFalse(self.out.exists())
        self.assertFalse((self.tmp / "rec").exists())

    def test_dry_run_shows_what_it_removes_from_the_environment(self):
        p = self.run_it("--dry-run", "--no-role", "claude", env={
            "AKAO_CONTROLLER": "bob", "CLAUDECODE": "1", "CLAUDE_CODE_SESSION_ID": "parent-id"})
        unset = [line for line in p.stdout.splitlines() if line.startswith("unset ")][0].split()[1:]
        self.assertEqual(sorted(unset), ["AKAO_CONTROLLER", "CLAUDECODE", "CLAUDE_CODE_SESSION_ID"])
        self.assertNotIn("parent-id", p.stdout)
        self.assertIn(f'export PATH={self.bin}:"$PATH"', p.stdout)

    def test_bad_input_starts_nothing(self):
        for args, env in ((["claude", "12"], {}), (["vim", "ann"], {}), (["claude", "ann", "x"], {}),
                          (["--bogus", "claude"], {}), (["--network", "claude"], {}), (["claude", "--model"], {}),
                          (["--no-role", "claude", "ann"], {}), ([], {}),
                          (["claude", "ann"], {"AMD_LLM_API_KEY": ""}),
                          (["claude", "ann"], {"AMD_LLM_API_KEY": "your-api-key-here"})):
            with self.subTest(args=args, env=env):
                self.run_it(*args, ok=False, env=env)
                self.assertFalse(self.out.exists())


if __name__ == "__main__":
    unittest.main()
