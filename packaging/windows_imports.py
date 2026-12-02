"""Check PE32+ x86-64 package imports without Windows tools or executing code.

Layout: https://learn.microsoft.com/en-us/windows/win32/debug/pe-format
Only normal and delay-load import names are inspected, not LoadLibrary calls.
"""

import struct


def pe_details(data):
    """Return subsystem and DLL names; reject malformed PE32+ input."""
    def require(offset, size):
        if offset < 0 or size < 0 or offset + size > len(data):
            raise ValueError("Truncated PE data")

    def unpack(fmt, offset):
        require(offset, struct.calcsize(fmt))
        return struct.unpack_from(fmt, data, offset)

    require(0, 64)
    if data[:2] != b"MZ":
        raise ValueError("Missing DOS signature")
    pe, = unpack("<I", 0x3c)
    require(pe, 24)
    if data[pe:pe + 4] != b"PE\0\0":
        raise ValueError("Missing PE signature")
    machine, count = unpack("<HH", pe + 4)
    optional_size, = unpack("<H", pe + 20)
    optional = pe + 24
    require(optional, optional_size)
    if machine != 0x8664 or optional_size < 112 or unpack("<H", optional)[0] != 0x20b:
        raise ValueError("Expected a PE32+ x86-64 executable")
    subsystem, = unpack("<H", optional + 68)
    directory_count, = unpack("<I", optional + 108)
    if directory_count > (optional_size - 112) // 8:
        raise ValueError("Data directories exceed optional header")
    headers_size, = unpack("<I", optional + 60)
    sections = optional + optional_size
    require(sections, count * 40)
    if not count or headers_size < sections + count * 40:
        raise ValueError("Invalid PE section headers")
    require(0, headers_size)
    ranges = [(0, headers_size, 0)]
    for i in range(count):
        _, rva, raw_size, raw = unpack("<IIII", sections + 40 * i + 8)
        require(raw, raw_size)
        if raw_size:
            ranges.append((rva, rva + raw_size, raw))

    def locate(rva, size):
        matches = [(raw + rva - start, raw + end - start)
                   for start, end, raw in ranges if start <= rva and rva + size <= end]
        if len(matches) != 1:
            raise ValueError("Unmapped or ambiguous PE RVA")
        return matches[0]

    def dll_name(rva):
        if not rva:
            raise ValueError("Missing import DLL name")
        offset, end = locate(rva, 1)
        terminator = data.find(b"\0", offset, end)
        if terminator < 0:
            raise ValueError("Unterminated import DLL name")
        try:
            name = data[offset:terminator].decode("ascii")
        except UnicodeDecodeError as error:
            raise ValueError("Non-ASCII import DLL name") from error
        if not name or any(ord(c) < 33 or ord(c) > 126 or c in "/\\:" for c in name):
            raise ValueError("Invalid import DLL name")
        return name

    names = set()
    for index, stride, name_offset in ((1, 20, 12), (13, 32, 4)):
        if index >= directory_count:
            continue
        rva, size = unpack("<II", optional + 112 + index * 8)
        if not rva and not size:
            continue
        if not rva or size < stride:
            raise ValueError("Invalid import directory")
        offset, _ = locate(rva, size)
        for entry in range(offset, offset + size - stride + 1, stride):
            if not any(data[entry:entry + stride]):
                break
            # Modern x64 delay descriptors contain RVAs. Reject legacy VA
            # descriptors rather than silently overlooking their imports.
            if index == 13 and unpack("<I", entry)[0] != 1:
                raise ValueError("Unsupported delay import attributes")
            names.add(dll_name(unpack("<I", entry + name_offset)[0]))
        else:
            raise ValueError("Unterminated import directory")
    return subsystem, names


def pe_imports(data):
    """Return DLL names from normal and delay imports."""
    return pe_details(data)[1]


def check_windows_gui(data, label):
    """The shipped game must double-click without allocating a console."""
    subsystem, _ = pe_details(data)
    if subsystem != 2:
        raise ValueError(f"{label} PE subsystem {subsystem}; expected 2 (Windows GUI)")
    return subsystem


def check_windows_imports(data, label):
    """Reject CRT redistributables; Windows' legacy msvcrt.dll is allowed."""
    names = pe_imports(data)
    forbidden = sorted(name for name in names if name.lower().startswith(
        ("vcruntime", "msvcp", "ucrtbase", "api-ms-win-crt-", "ext-ms-win-crt-")))
    if forbidden:
        raise ValueError(f"{label} imports CRT redistributable DLLs: {', '.join(forbidden)}")
    return names
