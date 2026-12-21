"""A tmux stand-in for the controller scripts' tests.

Installed as `tmux` on PATH. State is JSON in $FAKE_TMUX_STATE:
  {"running": bool, "global": {NAME: value or null for removed},
   "sessions": {name: {"env": {}, "windows": [], "ids": {window: "@N"},
                       "panes": {window: "<dead> <pid>" or ["<dead> <pid>", ...]}}},
   "captures": {target: [screen, screen, ...]}}
capture-pane pops the target's next screen (the last one repeats). Every call's argv is
appended as one JSON line to $FAKE_TMUX_LOG. Panes are "<dead> <pid>": a new or respawned
window's pid is $FAKE_TMUX_PANE_PID (a test points it at a process with or without children).
A target is "=session:=window", "=session:" or a window id "@N"; -P prints a new window's id.
"""
import json
import os
import sys


def main(argv):
    path = os.environ["FAKE_TMUX_STATE"]
    with open(path) as f:
        st = json.load(f)
    with open(os.environ["FAKE_TMUX_LOG"], "a") as f:
        f.write(json.dumps(argv) + "\n")

    def save():
        with open(path, "w") as f:
            json.dump(st, f)

    def opt(flag):
        return argv[argv.index(flag) + 1] if flag in argv else None

    def session(target):
        name = target.lstrip("=").split(":")[0]
        return name, st["sessions"].get(name)

    def window(target):
        if target.startswith("@"):
            for s in st["sessions"].values():
                for win, wid in s.get("ids", {}).items():
                    if wid == target and win in s["windows"]:
                        return s, win
            return None, None
        name, s = session(target)
        return s, target.split(":", 1)[1].lstrip("=") if ":" in target else None

    def new_id(s, win):
        st["next_id"] = st.get("next_id", 0) + 1
        s.setdefault("ids", {})[win] = f"@{st['next_id']}"
        if "-P" in argv:
            print(s["ids"][win])

    def run(s, win, command):
        s.setdefault("panes", {})[win] = "0 " + os.environ.get("FAKE_TMUX_PANE_PID", "1")

    cmd = argv[0] if argv else ""
    if cmd != "capture-pane" and cmd != "send-keys" and not st.get("running"):
        if cmd == "new-session":
            st["running"] = True
        else:
            print("no server running on /tmp/tmux-0/default", file=sys.stderr)
            return 1
    if cmd == "list-sessions":
        print("\n".join(st["sessions"]))
    elif cmd == "show-environment":
        name = argv[-1]
        if "-g" in argv:
            env = st["global"]
        else:
            _, s = session(opt("-t"))
            if s is None:
                print("can't find session", file=sys.stderr)
                return 1
            env = s["env"]
        if name not in env:
            print(f"unknown variable: {name}", file=sys.stderr)
            return 1
        print(f"-{name}" if env[name] is None else f"{name}={env[name]}")  # None: removed
    elif cmd == "has-session":
        return 0 if session(opt("-t"))[1] is not None else 1
    elif cmd == "list-windows":
        _, s = session(opt("-t"))
        if s is None:
            return 1
        print("\n".join(s["windows"]))
    elif cmd == "new-session":
        st["sessions"][opt("-s")] = s = {"env": {}, "windows": [opt("-n")]}
        run(s, opt("-n"), argv[-1])
        new_id(s, opt("-n"))
        save()
    elif cmd == "new-window":
        _, s = session(opt("-t"))
        if s is None:
            return 1
        s["windows"].append(opt("-n"))
        run(s, opt("-n"), argv[-1])
        new_id(s, opt("-n"))
        save()
    elif cmd == "list-panes":
        s, win = window(opt("-t"))
        if s is None or win not in s["windows"]:
            print(f"can't find window: {opt('-t')}", file=sys.stderr)
            return 1
        panes = s.get("panes", {}).get(win, "1 0")
        print("\n".join(panes) if isinstance(panes, list) else panes)
    elif cmd == "display-message":
        s, win = window(opt("-t"))
        if s is None or win not in s["windows"]:
            return 1
        name = next(n for n, v in st["sessions"].items() if v is s)
        print(name if "session_name" in argv[-1] else s.get("ids", {}).get(win, "@0"))
    elif cmd == "respawn-window":
        s, win = window(opt("-t"))
        if s is None or win not in s["windows"]:
            print(f"can't find window: {opt('-t')}", file=sys.stderr)
            return 1
        run(s, win, argv[-1])
        save()
    elif cmd == "capture-pane":
        screens = st.get("captures", {}).get(opt("-t"))
        if screens is None:
            print(f"can't find pane: {opt('-t')}", file=sys.stderr)
            return 1
        print(screens[0])
        if len(screens) > 1:
            screens.pop(0)
            save()
    elif cmd == "send-keys":
        if opt("-t") not in st.get("captures", {}):
            print(f"can't find pane: {opt('-t')}", file=sys.stderr)
            return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
