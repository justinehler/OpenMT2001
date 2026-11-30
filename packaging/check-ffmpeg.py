#!/usr/bin/env python3
"""Decode authored synthetic media with the same output modes as the game.

Fixtures were generated with FFmpeg lavfi color=red (32x32, 25 fps), anullsrc
(44.1 kHz stereo), and sine=440 Hz (22.05 kHz mono), each 0.12 seconds.
They contain no original game material. MPEG-PS carries MPEG-1 video/MP2;
ASF carries WMA v2. zlib/base64 keeps these tiny fixtures in a text file.
"""
import base64
from pathlib import Path
import subprocess
import sys
import tempfile
import zlib

FIXTURES = {
    ".mpg": (
        "eJxjYGDcpcjAyMC4cLYsAwPjbgYeIINF8f+DB88OHFAAijxgKDFkYK7eKMjAHD8RyN/MxKAg/P//AwkgewcDB4MD"
        "kGZg4P//A0gzCn8SWao/c3/BTq8gJSCfCY3PwBD+/0cDSKFQ5QGQPIRiYJiOTXgfexL//1EwCkbBKBgFo2AUUB8A"
        "69kDLJKKDMwlrP//OrCEGucqRalwrVq16vf7fVD0fO/76mtHN+ZEy9tlhx0/m33v+97XSTe26fbPN12d/Gzr++p7"
        "X4GSYsfPz7q68XPU973vq4CS3cnPz2bd+Lm2GqgaKHl04+dnW3NqrgGNugeUTLrx83PUNrvsOKBqkGROzc+10fKm"
        "64Gq1wIlt9nVXFvbP+s6JRYzMPz/6wTxjws+/5yfharxM6qb7FBtfX4W1UM/UZ083xTVUc9Q/VtznSKrRz006iE6"
        "ewjUDGe+PdoMHwWjYFgCAGZi7J4="
    ),
    ".wma": (
        "eJwzUNtU2pd2XnDZTYZVDEnnct4wMoABKxAzMi28s7rHfeV5wb4nDAd4FIJTMxiwg3l8UEaD3dV7G+cyQg1hMNB7"
        "DWYWaAiB+TI8EHEmkFIeCGb4wsiwlXl/vB7InscQe/Sg+gUvXV69CyT+DCLOBhZ1WHLhEvvjS4LTPzAsOBm3IiAJ"
        "qpqRQYMhnMGXQZ/BlSGPIZkhnyGFIRPISmcIZkhlKAFCCK8YrFqKwYchkaGMIY3BjMGIQY/BGIgNGQyAkIFhIvud"
        "7duR7C2C2uAwL/OHb/R5wRV/GRriY1y0A84e3t+feF6wexMw9LY8UoCFhwwQc4BdBAKJwPBQCgMFDgPDcyYBBi6o"
        "a8Hkc6bnTECmQ9DFNlnDC4KLlwD9xOzxLQVqkiOaOCM49MSB/gT5JQXox3KgfxSAvk4F+zYRyHZkKAWz84HsMAYL"
        "aIgnMpqhxfUmHuyxCYs9RsYmYBTEdjGDODEMzZBo5XjOBInI50yH/zswMBjNWaxxqghE1Nuf/vTnv/1pxroKfsbK"
        "9ebP/lxNDrMteL556Vz9h+KCBjnnp17+x9l/9P7JHcrXhe7ZfH3PGN4gz/gSiF8DcUyDuNDNGNfUmP/qO9rWGj6U"
        "Tn7deOle3sb/Oqy//7y96S7/vuvO9mNbj/zN/XT56y75oH/tVy51CXtp+Gos1HQSmqKwBAoncDIgIaYkBEh84DcK"
        "RgGpgJEJnu69wOn+GCjd22Q2em63K/lZw9rHYMN+jMGoh20WU1LcQDt2FIwCKgFGZni6r0CkewZeVU0vb0Hn5+fn"
        "BzQE/bv/G1jumzf8eLmcMWH3PaZiBjmmGgY55u8MevPtQtMPhc/Xf37cV+z9tcCfdZGuOzM/cWVGRz+Ojq738vXS"
        "qPn5+ZWAyrJZmcumLDngpLGoRYFT0ytoypIZHE4CLQyXgKxJB5gEGpg9VSZ5Ay0281SZvABo/yRPlRcMDFyTPFWB"
        "ztHyVJkKlFupMrmAgbESTN5UmdcAZK5jYH0yaQdjyuQEEOZJecQs+ePDQIfpKBj8AHuraBSMglFAXwAA4j5UmQ=="
    ),
}


def check(binary):
    binary = str(Path(binary).resolve())
    with tempfile.TemporaryDirectory(prefix="openmt-synthetic-media-") as directory:
        for suffix, encoded in FIXTURES.items():
            path = Path(directory) / ("synthetic" + suffix)
            path.write_bytes(zlib.decompress(base64.b64decode(encoded)))
            modes = [["-vn", "-ac", "2", "-ar", "44100", "-f", "f32le"]]
            if suffix == ".mpg":
                modes.append(["-an", "-vf", "scale=320:240,fps=25", "-pix_fmt", "rgba", "-f", "rawvideo"])
            for args in modes:
                output = subprocess.check_output([binary, "-v", "error", "-nostdin", "-i", str(path), *args, "pipe:1"])
                stride = 8 if args[-1] == "f32le" else 320 * 240 * 4
                if not output or len(output) % stride:
                    raise RuntimeError(f"Invalid synthetic {suffix} {args[-1]} output")
                print(f"PASS: synthetic {suffix} -> {args[-1]} ({len(output)} bytes)")


if __name__ == "__main__":
    check(sys.argv[1])
