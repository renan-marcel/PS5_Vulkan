# Monitor dos testes RADV

O monitor acompanha o controle PPSA99014 e as variantes PPSA99024 e PPSA99025 em paralelo.
Ele só lê dados do console. Os executáveis permanecem inalterados.

## Uso

Na raiz do projeto, defina PS5_HOST no ambiente ou no arquivo local .env.
O FTP usa porta 2121 e o klog usa 3232. FTP_PORT, KLOG_PORT, PS5_FTP_USER
e PS5_FTP_PASSWORD permitem alterar os padrões. Use uma rede local confiável.

Com a imagem ps5vk-rust:1.91.1 criada por tools/rust-test.ps1, execute
`./tools/radv-monitor.ps1 -Seconds 1800`. Também é possível rodar diretamente
`python -B tools/radv_monitor.py --seconds 1800` com Python 3 e Git.
Use zero para manter a captura até interrompê-la com Ctrl+C ou criar um
arquivo STOP na pasta da execução. Cada execução usa um diretório novo
em output/vulkan-rust/<commit do monitor>/radv/host/<data e hora UTC>.

Aguarde a mensagem `[klog] live` e as primeiras cópias FTP. Abra somente um
título por vez. Após o fechamento ou a mensagem de erro, espere alguns segundos.
O monitor continua ativo após o resumo do teste e tenta reconectar se necessário.

## Leitura da evidência

- logs/events.log reúne eventos selecionados com hora UTC de recebimento.
- logs/klog.log recebe as linhas do console quando chegam. O arquivo é criado
  na primeira linha. Pode incluir dados de outros processos. Revise antes de compartilhar.
- logs/PPSA*.txt preservam versões do radv-smoke.txt. A primeira cópia por título
  é a referência inicial. A consulta ocorre a cada segundo e detecta mudança
  de conteúdo ou de horário FTP. Uma cópia pode estar incompleta. Execuções
  muito próximas com conteúdo e horário idênticos podem ficar indistinguíveis.
- SHA256SUMS permite verificar as cópias com sha256sum -c SHA256SUMS.
- reports/summary.json reúne o último relatório de cada título, os estados das
  conexões e contadores de linhas ao vivo. As primeiras linhas após conexão ou
  reconexão são marcadas como backlog até 750 ms de silêncio ou cinco segundos.
  Essa separação é aproximada.

Um resumo com zero falhas só comprova as verificações Vulkan. Um sinal no
klog pode vir de outro processo. Confira título, PID e ordem das mensagens
antes de atribuir uma falha. O monitor não presume que a ausência de mensagens
indica encerramento normal. O arquivo do console pode ter relógio diferente
do host. O SHA da pasta identifica o monitor, não o binário instalado.

Para validar o analisador em Bash no contêiner, execute
`python3 -B tests/test_radv_monitor.py` na raiz do projeto.

## PS5 Vulkan RADV Trace (PPSA99025)

Em uma cópia Linux descartável, aplique primeiro `git apply radv/display-modes/variant.patch`
e depois `git apply radv/trace/variant.patch`. Use o mesmo RADV_ARCHIVE verificado do
controle, execute `bash tools/build-radv-title.sh` e inspecione dist/PPSA99025/eboot.bin.
O controle e a variante Modes continuam nos diretórios próprios.

A variante Trace fecha /app0/radv-steps.txt a cada registro e reinicia o arquivo
na primeira marca da execução. Cada linha contém sequência, relógio monotônico
em microssegundos, fase, operação e valor. Subtraia os tempos para medir intervalos.
Os valores de operações Vulkan com retorno são VkResult. Para operações sem
retorno, end com zero significa que a função voltou. O resultado dos testes
continua em radv-smoke.txt. O custo de escrita afeta medições de desempenho.

O primeiro evento ocorre depois da inicialização do CRT. A última parte registra
o fechamento do relatório, o retorno de main, catchReturnFromMain, o registro
do callback e a chamada de exit. Se aparecer entered atexit_callback, a execução
chegou ao callback. Nenhuma dessas marcas confirma por si só um encerramento normal.
A ausência de uma marca também pode resultar de falha de escrita ou coleta.

O monitor guarda as cópias PPSA99025-steps-*.txt, separa steps de titles no
summary.json e inclui as linhas completas em events.log. A hora UTC do monitor
é a de recebimento do lote. O relógio monotônico na linha indica a ordem no console.
