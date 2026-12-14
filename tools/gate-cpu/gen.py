"""Generates the KAPI-8 computer: a CPU built only from logic gates, running Pong.

Every block is a custom component made of gates (AND / OR / NOT / XOR, 3-input AND / OR);
the flip-flops too. Also a unit-delay gate simulator (same rules as Circuitelier: every gate
takes one tick) to check the hardware against the instruction-level emulator.
"""
import json
import sys

from isa import PONG, Cpu, assemble

PINS = {
    "Not": ["A"], "Buf": ["A"], "And": ["A", "B"], "Or": ["A", "B"], "Xor": ["A", "B"],
    "Nand": ["A", "B"], "Nor": ["A", "B"], "And3": ["A", "B", "C"], "Or3": ["A", "B", "C"],
    "Lamp": ["A"], "NumDisp": [f"D{i}" for i in range(8)],
}
GATE_H = {"Not": 2, "Buf": 2, "And": 3, "Or": 3, "Xor": 3, "And3": 4, "Or3": 4}


class Item:
    def __init__(self, kind, ins, label="", deff=None, **extra):
        self.kind, self.ins, self.label, self.deff, self.extra = kind, ins, label, deff, extra
        self.id = None
        self.x = self.y = None


class Sig:
    """An output: (item, pin)."""

    def __init__(self, item, pin):
        self.item, self.pin = item, pin


class Def:
    def __init__(self, name, desc=""):
        self.name, self.desc = name, desc
        self.items = []
        self.pin_ins = []
        self.pin_outs = []

    def inp(self, name):
        it = Item("PinIn", {}, label=name)
        self.items.append(it)
        self.pin_ins.append(it)
        return Sig(it, "Q")

    def out(self, name, s):
        it = Item("PinOut", {"A": s}, label=name)
        self.items.append(it)
        self.pin_outs.append(it)

    def g(self, kind, *srcs):
        it = Item(kind, dict(zip(PINS[kind], srcs)))
        self.items.append(it)
        return Sig(it, "Q")

    def inst(self, d, label="", **ins):
        it = Item("Custom", dict(ins), label=label, deff=d)
        self.items.append(it)
        return it

    def item(self, kind, ins=None, label="", **extra):
        it = Item(kind, ins or {}, label=label, **extra)
        self.items.append(it)
        return it

    # wide gates as trees of 3- and 2-input gates
    def tree(self, kind, srcs):
        srcs = list(srcs)
        assert srcs
        k2, k3 = ("And", "And3") if kind == "And" else ("Or", "Or3")
        while len(srcs) > 1:
            nxt = []
            i = 0
            while i < len(srcs):
                left = len(srcs) - i
                if left >= 3 and left != 4:
                    nxt.append(self.g(k3, *srcs[i:i + 3])); i += 3
                elif left >= 2:
                    nxt.append(self.g(k2, *srcs[i:i + 2])); i += 2
                else:
                    nxt.append(srcs[i]); i += 1
            srcs = nxt
        return srcs[0]

    def dec(self, bits):
        """n-bit decoder: list of 2^n lines."""
        inv = [self.g("Not", b) for b in bits]
        n = len(bits)
        lines = []
        for k in range(1 << n):
            lits = [bits[j] if k >> j & 1 else inv[j] for j in range(n)]
            lines.append(self.tree("And", lits))
        return lines


def out_names(d):
    return [p.label for p in d.pin_outs]


def in_names(d):
    return [p.label for p in d.pin_ins]


def outs_of(inst):
    return {n: Sig(inst, n) for n in out_names(inst.deff)}


# ---------------------------------------------------------------- blocks

def make_dff():
    d = Def("DFF", "D flip-flop from 9 gates: two latches (master, slave), each AND-OR with a "
                   "third term that holds the value while the clock changes. Takes D on the rising edge of CLK.")
    D, CLK = d.inp("D"), d.inp("CLK")
    nclk = d.g("Not", CLK)
    # master: open while CLK = 0
    m3 = d.g("Or3", None, None, None)
    a1 = d.g("And", nclk, D)
    a2 = d.g("And", CLK, m3)
    a3 = d.g("And", D, m3)
    m3.item.ins = {"A": a1, "B": a2, "C": a3}
    # slave: open while CLK = 1
    s3 = d.g("Or3", None, None, None)
    b1 = d.g("And", CLK, m3)
    b2 = d.g("And", nclk, s3)
    b3 = d.g("And", m3, s3)
    s3.item.ins = {"A": b1, "B": b2, "C": b3}
    d.out("Q", s3)
    return d


def make_reg8(dff):
    d = Def("REG8", "8-bit register: 8 D flip-flops. On the rising edge of CLK it takes D0-D7 if LD = 1, "
                    "otherwise it keeps its value (an AND-OR multiplexer in front of each flip-flop).")
    D = [d.inp(f"D{i}") for i in range(8)]
    LD, CLK = d.inp("LD"), d.inp("CLK")
    nld = d.g("Not", LD)
    qs = []
    for i in range(8):
        ff = d.inst(dff, CLK=CLK)
        q = Sig(ff, "Q")
        ff.ins["D"] = d.g("Or", d.g("And", LD, D[i]), d.g("And", nld, q))
        qs.append(q)
    for i in range(8):
        d.out(f"Q{i}", qs[i])
    return d


def make_pc(dff):
    d = Def("PC", "Program counter: 8 D flip-flops. Every clock it goes to the next instruction (+1, "
                  "a chain of half adders) or, if J = 1, to the jump address T0-T7.")
    J = d.inp("J")
    T = [d.inp(f"T{i}") for i in range(8)]
    CLK = d.inp("CLK")
    nj = d.g("Not", J)
    ffs = [d.inst(dff, CLK=CLK) for _ in range(8)]
    P = [Sig(f, "Q") for f in ffs]
    carry = None
    for i in range(8):
        if i == 0:
            s = d.g("Not", P[0]); carry = P[0]
        else:
            s = d.g("Xor", P[i], carry)
            carry = d.g("And", P[i], carry) if i < 7 else None
        ffs[i].ins["D"] = d.g("Or", d.g("And", J, T[i]), d.g("And", nj, s))
    for i in range(8):
        d.out(f"P{i}", P[i])
    return d


def make_rom(words):
    d = Def("ROM", "Program memory made of gates, like a diode matrix: a decoder picks the word of the "
                   "address, and each of the 16 output bits is an OR of the words that have a 1 there. "
                   f"{len(words)} instructions of Pong.")
    A = [d.inp(f"A{i}") for i in range(7)]
    inv = [d.g("Not", a) for a in A]
    lit = lambda j, v: A[j] if v else inv[j]
    p01 = [d.g("And", lit(0, k & 1), lit(1, k >> 1)) for k in range(4)]
    p23 = [d.g("And", lit(2, k & 1), lit(3, k >> 1)) for k in range(4)]
    lo = [d.g("And", p01[k & 3], p23[k >> 2]) for k in range(16)]
    hi = [d.g("And3", lit(4, k & 1), lit(5, k >> 1 & 1), lit(6, k >> 2)) for k in range(8)]
    wl = {}
    for w, v in enumerate(words):
        if v:
            wl[w] = d.g("And", lo[w & 15], hi[w >> 4])
    for b in range(16):
        srcs = [wl[w] for w, v in enumerate(words) if v >> b & 1]
        d.out(f"I{b}", d.tree("Or", srcs) if srcs else None)
    return d


def make_ctrl():
    d = Def("CONTROL", "Instruction decoder: turns the 4-bit operation code into the control lines "
                       "(which registers write, what the ALU does) and decides the jumps from the Z and C flags.")
    O = [d.inp(f"OP{i}") for i in range(4)]
    Z, C = d.inp("Z"), d.inp("C")
    inv = [d.g("Not", o) for o in O]
    lit = lambda j, v: O[j] if v else inv[j]
    p01 = [d.g("And", lit(0, k & 1), lit(1, k >> 1)) for k in range(4)]
    p23 = [d.g("And", lit(2, k & 1), lit(3, k >> 1)) for k in range(4)]
    op = {k: d.g("And", p01[k & 3], p23[k >> 2]) for k in range(1, 14)}
    LD, ADD, SUB, CMP, AND, OR, ST, IN, JMP, JZ, JNZ, JC, JNC = (op[k] for k in range(1, 14))
    d.out("WA", d.tree("Or", [LD, ADD, SUB, AND, OR, IN]))
    d.out("WZ", d.tree("Or", [LD, ADD, SUB, CMP, AND, OR, IN]))
    d.out("WC", d.tree("Or", [ADD, SUB, CMP]))
    d.out("WR", d.g("Buf", ST))
    d.out("SUB", d.g("Or", SUB, CMP))
    d.out("SLD", d.g("Buf", LD))
    d.out("SSUM", d.g("Or3", ADD, SUB, CMP))
    d.out("SAND", d.g("Buf", AND))
    d.out("SOR", d.g("Buf", OR))
    d.out("SIN", d.g("Buf", IN))
    nz, nc = d.g("Not", Z), d.g("Not", C)
    d.out("J", d.tree("Or", [JMP, d.g("And", JZ, Z), d.g("And", JNZ, nz), d.g("And", JC, C), d.g("And", JNC, nc)]))
    return d


def make_bsel():
    d = Def("B-SELECT", "Second operand: the number in the instruction (I = 1) or the selected register (I = 0).")
    I = d.inp("I")
    M = [d.inp(f"M{i}") for i in range(8)]
    G = [d.inp(f"G{i}") for i in range(8)]
    ni = d.g("Not", I)
    for i in range(8):
        d.out(f"B{i}", d.g("Or", d.g("And", I, M[i]), d.g("And", ni, G[i])))
    return d


def make_alu():
    d = Def("ALU", "Arithmetic logic unit: an 8-bit ripple-carry adder (subtracts by inverting B and "
                   "adding 1), AND, OR, and a multiplexer that picks the result. Z: result is 0, CO: carry.")
    A = [d.inp(f"A{i}") for i in range(8)]
    B = [d.inp(f"B{i}") for i in range(8)]
    SUB, SLD, SSUM, SAND, SOR, SIN = (d.inp(n) for n in ["SUB", "SLD", "SSUM", "SAND", "SOR", "SIN"])
    X = [d.inp(f"X{i}") for i in range(2)]
    c = SUB
    R = []
    for i in range(8):
        bb = d.g("Xor", B[i], SUB)
        p = d.g("Xor", A[i], bb)
        s = d.g("Xor", p, c)
        c = d.g("Or", d.g("And", A[i], bb), d.g("And", p, c))
        terms = [d.g("And", SLD, B[i]), d.g("And", SSUM, s), d.g("And", SAND, d.g("And", A[i], B[i])),
                 d.g("And", SOR, d.g("Or", A[i], B[i]))]
        if i < 2:
            terms.append(d.g("And", SIN, X[i]))
        R.append(d.tree("Or", terms))
    for i in range(8):
        d.out(f"R{i}", R[i])
    d.out("Z", d.g("Not", d.tree("Or", R)))
    d.out("CO", c)
    return d


def make_flags(dff):
    d = Def("FLAGS", "Flag register: Z (last result was 0) and C (carry; after a compare: A >= B). "
                     "Two D flip-flops, each written only when the instruction changes that flag.")
    ZI, CI, WZ, WC, CLK = (d.inp(n) for n in ["ZI", "CI", "WZ", "WC", "CLK"])
    for name, v, w in [("Z", ZI, WZ), ("C", CI, WC)]:
        ff = d.inst(dff, CLK=CLK)
        q = Sig(ff, "Q")
        ff.ins["D"] = d.g("Or", d.g("And", w, v), d.g("And", d.g("Not", w), q))
        d.out(name, q)
    return d


def make_regfile(reg8):
    d = Def("REGISTERS", "Eight 8-bit registers R0-R7 (64 flip-flops). S0-S2 picks the one that is "
                         "read (O0-O7) and, when W = 1, written. R4-R7 also go straight to the screen: "
                         "ball X (X), ball Y (Y), left paddle (L), right paddle (K).")
    D = [d.inp(f"D{i}") for i in range(8)]
    W = d.inp("W")
    S = [d.inp(f"S{i}") for i in range(3)]
    CLK = d.inp("CLK")
    lines = d.dec(S)
    regs = []
    for k in range(8):
        ins = {f"D{i}": D[i] for i in range(8)}
        ins["LD"] = d.g("And", W, lines[k])
        ins["CLK"] = CLK
        regs.append(d.inst(reg8, label=f"R{k}", **ins))
    for i in range(8):
        d.out(f"O{i}", d.tree("Or", [d.g("And", lines[k], Sig(regs[k], f"Q{i}")) for k in range(8)]))
    for name, k in [("X", 4), ("Y", 5), ("L", 6), ("K", 7)]:
        for i in range(3):
            d.out(f"{name}{i}", Sig(regs[k], f"Q{i}"))
    return d


def make_vdec():
    d = Def("VIDEO", "Picture logic: decodes the ball's column and row and the two paddles (3 lamps "
                     "tall from their top row) into lines for the 8x8 lamp screen.")
    X = [d.inp(f"X{i}") for i in range(3)]
    Y = [d.inp(f"Y{i}") for i in range(3)]
    L = [d.inp(f"L{i}") for i in range(3)]
    K = [d.inp(f"K{i}") for i in range(3)]
    cols, rows, lp, rp = d.dec(X), d.dec(Y), d.dec(L), d.dec(K)
    for i in range(8):
        d.out(f"C{i}", cols[i])
    for i in range(8):
        d.out(f"B{i}", rows[i])
    for name, p in [("P", lp), ("Q", rp)]:
        for r in range(8):
            d.out(f"{name}{r}", d.tree("Or", [p[j] for j in (r, r - 1, r - 2) if 0 <= j < 6]))
    return d


def make_row():
    d = Def("ROW", "One row of the screen: the ball lamp where its column line is on (AND), "
                   "plus the paddles in the first and last column (OR).")
    B, P, Q = d.inp("B"), d.inp("P"), d.inp("Q")
    C = [d.inp(f"C{i}") for i in range(8)]
    for i in range(8):
        v = d.g("And", B, C[i])
        if i == 0:
            v = d.g("Or", v, P)
        if i == 7:
            v = d.g("Or", v, Q)
        d.out(f"L{i}", v)
    return d


def build(words, period):
    dff = make_dff()
    reg8 = make_reg8(dff)
    defs = [dff, reg8, make_pc(dff), make_rom(words), make_ctrl(), make_bsel(), make_alu(),
            make_flags(dff), make_regfile(reg8), make_vdec(), make_row()]
    pc_d, rom_d, ctrl_d, bsel_d, alu_d, flags_d, rf_d, vdec_d, row_d = defs[2:]
    m = Def("main")
    clk = m.item("Clock", label="SAAT", period=period)
    CLK = Sig(clk, "Q")
    pc = m.inst(pc_d, label="PC", CLK=CLK)
    rom = m.inst(rom_d, label="ROM", **{f"A{i}": Sig(pc, f"P{i}") for i in range(7)})
    I = outs_of(rom)
    imm = [I[f"I{i}"] for i in range(8)]
    for i in range(8):
        pc.ins[f"T{i}"] = imm[i]
    flags = m.inst(flags_d, label="FLAGS", CLK=CLK)
    ctrl = m.inst(ctrl_d, label="CONTROL", **{f"OP{i}": I[f"I{12 + i}"] for i in range(4)},
                  Z=Sig(flags, "Z"), C=Sig(flags, "C"))
    pc.ins["J"] = Sig(ctrl, "J")
    areg = m.inst(reg8, label="A", CLK=CLK, LD=Sig(ctrl, "WA"))
    rf = m.inst(rf_d, label="REGISTERS", W=Sig(ctrl, "WR"), CLK=CLK,
                **{f"S{i}": I[f"I{9 + i}"] for i in range(3)}, **{f"D{i}": Sig(areg, f"Q{i}") for i in range(8)})
    bsel = m.inst(bsel_d, label="B", I=I["I8"], **{f"M{i}": imm[i] for i in range(8)},
                  **{f"G{i}": Sig(rf, f"O{i}") for i in range(8)})
    # player controls: two buttons, or the gamepad's up / down (active low)
    up = m.item("Button", label="YUKARI")
    down = m.item("Button", label="ASAGI")
    pad = m.item("Gamepad", label="Gamepad")
    x0 = m.g("Or", Sig(up, "Q"), m.g("Not", Sig(pad, "UP")))
    x1 = m.g("Or", Sig(down, "Q"), m.g("Not", Sig(pad, "DOWN")))
    alu = m.inst(alu_d, label="ALU", **{f"A{i}": Sig(areg, f"Q{i}") for i in range(8)},
                 **{f"B{i}": Sig(bsel, f"B{i}") for i in range(8)},
                 **{n: Sig(ctrl, n) for n in ["SUB", "SLD", "SSUM", "SAND", "SOR", "SIN"]}, X0=x0, X1=x1)
    for i in range(8):
        areg.ins[f"D{i}"] = Sig(alu, f"R{i}")
    flags.ins.update(ZI=Sig(alu, "Z"), CI=Sig(alu, "CO"), WZ=Sig(ctrl, "WZ"), WC=Sig(ctrl, "WC"))
    vdec = m.inst(vdec_d, label="VIDEO", **{f"{n}{i}": Sig(rf, f"{n}{i}") for n in "XYLK" for i in range(3)})
    rows = []
    lamps = []
    for r in range(8):
        row = m.inst(row_d, label=f"ROW {r}", B=Sig(vdec, f"B{r}"), P=Sig(vdec, f"P{r}"), Q=Sig(vdec, f"Q{r}"),
                     **{f"C{i}": Sig(vdec, f"C{i}") for i in range(8)})
        rows.append(row)
        lamps.append([m.item("Lamp", {"A": Sig(row, f"L{c}")}) for c in range(8)])
    pcd = m.item("NumDisp", {f"D{i}": Sig(pc, f"P{i}") for i in range(8)}, label="PC")
    ad = m.item("NumDisp", {f"D{i}": Sig(areg, f"Q{i}") for i in range(8)}, label="A")
    parts = dict(clk=clk, pc=pc, rom=rom, flags=flags, ctrl=ctrl, areg=areg, rf=rf, bsel=bsel, alu=alu,
                 vdec=vdec, rows=rows, lamps=lamps, up=up, down=down, pad=pad, pcd=pcd, ad=ad)
    return defs, m, parts


# ---------------------------------------------------------------- unit-delay simulator

class Flat:
    def __init__(self, main):
        self.kind, self.ins, self.state = [], [], []
        self.named = {}
        self.ids = {}
        self._flatten(main, {}, "")
        n = len(self.kind)
        self.fan = [[] for _ in range(n)]
        for g, ins in enumerate(self.ins):
            for s in ins:
                if s is not None:
                    self.fan[s].append(g)
        self.val = [0] * n
        self.counter = [0] * n

    def _flatten(self, d, ctx, path):
        if not hasattr(self, "_ctx_of"):
            self._ctx_of = {}
            self._pending = []
        for it in d.items:
            if it.kind in ("PinIn", "PinOut"):
                continue
            if it.kind == "Custom":
                pass
                continue
            if it.kind == "Gamepad":
                for p in ["UP", "DOWN"]:
                    self.ids[(path, id(it), p)] = len(self.kind)
                    self.kind.append("Pad" + p); self.ins.append([])
                continue
            self.ids[(path, id(it), "Q")] = len(self.kind)
            self.kind.append(it.kind)
            self.ins.append(None)
            self._pending.append((it, ctx, path))
            if it.label:
                self.named[path + it.label] = self.ids[(path, id(it), "Q")]
            if it.kind == "Clock":
                self.period = it.extra["period"]
        for n, it in enumerate(d.items):
            if it.kind == "Custom":
                sub_ctx = {}
                sub_path = path + f"{it.label or it.deff.name}@{n}/"
                self._ctx_of[(path, id(it))] = (sub_ctx, sub_path)
                for p in it.deff.pin_ins:
                    sub_ctx[id(p)] = ("lazy", it.ins.get(p.label), ctx, path)
                self._flatten(it.deff, sub_ctx, sub_path)
        if path == "":
            # resolve lazily now that every instance has a context
            def res(sig, ctx, p):
                if sig is None:
                    return None
                it = sig.item
                if it.kind == "PinIn":
                    v = ctx.get(id(it))
                    if v is None:
                        return None
                    _, s2, c2, p2 = v
                    return res(s2, c2, p2)
                if it.kind == "Custom":
                    pout = next(q for q in it.deff.pin_outs if q.label == sig.pin)
                    sc, sp = self._ctx_of[(p, id(it))]
                    return res(pout.ins.get("A"), sc, sp)
                if it.kind == "Gamepad":
                    return self.ids[(p, id(it), sig.pin)]
                return self.ids[(p, id(it), "Q")]
            for it, c, p in self._pending:
                g = self.ids[(p, id(it), "Q")]
                names = PINS.get(it.kind, [])
                self.ins[g] = [res(it.ins.get(nm), c, p) for nm in names]
            self.res = res

    def value(self, sig_item_pin):
        return self.val[sig_item_pin]

    def run(self, ticks, inputs=None, watch=None):
        """inputs: {gate id: value} for buttons; gamepad lines are 1 (released) unless given."""
        inputs = inputs or {}
        val = self.val
        kind, ins, fan = self.kind, self.ins, self.fan
        n = len(kind)
        if not hasattr(self, "active"):
            self.active = set(range(n))
        active = self.active
        for t in range(ticks):
            new = {}
            for g in active:
                k = kind[g]
                x = ins[g]
                v = lambda j: val[x[j]] if x[j] is not None else 0
                if k == "Not": nv = 1 - v(0)
                elif k == "Buf": nv = v(0)
                elif k == "And": nv = v(0) & v(1)
                elif k == "Or": nv = v(0) | v(1)
                elif k == "Xor": nv = v(0) ^ v(1)
                elif k == "And3": nv = v(0) & v(1) & v(2)
                elif k == "Or3": nv = v(0) | v(1) | v(2)
                elif k in ("Lamp", "NumDisp"): continue
                elif k == "Clock": continue
                elif k == "Button": nv = inputs.get(g, 0)
                elif k.startswith("Pad"): nv = inputs.get(g, 1)
                else: raise ValueError(k)
                if nv != val[g]:
                    new[g] = nv
            # clock (counts every tick like the app)
            g = self.clock
            self.counter[g] += 1
            if self.counter[g] >= self.period:
                self.counter[g] = 0
                new[g] = 1 - val[g]
            nxt = set()
            for g, nv in new.items():
                val[g] = nv
                nxt.update(fan[g])
            for g in inputs:
                nxt.add(g)
            nxt.update(g for g in range(n) if kind[g].startswith("Pad"))
            active = nxt
            if watch:
                watch(self)
        self.active = active


def main():
    words, labels = assemble(PONG)
    period = int(sys.argv[1]) if len(sys.argv) > 1 else 30
    defs, m, parts = build(words, period)
    f = Flat(m)
    f.clock = next(g for g, k in enumerate(f.kind) if k == "Clock")
    print("gates:", sum(1 for k in f.kind if k in GATE_H), "total parts:", len(f.kind))
    R = f.res
    pc = [R(Sig(parts["pc"], f"P{i}"), {}, "") for i in range(8)]
    a = [R(Sig(parts["areg"], f"Q{i}"), {}, "") for i in range(8)]
    regs = [[R(Sig(parts["rf"], f"{n}{i}"), {}, "") for i in range(3)] for n in "XYLK"]
    word = lambda bits: sum(f.val[b] << i for i, b in enumerate(bits))
    cpu = Cpu(words)
    press = sys.argv[3] if len(sys.argv) > 3 else ""
    inputs = {}
    if press:
        inputs[R(Sig(parts[press], "Q"), {}, "")] = 1
        cpu.inp = 1 if press == "up" else 2
    # compare after every rising edge (plus settle time) with the emulator
    ok = True
    steps = 0
    loop = labels["loop"]
    frames = 0
    prev_clk = 0
    t = 0
    while frames < int(sys.argv[2] if len(sys.argv) > 2 else 6):
        f.run(1, inputs)
        t += 1
        c = f.val[f.clock]
        if c == 1 and prev_clk == 0:
            # sample just before the next rising edge: run a full period
            pass
        if c == 0 and prev_clk == 1:
            # middle of the cycle after the edge; compare at the falling edge
            cpu.step()
            steps += 1
            hw = (word(pc), word(a), [word(r) for r in regs])
            em = (cpu.pc, cpu.a, [cpu.r[4] & 7, cpu.r[5] & 7, cpu.r[6] & 7, cpu.r[7] & 7])
            if hw != em:
                print(f"MISMATCH at step {steps} tick {t}: hw {hw} emu {em}")
                ok = False
                break
            if cpu.pc == loop:
                frames += 1
        prev_clk = c
    print("ok" if ok else "FAILED", "steps", steps, "ticks", t)




# ---------------------------------------------------------------- project JSON

KIND_SIZE = {"Not": (2, 2), "Buf": (2, 2), "And": (3, 3), "Or": (3, 3), "Xor": (3, 3), "And3": (3, 4), "Or3": (3, 4),
             "PinIn": (3, 2), "PinOut": (3, 2), "Lamp": (2, 2), "Clock": (2, 2), "Button": (2, 2), "NumDisp": (5, 9)}


def size_of(it):
    if it.kind == "Custom":
        d = it.deff
        n = max(len(d.pin_ins), len(d.pin_outs), 1)
        names = in_names(d) + out_names(d)
        name_w = -(-(len(d.name) * 0.45 + 1.5) // 1)
        pin_w = max(len(s) for s in names) * 0.8 + 1
        return (int(min(max(name_w, pin_w, 4), 12) + 0.999), n + 1)
    if it.kind == "Gamepad":
        return (7, 11)
    return KIND_SIZE.get(it.kind, (3, 3))


def srcs_of(it):
    return [s for s in it.ins.values() if s is not None]


def layout_def(d):
    """Columns by logic depth, inputs on the left, outputs on the right."""
    level = {}
    order = [it for it in d.items if it.kind not in ("PinIn", "PinOut")]
    for it in d.pin_ins:
        level[id(it)] = 0
    for _ in range(60):
        changed = False
        for it in order:
            lv = 1 + max([level.get(id(s.item), 0) for s in srcs_of(it)] or [0])
            lv = min(lv, 40)
            if level.get(id(it)) != lv:
                level[id(it)] = lv
                changed = True
        if not changed:
            break
    used = sorted({level[id(it)] for it in order})
    col = {lv: k for k, lv in enumerate(used)}
    widths = {}
    for it in order:
        c = col[level[id(it)]]
        widths[c] = max(widths.get(c, 0), size_of(it)[0])
    xs = {}
    x = 6
    for c in range(len(used)):
        xs[c] = x
        x += widths.get(c, 3) + 4
    ys = {}
    for it in sorted(order, key=lambda it: min([d.items.index(s.item) for s in srcs_of(it)] or [0])):
        c = col[level[id(it)]]
        y = ys.get(c, 0)
        it.x, it.y = xs[c], y
        ys[c] = y + size_of(it)[1] + 1
    for i, it in enumerate(d.pin_ins):
        it.x, it.y = 0, i * 3
    for i, it in enumerate(d.pin_outs):
        it.x, it.y = x + 2, i * 3


def emit_circuit(d):
    comps, wires = [], []
    nid = 1
    for it in d.items:
        it.id = nid
        nid += 1
    for it in d.items:
        c = {"id": it.id, "kind": it.kind, "x": int(it.x), "y": int(it.y)}
        if it.label:
            c["label"] = it.label
        if it.kind == "Custom":
            c["def"] = it.deff.name
        if "period" in it.extra:
            c["period"] = it.extra["period"]
        comps.append(c)
    for it in d.items:
        for pin, s in it.ins.items():
            if s is None:
                continue
            wires.append({"id": nid, "a": {"comp": s.item.id, "pin": s.pin}, "b": {"comp": it.id, "pin": pin}})
            nid += 1
    return {"components": comps, "wires": wires, "next_id": nid}


def place_main(p):
    def at(it, x, y):
        it.x, it.y = x, y
    at(p["clk"], 0, 0)
    at(p["pc"], 6, 0)
    at(p["rom"], 20, 0)
    at(p["ctrl"], 34, 0)
    at(p["flags"], 48, 22)
    at(p["rf"], 6, 22)
    at(p["bsel"], 20, 22)
    at(p["alu"], 34, 22)
    at(p["areg"], 48, 0)
    at(p["pcd"], 6, -12)
    at(p["ad"], 48, -12)
    at(p["up"], 34, 52)
    at(p["down"], 34, 56)
    at(p["pad"], 20, 50)
    at(p["vdec"], 64, 0)
    for r, row in enumerate(p["rows"]):
        at(row, 80, r * 13)
    for r, lamps in enumerate(p["lamps"]):
        for c, l in enumerate(lamps):
            at(l, 96 + c * 3, 30 + r * 3)


def write_project(path, period):
    words, _ = assemble(PONG)
    defs, m, parts = build(words, period)
    for d in defs:
        layout_def(d)
    layout_def(m)
    place_main(parts)
    small = [it for it in m.items if it.kind in ("Not", "Or")]
    for k, it in enumerate(small):
        it.x, it.y = 44 + (k % 2) * 5, 50 + (k // 2) * 4
    proj = {"main": emit_circuit(m), "defs": [{"name": d.name, "description": d.desc, "circuit": emit_circuit(d)} for d in defs]}
    json.dump(proj, open(path, "w", encoding="utf-8"), ensure_ascii=False)
    return proj


if __name__ == "__main__":
    if sys.argv[1] == "json":
        write_project(sys.argv[2], int(sys.argv[3]))
    else:
        main()
