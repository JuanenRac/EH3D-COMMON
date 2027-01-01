<!-- =============================================================================
EH3D-COMMON
Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
GPL-3.0-or-later - see LICENSE
============================================================================= -->

<p align="center">
  <img src="images/EH3D_BANNER.svg" alt="EH3D-COMMON banner" width="100%">
</p>

# 🧱 EH3D-COMMON

<p align="center"><a href="README.md">🇺🇸 English</a> | <a href="README_spa.md">🇪🇸 Español</a> | <a href="README_fra.md">🇫🇷 Français</a> | <a href="README_ita.md">🇮🇹 Italiano</a> | <a href="README_deu.md">🇩🇪 Deutsch</a> | <a href="README_zho.md">🇨🇳 中文</a> | <a href="README_jpn.md">🇯🇵 日本語</a> | 🇵🇹 <b>Português</b></p>

### O modelo de dados partilhado da EH3D Fabrication Suite: contentor de projeto, metadados, verificações de integridade e telemetria de máquina

<p align="center">
  <img src="https://img.shields.io/badge/License-GPL%203.0--or--later-blue.svg" alt="GPL 3.0 or later">
  <img src="https://img.shields.io/badge/Stack-Rust-DEA584.svg" alt="Rust">
  <img src="https://img.shields.io/badge/Languages-8-00E5FF.svg" alt="Languages">
  <img src="https://img.shields.io/badge/Version-0.5.7-0f6cbd.svg" alt="Version">
  <img src="https://img.shields.io/badge/Maturity-functional-2EA043.svg" alt="Maturity">
</p>

---

**Verificação de honestidade - o que funciona hoje:** uma biblioteca em Rust com o contentor de projeto (`.eh3dproj`), os metadados de um projeto, as verificações de integridade SHA-256, os tipos de telemetria de máquina e as cores da suite, mais a base de firmware que cada nó ESP32 da suite copia (95 ficheiros e a ferramenta que mantém as cópias idênticas). 1606 testes correm num computador. Os programas de furação e de fresagem e a interface moderna leem os seus ficheiros e desenham os seus trabalhos com os crates partilhados; nada aqui foi executado numa máquina nem numa placa.

---

> **Estado de segurança (safety) e de segurança informática:** esta biblioteca não é um sistema de segurança (safety) e nenhuma máquina foi controlada com ela. O contentor deteta um pacote danificado ou alterado por acidente, mas o pacote `.eh3dproj` não está assinado nem cifrado: não prova quem escreveu um projeto (o projeto `.eh3d` do `eh3d-project` pode ser assinado, e os seus ramos cifrados). Um pacote de outra pessoa é uma entrada não confiável, por isso os nomes, os tamanhos e o número de entradas são limitados.

## 📋 Num relance

| | |
|---|---|
| Versão | `0.5.7` |
| Maturidade | Funcional |
| Testes | 1606 |
| Tecnologias | Rust (crate de biblioteca) e C++17 (base de firmware) |
| Em hardware real | Não se aplica: uma biblioteca de dados, nada aqui fala com uma máquina; a base de firmware nunca correu numa placa |

**Ir para:** [Visão geral](#-visão-geral) · [Arquitetura](#-arquitetura) · [Início rápido](#-início-rápido) · [Testes](#-testes) · [Estrutura](#-estrutura-do-repositório) · [Relacionados](#-projetos-relacionados)

## 🚦 Estado do projeto

Cada linha é uma parte deste repositório e a luz diz até onde chega hoje. É escrita com o que o repositório consegue demonstrar (testes, compilações, execuções), não com o que está previsto.

🟢 Feito e verificado · 🟡 Funciona, com limites conhecidos · 🟠 Feito a meio ou ainda por verificar · 🔴 Por fazer ou a não funcionar

| Área | Estado | O que significa aqui |
|---|---|---|
| Contentor | 🟡 | `.eh3dproj` é um ZIP padrão com um registo SHA-256 de cada entrada; lê, escreve e recusa entradas danificadas, alteradas, não listadas ou inseguras. Até agora só os seus próprios testes o leem e escrevem. |
| Metadados | 🟡 | Os metadados de um projeto (unidades, zero, camadas, ferramentas, trajetórias, fiduciais) são validados e levam uma versão de formato semântica; ainda não há migração porque 1.0.0 é o primeiro formato. |
| Telemetria e tema | 🟡 | Eixos, fuso, estados da máquina, os códigos de alarme GRBL com a sua gravidade e as cores da suite com verificação de contraste, tudo testado. |
| Testes | 🟡 | Passam 1606 testes (`cargo test --workspace`): 26 nos módulos e 35 sobre o contentor do crate principal, e 1545 nos trinta e dois crates partilhados. |
| Segurança | 🟡 | Recusam-se nomes inseguros, entradas demasiado grandes ou numerosas e qualquer entrada alterada; o pacote não está assinado nem cifrado e não teve revisão independente. |
| Base de firmware | 🟠 | 95 ficheiros mantidos idênticos por `tools/sync_firmware_base.py`: 50 partilhados pelos nós ESP32 EH3D-NODE-BUNGARD e EH3D-NODE-BUNGARD-AUX (48 deles pelos dois, e 33 também por EH3D-NODE-PNP-HEAD e EH3D-NODE-PNP-FEEDER; testados só num computador, através dos testes de anfitrião desses dois nós) e 45 partilhados pelos dois ecrãs tácteis EH3D-NODE-BUNGARD-HMI e EH3D-NODE-HMI-GUI; nunca executada numa placa. |
| Uso por outros programas | 🟡 | Os crates do workspace são usados por programas da suite (por caminho, com os repositórios lado a lado); a tabela sob a introdução diz quais. |
| Documentação | 🟡 | README em oito idiomas, a descrição do formato e o guia da base de firmware; a CI compara-os com o manifesto e o registo de alterações. |

## 🎯 Visão geral

* O **contentor de projeto**: um pacote `.eh3dproj` é um arquivo ZIP padrão com `project.json`, `integrity.json` e as pastas `layers/`, `toolpaths/` e `vision/`. A escrita é determinista (o mesmo conteúdo dá os mesmos bytes) e passa por um ficheiro temporário.
* Os **metadados** de um projeto: nome, identidade, unidades, zero da peça, camadas, ferramentas, trajetórias e fiduciais, com uma versão de formato semântica (hoje 1.0.0). Uma versão maior mais recente é recusada em vez de ser entendida a meio; uma mais antiga precisa de uma migração registada, e ainda não existe nenhuma.
* O **registo de integridade**: o SHA-256 e o tamanho de cada entrada. Um pacote cuja entrada mudou, falta ou não está listada não abre.
* Os **limites**: recusam-se os nomes de entrada que poderiam sair da pasta do pacote, e também as entradas demasiado grandes ou numerosas.
* Os **tipos de telemetria**: eixos, fuso, estados da máquina lidos das palavras de estado e os nove códigos de alarme GRBL com a sua gravidade (aviso ou crítico; um código desconhecido conta como crítico).
* O **texto da compilação**: que compilação de um programa está a correr (repositório, versão, commit e tipo) como um JSON pequeno que o binário leva, com um leitor estrito e os códigos `EH3D-BUILD-001` a `EH3D-BUILD-008` ([docs/BUILD.md](docs/BUILD.md)).
* O **tema**: as cores da suite, com uma verificação de contraste WCAG que os testes aplicam a cada cor de texto e de estado.
* A **base de firmware dos nós** (`firmware_base/`, com `tools/sync_firmware_base.py`): a parte do firmware dos nós ESP32 que todos os nós EH3D partilham - o documento de definições, a rede, o servidor do painel, utilizadores e sessões, a atualização com reversão, o registo, a autoproteção e os testes que os acompanham - escrita uma vez com o nome do projeto como marcadores. Cada nó guarda a sua cópia e compila por si; a ferramenta escreve a base em cada nó e avisa quando uma cópia se desviou.
* Os **crates partilhados** do workspace: `eh3d-view` (o trabalho na mesa, onze temas, as palavras da interface em oito línguas), `eh3d-archive` (trabalhos em arquivos ZIP), `eh3d-bungard-formats` (os ficheiros Excellon, HP-GL, tabelas de ferramentas e configuração, os contornos Gerber e DXF), `eh3d-controller` (a interface dos controladores de máquina, GRBL, Marlin e Klipper, cujo curso máximo se pode ler, e as máquinas simuladas em que são testados, com um cabo que estraga as mensagens segundo uma semente), `eh3d-filedialog` (as janelas Abrir e Guardar) e `eh3d-fleet` (as máquinas e estações do servidor) e `eh3d-serverclient` (o cliente único do servidor: início de sessão e renovação, os erros por código em oito idiomas, novas tentativas, o estado da ligação, uma fila para os pedidos que esperam enquanto o servidor está ausente, a cache do contrato que repara nas rotas retiradas, as métricas da ligação, os cabeçalhos e os corpos em bytes com a regra da etiqueta do armazém de projetos (`ETag`, `If-Match`, as recusas 428 e 412) e uma pesquisa mDNS opcional, desligada por omissão; o painel das suas definições, a lista de sessões e o indicador da ligação estão em `eh3d-view`), e `eh3d-dock` (a moldura das janelas profissionais: painéis que se acoplam, flutuam, se recolhem e se bloqueiam, áreas de trabalho com nome, uma barra de menus declarada como dados e atalhos de teclado, em oito idiomas; o desenho com egui é a funcionalidade `gui`; guia em [docs/DOCKING.md](docs/DOCKING.md)). Os três kits (`eh3d-i18n`, `eh3d-gui-kit` e `eh3d-cli-kit`: as oito línguas, o andaime de uma janela e o de um comando; guia em [docs/KITS.md](docs/KITS.md)) reúnem o que vários programas copiavam cada um. Os três catálogos (`eh3d-tools`, `eh3d-packages` e `eh3d-profiles`: as ferramentas de corte, os encapsulamentos das peças e os perfis dos fabricantes; vazios até o dono importar um ficheiro; guia em [docs/CATALOGS.md](docs/CATALOGS.md)) reúnem o que cada programa guardava numa tabela própria. Com ele um programa da família PHOENIX põe a sua cor nos destaques da sua janela e guarda os projetos recentes na pasta do utilizador. `eh3d-gpucanvas` é uma área de desenho 2D na placa gráfica (wgpu; nativa, e WebGL2 ou WebGPU num navegador) para os desenhos dos programas, com desenho sem janela e medida dos tempos por fotograma; guia em [docs/GPUCANVAS.md](docs/GPUCANVAS.md). `eh3d-update-notice` avisa um programa de que foi publicada uma nova versão: está desligado até a pessoa o ligar, verifica o registo assinado da release, não transfere nem instala nada e não envia nada sobre a pessoa; guia em [docs/UPDATE_NOTICE.md](docs/UPDATE_NOTICE.md).
* **As vistas padrão da máquina:** `eh3d_view::views` desenha a mesa e o volume da máquina de cima (uma planta verdadeira: X para a direita, Y para cima, a altura não desloca o ponto), de frente (X para a direita, Z para cima), de lado (Y para a direita, Z para cima) e na vista isométrica habitual, todas com a mesma escala nos dois eixos do ecrã, e ajusta qualquer uma delas a uma caixa da máquina numa área de píxeis com uma margem. A projeção de `Iso` não muda.
* **A altura da mesa e o nó da cabeça de furação:** `eh3d-levelling` guarda o mapa de alturas da mesa de uma máquina (uma grelha de pontos medidos, a superfície entre eles por interpolação, a inclinação e a diferença, a correção do Z de um trabalho e uma forma de texto para guardar o mapa), e `eh3d-aux` é o cliente do EH3D-NODE-BUNGARD-AUX (o seu estado, a sua medição da mesa, a sua câmara como MJPEG, os pedidos com o token e um pequeno cliente HTTP).

## 🧩 Papel no EH3D

O EH3D-COMMON é a base da suite. Cada programa leva os crates do seu workspace de que precisa (tabela seguinte). Há dois formatos de projeto: o pacote `.eh3dproj` e o projeto `.eh3d` com um ramo por programa (`eh3d-project`). A base do firmware dos nós também vive aqui, e os nós EH3D têm uma cópia.

| Crate (`eh3d-`) | Usado por (`EH3D-`) |
|---|---|
| archive | BUNGARD-GUI, DRILLPRO |
| attachpanel | PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP |
| auxnode | BUNGARD-GUI |
| cli-kit | COMPONENT-INTELLIGENCE, DESIGN-EXPLORER, DESIGN-HISTORY, DESIGN-VERIFIER, LAB-BRIDGE, MANUFACTURING-PROFILE, PROJECT-PASSPORT, THERMAL-LAB, VALIDATION-LAB |
| container | DESIGN-HISTORY, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP, SERVER, SUITE-LAUNCHER |
| controller | AUTOLEVEL, PHOENIX-CNC, SERVER |
| corpus | AUTOLEVEL, CORE-LIBS, GERBERVIEWER, ISOCAM, STENCILCAM |
| diagnostic | PHOENIX-PCB, SERVER |
| dock | PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP |
| filedialog | PHOENIX-CNC, PHOENIX-PCB |
| fleet | BUNGARD-GUI, DRILLPRO, SERVER |
| formats | BUNGARD-GUI, CORE-LIBS, DRILLPRO, ISOCAM, ROUTEPRO |
| gpucanvas | PHOENIX-PCB |
| gui-kit | AUTOLEVEL, CAM-DEBUGGER, GERBERVIEWER, ISOCAM, STENCILCAM |
| i18n | AUTOLEVEL, BUNGARD-GUI, CAM-DEBUGGER, COMPONENT-INTELLIGENCE, DESIGN-EXPLORER, DESIGN-HISTORY, DESIGN-VERIFIER, GERBERVIEWER, ISOCAM, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PNP, PROJECT-PASSPORT, STENCILCAM, THERMAL-LAB, TOOL-MANAGER, VALIDATION-LAB |
| image | PHOENIX-LASER, VISION-STUDIO |
| inspect | BUNGARD-GUI, SERVER |
| levelling | AUTOLEVEL, BUNGARD-GUI, DRILLPRO, PHOENIX-CNC, ROUTEPRO |
| materials | BUNGARD-GUI, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, SERVER, THERMAL-LAB, TOOL-MANAGER |
| printers, printmaterials | PHOENIX-3DP |
| project | AUTOLEVEL, CAM-DEBUGGER, DESIGN-HISTORY, DRILLPRO, GERBERVIEWER, ISOCAM, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP, PROJECT-PASSPORT, ROUTEPRO, SERVER, STENCILCAM, SUITE-LAUNCHER |
| safepath | COMPONENT-INTELLIGENCE, DESIGN-EXPLORER, DESIGN-HISTORY, DESIGN-VERIFIER, MANUFACTURING-PROFILE, PROJECT-PASSPORT, THERMAL-LAB, VALIDATION-LAB |
| serverclient | AUTOLEVEL, BUNGARD-GUI, CAM-DEBUGGER, DRILLPRO, ISOCAM, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP, STENCILCAM, TOOL-MANAGER, VISION-STUDIO, WATCH |
| summary | DRILLPRO, PHOENIX-CNC, ROUTEPRO, SERVER |
| tools | TOOL-MANAGER |
| updatenotice | BUNGARD-GUI, ISOCAM, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PNP, STENCILCAM |
| view | BUNGARD-GUI, DRILLPRO, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP, VISION-STUDIO |

## 🏛️ Arquitetura

<p align="center">
  <img src="images/architecture.svg" alt="Arquitetura de EH3D-COMMON: quem o usa, o que contém e de que depende" width="100%">
</p>

Como as partes deste repositório se encaixam: quem o usa, o que contém e de que depende. A imagem é desenhada a partir de `docs/architecture.json` e verificada com o código.

## ✨ Funcionalidades

* **Escrita determinista e atómica:** o mesmo projeto dá sempre os mesmos bytes e o ficheiro é escrito através de um temporário, por isso uma escrita falhada não deixa um pacote a meio.
* **Tudo verificado na leitura:** primeiro nomes, número e tamanhos, depois o registo de integridade contra cada entrada e por fim os metadados; o primeiro problema para a leitura com um erro tipado.
* **Um formato que qualquer ferramenta abre:** ZIP simples (só deflate) e JSON simples, legíveis sem este crate; `docs/FORMAT.md` é o contrato escrito.
* **Os leitores continuam compatíveis:** lê-se a mesma versão maior ignorando o que não se conhece; uma versão maior mais recente é recusada.
* **Códigos de alarme que não se perdem:** um código que este crate não conhece fica como `Unknown(n)` e é tratado como crítico.
* **Uma base de firmware para todos os nós:** edita-se onde surgiu a necessidade, faz-se `import`, faz-se `sync` nos outros e o `check` da CI avisa quando uma cópia se desvia.
* **O analisador de qualidade e o anel de LEDs da cabeça:** `eh3d-inspect` julga uma foto da câmara da cabeça de furação (furos que existem, redondos, do tamanho certo e no sítio; canais fresados tão largos como a ferramenta, regulares e sem estreitamentos; uma foto boa o bastante para julgar) com um perfil de tolerâncias, e diz aprovado, reprovado ou não avaliável. De fábrica, o que não foi possível julgar conta como reprovado; `fail_on_unknown: false` no perfil faz dizer «não avaliável». `eh3d-aux` também liga e desliga o anel de LEDs da câmara, mostra a cores como correu uma verificação, tira uma foto e entrega o perfil ao servidor.
* **O diagnóstico e o contentor dos formatos novos:** `eh3d-diagnostic` é o achado comum de todo o leitor (um código estável, uma gravidade, uma mensagem, onde aconteceu, uma forma JSON e uma forma ocultada). `eh3d-container` guarda o que todos os contentores de projeto partilham: os parâmetros de um formato, o registo de integridade, o JSON canónico, a política estrita de nomes e ZIP com os códigos `EH3D-PKG-001` a `EH3D-PKG-033`, um leitor em fluxo com limites, um escritor determinista em fluxo e a substituição atómica do destino (repetida por instantes se outro programa tiver o ficheiro no Windows). O código `.eh3dproj` 1.0.0 deste crate não muda. A pasta `crates/auxnode` é o pacote `eh3d-aux`.
* **O contentor de projeto com ramos (`eh3d-project`):** um ficheiro `.eh3d` com um ramo por programa (`pcb/`, `cad/`, `3dp/`, `laser/`, `cnc/`, ...), `common/` com metadados opcionais, `docs/` para a documentação nas oito línguas e `manufacturing/`, que guarda um pacote `.eh3dproj` 1.0.0 e o devolve byte a byte. Cada programa escreve apenas o seu próprio ramo e os bytes dos outros nunca mudam; um ramo derivado de outro é notado quando a sua origem mudou; um ramo desconhecido é conservado tal como está. Os códigos `EH3D-PKG-015` a `EH3D-PKG-033` são deste contentor. Os ramos e o projeto inteiro podem ser assinados com Ed25519 (`ed25519-dalek`): as chaves são ficheiros fora do projeto, nunca são impressas nem guardadas nele, e ao abrir é dito de cada assinatura se existe e é válida, se não existe ou se é inválida. O selo tem os seus registos e verificações; um ramo pode ser cifrado com uma palavra-passe (Argon2id e XChaCha20-Poly1305, nenhuma crate nova; os nomes e tamanhos dos seus ficheiros continuam visíveis; ver `docs/adr/0005-eh3d-branch-encryption.md`). O que cada programa faz com o seu ramo (guardar, abrir, importar com relatório, tirar de outro ramo, avisos de desatualização) é partilhado no módulo `appbranch`. O formato está em `docs/FORMAT_EH3D.md` e o comando `eh3d-project info|verify|extract-branch|keygen|protect-key|sign|sign-request|encrypt-branch|decrypt-branch` espreita um ficheiro. Os programas que fazem algo a partir do trabalho (visualizador, stencils, isolamento, furação, fresagem) leem-no e guardam o resultado com o módulo `manufacturing`, e as janelas partilham o que mostram antes de escrever (`suiteview`, com os textos nas oito línguas em `suitetext`). Ao guardar não se volta a comprimir o que não mudou (anexos incluídos), e cada entrada do novo ficheiro é verificada antes de substituir o anterior. A escrita sobre um projeto que outro programa guardou depois de ter sido lido é recusada (`EH3D-PKG-025`), uma assinatura só é substituída com o acordo da pessoa (`EH3D-PKG-026`), uma chave secreta pode ser protegida por uma palavra-passe (Argon2id e XChaCha20-Poly1305) e só se memoriza o caminho da chave usada (`docs/adr/0004-eh3d-safe-writes-and-keys.md`).
* **Anexos de um projeto:** qualquer ficheiro (folhas de dados, manuais, documentos de escritório, projetos e desenhos, vídeo, som ou outro) pode viajar dentro do `.eh3d`, guardado uma única vez e ligado aos componentes do desenho que o usam (referência, valor ou código do fabricante), ou apenas como ligação com o endereço e o hash. Programas, scripts, documentos com macros, ficheiros comprimidos e páginas que podem executar código são marcados como perigosos e só são retirados quando uma pessoa concorda; nada é executado nem transferido. Até 1 GB por anexo (configurável), 4 GB para o projeto. Comandos `eh3d-project attach`, `attachments`, `extract-attachment` e `detach`; o formato está em `docs/FORMAT_EH3D.md` e `docs/adr/0003-eh3d-attachments.md`. Um programa mostra-os com o painel «Anexos» abaixo quando o monta.
* **O leitor de imagens:** `eh3d-image` lê ficheiros PGM e PNG como níveis de cinzento (cinzento, cor, paleta ou transparente, de 8 ou 16 bits, com a transparência contada como branco) com limites de tamanho para que um ficheiro hostil não possa pedir gigabytes, redimensiona uma imagem com um filtro de caixa e desenha discos nela. A gravação a laser e o localizador de fiduciais usam-no em vez de uma cópia cada um.
* **A verificação antes de um trabalho arrancar:** `eh3d-summary` segue no papel os passos exatos de um plano (o bit de passo e o de direção de cada eixo, os fins de curso que engolem o que vai para lá deles) para saber até onde vai cada eixo e quanto dura o trabalho, encontra o plano que sai do curso da máquina antes de um motor rodar, faz as verificações de bom senso do trabalho (uma unidade errada, um trabalho maior do que a mesa ou longe do seu canto, uma escala diferente de 1) com limiares que vêm do ajuste da máquina, e diz tudo isso nos oito idiomas. O programa de furação, o de fresagem, a interface moderna e o servidor mostram o mesmo resumo.
* **A base de dados de materiais de placa:** `eh3d-materials` guarda laminados, prepregs, flex, núcleos metálicos e placas de PTFE com os valores que cada fabricante publica (cada registo indica a sua folha de dados e um valor que a folha não dá fica vazio), verifica-os ao carregá-los (identificadores únicos, Dk, Df, Tg e Td credíveis), responde por identificador, fabricante, tipo e Tg, Dk e Df mínimos, interpola Dk e Df entre as frequências publicadas sem nunca extrapolar, dá a vista pequena de que o programa da máquina precisa e classifica os documentos de referência conforme aquilo a que servem (uma CNC que fura e fresa placas, ou a ferramenta de projeto). Uma temperatura de transição vítrea que a folha só dá como limite («acima de 280 C») é guardada à parte das medidas. O mesmo crate tem uma segunda família para os materiais que uma fresadora CNC ou um laser trabalha (55 madeiras, plásticos, metais, material de placa, papel, couro, tecido, borracha, espuma e vidro, com o nome em oito línguas): diz o que um laser pode fazer com cada um e porque não (o PVC, o ABS, o policarbonato, o vinil, a fibra de carbono e semelhantes são recusados com o perigo que há por trás) e dá pontos de partida para uma fresadora e um laser, interpolados entre pontos conhecidos, nunca extrapolados e nunca marcados como verificados; o guia é [docs/MACHINING.md](docs/MACHINING.md). Os seus erros têm os códigos `EH3D-MAT-001` a `EH3D-MAT-015`.
* **A base de dados de materiais de impressão 3D:** `eh3d-printmaterials` guarda filamentos FDM e resinas fotopolimerizáveis (SLA, DLP, LCD, MSLA) com os valores que cada fabricante publica (cada registo indica a sua fonte, diz que não foi testado numa máquina e não tem preço), verifica-os ao carregá-los, responde por material, bico, mesa, carga e impressora, dá o peso de um metro, a secagem e o bico endurecido de que um filamento precisa, e a exposição de uma resina para uma impressora e uma altura de camada, interpolada entre pontos conhecidos e nunca extrapolada, com os avisos em oito idiomas. A base inicial de cerca de 475 filamentos vem em parte de uma base de dados aberta com licença MIT (o aviso está no crate). Os seus erros têm os códigos `EH3D-PMAT-001` a `EH3D-PMAT-009`; o guia é [docs/FILAMENTS.md](docs/FILAMENTS.md).
* **O catálogo de impressoras 3D:** `eh3d-printers` guarda, de cada modelo, o volume de impressão, os bicos, se é fechada, as temperaturas máximas, o sistema multicor, a família do programa que falaria com ela e os ficheiros que aceita, cada dado com a página pública do fabricante e nenhum testado numa máquina (por agora as Bambu Lab A1, P1P e P1S, três modelos da Creality e dois da Artillery; cada página diz que valores foram lidos nela e quais falta confirmar, e a velocidade, a aceleração e o caudal máximos quando o fabricante os publica). Dá filamentos de partida da base de materiais, com os motivos contra os que a máquina não consegue imprimir, e processos calculados a partir do bico, em oito idiomas; o guia é [docs/PRINTERS.md](docs/PRINTERS.md).
* **O visualizador de anexos:** `eh3d-viewer` mostra dentro de um programa as folhas de dados, os manuais e outros ficheiros de um projeto: páginas PDF com zoom e pesquisa (PDFium sem motor de scripts, numa versão e num SHA-256 fixos, carregado apenas a partir da pasta do programa), imagens, texto, Markdown e o texto e as tabelas dos documentos de escritório. Os programas, os scripts, os ficheiros com macros e os arquivos comprimidos mostram um aviso e perguntam antes de algo sair do programa; um programa ou um script nunca é executado. O painel é a funcionalidade `gui`, os textos estão em oito idiomas e os programas mostram-no através do painel de anexos descrito abaixo; o guia é [docs/VIEWER.md](docs/VIEWER.md).
* **Uma única classificação de ficheiros e o painel «Anexos»:** `eh3d-filekind` é o único sítio que diz o que é um ficheiro anexado, se é perigoso e que nome pode ter num disco; os programas, os scripts, os ficheiros com macros, os ficheiros comprimidos, HTML, SVG **e os tipos que a suite não conhece** pedem confirmação antes de serem extraídos ou abertos. `eh3d-attachpanel` é o painel que um programa PHOENIX monta com poucas linhas: a lista do projeto, anexar um ficheiro ou uma ligação, ligar a um componente, extrair e remover perguntando antes, e o visualizador ao lado, em oito idiomas; um ficheiro de definições que contém o token do servidor não é colocado num projeto. O guia é [docs/ATTACHMENTS_PANEL.md](docs/ATTACHMENTS_PANEL.md). O painel lê os seus limites no ficheiro de definições do programa (`attachments.max_mb`, `viewer.max_*_mb`), recebe os ficheiros largados sobre ele e calcula o SHA-256 de um ficheiro grande sem parar a janela.
* **Oito línguas:** as palavras da interface partilhada (`eh3d-view`) existem em inglês, espanhol, italiano, alemão, francês, português (de Portugal), chinês e japonês. O código `pt-br` é lido como português e `fr-ca` como francês; o código de qualquer outra língua é desconhecido e o programa mantém a língua que tinha.

## 🔒 Segurança e proteção

O contentor lê ficheiros que outras pessoas podem enviar, por isso cada verificação abaixo é uma defesa contra um pacote hostil ou danificado, e cada uma tem o seu teste.

| Ameaça | Defesa |
|---|---|
| Um nome que sai da pasta do pacote (`../x`, `/etc/x`, `C:\x`) | `check_entry_name` recusa um nome vazio, absoluto ou demasiado longo (mais de 240 bytes), uma barra invertida, dois pontos, um carácter de controlo e qualquer parte vazia, `.` ou `..`, ao escrever e outra vez para cada nome encontrado num ZIP |
| Uma bomba zip ou um pacote com um número enorme de entradas | no máximo 10 000 entradas, 256 MiB por entrada e 1 GiB no total; a leitura de uma entrada pára um byte acima do seu limite |
| Uma entrada alterada pelo caminho (por acidente ou de propósito) | o SHA-256 e o tamanho de cada entrada são comparados com `integrity.json`; uma entrada diferente, em falta ou não listada faz recusar todo o pacote |
| Duas entradas com o mesmo nome | recusadas como duplicado na leitura, e uma entrada substituída na escrita mantém uma só cópia |
| Um pacote de um programa mais recente | uma versão maior de formato mais recente é recusada em vez de ser entendida a meio |
| Metadados incoerentes (nome vazio, id de ferramenta repetido, NaN, diâmetro negativo, uma camada fora de `layers/`) | `validate` corre antes de escrever e depois de ler; um projeto inválido não pode ser escrito |
| Sem código unsafe | o crate é `#![forbid(unsafe_code)]` |

**O que não é defendido:** o pacote `.eh3dproj` não está assinado nem cifrado. Quem puder reescrever as entradas pode reescrever também o registo de integridade, por isso deteta danos e acidentes, não um autor. A biblioteca não teve revisão independente. Comunique uma vulnerabilidade em privado (ver [SECURITY.md](SECURITY.md)).

## 🔌 Interfaces

| Interface | O que é | Onde |
|---|---|---|
| API Rust | `Package` (`new`, `add_entry`, `entry`, `entry_names`, `integrity`, `write`, `write_to_path`, `to_bytes`, `read`, `read_from_path`), `ProjectMetadata` (`new`, `validate`, `to_json`, `read_metadata`), os tipos de telemetria e `theme`, `build` | `src/` |
| Formato de ficheiro | `.eh3dproj`: um ZIP com `project.json`, `integrity.json` e as pastas de dados `layers/`, `toolpaths/` e `vision/` | [docs/FORMAT.md](docs/FORMAT.md) |
| Erros | um só enum `Error`: `Io`, `Json`, `Zip`, `UnsupportedFormat`, `MissingEntry`, `Integrity`, `UnsafePath`, `DuplicateEntry`, `TooLarge`, `InvalidMetadata` | `src/error.rs` |
| Ferramenta da base de firmware | `python tools/sync_firmware_base.py check`, `sync`, `import <nó>` e `status` | [docs/FIRMWARE_BASE.md](docs/FIRMWARE_BASE.md) |
| Linha de comandos | `eh3d-project`, executa-se com `cargo run -p eh3d-project -- --help` | [docs/FORMAT_EH3D.md](docs/FORMAT_EH3D.md) |

Este repositório não tem servidor; o cliente de um servidor é `crates/serverclient`. O seu programa de linha de comandos, `eh3d-project`, não abre nenhuma ligação de rede. Estes são os seus comandos para os ramos de fabrico e os pacotes para uma fábrica (nenhum foi experimentado com uma fábrica real; `--help` mostra todos os comandos):

| Comando | O que faz |
|---|---|
| `new FILE --name NAME [--units UNITS]` | Cria um projeto `.eh3d`. As unidades são `millimetres` se não forem indicadas outras. |
| `fabrication create FILE BRANCH DIR [--replace]` | Cria um ramo de fabrico a partir de uma pasta organizada como o ramo. `BRANCH` é um de `code`, `firmware`, `assembly`, `test`, `production`, `product`; `production` recebe `lots/<lot>/...`. `--replace` é necessário para escrever por cima de um ramo, ou de um lote com outro conteúdo. As ligações, as chaves privadas, os ficheiros `.env` e os que contêm uma palavra-passe ou um token são recusados, com o nome do ficheiro e o motivo; dentro de `src/` de `code`, o controlo de versões, os resultados da compilação e as pastas de dependências ficam de fora e são indicados. Num ficheiro com bytes zero (uma imagem de firmware) uma chave PEM só conta como bloco completo (cabeçalho, corpo base64 e linha `END`), pelo que são aceites os cabeçalhos que uma biblioteca TLS traz como texto. |
| `fabrication list FILE [--json]` | Lista os ramos de fabrico que o projeto tem: número de ficheiros, cifrado ou não, inventário e lotes. |
| `fabrication validate FILE` | Verifica o projeto e esses ramos e termina com `VALIDATE=PASS` ou `VALIDATE=FAIL` (código de saída 2). Um ramo cifrado não é examinado. |
| `profiles [NAME]` | Mostra em JSON os perfis de exportação (`pcb-fab`, `assembly`, `ems`, `developer`, `return`), para editar e voltar a indicar com `--profile-file`. |
| `export FILE OUT (--profile NAME \| --profile-file FILE)` | Escreve um ficheiro novo para uma fábrica, um fornecedor ou um programador, assinado com `--key KEYFILE`; o original não muda e nenhum ficheiro é substituído. Sem `--yes` apenas lista o que sairia. `--include` e `--exclude` alteram os ramos; `code`, `cad` e as pastas `origin/` só saem com `--mark`, exceto em `developer`. `--revision` e `--created` ficam registados em `common/release.json`, e `--sign-branches` volta a assinar os ramos que perderam a assinatura pelo caminho. Recusa um original que não passa a verificação, chaves privadas, ficheiros `.env` e os que contêm uma palavra-passe ou um token (indicando o ficheiro e o motivo), imagens de firmware sem o seu inventário e dados pessoais em `production`, e avisa das licenças copyleft ou desconhecidas. |
| `sign-request REQUEST --key KEYFILE [--source FILE] [--out FILE] [--password-stdin] [--yes]` | Assina, no computador do proprietário, o pacote que um servidor preparou (a resposta de `export/prepare`): a chave secreta nunca sai do computador. Só se assina o registo de um pacote, e apenas com a chave para a qual o pedido foi feito. Sem `--yes` apenas mostra o que seria assinado (código 3). A resposta para `export/sign` vai para a saída padrão ou para `--out`. Ver [docs/SIGN_REQUEST.md](docs/SIGN_REQUEST.md). |
| `import-results FILE RESULTS [--pubkey KEY.pub]... [--accept-unsigned] [--replace] [--yes]` | Traz para `production` os lotes de um pacote `return` do mesmo projeto, byte a byte. Sem `--yes` apenas mostra as assinaturas, as unidades e as notas. Os resultados são recusados a menos que a assinatura do ficheiro, ou a de cada lote, seja verificada com uma chave de `--pubkey`; `--accept-unsigned` importa-os mesmo assim e diz isso. Um lote já existente com outro conteúdo precisa de `--replace`; nomes de pessoas, endereços de correio eletrónico e números de telefone são recusados. A assinatura do projeto é retirada, por isso é preciso assiná-lo de novo. |

```text
eh3d-project new product.eh3d --name "My product"
eh3d-project fabrication create product.eh3d code code/
eh3d-project fabrication list product.eh3d
eh3d-project export product.eh3d factory.eh3d --profile ems
eh3d-project export product.eh3d factory.eh3d --profile ems --key owner.key --yes
eh3d-project import-results product.eh3d return.eh3d --pubkey factory.pub --yes
```

Códigos de saída: 0 feito, 1 falha, 2 utilização errada ou verificação não superada, 3 falta um consentimento (`--yes`, `--replace`). Uma assinatura que não se verifica é recusada, mas um ficheiro sem assinatura, ou assinado com uma chave que não foi indicada, é aceite: leia as linhas das assinaturas. Uma nota é texto livre e nenhuma verificação encontra todos os nomes, por isso leia as notas.

## ⚙️ Configuração

A biblioteca não tem ficheiro de configuração: os seus limites são constantes do código, listadas aqui para que se saiba o que um pacote pode conter. A versão do formato faz parte do ficheiro, não é uma definição.

| Valor | Limite | Onde |
|---|---|---|
| Entradas num pacote | de 1 a 10 000 | `MAX_ENTRIES` em `src/container.rs` |
| Tamanho de uma entrada | até 256 MiB (268 435 456 bytes) | `MAX_ENTRY_BYTES` |
| Tamanho de todas as entradas juntas | até 1 GiB | `MAX_TOTAL_BYTES` |
| Comprimento do nome de uma entrada | de 1 a 240 bytes | `check_entry_name` |
| Pastas de dados | só `layers/`, `toolpaths/`, `vision/` | `DATA_FOLDERS` em `src/project.rs` |
| Versão do formato | 1.0.0 (lê-se a mesma versão maior, recusa-se uma mais recente) | `FORMAT_VERSION` |
| Diâmetro da ferramenta | finito e maior que 0 | `ProjectMetadata::validate` |

A base de firmware tem o seu próprio documento de definições (`node_settings.hpp`, `config_common.hpp`); os seus valores pertencem a cada nó e estão descritos no README do EH3D-NODE-BUNGARD.

## 🚀 Início rápido

Precisa de uma toolchain Rust estável (1.89 ou mais recente).

```rust
use eh3d_common::{Package, ProjectMetadata};

fn main() -> eh3d_common::Result<()> {
    let mut package = Package::new(ProjectMetadata::new("Test board"));
    package.add_entry("layers/top.gbr", b"G04 test*".to_vec())?;
    package.write_to_path(std::path::Path::new("board.eh3dproj"))?;
    let again = Package::read_from_path(std::path::Path::new("board.eh3dproj"))?;   // verifica cada entrada
    println!("{} data entries", again.entry_names().count());
    Ok(())
}
```

```bash
cargo build --release
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
python -I tools/ci_validate.py
python -I tools/sync_firmware_base.py check
```

## 🧪 Testes

A suite tem 1606 testes (`cargo test --workspace`, executados em Windows e Linux na CI): 26 dentro dos módulos (os metadados e a sua validação, os códigos de alarme e os estados da máquina, as cores e o seu contraste WCAG, o texto da compilação (o formato, as recusas e os códigos)) e 35 sobre o contentor (14 deles registam o comportamento atual do formato: ordem das entradas, JSON exato, sinalizadores ZIP e o veredicto sobre 19 pacotes danificados; os restantes cobrem ida e volta em memória e em ficheiro, os mesmos bytes para o mesmo conteúdo, o registo de integridade, uma entrada alterada, um tamanho alterado, uma entrada não listada, uma entrada em falta, metadados editados, um ficheiro que não é um pacote, nomes de entrada inseguros e hostis, uma entrada substituída e um projeto inválido, e uma comparação da descrição do formato com o código). A CI executa também `cargo fmt --check` e `cargo clippy` com avisos como erros, `python -I tools/ci_validate.py` (manifesto, versões, registo de alterações e os oito README) e `tools/sync_firmware_base.py check` (as cópias da base de firmware). Os testes no computador da base de firmware (`firmware_base/tests/`) correm dentro do EH3D-NODE-BUNGARD, não aqui. Os trinta e um crates partilhados acrescentam 1545: os arquivos de trabalho (8), os ficheiros das máquinas Bungard, com os arcos, círculos e escala do HP-GL e os contornos Gerber e DXF, e o modo relativo e os avisos de um formato assumido ou de um comando não seguido (99), os controladores de máquina numa linha simulada (210) e a cena, as vistas, os temas e as palavras da interface em oito idiomas (88), as janelas Abrir e Guardar (7), as máquinas e estações do servidor (8) e o mapa de alturas da mesa (17) o cliente do nó da cabeça de furação, com o anel de LEDs e a foto (10), o leitor de imagens PGM e PNG (7), a simulação a seco e o resumo antes de um trabalho (23) e o analisador de qualidade (43): os furos, os canais fresados, a qualidade da foto, o perfil e o veredicto, e as peças partilhadas dos formatos de contentor: o registo de integridade, o hash do conteúdo, a regra dos nomes e o JSON canónico, e o leitor e escritor genéricos com a política estrita, os códigos `EH3D-PKG` e a substituição atómica (89), o contentor de projeto `.eh3d` com ramos: registos, referências, permissões, selo, assinaturas, ficheiros danificados, os anexos e a linha de comandos (160), e o cliente do servidor: início de sessão e renovação, as recusas por código com o seu texto em oito idiomas, novas tentativas com pausas crescentes, o estado da ligação e um token que nunca é impresso (173) e a moldura acoplável: a disposição e as suas reparações, a geometria do arrastamento, a forma de texto e as áreas de trabalho, os atalhos e os menus, as propostas de cada setor e o desenho com egui (136). O diagnóstico comum (6), a base de dados de materiais, de placas e de maquinação (104) e a de materiais de impressão 3D (38) estão contados no mesmo total. O catálogo de impressoras 3D tem mais 26. O visualizador de anexos tem 64. A classificação única de ficheiros tem 18 e o painel de anexos 18. A leitura segura de ficheiros tem 49 e o auxiliar das amostras privadas 14. Os três kits (as línguas, a janela e a linha de comandos) têm 50: 6, 25 e 19. Os três catálogos têm 61: 21, 19 e 21. A área de desenho da placa gráfica tem 6, desenhados sem janela e relidos. As funcionalidades opcionais acrescentam mais 65, todos executados na CI: o resolvedor mDNS do cliente (194 testes do cliente no total) e o desenho com egui da moldura acoplável (170 no total), do visualizador (66) e do painel de anexos (22) e do painel do servidor (92 testes do crate de vistas no total); 4 testes do visualizador usam a biblioteca PDF real. Os números são os medidos no Windows; há mais 4 testes marcados como ignorados e o Linux executa mais um teste nos módulos.

## 🏗️ Compilação e publicação

A versão vive em `Cargo.toml` e em `eh3d.project.json`, e cada versão tem a sua entrada em [CHANGELOG.md](CHANGELOG.md). As versões são publicadas no GitHub; a biblioteca usa-se como crate Rust a partir deste repositório e não está no crates.io.

## 📂 Estrutura do repositório

<p align="center">
  <img src="images/repository-structure.svg" alt="Estrutura do repositório EH3D-COMMON" width="100%">
</p>

<details>
<summary>Versão em texto da árvore</summary>

```text
EH3D-COMMON/
├── src/
│   ├── container.rs                             o pacote: leitura, escrita, integridade e limites
│   ├── project.rs                               os metadados e a sua validação
│   ├── telemetry.rs                             eixos, fuso, estados e códigos de alarme
│   ├── build.rs                                 qual compilação está a correr: repositório, versão, commit e tipo, como um JSON pequeno
│   └── theme.rs error.rs lib.rs                 as cores com contraste, os erros e a raiz do crate
├── crates/                                      crates partilhados: vista, ZIP, ficheiros de máquina, controladores, cabeça, qualidade, imagens, resumo
├── firmware_base/
│   ├── core/                                    sem hardware: definições, autenticação, plano de rede
│   ├── main/                                    código ESP-IDF: rede, armazenamento, API do painel
│   ├── tests/                                   os testes no computador de tudo isto
│   ├── tools/                                   empacota o painel; lista linhas sdkconfig ignoradas
│   └── manifest.json                            que ficheiro vai para que nó
├── tests/                                       o pacote: ida e volta, entradas alteradas, em falta e não listadas, nomes inseguros
├── examples/                                    como usar o texto da compilação partilhado
├── docs/                                        o formato, a base de firmware e os dados das duas imagens
├── tools/                                       verificação da CI e do README, sincronização da base de firmware e ferramentas de imagens
├── images/                                      banner e as imagens de Arquitetura e Estrutura do repositório
├── .github/                                     fluxos de CI e de publicação, modelos de issues e pull requests
├── eh3d.project.json                            manifesto: versão, papel, maturidade e comando de compilação
├── Cargo.toml Cargo.lock                        o pacote Rust e as suas dependências fixadas
├── rust-toolchain.toml                          a toolchain de Rust fixada
├── test.sh test.bat                             as verificações da CI de Rust, à mão
├── CHANGELOG.md                                 o que mudou em cada versão
├── SECURITY.md SUPPORT.md                       como comunicar uma vulnerabilidade e onde perguntar
└── CONTRIBUTING.md CODE_OF_CONDUCT.md LICENSE   como contribuir, o código de conduta e a licença
```

</details>

## 🗺️ Roteiro e limites conhecidos

**Limites conhecidos hoje**

* Os formatos de projeto só foram exercitados num computador, nunca com uma máquina real.
* O pacote `.eh3dproj` não está assinado nem cifrado, e a biblioteca não teve revisão independente.
* Não há migração, porque 1.0.0 é o primeiro formato.
* A base de firmware nunca correu numa placa.
* A biblioteca não está publicada no crates.io.

**A seguir**

* Fazer o primeiro programa da suite abrir e guardar um projeto com ela (primeiro o EH3D-CORE-LIBS).
* Verificar que as cópias da base de firmware em todos os nós continuam idênticas.
* Decidir se os pacotes precisam de uma assinatura opcional.

## 🌍 Idiomas

O README e os textos existem em inglês, espanhol, francês, italiano, alemão, chinês, japonês e português europeu.

## 🔗 Projetos relacionados

* [EH3D-CORE-LIBS](https://github.com/JuanenRac/EH3D-CORE-LIBS): os analisadores (Excellon, Gerber, G-code), as bibliotecas de raster, geometria e CAM e os escritores de Gerber e Excellon
* [EH3D-NODE-BUNGARD](https://github.com/JuanenRac/EH3D-NODE-BUNGARD): o primeiro nó que guarda uma cópia da base de firmware
* [EH3D-SERVER](https://github.com/JuanenRac/EH3D-SERVER): o centro da família; usa os crates de resumo, inspeção e diagnóstico deste repositório, ainda não o contentor de projeto
* [EH3D-PHOENIX-PCB](https://github.com/JuanenRac/EH3D-PHOENIX-PCB): a ferramenta de projeto da família, com os seus irmãos [EH3D-VALIDATION-LAB](https://github.com/JuanenRac/EH3D-VALIDATION-LAB) e [EH3D-PHOENIX-CAD](https://github.com/JuanenRac/EH3D-PHOENIX-CAD); constrói o seu próprio formato de projeto sobre `eh3d-container` e comunica cada falha com `eh3d-diagnostic`
* [EH3D-DOCS](https://github.com/JuanenRac/EH3D-DOCS): o centro de documentação da suite e o seu mapa de projetos
* [HYDRA-UMC](https://github.com/JuanenRac/HYDRA-UMC): a plataforma de robótica cujas máquinas a suite deverá manejar no futuro

## 📚 Documentação

* [Formato de projeto](docs/FORMAT.md): as entradas, os metadados, o registo de integridade e as regras para os leitores.
* [A base de firmware](docs/FIRMWARE_BASE.md): o que se partilha, como se mantém idêntico e como acrescentar um nó.
* [Registo de alterações](CHANGELOG.md)
* [Usar os crates](docs/CONSUMING.md): as pastas irmãs, a linha de caminho e versão, as funcionalidades e as etiquetas com que a CI compila.
* [Erros dos leitores de ficheiros](docs/FORMAT_ERRORS.md): os códigos estáveis, com a linha e a coluna, dos leitores do ficheiro de furação, do traçado e do desenho.
* [O cliente do servidor](docs/SERVER_CLIENT.md): início de sessão e renovação, os erros por código em oito idiomas, novas tentativas, o estado da ligação, as chaves e a migração de cada programa.
* [Assinar o pacote de um servidor](docs/SIGN_REQUEST.md): `eh3d-project sign-request` assina no computador do proprietário o que o EH3D-SERVER pede para assinar; os passos de um programa com janelas.
* [O texto da compilação](docs/BUILD.md): o JSON pequeno que um programa leva para dizer que compilação é, como incorporá-lo e os seus códigos.
* [Os controladores de máquina](docs/CONTROLLERS.md): o que é comandado (GRBL, Marlin, Klipper por HTTP), as máquinas simuladas e o cabo com falhas para os testar sem nada ligado, os números dos erros e como cada um pára uma máquina que fica em silêncio.

## 🤝 Contribuir e comunidade

* Antes de um pull request execute `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `python -I tools/ci_validate.py` e `python -I tools/sync_firmware_base.py check`: tudo tem de passar. Consulte [CONTRIBUTING.md](CONTRIBUTING.md) e o [código de conduta](CODE_OF_CONDUCT.md).
* O README existe em oito idiomas: uma alteração ao texto faz-se nos oito ficheiros, e as duas imagens são desenhadas a partir de `docs/architecture.json` e `docs/structure.json` com `tools/make_architecture.py` e `tools/make_structure.py`.
* Uma alteração à base de firmware faz-se num nó, importa-se com `tools/sync_firmware_base.py import` e sincroniza-se nos outros; nunca edite uma cópia à mão.
* Comunique uma vulnerabilidade em privado: [SECURITY.md](SECURITY.md). Perguntas, ideias e relatórios: electrohobby3d@gmail.com ([SUPPORT.md](SUPPORT.md)).

## 👤 AUTOR

**JuanenRac (Electro Hobby 3D)** · electrohobby3d@gmail.com

## 📜 LICENÇA

Software: GPL-3.0-or-later. Ver [LICENSE](LICENSE). Os projetos de hardware da suite usam a CERN OHL-S.
