# PS5 Vulkan Rust RADV Link (PPSA99027)

Este título testa se a aplicação C++ com a sonda Rust consegue iniciar
com RADV debug ligado. Preserva o desenho por CPU, a primeira apresentação
e o laço de serviço da [variante PPSA99026](CPP_RUST_PROBE.md).
O código da aplicação não chama Vulkan. Nenhum teste desta etapa demonstra
criação de instância, dispositivo ou execução de comandos por RADV.

## Build isolado

Com Docker Desktop Linux, execute na raiz da revisão com as alterações
commitadas. O argumento aponta para a pasta com libvulkan_radeon.ps5.a
e PROVENANCE.txt da compilação debug de controle.

```powershell
./tools/rust-radv.ps1 -RadvArtifacts ../output/vulkan-rust/7ee1ab0/radv/debug/20261222-042707/artifacts
```

O [script](../../tools/rust-radv.sh) valida as revisões locais, asserções e
o SHA-256 da biblioteca. Roda a suíte de host e o build Rust FreeBSD release.
Extrai HEAD em um diretório temporário e aplica os dois patches de título
apenas nessa cópia. O Makefile compila a aplicação com o mesmo CRT e a
biblioteca de plataforma do controle. Essa primeira ligação serve de controle
negativo e não é publicada.

A segunda ligação usa os stubs AGC da receita RADV e tools/radv-link.sh.
Esse caminho incorpora o arquivo inteiro para preservar referências fracas
e inclui os wrappers de alocação, threads e arquivos do SDK. Essas diferenças
também podem afetar o comportamento do processo antes de qualquer chamada
Vulkan. O script exige símbolos de código Rust, callback C++, ICD, criação
de instância e dispositivo e desenho no ELF antes da conversão e inspeção.

## Evidência

A saída do título fica em output/vulkan-rust/<sha>/radv/debug/<UTC>.
Compare logs/before.nm, logs/application.nm e logs/after.nm. O mapa está em
logs/link.map. reports/exports.txt lista símbolos definidos, inclusive locais.
O pacote para transferência é somente artifacts/PPSA99027.

Após abrir o título, leia por FTP os arquivos da pasta /data/homebrew/PPSA99027.
O arquivo rust-probe.txt contém o resultado 41 → 42 → 43. O arquivo
rust-radv.txt registra a entrada em main, o resultado Rust, o início e o
retorno dos diagnósticos, o estado HTTP, a entrada no renderer e o primeiro
ciclo de serviço após o flip inicial. Cada etapa fecha o arquivo.
O último registro indica que o código atingiu o laço. Confirme visualmente
a interface no console. Os horários e o PID devem corresponder à execução.
Os arquivos são reiniciados na próxima abertura.
