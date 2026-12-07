"""Rebuild the original stereo signal and its lossless/lossy encodings."""
from pathlib import Path
import struct
import subprocess
import tempfile
import wave

def signal(frame, channel):
    if frame < 3107 or frame >= 19883:
        return 0
    period = (109, 197)[channel]
    phase = (frame - 3107) % period
    triangle = 4 * min(phase, period - phase) - period
    return triangle * (20 + (frame // 811) % 49)

root = Path(__file__).resolve().parents[2] / 'core/tests/fixtures/import-formats'
root.mkdir(parents=True, exist_ok=True)
with tempfile.TemporaryDirectory() as temp:
    wav = Path(temp) / 'source.wav'
    with wave.open(str(wav), 'wb') as stream:
        stream.setparams((2, 2, 48000, 0, 'NONE', ''))
        stream.writeframes(b''.join(struct.pack('<hh', signal(n, 0), signal(n, 1)) for n in range(24000)))
    for file, args in [('vorbis.ogg', ['-c:a', 'libvorbis', '-q:a', '7']),
                       ('lossless.m4a', ['-c:a', 'alac']),
                       ('linear.caf', ['-c:a', 'pcm_s16be']),
                       ('aac-lc.m4a', ['-c:a', 'aac', '-b:a', '192k'])]:
        subprocess.run(['ffmpeg', '-hide_banner', '-loglevel', 'error', '-y', '-i', str(wav),
                        '-map_metadata', '-1', '-fflags', '+bitexact', *args, str(root / file)], check=True)
