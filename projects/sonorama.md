# Sonorama

Engineering case study prepared on 2026-09-23 and updated for public publication. Private product implementations remain private; the selected technical excerpts have separate public repositories and licenses.

## PROBLEM

Structure creative direction so suggestions, evidence and operational authority remain distinct.

## CONSTRAINTS

Project text can contain hostile instructions. A creative role must not obtain publishing or paid execution capabilities from input. Private identity prompts and preference memory must remain private.

## ARCHITECTURE

Scoped input validation feeds data-only requests. Versioned CreativeBrief, VisualThesis, VisualBible and CreativeQA artifacts carry source/content hashes. The host owns identity and review.

## DECISIONS

Extract real boundary functions. Write a new public constitution. Remove private prompt addenda, agent bindings and preference codes. Require all ten QA dimensions in the public validator.

## IMPLEMENTATION

Runtime validators, TypeScript interfaces, JSON Schema descriptions, original synthetic projects/events and annotation-only repetition review form the prepared agent spec.

## TESTING

11 local boundary tests passed during preparation, covering artifact integrity, scope isolation, forbidden actions, malicious text as data, feature gating and evidence-limited QA.

## RESULT

The demo creates and validates a synthetic structured draft and prepares an offline request. It invokes no LLM. The selected specification is public under MIT; production memory and integrations remain private.

## KNOWN LIMITATIONS

This is not a proof of universal prompt-injection resistance. Hashes are not author authentication. No frame inspection, model quality evaluation, persistent memory or media generation was run.

## LESSONS

A structured output is valuable only when its provenance and authority are explicit. An unobserved dimension should remain not_evaluated.

## PUBLIC EVIDENCE

[Source, tests and CLI demo](https://github.com/walteryanko/sonorama-agent-spec) · [CI runs](https://github.com/walteryanko/sonorama-agent-spec/actions). Repository license: MIT, within its documented scope.

© 2026 Walter Yanko / Yanko Creative Studio. All Rights Reserved. This case-study text does not override the separate licenses of the public code repositories.
