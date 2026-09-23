# StemPilot AI Studio

Engineering case study prepared on 2026-09-23 and updated for public publication. Private product implementations remain private; the selected technical excerpts have separate public repositories and licenses.

## PROBLEM

Make audio analysis and proposed mixing parameters inspectable before they affect a listening workflow.

## CONSTRAINTS

Audio, sessions, separation models, provider integrations and commercial planning rules can carry privacy or distribution restrictions. A portfolio needs useful evidence without releasing the workstation.

## ARCHITECTURE

The inspected product separates analysis, planning, validation and audio processing. The excerpt exposes the original analysis worker plus bounded parameter validation and a new public plan envelope.

## DECISIONS

Use synthetic sine waves and stereo fixtures with analytic expectations. Preserve the worker implementation. Keep native Rust DSP, effect rendering and the commercial A/B interface outside the release boundary.

## IMPLEMENTATION

Sample peak, RMS, crest factor, finite FFT features, stereo correlation, ducking envelopes and PCM24 export are executable. The Node harness drives the real worker message protocol.

## TESTING

13 local tests passed in the preparation session on 2026-09-23. They check expected signal values, failure cases, envelope/PCM behavior and plan integrity. The original native workstation was not compiled in this session.

## RESULT

A nonempty CLI engineering excerpt was prepared. The 1 kHz reference yields approximately −6.0206 dBFS sample peak and −9.0309 dBFS RMS. The selected lab source is now public under MPL-2.0; the complete product remains proprietary.

## KNOWN LIMITATIONS

No LUFS/true-peak conformance, native effect-rendering test, listening study or browser performance benchmark is claimed. Validating EQ settings is different from implementing EQ rendering in this package.

## LESSONS

A small deterministic boundary can make AI-assisted audio decisions reviewable. The public evidence should say precisely which calculations run.

## PUBLIC EVIDENCE

[Source, tests and CLI demo](https://github.com/walteryanko/stempilot-dsp-lab) · [CI runs](https://github.com/walteryanko/stempilot-dsp-lab/actions). Repository license: MPL-2.0, within its documented scope.

© 2026 Walter Yanko / Yanko Creative Studio. All Rights Reserved. This case-study text does not override the separate licenses of the public code repositories.
