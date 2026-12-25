"""skills/controller/scripts/tsend.sh against a tmux stand-in (tests/fake_tmux.py)."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
TSEND = ROOT / "skills/controller/scripts/tsend.sh"
IDLE = "╭────╮\n│ >  │\n╰────╯\n  ? for shortcuts\n"
CLAUDE_PERMISSION = ("Bash command\n  rm -rf build\nDo you want to proceed?\n"
                     "❯ 1. Yes\n  2. No, and tell Claude what to do differently\n")
CLAUDE_TRUST = ("Is this a project you created or one you trust?\n  1. Yes, I trust this folder\n"
                "❯ 2. No, exit\n")
CODEX_APPROVAL = "Would you like to run the following command?\n› 1. Yes, proceed\n  2. No\n"
MENU = "Select a model\n    1. gpt-6.2-sol\n  ❯ 2. gpt-6.1-sol\n"
PASTED = "│ > [Pasted Content 1204 chars] │\n"
RULE = "─" * 40 + "\n"
# A busy Codex 0.179 pane (12-21): its own first message echoed at the top, a queued follow-up,
# and the empty input row showing a placeholder.
CODEX_BUSY = ("› You are the engineer \"codex\" in team concise2 of controller yer. Read …\n"
              "• Ran python3 -B -m unittest discover -s tests -v\n"
              "• Queued follow-up inputs\n  ↳ yer: brief v2 (Amendment 1 at the end of BRIEF.md)\n"
              "    shift+← edit last queued message\n" + RULE + "› Ask Codex to do anything\n" + RULE +
              "  GPT-6.1-Sol high · /x/codex\n  ← for agents · ? for shortcuts\n")
CODEX_WORKING = ("› first task\n• Working (12s • esc to interrupt)\n" + RULE +
                 "› Summarize recent commits\n" + RULE)
CODEX_IDLE = "› first task\n• Done.\n" + RULE + "› Ask Codex to do anything\n" + RULE
# Idle, though the transcript mentions every busy marker (codex review of 83e720d).
CODEX_IDLE_TALKY = ("› how do I stop it?\n• You can use esc to interrupt a running command.\n"
                    "• Working (3s • esc to interrupt) is the status row; Queued follow-up inputs\n"
                    "  ↳ appear above the composer.\n• Done.\n" + RULE + "› Ask Codex to do anything\n"
                    + RULE + "  GPT-6.1-Sol high · /x/codex\n")
CODEX_SPINNER = "› task\n◦ Working (40s • esc to interrupt)\n\n" + RULE + "› Use /skills to list\n" + RULE
# A busy Claude Code pane: a message queued above an empty `❯ ` row.
CLAUDE_BUSY = ("> earlier request\n⏺ Working\n✢ Scampering… (4m 32s · ↓ 24.1k tokens)\n"
               "❯ queued: please also check X\n" + RULE + "❯ \n" + RULE +
               "  ⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt\n")
# Claude Code 12-22: the empty row is `❯` + U+00A0, and the sent brief is echoed above it.
CLAUDE_BUSY_NBSP = ("❯ You are a worker agent in container akao_pr47.\n● Reading\n" + RULE + "❯\u00a0\n" + RULE +
                    "  ⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt\n")
# Claude Code 12-25: with a message already queued, the empty row shows a hint instead.
CLAUDE_QUEUED_HINT = ("❯ ctl 08:38: thanks, queue done.\n  ⎿  Queued · ctrl+x ctrl+s to send now\n"
                      "✶ Percolating… (14s · ↓ 1.1k tokens)\n" + RULE +
                      "❯\u00a0Press up to edit queued messages\n" + RULE +
                      "  ⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt\n")


class TsendTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(subprocess.run, ["rm", "-rf", str(self.tmp)])
        bin_dir = self.tmp / "bin"
        bin_dir.mkdir()
        tmux = bin_dir / "tmux"
        tmux.write_text(f"#!/bin/sh\nexec {sys.executable} -I {ROOT / 'tests/fake_tmux.py'} \"$@\"\n")
        tmux.chmod(0o755)
        self.state = self.tmp / "tmux.json"
        self.log = self.tmp / "tmux.log"
        self.env = {
            "PATH": f"{bin_dir}:{os.environ['PATH']}", "HOME": str(self.tmp),
            "FAKE_TMUX_STATE": str(self.state), "FAKE_TMUX_LOG": str(self.log),
            "TSEND_PAUSE": "0", "TSEND_WAIT": "0",
        }

    def screens(self, *screens):
        self.state.write_text(json.dumps({"running": True, "global": {}, "sessions": {},
                                          "captures": {":w1": list(screens)}}))

    def tsend(self, *args, code=0):
        p = subprocess.run(["bash", str(TSEND), *map(str, args)], capture_output=True, text=True,
                           env=self.env)
        self.assertEqual(p.returncode, code, p.stdout + p.stderr)
        return p

    def sends(self):
        calls = [json.loads(line) for line in self.log.read_text().splitlines()]
        return [c[1:] for c in calls if c[0] == "send-keys"]

    def test_text_is_typed_literally_then_submitted_separately(self):
        self.screens(IDLE, IDLE + "⏺ Working on it\n")
        p = self.tsend(":w1", "Run 'ls'; then report $HOME")
        self.assertEqual(self.sends(), [["-t", ":w1", "-l", "--", "Run 'ls'; then report $HOME"],
                                        ["-t", ":w1", "C-m"]])
        self.assertIn("Working on it", p.stdout)
        self.assertIn("sent to :w1", p.stdout)

    def test_a_file_is_sent_whole_without_its_trailing_newline(self):
        msg = self.tmp / "msg_1.txt"
        msg.write_text("Task 0003: read BRIEF.md.\nReply with the brief version.\n\n")
        self.screens(IDLE)
        self.tsend(":w1", "-f", msg)
        self.assertEqual(self.sends()[0][-1], "Task 0003: read BRIEF.md.\nReply with the brief version.")

    def test_pending_prompts_and_unsent_pastes_get_no_keys(self):
        for screen in (CLAUDE_PERMISSION, CLAUDE_TRUST, CODEX_APPROVAL, MENU, IDLE + PASTED):
            self.log.unlink(missing_ok=True)
            self.screens(screen)
            p = self.tsend(":w1", "hello", code=3)
            self.assertIn("nothing sent", p.stderr)
            self.assertEqual(self.sends(), [], screen)

    def test_a_remaining_paste_gets_one_more_submit(self):
        self.screens(IDLE, IDLE + PASTED, IDLE + "⏺ Reading BRIEF.md\n")
        p = self.tsend(":w1", "long message")
        self.assertEqual([s[-1] for s in self.sends()], ["long message", "C-m", "C-m"])
        self.assertIn("Reading BRIEF.md", p.stdout)

    def test_a_prompt_after_the_first_submit_stops_without_another_key(self):
        self.screens(IDLE, IDLE + PASTED + CODEX_APPROVAL)
        p = self.tsend(":w1", "long message", code=5)
        self.assertIn("may be in", p.stderr)
        self.assertEqual([s[-1] for s in self.sends()], ["long message", "C-m"])

    def test_a_draft_in_the_input_row_gets_no_keys_but_placeholders_do(self):
        for screen in ("╭────╮\n│ > existing unsent draft │\n╰────╯\n", "> half-typed\n",
                       "› codex draft\n"):
            self.log.unlink(missing_ok=True)
            self.screens(screen)
            p = self.tsend(":w1", "hello", code=3)
            self.assertIn("draft", p.stderr)
            self.assertEqual(self.sends(), [], screen)
        for screen in ('│ > Try "refactor <filepath>" │\n', "› Ask Codex to do anything\n",
                       "› Explain this codebase\n", IDLE, "> \n"):
            self.log.unlink(missing_ok=True)
            self.screens(screen)
            self.tsend(":w1", "hello")

    def test_echoed_and_queued_messages_above_the_input_row_are_not_drafts(self):
        for screen, key in ((CODEX_BUSY, "Tab"), (CODEX_WORKING, "Tab"), (CODEX_SPINNER, "Tab"),
                            (CODEX_IDLE, "C-m"), (CODEX_IDLE_TALKY, "C-m"), (CLAUDE_BUSY, "C-m"),
                            (CLAUDE_BUSY_NBSP, "C-m"), (CLAUDE_QUEUED_HINT, "C-m")):
            self.log.unlink(missing_ok=True)
            self.screens(screen)
            p = self.tsend(":w1", "brief v2")
            self.assertEqual([s[-1] for s in self.sends()], ["brief v2", key], screen)
            self.assertEqual("(queued" in p.stdout, key == "Tab")
        # A real draft in the bottom row is still refused, busy or not.
        for screen in (CODEX_BUSY.replace("› Ask Codex to do anything", "› half typed"),
                       CLAUDE_BUSY.replace("❯ \n", "❯ half typed\n"),
                       CLAUDE_BUSY_NBSP.replace("❯\u00a0\n", "❯\u00a0half typed\n")):
            self.log.unlink(missing_ok=True)
            self.screens(screen)
            self.assertIn("draft", self.tsend(":w1", "hello", code=3).stderr)
            self.assertEqual(self.sends(), [])

    def test_a_busy_codex_paste_is_retried_with_tab(self):
        self.screens(CODEX_BUSY, CODEX_BUSY.replace("› Ask Codex to do anything",
                                                    "› [Pasted Content 1204 chars]"), CODEX_BUSY)
        self.tsend(":w1", "long message")
        self.assertEqual([s[-1] for s in self.sends()], ["long message", "Tab", "Tab"])

    def test_a_paste_still_unsent_after_the_retry_fails(self):
        self.screens(IDLE, IDLE + PASTED)
        p = self.tsend(":w1", "long message", code=4)
        self.assertIn("still unsent", p.stderr)
        self.assertEqual([s[-1] for s in self.sends()], ["long message", "C-m", "C-m"])

    def test_bad_usage_and_missing_panes_send_nothing(self):
        self.screens(IDLE)
        self.tsend(":w1", "   ", code=2)
        self.tsend(":w1", "two", "words", code=2)
        self.tsend(":w1", "-f", self.tmp / "missing.txt", code=2)
        self.tsend(":nope", "hello", code=1)
        self.assertFalse(self.log.exists() and self.sends())


if __name__ == "__main__":
    unittest.main()
