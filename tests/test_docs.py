"""Documentation checks: links, anchors, the AGENTS.md symlink and preload budgets.

Hermetic and stdlib-only; run with the other layer-1 Python tests:
    python3 -B -m unittest discover -s tests -v
"""
from pathlib import Path
import re
import subprocess
from urllib.parse import unquote
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]

# Preload = CLAUDE.md + the role's SKILL.md, which every agent of that role reads first.
# Bytes: the 12-21 sizes + ~5% (the user's grant), so growth is a deliberate edit of this line.
# Baseline 70bd67c was 56,314 / 40,659 / 25,859; the first target was <= 0.8x.
# 12-29: +650 B for the user's memory and honesty rules in CLAUDE.md.
PRELOAD_BUDGET = {"controller": 44_950, "worker": 27_400, "engineer": 19_800, "granter": 19_800}

FENCE = re.compile(r"^ {0,3}(`{3,}|~{3,})(.*)$")
INLINE_CODE = re.compile(r"(`+)(.+?)\1")
TEXT = r"!?\[((?:[^\]\[]|\[[^\]]*\])*)\]"
# [text](target), [text](<target with spaces>), optional "title"
LINK = re.compile(TEXT + r"\(\s*(?:<([^>]*)>|([^)\s]+))(?:\s+\"[^\"]*\")?\s*\)")
# A bare destination cannot wrap to the next line; unlike a wrapped label it will not render.
SPLIT_TARGET = re.compile(TEXT + r"\([ \t]*((?:[^\s()<>\"']+\n[ \t]*)+[^\s()<>\"']+)[ \t]*\)")
# [text][label], [text][] and the definitions `[label]: target`
REF_USE = re.compile(TEXT + r"\[([^\]]*)\]")
REF_DEF = re.compile(r"^ {0,3}\[([^\]]+)\]:\s*(?:<([^>]*)>|(\S+))")
HEADING = re.compile(r"^(#{1,6})\s+(.*?)\s*#*\s*$")
HTML_ANCHOR = re.compile(r"<a\s+(?:id|name)=\"([^\"]+)\"")
EXTERNAL = re.compile(r"^[a-z][a-z0-9+.-]*:", re.I)  # http:, https:, mailto:, ...


def tracked_markdown():
    out = subprocess.run(["git", "-C", str(ROOT), "ls-files", "*.md"],
                         capture_output=True, text=True, check=True).stdout
    return [ROOT / p for p in out.splitlines() if (ROOT / p).is_file()]


def prose_lines(text):
    """(line number, line) outside fenced code blocks.

    A fence closes only with the same character, at least as long and with nothing after it.
    """
    fence = None
    for n, line in enumerate(text.splitlines(), 1):
        m = FENCE.match(line)
        if fence is None:
            if m:
                fence = m.group(1)
                continue
            yield n, line
        elif m and m.group(1)[0] == fence[0] and len(m.group(1)) >= len(fence) \
                and not m.group(2).strip():
            fence = None


def slug(heading):
    """GitHub's heading anchor: rendered text, lowercased, punctuation dropped, spaces -> '-'."""
    parts = INLINE_CODE.split(heading)  # [prose, ticks, code, ticks, code, ..., prose]
    text = ""
    for i, part in enumerate(parts):
        if i % 3 == 0:  # prose: links render as their text; inline HTML renders as nothing
            part = re.sub(r"<[^>]+>", "", re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", part))
        elif i % 3 == 1:
            continue
        text += part
    text = text.lower()
    text = "".join(c for c in text if c.isalnum() or c in " -_")
    return text.replace(" ", "-")


def anchors(path, cache={}):
    if path not in cache:
        found, seen = set(), {}
        for _, line in prose_lines(path.read_text()):
            found.update(HTML_ANCHOR.findall(line))
            m = HEADING.match(line)
            if m:
                base = slug(m.group(2))
                k = seen.get(base, 0)
                seen[base] = k + 1
                found.add(base if k == 0 else f"{base}-{k}")
        cache[path] = found
    return cache[path]


def norm_label(label):
    return " ".join(label.lower().split())


def links(path):
    """(line, target) for inline links, reference definitions and undefined references.

    An undefined reference `[text][label]` yields target None.
    """
    text = path.read_text()
    lines = list(prose_lines(text))
    # Keep original line numbers and blank out fences/inline code for this cross-line check.
    by_line = dict(lines)
    prose = "\n".join(by_line.get(n, "") for n in range(1, len(text.splitlines()) + 1))
    prose = re.sub(INLINE_CODE.pattern,
                   lambda m: re.sub(r"[^\n]", " ", m.group(0)), prose, flags=re.S)
    for m in SPLIT_TARGET.finditer(prose):
        yield prose.count("\n", 0, m.start()) + 1, m.group(2)
    defs = {}
    for n, line in lines:
        m = REF_DEF.match(line)
        if m:
            defs.setdefault(norm_label(m.group(1)), (n, m.group(2) if m.group(2) is not None
                                                     else m.group(3)))
    for n, line in lines:
        if REF_DEF.match(line):
            continue
        prose = INLINE_CODE.sub("", line)
        for m in LINK.finditer(prose):
            yield n, m.group(2) if m.group(2) is not None else m.group(3)
        for m in REF_USE.finditer(LINK.sub("", prose)):
            label = norm_label(m.group(2) or m.group(1))
            if label not in defs:
                yield n, None
    yield from defs.values()


def rel(path):
    return path.relative_to(ROOT) if path.is_relative_to(ROOT) else path


def broken_links(path):
    for n, target in links(path):
        if target is None:
            yield f"{rel(path)}:{n}: a [text][label] reference has no [label]: definition"
            continue
        if "\n" in target:
            yield f"{rel(path)}:{n}: link destination split across lines: {target!r}"
            continue
        if EXTERNAL.match(target):
            continue
        file_part, _, anchor = target.partition("#")
        file_part, anchor = unquote(file_part), unquote(anchor)
        dest = (path.parent / file_part).resolve() if file_part else path
        where = f"{rel(path)}:{n}: {target}"
        if not dest.exists():
            yield f"{where}: no such file"
        elif anchor and dest.suffix == ".md" and anchor not in anchors(dest):
            yield f"{where}: no heading or <a id> '{anchor}' in {rel(dest)}"


class SlugTests(unittest.TestCase):
    def test_slug_matches_github_for_the_repos_heading_styles(self):
        self.assertEqual(slug("Servers, benchmarks, other revisions, A-B-A, bisect → `oaka`"),
                         "servers-benchmarks-other-revisions-a-b-a-bisect--oaka")
        self.assertEqual(slug("Your record — your artifact root"), "your-record--your-artifact-root")
        self.assertEqual(slug("`akao init <nick> <name> [--image <tag>]`"),
                         "akao-init-nick-name---image-tag")
        self.assertEqual(slug("1. Hermetic: `cargo test` (~30 s, no GPU, no network)"),
                         "1-hermetic-cargo-test-30-s-no-gpu-no-network")
        self.assertEqual(slug("Build & test"), "build--test")

    def test_checker_reports_a_missing_file_and_a_missing_anchor(self):
        with tempfile.TemporaryDirectory() as td:
            doc = Path(td) / "doc.md"
            (Path(td) / "a doc.md").write_text("# Has space\n")
            doc.write_text("# Top\n\n[ok](#top) [gone](#nowhere) [file](missing.md)\n"
                           "```\n[ignored](in-a-fence.md)\n```\n`[ignored](inline.md)`\n")
            problems = list(broken_links(doc))
            self.assertEqual(len(problems), 2, problems)
            self.assertIn("'nowhere'", problems[0])
            self.assertIn("no such file", problems[1])

            doc.write_text(
                "[ok](<a doc.md#has-space>) [ok](a%20doc.md) [bad](<missing doc.md>)\n"
                "[ok][good] [bad][gone] [bad anchor][anchor] [Good][]\n"
                "[undefined][nowhere]\n\n"
                "[good]: a%20doc.md\n[gone]: missing.md\n[anchor]: <a doc.md#nope>\n")
            problems = list(broken_links(doc))
            self.assertEqual(len(problems), 4, problems)
            self.assertIn("missing doc.md: no such file", problems[0])
            self.assertIn("no [label]: definition", problems[1])
            self.assertIn("missing.md: no such file", problems[2])
            self.assertIn("'nope'", problems[3])

    def test_a_longer_fence_holds_shorter_fences_inside(self):
        with tempfile.TemporaryDirectory() as td:
            doc = Path(td) / "doc.md"
            doc.write_text("````markdown\n```\n[example](missing.md)\n```\n````\n"
                           "~~~\n```\n[example](missing.md)\n~~~\n[real](missing.md)\n")
            problems = list(broken_links(doc))
        self.assertEqual(len(problems), 1, problems)
        self.assertIn(":10:", problems[0])

    def test_a_split_destination_is_reported_but_code_and_wrapped_labels_are_ignored(self):
        with tempfile.TemporaryDirectory() as td:
            doc = Path(td) / "doc.md"
            (Path(td) / "a.md").write_text("# Has space\n")
            doc.write_text("# Top\n\n[bad](a.md#has-\nspace)\n"
                           "[wrapped\nlabel](a.md#has-space)\n"
                           "[title](a.md\n\"valid title\")\n"
                           "`[ignored](a.md#has-\nspace)`\n"
                           "```\n[ignored](a.md#has-\nspace)\n```\n")
            problems = list(broken_links(doc))
        self.assertEqual(len(problems), 1, problems)
        self.assertIn(":3: link destination split across lines", problems[0])


class DocTests(unittest.TestCase):
    def test_role_inference_reuses_task_authorization(self):
        instructions = (ROOT / "CLAUDE.md").read_text()
        roles = instructions.split("## The roles", 1)[1].split("## Where you are", 1)[0]
        roles = " ".join(roles.split())
        self.assertNotIn("Otherwise ask the user before doing anything", roles)
        for phrase in ("coordinate agents identifies a controller", "team record directory",
                       "role's defaults", "explicit grants", "within your own scope", "through the tools"):
            self.assertIn(phrase, roles)

    def test_memory_off_by_default_and_failures_reported(self):
        instructions = (ROOT / "CLAUDE.md").read_text()
        rules = instructions.split("## Memory and honesty (every role)", 1)[1].split("\n## ", 1)[0]
        rules = " ".join(rules.split())
        for phrase in ("Persistent memory is off by default", "unless the user explicitly names what to save",
                       "Briefs cannot grant it", "Claim only what a check verified",
                       "Report every failure", "relay subordinates' failures unsoftened",
                       "Never hide or reframe a failure"):
            self.assertIn(phrase, rules)

    def test_remote_access_guidance_uses_effective_configuration(self):
        controller = (ROOT / "skills/controller/SKILL.md").read_text()
        remote = controller.split("- **Remote access and approvals.**", 1)[1].split("\n- **", 1)[0]
        remote = " ".join(remote.split())
        self.assertNotIn("Codex's sandbox has no ssh or Docker transport", controller)
        self.assertNotIn("each escalation passes an automatic reviewer", controller)
        for phrase in ("granted targets", "network access", "approval reviewer", "effective configuration",
                       "In ww52", "helper validation errors", "reviewer denial", "actions the task's grants cover",
                       "Request the user's approval for new helper prefix rules through the tools",
                       "exact helper paths", "12-26 modelos_new_manager"):
            self.assertIn(phrase, remote)

    def test_relative_links_and_anchors_resolve(self):
        problems = [p for f in tracked_markdown() for p in broken_links(f)]
        self.assertEqual(problems, [], "\n" + "\n".join(problems))

    def test_agents_md_is_a_symlink_to_claude_md(self):
        agents = ROOT / "AGENTS.md"
        self.assertTrue(agents.is_symlink(), "AGENTS.md must be a symlink, not a copy")
        self.assertEqual(agents.resolve(), (ROOT / "CLAUDE.md").resolve())

    def test_role_preloads_stay_within_budget(self):
        base = len((ROOT / "CLAUDE.md").read_bytes())
        over = []
        for role, budget in PRELOAD_BUDGET.items():
            size = base + len((ROOT / f"skills/{role}/SKILL.md").read_bytes())
            if size > budget:
                over.append(f"{role}: CLAUDE.md + skills/{role}/SKILL.md = {size} B > {budget} B")
        self.assertEqual(over, [], "\n" + "\n".join(over))


if __name__ == "__main__":
    unittest.main()
