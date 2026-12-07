# Symphonia MP3 boundary correction — StemPilot 1.0.1

Upstream: symphonia-bundle-mp3 0.5.5, registry checksum 4872dd6bb56bf5eac799e3e957aa1981086c3e613b27e0ac23b176054f7c57ed.
Source: https://github.com/pdeljanov/Symphonia/tree/v0.5.5/symphonia-bundle-mp3
License: MPL-2.0; original copyright and license headers retained. Modified source distributed here.

Changed only layer3/mod.rs main_data byte-index check from < to <=. A zero-bit final granule/channel can start at exactly buffer end. The empty BitReader still rejects any required but absent bits; all scale-factor/Huffman and duration checks remain active. No packets are skipped and no replacement samples are inserted. Other source changes are this comment and this notice.

Regression fixture consists of procedurally constructed MPEG frames, without user music. The separately supplied user track is used locally only and is excluded from the release source.
