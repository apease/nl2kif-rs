#!/usr/bin/env python3
"""Compare the speed and memory of this Rust NL2KIF with the Java NL2KIF (PERFORMANCE.md).

Usage: tools/benchmark.py --java DIR [--sumo DIR] [--runs N] [--json OUT.json]

  --java DIR   a Java NL2KIF folder, compiled (DIR/build) and with its sumo.grammar
  --sumo DIR   a SUMO checkout, for the grammar build (default: the one the grammar was built from)
  --runs N     runs of each command; the median is reported (default 5)
  --json FILE  also write the results as JSON

Each command is run with each program, from its own folder, with standard output thrown
away. Reported: the median wall-clock time, the CPU time (user + system, every thread), and
the peak resident memory (VmHWM, read from /proc while the command runs, so Linux only).
The parser batch needs the Java harness tools/ParserBatch.java, which this script compiles
into a temporary folder. Java runs with the JVM's default settings (JAVA_TOOL_OPTIONS and
_JAVA_OPTIONS are removed). A command that ends within 5 ms shows no memory figure.
"""
import argparse, json, os, statistics, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
parser.add_argument("--java", required=True)
parser.add_argument("--sumo")
parser.add_argument("--runs", type=int, default=5)
parser.add_argument("--json")
opts = parser.parse_args()
JAVA_DIR, RUST_DIR = os.path.abspath(opts.java), HERE
R = os.path.join(RUST_DIR, "target", "release", "nl2kif")
if not os.access(R, os.X_OK): sys.exit("build the Rust program first: ./build.sh")
if not os.path.isfile(os.path.join(JAVA_DIR, "build", "englishtokif", "Main.class")): sys.exit(f"no compiled Java NL2KIF in {JAVA_DIR}/build")
SUMO = opts.sumo
if not SUMO:
    for line in open(os.path.join(RUST_DIR, "sumo.grammar"), encoding="utf-8"):
        if line.startswith("KBOPTION\tsumodir\t"): SUMO = line.rstrip("\n").split("\t")[2]; break
        if line.startswith(("TEMPLATE", "STATE")): break
WORK = tempfile.mkdtemp(prefix="nl2kif-bench-")
ENV = {key: value for key, value in os.environ.items() if key not in ("JAVA_TOOL_OPTIONS", "_JAVA_OPTIONS")}
ENV.update(NL2KIF_HOME=os.path.join(WORK, "home"), NL2KIF_NO_SPINNER="1")
os.makedirs(ENV["NL2KIF_HOME"])

# the inputs: the test problems' sentences (once, and five times), one sentence, the batch
lines = [l for l in open(os.path.join(RUST_DIR, "tests", "nl2kif-tests.txt"), encoding="utf-8")
         if l.strip() and not l.startswith(("#", "=>", "!>", "?>", "+ "))]
SENT, SENT5, ONE = (os.path.join(WORK, n) for n in ("sentences.txt", "sentences5.txt", "one.txt"))
open(SENT, "w").writelines(lines); open(SENT5, "w").writelines(lines * 5)
open(ONE, "w").write("My wheel is a part of my car.\n")
BATCH = os.path.join(RUST_DIR, "tests", "data", "batch-sentences.txt")
JAVA_CP = os.path.join(JAVA_DIR, "build")
harness = os.path.join(WORK, "classes")
os.makedirs(harness)
if subprocess.call(["javac", "-cp", JAVA_CP, "-d", harness, os.path.join(RUST_DIR, "tools", "ParserBatch.java")], env=ENV) != 0:
    sys.exit("could not compile tools/ParserBatch.java against the Java NL2KIF")

J = ["java", "-cp", JAVA_CP, "englishtokif.Main"]
JC = lambda cls: ["java", "-cp", JAVA_CP, "englishtokif." + cls]
X = ["data/extra-formats.kif", "data/extra-terms.kif", "data/tense.kif", "data/example.kif"]
TR = ["translate", "sumo.grammar", "--no-frontier", "--no-transcript", "--log", os.path.join(WORK, "t.log")]
CASES = [
    ("startup (--version)", J + ["--version"], [R, "--version"], None),
    ("load the grammar (Grammar -s)", JC("Grammar") + ["-s", "sumo.grammar"], [R, "Grammar", "-s", "sumo.grammar"], None),
    ("translate 1 sentence", J + TR, [R] + TR, ONE),
    ("translate the 232 test sentences", J + TR, [R] + TR, SENT),
    ("translate 1,160 sentences (232 x 5)", J + TR, [R] + TR, SENT5),
    ("status (220 test problems)", J + ["status", "sumo.grammar", "-o", os.path.join(WORK, "s.html")], [R, "status", "sumo.grammar", "-o", os.path.join(WORK, "s.html")], None),
    ("status with the mock sigma-rs and Vampire", J + ["status", "sumo.grammar", "--sigma", "tools/mock_sigma.py", "--vampire", "tools/mock_vampire.py", "-o", os.path.join(WORK, "s.html")],
     [R, "status", "sumo.grammar", "--sigma", "tools/mock_sigma.py", "--vampire", "tools/mock_vampire.py", "-o", os.path.join(WORK, "s.html")], None),
    ("selftest (2,340 template round trips)", J + ["selftest", "sumo.grammar"], [R, "selftest", "sumo.grammar"], None),
    ("parser batch (2,932 sentences x 2 parsers)", ["java", "-cp", JAVA_CP + os.pathsep + harness, "ParserBatch", "sumo.grammar", "data/ProcessTypes.csv", BATCH, os.path.join(WORK, "batch-java.txt")],
     [R, "Parser", "-b", "sumo.grammar", "data/ProcessTypes.csv", BATCH, os.path.join(WORK, "batch-rust.txt")], None),
]
if SUMO and os.path.isfile(os.path.join(SUMO, "Merge.kif")):
    CASES.append(("build the grammar from SUMO", J + ["build", os.path.join(WORK, "j.grammar"), SUMO] + X, [R, "build", os.path.join(WORK, "r.grammar"), SUMO] + X, None))

def run(cmd, cwd, stdin):
    """One run: wall seconds, CPU seconds and peak resident MB."""
    t0 = time.perf_counter()
    p = subprocess.Popen(cmd, cwd=cwd, env=ENV, stdin=open(stdin) if stdin else subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    hwm = 0
    while True:
        try:
            for line in open(f"/proc/{p.pid}/status"):
                if line.startswith("VmHWM:"): hwm = max(hwm, int(line.split()[1]))
        except OSError:
            pass
        pid, status, usage = os.wait4(p.pid, os.WNOHANG)
        if pid: break
        time.sleep(0.005)
    p.returncode = os.waitstatus_to_exitcode(status)
    if p.returncode != 0: print(f"  warning: {' '.join(cmd[:4])} ... exited with {p.returncode}", file=sys.stderr)
    return time.perf_counter() - t0, usage.ru_utime + usage.ru_stime, hwm / 1024.0

results = {}
print(f"{'':44s} {'Java':>26s}   {'Rust':>26s}")
print(f"{'command':44s} {'wall':>8s} {'CPU':>8s} {'memory':>8s}   {'wall':>8s} {'CPU':>8s} {'memory':>8s}   speed-up")
for name, java, rust, stdin in CASES:
    row = {}
    for impl, cmd, cwd in (("java", java, JAVA_DIR), ("rust", rust, RUST_DIR)):
        runs = [run(cmd, cwd, stdin) for _ in range(max(1, opts.runs if "batch" not in name else (opts.runs + 1) // 2))]
        row[impl] = {"wall": statistics.median(r[0] for r in runs), "cpu": statistics.median(r[1] for r in runs), "rss_mb": max(r[2] for r in runs)}
    results[name] = row
    j, r = row["java"], row["rust"]
    mem = lambda mb: f"{mb:6.0f}MB" if mb > 0 else "       -"
    print(f"{name:44s} {j['wall']:7.2f}s {j['cpu']:7.2f}s {mem(j['rss_mb'])}   {r['wall']:7.3f}s {r['cpu']:7.3f}s {mem(r['rss_mb'])}   {j['wall'] / r['wall']:5.1f}x", flush=True)
if opts.json: json.dump(results, open(opts.json, "w"), indent=1)
