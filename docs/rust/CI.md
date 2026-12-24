# Validação do PR A

O [workflow Rust](../../.github/workflows/rust-ci.yml) executa em PRs e pushes
que afetam o workspace, os scripts, a imagem ou workflows Rust. Também aceita
execução manual. Usa permissões de leitura, cancela execuções anteriores do
mesmo PR e separa o cache por alvo, variante, toolchain e lockfile.

| Job | Evidência | Limite |
| --- | --- | --- |
| host-checks | fmt, Clippy, testes unitários, ligação C, callback e três falhas injetadas | ABI Linux |
| cross-build | build locked, cabeçalhos ELF FreeBSD x86-64, exports e filtro de símbolos de host | Inspeção estática sem ligação ao título |
| vulkan-layer | fmt, Clippy, testes com driver simulado e exemplos que não podem compilar, build e símbolos do alvo | Sem lavapipe nem ligação ao título |
| docs | cargo doc do workspace sem dependências | Não executa exemplos |
| native-unaffected | tenta make e make test sem Cargo nem rustc no PATH | Depende do SDK C e do cabeçalho PSBC instalado |

Cada job registra o início no summary. Dependências ausentes devem ser
investigadas no summary e nos logs. O job nativo busca o pin C do fork usado
localmente. Em um clone sem o cabeçalho PSBC, registra o bloqueio e ainda
executa os comandos para preservar os diagnósticos. A execução local mostrou
também uma falha de ligação no app padrão. Veja [progresso](RUST_PROGRESS.md).

Os jobs Rust de host e alvo não consomem SDK ou Mesa no GitHub.
Os pins desses componentes no manifesto do CI são referências.
Os uploads usam `vulkan-rust-<sha>-native-<variante>` com SHA256SUMS.
Nenhum job instala um título ou valida hardware.

## Reprodução

Execute o [invólucro](../../tools/rust-test.ps1) para host e alvo. Para
documentação, após construir a imagem, execute na raiz em PowerShell

```powershell
docker run --rm -v "${PWD}:/work/PS5_Vulkan:ro" -v "${PWD}/../output:/output" ps5vk-rust:1.91.1 bash -ec 'cd rust && export CARGO_TARGET_DIR=/output/vulkan-rust/cargo-target/$(git -c safe.directory=/work/PS5_Vulkan rev-parse --short=7 HEAD)/host && cargo doc --workspace --locked --no-deps'
```

Para o job nativo use um contêiner Linux com os pré-requisitos do
[guia nativo](../NATIVE_TOOLING.md), os mesmos mounts e histórico Git.
Execute em Bash em uma cópia Linux nova. Ajuste a versão de LLVM à imagem.

```bash
export PATH=/usr/lib/llvm-19/bin:/usr/bin:/bin
export PS5_PAYLOAD_SDK_FORK=/work/PS5_PayloadSDK
export PS5_MESA_FORK=/work/PS5_Mesa
git -c safe.directory=/work/PS5_Vulkan clone --no-local /work/PS5_Vulkan /tmp/native-check
cd /tmp/native-check
if command -v cargo || command -v rustc; then exit 1; fi
make doctor && make deps || exit 1
status=0
make || status=1
make test || status=1
exit "$status"
```

Para validar a sintaxe use `actionlint .github/workflows/rust-ci.yml`.
O workflow nativo original continua independente. Integração e publicação
ficam para etapas posteriores.
