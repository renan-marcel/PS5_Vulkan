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
