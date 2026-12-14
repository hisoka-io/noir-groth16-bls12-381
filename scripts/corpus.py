"""Run `nbls difftest <package> <mutations>` over every package in a corpus directory, one process per package.

Usage: corpus.py <nbls binary> <corpus dir> <out.jsonl> [mutations] [timeout_s]
Prints a summary by status and by unsupported opcode; exit code 1 if any package reports a disagreement.
"""
import collections, json, os, subprocess, sys

nbls, corpus, out = sys.argv[1], sys.argv[2], sys.argv[3]
mutations = sys.argv[4] if len(sys.argv) > 4 else "50"
timeout = int(sys.argv[5]) if len(sys.argv) > 5 else 300
pkgs = sorted(d for d in os.listdir(corpus) if os.path.isfile(os.path.join(corpus, d, "Nargo.toml")))
status = collections.Counter()
reasons = collections.Counter()
fails = []
with open(out, "w") as f:
    for i, d in enumerate(pkgs):
        path = os.path.join(corpus, d)
        try:
            p = subprocess.run([nbls, "difftest", path, mutations], capture_output=True, text=True, timeout=timeout)
            line = p.stdout.strip().splitlines()[-1] if p.stdout.strip() else ""
            j = json.loads(line) if line.startswith("{") else {"package": d, "status": "crash", "detail": p.stderr[-300:]}
        except subprocess.TimeoutExpired:
            j = {"package": d, "status": "timeout"}
        f.write(json.dumps(j, sort_keys=True) + "\n")
        f.flush()
        status[j["status"]] += 1
        if j["status"] == "unsupported":
            reasons[j.get("detail", "?")] += 1
        if j["status"] in ("fail", "crash"):
            fails.append(j)
print(f"packages: {len(pkgs)}")
for k, v in sorted(status.items()):
    print(f"  {k}: {v}")
print("unsupported opcodes (fail closed):")
for k, v in reasons.most_common():
    print(f"  {k}: {v}")
for j in fails[:20]:
    print("FAIL/CRASH:", json.dumps(j)[:400])
sys.exit(1 if any(j["status"] == "fail" for j in fails) else 0)
