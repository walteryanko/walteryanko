"""Create the Portuguese user guide. Diagrams are explicitly NOT screenshots.
Requires reportlab and DejaVu fonts. Does not run the application or fabricate screenshots.
"""
from pathlib import Path
import sys
from xml.sax.saxutils import escape
from reportlab.pdfgen import canvas
from reportlab.lib.colors import HexColor, Color, white
from reportlab.lib.pagesizes import A4
from reportlab.lib.styles import ParagraphStyle
from reportlab.platypus import Paragraph, Table, TableStyle
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont

ROOT = Path(__file__).resolve().parents[1]
OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / 'output/pdf/StemPilot-AI-Studio-Tutorial.pdf'
OUT.parent.mkdir(parents=True, exist_ok=True)
FONT = Path('/usr/share/fonts/truetype/dejavu')
pdfmetrics.registerFont(TTFont('DVS', str(FONT / 'DejaVuSans.ttf')))
pdfmetrics.registerFont(TTFont('DVS-Bold', str(FONT / 'DejaVuSans-Bold.ttf')))
pdfmetrics.registerFontFamily('DVS', normal='DVS', bold='DVS-Bold', italic='DVS', boldItalic='DVS-Bold')
W, H = A4
M, CW = 44, W - 88
INK, MUTED = HexColor('#182133'), HexColor('#586277')
DARK, PANEL = HexColor('#050b13'), HexColor('#122238')
VIOLET, CYAN, AMBER = HexColor('#7854D8'), HexColor('#149BBA'), HexColor('#97680D')
PALE, LINE = HexColor('#F2F0FA'), HexColor('#DDE1EB')
c = canvas.Canvas(str(OUT), pagesize=A4, pageCompression=1)
c.setTitle('StemPilot AI Studio - Tutorial de uso - Windows v0.2')
c.setAuthor('Yanko Creative Studio')
c.setSubject('Tutorial em português; mapas ilustrativos; capturas reais de tela pendentes')
page_number = 0

def clean(s):
    return s.replace('−', '-').replace('–', '-').replace('—', '-')

def paragraph(text, x, y, width=CW, size=10.1, color=INK, bold=False, leading=None):
    style = ParagraphStyle('p', fontName='DVS-Bold' if bold else 'DVS', fontSize=size,
        leading=leading or size * 1.47, textColor=color, spaceAfter=0)
    p = Paragraph(clean(text), style)
    _, height = p.wrap(width, 1000)
    if y + height > H - 42:
        raise RuntimeError(f'Page {page_number}: overflow at {y + height:.1f}: {text[:75]}')
    p.drawOn(c, x, H - y - height)
    return y + height

def rect(x,y,w,h,color,stroke=None,r=8):
    c.setFillColor(color)
    c.setStrokeColor(stroke or color)
    c.roundRect(x,H-y-h,w,h,r,fill=1,stroke=bool(stroke))

def label(text,x,y,size=10,color=INK,bold=False):
    c.setFont('DVS-Bold' if bold else 'DVS',size)
    c.setFillColor(color)
    c.drawString(x,H-y-size,clean(text))

def start(section,title,lead):
    global page_number
    if page_number:
        c.showPage()
    page_number += 1
    c.setFillColor(white);c.rect(0,0,W,H,fill=1,stroke=0)
    c.bookmarkPage(f'p{page_number}')
    c.addOutlineEntry(title, f'p{page_number}', 0, False)
    label('STEMPILOT  /  AI STUDIO',M,23,8.5,MUTED,True)
    label('GUIA DE USO  ·  WINDOWS v0.2',W-239,23,8,MUTED)
    c.setStrokeColor(LINE);c.line(M,H-44,W-M,H-44)
    label(section.upper(),M,62,9,VIOLET,True)
    y=paragraph(title,M,83,size=23,bold=True,leading=29)
    y=paragraph(lead,M,y+10,size=10.6,color=MUTED)
    c.setStrokeColor(LINE);c.line(M,38,W-M,38)
    label('Yanko Creative Studio  ·  Tutorial v0.2.0',M,H-28,7.5,MUTED)
    c.setFillColor(MUTED);c.setFont('DVS',8);c.drawRightString(W-M,20,f'{page_number:02d} / 14')
    return y+23

def step(n,title,text,y):
    rect(M,y+1,23,23,VIOLET,r=6)
    c.setFillColor(white);c.setFont('DVS-Bold',10);c.drawCentredString(M+11.5,H-y-16,str(n))
    y2=paragraph(title,M+34,y,CW-34,10.6,bold=True)
    y2=paragraph(text,M+34,y2+4,CW-34,10)
    return max(y+24,y2)+17

def note(title,text,y,color=VIOLET):
    width=CW-28
    style=ParagraphStyle('note',fontName='DVS',fontSize=9.6,leading=14,textColor=INK)
    p=Paragraph(clean(text),style);_,ph=p.wrap(width,1000)
    height=ph+48
    if y+height>H-48:raise RuntimeError(f'note overflow page {page_number}')
    rect(M,y,CW,height,PALE,r=9)
    c.setFillColor(color);c.rect(M,H-y-height,3,height,fill=1,stroke=0)
    paragraph(title,M+14,y+11,width,10,color,True)
    p.drawOn(c,M+14,H-y-34-ph)
    return y+height+17

def table(headers,rows,widths,y,size=9.1):
    normal=ParagraphStyle('cell',fontName='DVS',fontSize=size,leading=size*1.4,textColor=INK)
    head=ParagraphStyle('head',fontName='DVS-Bold',fontSize=size,leading=size*1.4,textColor=white)
    data=[[Paragraph(clean(str(v)),head) for v in headers]]
    data += [[Paragraph(clean(str(v)),normal) for v in row] for row in rows]
    t=Table(data,colWidths=widths,hAlign='LEFT')
    t.setStyle(TableStyle([
        ('BACKGROUND',(0,0),(-1,0),PANEL),('VALIGN',(0,0),(-1,-1),'TOP'),
        ('ROWBACKGROUNDS',(0,1),(-1,-1),[white,HexColor('#F5F6F9')]),
        ('LEFTPADDING',(0,0),(-1,-1),9),('RIGHTPADDING',(0,0),(-1,-1),9),
        ('TOPPADDING',(0,0),(-1,-1),8),('BOTTOMPADDING',(0,0),(-1,-1),8),
        ('LINEBELOW',(0,0),(-1,0),0.5,PANEL),
        ('LINEBELOW',(0,1),(-1,-1),0.3,LINE),
    ]))
    _,h=t.wrap(CW,1000)
    if y+h>H-48:raise RuntimeError(f'table overflow page {page_number}: {y+h}')
    t.drawOn(c,M,H-y-h)
    return y+h+18

def diagram(y):
    """Labeled spatial map, intentionally simplified instead of a simulated screenshot."""
    h=243
    rect(M,y,CW,h,DARK,r=10)
    x=M+10;w=CW-20
    rect(x,y+10,w,31,PANEL,r=4)
    label('1  PROJETO',x+10,y+19,8.3,white,True)
    label('New   Open   Save   Settings   Export WAV',x+129,y+20,7.8,HexColor('#CBCFDC'))
    rect(x,y+47,w,32,PANEL,r=4)
    label('2  TRANSPORT',x+10,y+57,8.3,white,True)
    label('Play / Pause   Stop   LOOP   A / B   Undo',x+129,y+58,7.8,HexColor('#CBCFDC'))
    left=w-138
    rect(x,y+85,left,91,PANEL,r=4)
    label('3  TRACKS + TIMELINE',x+10,y+95,8.3,white,True)
    paragraph('Nome e papel das stems<br/>Waveforms alinhadas em zero<br/>Clique na track: Inspector',x+10,y+114,left-20,8.3,HexColor('#CBCFDC'))
    rect(x,y+182,left,49,PANEL,r=4)
    label('4  MIXER + MASTER',x+10,y+192,8.3,white,True)
    label('Gain  ·  Pan  ·  Mute/Solo  ·  Reverb',x+10,y+210,8.1,HexColor('#CBCFDC'))
    ax=x+left+6
    rect(ax,y+85,132,146,HexColor('#29223D'),r=4)
    paragraph('5  AI MIX<br/>ENGINEER',ax+10,y+96,112,8.3,white,True)
    paragraph('Auto Mix / Command<br/>Critic / Explain<br/><br/>Mix Plan<br/>Suggestions / History<br/><br/>Preview / Apply<br/>Campo de comando',ax+10,y+132,112,8.1,HexColor('#DDD5F2'))
    return paragraph('Mapa esquemático dos controles implementados. Não é uma captura de tela.',M,y+h+8,CW,8.1,MUTED)+17

# 01 - Cover
y=start('Comece por aqui','Sua primeira mix,\numa decisão por vez.'.replace('\n','<br/>'),
    'Tutorial de uso do StemPilot AI Studio para Windows. Da importação das stems ao WAV final, com controle técnico e decisões reversíveis.')
rect(M,y,CW,177,DARK,r=10)
c.drawImage(str(ROOT/'public/brand/ycs-universe-wide.jpg'),M+103,H-y-162,width=300,height=149,preserveAspectRatio=True,anchor='c',mask='auto')
y+=196
y=paragraph('ROTEIRO DE APRENDIZADO',M,y,size=9,color=VIOLET,bold=True)+12
y=table(['Você vai fazer','Onde encontrar'],[
    ('Instalar, criar um projeto e importar stems','Páginas 2 a 4'),
    ('Preparar Local Mix e enviar comandos','Páginas 5 e 6'),
    ('Comparar, aplicar, desfazer e editar o DSP','Páginas 7 e 8'),
    ('Usar sidechain, reverb, regiões e IA online','Páginas 9 e 10'),
    ('Salvar, exportar e resolver problemas comuns','Páginas 11 e 12'),
    ('Separar uma música em quatro stems','Páginas 13 e 14'),
],[CW-143,143],y,9)
y=note('Sobre as imagens desta edição',
    'Os mapas são ilustrações baseadas nos controles do build. <b>Prints reais da interface estão pendentes:</b> a revisão automática deste ambiente bloqueou a navegação usada para capturar o aplicativo. Não há capturas de uma sessão instalada em Windows neste PDF.',y)
paragraph('Versão experimental 0.2.0 · 10/09/2026. O fluxo completo com Windows e OpenAI real ainda requer homologação. Leia também o QA e as limitações entregues.',M,y,CW,8.5,MUTED)

# 02 - Installation and first project
y=start('01 / Preparação','Instale e abra seu projeto','O caminho mais rápido é começar com o projeto sintético fornecido, que não usa música comercial.')
y=step(1,'Instale o aplicativo','Execute <b>StemPilot-AI-Studio-Setup.exe</b>. Escolha o idioma e conclua o assistente. Abra StemPilot AI Studio pelo menu Iniciar. Rust, Node e Python não são necessários.',y)
y=step(2,'Confira o áudio do Windows','Use uma saída padrão estéreo. O dispositivo deve aceitar o sample rate do projeto: 48 kHz ou 44.1 kHz. Esta versão usa WASAPI e não oferece ASIO ou seletor avançado de driver.',y)
y=step(3,'Crie um projeto novo','Na abertura, clique em <b>New project</b> ou use <b>New</b> na barra superior. Preencha Nome do projeto, escolha a Pasta do projeto pelo botão de pasta e selecione Sample rate. Clique em <b>Create project</b>.',y)
y=step(4,'Ou abra o projeto de teste','Extraia o ZIP de teste inteiro para uma pasta sua. Clique em <b>Open</b> ou <b>Open project</b> e selecione o arquivo <b>project.json</b> dentro de StemPilot-Synthetic-QA.stempilot.',y)
y=note('WebView2 e assinatura','Se WebView2 estiver ausente, o instalador baixa o bootstrapper oficial da Microsoft; será necessária internet nessa etapa. O instalador é <b>unsigned</b>: o SmartScreen pode avisar sobre editor desconhecido. Confira a origem e o SHA-256 do pacote.',y,AMBER)
paragraph('Comece em 48 kHz se sua saída padrão já estiver nessa configuração. Se todas as stems e a saída forem 44.1 kHz, use 44.1 kHz para evitar conversão na importação.',M,y)

# 03 - Spatial orientation
y=start('02 / Orientação','Encontre os controles','A conversa fica em um painel lateral. Timeline, mixer e Inspector continuam disponíveis para conferir e ajustar o som.')
y=diagram(y)
y=table(['Área','O que fazer ali'],[
    ('1 · Projeto','Criar, abrir, salvar, configurar IA e exportar.'),
    ('2 · Transport','Reproduzir, pausar, parar, usar loop, comparar A/B e acessar versões.'),
    ('3 · Timeline','Importar e selecionar tracks; clicar na waveform para posicionar a reprodução.'),
    ('4 · Mixer','Ajustar gain e pan; usar Mute/Solo; acompanhar master e clipping.'),
    ('5 · AI Mix Engineer','Escolher modo, ler planos e razões, enviar comandos e confirmar propostas.'),
],[121,CW-121],y,9)
note('Abra o Inspector','Clique no nome da track ou no canal correspondente. O Inspector mostra o papel da stem, metadados, EQ, compressor, saturação, reverb send, width, sidechain e análise da fonte.',y)

# 04 - Import/analysis
y=start('03 / Stems','Importe e confira as fontes','Use stems exportadas a partir do mesmo ponto inicial. O app alinha todos os arquivos em 00:00.000; não procura automaticamente offsets diferentes.')
y=step(1,'Importe arquivos ou uma pasta','Com o projeto criado, arraste vários arquivos para a timeline. Também pode usar <b>Import stems</b> ou o ícone de pasta ao lado. Aguarde o fim da cópia, análise e geração das waveforms.',y)
y=step(2,'Leia os avisos antes de mixar','Confira duração, canais, sample rate e peak. Diferenças grandes de duração ou conversão de sample rate geram avisos. Arquivo vazio, corrompido, ausente ou codec não suportado pode ser recusado.',y)
y=table(['Nome útil de arquivo','Papel esperado'],[
    ('01 Kick / 02 Snare','kick / snare'),('03 Bass','bass'),
    ('04 Guitars L / 05 Guitars R','guitar'),('06 Keys','keys'),
    ('07 Lead Vocal','lead_vocal'),('08 Backing Vocal L / R','backing_vocal'),
],[CW*0.55,CW*0.45],y,9)
y=step(3,'Corrija os papéis e ouça','No Inspector, altere o seletor de papel quando necessário. Aperte Play ou espaço. Use Solo para identificar uma stem e depois desative-o para ouvir a mix completa.',y)
y=note('Análise local','A importação já calcula as métricas. O ícone de atividade ao lado de Import stems permite <b>Analisar projeto</b>. Source analysis mostra medidas das fontes; Critic analisa hipóteses. Approx loudness é proxy de RMS, <b>não LUFS</b>.',y)
paragraph('Prioridade: WAV. FLAC, MP3 e AIFF PCM também são aceitos. MP3 sem metadados válidos de atraso pode perder o alinhamento fino; prefira WAV/FLAC para stems.',M,y,CW,9.2,MUTED)

# 05 - Auto mix
y=start('04 / Primeira proposta','Prepare uma Local Mix','Sem chave de API, o app continua utilizável. LOCAL MIX é um conjunto determinístico de regras e não um modelo remoto.')
y=step(1,'Escolha Auto Mix e um estilo','No painel AI Mix Engineer, abra <b>Auto Mix</b>. Selecione NATURAL, MODERN, WARM ou PUNCHY. Use a direção personalizada principalmente com a IA online; regras locais não interpretam qualquer texto livre.',y)
y=table(['Estilo','Intenção inicial'],[
    ('NATURAL','Transparência e dinâmica.'),('MODERN','Mais controle e definição.'),
    ('WARM','Saturação moderada e caráter mais quente.'),('PUNCHY','Preservação de ataque e sensação de impacto.'),
],[112,CW-112],y)
y=step(2,'Prepare; não confunda com Apply','Clique em <b>LOCAL MIX</b>. Com IA online habilitada, o botão passa a <b>AUTO MIX WITH AI</b>; a opção Usar LOCAL MIX sem API continua disponível. Aguarde a análise e o Mix Plan.',y)
y=step(3,'Leia o plano antes de ouvir a proposta','Veja objetivo, resumo, fonte, confiança, pico previsto e cada ação. Confira <b>qual track, qual parâmetro, qual valor e por qual razão</b>. Nenhuma sugestão deve ser aceita só por parecer mais alta.',y)
y=note('O que o plano local procura fazer','Organizar gain staging, pan, limpeza básica de EQ, compressão leve, espaço para o vocal e relação kick/baixo. O master é medido pelo renderer em direção a aproximadamente <b>-6 dBFS de pico</b>. Isso é headroom, não mastering.',y)
paragraph('Se uma track recebeu um papel errado, rejeite a proposta, corrija o papel e prepare novamente. Quanto melhores os nomes e papéis, mais útil será o contexto da mix.',M,y,CW,9.8)

# 06 - Commands
y=start('05 / Intenção musical','Converse com o Mix Engineer','Prefira um objetivo musical claro. O app traduz a intenção em parâmetros conhecidos e submete o plano ao validador.')
y=note('Experimente este comando','<b>traz o vocal mais pra frente e coloca um pouco mais de reverb</b><br/><br/>Abra Command, digite no campo inferior e pressione Enter ou o botão de envio. Shift+Enter insere uma nova linha.',y)
y=table(['Pedido','Mudanças que podem ser propostas'],[
    ('traz o vocal mais pra frente','Gain moderado, presença no EQ, dinâmica e espaço em instrumentos concorrentes.'),
    ('baixo mais agressivo','Saturação paralela e ajustes de nível, conforme o contexto.'),
    ('coloca mais reverb no vocal','Reverb send da track vocal.'),
    ('abre os backs','Pan em pares e/ou width de stems estéreo.'),
    ('tira um pouco da lama da guitarra','Corte estático de EQ nos médios/graves candidatos.'),
    ('o kick sumiu atrás do baixo','Ajustes relacionais e possível sidechain kick para bass.'),
    ('menos compressão na voz','Relaxamento dos parâmetros de compressão.'),
],[CW*0.43,CW*0.57],y,9)
y=note('Se faltar contexto','"Deixa o sax mais alto" será rejeitado se não existir sax. Pedidos de refrão precisam de uma região marcada. Uma frequência, parâmetro ou track inválidos rejeitam o plano inteiro; o motor não inventa um destino.',y,AMBER)
paragraph('No modo local, frases fora das regras podem pedir reformulação. Com IA online, o entendimento pode ser mais aberto, mas a validação e a aprovação continuam obrigatórias.',M,y,CW,9.5,MUTED)

# 07 - A/B and history
y=start('06 / Decisão','Ouça, compare e mantenha o controle','Preview é temporário. Apply confirma uma nova versão. O arquivo de áudio original permanece intacto.')
y=step(1,'Comece a reprodução e aperte Preview','Com um plano preparado, clique em <b>Preview</b>. O app passa a reproduzir a proposta B. Se estiver parado, use Play para ouvir.',y)
y=table(['Controle','O que você ouve'],[
    ('A Current','A mix atual confirmada.'),('B Proposal','A proposta ainda em avaliação.'),
    ('Original','O estado inicial dos parâmetros. Não é uma mix masterizada.'),
],[128,CW-128],y)
y=step(2,'Compare o mesmo trecho','Use LOOP para repetir uma passagem representativa e alterne A/B. O crossfade é curto (20 ms). A compensação de RMS aproxima níveis e pode ser limitada para evitar picos; não é comparação LUFS certificada.',y)
y=step(3,'Aplique ou rejeite','Se o resultado servir à música, clique em <b>Apply</b>. Para descartar, use o botão <b>X</b> ao lado, cujo tooltip é Reject proposal. Não exporte esperando que um Preview não aplicado vire a mix final.',y)
y=step(4,'Desfaça e restaure versões','Use <b>Undo</b> (Ctrl+Z), <b>Redo</b> (Ctrl+Shift+Z) ou o ícone <b>Version history</b>. Na lista, clique na versão que deseja restaurar. As decisões manuais também entram no histórico.',y)
y=note('Histórico linear','Uma nova edição depois de Undo substitui o caminho de Redo. Os snapshots individuais antigos permanecem na pasta versions, mas a UI não oferece um editor de ramificações. Salve antes de iniciar uma exploração importante.',y)

# 08 - Inspector
y=start('07 / Controle técnico','Use o Inspector para conferir o DSP','Selecione uma track. Ajustes manuais são reais e entram como alterações de parâmetros; sliders confirmam o valor ao terminar o gesto.')
y=table(['Seção','Como usar'],[
    ('Gain / Pan no mixer','Gain controla nível em dB. Pan posiciona mono entre esquerda e direita; em estéreo funciona como balance. M é mute; S é solo.'),
    ('Parametric EQ','Selecione HP, LP, LS, HS ou uma das bandas 1-4. Ative Filtro ativo. Use Frequency, EQ gain e Q, ou arraste o ponto no gráfico.'),
    ('HP / LP','HP remove graves abaixo da região de corte. LP reduz agudos acima dela. Esses filtros não usam o controle EQ gain.'),
    ('Compressor','Ative o processor. Threshold é o limiar; ratio define a proporção. Attack/release controlam a resposta. Makeup repõe nível; mix combina dry/wet.'),
    ('GR','Mostra redução de ganho. Compare com bypass ou uma versão anterior para ouvir o efeito sobre transientes e consistência.'),
    ('Saturation','Drive aumenta o estímulo; mix combina o efeito; output ajusta a saída. Use moderação: esta versão não tem oversampling.'),
    ('Space & stereo','Reverb send manda sinal ao bus compartilhado. Width altera mid/side apenas em estéreo. Para dois backs mono, use pan em cada track.'),
],[121,CW-121],y,9.2)
y=note('Um experimento pequeno','Escolha uma guitarra, ative uma banda paramétrica e experimente um corte leve numa região que parece competir com o vocal. Ouça no contexto, compare e use Undo se perder corpo. A análise sugere candidatos, não uma frequência obrigatória.',y)
paragraph('Nesta versão o EQ é estático: não há dynamic EQ. A saturação pode gerar aliasing quando usada de forma intensa. Nenhum limiter é aplicado silenciosamente ao master.',M,y,CW,9.1,MUTED)

# 09 - Reverb/sidechain/regions
y=start('08 / Relações','Espaço, grave e contraste de refrão','Use processamento entre elementos e marque a estrutura quando o comando depender de um trecho específico.')
y=step(1,'Adicione espaço ao vocal','Selecione Lead Vocal. Em <b>Space & stereo</b>, suba Reverb send pouco a pouco, por exemplo de 0,10 para 0,15. São 10% e 15%. O botão <b>Reverb bus</b> no mixer abre decay, pre-delay, damping e wet.',y)
y=step(2,'Faça o kick abrir espaço no baixo','Selecione a track <b>Bass</b>, abra <b>Sidechain</b> e escolha Kick como origem. Ajuste SC amount, threshold, attack e release. Como ponto de partida de teste: amount 2 dB, attack 5 ms, release 120 ms; o threshold depende do nível do kick.',y)
y=note('Entenda o detector','O sidechain usa o sinal pre-fader/pre-FX. Por essa definição, mutar o kick não impede que ele acione o ducking. Para desligar o efeito, selecione Desligado na origem ou zere amount. Esses valores são um experimento, não uma receita para toda música.',y)
y=step(3,'Marque o refrão','Clique em <b>Regiões</b>. Use Nome = Refrão, informe Início (s) e Fim (s) e clique em <b>Salvar região</b>. No projeto sintético de 20 s, o refrão já vai de 10 s a 20 s. Usar como loop repete o intervalo.',y)
y=step(4,'Peça contraste e escute as bordas','Envie "quero mais contraste entre verso e refrão" ou "deixa o refrão maior". O plano pode automatizar gain, pan, width e send nos limites marcados. Confira também a entrada e saída do trecho, não só o meio do refrão.',y)
paragraph('Não há detecção automática de seções nem automação livre avançada. Regiões sobrepostas para o mesmo parâmetro são rejeitadas.',M,y,CW,9.4,MUTED)

# 10 - Online AI
y=start('09 / IA opcional','Configure a OpenAI e peça explicações','Sem chave, importação, playback, DSP, mixer, análise, Local Mix, histórico e exportação continuam disponíveis.')
y=step(1,'Abra Settings','Na barra superior, clique em <b>Settings</b>. A janela SETTINGS → AI traz OpenAI API key, Modelo e a opção Ativar IA online para comandos solicitados por mim.',y)
y=step(2,'Salve sua configuração','Insira sua chave no campo protegido. Confira o modelo (padrão do build: gpt-4.1-mini), marque o uso online se desejar e clique em <b>Salvar configuração</b>. O modelo precisa aceitar Responses e Structured Outputs.',y)
y=note('Chave e privacidade','A chave fica no Windows Credential Manager. Não compartilhe a chave em prints ou mensagens. O provider recebe comando, nomes/papéis, métricas, parâmetros, regiões e decisões; <b>não recebe os arquivos nem amostras de áudio</b>. Requisições usam sua conta de API. READY indica configuração presente, não confirma saldo ou conectividade.',y)
y=table(['Modo / painel','Uso prático'],[
    ('Critic → Analyze mix','Pedir uma análise sem mudar parâmetros. Leia os candidatos e a incerteza.'),
    ('Suggestions → Prepare solution','Transformar uma sugestão em proposta. Depois use Preview e escolha Apply ou Reject.'),
    ('Explain → O que você fez?','Ver track, parâmetro, valor e razão das mudanças da versão atual.'),
    ('History no painel','Ler comandos e respostas salvos. É diferente de Version history, que restaura estados de mix.'),
],[174,CW-174],y,9)
paragraph('Se aparecer AI ONLINE · OFFLINE, o sistema não está usando um modelo remoto. Chave inválida, limite de uso ou erro do provider não autorizam nenhuma alteração de áudio.',M,y,CW,9.4,MUTED)

# 11 - Save/export
y=start('10 / Entrega','Salve, reabra e exporte o WAV','O arquivo final usa a Current Mix confirmada e o mesmo renderer DSP. A compensação de comparação A/B não entra no WAV.')
y=step(1,'Confirme a versão desejada','Aplique ou rejeite qualquer proposta pendente. Volte a <b>A Current</b>, confira o nome da versão e ouça o master. Reduza gain se houver clipping; o export recusa um render com pico excessivo.',y)
y=step(2,'Salve o projeto','Use <b>Save</b> ou Ctrl+S. O autosave também grava alterações e roda periodicamente. Para backup ou transferência, copie a pasta .stempilot inteira, não apenas project.json.',y)
y=table(['Dentro de Minha-Musica.stempilot','Conteúdo'],[
    ('project.json','Estado do projeto, papéis, parâmetros, planos e histórico.'),
    ('audio / cache','Cópias das fontes e waveforms/metadados calculados.'),
    ('versions / exports','Snapshots individuais e arquivos WAV exportados.'),
],[215,CW-215],y,9)
y=step(3,'Gere o arquivo final','Clique em <b>Export WAV</b>. Escolha 48 kHz ou 44.1 kHz. O formato é PCM estéreo de 24 bits. Se o sample rate for diferente do projeto, haverá aviso de resampling. Clique em Export WAV na janela.',y)
y=step(4,'Confira fora do programa','Após WAV exportado, use <b>Abrir pasta de exportações</b>. Abra o arquivo em um player externo e escute o começo, o final e a cauda de reverb. O destino fica em exports dentro do projeto.',y)
y=note('Reabrir sem perder o contexto','Feche o aplicativo após salvar. Abra novamente, clique em Open e selecione project.json. Confira papéis, parâmetros e versão atual. Se uma fonte copiada estiver ausente ou alterada, o app avisará em vez de renderizar silenciosamente com outro áudio.',y)

# 12 - exercise and troubleshooting
y=start('11 / Consulta rápida','Teste o fluxo completo','Use o projeto sintético para conhecer os comandos. Ele demonstra DSP e operação; não representa qualidade de mixagem em uma gravação musical real.')
y=paragraph('<b>Exercício de 10 minutos:</b> abra o projeto de teste; toque; prepare LOCAL MIX; use Preview e A/B; Apply; envie o comando composto de vocal + reverb; compare; Apply; pergunte "O que você fez?" em Explain; use Undo; salve; exporte; abra o WAV fora do app.',M,y,CW,10.1)+19
y=table(['O que aconteceu','O que conferir'],[
    ('Não sai áudio','Saída padrão conectada, estéreo, sample rate compatível; Play; tracks sem mute; nenhum solo esquecido. Reabra o projeto após reconectar o dispositivo.'),
    ('B Proposal está desabilitado','Prepare um Mix Plan primeiro. Se o plano for inválido, corrija o pedido ou os papéis.'),
    ('Não há sax / refrão','Corrija o papel do instrumento existente ou marque a região. O app não inventa tracks e seções.'),
    ('Export recusado por clipping','Reduza o master pelo menos pelo valor pedido no aviso e exporte novamente.'),
    ('DSP LOAD alto / áudio instável','Clique em DSP LOAD para reduzir atualização visual. Reduza canais/FX se necessário. Esta versão mantém PCM em RAM.'),
    ('OpenAI não respondeu','Confira chave, modelo, conexão e saldo da API. Use Local Mix enquanto resolve a configuração.'),
],[153,CW-153],y,8.9)
y=table(['Atalho','Ação'],[
    ('Espaço','Play / Pause'),('Ctrl+S','Save'),('Ctrl+Z / Ctrl+Shift+Z','Undo / Redo'),
    ('Enter / Shift+Enter no comando','Enviar / nova linha'),
],[218,CW-218],y,8.9)
paragraph('<b>Limites:</b> 24 stems, mono/estéreo, até 20 min por stem e 3 GiB de PCM por projeto. Sem MIDI, gravação, VST ou export de stems processadas. Separação local: páginas 13 e 14. Prints reais e homologação integral em Windows permanecem pendentes. Consulte README, QA_REPORT e KNOWN_LIMITATIONS.',M,y,CW,8.6,MUTED)

# 13 - New local separation
y=start('12 / Separação local','Uma música. Quatro stems.','A versão 0.2.0 inclui HTDemucs e a identidade visual YCS. A separação é local e funciona sem chave da OpenAI.')
y=step(1,'Abra Separar','Use <b>Separar</b> na barra superior ou <b>Separar uma música em stems</b> na abertura. Leia os requisitos mostrados na janela.',y)
y=step(2,'Escolha a música e o destino','Clique em <b>Selecionar música e separar</b>. Escolha um WAV, FLAC, MP3 ou AIFF de até 10 minutos. Em seguida, escolha a pasta onde guardar o novo projeto.',y)
y=step(3,'Acompanhe o progresso','O app salva o projeto atual, pausa a reprodução e carrega o modelo incluído no instalador. A inferência roda na CPU; pode levar várias vezes a duração da faixa. Você pode minimizar a janela, mas mantenha o app aberto.',y)
y=step(4,'Ou cancele com segurança','Clique em <b>Cancelar</b>. A operação matricial atual precisa terminar antes da interrupção. Os WAVs parciais são removidos e a versão salva do projeto anterior é recarregada quando possível.',y)
y=step(5,'Abra as fontes no mixer','Ao terminar, clique em <b>Abrir stems no mixer</b>. O projeto contém <b>Lead Vocal, Drums, Bass e Other</b>, alinhadas em 00:00. Use Solo para conferir o conteúdo de cada faixa.',y)
y=note('Recursos necessários','Até 10 minutos por música; 2 GB de RAM disponível e 3 GB livres no destino. Recomenda-se um PC com 8 GB de RAM. O modelo de aproximadamente 84 MB já acompanha o pacote.',y)
paragraph('O arquivo original permanece intacto. A função cria novas fontes; não modifica a música selecionada e não envia áudio para servidores.',M,y,CW,9.5,MUTED)

# 14 - Review and mixing after separation
y=start('13 / Depois de separar','Revise. Equilibre. Compare.','As quatro fontes são estimativas de uma rede neural. A revisão em solo ajuda a identificar vazamentos e artefatos antes de aplicar processamento.')
y=table(['Fonte no projeto','Conteúdo esperado'],[
 ('Lead Vocal','Voz estimada; pode incluir outras vozes e reverberação.'),
 ('Drums','Bateria e parte da percussão. Não separa kick e snare individualmente.'),
 ('Bass','Baixo estimado. Pode conter vazamento de outros graves.'),
 ('Other','Demais instrumentos juntos, como guitarras, teclas e synths.'),
],[125,CW-125],y,9.5)
y=step(1,'Comece com LOCAL MIX','Escolha um estilo, prepare a proposta e ouça Preview. O balanço inicial não é aplicado automaticamente. Compare A/B e confira o headroom antes de Apply.',y)
y=step(2,'Peça uma mudança musical','Exemplo: <b>traz o vocal mais pra frente e coloca um pouco mais de reverb</b>. Leia as ações por track, compare e aplique somente se gostar. Explain mostra os parâmetros e motivos; Undo restaura a versão anterior.',y)
y=step(3,'Encontre seus WAVs','O novo projeto fica na pasta escolhida, com sufixo Stems. As fontes separadas estão dentro de <b>audio</b>. Export WAV gera a mix estéreo processada, não um lote de stems com efeitos.',y)
y=note('Formato e transparência','O separador produz WAV float32 estéreo a 44.1 kHz. O projeto usa o sample rate selecionado em New, com 48 kHz por padrão; se necessário, o app informa o resampling. A soma das fontes não garante reconstrução perfeita da música.',y,AMBER)
paragraph('<b>Limite de validação:</b> os testes com pesos reais confirmam quatro arquivos distintos, alinhamento, cancelamento e persistência. Não substituem escuta em música com voz humana nem a homologação da interface instalada em Windows. Prints reais continuam pendentes nesta edição.',M,y,CW,9.1,MUTED)

assert page_number == 14
c.save()
print(OUT)
