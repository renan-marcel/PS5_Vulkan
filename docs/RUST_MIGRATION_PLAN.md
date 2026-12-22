# Suporte a Rust no PS5_Vulkan

Este documento reúne a experiência do [PS5_PayloadSDK](https://github.com/renan-marcel/PS5_PayloadSDK) e um plano para permitir que aplicações Rust usem Vulkan no PS5. Destina-se a quem vai implementar, revisar, testar e publicar o suporte. É uma proposta de trabalho. Nenhum executável Vulkan em Rust foi validado nesta etapa.

**Primeira entrega recomendada** — uma biblioteca Rust `no_std` chamada pelo programa C de teste. Primeiro ela devolve um resultado conhecido sem tocar na GPU. Em seguida consulta o dispositivo pelo caminho Vulkan já utilizado pelo projeto. A primeira prova gráfica será uma imagem pequena de cor uniforme, comparada byte a byte com a implementação nativa nas mesmas condições.

## 1. O que foi feito no PS5_PayloadSDK

### Evolução funcional

| Marco | Trabalho realizado | Lição para Vulkan |
| --- | --- | --- |
| Prova inicial | Compilação cruzada em Docker Desktop com contêiner Linux, execução pelo CRT do SDK e notificação no PS5. | Isolar a ligação C/Rust antes de introduzir chamadas gráficas. |
| Primeiros 60 testes | Inicialização, buffers, heap, bindings, aplicação, arquivos, threads, tempo, canais, sincronização, dados binários, FFI e estresse. Evolução de ELFs isolados para um único executável com etapas numeradas. | Preservar identificadores de caso e imprimir o resultado de cada etapa, inclusive quando outra falha. |
| 61–75 | Diagnóstico, erros, limpeza, resumo com versão e tempo. | Registrar o primeiro erro do driver e verificar a liberação de objetos em cada saída. |
| 76–90 | Arquivos, diretórios e integridade de dados. | Conferir tamanho e conteúdo das saídas, com caminhos isolados para cada execução. |
| 91–105 | Concorrência, canais, tempo limite e encerramento. | Distinguir trabalho enviado de trabalho concluído pela GPU. |
| 106–120 | Template externo e builds com e sem alocação dinâmica. | Provar o uso fora do repositório e manter explícita a escolha do alocador. |
| 121–135 | Aplicação de referência, trabalho em thread, dados e arquivos. | Encerrar a primeira série com uma aplicação de ponta a ponta. |
| Estabilização | Testes automatizados no host, falhas simuladas, compilação cruzada, inspeção de ELF, verificação de ABI, repetição em Docker e comparação de hashes em clone limpo. | Separar evidências do host, da ligação e do hardware. |

A divisão em lotes de 15 reduziu as intervenções manuais. O SDK preservou o modo rápido e a regressão completa. Veja [roadmap](https://github.com/renan-marcel/PS5_PayloadSDK/blob/d3d1df2/Docs/Roadmap.md) e [guia Rust](https://github.com/renan-marcel/PS5_PayloadSDK/blob/d3d1df2/Docs/Rust.md). As etapas intermediárias de desenvolvimento não correspondem necessariamente a tags publicadas.

### Componentes reutilizáveis

| Componente no SDK | Responsabilidade | Aplicação no PS5_Vulkan |
| --- | --- | --- |
| `rust/ps5-sys` | Declarações de ABI C, tipos e constantes dependentes do alvo. | Adotar a mesma separação para tipos Vulkan e funções externas. |
| `rust/ps5-platform` | Notificações, heap, arquivos temporários, relógios, threads e canais. | Reutilizar apenas os serviços compatíveis com a revisão nativa selecionada. |
| `rust/hello-rust`, `starter`, `filesystem`, `threads`, `timer` | Exemplos pequenos por recurso. | Criar exemplos gráficos independentes e reproduzíveis. |
| `rust/template` e `rust/reference` | Projeto independente e aplicação de referência. | Validar um consumidor externo com dependências fixadas. |
| `rust/suite` | Sequenciamento, contadores, falhas, dependências e relatório. | Usar o formato de relatório e criar uma numeração específica para Vulkan. |
| `docker/rust-test` | Imagem Linux, PowerShell, testes e geração de artefatos. | Reaproveitar a automação e adaptar o estágio de ligação ao título Vulkan. |
| `website` e `Docs/API` | GitHub Pages, Rustdoc, busca e verificação de contratos extraídos do código. | Publicar exemplos e limites por backend, com links para as evidências. |

O SDK compila bibliotecas estáticas para `x86_64-unknown-freebsd`, usa `panic = "abort"` e delega a ligação final à cadeia nativa. A imagem de referência usa Rust 1.91 e LLVM 19. A compatibilidade com a cadeia Vulkan precisa de teste próprio. A imagem do SDK e o alvo Rust são pontos de partida.

### Entregas comprovadas e limites

- **Publicações.** As tags Rust encontradas foram [v0.3.0](https://github.com/renan-marcel/PS5_PayloadSDK/releases/tag/v0.3.0) e [v1.0.0](https://github.com/renan-marcel/PS5_PayloadSDK/releases/tag/v1.0.0). A base C da estável é a v0.45. A numeração Rust é independente da versão C.
- **Console.** Renan confirmou as 135 etapas da v1.0.0-rc.1. A [nota da v1.0.0](https://github.com/renan-marcel/PS5_PayloadSDK/blob/d3d1df2/Docs/releases/v1.0.0.md) distingue esse resultado das 40 execuções da estável em Docker. A versão incorporada afeta o hash do ELF.
- **Exemplos.** As 24 pastas originais deram origem a 25 ELFs, pois CMake gera dois programas. Há três bibliotecas compartilhadas. Renan confirmou o funcionamento dos 25 ELFs da revisão `8f58cae`. Os seis exemplos de escopo reduzido são `arbitrary_syscall`, `hello_kenv`, `list_files`, `ps`, `test_privileges` e `install_app`. Os detalhes estão no [catálogo](https://renan-marcel.github.io/PS5_PayloadSDK/exemplos.html). Essa execução manual é separada das 135 etapas. Não há registro individual de firmware e logs de todos os exemplos.
- **Documentação.** A [referência publicada](https://renan-marcel.github.io/PS5_PayloadSDK/referencia.html) cobre C, três exemplos C++ e as crates Rust. Na geração verificada foram 267 declarações C, 74 Rust e seis funções C++ nos exemplos. O levantamento dos stubs encontrou 33 bibliotecas, 11.027 entradas e 8.612 nomes únicos. Só 50 nomes coincidiram com títulos da referência. Uma coincidência de nome não confirma assinatura nem comportamento.
- **Integração.** Os PRs [#10](https://github.com/renan-marcel/PS5_PayloadSDK/pull/10) e [#11](https://github.com/renan-marcel/PS5_PayloadSDK/pull/11) integraram e publicaram a referência. O [#12](https://github.com/renan-marcel/PS5_PayloadSDK/pull/12) levou `CODEOWNERS` a `develop`. Os PRs [#13](https://github.com/renan-marcel/PS5_PayloadSDK/pull/13) e [#14](https://github.com/renan-marcel/PS5_PayloadSDK/pull/14) integraram os exemplos e publicaram o catálogo. A verificação da busca no navegador passou em 390 e 1280 pixels. Houve cancelamentos por falta de runners macOS ARM64 antes de qualquer etapa de compilação.
- **Prévia.** A [branch de preparação da v1.1.0](https://github.com/renan-marcel/PS5_PayloadSDK/tree/eea539f) inclui o pacote de exemplos. Duas compilações locais com dez execuções completas cada produziram hashes iguais para `suite.elf`, `rust-api.tar.gz` e `rust-samples.tar.gz`. Os 28 binários do pacote foram conferidos pelo manifesto interno. Essa prévia ainda não tinha tag nem validação própria no PS5 no levantamento de 22/12/2026.

No repositório anterior, `.\docker\rust-test\test.ps1` gera a suíte e `.\rust\samples\build.ps1` gera os exemplos. As saídas usadas no Windows foram `C:\Dev\output\suite.elf`, `C:\Dev\output\rust-samples\` e `C:\Dev\output\v1.1.0-preview\`. Manter uma pasta independente para Vulkan evita substituir esses arquivos.

## 2. Diagnóstico do PS5_Vulkan

Base analisada em 22/12/2026, commit `7f492b4c6f67a4e8c8c67a4272cfeef22abea9cc`. Não havia arquivos Rust nem manifestos Cargo versionados. O clone estava em `main` e `origin` apontava para `mihawk-99/PS5_Vulkan`. Não se presume que o remoto seja o fork de Renan. Confirmar o destino antes de publicar qualquer alteração.

| Área | Evidência no repositório | Consequência |
| --- | --- | --- |
| RADV | [README](../README.md), [build](../tools/build-radv.sh), [teste C](../radv/radv_smoke.c) | Primeiro backend. A aplicação resolve a entrada pelo `vk_icdGetInstanceProcAddr`. A biblioteca estática inclui RADV e componentes Mesa. |
| ps5vk | [Implementação](../driver/ps5vk_instance.c), [verificação](../tools/check-driver.sh) | Segundo backend. Usa `vkGetInstanceProcAddr` e precisa de resultados independentes. |
| Aplicação e testes | [Aplicação](../src/main.cpp), [runner de host](../host/runner/runner_host_main.cpp), [testes](TESTING.md) | Preservar os executáveis de controle, referências de imagem e auditorias existentes. |
| Ligação | [Receita RADV](../tools/radv-link.sh), [título de teste](../tools/build-radv-title.sh) | Manter startup, bibliotecas nativas, script de ligação, conversão e empacotamento do título. Um ELF da suíte anterior não substitui esse fluxo. |
| Infraestrutura | [Workflow atual](../.github/workflows/tooling.yml), [instruções](../AGENTS.md) | Preservar a validação nativa em Ubuntu 24.04 e as regras de versionamento de títulos. |

O README distingue RADV, que anuncia Vulkan 1.4, e ps5vk, que anuncia 1.1. A versão anunciada, a superfície dos bindings Rust e a conformidade CTS devem ser relatadas separadamente. Para o estado atual, consultar [trabalho ativo](VULKAN_PROBE_ACTIVE.md), [plano Vulkan 1.4](VULKAN_1_4_PLAN.md) e [CTS](CTS.md). A frente de Rust é uma proposta adicional à prioridade nativa registrada nesses documentos.

### Dependências que precisam ser resolvidas primeiro

1. [setup-native-dependencies.sh](../tools/setup-native-dependencies.sh) exporta `b83202be73e930050e00de0f1b4d9ec46c0391bf` de `../PS5_PayloadSDK`. A revisão existe no clone local. Seu instalador usa v0.42 e a árvore não contém `rust/`. Alterar apenas `PS5_PAYLOAD_SDK_FORK` troca a localização do repositório e preserva o SHA.
2. A `main` do SDK em `d3d1df2` usa v0.45. A comparação com o pin anterior altera 53 arquivos em `include/` e `platform/`. **Manter o pin atual no primeiro experimento.** Executar a primeira função Rust sem dependência do SDK Rust. Se forem necessários serviços de plataforma, testar a v0.45 em uma matriz separada antes de decidir pela atualização.
3. [build-radv.sh](../tools/build-radv.sh) fixa `PS5_Mesa` em `1ba9874f478657ccf6da72ce55f0260164cc0bd0`. O diretório irmão padrão e `.deps/` estavam ausentes. Conferir se há um caminho alternativo configurado antes de obter as dependências. Disponibilizar o histórico Git dos dois repositórios no ambiente Linux. Copiar apenas arquivos soltos impede o uso de `git archive`.
4. O build normal gera `.deps/native/radv/lib/libvulkan_radeon.ps5.a`, os headers associados e `PROVENANCE.txt`. A variante otimizada usa `radv-release`. Conferir a origem do arquivo realmente selecionado pelo título, que admite `RADV_ARCHIVE`. Não misturar headers, arquivos ou resultados entre variantes.

## 3. Arquitetura proposta

Começar pelo consumo do driver existente por uma aplicação Rust. Manter Mesa, RADV, ps5vk, os compiladores de shaders e o empacotamento atuais. A reescrita de componentes internos exigiria resultados próprios de compatibilidade e desempenho e fica fora desta primeira série.

```text
Título nativo e CRT existentes
  -> entrada C pequena com seleção explícita do backend
  -> rust/samples ou rust/suite (staticlib)
  -> ps5-vulkan (objetos, erros e ciclos de vida)
  -> ps5-vulkan-sys (tipos ABI e tabela de funções)
  -> RADV ou ps5vk
```

| Caminho proposto | Conteúdo e contrato |
| --- | --- |
| `rust/Cargo.toml` e `Cargo.lock` | Workspace isolado, versões fixadas, testes sem console e builds reproduzíveis. |
| `rust/ps5-vulkan-sys/` | Subconjunto mínimo da ABI. Origem de cada tipo, extensão, função e constante rastreável aos headers usados na compilação. |
| `rust/ps5-vulkan/` | API segura incremental, erros tipados, regras de propriedade e sincronização. |
| `rust/bridge/` | Adaptador C para o ponto de entrada e para layouts ou macros que ainda precisem permanecer em C. |
| `rust/samples/` | Consulta de dispositivo, limpeza de imagem, triângulo, transferência, computação e apresentação. |
| `rust/suite/` | Seleção de lotes, resultados por caso e comparação com o controle nativo. |
| `docker/rust-test/` | Imagem Linux e comandos PowerShell para montar dependências, compilar e exportar evidências. |
| `docs/` e `artifacts/rust/` | Manuais versionados e resultados locais separados. Manter produtos de build fora do Git. |

### Decisões de implementação

- **ABI.** Usar `#[repr(C)]` onde aplicável e representar cada handle de acordo com os headers do alvo. Conferir tamanho, alinhamento, offsets, assinaturas, tipos de callbacks e valores de constantes em C e Rust. Gerar as verificações com os mesmos headers e definições do driver. Usar uma representação que aceite valores desconhecidos de enums e códigos de erro.
- **Bindings.** Para o primeiro lote, gerar ou declarar só os símbolos necessários. Avaliar uma crate existente em um experimento isolado com os mesmos critérios de `no_std`, resolução explícita de funções, versão dos headers, licença e ausência de dependência de um carregador de desktop. Registrar a decisão antes de ampliar a superfície.
- **Resolução.** Separar funções globais, de instância e de dispositivo. Verificar ponteiro, versão, extensão anunciada e extensão habilitada. Retornar erro legível se faltar função obrigatória. Marcar casos opcionais indisponíveis como sem suporte.
- **Propriedade.** Identificar objetos emprestados e próprios. Uma imagem da swapchain é emprestada. Não destruir o dispositivo enquanto houver filhos ou comandos em uso. Manter os dados referenciados por ponteiros vivos durante todo o período exigido pela chamada. Não permitir unwinding através da ABI.
- **Memória.** Começar sem heap Rust. Separar heap da CPU, memória Vulkan e buffers mapeados. Verificar requisitos de tamanho, alinhamento, tipos de memória, coerência e intervalos. Usar o mesmo alocador para criação e liberação. Adiar `Send` e `Sync` até demonstrar as condições de sincronização de cada tipo.
- **Ligação.** Manter uma única definição de `main` e do runtime de pânico. No primeiro protótipo, o título C fornece `main` e chama uma função Rust com ABI C. Na ligação, usar a receita do backend e inspecionar símbolos, relocação, alinhamento e dependências. Impedir a entrada de bibliotecas exclusivas do host.
- **Evidência.** Preservar os invariantes do [plano nativo](VULKAN_PROBE_PLAN.md). Reutilizar shaders e resultados de referência quando forem equivalentes. Excluir das filas automáticas os casos catalogados como causadores de falha. Uma referência nova requer origem, revisão e comparação independente.

## 4. Sequência de execução

Os números seguintes são **propostas de casos**, sem resultados atribuídos. Cada lote tem 15 casos para facilitar a repetição. Dar a cada caso um teste isolado e um resultado verificável. A sequência técnica é prioritária sobre a numeração de versões sugerida.

### Preparação P0 — reproduzir o controle nativo

- Verificar os SHAs e montar o ambiente Linux com finais de linha LF, caminhos sensíveis a maiúsculas e cache separado por revisão, compilador e variante. Seguir [início rápido](GETTING_STARTED.md) e [ferramentas nativas](NATIVE_TOOLING.md).
- Registrar o controle C antes de adicionar Rust. Rodar `make test`, `make ci` e as verificações de [AGENTS.md](../AGENTS.md) correspondentes ao componente. Para RADV, registrar a proveniência e obter uma execução comparável do teste C. Distinguir falhas preexistentes do efeito de uma mudança.
- Testar Docker Desktop como caminho principal em Windows. Mapear os repositórios irmãos no mesmo nível dentro do Linux, reservar escrita para artefatos e testar um build limpo sem caches. Comparar com o ambiente Linux da CI.
- **Saída:** inventário de revisões e ferramentas, build nativo reproduzível e resultado de controle por backend efetivamente disponível. Se Mesa faltar, continuar os testes puros de host e deixar a integração RADV como bloqueada.

### Lotes de desenvolvimento

| Versão proposta | Casos | Conteúdo dos 15 casos | Critério de saída |
| --- | --- | --- | --- |
| 0.1.0 | VKR-001–015 | Integração e ABI, detalhadas abaixo. | A chamada C/Rust é reproduzível e o host detecta divergências de layout ou símbolo. |
| 0.2.0 | VKR-016–030 | 016–020 funções globais, instância e erro de versão. 021–025 dispositivos, propriedades e filas. 026–030 dispositivo lógico, comandos opcionais, erros e destruição. | Relatório de capacidades comparável ao controle C no mesmo backend. Testar enumeração vazia e mudanças de quantidade. |
| 0.3.0 | VKR-031–045 | 031–035 buffers, requisitos, offsets, alocação e associação. 036–040 mapeamento, cópia e coerência. 041–045 comandos, submissão, espera, leitura e limpeza. | Uma transferência de padrão conhecido retorna bytes idênticos no console. Prazo excedido bloqueia reutilização prematura. |
| 0.4.0 | VKR-046–060 | 046–050 imagem, memória, vista, layout e limpeza com cor fixa. 051–055 cópia para CPU, stride, canais, hash e divergência. 056–060 módulos SPIR-V, pipeline, triângulo, comparação e descarte. | Primeira imagem e primeiro triângulo sem apresentação, confrontados com o controle C. |
| 0.5.0 | VKR-061–075 | 061–065 buffers de vértices, índices e uniformes. 066–070 descritores, textura e amostragem. 071–075 computação, barreiras, leitura, reutilização e falha parcial. | Cada caso aceito produz dados ou pixels esperados. Usar como regressão o teste nativo de offsets em buffers. |
| 0.6.0 | VKR-076–090 | 076–080 descoberta de exibição, superfície, formato, extensão e swapchain. 081–085 aquisição, sincronização, renderização, apresentação e reciclagem. 086–090 indisponibilidade, recriação, timeout, encerramento e repetição. | Apresentação estável no console com critérios de duração e número de quadros registrados antes do teste. |
| 0.7.0 | VKR-091–105 | 091–095 resolução e capacidades do ps5vk. 096–100 repetição dos casos portáveis nos dois drivers. 101–105 extensões opcionais, recusas, limpeza e comparação. | Matriz por backend e variante, com justificativa para cada diferença. |
| 0.8.0 | VKR-106–120 | 106–110 template, build externo, configuração, ligação e inspeção. 111–115 exemplos e diagnóstico. 116–120 repetição, memória, latência, resultados e empacotamento. | Um consumidor externo compila sem depender de arquivos não versionados. |
| 0.9.0 e candidata | VKR-121–135 | 121–125 falhas simuladas. 126–130 estabilidade, repetição e desempenho. 131–135 aplicação de referência, resultados reproduzíveis, compatibilidade, documentação e manifesto. | Revisão de API, regressão completa e evidência no PS5 da candidata. |
| 1.0.0 | Aceitação | Repetir a matriz suportada com os artefatos finais. | Publicar somente os recursos com evidência e declarar limites e versões testadas. |

### Primeiro lote, caso por caso

| ID | Onde verificar | Resultado esperado |
| --- | --- | --- |
| VKR-001 | Host | Um clone limpo resolve dependências fixadas com `Cargo.lock`. |
| VKR-002 | Host | O módulo de lógica compila e passa nos testes unitários sem driver. |
| VKR-003 | Alvo | A biblioteca `no_std` compila para a arquitetura do título. |
| VKR-004 | Host | C chama uma função Rust que devolve uma constante conhecida. |
| VKR-005 | Host | Rust chama uma função C e preserva parâmetros e retorno. |
| VKR-006 | Host | Ponteiro nulo permitido e comprimento zero são tratados de acordo com o contrato. |
| VKR-007 | Host | Capacidade insuficiente gera erro sem escrita fora dos limites. |
| VKR-008 | Host e alvo | Tamanhos e alinhamentos dos tipos fundamentais coincidem. |
| VKR-009 | Host e alvo | Layout e offsets de `VkApplicationInfo` coincidem. |
| VKR-010 | Host e alvo | Layout e offsets de `VkInstanceCreateInfo` coincidem. |
| VKR-011 | Host e alvo | Representações de handles, flags e `VkResult` são compatíveis. |
| VKR-012 | Host | Um resolvedor simulado sem função obrigatória retorna erro identificado. |
| VKR-013 | Host | Uma falha simulada de inicialização libera exatamente uma vez cada recurso adquirido. |
| VKR-014 | Alvo | A ligação e a inspeção do título passam sem símbolos duplicados nem dependências indevidas. |
| VKR-015 | PS5 | O título nativo chama Rust, recebe a constante de controle, registra o resultado e encerra normalmente, sem submeter trabalho gráfico. |

**Para o primeiro PR**, implementar somente P0 e VKR-001–005 com um teste de ida e volta C/Rust, exportar um relatório de build e preservar os testes nativos. O restante do lote deve ter revisão própria quando a ABI real entrar no código.

## 5. Estratégia de validação e entrega

### Matriz mínima

| Camada | Verificação | O que pode ser afirmado |
| --- | --- | --- |
| Host Linux | Testes Rust, adaptador C, resolvedor simulado e falhas injetadas | A lógica e o tratamento de erros passaram no host. |
| Compilação cruzada | ABI contra os headers do alvo, ligação e inspeção do artefato | O título é compatível com os controles estáticos executados. |
| Regressão nativa | `make test`, `make ci`, `make inspect` após o build aplicável, `tools/check-driver.sh`, `tools/check-psbc-link.sh`, `tools/check-vulkan-runtime.sh` e `tools/check-runner-cases.sh` conforme o escopo | Os componentes nativos cobertos continuam funcionando. |
| Auditorias | `tools/command_audit.py --check`, `tools/limits_audit.py --check` e `tools/format_audit.py --check` para a implementação pertinente | O inventário corresponde aos critérios auditados. Não certifica o novo wrapper Rust. |
| Console | Mesmo driver, dados, shader, resolução, formato e variante para C e Rust | O caso específico funcionou naquela configuração. |
| Candidata | `tools/build-all-titles.sh` quando aplicável, clone limpo, manifestos, consumidor externo e comparação de resultados | Há evidência suficiente para avaliar a publicação do conjunto testado. |

### Como comparar resultados

1. Capturar primeiro o controle C e depois o caso Rust. Manter conteúdo, versão do shader, formato e dimensões constantes. Não substituir automaticamente uma referência que divergiu.
2. Em buffers e imagens determinísticas, comparar bytes úteis após normalizar stride, ordem dos canais e orientação. Registrar hash, primeira posição divergente e valores esperado e observado. Para ponto flutuante, definir tolerância por caso antes da execução e informar o erro máximo.
3. Escolher um único estado por caso entre `OK`, `FALHA`, `PULADO`, `SEM_SUPORTE` ou `BLOQUEADO`. Timeout conta como falha do caso iniciado. Se faltar dependência anterior, registrar a causa e pular os dependentes. Nenhum desses estados secundários entra como sucesso.
4. Para desempenho, separar compilação de shaders, tempo de CPU, espera e apresentação. Fixar cenas e aquecimento. Comparar mediana e p95 com o controle C na mesma variante, com cache frio e aquecido em séries distintas. Definir um orçamento antes da coleta.
5. Na candidata, repetir pelo menos dez vezes a suíte de host como critério proposto, testar o pacote em clone limpo e repetir no console os caminhos assumidos como suportados. Falha de infraestrutura deve ser registrada separadamente de falha de compilação ou execução.

Use o modelo abaixo para registrar cada execução.

```text
caso=VKR-___  ambiente=host|alvo|ps5  backend=___  variante=___
commit_vulkan=___  commit_sdk_c=___  commit_sdk_rust=___  commit_mesa=___
toolchain=___  hash_artefato=___  referencia=___  hash_saida=___
esperado=___  observado=___  codigo=___  duracao_ms=___  limpeza=___
estado=___  causa=___  evidencia_local=___
```

Guardar dados de ambiente sensíveis apenas no registro local. No Git, publicar evidências sanitizadas. Seguir [AGENTS.md](../AGENTS.md) quanto ao local de registro e à separação dos documentos permanentes, do estado ativo e dos logs. A atualização da frente Rust não deve apagar nem reordenar o histórico nativo.

### Automação e publicação propostas

- Reservar `C:\Dev\output\vulkan-rust\` para o novo trabalho. Separar `host/`, `debug/`, `release/` e `reports/` por execução. Guardar manifesto de versões, hashes e relatório. Usar um título de teste com seleção de casos quando o ciclo de vida do backend permitir.
- Manter o workflow nativo. Adicionar um job Rust para formatação, testes, compilação e documentação. Só executar a integração real com Mesa onde a revisão fixada estiver disponível. Exibir claramente a ausência de dependências. Não transformar testes simulados em evidência de hardware.
- Começar com a política local de [AGENTS.md](../AGENTS.md). O fluxo `feature → develop → release → main` pertence ao fork do SDK. Para adotá-lo em Vulkan, primeiro definir o fork de destino, a política de branches, o responsável por revisão e a proteção desejada. Não alterar remotos automaticamente.
- Versionar o suporte Rust separadamente do driver, da versão Vulkan exposta e dos títulos. Avaliar tags como `rust-v0.1.0` para preservar os padrões de tags da CI nativa. Testar os filtros antes da primeira tag. Manter um único workflow responsável por cada publicação.
- Publicar um guia de instalação, tabela de suporte por backend, referência Rustdoc e exemplos pesquisáveis. Documentar pré-condições, erros, tempo de vida, limpeza e evidência de cada exemplo. Incluir arquivo de hashes, inventário de dependências e avisos de licença conforme [LICENSE](../LICENSE) e [NOTICE.md](../NOTICE.md).
- Se uma regressão aparecer, desabilitar o alvo Rust opcional e repetir o controle C com os mesmos pins. Isolar o primeiro commit divergente e reverter a alteração correspondente sem reescrever histórico publicado.

## 6. Riscos e ordem de decisão

| Risco | Sinal de alerta | Resposta |
| --- | --- | --- |
| Incompatibilidade v0.42 e v0.45 | Símbolo ausente, layout diferente ou alteração na ligação | Testar cada SDK com o mesmo programa C mínimo antes de mudar os pins. |
| Mistura entre host e alvo | Teste Linux aprovado e título recusado | Comparar ABI, processo de ligação e inspeção do título com o controle nativo. |
| Confusão entre backends | Função disponível em apenas um driver | Resolver capacidades em tempo de execução e separar resultados. |
| Recurso em uso pela GPU | Corrupção intermitente, timeout ou falha ao encerrar | Suspender o lote, retornar ao último caso estável e revisar sincronização e propriedade. |
| Validação superficial | A imagem aparece, mas os dados não coincidem | Exigir leitura de retorno e comparação independente para os casos determinísticos. |
| Escopo excessivo | Necessidade de reescrever o driver para um primeiro exemplo | Voltar à função C/Rust mínima e ampliar a interface somente conforme a evidência. |

**Para começar**, confirmar o acesso à revisão de Mesa, reproduzir o build nativo com o SDK fixado e executar a chamada C/Rust sem GPU. A primeira decisão de atualização do SDK deve ser baseada nessa comparação. O primeiro resultado visual esperado é a imagem de cor uniforme de VKR-046–055.
