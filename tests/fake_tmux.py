"""A tmux stand-in for the controller scripts' tests.

Installed as `tmux` on PATH. State is JSON in $FAKE_TMUX_STATE:
  {"running": bool, "global": {NAME: value or null for removed},
   "sessions": {name: {"env": {}, "windows": []}},
   "captures": {target: [screen, screen, ...]}}
capture-pane pops the target's next screen (the last one repeats). Every call's argv is
appended as one JSON line to $FAKE_TMUX_LOG.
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
        st["sessions"][opt("-s")] = {"env": {}, "windows": [opt("-n")]}
        save()
    elif cmd == "new-window":
        _, s = session(opt("-t"))
        if s is None:
            return 1
        s["windows"].append(opt("-n"))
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
