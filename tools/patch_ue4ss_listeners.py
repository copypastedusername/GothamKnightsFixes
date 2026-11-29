"""Patch UE4SS.dll (v3.0.1, sha below) for the Gotham Knights WB fork of UE 4.25.

Stock UE 4.25 FUObjectArray (as UE4SS assumes):
    +0xE0 TArray<FUObjectCreateListener*> UObjectCreateListeners
    +0xF0 TArray<FUObjectDeleteListener*> UObjectDeleteListeners
Gotham Knights (measured live; ObjAvailableList is a plain TArray<int32> at +0x58):
    +0x68 UObjectCreateListeners
    +0x78 UObjectDeleteListeners

All UE4SS code touching those arrays sits in the Add/Remove{Create,Delete}Listener
functions at RVA 0x526480..0x527100 (v3.0.1). Every displacement / add-immediate
0xE0..0xFF there that is not stack-relative is rewritten to (value - 0x78).

usage: python patch_ue4ss_listeners.py <UE4SS.dll> [--write]
"""
import hashlib
import shutil
import struct
import sys

import capstone
import pefile
from capstone import x86

DELTA = 0x78
LISTENER_RANGE = range(0xE0, 0x100)
REGION = (0x526480, 0x527100)
EXPECTED_SITES = 20
V301_SHA256_PREFIX = None  # filled after first verified run if needed


def find_sites(pe):
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
    md.detail = True
    start, end = REGION
    sites = []
    for ins in md.disasm(pe.get_data(start, end - start), start):
        for op in ins.operands:
            val = None
            if (op.type == x86.X86_OP_MEM and op.mem.disp in LISTENER_RANGE
                    and op.mem.base not in (x86.X86_REG_RSP, x86.X86_REG_RBP, 0)):
                val = op.mem.disp
            elif (op.type == x86.X86_OP_IMM and ins.mnemonic == "add"
                  and ins.operands[0].type == x86.X86_OP_REG
                  and ins.operands[0].reg not in (x86.X86_REG_RSP, x86.X86_REG_RBP)
                  and op.imm in LISTENER_RANGE):
                val = op.imm
            if val is not None:
                sites.append((ins, val))
    return sites


def main():
    path = sys.argv[1]
    write = "--write" in sys.argv
    data = bytearray(open(path, "rb").read())
    print("sha256", hashlib.sha256(data).hexdigest())
    pe = pefile.PE(data=bytes(data), fast_load=True)
    sites = find_sites(pe)
    for ins, val in sites:
        print(f"  {ins.address:#x}: {ins.mnemonic} {ins.op_str}   {val:#x} -> {val - DELTA:#x}")
    if len(sites) != EXPECTED_SITES:
        raise SystemExit(f"expected {EXPECTED_SITES} sites, found {len(sites)}; wrong UE4SS build?")
    for ins, val in sites:
        enc = bytes(ins.bytes)
        for fmt, width in (("<I", 4), ("<B", 1)):
            pos = enc.rfind(struct.pack(fmt, val))
            if pos >= 0:
                off = pe.get_offset_from_rva(ins.address) + pos
                data[off:off + width] = struct.pack(fmt, val - DELTA)
                break
        else:
            raise SystemExit(f"cannot locate immediate in {ins.address:#x}")
    # re-verify
    pe2 = pefile.PE(data=bytes(data), fast_load=True)
    left = find_sites(pe2)
    print(f"sites remaining after patch: {len(left)}")
    if write:
        shutil.copy2(path, path + ".orig")
        open(path, "wb").write(data)
        print("written; original saved as .orig")


if __name__ == "__main__":
    main()
