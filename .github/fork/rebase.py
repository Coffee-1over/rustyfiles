"""Fork only: rebase the current branch on a base, resolving the conflicts that need no judgement.

  python .github/fork/rebase.py upstream/main

Resolved here: locale JSON files (three-way per id: each side's own change is kept), crates/rf-app/src/i18n_en.rs when every
conflicting line is a plain ("tr", "en") entry and no tr key gets two different texts, and .github/workflows/release.yml
(upstream's file with this fork's workflow_dispatch trigger put back). Anything else aborts the rebase, prints the files and
the commit, and exits 2. Exit 0: rebased (or nothing to do); 1: git could not start the rebase.
"""
import json
import pathlib
import re
import subprocess
import sys

LOCALES = "crates/rf-app/locales/"
EN = "crates/rf-app/src/i18n_en.rs"
RELEASE = ".github/workflows/release.yml"
CONFLICT = re.compile(r"<<<<<<< [^\n]*\n(.*?)=======\n(.*?)>>>>>>> [^\n]*\n", re.S)
EN_LINE = re.compile(r'\s*\("((?:[^"\\]|\\.)*)",.*\),$')


class Hard(Exception):
    pass


def git(*a, check=True):
    r = subprocess.run(["git", *a], capture_output=True, text=True, encoding="utf-8")
    if check and r.returncode:
        raise Hard(f"git {' '.join(a)}: {r.stderr.strip()}")
    return r


def in_rebase():
    return any(pathlib.Path(git("rev-parse", "--git-path", d).stdout.strip()).is_dir() for d in ("rebase-merge", "rebase-apply"))


def staged(f, stage):
    r = git("show", f":{stage}:{f}", check=False)
    return r.stdout if r.returncode == 0 else None


def three_way(base, ours, theirs):
    """Per key: a side that left the base value alone takes the other side's; both changed it differently is Hard."""
    out = {}
    for k in list(ours) + [k for k in theirs if k not in ours]:
        b, o, t = base.get(k), ours.get(k), theirs.get(k)
        if t == b:
            v = o
        elif o == b or o == t:
            v = t
        else:
            raise Hard(k)
        if v is not None:
            out[k] = v
    return out


def write_json(path, data, like):
    nl = "\n" if like.endswith("\n") else ""
    pathlib.Path(path).write_text(json.dumps(data, ensure_ascii=False, indent=1) + nl, encoding="utf-8", newline="\n")


def resolve_locales(files):
    likes = {}
    for f in files:
        base, ours, theirs = staged(f, 1), staged(f, 2), staged(f, 3)
        if ours is None or theirs is None:
            raise Hard(f)
        likes[f] = ours
        b, o, t = json.loads(base) if base else None, json.loads(ours), json.loads(theirs)
        try:
            if isinstance(o, list):
                by = lambda l: {e["id"]: e for e in (l or [])}
                merged = list(three_way(by(b), by(o), by(t)).values())
            else:
                merged = three_way(b or {}, o, t)
        except Hard as e:
            raise Hard(f"{f} (id {e}: changed on both sides)")
        write_json(f, merged, ours)
    order = [e["id"] for e in json.loads(pathlib.Path(LOCALES + "_source.json").read_text(encoding="utf-8"))]
    for f in files:
        if f.endswith("_source.json"):
            continue
        d = json.loads(pathlib.Path(f).read_text(encoding="utf-8"))
        write_json(f, {i: d[i] for i in order if i in d}, likes[f])


def resolve_en():
    p = pathlib.Path(EN)
    s = p.read_text(encoding="utf-8")

    def keep_both(m):
        lines = {}
        for l in (m.group(1) + m.group(2)).splitlines():
            if not l.strip():
                continue
            e = EN_LINE.match(l)
            if not e or lines.get(e.group(1), l) != l:
                raise Hard(EN)
            lines[e.group(1)] = l
        return "".join(l + "\n" for l in lines.values())

    s = CONFLICT.sub(keep_both, s)
    if "<<<<<<<" in s:
        raise Hard(EN)
    p.write_text(s, encoding="utf-8", newline="\n")


def resolve_release():
    if staged(RELEASE, 2) is None:
        raise Hard(RELEASE)
    git("checkout", "--ours", RELEASE)
    p = pathlib.Path(RELEASE)
    s = p.read_text(encoding="utf-8")
    if "workflow_dispatch:" not in s:
        s, n = re.subn(r"(?m)^on:\n", "on:\n  workflow_dispatch:\n", s, count=1)
        if n != 1:
            raise Hard(RELEASE)
        p.write_text(s, encoding="utf-8", newline="\n")


def step():
    """One stop of the rebase: resolve it and go on. Raises Hard with what needs a hand."""
    files = [f for f in git("diff", "--name-only", "--diff-filter=U").stdout.splitlines() if f]
    hard = [f for f in files if not f.startswith(LOCALES) and f not in (EN, RELEASE)]
    if hard:
        raise Hard("\n".join(hard))
    loc = [f for f in files if f.startswith(LOCALES)]
    if loc:
        resolve_locales(loc)
    if EN in files:
        resolve_en()
    if RELEASE in files:
        resolve_release()
    if files:
        git("add", "--", *files)
    if git("diff", "--cached", "--quiet", check=False).returncode == 0:
        # the commit adds nothing any more (its change is already upstream)
        git("rebase", "--skip", check=False)
        return
    if git("-c", "core.editor=true", "rebase", "--continue", check=False).returncode and in_rebase():
        if not git("diff", "--name-only", "--diff-filter=U").stdout.strip():
            raise Hard("the rebase stopped for a reason other than a conflict")


def main():
    base = sys.argv[1]
    if git("-c", "core.editor=true", "rebase", base, check=False).returncode and not in_rebase():
        print(f"git rebase {base} did not start")
        return 1
    while in_rebase():
        try:
            step()
        except Hard as e:
            commit = git("log", "-1", "--format=%h %s", "REBASE_HEAD", check=False).stdout.strip()
            git("rebase", "--abort", check=False)
            print(f"conflict in {commit}:")
            print("\n".join(f"- {f}" for f in str(e).splitlines()))
            return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
