# PS5_Vulkan — roteiro de implementação do suporte Rust

**Objetivo da primeira entrega** — compilar uma aplicação de controle em C, ligar uma biblioteca Rust `no_std` ao mesmo ambiente e confirmar no PS5 que o código C recebe o valor esperado de Rust. O primeiro teste não envia comandos à GPU. O primeiro resultado gráfico será uma imagem de cor uniforme comparada com a saída C.

Use este arquivo como checklist de execução. O [plano de migração](RUST_MIGRATION_PLAN.md) mantém o histórico do SDK, a arquitetura proposta e os identificadores VKR-001 a VKR-135. O [plano nativo](VULKAN_PROBE_PLAN.md) e o [registro ativo](VULKAN_PROBE_ACTIVE.md) continuam sendo as referências para o driver. Nenhum item abaixo representa um teste Rust já aprovado no Vulkan.

## 1. Decisões para começar

| Questão | Decisão proposta | Quando rever |
| --- | --- | --- |
| Em qual projeto escrever Rust? | Começar no PS5_Vulkan, como consumidor da interface Vulkan. Preservar o código de PS5_Mesa. | Se o mesmo defeito ocorrer no controle C e houver uma reprodução mínima no backend. |
| Qual driver usar primeiro? | RADV em debug. Manter ps5vk como segunda implementação para testar portabilidade. | Ao comparar o mesmo caso nos dois drivers ou medir desempenho em release. |
| Qual runtime usar? | Manter o CRT, a função `main`, o linker e o empacotamento atuais do título C. Rust entra como `staticlib`. | Depois de provar a ABI, o ciclo de vida e a limpeza. |
| Como usar o PayloadSDK Rust? | Começar com `core`. Avaliar separadamente a ligação de `ps5-sys` e `ps5-platform` v1.1.0. | Quando a integração precisar de um serviço que o título já não forneça. |
| Qual a saída esperada? | Um título de teste isolado, com relatório por caso e hash dos artefatos. | Antes de criar um pacote para consumidor externo. |

**Limite de escopo.** Não portar o compilador de shaders, o winsys ou os drivers nesta fase. Não alterar capacidades anunciadas nem atribuir conformidade Vulkan à camada Rust com base nos testes da aplicação.

## 2. Inventário e pré-requisitos

Na revisão de planejamento de 22/12/2026, o clone de Mesa já estava disponível e o SDK Rust v1.1.0 já havia sido publicado. Esses dois fatos atualizam o diagnóstico histórico do plano anterior. Registrar sempre os identificadores efetivos do build.

| Componente | Referência para reprodução |
| --- | --- |
| PS5_Vulkan | Código nativo de `7f492b4c6f67a4e8c8c67a4272cfeef22abea9cc`. O commit local `2b00598` acrescenta o plano anterior. |
| PS5_PayloadSDK usado pelo Vulkan | `b83202be73e930050e00de0f1b4d9ec46c0391bf`, base C v0.42, fixado em [setup-native-dependencies.sh](../tools/setup-native-dependencies.sh). |
| SDK Rust estável | [v1.1.0](https://github.com/renan-marcel/PS5_PayloadSDK/releases/tag/v1.1.0), commit `f101d686e18417554811b959aff7bc8c032ef11f`, base C v0.45. |
| PS5_Mesa | [build-radv.sh](../tools/build-radv.sh) fixa `1ba9874f478657ccf6da72ce55f0260164cc0bd0`. O clone inspecionado estava em `13d291043da` e continha o SHA exigido. |
| Ambiente | Windows com Docker Desktop em modo Linux x86-64 como caminho proposto. Manter um Linux nativo de referência conforme [Getting started](GETTING_STARTED.md). |
| Repositório remoto | O clone apontava para `mihawk-99/PS5_Vulkan`. Conferir a propriedade e o destino de publicação antes de enviar alterações. |

### Verificação local sem alterar os repositórios

Execute no PowerShell. Se um SHA estiver ausente, obtenha o histórico necessário antes de iniciar o build correspondente.

```powershell
Set-Location C:\Dev\PS5_Vulkan
git status -sb
git remote -v
git rev-parse HEAD
git -C ..\PS5_PayloadSDK rev-parse 'v1.1.0^{commit}'
git -C ..\PS5_PayloadSDK cat-file -e 'b83202be73e930050e00de0f1b4d9ec46c0391bf^{commit}'
if ($LASTEXITCODE) { throw 'Revisão do SDK nativo ausente' }
git -C ..\PS5_Mesa cat-file -e '1ba9874f478657ccf6da72ce55f0260164cc0bd0^{commit}'
if ($LASTEXITCODE) { throw 'Revisão de Mesa ausente' }
docker version
docker compose version
docker info --format '{{.OSType}}/{{.Architecture}}'
```

- [ ] Registrar os três SHAs, a tag do SDK Rust, versões das ferramentas e variantes de build.
- [ ] Preparar os três clones como diretórios irmãos também no Linux. As receitas usam `git archive`, portanto o histórico Git deve estar acessível.
- [ ] Reservar uma cópia de trabalho Linux gravável para Vulkan. Usar clones de dependências somente para leitura e separar caches por SHA, arquitetura e variante.
- [ ] Conferir as dependências de [ferramentas nativas](NATIVE_TOOLING.md), incluindo compilador, ferramentas LLVM, Python, Meson, Ninja e glslang. Conferir o alvo Rust `x86_64-unknown-freebsd` antes do primeiro build cruzado.
- [ ] Reservar `C:\Dev\output\vulkan-rust\` para resultados. Usar subpastas por revisão, backend e execução. Preservar os arquivos do SDK anterior.

## 3. P0 — reproduzir o controle nativo

Executar os comandos a seguir em Bash, na raiz de uma cópia de build isolada, após instalar os pré-requisitos. O build baixa dependências e recria diretórios gerados. Preservar os resultados anteriores fora de `dist/`. Esta sequência descreve o caminho de controle a validar.

```bash
set -euo pipefail
export PS5_PAYLOAD_SDK_FORK="$(cd ../PS5_PayloadSDK && pwd)"
export PS5_MESA_FORK="$(cd ../PS5_Mesa && pwd)"
export PS5_MESA_REVISION=1ba9874f478657ccf6da72ce55f0260164cc0bd0
make doctor
make deps
make test
make
test -x build/host/ps5-native-tool
test "$(cat .deps/native/ps5-payload-sdk/.ps5-sdk-revision)" = b83202be73e930050e00de0f1b4d9ec46c0391bf
git -C "$PS5_MESA_FORK" diff --exit-code "$PS5_MESA_REVISION" -- include/vulkan include/vk_video
bash tools/build-radv.sh debug
cat .deps/native/radv/PROVENANCE.txt
export RADV_ARCHIVE="$PWD/.deps/native/radv/lib/libvulkan_radeon.ps5.a"
test -s "$RADV_ARCHIVE"
sha256sum "$RADV_ARCHIVE"
bash tools/build-radv-title.sh
title_id=$(python3 -c 'import json; print(json.load(open("sce_sys/param-radv.json"))["titleId"])')
make inspect INSPECT_FILE="dist/$title_id/eboot.bin"
sha256sum "dist/$title_id/eboot.bin"
```

**Por que os caminhos são explícitos**

- [build-radv-title.sh](../tools/build-radv-title.sh) procura por padrão o arquivo no build do repositório irmão. O build fixado exporta `libvulkan_radeon.ps5.a` em `.deps/native/radv/lib/`. Conferir o hash contra `PROVENANCE.txt` e selecionar a biblioteca explicitamente.
- O título usa headers de `$PS5_MESA_FORK/include` enquanto o arquivo estático vem da revisão exportada. Se o diff indicar diferenças, usar uma cópia limpa da revisão fixada. Não descartar alterações do clone do usuário. Na futura integração, apontar o gerador de bindings para os headers instalados junto ao arquivo estático.
- O [Makefile](../Makefile) calcula o título padrão com `sce_sys/param.json`. O teste RADV usa [param-radv.json](../sce_sys/param-radv.json). Passar o caminho exato ao inspetor.
- Na variante otimizada, usar `bash tools/build-radv.sh release` e selecionar `.deps/native/radv-release/`. Guardar seus resultados separados dos de debug.

**Aceite de P0** — reproduzir os testes do host, obter a biblioteca e o título nativos, validar os hashes e a inspeção e guardar um resultado de controle C. Registrar à parte a execução do controle no PS5. Caso o build nativo falhe, investigar a dependência antes de atribuir o erro a Rust. Os testes puros de host podem avançar em paralelo.

## 4. Entregas por PR

Todos os caminhos em `rust/` e os novos alvos abaixo são propostas. O repositório ainda não possui esse workspace. Os números de PR indicam ordem de trabalho, sem reservar números do GitHub.

### PR A — estrutura e chamada mínima · VKR-001 a 005

- [ ] Criar `rust/Cargo.toml`, `rust/Cargo.lock` e `rust/rust-toolchain.toml`. Fixar a ferramenta inicialmente testada no SDK e as dependências. Usar `panic = "abort"` no alvo e deixar testes de host independentes do runtime do console.
- [ ] Criar `rust/probe/` com uma biblioteca `no_std`, `crate-type = ["staticlib"]`, e separar a lógica pura da fronteira C. Começar sem heap, serviços do SDK, threads ou driver.
- [ ] Criar `rust/bridge/probe.h` e `rust/tests/host_roundtrip.c`. Propor `uint32_t ps5vk_rust_probe(uint32_t input)` com entrada 41 e saída esperada 42. Testar a chamada no sentido inverso com um callback C conhecido. Definir aritmética modular e testar também o limite do inteiro.
- [ ] Criar um script Linux de teste e um invólucro PowerShell para Docker. Registrar comandos, versões, códigos de saída, duração e hash. A execução padrão do projeto C deve continuar funcionando sem Cargo.
- [ ] Adicionar testes de regressão que detectem símbolo ausente, retorno incorreto e chamada duplicada. Guardar o log de ligação no host.

**Aceite** — o primeiro build limpo executa a ida e volta no Linux, produz a biblioteca do alvo e demonstra que o código do host não foi incorporado ao artefato do console.

### PR B — contrato de ABI e ligação do título · VKR-006 a 015

- [ ] Criar `rust/ps5-vulkan-sys/`. Inventariar somente os tipos necessários ao lote, os headers de origem, callbacks, tamanhos, offsets, alinhamento, handles e valores de retorno.
- [ ] Produzir verificações C e Rust para `VkApplicationInfo` e `VkInstanceCreateInfo`. No alvo, usar asserções de compilação ou extrair constantes dos objetos. Não tentar executar no Linux um binário compilado para o console.
- [ ] Definir as condições de validade de ponteiros, fatias vazias, comprimento máximo, vida útil e propriedade de cada parâmetro. Usar tipos de largura conhecida e impedir que pânico ou exceção atravesse a fronteira.
- [ ] Preservar [radv_smoke.c](../radv/radv_smoke.c) como controle. Criar um caminho optativo para um pequeno programa C que chama Rust, mantendo uma única função `main` e o startup existente. Reutilizar [radv-link.sh](../tools/radv-link.sh).
- [ ] Inspecionar símbolos indefinidos, dependências do host, símbolos públicos extras, segmentos e alinhamento. Comparar com o controle nativo. Usar saída isolada para não substituir o controle C.
- [ ] Em hardware, registrar um identificador do caso, o valor devolvido por Rust e o encerramento. Se o título falhar antes do primeiro registro, voltar à inspeção e à ligação.

**Aceite** — o caso VKR-015 registra 42 no PS5 e encerra normalmente. Um build aprovado sem execução no console deixa esse caso pendente.

### PR C — instância e dispositivo · VKR-016 a 030

- [ ] Reproduzir o caminho de resolução usado pelo teste C. RADV parte de `vk_icdGetInstanceProcAddr`. O backend ps5vk expõe `vkGetInstanceProcAddr`. Separar funções globais, da instância e do dispositivo.
- [ ] Criar `rust/ps5-vulkan/` com wrappers mínimos para instância, dispositivo físico, dispositivo lógico e fila. Mapear `VkResult` sem perder códigos desconhecidos.
- [ ] Consultar versões, extensões e famílias de filas. Tratar contagem zero, mudanças entre consultas, `VK_INCOMPLETE` e função opcional ausente. Registrar o que foi anunciado e o que foi habilitado.
- [ ] Começar com uma consulta de capacidades em `rust/samples/device_info/`. Comparar com a consulta C no mesmo ambiente. Destruir somente objetos próprios e testar a falha após cada aquisição.

**Aceite** — relatórios C e Rust concordam nos campos determinísticos selecionados. Nenhuma capacidade é declarada apenas pela presença de um ponteiro.

### PR D — buffers e sincronização · VKR-031 a 045

- [ ] Transferir um padrão determinístico entre buffers e recuperar os bytes pela CPU. Testar tamanho mínimo, deslocamento permitido e um caso de limite rejeitado pelo wrapper antes da chamada.
- [ ] Validar requisitos de memória, alinhamento, seleção de tipo, coerência e intervalos de mapeamento. Separar memória do alocador Rust e memória do dispositivo.
- [ ] Tratar envio, conclusão, timeout e liberação como etapas distintas. Não reutilizar nem liberar um objeto enquanto houver trabalho pendente. Testar erros de limpeza no host com funções simuladas.

**Aceite** — os bytes úteis coincidem com o controle. Uma divergência produz posição, esperado, observado e identificador da execução.

### PR E — primeira imagem e primeiro triângulo · VKR-046 a 060

- [ ] Criar `rust/samples/clear_image/` com alvo fora da tela e formato suportado pelos dois caminhos. Proposta inicial de 64 × 64 pixels RGBA8, condicionada à consulta das propriedades do dispositivo.
- [ ] Executar a limpeza com valores de cor que permitam detectar troca de canais. Copiar para leitura pela CPU conforme o caminho Vulkan validado em C. Normalizar padding e orientação antes da comparação.
- [ ] Criar `rust/samples/triangle/` reutilizando os [shaders de controle](../radv/shaders). Registrar hash do SPIR-V, formato, dimensões, backend e versão do compilador.
- [ ] Guardar a referência C antes da medição Rust. Comparar integralmente a cor uniforme. Definir antecipadamente o tratamento de bordas e a tolerância de resultados de ponto flutuante para o triângulo.

**Aceite** — as duas imagens têm evidência comparável no PS5, com registro de destruição dos recursos. Uma captura de tela isolada não encerra esta etapa.

### PRs seguintes — completar a matriz

| Casos | Trabalho | Evidência para encerrar |
| --- | --- | --- |
| VKR-061–075 | Uniformes, vértices, índices, descritores, texturas, computação e barreiras. Incluir deslocamentos internos de buffers. | Dados conhecidos após computação e imagens comparadas caso a caso. |
| VKR-076–090 | Superfície, exibição, swapchain, aquisição, apresentação, recriação e encerramento. | Sequência de quadros com duração e limite de timeout definidos antes do teste. |
| VKR-091–105 | Repetir casos comuns em ps5vk e separar extensões específicas. | Tabela de suporte por backend, inclusive motivos de recusa. |
| VKR-106–120 | Template externo, exemplos, build sem arquivos locais implícitos e medição de memória e tempo. | Consumidor externo compilado a partir de clone limpo e comparação com o controle C. |
| VKR-121–135 | Injeção de falhas no host, repetição, aplicação de referência, documentação e pacotes. | Manifesto verificado, regressão reproduzível e resultados de hardware por caso da candidata. |

## 5. Decisão sobre a versão do SDK

A presença da v1.1.0 no disco não muda a revisão usada pelo Vulkan. `PS5_PAYLOAD_SDK_FORK` escolhe o caminho do clone. O script de dependências escolhe o commit. Executar a matriz abaixo em diretórios de build independentes e manter o mesmo SHA de Mesa.

| Ensaio | SDK C | Rust | Pergunta |
| --- | --- | --- | --- |
| A | v0.42 fixada | Ausente | O controle C funciona com as dependências originais? |
| B | v0.42 fixada | Somente `core` | A ABI e a ligação Rust funcionam com o controle preservado? |
| C | v0.45 da tag v1.1.0 | Ausente | O SDK atualizado mantém o comportamento do controle C? |
| D | v0.45 da tag v1.1.0 | Mesmo programa de B | A troca do SDK afeta o caminho Rust mínimo? |
| E | v0.45 da tag v1.1.0 | Serviço específico de `ps5-platform` | O serviço necessário funciona no título sem conflito de símbolos ou de alocadores? |

- Se A falhar, corrigir a linha de base. Se apenas B falhar, investigar ABI e ligação.
- Se C falhar, manter o pin original e abrir uma tarefa isolada de compatibilidade. Não avançar para uma troca global do SDK.
- Se D passar e E falhar, manter a biblioteca mínima e isolar o serviço específico.
- Somente propor a mudança do pin em PR independente, após repetir os controles nativos e justificar o benefício. A avaliação de E pode esperar até existir um consumidor real.

## 6. Testes, CI e resultados

### Comandos propostos para o futuro workspace

Estes comandos passam a ser aplicáveis após a criação do workspace e da crate `ps5vk-probe` no PR A. A ferramenta de formatação e o Clippy devem estar instalados na imagem.

```bash
cargo fmt --manifest-path rust/Cargo.toml --all -- --check
cargo test --manifest-path rust/Cargo.toml --workspace --locked
cargo clippy --manifest-path rust/Cargo.toml --workspace --locked -- -D warnings
cargo build --manifest-path rust/Cargo.toml --locked --release \
  --target x86_64-unknown-freebsd -p ps5vk-probe
cargo doc --manifest-path rust/Cargo.toml --workspace --locked --no-deps
```

- [ ] Manter o [workflow nativo](../.github/workflows/tooling.yml) independente. Separar os jobs de testes Rust no Linux, compilação cruzada, integração RADV e documentação.
- [ ] Detectar dependências ausentes antes de iniciar a integração. Mostrar precisamente o que está bloqueado e qual job chegou a executar.
- [ ] Adicionar um teste de falha intencional no host para verificar se o relatório identifica a etapa e preserva o erro original. Excluir da execução automática os casos conhecidos de falha de GPU, conforme [AGENTS.md](../AGENTS.md).
- [ ] Repetir os testes e auditorias aplicáveis do [guia de testes](TESTING.md). Executar `make ci` em uma área de build separada da coleta de evidências.
- [ ] Manter os resultados por ambiente. Um teste simulado comprova o comportamento da lógica no host. Para o PS5, registrar uma execução física do caso com o artefato correspondente.

### Modelo de evidência por caso

```text
Caso                      VKR-___
Ambiente e backend        ___
Revisões Vulkan/Mesa/SDK  ___
Ferramentas e variante    ___
SHA-256 do artefato       ___
Controle C e entrada      ___
Resultado esperado        ___
Resultado observado       ___
Código e duração          ___
Limpeza e pendências      ___
Estado e justificativa    ___
Referência da evidência   ___
```

Usar um único estado entre **OK**, **Falha**, **Pulado**, **Sem suporte** e **Bloqueado**. Contabilizar os cinco grupos separadamente. Em caso de timeout, interromper os casos dependentes e preservar os registros. Guardar informações sensíveis no ambiente local. Sanitizar relatórios antes de versioná-los.

## 7. Critérios para publicar

- [ ] Confirmar o fork de destino e o fluxo de revisão. Manter a política local do repositório até uma decisão explícita sobre GitFlow.
- [ ] Documentar instalação, recursos por backend, limites conhecidos, exemplos, erros e regras de propriedade. Vincular cada capacidade publicada aos casos correspondentes.
- [ ] Definir a versão Rust independentemente da versão Vulkan anunciada, do SDK e da numeração dos títulos. Conferir os filtros de tags dos workflows antes de publicar.
- [ ] Confirmar reprodutibilidade em clone limpo, executar dez regressões de host como meta inicial e testar a candidata no console. Publicar hashes e diferenças conhecidas entre os builds.
- [ ] Demonstrar a reversão ao caminho nativo sem Rust, preservando os mesmos pins e resultados de referência.
- [ ] Verificar as licenças dos componentes distribuídos e atualizar os avisos de atribuição aplicáveis.

**Próxima tarefa executável** — reproduzir P0 e registrar o primeiro controle C. Em seguida, implementar apenas VKR-001 a VKR-005. A decisão de atualizar o PayloadSDK e qualquer alteração interna no Mesa ficam fora desse primeiro PR.
