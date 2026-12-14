"""KAPI-8: the instruction set of the gate-built CPU, an assembler and an emulator.

Word: 16 bits = op(4) | r(3) | I(1) | imm(8)
B operand = imm if I else R[r]
"""

OPS = {
    "NOP": 0, "LD": 1, "ADD": 2, "SUB": 3, "CMP": 4, "AND": 5, "OR": 6, "ST": 7,
    "IN": 8, "JMP": 9, "JZ": 10, "JNZ": 11, "JC": 12, "JNC": 13,
}
JUMPS = {"JMP", "JZ", "JNZ", "JC", "JNC"}


def assemble(src):
    lines = []
    labels = {}
    for raw in src.splitlines():
        s = raw.split(";")[0].strip()
        if not s:
            continue
        while ":" in s:
            lab, s = s.split(":", 1)
            labels[lab.strip()] = len(lines)
            s = s.strip()
        if s:
            lines.append(s)
    words = []
    for s in lines:
        parts = s.replace(",", " ").split()
        op = parts[0].upper()
        arg = parts[1] if len(parts) > 1 else None
        r, i, imm = 0, 0, 0
        if op in JUMPS:
            imm, i = labels[arg], 1
        elif op == "ST":
            r = int(arg[1:])
        elif op in ("NOP", "IN"):
            pass
        else:
            if arg.upper().startswith("R"):
                r = int(arg[1:])
            else:
                i, imm = 1, int(arg.lstrip("#"), 0) & 0xFF
        words.append(OPS[op] << 12 | r << 9 | i << 8 | imm)
    return words, labels


class Cpu:
    def __init__(self, words):
        self.rom = words
        self.pc = 0
        self.a = 0
        self.r = [0] * 8
        self.z = 0
        self.c = 0
        self.inp = 0
        self.steps = 0

    def step(self):
        w = self.rom[self.pc] if self.pc < len(self.rom) else 0
        op, r, i, imm = w >> 12, (w >> 9) & 7, (w >> 8) & 1, w & 0xFF
        b = imm if i else self.r[r]
        npc = (self.pc + 1) & 0xFF
        a = self.a
        if op == 1:
            self.a = b; self.z = int(b == 0)
        elif op in (2, 3, 4):
            if op == 2:
                s = a + b
            else:
                s = a + (b ^ 0xFF) + 1
            res = s & 0xFF
            self.c = s >> 8
            self.z = int(res == 0)
            if op != 4:
                self.a = res
        elif op == 5:
            self.a = a & b; self.z = int(self.a == 0)
        elif op == 6:
            self.a = a | b; self.z = int(self.a == 0)
        elif op == 7:
            self.r[r] = a
        elif op == 8:
            self.a = self.inp; self.z = int(self.a == 0)
        elif op == 9 or (op == 10 and self.z) or (op == 11 and not self.z) or (op == 12 and self.c) or (op == 13 and not self.c):
            npc = imm
        self.pc = npc
        self.steps += 1


PONG = """
; R2 dx, R3 dy, R4 ball x (0-7), R5 ball y (0-7), R6 left paddle top, R7 right paddle top
; R1 frame counter. Paddles are 3 lamps tall, in columns 0 and 7.
start:
    LD #3
    ST R4
    ST R5
    LD #1
    ST R2
    ST R3
    LD #2
    ST R6
    ST R7
loop:
; --- left paddle: buttons (bit 0 up, bit 1 down)
    IN
    AND #1
    JZ pdown
    LD R6
    JZ pdown
    SUB #1
    ST R6
pdown:
    IN
    AND #2
    JZ ai
    LD R6
    CMP #5
    JC ai
    ADD #1
    ST R6
; --- right paddle follows the ball, every other frame
ai:
    LD R1
    ADD #1
    ST R1
    AND #1
    JZ ball
    LD R7
    ADD #1
    CMP R5
    JZ ball
    JC aiup
    LD R7
    CMP #5
    JC ball
    ADD #1
    ST R7
    JMP ball
aiup:
    LD R7
    JZ ball
    SUB #1
    ST R7
; --- ball: bounce off the top and bottom
ball:
    LD R5
    ADD R3
    ST R5
    JZ flipy
    CMP #7
    JNZ movex
flipy:
    LD #0
    SUB R3
    ST R3
movex:
    LD R4
    ADD R2
    ST R4
    JZ serve
    CMP #7
    JZ serve
; next to the left paddle and moving left?
    CMP #1
    JNZ right
    LD R2
    CMP #1
    JZ wait
    LD R5
    SUB R6
    CMP #3
    JC wait
    LD #1
    ST R2
    JMP wait
; next to the right paddle and moving right?
right:
    CMP #6
    JNZ wait
    LD R2
    CMP #1
    JNZ wait
    LD R5
    SUB R7
    CMP #3
    JC wait
    LD #255
    ST R2
    JMP wait
; missed: serve again from the middle, towards the player who missed
serve:
    LD #0
    SUB R2
    ST R2
    LD #3
    ST R4
    LD R1
    AND #7
    ST R5
; --- slow the frame down
wait:
    LD #12
wloop:
    SUB #1
    JNZ wloop
    JMP loop
"""


def show(cpu):
    rows = []
    for y in range(8):
        row = ""
        for x in range(8):
            on = (x == cpu.r[4] and y == cpu.r[5]) or (x == 0 and 0 <= y - cpu.r[6] < 3) or (x == 7 and 0 <= y - cpu.r[7] < 3)
            row += "#" if on else "."
        rows.append(row)
    return rows


if __name__ == "__main__":
    words, labels = assemble(PONG)
    print(len(words), "words")
    cpu = Cpu(words)
    loop = labels["loop"]
    frames = 0
    last = 0
    per = []
    while frames < 60:
        cpu.step()
        if cpu.pc == loop:
            per.append(cpu.steps - last)
            last = cpu.steps
            frames += 1
            if frames in (1, 2, 3, 30):
                print(f"frame {frames} ball ({cpu.r[4]},{cpu.r[5]}) p1 {cpu.r[6]} p2 {cpu.r[7]}")
                print("\n".join(show(cpu)))
    print("instructions per frame:", min(per[1:]), "-", max(per[1:]))
