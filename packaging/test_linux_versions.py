"""Invented ELF headers/version tables only; no executable code or game data."""

import struct
import unittest

from linux_versions import MAX_GLIBC, check_linux_versions, elf_version_needs


def invented_elf(libraries=(("libc.so.6", ("GLIBC_2.2.5", "GLIBC_2.35")),), weak=False):
    strings = bytearray(b"\0")

    def string(value):
        offset = len(strings)
        strings.extend(value.encode("ascii") + b"\0")
        return offset

    needs = bytearray()
    for i, (library, versions) in enumerate(libraries):
        size = 16 + len(versions) * 16
        needs.extend(struct.pack("<HHIII", 1, len(versions), string(library), 16,
                                 size if i < len(libraries) - 1 else 0))
        for j, version in enumerate(versions):
            needs.extend(struct.pack("<IHHII", 0, 2 if weak else 0, j + 2,
                                     string(version), 16 if j < len(versions) - 1 else 0))
    data = bytearray(0x200)
    data[:7] = b"\x7fELF\x02\x01\x01"
    struct.pack_into("<HHI", data, 16, 3, 62, 1)
    struct.pack_into("<Q", data, 40, 64)
    struct.pack_into("<H", data, 52, 64)
    struct.pack_into("<HH", data, 58, 64, 3)
    data.extend(strings)
    data.extend(b"\0" * (-len(data) % 16))
    needs_offset = len(data)
    data.extend(needs)
    struct.pack_into("<IIQQQQIIQQ", data, 128, 0, 3, 0, 0, 0x200, len(strings), 0, 0, 1, 0)
    struct.pack_into("<IIQQQQIIQQ", data, 192, 0, 0x6ffffffe, 0, 0,
                     needs_offset, len(needs), 1, len(libraries), 8, 0)
    return bytes(data)


def needs_offset(data):
    return struct.unpack_from("<Q", data, 192 + 24)[0]


class LinuxVersionsTests(unittest.TestCase):
    def test_reads_multiple_libraries_and_weak_needs(self):
        libraries = (("libc.so.6", ("GLIBC_2.2.5", "GLIBC_2.35")),
                     ("libpthread.so.0", ("GLIBC_2.3.2",)))
        data = invented_elf(libraries, weak=True)
        self.assertEqual(elf_version_needs(data), {"GLIBC_2.2.5", "GLIBC_2.35", "GLIBC_2.3.2"})
        self.assertEqual(check_linux_versions(data, "invented"), MAX_GLIBC)

    def test_compares_versions_numerically(self):
        data = invented_elf((("libc.so.6", ("GLIBC_2.9", "GLIBC_2.34")),))
        self.assertEqual(check_linux_versions(data, "invented"), (2, 34))

    def test_auxiliary_lists_can_follow_all_library_headers(self):
        data = bytearray(invented_elf((("libc.so.6", ("GLIBC_2.35",)),
                                      ("libm.so.6", ("GLIBC_2.2.5",)))))
        offset = needs_offset(data)
        first, first_aux = data[offset:offset + 16], data[offset + 16:offset + 32]
        second, second_aux = data[offset + 32:offset + 48], data[offset + 48:offset + 64]
        data[offset:offset + 64] = first + second + first_aux + second_aux
        struct.pack_into("<II", data, offset + 8, 32, 16)
        struct.pack_into("<I", data, offset + 16 + 8, 32)
        self.assertEqual(check_linux_versions(data, "invented"), MAX_GLIBC)

    def test_rejects_newer_glibc_including_weak_needs(self):
        for version in ("GLIBC_2.36", "GLIBC_2.39", "GLIBC_2.100", "GLIBC_3.0"):
            for weak in (False, True):
                with self.subTest(version=version, weak=weak):
                    data = invented_elf((("libc.so.6", (version,)),), weak=weak)
                    with self.assertRaisesRegex(ValueError, "above maximum GLIBC_2.35"):
                        check_linux_versions(data, "invented")

    def test_rejects_cpp_runtime_versions_in_any_library(self):
        for version in ("GLIBCXX_3.4", "CXXABI_1.3"):
            data = invented_elf((("libc.so.6", ("GLIBC_2.35",)),
                                 ("libstdc++.so.6", (version,))))
            with self.subTest(version=version), self.assertRaisesRegex(ValueError, r"C\+\+ runtime"):
                check_linux_versions(data, "invented")

    def test_rejects_unknown_glibc_versions_and_missing_glibc(self):
        for version in ("GLIBC_PRIVATE", "GLIBC_ABI_DT_RELR", "GLIBC_invalid", "OTHER_1.0"):
            data = invented_elf((("libc.so.6", (version,)),))
            with self.subTest(version=version), self.assertRaises(ValueError):
                check_linux_versions(data, "invented")

    def test_truncated_images_fail_closed(self):
        data = invented_elf()
        for length in (0, 63, 127, 191, 255, 0x200, len(data) - 1):
            with self.subTest(length=length), self.assertRaises(ValueError):
                elf_version_needs(data[:length])

    def test_invalid_headers_and_sections_fail_closed(self):
        for offset, fmt, value in ((0, "<I", 0), (4, "<B", 1), (5, "<B", 2),
                                   (6, "<B", 0), (16, "<H", 1), (18, "<H", 183),
                                   (20, "<I", 0), (40, "<Q", 0), (52, "<H", 1),
                                   (58, "<H", 1), (60, "<H", 0), (60, "<H", 100),
                                   (192 + 4, "<I", 0), (192 + 24, "<Q", 99999),
                                   (192 + 40, "<I", 3), (192 + 40, "<I", 0),
                                   (192 + 44, "<I", 0), (192 + 44, "<I", 2),
                                   (128 + 4, "<I", 1), (128 + 32, "<Q", 0)):
            data = bytearray(invented_elf())
            struct.pack_into(fmt, data, offset, value)
            with self.subTest(offset=offset, value=value), self.assertRaises(ValueError):
                elf_version_needs(data)

    def test_invalid_record_and_auxiliary_chains_fail_closed(self):
        # Offsets are relative to a two-auxiliary verneed record.
        for offset, fmt, value in ((0, "<H", 2), (2, "<H", 0), (2, "<H", 3),
                                   (8, "<I", 0), (8, "<I", 99999), (12, "<I", 16),
                                   (16 + 12, "<I", 0), (16 + 12, "<I", 1),
                                   (16 + 12, "<I", 99999), (32 + 12, "<I", 16)):
            data = bytearray(invented_elf())
            struct.pack_into(fmt, data, needs_offset(data) + offset, value)
            with self.subTest(offset=offset, value=value), self.assertRaises(ValueError):
                elf_version_needs(data)
        data = bytearray(invented_elf((("libc.so.6", ("GLIBC_2.35",)),
                                      ("libm.so.6", ("GLIBC_2.2.5",)))))
        struct.pack_into("<I", data, needs_offset(data) + 12, 0)
        with self.assertRaisesRegex(ValueError, "chain"):
            elf_version_needs(data)

    def test_invalid_string_offsets_and_strings_fail_closed(self):
        for offset in (4, 16 + 8):
            for index in (0, 99999):
                data = bytearray(invented_elf())
                struct.pack_into("<I", data, needs_offset(data) + offset, index)
                with self.subTest(offset=offset, index=index), self.assertRaises(ValueError):
                    elf_version_needs(data)
        for replacement in (b"\xff", b"\0"):
            data = bytearray(invented_elf())
            data[0x201:0x202] = replacement
            with self.subTest(replacement=replacement), self.assertRaises(ValueError):
                elf_version_needs(data)
        data = bytearray(invented_elf())
        string_size = struct.unpack_from("<Q", data, 128 + 32)[0]
        data[0x200 + string_size - 1] = ord("x")
        with self.assertRaisesRegex(ValueError, "Unterminated"):
            elf_version_needs(data)


if __name__ == "__main__":
    unittest.main()
