# Arquitetura preservada

Data: 2026-10-13. Base comprovada: 3822fa255bbadb3897658f174ddb61e6c9af1495 (dev.3). Implementação candidata: branch work/ycs-cubase-parity-20261013. Este documento distingue código de homologação.

A árvore é recuperada de `ycs-daw/source.zip`, SHA256 `af9f2294433129625e72ed853ee9f1fe72d9d3a88f37c61dcf81327a1f93e9e7`, e patches em `ycs-daw/overrides`. O script verifica cada hash do manifesto antes de aplicar. Os 28 arquivos recuperados foram confrontados com os objetos Git da base dev.3; nenhum divergiu.

React/TypeScript → IPC Tauri → comandos Rust tipados → Project/MusicState + snapshots → fontes PCM em disco → grafo DSP → playback/export. O compositor Python empacotado permanece isolado, com Golden validado por hash e somente leitura. Não houve recuperação/publicação do corpus privado.

Novos módulos: `command-registry.ts` (contratos), `commands-react.tsx` (host único/escopos/preferências), `pointer-engine.ts` (operações puras), `PianoRoll.tsx`, `AudioArrangement.tsx`, `PatternComposer.tsx`, `StemStudioPanel.tsx`, `core/src/stem_studio.rs` e `src-tauri/src/app/stem_studio.rs`.

Campo aditivo `AudioClip.muted`, default false para arquivos antigos. Projetos dev.3 abrem no novo código. Um executável antigo não conhece esse campo; não se declara roundtrip dev.4 → dev.3 sem perda do mute. Arquivos-fonte permanecem intactos. O método de publicação mantém o handle gravável até flush, depois fecha antes de renomear no Windows.
