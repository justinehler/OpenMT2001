"""Check ELF64 x86-64 version needs without binutils or executing the binary."""

import re
import struct


# Ubuntu 22.04 is the Linux packaging build environment; Debian 12 is newer.
MAX_GLIBC = (2, 35)


def elf_version_needs(data):
    """Return all version needs, including weak ones, from SHT_GNU_verneed.

    Section links locate the dynamic string table, so section names and virtual
    addresses are unnecessary. Stripping symbols preserves these sections.
    Missing or malformed version metadata fails closed for our dynamic binaries.
    """
    def require(offset, size):
        if offset < 0 or size < 0 or offset + size > len(data):
            raise ValueError("Truncated ELF data")

    def unpack(fmt, offset):
        require(offset, struct.calcsize(fmt))
        return struct.unpack_from(fmt, data, offset)

    require(0, 64)
    if data[:7] != b"\x7fELF\x02\x01\x01":
        raise ValueError("Expected a little-endian ELF64 executable")
    kind, machine, version = unpack("<HHI", 16)
    header_size, = unpack("<H", 52)
    if kind not in (2, 3) or machine != 62 or version != 1 or header_size != 64:
        raise ValueError("Expected an ELF64 x86-64 executable")
    sections, = unpack("<Q", 40)
    stride, count = unpack("<HH", 58)
    if sections < 64 or stride != 64 or not count:
        raise ValueError("Missing or unsupported ELF section headers")
    require(sections, stride * count)

    def section(index):
        if not 0 <= index < count:
            raise ValueError("Invalid ELF section link")
        fields = unpack("<IIQQQQIIQQ", sections + index * stride)
        return fields[1], fields[4], fields[5], fields[6], fields[7]

    needs = [section(i) for i in range(count) if section(i)[0] == 0x6ffffffe]
    if len(needs) != 1:
        raise ValueError("Expected one ELF version-needs section")
    _, start, size, link, records = needs[0]
    require(start, size)
    string_type, strings, string_size, _, _ = section(link)
    if string_type != 3 or not string_size:
        raise ValueError("Invalid ELF version string table")
    require(strings, string_size)
    if data[strings] != 0 or not records or records > size // 16:
        raise ValueError("Invalid ELF version-needs metadata")

    def name(index):
        if not 0 < index < string_size:
            raise ValueError("Invalid ELF version string offset")
        end = data.find(b"\0", strings + index, strings + string_size)
        if end < 0:
            raise ValueError("Unterminated ELF version string")
        try:
            result = data[strings + index:end].decode("ascii")
        except UnicodeDecodeError as error:
            raise ValueError("Non-ASCII ELF version string") from error
        if not result:
            raise ValueError("Empty ELF version string")
        return result

    names = set()
    entries = []
    record = start
    for i in range(records):
        if record + 16 > start + size:
            raise ValueError("Truncated ELF version-needs record")
        revision, auxiliaries, library, aux, following = unpack("<HHIII", record)
        entries.append(record)
        name(library)
        if revision != 1 or not auxiliaries or aux < 16:
            raise ValueError("Invalid ELF version-needs record")
        if (i == records - 1) != (following == 0):
            raise ValueError("Invalid ELF version-needs chain")
        end = record + following if following else start + size
        if end > start + size or end < record + 16:
            raise ValueError("Invalid ELF version-needs extent")
        auxiliary = record + aux
        for j in range(auxiliaries):
            # Linkers may put all Verneed headers before their Vernaux lists;
            # vn_next does not bound the current header's auxiliary data.
            if auxiliary + 16 > start + size:
                raise ValueError("Truncated ELF version auxiliary")
            entries.append(auxiliary)
            # Flags include VER_FLG_WEAK: weak needs still affect the loader.
            _, _, _, version_name, next_aux = unpack("<IHHII", auxiliary)
            names.add(name(version_name))
            if (j == auxiliaries - 1) != (next_aux == 0) or (next_aux and next_aux < 16):
                raise ValueError("Invalid ELF version auxiliary chain")
            auxiliary += next_aux
        record = end
    entries.sort()
    if any(left + 16 > right for left, right in zip(entries, entries[1:])):
        raise ValueError("Overlapping ELF version-needs entries")
    return names


def check_linux_versions(data, label):
    """Reject newer glibc and any dependency on the C++ runtime's versions."""
    names = elf_version_needs(data)
    glibc = []
    for name in sorted(names):
        if name.startswith(("GLIBCXX_", "CXXABI_")):
            raise ValueError(f"{label} needs unexpected C++ runtime version {name}")
        if name.startswith("GLIBC_"):
            match = re.fullmatch(r"GLIBC_(\d+(?:\.\d+)+)", name)
            if not match:
                raise ValueError(f"{label} needs unsupported glibc version {name}")
            version = tuple(map(int, match[1].split(".")))
            if version > MAX_GLIBC:
                maximum = ".".join(map(str, MAX_GLIBC))
                raise ValueError(f"{label} needs {name}, above maximum GLIBC_{maximum}")
            glibc.append(version)
    if not glibc:
        raise ValueError(f"{label} has no GLIBC version needs")
    return max(glibc)
