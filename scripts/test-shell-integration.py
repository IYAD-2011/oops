#!/usr/bin/env python3
"""Drives real bash and zsh sessions inside a pseudo terminal and presses the
oops key binding, to prove the generated snippets work (Linux/macOS only).

    python3 scripts/test-shell-integration.py [path/to/oops]
"""
import os, pty, select, shutil, sys, tempfile, time

OOPS = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "target/debug/oops")
failures = []


def check(name, cond, detail=""):
    print(("PASS " if cond else "FAIL ") + name)
    if not cond:
        failures.append(name + (": " + detail if detail else ""))


class Session:
    def __init__(self, argv, env, cwd):
        pid, fd = pty.fork()
        if pid == 0:
            os.chdir(cwd)
            os.execvpe(argv[0], argv, env)
        self.pid, self.fd = pid, fd

    def read(self, quiet=0.6, limit=6.0):
        buf, end = b"", time.time() + limit
        while time.time() < end:
            r, _, _ = select.select([self.fd], [], [], quiet)
            if not r:
                break
            try:
                chunk = os.read(self.fd, 4096)
            except OSError:
                break
            if not chunk:
                break
            buf += chunk
        return buf.decode("utf-8", "replace")

    def send(self, data):
        os.write(self.fd, data.encode())
        return self.read()

    def close(self):
        try:
            os.write(self.fd, b"exit\r")
            time.sleep(0.2)
            os.close(self.fd)
            os.waitpid(self.pid, 0)
        except OSError:
            pass


def make_env(root, shell):
    env = {
        "HOME": os.path.join(root, "home"),
        "OOPS_HOME": os.path.join(root, "oopsdata"),
        "PATH": os.path.dirname(OOPS) + ":/usr/bin:/bin",
        "TERM": "xterm",
        "LANG": "C.UTF-8",
    }
    os.makedirs(env["HOME"], exist_ok=True)
    return env


def start(shell, root, shell_init_args):
    env = make_env(root, shell)
    work = os.path.join(root, "work")
    os.makedirs(work, exist_ok=True)
    init = f'eval "$(oops shell-init {shell} {shell_init_args})"'
    if shell == "bash":
        rc = os.path.join(root, "rc")
        open(rc, "w").write(f"PS1='$ '\n{init}\n")
        s = Session(["bash", "--noprofile", "--rcfile", rc, "-i"], env, work)
    else:
        zdot = os.path.join(root, "zdot")
        os.makedirs(zdot, exist_ok=True)
        open(os.path.join(zdot, ".zshrc"), "w").write(f"PS1='$ '\n{init}\n")
        env["ZDOTDIR"] = zdot
        s = Session(["zsh", "-i"], env, work)
    s.read()
    return s, work


def scenario(shell, label, key_bytes, init_args, partial_comes_back):
    root = tempfile.mkdtemp(prefix=f"oops-pty-{shell}-")
    try:
        s, work = start(shell, root, init_args)
        s.send("echo data > f.txt; oops rm f.txt\r")
        check(f"{shell} [{label}]: oops rm removed the file", not os.path.exists(f"{work}/f.txt"))

        out = s.send("echo partial") + s.send(key_bytes)
        check(f"{shell} [{label}]: key press ran oops and restored the file",
              os.path.exists(f"{work}/f.txt"), out[-300:])
        check(f"{shell} [{label}]: oops printed its result", "restored" in out, out[-300:])
        if not os.path.exists(f"{work}/f.txt"):
            # Later checks would be meaningless (a half-received key sequence swallows
            # the following keys, which can make them pass by accident), so say so.
            print(f"SKIP {shell} [{label}]: follow-up checks, the key press did not work")
            s.close()
            return

        if partial_comes_back == "zle":
            out = s.send("\r")      # zsh re-inserts the half typed line at the next prompt
            check(f"{shell} [{label}]: typed text came back at the next prompt", "partial" in out, out[-300:])
        else:
            out = s.send("\r")   # the line must have been cleared: Enter runs nothing
            check(f"{shell} [{label}]: the typed line was cleared", "partial" not in out, out[-300:])
            out = s.send("\x19") + s.send("\r")   # Ctrl+Y yanks it back from the kill ring
            check(f"{shell} [{label}]: typed text recoverable with Ctrl+Y", "partial" in out, out[-300:])
        s.close()
    finally:
        shutil.rmtree(root, ignore_errors=True)


def list_scenario(shell):
    root = tempfile.mkdtemp(prefix=f"oops-pty-{shell}-")
    try:
        s, work = start(shell, root, "--list-key alt+l")
        s.send("echo x > g.txt; oops rm g.txt\r")
        out = s.send("\x1bl")
        check(f"{shell} [--list-key alt+l]: shows the history", "g.txt" in out and "WHAT" in out, out[-300:])
        check(f"{shell} [--list-key alt+l]: listing does not undo anything", not os.path.exists(f"{work}/g.txt"))
        s.close()
    finally:
        shutil.rmtree(root, ignore_errors=True)


for sh in ["bash", "zsh"]:
    if not shutil.which(sh):
        print(f"SKIP {sh}: not installed")
        continue
    mode = "zle" if sh == "zsh" else "readline"
    scenario(sh, "default alt+z", "\x1bz", "", mode)
    scenario(sh, "--key ctrl+x,ctrl+l", "\x18\x0c", "--key ctrl+x,ctrl+l", mode)
    list_scenario(sh)

print()
print("FAILURES:" if failures else "all shell integration checks passed")
for f in failures:
    print(" -", f)
sys.exit(1 if failures else 0)
