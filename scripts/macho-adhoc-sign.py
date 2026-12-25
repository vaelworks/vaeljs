#!/usr/bin/env python3
"""Append an ad-hoc Apple Mach-O LC_CODE_SIGNATURE (SHA-256) to a 64-bit Mach-O binary.

Idempotent: exits 0 without modifying the file if LC_CODE_SIGNATURE is already present
or if the input is not a 64-bit Mach-O binary.

Used by scripts/blood-zig-cc.sh for x86_64-macos cross-builds on Linux, where Zig's
Mach-O linker does not emit LC_CODE_SIGNATURE by default (unlike aarch64-macos) and
Blood 0.0.19 falls back to /usr/bin/codesign when LC_CODE_SIGNATURE is absent.
"""
import hashlib
import os
import struct
import sys

MH_MAGIC_64 = 0xFEEDFACF
MH_EXECUTE = 2
CPU_TYPE_ARM64 = 0x0100000C
LC_SEGMENT_64 = 0x19
LC_CODE_SIGNATURE = 0x1D

CSMAGIC_EMBEDDED_SIGNATURE = 0xFADE0CC0
CSMAGIC_CODEDIRECTORY = 0xFADE0C02
CS_ADHOC = 0x00000002
CS_LINKER_SIGNED = 0x00020000
CS_EXECSEG_MAIN_BINARY = 0x00000001
CS_HASHTYPE_SHA256 = 2


def align_up(val: int, align: int) -> int:
    return (val + align - 1) & ~(align - 1)


def sign_macho(path: str) -> None:
    with open(path, "rb") as f:
        data = bytearray(f.read())

    if len(data) < 32:
        return
    magic, cputype, _cpusubtype, filetype, ncmds, sizeofcmds, _flags, _reserved = (
        struct.unpack_from("<IIIIIIII", data, 0)
    )
    if magic != MH_MAGIC_64:
        return

    page_shift = 14 if cputype == CPU_TYPE_ARM64 else 12
    page_size = 1 << page_shift

    off = 32
    linkedit_off = None
    linkedit_fileoff = 0
    linkedit_vmsize = 0
    text_fileoff = 0
    text_filesize = 0
    min_section_off = len(data)

    for _ in range(ncmds):
        cmd, cmdsize = struct.unpack_from("<II", data, off)
        if cmd == LC_CODE_SIGNATURE:
            return
        if cmd == LC_SEGMENT_64:
            segname = bytes(data[off + 8 : off + 24]).split(b"\x00", 1)[0]
            _vmaddr, vmsize, fileoff, filesize = struct.unpack_from("<QQQQ", data, off + 24)
            nsects = struct.unpack_from("<I", data, off + 64)[0]
            if segname == b"__LINKEDIT":
                linkedit_off = off
                linkedit_fileoff = fileoff
                linkedit_vmsize = vmsize
            elif segname == b"__TEXT":
                text_fileoff = fileoff
                text_filesize = filesize
            sect_off = off + 72
            for _ in range(nsects):
                s_offset = struct.unpack_from("<I", data, sect_off + 48)[0]
                if 0 < s_offset < min_section_off:
                    min_section_off = s_offset
                sect_off += 80
        off += cmdsize

    if linkedit_off is None:
        raise RuntimeError(f"{path}: missing __LINKEDIT segment")

    lc_end = 32 + sizeofcmds
    if lc_end + 16 > min_section_off:
        raise RuntimeError(
            f"{path}: insufficient header padding ({min_section_off - lc_end} bytes) for LC_CODE_SIGNATURE"
        )

    dataoff = align_up(len(data), 16)
    if dataoff > len(data):
        data.extend(b"\x00" * (dataoff - len(data)))

    ident = os.path.basename(path).encode("utf-8") + b"\x00"
    n_code_slots = (dataoff + page_size - 1) // page_size
    ident_offset = 88
    hash_offset = ident_offset + len(ident)
    cd_length = hash_offset + n_code_slots * 32
    superblob_length = 12 + 8 + cd_length
    datasize = align_up(superblob_length, 16)

    # Patch Mach-O header, __LINKEDIT, and LC_CODE_SIGNATURE before hashing pages.
    struct.pack_into("<II", data, 16, ncmds + 1, sizeofcmds + 16)
    struct.pack_into("<IIII", data, lc_end, LC_CODE_SIGNATURE, 16, dataoff, datasize)

    new_linkedit_filesize = (dataoff + datasize) - linkedit_fileoff
    new_linkedit_vmsize = max(linkedit_vmsize, align_up(new_linkedit_filesize, page_size))
    struct.pack_into("<Q", data, linkedit_off + 32, new_linkedit_vmsize)
    struct.pack_into("<Q", data, linkedit_off + 48, new_linkedit_filesize)

    hashes = bytearray()
    for i in range(n_code_slots):
        start = i * page_size
        end = min(start + page_size, dataoff)
        hashes.extend(hashlib.sha256(data[start:end]).digest())

    exec_flags = CS_EXECSEG_MAIN_BINARY if filetype == MH_EXECUTE else 0
    cd_header = struct.pack(
        ">IIIIIIIIIbbbbIIIIQQQQ",
        CSMAGIC_CODEDIRECTORY,
        cd_length,
        0x20400,
        CS_ADHOC | CS_LINKER_SIGNED,
        hash_offset,
        ident_offset,
        0,  # nSpecialSlots
        n_code_slots,
        dataoff & 0xFFFFFFFF,
        32,  # hashSize (SHA-256)
        CS_HASHTYPE_SHA256,
        0,  # platform
        page_shift,
        0,  # spare2
        0,  # scatterOffset
        0,  # teamOffset
        0,  # spare3
        0 if dataoff <= 0xFFFFFFFF else dataoff,  # codeLimit64
        text_fileoff,
        text_filesize,
        exec_flags,
    )

    superblob = (
        struct.pack(">IIIII", CSMAGIC_EMBEDDED_SIGNATURE, superblob_length, 1, 0, 20)
        + cd_header
        + ident
        + hashes
    )
    if len(superblob) < datasize:
        superblob += b"\x00" * (datasize - len(superblob))

    data.extend(superblob)

    tmp = f"{path}.sign.{os.getpid()}.tmp"
    with open(tmp, "wb") as f:
        f.write(data)
    os.chmod(tmp, os.stat(path).st_mode)
    os.replace(tmp, path)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: macho-adhoc-sign.py <mach-o-path>")
    sign_macho(sys.argv[1])
