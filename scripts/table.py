"""Print a Markdown table from a bench.jsonl file. Usage: table.py <bench.jsonl>"""
import json, sys

rows = [json.loads(l) for l in open(sys.argv[1])]
print("| Case | ACIR opcodes | R1CS constraints | Public inputs | Prove (s) | Verify gas | Verifier runtime (B) |")
print("|---|---:|---:|---:|---:|---:|---:|")
for r in rows:
    print(f"| {r['case']} | {r['acir_opcodes']:,} | {r['r1cs_constraints']:,} | {r['public_inputs']} | "
          f"{r['prove_s']:.2f} | {r['verify_gas']:,} | {r['runtime_bytes']:,} |")
