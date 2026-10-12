"""Kiwi's files for the Fruit Basket site (projects.ethanaldrich.net/site/fruit-basket/kiwi/).

Copied from Coconut's (itself Pear's, the house pattern); only the names, the STATUS table and the
serial column differ.

usage: python scripts/site-data.py [--out target/site/kiwi] [--no-build] [--compat-only]
       python scripts/site-data.py --self-test

Writes, like Crabapple's:
- kiwi-win-x64-nightly.zip   the player built from HEAD with `--profile dist`, packaged as
                             release.yml packages Windows (kiwi-<commit>-windows-x64/)
- kiwi-win-x64-nightly.zip.sha256   `sha256sum --text` format
- NIGHTLY                    build (commit), date (UTC), platform, asset
- compat.txt                 title<TAB>serial<TAB>status<TAB>notes for the launcher

It never touches the site repo or deploys: copy the files into site/fruit-basket/kiwi/ (or hand
the zip to the site's publish-build.sh), then build, sign and deploy there.

compat.txt. Each [[title]] of tests/compat.toml (pinned, reviewed checkpoints) has its status and
note in STATUS below; a new entry without one is an error, so every row is a decision. Entries
for the same game (jfa, jfa-touch and jfa-save, say) are one row, at the best status any of them
reached, with the notes of every entry at that status joined in file order.
The title is the launcher's display_title of the No-Intro file name. The serial is empty: a HuCard
has no header and no game code. The status words are the launcher's: playable, in-game, menus,
boots, nothing. Nothing here is playable: no game has been finished on Kiwi (the v1.0 hand-play
decides that). Neutopia's row also counts compat.rs's scripted save (the slot save, a reboot and
Continue), which is a test, not a compat.toml checkpoint.
"""
import argparse, datetime, hashlib, os, subprocess, sys, tomllib, zipfile

root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RANK = {"nothing": 0, "boots": 1, "menus": 2, "in-game": 3, "playable": 4}
PACKAGE_FILES = ["README.md", "LICENSE", "QUICKSTART.md", "CHANGELOG.md"]

# compat.toml entry -> (status, note). Notes describe the furthest checked point.
STATUS = {
    "bonk": ("boots", "title screen"),
    "blazing-lazers": ("boots", "title screen"),
    "r-type": ("boots", "title screen (its horizontal placement is checked at M7)"),
    "sf2ce": ("boots", "attract mode: the fight demo (the 2.5 MB mapper)"),
    "neutopia": ("in-game", "a new game played to the Book of Revival and saved to the File Cabinet; continues after a reboot"),
    "splatterhouse": ("boots", "attract mode: the first stage"),
}


def display_title(file_name):
    """The launcher's display_title (fruitBasketLauncer/src/library.rs)."""
    stem = os.path.splitext(file_name)[0]
    out, depth = [], 0
    for c in stem:
        if c in "([":
            depth += 1
        elif c in ")]":
            depth = max(depth - 1, 0)
        elif depth == 0:
            out.append(c)
    parts = []
    for p in "".join(out).split(" - "):
        p = " ".join(p.split())
        head, sep, art = p.rpartition(", ")
        parts.append(f"{art} {head}" if sep and art in ("The", "A", "An") else p)
    return ": ".join(parts)


def norm(title):
    return "".join(c.lower() for c in title if c.isascii() and c.isalnum())


def serial(file_name):
    """A HuCard has no game code: always ''."""
    return ""


def compat_rows(titles=None, status=STATUS):
    if titles is None:
        with open(os.path.join(root, "tests", "compat.toml"), "rb") as f:
            titles = tomllib.load(f)["title"]
    missing = [t["name"] for t in titles if t["name"] not in status]
    if missing:
        sys.exit(f"no STATUS entry for {', '.join(missing)}: add one in scripts/site-data.py")
    best = {}
    for t in titles:
        st, note = status[t["name"]]
        title = display_title(t["file"])
        key = norm(title)
        if key not in best or RANK[st] > RANK[best[key][2]]:
            best[key] = (title, serial(t["file"]), st, [note])
        elif RANK[st] == RANK[best[key][2]] and note not in best[key][3]:
            # several entries at the best status: every note, in file order
            best[key][3].append(note)
    rows = [(title, code, st, "; ".join(notes)) for title, code, st, notes in best.values()]
    return sorted(rows, key=lambda r: (-RANK[r[2]], r[0].lower()))


def self_test():
    """The merge rules, and that a title without a STATUS row is an error."""
    f = "Game, The (USA).pce"
    titles = [{"name": "a", "file": f}, {"name": "b", "file": f}, {"name": "c", "file": f}]
    status = {"a": ("menus", "menu"), "b": ("in-game", "level 1"), "c": ("in-game", "level 2")}
    assert compat_rows(titles, status) == [("The Game", "", "in-game", "level 1; level 2")], compat_rows(titles, status)
    try:
        compat_rows(titles + [{"name": "d", "file": f}], status)
    except SystemExit as e:
        assert "no STATUS entry for d" in str(e)
    else:
        raise AssertionError("a title without STATUS must be an error")
    compat_rows()  # every real compat.toml title has its row
    print("site-data self-test: ok")


def git(*args):
    return subprocess.run(["git", *args], cwd=root, check=True, capture_output=True, text=True).stdout.strip()


def build_zip(out, commit, build):
    if build:
        subprocess.run(["cargo", "build", "--profile", "dist", "-p", "kiwi-frontend"], cwd=root, check=True)
    exe = os.path.join(root, "target", "dist", "kiwi.exe")
    if not os.path.exists(exe):
        sys.exit(f"no {exe}: run without --no-build")
    pkg = f"kiwi-{commit}-windows-x64"
    asset = os.path.join(out, "kiwi-win-x64-nightly.zip")
    with zipfile.ZipFile(asset, "w", zipfile.ZIP_DEFLATED) as z:
        for f in PACKAGE_FILES:
            z.write(os.path.join(root, f), f"{pkg}/{f}")
        z.write(exe, f"{pkg}/kiwi.exe")
    digest = hashlib.sha256(open(asset, "rb").read()).hexdigest()
    name = os.path.basename(asset)
    with open(asset + ".sha256", "w", newline="\n") as f:
        f.write(f"{digest}  {name}\n")
    date = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d")
    with open(os.path.join(out, "NIGHTLY"), "w", newline="\n") as f:
        f.write(f"build\t{commit}\ndate\t{date}\nplatform\twindows-x64\nasset\t{name}\n")
    return name, digest


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--out", default=os.path.join(root, "target", "site", "kiwi"))
    ap.add_argument("--no-build", action="store_true", help="package the existing target/dist/kiwi.exe")
    ap.add_argument("--compat-only", action="store_true", help="write compat.txt only")
    ap.add_argument("--self-test", action="store_true", help="check the compat.txt rules, write nothing")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    os.makedirs(a.out, exist_ok=True)
    rows = compat_rows()
    with open(os.path.join(a.out, "compat.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write("title\tserial\tstatus\tnotes\n")
        for title, code, status, note in rows:
            f.write(f"{title}\t{code}\t{status}\t{note}\n")
    counts = {s: sum(r[2] == s for r in rows) for s in RANK}
    print(f"compat.txt: {len(rows)} titles " + ", ".join(f"{s} {n}" for s, n in counts.items() if n))
    if a.compat_only:
        return
    if git("status", "--porcelain", "--untracked-files=no"):
        print("warning: the working tree has changes; the nightly is not exactly HEAD", file=sys.stderr)
    commit = git("rev-parse", "--short=7", "HEAD")
    name, digest = build_zip(a.out, commit, not a.no_build)
    print(f"{name}: build {commit}, sha256 {digest}")
    print(f"written to {a.out}")


if __name__ == "__main__":
    main()
