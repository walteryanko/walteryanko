# CoroVoz

Engineering case study prepared on 2026-09-23 and updated for public publication. Private product implementations remain private; the selected technical excerpts have separate public repositories and licenses.

## PROBLEM

Convert MusicXML into a dependable internal score representation before rehearsal or playback consumes it.

## CONSTRAINTS

Well-formed XML can contain musically incomplete data. Imported documents and compressed containers require resource limits. Voicebanks and real repertoire introduce separate licensing obligations.

## ARCHITECTURE

Import guards precede partwise normalization, parsing, internal score construction, readiness validation and performance-order metadata.

## DECISIONS

Extract five existing engine modules unchanged. Use an original one-measure SATB chord and programmatically constructed edge cases. Keep neural singing, commercial services and private scores excluded.

## IMPLEMENTATION

MusicXML/MXL ingestion, notes/rests, timing, measures, voices, notation auditing and repeat/performance-order logic are executable through a Node DOM adapter.

## TESTING

11 local tests passed during preparation, including independent pitch/duration expectations, simultaneous voices, pickup/short-measure behavior, repeats, timewise input, part identity, XML security guards and MXL import.

## RESULT

A real parser demo produces four normalized parts and readiness output. The dependency tree is locked; a registry advisory check reported zero known advisories at review time. The selected first-party engine is public under MPL-2.0; third-party dependency licenses remain separate.

## KNOWN LIMITATIONS

No complete MusicXML conformance claim, OMR, actual playback or neural-voice demo. Import guards do not replace resource isolation for hostile uploads.

## LESSONS

Parse success and musical readiness should be separate states. A synthetic score can provide stronger reproducible evidence than a copyrighted song.

## PUBLIC EVIDENCE

[Source, tests and CLI demo](https://github.com/walteryanko/corovoz-score-engine) · [CI runs](https://github.com/walteryanko/corovoz-score-engine/actions). Repository license: MPL-2.0, within its documented scope.

© 2026 Walter Yanko / Yanko Creative Studio. All Rights Reserved. This case-study text does not override the separate licenses of the public code repositories.
