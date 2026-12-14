"""Benchmark one Noir package end to end: nbls run (build, development setup, prove, native verify, Solidity
verifier), copy the verifier and proof into sol/, run the forge suite against it, and read the gas of one honest
verify call from forge's gas report. Appends one JSON line to the results file.

Usage: bench.py <nbls binary> <case name> <package dir> <results.jsonl> [--keep-keys]
Run from the repository root. Keys are development keys (TEST KEY); the proving key is deleted afterwards unless
--keep-keys is given.
"""
import json, os, re, shutil, subprocess, sys, time

nbls, case, pkg, results = sys.argv[1:5]
keep = "--keep-keys" in sys.argv
work = os.path.join("work", case)
env = dict(os.environ, SKIP_DOTENV="1")
t = time.time()
p = subprocess.run([nbls, "run", pkg, work], env=env, capture_output=True, text=True)
print(p.stdout, end="")
if p.returncode != 0:
    print(p.stderr[-2000:])
    sys.exit(f"nbls run failed for {case}")
rep = json.load(open(os.path.join(work, "report.json")))
contract = rep["contract"]
fx = os.path.join("sol", "fixtures", case)
os.makedirs(fx, exist_ok=True)
for f in ("proof.json", "vk.json", "report.json"):
    shutil.copy(os.path.join(work, f), fx)
json.dump({"contract": contract, "package": rep["package"]}, open(os.path.join(fx, "case.json"), "w"))
shutil.copy(os.path.join(work, contract + ".sol"), os.path.join("sol", "src", contract + ".sol"))
fenv = dict(env, NBLS_CASE=case)
suite = subprocess.run(["forge", "test"], cwd="sol", env=fenv, capture_output=True, text=True)
print(suite.stdout[-1500:])
passed = re.search(r"(\d+) passed; (\d+) failed", suite.stdout)
gas = subprocess.run(["forge", "test", "--match-test", "test_gas_honest", "--gas-report"], cwd="sol", env=fenv,
                     capture_output=True, text=True)
m = re.search(r"\|\s*verify\s*\|\s*(\d+)\s*\|\s*(\d+)\s*\|\s*(\d+)\s*\|\s*(\d+)\s*\|\s*1\s*\|", gas.stdout)
size = re.search(r"\|\s*(\d+)\s*\|\s*(\d+)\s*\|\s*\|\s*\|\s*\|\s*\|", gas.stdout)
row = {
    "case": case,
    "package": rep["package"],
    "acir_opcodes": rep["acir_opcodes"],
    "r1cs_constraints": rep["r1cs_constraints"],
    "public_inputs": rep["public_inputs"],
    "setup_s": round(rep["setup_s"], 3),
    "prove_s": round(rep["prove_s"], 3),
    "verify_native_s": round(rep["verify_native_s"], 4),
    "threads": rep["threads"],
    "forge_tests_passed": int(passed.group(1)) if passed else None,
    "forge_tests_failed": int(passed.group(2)) if passed else None,
    "verify_gas": int(m.group(1)) if m else None,
    "deploy_gas": int(size.group(1)) if size else None,
    "runtime_bytes": int(size.group(2)) if size else None,
    "wall_s": round(time.time() - t, 1),
}
open(results, "a").write(json.dumps(row) + "\n")
print(json.dumps(row))
if not keep:
    os.remove(os.path.join(work, "pk.bin"))
if not m or not passed or int(passed.group(2)) != 0:
    sys.exit(f"forge failed or gas not found for {case}")
