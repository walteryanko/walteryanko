# Yanko Process Lab

Engineering case study prepared on 2026-09-23 and updated for public publication. Private product implementations remain private; the selected technical excerpts have separate public repositories and licenses.

## PROBLEM

Make nonlinear process dynamics, state estimation and inferential control explorable beyond an academic document.

## CONSTRAINTS

Educational clarity must coexist with numerical fidelity and explicit model limitations. Academic figures and bundled assets need their own rights review.

## ARCHITECTURE

A six-state cooling-coil CSTR is integrated with RK4; temperature measurements feed EKF/UKF observers and PID, cascade or search-based NMPC control. The public site provides the interactive layer.

## DECISIONS

Preserve the actual model and regression tests. Export a dependency-free numerical core before broad frontend distribution. Expose the nominal equilibrium discrepancy rather than retuning it away.

## IMPLEMENTATION

Five TypeScript modules implement the model, matrices, observers, controllers and simulation engine. The CLI runs the real engine. [The public visualization is available](https://yanko-process-lab.walteryanko.chatgpt.site).

## TESTING

11 local numerical tests passed: equilibrium, conservation, integration consistency, units, seeded replay, pause, controller/observer combinations, invalid configurations and thermal-stop behavior. The public landing page was also opened; a full browser regression was not repeated.

## RESULT

The numerical excerpt is public under MIT, limited to authorized first-party code and original documentation. The calculated nominal temperature is about 340.30349 K, versus the 332.3 K academic reference. The public site already existed and was not redeployed.

## KNOWN LIMITATIONS

The optimizer is deterministic coordinate search, not the dissertation’s original fmincon/SQP solver. Tests do not validate industrial control, hardware safety or exact reproduction of the original research.

## LESSONS

The bridge from Chemical Engineering to software becomes credible through executable equations, invariant tests and a transparent statement of discrepancies.

## PUBLIC EVIDENCE

[Source, tests and CLI demo](https://github.com/walteryanko/yanko-process-lab) · [CI runs](https://github.com/walteryanko/yanko-process-lab/actions). Repository license: MIT, within its documented scope.

© 2026 Walter Yanko / Yanko Creative Studio. All Rights Reserved. This case-study text does not override the separate licenses of the public code repositories.
