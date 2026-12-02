"""Invented PE headers/import tables only; no machine code or game data."""

import struct
import unittest

from windows_imports import check_windows_imports, pe_imports


def invented_pe(imports=("KERNEL32.dll",), delayed=()):
    data = bytearray(0x1200)
    data[:2] = b"MZ"
    struct.pack_into("<I", data, 0x3c, 0x80)
    data[0x80:0x84] = b"PE\0\0"
    struct.pack_into("<HH", data, 0x84, 0x8664, 1)
    struct.pack_into("<H", data, 0x94, 0xf0)
    struct.pack_into("<H", data, 0x98, 0x20b)
    struct.pack_into("<I", data, 0x98 + 60, 0x200)
    struct.pack_into("<I", data, 0x98 + 108, 16)
    data[0x188:0x190] = b".invent\0"
    struct.pack_into("<IIII", data, 0x190, 0x1000, 0x1000, 0x1000, 0x200)
    name_offset = 0x600
    for index, offset, stride, name_field, names in (
            (1, 0x200, 20, 12, imports), (13, 0x400, 32, 4, delayed)):
        if not names:
            continue
        struct.pack_into("<II", data, 0x98 + 112 + index * 8,
                         offset + 0xe00, (len(names) + 1) * stride)
        for i, name in enumerate(names):
            entry = offset + i * stride
            if index == 13:
                struct.pack_into("<I", data, entry, 1)
            else:
                struct.pack_into("<I", data, entry, 0x1800)
            struct.pack_into("<I", data, entry + name_field, name_offset + 0xe00)
            encoded = name.encode("ascii") + b"\0"
            data[name_offset:name_offset + len(encoded)] = encoded
            name_offset += len(encoded)
    return bytes(data)


class WindowsImportsTests(unittest.TestCase):
    def test_normal_and_delay_imports_use_rvas_not_file_offsets(self):
        data = invented_pe(("KERNEL32.dll", "msvcrt.dll"), ("USER32.dll",))
        self.assertEqual(pe_imports(data), {"KERNEL32.dll", "msvcrt.dll", "USER32.dll"})
        self.assertEqual(check_windows_imports(data, "invented.exe"), pe_imports(data))

    def test_no_imports_is_valid(self):
        self.assertEqual(pe_imports(invented_pe(())), set())

    def test_crt_names_are_rejected_case_insensitively_in_both_tables(self):
        for name in ("VCRUNTIME140.dll", "vcruntime140_1.dll", "vcruntime140d.dll",
                     "MSVCP140.dll", "msvcp140_atomic_wait.dll", "ucrtbase.dll",
                     "ucrtbased.dll", "api-ms-win-crt-runtime-l1-1-0.dll",
                     "ext-ms-win-crt-runtime-l1-1-0.dll"):
            for delayed in (False, True):
                with self.subTest(name=name, delayed=delayed):
                    data = invented_pe((), (name,)) if delayed else invented_pe((name,))
                    with self.assertRaisesRegex(ValueError, "invented.exe imports CRT"):
                        check_windows_imports(data, "invented.exe")

    def test_truncated_images_fail_closed(self):
        data = invented_pe()
        for length in (0, 63, 0x80, 0x98, 0x187, 0x1af, 0x200, len(data) - 1):
            with self.subTest(length=length), self.assertRaises(ValueError):
                pe_imports(data[:length])

    def test_invalid_headers_fail_closed(self):
        for offset, fmt, value in ((0, "<H", 0), (0x80, "<I", 0),
                                   (0x84, "<H", 0x14c), (0x86, "<H", 0),
                                   (0x94, "<H", 100), (0x98, "<H", 0x10b),
                                   (0x98 + 60, "<I", 1), (0x98 + 108, "<I", 17)):
            with self.subTest(offset=offset):
                data = bytearray(invented_pe())
                struct.pack_into(fmt, data, offset, value)
                with self.assertRaises(ValueError):
                    pe_imports(data)

    def test_invalid_import_directories_fail_closed(self):
        for index in (1, 13):
            for rva, size in ((0, 40), (0x1000, 0), (0x1000, 1),
                              (0x5000, 40), (0x1000, 0x2000)):
                with self.subTest(index=index, rva=rva, size=size):
                    data = bytearray(invented_pe())
                    struct.pack_into("<II", data, 0x98 + 112 + index * 8, rva, size)
                    with self.assertRaises(ValueError):
                        pe_imports(data)

    def test_unterminated_import_directories_fail_closed(self):
        for index, size in ((1, 20), (13, 32)):
            data = bytearray(invented_pe(("KERNEL32.dll",), ("USER32.dll",)))
            struct.pack_into("<I", data, 0x98 + 116 + index * 8, size)
            with self.subTest(index=index), self.assertRaisesRegex(ValueError, "Unterminated"):
                pe_imports(data)

    def test_invalid_name_rvas_fail_closed(self):
        for rva in (0, 0x5000):
            data = bytearray(invented_pe())
            struct.pack_into("<I", data, 0x20c, rva)
            with self.subTest(rva=rva), self.assertRaises(ValueError):
                pe_imports(data)

    def test_invalid_dll_names_fail_closed(self):
        for name in (b"\0", b"\xff\0", b"folder/runtime.dll\0", b"bad name.dll\0"):
            data = bytearray(invented_pe())
            data[0x600:0x600 + len(name)] = name
            with self.subTest(name=name), self.assertRaises(ValueError):
                pe_imports(data)
        data[0x600:] = b"x" * (len(data) - 0x600)
        with self.assertRaisesRegex(ValueError, "Unterminated"):
            pe_imports(data)

    def test_legacy_delay_va_descriptors_fail_closed(self):
        data = bytearray(invented_pe((), ("VCRUNTIME140.dll",)))
        struct.pack_into("<I", data, 0x400, 0)
        with self.assertRaisesRegex(ValueError, "Unsupported delay"):
            pe_imports(data)

    def test_header_rvas_are_supported_and_ambiguous_sections_rejected(self):
        data = bytearray(invented_pe())
        data[0x1c0:0x1cb] = b"madeup.dll\0"
        struct.pack_into("<I", data, 0x20c, 0x1c0)
        self.assertEqual(pe_imports(data), {"madeup.dll"})
        struct.pack_into("<I", data, 0x194, 0)
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            pe_imports(data)


if __name__ == "__main__":
    unittest.main()
