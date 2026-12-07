# YCS DAW · ferramentas de edição MIDI

Código de edição extraído da YCS Music DAW dev.9: padrões com swing, probabilidade e subdivisão, inversões de acordes, quantização, transposição e edição de eventos na timeline. A pequena interface de linha de comando permite usar o motor original e ouvir o resultado em qualquer editor MIDI.

Com Node.js 24, nesta pasta:
```sh
node sequencer.mjs exemplo.mid x...x... ..x...x. x.x.x.x.
node --test test.mjs
```
Cada argumento é uma linha de percussão; cada posição vale uma semicolcheia. Use até quatro linhas (bumbo, caixa, chimbal fechado e aberto). O arquivo é gravado a 120 BPM sem sobrescrever arquivos existentes. O pacote é uma edição do motor MIDI, não o instalador da estação de áudio completa, e funciona sem conta ou chave de API.

[Baixar ZIP](../../downloads/ycs-daw.zip?raw=true) · [Como contribuir](../)
