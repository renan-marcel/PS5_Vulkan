# PS5 Vulkan Rust Fill

PPSA99030, código 7bde880. A interface continua em CPU. O objetivo é
verificar uma transferência via RADV. Este ensaio não avalia conformidade
Vulkan nem substitui os controles até PPSA99029.

## Reprodução

Na raiz do repositório com Docker Desktop Linux x86-64 e o arquivo RADV
debug de Mesa 1ba9874f, use PowerShell.

```powershell
./tools/rust-radv.ps1 -RustFill -RadvArtifacts ../output/vulkan-rust/7ee1ab0/radv/debug/20261222-042707/artifacts
```

O script usa o HEAD local e valida o arquivo contra PROVENANCE.txt.
Confira o título e SHA256SUMS antes de instalar. Na releitura por FTP,
use o modo binário com transferência SELF desativada em cada conexão.
O modo SELF ativo devolveu um ELF diferente do FSELF enviado.

## Contrato e critérios

Depois das [consultas](RUST_VULKAN_QUERY.md), o C++ empresta dispositivo e
fila e resolve as funções via vkGetDeviceProcAddr. Rust no_std controla
as chamadas síncronas por FillStep. O adaptador C++ mantém os handles e
monta as estruturas Vulkan. Cada operação registra argumentos e retorno
em vulkan-init.txt. A staticlib usa panic abort e o adaptador usa noexcept.

- VKR-031–035. Dois buffers de 4096 e 4100 bytes, alocações separadas,
  alinhamento válido, associação no offset zero e seleção de tipo por
  interseção das máscaras. O host testa tamanho mínimo e limites.
- VKR-036–040. Memória visível e coerente obrigatória. vkCmdFillBuffer
  escreve 0xa55ac33c, uma barreira ordena a leitura de transferência e
  vkCmdCopyBuffer copia 4096 bytes para o offset 4. Uma segunda barreira
  torna as escritas visíveis ao host. Não há caminho não coerente.
- VKR-041–045. Uma submissão, fence com prazo de cinco segundos e
  mapeamento após sucesso. Qualquer erro de espera retém os recursos,
  inclusive dispositivo e instância, até o fim do processo. A primeira
  divergência informa build, posição em bytes, esperado e observado.
  O aceite exige 1024 palavras iguais, limpeza e result=OK.

Os grupos seguem o plano de migração. Os testes simulados cobrem 20
falhas, erro de limpeza, callback e contexto nulos, máscara vazia e
divergência na última palavra. O controle dos dados é o padrão constante.
Não há segunda transferência independente em C++.

## Evidências de 2026-12-22

Dentro de C:/Dev/output/vulkan-rust/7bde880, veja native/host/20261222-062208,
native/release/20261222-062210 e radv/debug/20261222-062208.
Host aprovado nos cenários acima, consultas, inicialização e monitor.
Alvo com 301 objetos FreeBSD x86-64 e zero erros estáticos no FSELF.
SHA-256 de eboot.bin
`45d15cc8ac0eab5196aeb5bb52f2cdefe722b689259072c59e82ff39e02e6e0d`.

PS5 OK, PPSA99030, PID 158. Os 571 arquivos coincidiram na releitura
por FTP após reconexão. O RADV usou a família 0. Os requisitos foram
4096 e 4112 bytes com alinhamento 16, máscara 0x7ad e tipo escolhido 2.
Submissão e espera retornaram VK_SUCCESS. O Rust validou 4096 bytes
a partir do offset 4. O log confirma a liberação dos recursos, a destruição
do dispositivo e da instância e a chegada ao laço após o primeiro flip.
O usuário confirmou a interface. Veja reports/vulkan-init.txt,
reports/ps5debug.json, reports/rust-radv.txt e reports/ftp.sha256.

Os três grupos VKR passaram neste cenário coerente. Timeout e limites
inválidos foram simulados no host. Antes de avançar para imagens, repetir
com tamanho mínimo no console e confrontar com uma transferência C++
independente.

## VKR-091–105 — transferência coerente em 2026-12-22

O mesmo executável Linux de `7d23e36` rodou com o loader Vulkan e um
manifesto por execução em `VK_DRIVER_FILES`. O controle RADV vem do
relatório do PPSA99030 de `7bde880` citado acima.

| Driver | Ambiente | Requisitos em bytes (origem/destino) | Alinhamento | Máscara | Bytes validados |
| --- | --- | --- | --- | --- | --- |
| RADV | PS5 | 4096/4112 | 16 | 0x7ad | 4096 |
| ps5vk | Linux Docker | 4096/4352 | 256 | 0x3 | 4096 |
| lavapipe | Linux Docker | 4096/4100 | 64 | 0x1 | 4096 |

As 38 linhas de `begin FILL` até `result=OK` coincidiram nos três logs.
O preenchimento usou 2774188860, a cópia começou no offset 4 do destino
e a espera pela fence retornou VK_SUCCESS antes do mapeamento. A limpeza
terminou nos três casos. O ps5vk executa o preenchimento na CPU durante
a submissão. O teste confirma os dados observáveis após a espera.
A cobertura de extensões segue aberta.

SHA-256 do executável comum
`6928fced1456d04df38a5f94d7a5745411bbe84dce82e5e193f89e0b08b65276`.
SHA-256 do ICD ps5vk do host
`7a8fb1b8dcd0eb6f96a456d6572f42e3822cbc0f80e32d6f8a0e490b32f44ae9`.

### PPSA99036 e comparação ampliada no host

No ambiente Docker do teste Rust, monte a árvore Linux já compilada pelo
`tools/build-driver.sh` em `/driver` para leitura e execute
`bash tools/rust-radv.sh /driver ps5vk-fill`. O título usa
`vkGetInstanceProcAddr` e liga o driver estático, o runtime e o compilador.
O diretório de saída inclui `reports/driver.sha256` e `reports/exports.txt`.

Build `842dd92`, SDK `b83202b`, driver da árvore `7d23e36`.
Inspeção FSELF com zero erros. SHA-256 do eboot.bin local
`1e96a5ada385a5593165970141e48bd69356061093cd39424fd9bb69eb3d17a9`.
Na leitura FTP, 569 de 571 arquivos coincidiram integralmente. O servidor
devolveu ELF para eboot.bin e sce_module/libc.prx. Os cinco segmentos
PT_LOAD de cada ELF coincidiram com a extração local. Fora desses segmentos
diferiram 213 e 13 bytes, respectivamente.

Em Linux, o modo COMPARE_FILL passou em ps5vk e lavapipe com 4 e 4096
bytes em transferências independentes C++ e Rust. A fila e o executável
de host do [runner 256](RUST_VULKAN_RUNNER_256.md) de `110e67e` tiveram
o seguinte resultado com o ICD ps5vk.

| Casos | Resultado no host ps5vk |
| --- | --- |
| 1–64, buffers de 4 a 1048576 bytes | 64 PASS |
| 65–192, clear, triangle, indexed e texture | 128 FAIL. CmdBeginRendering recusou os registros de contexto sem o alvo de cor, resultado -13. |
| 193–256, compute | 64 FAIL. A primeira palavra manteve o valor inicial 0xa5a5a5a5. |

O resultado global foi FAIL, sem casos pulados. O simulador
`host/ps5/ps5_host.cpp` registra submissões sem executar os comandos na
GPU. Esses resultados abrangem somente o host.

### PPSA99036 no PS5 — 2026-12-22

O relatório `vulkan-init.txt` do build `842dd92` identificou PS5 AGC GPU
(ps5vk), API 1.1.0. C++ e Rust concordaram sobre as propriedades e a única
família de filas. Os buffers exigiram 4096 e 4352 bytes, alinhamento 256
e máscara 0x3. A submissão e a espera pela fence retornaram VK_SUCCESS.
Rust verificou 4096 bytes no offset 4. A limpeza terminou com `result=OK`.

As 38 linhas de `begin FILL` até `result=OK` coincidiram com RADV no PS5
e com ps5vk e lavapipe no host. O relatório `rust-probe.txt` confirmou
41 → 42 → 43 com uma chamada de retorno. Ambos foram lidos via FTP.
A janela de 120 segundos do klog terminou sem registrar a execução.
SHA-256 de `vulkan-init.txt`
`74b808b02c54e644155ad3578658b97b122789517259a9350b6011f51a611e1d`.
