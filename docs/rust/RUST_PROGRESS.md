# Registro da sonda Rust

## 2026-12-22 — P0 e PR A

Base local 7ee1ab0 com dois commits de documentação após 7f492b4.
Código verificado em 21c99c2. A frente CTS do plano ativo ficou fora da sessão.
Mesa 1ba9874f, PayloadSDK C b83202be (v0.42) e tag Rust v1.1.0 f101d686
foram confirmados. A tag Rust é referência, sem ligação ao SDK v0.45.
Rust 1.91.1 usa LLVM interno 21.1.2. Clang e ferramentas LLVM externas 19
ligaram o teste Linux e inspecionaram a biblioteca FreeBSD.

| Caso | Ambiente | Estado | Observação |
| --- | --- | --- | --- |
| VKR-001 | Host | OK | Resolução locked sem dependências externas |
| VKR-002 | Host | OK | Incremento modular com dois valores |
| VKR-003 | Alvo | OK | 300 objetos FreeBSD x86-64, dois exports esperados e filtro de símbolos aprovado |
| VKR-004 | Host | OK | 41 retorna 42 e UINT32_MAX retorna 0 |
| VKR-005 | Host | OK | callback único com 17 retorna 0xa55a0011 |

Casos VKR — OK 5, Falha 0, Pulado 0, Sem suporte 0, Bloqueado 0.
Os testes iniciaram com função e símbolos ausentes. As regressões de ligação,
retorno e duplicação foram detectadas. fmt, Clippy, cargo doc e actionlint 1.7.9
passaram. Execução remota do workflow ficou fora da sessão.

## Controle C

A sequência do checklist foi retomada após falhas independentes. Sem Cargo,
make doctor e make deps passaram. O build RADV debug passou após instalar
compiler-rt 19 para o título. O hash da biblioteca confere com PROVENANCE.txt.
O inspetor do PPSA99014 retornou zero erros estáticos.

| Verificação | Estado | Evidência |
| --- | --- | --- |
| make test | Falha | 3 testes C++ passaram. Dos 32 testes Python, 26 passaram, 5 foram pulados e 1 exige .deps/native/psbc/include/psbc_compile.h. make deps não instala o header de build-psbc-ps5.sh |
| make | Falha | app_crt.o requer ps5_fp_ieee. O símbolo existe em libps5platform.a do pin C e o link padrão não o resolve |
| make ci | Falha | Lint exige copyright em tooling/gpu-broker/pw_display_overlay.h, inalterado na base |
| RADV debug e inspeção | OK | Biblioteca e título C isolados |
| PS5 | Bloqueado | Aguardando execução física manual do controle C |

As falhas de make e make test ocorreram antes de Rust e se repetiram no clone
com o PR A. Nenhum script nativo foi modificado. A integração Rust no título
e qualquer conclusão sobre execução Rust no PS5 ficam fora deste registro.

## Evidências sob output/vulkan-rust

- `7ee1ab0/radv/debug/20261222-042707` contém reports/P0.txt, logs, hashes e artifacts/PPSA99014.
- `21c99c2/native/host/20261222-043546` contém a ida e volta, o mapa de ligação, os negativos e quatro relatórios.
- `21c99c2/native/release/20261222-043548` contém a staticlib, os cabeçalhos ELF, símbolos e VKR-003.

O eboot.bin do controle tem SHA-256
`5f0e9f90291e960973990795932bedc8597ead193b78c0644d689e01ff161299`.
Registrar o resultado físico associado a esse hash.

## 2026-12-22 — C++ e Rust no console

O usuário confirmou o funcionamento do controle C++ PPSA99999 da base 7ee1ab0.
A opção APP_STATIC_ARCHIVES com libps5platform.a do SDK C fixado resolveu a
referência ps5_fp_ieee sem alterar a receita. O make sem esse argumento segue
com a limitação descrita acima.

A [variante PPSA99026](CPP_RUST_PROBE.md) de 12ffd72 preservou a interface e o CRT.
Host OK para a ida e volta C++ e o teste de falha de abertura do relatório.
Alvo OK com os dois símbolos Rust e o callback no ELF, zero erros estáticos.
Somente eboot.bin e sce_sys/param.json diferiram do controle. Após duas retomadas
do FTP, a releitura dos 571 arquivos confirmou todos os hashes.

PS5 OK para a inicialização e a chamada C++ → Rust → C++. O PS5Debug identificou
PPSA99026 em primeiro plano, PID 153. O usuário confirmou a abertura da interface.
O arquivo do console coincidiu com o do host, com 41 → 42 e um callback 42 → 43.
Não foram avaliados encerramento, comandos Vulkan em Rust nem integração RADV.

Evidências em output/vulkan-rust/12ffd72/native, com host/20261222-052759
e release/20261222-052801. Este último contém reports/ps5-rust-probe.txt,
reports/ps5-run.txt, logs/verify e SHA256SUMS. SHA-256 do eboot.bin
`aa74c92d41d4a7d28e2277b431c977d54c4524d09389959b38b9c624537dbc0f`.

## 2026-12-22 — RADV ligado sem chamadas Vulkan

[PS5 Vulkan Rust RADV Link](RUST_RADV_LINK.md), PPSA99027, código e38b490.
Host OK para a suíte Rust e a ida e volta C++. Alvo OK para RADV debug
1ba9874f com SDK C b83202be e Rust release. A ligação exigiu os stubs AGC
da receita RADV. O ELF preliminar não tinha entradas RADV. O ELF final
continha o ICD, radv_CreateInstance, radv_CreateDevice, radv_CmdDraw e as
funções da sonda. A inspeção retornou zero erros estáticos. A releitura FTP
confirmou os 571 arquivos após duas retomadas. Os controles ficaram intactos.

PS5 OK para inicialização. PS5Debug identificou PID 155 em primeiro plano.
A sonda gravou 41 → 42 → 43 com um callback, idêntico ao host. Os diagnósticos
retornaram, o servidor HTTP ficou pronto e o serviço executou após o primeiro
flip. O usuário confirmou a interface aberta e funcionando. Esta execução
não testou a inicialização Vulkan, renderização RADV ou encerramento.

Evidências em output/vulkan-rust/e38b490/radv/debug/20261222-054441,
incluindo reports/ps5debug.json, reports/rust-probe.txt, reports/rust-radv.txt,
logs/link.map e SHA256SUMS. SHA-256 do eboot.bin
`2f0f053f0efc716147b2a7b750d04c5beaf32497f2146988a7876df47f8b3022`.

## 2026-12-22 — Inicialização Vulkan em C++ no PS5

[PS5 Vulkan Rust Init](RUST_RADV_INIT.md), PPSA99028, código 680ea08.
Host OK nos sete cenários simulados, incluindo falha de instância, ausência
de GPU, função ausente, fila gráfica indisponível, erro de dispositivo, fila
nula e sucesso. Alvo OK com os headers do Mesa 1ba9874f e SDK C b83202be.
A inspeção do FSELF retornou zero erros estáticos. Um arquivo exigiu nova
tentativa no FTP. Os 571 arquivos tiveram SHA-256 confirmado na releitura.

PS5 OK. O PS5Debug identificou o PID 156 e o usuário confirmou a interface.
A sonda Rust registrou 41 → 42 → 43 com um callback. Em C++, vkCreateInstance,
vkEnumeratePhysicalDevices e vkCreateDevice retornaram VK_SUCCESS.
A GPU reportou PlayStation 5 GPU (RADV NAVI21), API 1.4.354. Das duas
famílias de filas, a família 0 forneceu a fila gráfica 0 válida.
vkDestroyDevice e vkDestroyInstance retornaram antes dos diagnósticos.
HTTP ficou pronto e a aplicação chegou ao laço de serviço após o flip inicial.
A renderização continua por CPU. Sem comandos submetidos a Vulkan nesta etapa.

Evidências em output/vulkan-rust/680ea08/radv/debug/20261222-055229,
incluindo reports/vulkan-init.txt, reports/rust-probe.txt, reports/rust-radv.txt,
reports/ps5debug.json e logs/host-init.txt. SHA-256 do eboot.bin
`c236787f5463e13f2df1587f6729206219e9361006b74f93ad24230004ab1b6f`.

## 2026-12-22 — Primeiras consultas Vulkan em Rust no PS5

[PS5 Vulkan Rust Query](RUST_VULKAN_QUERY.md), PPSA99029, código e5902c1.
Host OK nos oito cenários da comparação Rust/C++ e sete de inicialização
integrada. Alvo OK com as funções ps5vk_layout, ps5vk_properties e
ps5vk_families no ELF, 301 objetos FreeBSD x86-64 na staticlib e zero erros
estáticos no título. Releitura dos 571 arquivos por FTP com SHA-256 confirmado.

PS5 OK. O PS5Debug identificou PID 157. O Rust chamou as duas funções
Vulkan pelo ICD após validar o layout com C++. Tamanho/alinhamento em bytes
de 824/8 para propriedades e 24/4 para famílias. Os campos comparados
coincidiram em PlayStation 5 GPU (RADV NAVI21), API 1.4.354. A família 0
tinha uma fila, flags 0xf, e a família 1 tinha quatro filas, flags 0xe.
O C++ obteve a fila gráfica e destruiu o dispositivo e a instância.
A interface chegou ao laço de serviço. Nenhuma submissão de comandos Vulkan.

Evidências em output/vulkan-rust/e5902c1/radv/debug/20261222-055921,
incluindo reports/vulkan-init.txt, reports/rust-probe.txt, reports/rust-radv.txt,
reports/ps5debug.json, logs/host-query.txt e logs/host-integrated.txt.
SHA-256 do eboot.bin
`edecdc538073cd24416d6851d48dc2a93eec2b03e91b8c862cad2a8602fc4ffa`.

## 2026-12-22 — Primeira transferência Vulkan controlada por Rust

[PS5 Vulkan Rust Fill](RUST_VULKAN_FILL.md), PPSA99030, código 7bde880.
Host OK na simulação de falhas e no monitor. Alvo OK na inspeção.
PS5 OK com 4096 bytes verificados após submissão e fence, PID 158.
A interface segue em CPU. Evidências em
output/vulkan-rust/7bde880/radv/debug/20261222-062208.

## 2026-12-22 — Controle C++ e tamanho mínimo no PS5

[PS5 Vulkan Rust Compare](RUST_VULKAN_COMPARE.md), PPSA99031, código 499fe39.
Host OK com 20 falhas injetadas por caminho e sete testes do monitor.
Alvo OK na inspeção. No PS5, PID 160, quatro submissões concluídas e
leituras iguais para 4 e 4096 bytes. Evidências em
output/vulkan-rust/499fe39/radv/debug/20261222-062946.

## 2026-12-22 — Runner com fila e triângulo fora da tela

[PS5 Vulkan Rust Runner](RUST_VULKAN_RUNNER.md), PPSA99032, código 79adecd.
Host e PS5 passaram nos dez casos de buffers, limpezas e triângulos.
As leituras de imagem coincidiram integralmente. Alvo com zero erros estáticos.
A fila ampliada de 32 casos foi validada apenas no host.

## 2026-12-22 — Runner com 256 casos

[PS5 Vulkan Rust Runner 256](RUST_VULKAN_RUNNER_256.md), PPSA99033, código 110e67e.
Host com 256 casos e 384 leituras validadas. Alvo com zero erros estáticos.
FTP com 572 arquivos verificados. PS5 com 256 aprovações em 256 casos.
As 384 leituras coincidiram com o lavapipe e a referência Python.

## 2026-12-22 — Apresentação em duas swapchains

[PS5 Vulkan Rust Present](RUST_VULKAN_PRESENT.md), PPSA99034, código 5a32b51.
Host com 600 quadros e 1800 amostras em superfície virtual. Alvo com zero erros estáticos.
PS5, PID 169, 600 quadros em 10009 ms, 1800 amostras corretas e uma
recriação em 1080p FIFO. Timeout e indisponibilidade simulados no host.

## 2026-12-23 — VKR-106–135

[Aplicação de referência 1.0.0-rc.1](RUST_REFERENCE.md) com resultados por driver, limites de apresentação e manifesto.

## 2026-12-23 — Aceitação da referência Rust 1.0.0

Os quatro títulos da matriz suportada passaram no PS5 com o código
`b56cb09`. O [manifesto final](RUST_1_0_0_MANIFEST.json) registra os hashes
dos artefatos e relatórios, as dependências e as medições desta versão.

| Driver | Bateria | Apresentação FIFO a 59,940 Hz |
| --- | --- | --- |
| ps5vk | PPSA99041, 256/256 | PPSA99044, 3840×2160, 600 quadros em 9980 ms |
| RADV debug | PPSA99040, 256/256 | PPSA99042, 1920×1080, 600 quadros em 9967 ms |

As duas apresentações verificaram 1800 amostras e uma recriação de swapchain
cada. O modo 1080p do ps5vk permanece fora da matriz, conforme o
[ensaio da candidata](RUST_REFERENCE.md). Cada bateria produziu 384 leituras
idênticas às do lavapipe e da candidata. A coleta parcial do PPSA99041 foi
descartada e a mesma execução foi coletada novamente após o término.

As dez rodadas de host passaram. O kit extraído sem rede reproduziu os
hashes dos binários e passou dez pares de consulta e transferência.
Os quatro FSELF tiveram zero erros estáticos. Para reproduzir, siga os
[passos da candidata](RUST_REFERENCE.md#reprodução) em `b56cb09` e inclua
`bash tools/rust-radv.sh /radv radv-present` nessa mesma revisão.

## 2026-12-23 — Reutilização de recursos e escolha de resolução

Os [13 registros de console](RUST_OPTIMIZATIONS.csv) ligam cada execução
ao executável e ao log pelo SHA-256. Os drivers têm os mesmos hashes do
[manifesto 1.0.0](RUST_1_0_0_MANIFEST.json). A série usa o SDK C b83202b,
a referência Rust v1.1.0 e Mesa 1ba9874. Cada lançamento pelo PS5Launcher
foi confirmado pelo PS5Debug em primeiro plano e encerrado após a coleta.

### Transferências de 4096 bytes

Mediana Rust em microssegundos de 100 pares após o primeiro uso e cinco
pares de aquecimento. As colunas do CSV usam nanossegundos. Na etapa 5
as colunas das fases contêm medianas. A etapa 5 executou novamente os
binários da etapa 4 com o coletor 7db2537.

| Etapa | Mudança acumulada | ps5vk | RADV debug |
| --- | --- | ---: | ---: |
| Base | b56cb09 · recursos novos por amostra | 73,851 | 133,068 |
| 1 | f46bd88 · dois buffers por caminho | 13,912 | 75,0535 |
| 2 | 11dbb21 · reutilização de pool, command buffer e fence | 11,547 | 36,084 |
| 3 | 97edfd3 · relógio por fase | 14,834 | 39,772 |
| 4 | 10080b8 · ordem alternada | 14,794 | 39,4515 |
| 5 | 10080b8 · repetição com relatório automático | 14,594 | 39,451 |

Nas dez baterias, PPSA99041 e PPSA99040 passaram 256/256. As 384 leituras
por bateria coincidiram com o lavapipe e o hash de referência. O p95 Rust
na repetição foi 16,118 µs no ps5vk e 46,347 µs no RADV debug. A mediana
C++ foi 14,674 e 39,5315 µs, respectivamente. A instrumentação acrescenta
chamadas ao relógio e a ordem alterna quem começa 50 vezes por caminho.
O padrão verificado é constante. Quando Rust começa, compara com a última
página validada pelo controle C++.

A otimização se aplica ao benchmark de transferência do consumidor.
A bateria geral continua exercitando criação e destruição por caso.
A medição exclui a limpeza preventiva das duas regiões coerentes entre
amostras e a destruição final dos recursos retidos. O primeiro uso inclui
a criação. A mediana mede o custo com recursos disponíveis. Os percentuais
não estimam ganho de FPS ou tempo total da aplicação. O preenchimento do
ps5vk continua na CPU. A etapa 1 também alterou o tempo de vida dos buffers,
por isso não permite separar o custo da alocação do custo da liberação.

### Etapa 6 · Apresentação em 2b50c3c

| Título | Driver | Preferência | Modo utilizado |
| --- | --- | --- | --- |
| PPSA99043 | ps5vk | 1920×1080 | 3840×2160 alternativo |
| PPSA99042 | RADV debug | 1920×1080 | 1920×1080 |
| PPSA99044 | ps5vk | 3840×2160 | 3840×2160 |

Cada execução completou 600 quadros em 9981 ms, 1800 amostras e uma
recriação em FIFO a 59,940 Hz. O PPSA99043 agora escolhe outro modo
anunciado quando o preferido falta. O ps5vk só anunciou 4K neste console.
O seletor aceita 1080p ou 4K entre 59 e 61 Hz e prioriza a resolução
preferida seguida da frequência mais próxima de 60 Hz. Sem modo compatível,
preserva o erro de configuração. O host passou dez rodadas de regressão
incluindo a seleção simulada, 256 casos e 600 quadros por rodada.

## 2026-12-23 — Benchmarks gráficos no console

Os [perfis de carga](GRAPHICS_BENCHMARKS.md) passaram no PS5 com a revisão
`758b94ce9d590a70173b87c1a7caa58a6e32145e`. O [CSV](GRAPHICS_RESULTS.csv)
contém 82 linhas de resultados por título, rodada e nível. Os modos de
apresentação comuns foram restaurados nos títulos após os testes.

| Título e driver | Modo FIFO | FPS da carga combinada fixa | FPS da rodada adaptativa | Nível final | Quadros nesse nível | Mediana / p95 no nível final |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| PPSA99042 RADV debug | 1920×1080 | 59,946 | 22,845 | 512 | 480 | 47,898 / 48,053 ms |
| PPSA99044 ps5vk | 3840×2160 | 59,940 | 21,417 | 128 | 540 | 47,702 / 47,801 ms |

Cada execução final teve 3.000 quadros, 9.000 verificações de pixels e
cinco recriações de swapchain. O PS5Launcher iniciou e encerrou os títulos.
O PS5Debug confirmou os processos 150 e 151. A rodada adaptativa inclui
os níveis de subida. A mediana e o p95 cobrem apenas submissão, apresentação
e espera no nível final. O teste usa tamanhos de imagem distintos e não
estabelece qual driver seria mais rápido na mesma resolução.

Na bateria preliminar 36e1d0f, ambos os drivers completaram 2.400 quadros,
inclusive a rodada combinada a aproximadamente 60 FPS. Essa observação
motivou a quinta rodada adaptativa na revisão final. Os dois builds finais
também completaram a sequência de 3.000 quadros em lavapipe e passaram na
inspeção FSELF com zero erros.

| Título | SHA-256 do executável | SHA-256 do log |
| --- | --- | --- |
| PPSA99042 | `a72f76b002f8d312c867195203e35d9a69397edfb2530d9a6925904fd6c89828` | `78763e6cafba3c64a7e07c160b9442d52f4794e82d599938db8eff1d5869c1df` |
| PPSA99044 | `204b48dc1ced57b213c5e7e715a8aec76f617e4206e4e63aed93148bcc4782c9` | `f361d5692f2f484d5fcf2342990f2d61ffba6a6653c4ecf7a282bb7e6af9c3db` |

## 2026-12-23 — Tempo de GPU nos benchmarks gráficos

A revisão `68a04a7f88e400d039cf520cb4e2f267437315b0` mede o render pass com
timestamps Vulkan. Perfis, rampa, drivers, SDK e Mesa são os mesmos da
bateria 758b94c. O [CSV](GRAPHICS_RESULTS.csv) contém a nova execução.
Os dois drivers anunciam 64 bits válidos e período de 10 ns.

O motivo foi a espera de conclusão. Nos dois drivers, depois de 1,5 ms, ela
dorme 1 ms entre consultas (`PS5VK_MARKER_POLL_MICROSECONDS` e
`radv_ps5_queue_wait_seq`). Os intervalos da CPU publicados na bateria
anterior ficaram arredondados para esses degraus. Medianas da rodada 1,
em milissegundos:

| Perfil | ps5vk 4K GPU | ps5vk 4K CPU | RADV debug 1080p GPU | RADV debug 1080p CPU |
| --- | ---: | ---: | ---: | ---: |
| base | 0,264 | 0,304 | 0,049 | 0,085 |
| mesh512k | 0,409 | 0,449 | 0,197 | 0,235 |
| blend16 | 2,714 | 3,756 | 0,532 | 0,701 |
| blend32 | 5,255 | 5,971 | 1,034 | 1,086 |
| math32 | 1,553 | 2,647 | 0,351 | 0,403 |
| math128 | 5,376 | 5,967 | 1,254 | 1,324 |
| mixed | 12,407 | 13,030 | 3,059 | 3,750 |

Na rampa, a mediana da GPU foi:

| Iterações | ps5vk 4K | RADV debug 1080p |
| ---: | ---: | ---: |
| 32 | 12,404 ms | 3,156 ms |
| 64 | 23,662 ms | 5,927 ms |
| 128 | 46,538 ms | 11,371 ms |
| 256 | não executado | 23,523 ms |
| 512 | não executado | 47,265 ms |

O último nível abaixo de 33,3 ms foi 64 no ps5vk em 4K e 256 no RADV em
1080p. Os níveis 128 e 512, descritos antes como estáveis, são aqueles em
que a rampa parou e já excedem esse orçamento. As resoluções continuam
diferentes e os resultados não ordenam os drivers.

Cada execução teve 3.000 quadros, 9.000 verificações e cinco recriações.
O PS5Debug confirmou em primeiro plano o PPSA99042 (processo 153) e o
PPSA99044 (processo 154). Os títulos voltaram aos executáveis de 2b50c3c.

A primeira tentativa, em 6b2c45a no RADV, completou os 3.000 quadros, mas o
validador a rejeitou. Em quatro quadros iniciais de rodada, a gravação de
uma linha de log ocorria antes do início do relógio da CPU e a GPU trabalhava
fora do intervalo medido. A revisão 68a04a7 inclui essa gravação no intervalo.
O mesmo defeito existia na bateria 758b94c e afetava o quadro 0 das rodadas.

| Título | SHA-256 do executável | SHA-256 do log |
| --- | --- | --- |
| PPSA99042 | `46ab1490f46b8e5ca2c315c3cb317d0f67188117e2bd103f292b6fc9b6ac4cd7` | `3be0dd7c94f9d60ffa5dcb0406b4d5899bb7aea229e1f781dc7725e792780701` |
| PPSA99044 | `b8549c36f367d6834b767536c96c104c70354dd9940bfc6c9dc16043fa7dac51` | `69bf8d3422b9821b611f64f1fd65804496faba2b4e0a6aa850909fb5fd0e0287` |

## 2026-12-23 — Referência Rust v1.7.1

Os scripts passam a conferir a tag Rust v1.7.1 (6283b8b) no lugar da v1.1.0.
A tag continua sendo referência: `probe`, `ps5-vulkan-sys` e `template` não
ligam `ps5-sys` nem `ps5-platform`. O SDK C dos títulos Rust continua b83202be
e o Mesa continua 1ba9874f.

| Verificação em 561578d | Estado | Observação |
| --- | --- | --- |
| rust-test.ps1, host e release | OK | VKR-001 a VKR-005 e as três falhas esperadas |
| make, inspect e test com SDK C 88d6e41 | OK | Controle, pin atual de setup-native-dependencies.sh |
| make, inspect e test com SDK C 6283b8b | OK | Mesmo tamanho de eboot.bin e mesmos 48 símbolos indefinidos do controle |

A compilação nativa usou cópias temporárias e o aplicativo padrão PPSA99999.
O pin C do projeto não mudou. Drivers ps5vk e RADV, títulos Rust ligados e
console ficaram fora desta verificação. Em make test, 5 dos 60 testes Python
foram pulados nas duas bases.

## 2026-12-23 — SDK C v1.7.1 nos drivers e títulos

Em cb669a2, `setup-native-dependencies.sh` (antes 88d6e41) e os títulos Rust
(antes b83202be) passam a usar o mesmo SDK C, a tag v1.7.1 (6283b8b).
O [manifesto](RUST_SDK_1_7_1_MANIFEST.json) registra hashes e medições.
Os objetos PS5 do PSBC, do runtime e do ps5vk foram recompilados do zero,
porque o make do PSBC não percebe a troca do SDK. O RADV debug foi compilado
em árvore nova com Mesa 1ba9874f, a revisão usada pelos títulos Rust.

| Título no PS5 | Driver | Resultado |
| --- | --- | --- |
| PPSA99041 | ps5vk | 256/256, mediana Rust 14,594 µs |
| PPSA99040 | RADV debug | 256/256 em duas execuções, medianas Rust 39,852 e 39,331 µs |
| PPSA99044 | ps5vk | 3840×2160, 600 quadros em 9976 ms |
| PPSA99042 | RADV debug | 1920×1080, 600 quadros em 9979 ms |

As 384 leituras por bateria têm o hash do manifesto 1.0.0 e as medianas
repetem as da etapa 5. O primeiro uso C++ no RADV levou 2,796 ms na primeira
abertura após a atualização e 0,486 ms na repetição, contra 0,488 ms em
10080b8. A causa não foi investigada.

No host passaram as dez rodadas de `rust-regression.sh`, `check-driver.sh`,
`check-shader-cache.sh`, `check-psbc-link.sh`, `check-vulkan-runtime.sh`,
`check-runner-cases.sh` (206 registros PASS), `make test` e os cinco títulos
de `build-all-titles.sh`. O `make lint` local com clang-format 19 acusou
`src/diagnostics.cpp`, arquivo sem alteração nesta série. A CI usa a versão 18.

Mesa 1c38fdd3, o pin padrão de `build-radv.sh`, foi somente compilado em debug.
RADV release, CTS, PPSA99014 e jogos ficaram fora desta validação.

## 2026-12-23 — Contador de FPS na tela

A revisão `1d463a0cfdfa36a28faa61a6cb7730123e9fde31` mostra o
[contador](FPS_COUNTER.md) nos títulos de apresentação. SDK v1.7.1, Mesa
1ba9874f e PS5 no firmware 13.60. Os drivers não mudaram.

| Título e driver | Modo | Média de FPS | Pior janela | Painel final |
| --- | --- | ---: | ---: | --- |
| PPSA99044 ps5vk | 4K, 600 quadros | 60,065 | 59,934 | 60 FPS |
| PPSA99042 RADV debug | 1080p, 600 quadros | 60,074 | 59,934 | 60 FPS |
| PPSA99044 ps5vk | 4K, carga combinada | 59,968 | 58,976 | 60 FPS, GPU 12.4 MS |
| PPSA99042 RADV debug | 1080p, carga combinada | 59,962 | 59,937 | 60 FPS, GPU 3.1 MS |
| PPSA99044 ps5vk | 4K, rodada adaptativa | 21,373 | 20,080 | 20 FPS, GPU 46.5 MS |
| PPSA99042 RADV debug | 1080p, rodada adaptativa | 22,871 | 19,966 | 20 FPS, GPU 47.2 MS |

Os 12 painéis lidos de volta da GPU coincidiram em todos os pixels. Cada
bateria de carga completou 3.000 quadros e 9.000 verificações. Uma média pouco
acima de 59,94 ocorre porque as primeiras apresentações de uma fila vazia
retornam antes do ritmo da TV. A leitura não substitui a observação da imagem.

Contra a [bateria anterior](GRAPHICS_RESULTS.csv), a mediana de GPU da rodada
combinada fixa variou +0,0% no ps5vk e -0,4% no RADV. Nas cargas a partir de
0,3 ms, a maior diferença foi de 0,6% no ps5vk e 3,7% no RADV. Abaixo disso,
chegou a 10%. A gravação dos comandos ganhou de 16 a 25 µs por quadro no
ps5vk e de 22 a 77 µs no RADV. A comparação também inclui a troca do SDK
para a v1.7.1.

A primeira versão, 15d0fa5, copiava o painel no quadro 599. No ps5vk, esse
quadro levava de 14,5 a 15,6 ms contra a mediana de 12,6 ms dos vizinhos na
carga combinada e definiu o máximo de uma rodada. A versão final faz a cópia
em um quadro extra, fora da medição, e o quadro 599 voltou à faixa dos vizinhos.

No host, dez rodadas de regressão, a sequência de carga em lavapipe e a camada
de validação do Vulkan terminaram sem erros.

| Título | Modo | SHA-256 do executável | SHA-256 do log |
| --- | --- | --- | --- |
| PPSA99044 | comum | `931e5ca653fbc368dbe80f142544d238eec4ecd2c2c93afa0eeb315a4d5ee885` | `7413be7c3cf3f4059cb473c066b854e57f124712445db19d516294fa0f047fbb` |
| PPSA99042 | comum | `3592827457a9120fb6f3c747dd6473cdbadae1b1facd4807a2bdf7508337964f` | `1f54a5011e72ad89cbe57ab820fe70c4602e7ff63e347603033cc09715acad92` |
| PPSA99044 | carga | `a1d91860b9f9bd1af163962ab67b05d46daca819cb41c2da2e2f8ef72cff35d3` | `e30f6156e37c379edf50b8b8dd6b0b43e83b2a9e808d4f013c5a307ce7526ddd` |
| PPSA99042 | carga | `698ff4cdc6c5f0c487b16ec8b18393ef000b22fea30637247925a0afdf52018a` | `132a74a3b2290d78bc09ebf628f6ee6237dc75326c9caa17c869dcc10456a489` |

## 2026-12-24 — Vulkan somente em Rust

A revisão `3c406a63c0d86a7f3d40f8e4a7fcc819bd32300d` repete o teste de
apresentação e o de carga com todas as chamadas Vulkan em Rust, sobre a `ash`
0.38.0 e uma [camada de posse](RUST_ONLY_VULKAN.md). SDK v1.7.1, Mesa 1ba9874f e
PS5 no firmware 13.60. Os drivers e o teste C++ não mudaram.

| Título e driver | Modo | Média de FPS | Pior janela | Painel final |
| --- | --- | ---: | ---: | --- |
| PPSA99044 ps5vk | 4K, 600 quadros | 60,048 | 59,936 | 60 FPS |
| PPSA99042 RADV debug | 1080p, 600 quadros | 60,044 | 59,937 | 60 FPS |

As quatro baterias de carga em Rust completaram 3.000 quadros, 9.000
verificações de pixel, cinco trocas de swapchain e cinco painéis cada, com
encerramento limpo.

A comparação usa a versão C++ 1d463a0. As versões rodaram na mesma sessão, na
ordem Rust, C++, Rust, C++. Medianas em µs da rodada combinada fixa, com 600
quadros por execução:

| Driver | Medida | Rust 1 | C++ 1 | Rust 2 | C++ 2 |
| --- | --- | ---: | ---: | ---: | ---: |
| ps5vk | GPU | 12410,3 | 12408,7 | 12408,7 | 12410,4 |
| ps5vk | Gravação | 152,6 | 151,2 | 149,9 | 152,9 |
| RADV debug | GPU | 3048,7 | 3047,8 | 3046,5 | 3051,0 |
| RADV debug | Gravação | 92,1 | 93,0 | 91,6 | 93,0 |

A GPU difere no máximo 0,15% e a gravação, 3 µs, a mesma ordem da variação
entre repetições. O critério era 1% e 10 µs. Nas outras cargas, a maior
diferença de gravação foi de 13 µs, em `calls256` no ps5vk, onde duas execuções
em Rust já diferem em 9 µs.

No ps5vk, a mediana do envio em Rust 1 foi 1 ms menor que nas outras três, e a
espera pela imagem, ao menos 0,6 ms maior. Rust 2 não repetiu isso, e a causa não
foi investigada. A segunda execução C++ no RADV foi refeita, porque o console
recusou a primeira tentativa de abrir o título.

No host passaram as dez rodadas de `rust-regression.sh`, agora com as duas
versões, `make test` e as cenas comum e de carga em lavapipe. A camada de
validação não emitiu mensagens nas duas cenas, e a comum também passou com a
validação de sincronização. Os testes com o driver simulado falham cada chamada
de uma execução curta, uma por vez. O `make lint` local com clang-format 19
continua acusando só `src/diagnostics.cpp`.

A revisão seguinte, `dc8b58f8d2897eb453f132431b80afd86aa7ea7e`, passou a recusar
argumentos inválidos nas funções seguras da camada. Ela repetiu os quatro
títulos e as verificações de host. A camada de validação, agora com a de
sincronização nas duas cenas, não emitiu mensagens. No PS5, em µs, a rodada
combinada deu GPU 12409,6 e gravação 150,5 no ps5vk, e GPU 3047,8 e gravação
92,0 no RADV, dentro da faixa da tabela. O C++ não foi repetido.

RADV release e PPSA99043 ficaram fora desta validação. Uma captura da TV mostrou
a cena e o contador no ps5vk, parcialmente cobertos pelo navegador do console.

| Título | Modo | SHA-256 do executável | SHA-256 do log |
| --- | --- | --- | --- |
| PPSA99044 | comum | `ce78ac3c54c55a7704bca0f75df31bd912309d5ac509d51f7adedb7f124b8868` | `6f5221b575f555142b89afd24a4a5bfe684c208da73c82ce293e8c3c2d21b105` |
| PPSA99042 | comum | `b7668dc27073004a3215217e6a9d2c0d45925ddf2ec43c2f8d617f2f41449a13` | `cfa2594da924bdd4576e3afe029262dcb752fe282bd326c22720f0129312dc77` |
| PPSA99044 | carga, Rust 1 | `e023bf44bf4c4d5f7dd2342c2c8e45d5785ee4a107df6f27b5e05de10aad792f` | `97d7b08a2ce4b0097701a54d2883153acf29f06eb850155e63c5bc455a02bd13` |
| PPSA99044 | carga, Rust 2 | o mesmo | `b7cb4b1a7b7bd8c0d89ba507fd7d6a14348a44fcd59ff35ffe12ec15d5b12db0` |
| PPSA99042 | carga, Rust 1 | `6c8decb87618eac0f1d8f2bf034fae2ed4a85224f0af7440970e8d56e55a1d7d` | `c97d0ac3888f4280e577d19c68182fee6af114c35b92612a10d0d52f105191dd` |
| PPSA99042 | carga, Rust 2 | o mesmo | `e8b290f27deeb4e2f3970ade1b5a50e4643ab3bb3c92ec5d03f198d4750d31d0` |

Da revisão `dc8b58f`:

| Título | Modo | SHA-256 do executável | SHA-256 do log |
| --- | --- | --- | --- |
| PPSA99044 | comum | `d627e5dfda028c92657e2481f73e14a71741c931eae3c13e39b6ecf7779cb058` | `35266c2a8f54df229b7cd45718fc6c8b0a2c094986b7aece6458be1a0dffa3fd` |
| PPSA99042 | comum | `d713a7b019642d2ddd05e2878e1ca9cc380e97cafa1538cbaf3cf720c57a8fed` | `c48c00f0d61fdf21182c8505920b97674d3a7e4941225ca4514b017c651b1e70` |
| PPSA99044 | carga | `0091f08aef93b79a0bdd19297595cda37661dbd756bc88d1dc1acacacd6e85cb` | `a52ef322b6a9e18bd1817611b6d0bba4a24f3891280f5ad0819db45efca74f30` |
| PPSA99042 | carga | `87c2e51a85d12da651b06beaf0a8c9150b4c5e4be350d52e58063686a686b4c1` | `89f71dcdeece4a0c9b1db323c0463f0140c7456aa714b80972bec08b40ddb8f9` |

## 2026-12-26 — SDK C v1.7.2

Os scripts passam a usar e a conferir a tag v1.7.2 (fc91ce9) no lugar da v1.7.1.
No código do SDK, só `crt/kernel.c` mudou: três firmwares a mais (14.23, 14.40 e
14.42) na tabela de endereços do kernel. Essa tabela pertence à partida dos
payloads. Os títulos partem por `tooling/native/app_crt.cpp` e não a ligam.
O manifesto da v1.7.1 fica como referência da validação anterior.
