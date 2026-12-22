# PS5 Vulkan Rust Init (PPSA99028)

A variante conserva o controle [PPSA99027](RUST_RADV_LINK.md) e usa uma
cópia de build separada. A sonda Rust continua verificando 41 → 42 → 43.
A inicialização Vulkan ocorre em C++ antes dos diagnósticos nativos.

## Reprodução

Use a pasta de artefatos do controle RADV debug que contém a biblioteca e
PROVENANCE.txt, com Docker Desktop Linux e os clones irmãos disponíveis.

```powershell
./tools/rust-radv.ps1 -InitializeVulkan -RadvArtifacts ../output/vulkan-rust/7ee1ab0/radv/debug/20261222-042707/artifacts
```

Sem o parâmetro -InitializeVulkan a receita continua gerando o PPSA99027.
O build extrai os headers pelo SHA de Mesa, testa a lógica com funções simuladas
e verifica a ausência de chamadas Vulkan nos objetos do controle. Em seguida
aplica o [patch da variante](../../rust/bridge/radv-init.patch) na cópia
temporária, recompila main.cpp e verifica a referência ao ICD. A ligação usa
a mesma biblioteca RADV debug e o mesmo SDK C da etapa anterior.
Somente artifacts/PPSA99028 é destinado ao console.

## O que observar

A [sonda C++](../../rust/bridge/radv-init.hpp) cria uma instância, seleciona
a primeira GPU, lê suas propriedades e consulta as famílias de filas.
Solicita uma fila gráfica, cria o dispositivo, obtém a fila e verifica se o
handle é válido. Em seguida destrói o dispositivo e a instância. A tela
mostra um resumo da execução concluída com desenho por CPU. Não há comandos
submetidos à fila, swapchain Vulkan ou chamadas Vulkan por Rust.

No FTP, consulte /data/homebrew/PPSA99028 após abrir o título.

- rust-probe.txt registra a chamada Rust e o callback C++.
- vulkan-init.txt registra o início e o fim das chamadas, os códigos VkResult
  quando aplicáveis, a GPU, a versão da API, a família e a validade da fila.
- rust-radv.txt acompanha o retorno da sonda, os diagnósticos, HTTP e
  a chegada ao laço da interface após a primeira apresentação.

Os arquivos são reiniciados na próxima abertura. Um registro begin sem end
delimita a última etapa observada. Confira o processo e o log do sistema
antes de concluir a causa de uma interrupção. O resultado da sonda não
constitui certificação de conformidade Vulkan.
