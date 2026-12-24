# Vulkan somente em Rust · desenho

Estado: implementado e executado no PS5 com os dois drivers. Veja o
[registro de hardware](RUST_PROGRESS.md#2026-12-24--vulkan-somente-em-rust) e a
seção [Como ficou](#como-ficou), com as diferenças em relação a esta proposta.

## Objetivo

Um título do PS5 que cria, usa e libera todos os objetos Vulkan em Rust, sem
a ponte C++, com dono definido para cada recurso. Ele repete o teste de
apresentação atual, com o contador de FPS, nos dois drivers. O resultado
mostra se um aplicativo Rust pode usar esse caminho e quanto ele custa em
relação à versão C++.

## Limites

**Faz parte**
- Crate `ps5-vulkan`, com a camada de posse sobre a `ash`.
- Título de apresentação de 600 quadros e, em seguida, o teste de carga.
- Falhas simuladas em cada chamada que pode falhar.

**Não faz parte**
- Reescrever RADV, ps5vk ou o compilador de shaders.
- Remover ou alterar o teste C++. Ele continua sendo o controle.
- Gerenciador de memória da GPU, modelo de projeto, texturas, computação e
  várias threads. Cada um pede um desenho próprio depois deste resultado.

**Não pode acontecer**
- Liberar um objeto que a GPU ainda possa usar.
- Chamar de segura uma função cujo uso incorreto viole as regras do Vulkan.
- Quebrar o pacote Rust 1.0.0, que compila sem rede.

## Fatos verificados

| Fato | Consequência |
| --- | --- |
| `ash` 0.38.0 sem recursos padrão compila com Rust 1.91.1 para `x86_64-unknown-freebsd`, sem `std` nem outras dependências. A licença é MIT ou Apache-2.0. | Serve para o título. Só a compilação foi testada, não a execução no PS5. |
| Ela exige `alloc`. | O título fornece um alocador. |
| Ela não libera nenhum objeto. | A posse fica na nossa camada. |
| Uma função ausente no driver vira `panic!` na chamada. | A camada confere as funções antes de usá-las e devolve um erro com o nome. |
| `rust/template/build.sh` usa `--offline` e exporta o workspace atual. | A parte nova fica em outro workspace, com seu próprio `Cargo.lock`. |

## Opções para a posse dos objetos

| Opção | Vantagem | Custo |
| --- | --- | --- |
| **A. Cada objeto guarda uma referência contada ao dispositivo** (recomendada) | O dispositivo não pode sair antes dos filhos. Fácil de guardar em estruturas. | Um contador ao criar e ao destruir. |
| B. Tempo de vida do Rust (`Buffer<'device>`) | Custo zero e erro na compilação. | Dispositivo e recursos não cabem na mesma estrutura, o que atrapalha qualquer aplicativo real. |
| C. Gerenciador central com identificadores | Bom para milhares de objetos. | Uso de identificador inválido só aparece na execução. Complexo para o primeiro teste. |

A opção A vale para os objetos. O tempo de vida do Rust continua em uso onde é
simples: imagens emprestadas da swapchain e leitura de memória.

## Estrutura

```text
src/main.cpp (cerca de 60 linhas, sem chamadas Vulkan)
  abre o log, oculta a tela inicial, fornece relógio e memória
  entrega vkGetInstanceProcAddr
        |
        v
rust/vulkan/present      o teste: cena, contador, relatório
        |
        v
rust/vulkan/ps5-vulkan   posse, erros, quadro em andamento
        |
        v
ash  ->  RADV ou ps5vk
```

| Caminho | Conteúdo |
| --- | --- |
| `rust/vulkan/Cargo.toml` | Workspace próprio, `ash` fixada em `=0.38.0`, `panic = "abort"`. |
| `rust/vulkan/ps5-vulkan/` | `no_std` com `alloc`. |
| `rust/vulkan/present/` | `staticlib` que exporta `ps5vk_rust_app`. |
| `rust/samples/present-rust/main.cpp` | Entrada do título. |
| `tools/rust-radv.sh` | Modos `radv-present-rust`, `ps5vk-present-rust` e, na etapa 2, `*-stress-rust`. |

Os modos usam os títulos já instalados, PPSA99042 e PPSA99044, como já fazem
os testes de carga. O log ganha a linha `engine=rust`.

## Regras de memória

**1. Quem criou libera, na ordem certa.** `Instance`, `Device`, `Surface`,
`Swapchain`, `Buffer`, `Pipeline` e os demais liberam o próprio objeto em
`Drop`. Cada filho mantém o pai vivo. Não há função pública para destruir.

**2. Imagem da TV é emprestada.** `Swapchain::image` devolve
`SwapchainImage<'_>`, sem `Drop`. Usá-la depois da swapchain não compila.

**3. Enviar entrega os recursos.** O quadro muda de tipo em cada etapa:

```text
Frame --begin--> Recording --submit--> Pending --wait--> Frame
```

- `Recording` guarda uma referência a tudo o que os comandos usam. Se o
  programa soltar um pipeline no meio do caminho, ele continua vivo.
- `Pending` não permite gravar, reutilizar nem ler a memória do quadro.
- `wait` com sucesso devolve o quadro. Se o prazo acabar, devolve o mesmo
  `Pending`, e o programa decide se espera de novo.

**4. Na dúvida, não liberar.** Se um `Pending` for descartado sem espera, `Drop`
consulta a fence uma vez, sem bloquear. Se a GPU terminou, libera. Se não, ou se
o dispositivo foi perdido, retém os recursos até o fim do processo, marca o
dispositivo e registra no log. É a regra que o código C++ já segue com o
retorno 2.

**5. Ler só depois da GPU.** A memória mapeada só é acessível por um `Frame` que
não está em andamento.

**O que a camada não garante.** Ela cuida da vida dos objetos. Layout de imagem,
barreiras e parâmetros de desenho continuam sendo responsabilidade de quem
chama, por isso essas gravações são `unsafe`, com a condição escrita em cada
uma. As camadas de validação do Vulkan cobrem essa parte no PC.

A memória comum do Rust usa `posix_memalign` e `free` do próprio título, o mesmo
caminho dos drivers. O quadro reutiliza as listas, sem alocação no Rust por
quadro depois do aquecimento. Na `ash`, falta de memória comum em uma
enumeração encerra o processo; o log mostra a última etapa.

## Erros

`Error` distingue função ausente (com o nome), extensão ausente, nenhum modo de
vídeo compatível, `VkResult` com o nome da chamada, prazo esgotado e verificação
de pixels. Códigos desconhecidos são preservados. Pânico não atravessa a
fronteira C: o perfil usa `abort`.

## O teste

- **Etapa 1.** 600 quadros, troca da swapchain no 300, três pixels conferidos
  por quadro, contador de FPS e conferência do painel em quadro extra. Mesmos
  shaders, resolução, FIFO e linhas de log. Os validadores atuais aceitam o
  relatório.
- **Etapa 2.** As cinco rodadas de carga. O teste comum fica preso em 60 FPS e
  não mede custo; as rodadas trazem o tempo de gravação e de GPU por quadro.

## Provas exigidas

| Onde | Prova |
| --- | --- |
| Testes Rust | Driver simulado que conta objetos vivos. Para cada chamada que pode falhar, uma execução com a falha nela: nada vaza, nada é liberado duas vezes, e a ordem é respeitada. |
| Testes Rust | Prazo esgotado e dispositivo perdido: o que está pendente é retido, e nenhuma destruição acontece. |
| Compilação | Exemplos que não podem compilar: imagem depois da swapchain e leitura de quadro pendente. |
| Artefato | O objeto de `main.cpp` não referencia nenhuma função Vulkan além do ponto de entrada. |
| PC | Lavapipe com camadas de validação e nenhuma mensagem. Dez rodadas de regressão. |
| PS5 | Os dois drivers, com todos os quadros, pixels e painéis conferidos e encerramento limpo. |
| Comparação | C++ e Rust na mesma sessão, duas vezes cada, em ordem alternada. |

**Critério de velocidade.** Na rodada combinada fixa, a mediana de GPU deve ficar
a até 1% da versão C++, e a de gravação, a até 10 µs. Fora disso, a causa é
investigada antes do merge. O tempo de GPU da rodada C++ repetida mostra a
variação normal do console.

## Como ficou

- **Crates.** `present` é uma biblioteca comum, para que os testes rodem no PC.
  A `staticlib` com alocador e ponto de entrada C fica em
  `rust/vulkan/title`. O driver simulado fica em `rust/vulkan/mock-driver`.
- **Etapas do quadro.** São cinco tipos, contando `Frame`, e não três. `Acquired`
  e `Recorded` separam a espera pela imagem e o envio, para medir as mesmas
  fases do teste C++.

  ```text
  Frame -acquire-> Acquired -begin-> Recording -finish-> Recorded -submit-> Pending -wait-> Frame
  ```

- **Retenção.** Vale para a instância inteira. Também ocorre quando um quadro
  com imagem adquirida é descartado sem envio, porque o driver ainda vai
  sinalizar o semáforo.
- **`rust_eh_personality`.** A `alloc` pré-compilada cita essa função. O título a
  define, e ela nunca é chamada, porque um pânico encerra o processo.
- **Troca da swapchain.** A versão Rust mantém o buffer de leitura e a
  sincronização do quadro. A C++ recria tudo. Os tempos de `gfx-replace` das
  duas não são comparáveis.

Para verificar e compilar só essa parte:

```bash
bash tools/rust-vulkan.sh host /tmp/vulkan-host
bash tools/rust-vulkan.sh release /tmp/vulkan-release
```

## Ordem de trabalho

1. Workspace, alocador, instância e dispositivo, com o driver simulado.
2. Quadro em andamento, buffers e regras de retenção.
3. Superfície, swapchain e pipeline. Teste completo em lavapipe.
4. Contador de FPS e relatório. Título nos dois drivers no PS5.
5. Rodadas de carga e comparação com C++.

Se a execução no PS5 falhar no passo 4 por causa da `ash`, a alternativa é
declarar só as funções usadas em `ps5-vulkan-sys`, mantendo a mesma camada.
