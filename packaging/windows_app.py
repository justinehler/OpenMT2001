"""Generate the Windows icon from the same engine-owned artwork as macOS."""

from pathlib import Path
import struct

from macos_app import png


def icon():
    sizes = (16, 32, 48, 256)
    images = [png(size) for size in sizes]
    offset = 6 + 16 * len(sizes)
    entries = bytearray()
    for size, data in zip(sizes, images):
        dimension = size if size < 256 else 0
        entries.extend(struct.pack("<BBBBHHII", dimension, dimension, 0, 0,
                                   1, 32, len(data), offset))
        offset += len(data)
    return struct.pack("<HHH", 0, 1, len(sizes)) + entries + b"".join(images)


if __name__ == "__main__":
    Path(__file__).with_name("windows").joinpath("OpenMT2001.ico").write_bytes(icon())
