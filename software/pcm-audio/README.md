# Personal Composition Model · PCM Áudio

Edição pública do código da aplicação desktop v0.5.3. A partir de áudio que você fornece, o PCM analisa características musicais e centro tonal, constrói um modelo de estilo local e exporta composições em MIDI. O PCM Score, na pasta vizinha, é outro motor: trabalha com representação simbólica.

**Executar:** use Python 3.11 ou 3.12 com Tk instalado. Nesta pasta, crie um ambiente virtual (`python -m venv .venv`), ative-o e rode:
```sh
python -m pip install -r requirements.txt
python main.py
```
Comece com o modo DSP e áudio próprio. A edição pública começa sem referências de calibração: em Diagnostics, informe o nome de uma faixa e o rótulo conhecido para avaliar suas próprias referências. O modo neural opcional tem dependências e modelos externos e não é necessário ao fluxo DSP. Não distribuímos o corpus, modelos treinados, resultados de sessões pessoais ou instaladores.

**Testes:** `python -m unittest discover -s tests`. Para conferir somente a lógica de calibração sem instalar dependências de áudio: `python -m unittest discover -s tests -p test_calibration.py`.

[Baixar ZIP](../../downloads/pcm-audio.zip?raw=true) · [Como contribuir](../)
