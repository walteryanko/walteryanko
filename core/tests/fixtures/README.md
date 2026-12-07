# Codec regression fixtures

These files contain a procedurally generated one-second sine wave, not music or a human recording.
They may be copied, modified, and used freely for testing.

Generation with FFmpeg:

```sh
ffmpeg -f lavfi -i 'sine=frequency=1000:sample_rate=48000:duration=1' -c:a pcm_s24le tone.wav
ffmpeg -i tone.wav -c:a libmp3lame -b:a 192k tone.mp3
```

The MP3 includes encoder delay/padding metadata. The regression test verifies length and correlation
after gapless decoding. MP3 without valid delay metadata cannot guarantee the same alignment.

## Empty final granule boundary (1.0.1)

`zero-length-final-granule.mp3` is 416 bytes of hand-generated digital silence,
not a sample extracted from music. It contains four MPEG-1 Layer III stereo
frames at 44.1 kHz / 32 kb/s. Each final granule/channel requires zero bits and
starts exactly at the end of the frame main-data buffer. The expected output
is exactly 4608 stereo frames, all samples zero. FFmpeg independently decodes
this fixture without warnings or errors to that exact result.

`invalid-nonempty-final-granule.mp3` is the negative control: its final channel
requests scale factors and 16 bits beyond the available payload, so decoding
must fail. Allowing a valid empty channel must preserve rejection of missing
required bits.

Regenerate both fixtures without an encoder, dependencies, or source music:

```sh
python scripts/generate-mp3-boundary-fixtures.py
cargo test --release -p stempilot-core --test mp3_boundary
```

The tests also check the PCM memory limit, unchanged source bytes, and exact
frame count when an ID3v1 metadata trailer is present.
