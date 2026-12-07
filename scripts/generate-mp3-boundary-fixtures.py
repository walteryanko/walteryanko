#!/usr/bin/env python3
"""Generate copyright-free MPEG-1 Layer III boundary regression fixtures.

No audio encoder or source recording is used. Each frame encodes digital silence
using zero spectral coefficients and legal one-bit Huffman quad-zero codes plus
stuffing. The final granule/channel starts exactly at the main-data buffer end.
Run from any directory: python scripts/generate-mp3-boundary-fixtures.py
"""

from pathlib import Path


def silence_frame(lengths=(192, 192, 160, 0), final_scalefac=0):
    # MPEG-1: main_data_begin=0 (no reservoir), private=0, scfsi=0.
    bits = "0" * 20
    for index, length in enumerate(lengths):
        bits += f"{length:012b}"  # part2_3_length
        bits += "0" * 9  # big_values=0
        bits += f"{210:08b}"  # neutral global_gain
        bits += f"{final_scalefac if index == 3 else 0:04b}"
        # long window, tables=0, regions=0, preflag=0, scale=0, count1 table A
        bits += "0" * 26
    assert len(bits) == 256
    # Header: MPEG-1 Layer III, no CRC, 32 kb/s, 44.1 kHz, stereo, no padding.
    # Frame length=104 bytes; 4 header + 32 side info + 68 main data.
    # The first three partitions consume exactly 544 bits. Last one needs none.
    return bytes.fromhex("fffb1000") + int(bits, 2).to_bytes(32, "big") + b"\xff" * 68


if __name__ == "__main__":
    target = Path(__file__).resolve().parents[1] / "core/tests/fixtures"
    target.mkdir(parents=True, exist_ok=True)
    (target / "zero-length-final-granule.mp3").write_bytes(silence_frame() * 4)
    # Negative control: ask for 16 bits and nonzero scale factors after EOF.
    # Real payload is still absent; accepting an empty channel must not accept it.
    (target / "invalid-nonempty-final-granule.mp3").write_bytes(
        silence_frame((192, 192, 160, 16), final_scalefac=1) * 4
    )
