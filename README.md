# YCS Music DAW · Windows x64

Estação de trabalho de áudio do Yanko Creative Studio. Esta é a versão desktop **1.0.0-dev.9**: candidato de desenvolvimento com timeline multipista, editor de notas, mixer, processamento e exportação de áudio, separação de stems e integração com o compositor simbólico. O editor MIDI offline do portfólio é uma edição menor e separada.

**[Downloads oficiais — instalador Windows, código e hashes](https://github.com/walteryanko/walteryanko/releases/tag/ycs-daw-desktop-v1.0.0-dev.9)** · [Guia de uso](docs/ycs-cubase-parity/USER_GUIDE.md) · [Portfólio](https://walter-yanko-portfolio.walteryanko.chatgpt.site/)

Para instalar, baixe o arquivo **YCS-Music-DAW-Setup-1.0.0-dev.9.exe** da release. No PowerShell, confira seu SHA-256:
```powershell
Get-FileHash .\YCS-Music-DAW-Setup-1.0.0-dev.9.exe -Algorithm SHA256
```
Valor esperado: `8685949800f344fbe64a29b1eb11322ea26c7813a10b9c45e8bd2f33deb38af5`.

## Clonar o código e contribuir

```sh
git clone --branch ycs-daw-desktop --single-branch https://github.com/walteryanko/walteryanko.git YCS-Music-DAW
cd YCS-Music-DAW
```

- **Interface:** React e TypeScript em `src/`. **Áudio, DSP e MIDI:** Rust em `core/`. **Desktop:** Tauri em `src-tauri/`. **Separação:** `separation/`. **Composição simbólica:** `composer/`.
- **Testes:** `npm ci`, `npm run build`, `node --test scripts/test-music-ux.mjs scripts/test-workspace-layout.mjs scripts/test-visual-mix.mjs scripts/test-spectrum.mjs scripts/test-daw-workflow.mjs`, `python scripts/test-ycs-composer.py`. Testes nativos: `cargo test --locked --release -p stempilot-core -p stempilot-separation`.
- Envie propostas por pull request **para o ramo ycs-daw-desktop**. Informe versão, comportamento esperado e passos usando material sintético. Não envie chaves, gravações privadas, caminhos pessoais ou modelos do seu acervo.

## Reconstruir o pacote Windows

Use Windows x64 com Node 22 (22.18 ou mais recente), npm, Python 3, Rust/MSVC na versão de `rust-toolchain.toml`, Visual Studio Build Tools com C++, SDK do Windows, WebView2 e MSYS2 UCRT64 (GCC, pkgconf, make, diffutils, tar, xz, curl e GnuPG). A raiz do checkout já contém as fontes definitivas e a documentação.

1. No shell **MSYS2 UCRT64**, na raiz, execute `bash scripts/build-codecs-windows.sh`. O script prepara os codecs de áudio e os respectivos fontes e licenças.
2. No **PowerShell x64**, na mesma raiz, execute `.\scripts\build-ycs-windows.ps1`. Ele prepara os recursos, instala as dependências, roda testes e empacota a distribuição Windows.
3. Os pacotes ficam em `release/`. Para verificar a instalação e a edição portátil, consulte `scripts/verify-ycs-windows.ps1` e o [registro do build original](docs/WINDOWS-BUILD-MANIFEST-dev9.json).

O checkout não inclui dependências de terceiros baixáveis, caches de compilação, credenciais, músicas ou o Golden DNA pessoal. O script verifica o hash dos pesos públicos de separação. A integração de IA que usa um provedor externo exige configuração do próprio usuário. O instalador distribuído é o binário do build original: não é uma nova compilação assinada nem uma declaração de teste com toda interface de áudio física. O código de aplicação foi recuperado da base verificada com as 99 sobreposições correspondentes à versão. A rotina de empacotamento pública usa a documentação já presente neste checkout.

[Licenças e escopo](LICENSE-SCOPE.md) · [Avisos dos codecs](docs/CODECS-NOTICE.txt) · [Componentes da versão](docs/DEV9-NOTICES.txt).
