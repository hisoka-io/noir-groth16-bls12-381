"""Twisted Edwards curves over the BLS12-381 scalar field (Jubjub, Bandersnatch): parameters from gnark-crypto
(Apache-2.0, ecc/bls12-381/twistededwards and ecc/bls12-381/bandersnatch), affine arithmetic for witnesses and tables.
Points are (x, y) in Edwards form; Howl's port stores them swapped as (u, v) = (y, x) so the sign-invariant
coordinate sits in the field the circuits call `x`."""
R = 0x73EDA753299D7D483339D80809A1D80553BDA402FFFE5BFEFFFFFFFF00000001
CURVES = {
    "jubjub": dict(a=R - 1, d=19257038036680949359750312669786877991949435402254120286184196891950884077233, h=8,
                   n=6554484396890773809930967563523245729705921265872317281365359162392183254199,
                   g=(8076246640662884909881801758704306714034609987455869804520522091855516602923,
                      13262374693698910701929044844600465831413122818447359594527400194675274060458)),
    "bandersnatch": dict(a=R - 5, d=45022363124591815672509500913686876175488063829319466900776701791074614335719, h=4,
                   n=13108968793781547619861935127046491459309155893440570251786403306729687672801,
                   g=(18886178867200960497001835917649091219057080094937609519140440539760939937304,
                      19188667384257783945677642223292697773471335439753913231509108946878080696678)),
}
def inv(x): return pow(x, R - 2, R)
def legendre(x): return pow(x, (R - 1) // 2, R)
def add(c, P, Q):
    a, d = c["a"], c["d"]; (x1, y1), (x2, y2) = P, Q
    l = d * x1 * x2 * y1 * y2 % R
    return ((x1 * y2 + y1 * x2) * inv(1 + l) % R, (y1 * y2 - a * x1 * x2) * inv(1 - l) % R)
def mul(c, s, P):
    acc = (0, 1)
    for bit in bin(s)[2:]:
        acc = add(c, acc, acc)
        if bit == "1": acc = add(c, acc, P)
    return acc
def on_curve(c, P):
    x, y = P; return (c["a"] * x * x + y * y - 1 - c["d"] * x * x * y * y) % R == 0
def swap(P): return (P[1], P[0])
if __name__ == "__main__":
    for name, c in CURVES.items():
        g = c["g"]
        print(name, "a square:", legendre(c["a"]) == 1, "d non-square:", legendre(c["d"]) == R - 1,
              "G on curve:", on_curve(c, g), "[n]G = O:", mul(c, c["n"], g) == (0, 1),
              "order bits:", c["n"].bit_length())
