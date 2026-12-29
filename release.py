"""Builds what is on the release page: python release.py <empty folder>
Needs Rust, Microsoft's C++ build tools and the Windows SDK."""
import glob, hashlib, json, os, re, shutil, subprocess, sys, zipfile
os.chdir(os.path.dirname(os.path.abspath(__file__)))
out = os.path.abspath(sys.argv[1]); files = os.path.join(out, "files"); os.makedirs(files, exist_ok=True)
run = lambda *a, **k: subprocess.run(a, check=True, **k)
rust = subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
cargo = os.environ.get("CARGO_HOME") or os.path.expanduser("~\\.cargo")
version = re.search(r'^version = "(.+)"', open("Cargo.toml").read(), re.M)[1]
# no C++ files to install first, and nothing in the programs about the PC they were built on
places = [(out, "build"), (os.getcwd(), "bubble-bar"), (os.path.normpath(cargo), "cargo"), (os.path.dirname(os.path.dirname(rust)), "rust")]
flags = ["-Ctarget-feature=+crt-static"] + [f"--remap-path-prefix={a}={b}" for a, b in places]
env = {k: v for k, v in os.environ.items() if k != "RUSTFLAGS"} | {"CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags), "CARGO_TARGET_DIR": os.path.join(out, "target"), "BUBBLE_FILES": files}
run("cargo", "build", "--release", "--locked", env=env)
for f in ("bubble-bar", "bubble-guard", "bubble-tide"): shutil.copy(f"{out}\\target\\release\\{f}.exe", files)
shutil.copy("LICENSE", f"{files}\\LICENSE.txt")
shutil.copy(f"{rust}\\share\\doc\\rust\\COPYRIGHT-library.html", f"{files}\\RUST-LIBRARY-NOTICES.html")
# the packages that end up inside the programs, not those only used while building
tree = subprocess.check_output(["cargo", "tree", "--edges", "normal,no-proc-macro", "--prefix", "none", "--format", "{p}"], text=True)
used = {tuple(l.split()[:2]) for l in tree.splitlines() if l and not l.startswith("bubble-bar ")}
texts = {}
for p in json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1"], text=True, encoding="utf8"))["packages"]:
    if (p["name"], "v" + p["version"]) not in used: continue
    f = [x for x in glob.glob(os.path.dirname(p["manifest_path"]) + "/*") if re.search(r"(?i)licen[cs]e.*mit", os.path.basename(x))]
    if not f: sys.exit(f"no MIT licence text for {p['name']}")
    texts.setdefault(open(f[0], encoding="utf8").read().strip(), []).append(f"{p['name']} {p['version']}")
line = "=" * 70
with open(f"{files}\\THIRD-PARTY-LICENSES.txt", "w", encoding="utf8") as t:
    t.write("Bubble Bar includes these Rust packages, used under the MIT licence. The notices of the Rust\nstandard library are in RUST-LIBRARY-NOTICES.html.\n")
    for k, v in texts.items(): t.write(f"\n{line}\n{', '.join(sorted(v))}\n{line}\n\n{k}\n")
run("cargo", "build", "--release", "--locked", env=env, cwd="setup")
shutil.copy(f"{out}\\target\\release\\bubblebar.exe", out)
name = f"bubble-bar-{version}-windows-x64"
with zipfile.ZipFile(f"{out}\\{name}.zip", "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    for f in sorted(os.listdir(files)): z.write(f"{files}\\{f}", f"{name}/{f}")
    z.write("README.md", f"{name}/README.md")
for f in ("bubblebar.exe", f"{name}.zip"): print(hashlib.sha256(open(f"{out}\\{f}", "rb").read()).hexdigest(), os.path.getsize(f"{out}\\{f}"), f)
