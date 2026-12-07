# Entrega Windows — YCS Music DAW 1.0.0-dev.8

Publicada em 2026-10-16 como **versão de desenvolvimento**, não estável.
Código compilado: `1981f252cce47952de3437e685133093eb63a997`.

[Release com os arquivos](https://github.com/walteryanko/personal-composition-model/releases/tag/ycs-music-daw-1.0.0-dev.8) · [Execução Windows aprovada](https://github.com/walteryanko/personal-composition-model/actions/runs/38845235316) · [PR #4](https://github.com/walteryanko/personal-composition-model/pull/4)

## Downloads e checksums

Todos os cinco arquivos abaixo constam como `uploaded`. Os SHA-256 são os digests publicados pela API de assets do GitHub. O pipeline também produz `SHA256SUMS.txt` e `WINDOWS-BUILD-MANIFEST.json` com hashes calculados no runner.

| Arquivo | Bytes | SHA-256 |
|---|---:|---|
| [SHA256SUMS.txt](https://github.com/walteryanko/personal-composition-model/releases/download/ycs-music-daw-1.0.0-dev.8/SHA256SUMS.txt) | 304 | `aa4af9d12cab485f73cdc67069676ed32f2f9066c55d47100a74641f7f3f3627` |
| [WINDOWS-BUILD-MANIFEST.json](https://github.com/walteryanko/personal-composition-model/releases/download/ycs-music-daw-1.0.0-dev.8/WINDOWS-BUILD-MANIFEST.json) | 1621 | `db6c0ff41f16dc92da2080433f0ef24baae93661004bef3ed8cbc82e8c7065e5` |
| [YCS-Music-DAW-Portable-1.0.0-dev.8.zip](https://github.com/walteryanko/personal-composition-model/releases/download/ycs-music-daw-1.0.0-dev.8/YCS-Music-DAW-Portable-1.0.0-dev.8.zip) | 112946961 | `fd2c51164fe29d5f28a25de6baf3dda0ce6860d3577faed9e035687a4727474d` |
| [YCS-Music-DAW-Setup-1.0.0-dev.8.exe](https://github.com/walteryanko/personal-composition-model/releases/download/ycs-music-daw-1.0.0-dev.8/YCS-Music-DAW-Setup-1.0.0-dev.8.exe) | 105647222 | `66fa43f605fb118b8c36f5b7fa1b249c031600834636426fe8e102f808933673` |
| [YCS-Windows-Evidence-1.0.0-dev.8.zip](https://github.com/walteryanko/personal-composition-model/releases/download/ycs-music-daw-1.0.0-dev.8/YCS-Windows-Evidence-1.0.0-dev.8.zip) | 67306576 | `f607421132dc97a75608ee4cdf1c7c869c70291ad6ae7fc96a813a8f525aceb8` |

## Resultado realmente observado

- Windows Server 2025 x64, imagem `windows-2025-vs2026`; run `38845235316`, job `116794322726`.
- Recuperação do arquivo original validado por SHA-256 e aplicação de 69 overrides.
- 221 testes Rust aprovados, zero falhas; os mesmos sete testes ignorados do baseline.
- 44 testes Node aprovados, zero falhas; quatro testes Python Composer aprovados.
- Regressões de gestos e teste do App de produção em navegador aprovados, incluindo geometria em 1366×768. O IPC desse teste é separado do engine real.
- Teste nativo do executável portátil e do instalado aprovados: áudio/MIDI, edição, undo/redo, save/reopen, WAV/FLAC/MP3, console/routing/automação, fontes preservadas, Composer legado e separação de evento.
- Instalação em caminho com espaços/acentos, abertura da janela nativa, fechamento normal e desinstalação aprovados.
- Publicação dos cinco assets aprovada. Os logs não registraram falhas de teste.

A sequência detalhada e os trechos dos logs estão em `evidence/WINDOWS_DEV8_VERIFICATION.json`. O ZIP de evidências da release contém os relatórios gerados no runner. O tempo de separação de uma fixture sintética de 75 ms é um teste funcional, não um benchmark de qualidade ou do PC do usuário; a segunda execução pode aproveitar cache.

## Ativar a nova experiência após instalar

1. Execute o instalador `.exe`; ou extraia todo o ZIP portátil e abra `YCS Music DAW.exe`, mantendo as pastas de runtime/modelos junto dele.
2. Abra seu projeto e escolha **Layout de projeto**. O layout anterior é preservado até você trocar.
3. Em **Atalhos**, selecione **Cubase Pro 15 Compatible · parcial**. Preferências anteriores não são substituídas automaticamente.
4. Em **Settings → Visual**, selecione **Perfil 16 GB · edição fluida** e **Salvar preferências**.
5. Em **Settings → Stems**, mantenha workers em **Automático** ou use a calibração existente no novo computador.

Projeto, Inspector, editor inferior e mixer compartilham a seleção. Duplo clique/Ctrl+E abre o editor; F3 mostra o mixer. A interface de composição/geração foi retirada; MIDI manual e dados antigos continuam disponíveis. O plugin Composer DNA ainda não foi construído.

## Limites de aceitação

A execução Windows confirma os gates automatizados descritos; não substitui playback/captura física, testes no novo PC de 16 GB, nem validação em cada versão de Windows 10/11. Paridade completa com Cubase, comping, warp, host VST3/CLAP e Write/Touch/Latch permanecem pendentes. A REA do material Cubase foi estática e parcial. Consulte `WORKFLOW_DEV8.md`, `FEATURE_COVERAGE_DEV8.md` e `KEY_COMMANDS_DEV8.md` para o escopo real.

Nenhum modelo pessoal foi treinado ou substituído, nenhum artefato anterior foi apagado e nenhum teste existente foi removido. Commits posteriores ao código de release registram documentação e evidências, sem alterar o binário publicado.

