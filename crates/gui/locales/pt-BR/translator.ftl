# RPGT interface strings — pt-BR: translator, own models, settings.
# Key naming: page-area-thing.

# Shared translator / settings actions and status
translator-common-cancel = Cancelar
translator-common-use = Usar
translator-common-in-use = ✓ em uso
translator-common-test = Testar
translator-common-remove = Remover
translator-common-file-error = Erro de arquivo
translator-common-remove-failed = Não foi possível remover o modelo: { $error }

# File sizes (decimal MB/GB used in Translator)
translator-size-mb = { $value } MB
translator-size-gb = { $value } GB

# Pair ratings
translator-rating-good = Boa
translator-rating-ok = Razoável
translator-rating-poor = Fraca
translator-rating-other-pair = Outro par
translator-rating-unrated = Sem nota
translator-rating-synthetic-detail = Sintética { $detail }
translator-rating-human-detail = Referência humana { $detail }

# Language pair picker and restrictions
translator-pair-label = Par de idiomas
translator-pair-choose-source = Escolha primeiro um idioma de origem.
translator-pair-only = Traduz só { $pairs }
translator-pair-refusal-generic = Este modelo não traduz { $source } → { $target }. Escolha outro modelo na página Tradutor.
translator-pair-refusal-only = Este modelo traduz só { $pairs }, não { $source } → { $target }. Escolha outro modelo na página Tradutor.
translator-pair-test-closed = A visualização do teste do par foi fechada

# Translation hardware (shared by Translator and Settings)
translator-hardware-device = Dispositivo de tradução
translator-hardware-automatic-recommended = Automático (recomendado)
translator-hardware-cpu-only = Só CPU
translator-hardware-translating-on = Traduzindo em { $device }
translator-hardware-selected-device = Dispositivo escolhido · { $device }
translator-hardware-detecting = Detectando o hardware deste PC…
translator-hardware-gpu-unavailable = A GPU escolhida não está disponível. Usando Automático.
translator-hardware-no-model-fits = Nenhum modelo do catálogo cabe em { $gpu }. Modelos que cabem na memória do sistema usarão a CPU.

# Translator page heading, tabs, and in-use strip
translator-heading = Tradutor
translator-source-self-host = Auto-hospedado
translator-source-local = Local
translator-source-external = Externo
translator-tab-self-host = Auto-hospedado   { $catalogue }
translator-tab-self-host-own = Auto-hospedado   { $catalogue } + { $own }
translator-tab-local = Local   { $count }
translator-tab-external = Externo   { $count }
translator-location-this-pc = Este PC
translator-summary-place = { $name } · { $source } · { $place }
translator-summary-speed = { $name } · { $speed } linhas/min na última vez
translator-summary-place-speed = { $name } · { $source } · { $place } · { $speed } linhas/min na última vez
translator-in-use-label = EM USO
translator-in-use-choose-first = Escolha primeiro um tradutor.
translator-in-use-last-speed = { $speed } linhas/min na última vez
translator-status-setup = Configure um tradutor
translator-status-cant-run = Não roda neste PC
translator-status-download-needed = Download necessário
translator-status-ready = Pronto
translator-status-selected = Selecionado
translator-status-downloading = baixando

# Translator table column headers
translator-col-model = MODELO
translator-col-rating = AVALIAÇÃO
translator-col-size = TAMANHO
translator-col-speed = VELOCIDADE
translator-col-quality = QUALIDADE
translator-col-service = SERVIÇO
translator-col-thinking = RACIOCÍNIO
translator-col-pair-test = TESTE DO PAR
translator-col-connection = CONEXÃO
translator-col-address = ENDEREÇO
translator-col-privacy = PRIVACIDADE

# Self Host catalogue badges, speed, quality, downloads, and fit
translator-badge-fastest-cpu = mais rápido na CPU
translator-badge-best-pair = melhor para este par
translator-speed-measured = { $speed }/min
translator-speed-estimated = ~{ $speed }/min
translator-speed-low-vram = Pouca memória livre na GPU. Feche apps que usam muito a GPU. O modelo pode ficar lento ou não iniciar.
translator-speed-no-benchmark = Não há teste de velocidade para este modelo
translator-quality-tooltip = Nota de qualidade combinada do teste de avaliação independente
translator-fit-wont-fit-try-gpu = { $reason } Escolha Automático ou uma GPU em Dispositivo de tradução.
translator-fit-wont-fit-smaller = { $reason } Escolha um modelo menor.
translator-download-stage = Baixando o modelo
translator-download-heading = Baixando { $model }
translator-download-progress = { $done } de { $total }
translator-model-download = Baixar
translator-model-resume = Retomar
translator-model-choose = Escolha um modelo
translator-error-read-speeds = Não foi possível ler as velocidades dos modelos neste PC: { $error }
translator-error-save-thinking = Não foi possível salvar o Raciocínio. { $error }

# Local AI services tab
translator-local-check-again = { $icon } Verificar de novo
translator-local-checking-reason = Aguarde a verificação dos serviços locais terminar.
translator-local-checking = Verificando serviços neste PC…
translator-local-running = rodando
translator-local-not-running = parado
translator-local-no-models = Nenhum modelo listado
translator-local-start-service = Inicie { $service } para ver os modelos dele
translator-local-load-model-reason = Carregue um modelo neste serviço e verifique de novo.
translator-local-use-menu = Usar ▾
translator-local-test-menu = Testar ▾

# External connections tab and form
translator-external-add-button = ＋ Adicionar conexão
translator-external-scan-button = Procurar na rede
translator-external-scan-busy = Aguarde a busca terminar ou pressione Cancelar.
translator-external-empty = Nenhuma conexão salva
translator-external-online = online
translator-external-copy-address = Copiar endereço
translator-external-edit-connection = Editar conexão
translator-external-add-connection = Adicionar conexão
translator-external-no-address-reason = Adicione uma conexão com o endereço de um servidor.
translator-external-test-no-model = Defina primeiro um modelo para esta conexão.
translator-external-test-no-address = Defina primeiro o endereço do servidor.
translator-external-test-tooltip = Traduz frases sintéticas do par escolhido
translator-external-form-subtitle = Qualquer servidor compatível com OpenAI
translator-external-field-name = Nome
translator-external-field-name-hint = ex.: Meu servidor
translator-external-field-address = Endereço
translator-external-field-address-hint = https://api.example.com ou http://192.168.1.50:8080
translator-external-field-api-key = Chave de API
translator-external-field-optional = opcional
translator-external-field-model = Modelo
translator-external-field-price = USD por milhão de tokens
translator-external-form-no-address = Digite primeiro o endereço do servidor.
translator-external-form-no-name = Digite um nome para a conexão.
translator-external-form-listing-busy = Aguarde a listagem de modelos atual.
translator-external-form-listing = Listando modelos…
translator-external-form-list-models = Listar modelos
translator-external-form-save = Testar e salvar
translator-external-error-price = Digite um preço válido por milhão de tokens, sem valores negativos.

# Network scan card
translator-scan-scanning = Procurando na sua rede…
translator-scan-cancelling = Cancelando a busca na rede…
translator-scan-stopping-reason = A busca está parando. Inicie outra busca para cancelá-la.
translator-scan-progress = { $done } de { $total } endereços e portas
translator-scan-results-heading = Serviços encontrados na sua rede
translator-scan-results-empty = Nenhum serviço de IA respondeu.

# Privacy badges
translator-privacy-network = sua rede
translator-privacy-internet = internet

# Thinking levels
translator-thinking-off = Desativado
translator-thinking-on = Ativado
translator-thinking-minimal = Mínimo
translator-thinking-low = Baixo
translator-thinking-medium = Médio
translator-thinking-high = Alto
translator-thinking-xhigh = Muito alto
translator-thinking-max = Máximo

# Licence overlay and notice
translator-licence-heading = Contrato de licença
translator-licence-accept = Aceitar e baixar
translator-licence-label = Licença: { $id }
translator-licence-label-terms = Licença: { $id } · { $terms }
translator-licence-terms-link = Termos da licença

# Own models (Self Host → Your models)
translator-own-heading = Seus modelos
translator-own-add-button = ＋ Adicionar arquivo GGUF
translator-own-add-hint = Caminho para um arquivo .gguf, ex.: ~/Models/my-model.Q4_K_M.gguf
translator-own-add-empty-reason = Digite primeiro o caminho para um arquivo .gguf.
translator-own-busy-checking = Aguarde a verificação atual terminar.
translator-own-busy-dialog = Conclua ou feche primeiro a janela de arquivo aberta.
translator-own-busy-operation = Aguarde a operação atual terminar.
translator-own-test-generic = Testar em um par de idiomas
translator-own-test-pair = Testar em { $pair }
translator-own-test-no-pair = Escolha primeiro um par de idiomas acima.
translator-own-test-wont-fit = Este PC não consegue rodar este modelo.
translator-own-details-button = Detalhes
translator-own-remove-button = Remover da lista
translator-own-remove-tooltip = O arquivo continua no disco.
translator-own-file-missing = arquivo ausente ou alterado
translator-own-file-missing-tooltip = O arquivo foi movido, excluído ou alterado depois de adicionado. Adicione-o de novo.
translator-own-pair-stats = { $rating } · { $speed }/min
translator-own-step-reading = Lendo os metadados GGUF…
translator-own-step-hashing = Calculando SHA-256 · { $done } de { $total }
translator-own-step-loading = Carregando em { $device }… até 90 segundos
translator-own-step-loading-cpu = A GPU não conseguiu carregá-lo. Tentando a CPU…
translator-own-recognition-tested = testado pelo RPGT
translator-own-recognition-based-on = baseado em { $model }, este arquivo não foi testado
translator-own-recognition-untested = não testado pelo RPGT
translator-own-recognition-tested-detail = Este arquivo é idêntico a { $model } do catálogo. O RPGT usa as configurações testadas, o perfil de prompt e as notas dele.
translator-own-recognition-based-on-detail = Reconhecido como outro arquivo de { $model } (outra quantização ou outro upload). O RPGT usa as configurações testadas desse modelo e calcula a memória a partir deste arquivo, mas este arquivo exato não foi medido. Teste-o no seu par de idiomas antes de confiar nele.
translator-own-recognition-untested-detail = O RPGT não mediu este modelo. Ele usa um perfil de prompt genérico (respostas em JSON, só glossário, raciocínio desativado). Teste-o no seu par de idiomas antes de confiar nele.
translator-own-detail-file = Arquivo
translator-own-detail-architecture = Arquitetura
translator-own-detail-architecture-value = { $arch } · { $params } bilhões de parâmetros · { $size }
translator-own-detail-tokenizer = Tokenizador
translator-own-detail-tokenizer-missing = não descrito no arquivo
translator-own-detail-tokenizer-value =
    { $count ->
        [one] { $model } · { $tokens } token
       *[other] { $model } · { $tokens } tokens
    }
translator-own-detail-chat-template = Template de chat
translator-own-detail-template-file-template = do arquivo · chave de raciocínio: enable_thinking (o RPGT desativa o raciocínio)
translator-own-detail-template-file-tags = do arquivo · chave de raciocínio: tags de raciocínio (o RPGT define orçamento zero)
translator-own-detail-template-file-none = do arquivo · chave de raciocínio: nenhuma encontrada
translator-own-detail-template-none-template = nenhum no arquivo · chave de raciocínio: enable_thinking (o RPGT desativa o raciocínio)
translator-own-detail-template-none-tags = nenhum no arquivo · chave de raciocínio: tags de raciocínio (o RPGT define orçamento zero)
translator-own-detail-template-none-none = nenhum no arquivo · chave de raciocínio: nenhuma encontrada
translator-own-detail-loaded-on = Carregado em
translator-own-detail-loaded-on-fallback = { $device } (a GPU não conseguiu carregá-lo: { $reason })
translator-own-detail-prompt-profile = Perfil de prompt
translator-own-detail-sha256 = SHA-256

# Settings page
settings-heading = Configurações
settings-autosave-note = ✓ As alterações são salvas automaticamente
settings-translation-language = Idioma
settings-translation-text-fitting = Ajuste de texto
settings-translation-min-font = Menor tamanho de fonte
settings-translation-min-font-tooltip = A menor fonte para a qual o RPGT pode reduzir o texto ao ajustá-lo. Padrão: 8 pixels.
settings-unit-px = px
settings-unit-hz = { $rate } Hz
settings-games-folders = Pastas de jogos
settings-games-remove-folder-tooltip = Remover esta pasta da biblioteca
settings-games-folder-checking = Aguarde o RPGT verificar a pasta.
settings-games-folder-dialog-open = Conclua ou feche primeiro a janela de pasta aberta.
settings-games-add-folder-picker = ＋ Adicionar pasta…
settings-games-add-folder = ＋ Adicionar pasta
settings-games-folder-hint = Caminho para uma pasta de jogos
settings-games-auto-fix = Correção automática para jogos novos
settings-games-full-copy = Cópia completa para jogos novos
settings-games-unity-il2cpp = Jogos Unity IL2CPP
settings-playing-no-proton = O Proton não está instalado. Instale a Steam com Proton, ou o GE-Proton, para jogar jogos de Windows.
settings-playing-proton-not-installed = Não instalado
settings-playing-proton-newest = Mais recente instalado
settings-playing-no-gamescope = O Gamescope não está instalado
settings-playing-display-unavailable = Tamanho da tela indisponível. Mostrando todas as predefinições.
settings-playing-gamescope-missing-tooltip = O Gamescope não está instalado. Instale-o para rodar os jogos dentro do Gamescope.
settings-playing-gamescope-linux-only = O Gamescope só está disponível no Linux.
settings-playing-gamescope-off = Ative o Gamescope para usar isto.
settings-playing-gamescope-fullscreen = Iniciar os jogos em tela cheia
settings-playing-gamescope-resolution = Resolução
settings-playing-gamescope-framerate = Taxa de quadros
settings-playing-gamescope-save-failed = Não foi possível salvar a resolução do Gamescope. { $error }
settings-playing-no-game-gpu = Nenhuma GPU pôde ser identificada. Conecte uma GPU e reinicie o RPGT.
settings-playing-windows-gpu-reason = O RPGT não consegue escolher a GPU para jogos nativos de Windows. Escolha uma GPU para o jogo nas configurações de Gráficos do Windows.
settings-playing-detecting-gpus = Aguarde o RPGT detectar as GPUs deste PC.
settings-playing-gpu-automatic = Automático
settings-playing-game-gpu = GPU de exibição do jogo
settings-playing-game-gpu-note = Automático usa a GPU da área de trabalho ou os gráficos integrados durante a tradução.
settings-playing-game-gpu-tooltip = Automático usa a GPU da área de trabalho. Jogos MV e MZ podem usar os gráficos integrados se uma tradução rodando em uma GPU dedicada deixar pouca memória livre na GPU.
settings-activity-keep = Manter a atividade entre sessões
settings-activity-deleting-reason = Aguarde a Atividade salva terminar de ser excluída.
settings-activity-no-session-reason = Abra primeiro uma sessão de Atividade.
settings-activity-delete-button = Excluir atividade salva
settings-activity-deleted = Atividade salva excluída.
settings-activity-delete-failed = Não foi possível excluir a Atividade salva. { $error }
settings-activity-delete-heading = Excluir a atividade salva?
settings-activity-delete-body = Isso remove as sessões de atividade anteriores
settings-storage-data = Dados do RPGT
settings-storage-open = Abrir
settings-storage-size-unavailable = Tamanho indisponível ({ $error })
settings-storage-measuring = Calculando o tamanho…
settings-size-b = { $value } B
settings-size-kib = { $value } KiB
settings-size-mib = { $value } MiB
settings-size-gib = { $value } GiB
settings-size-tib = { $value } TiB
settings-size-pib = { $value } PiB
settings-advanced-monitoring = Monitoramento ativo da tradução
settings-advanced-request-logging = Registro de solicitações
settings-advanced-on = Ativado
settings-advanced-request-logging-tooltip = Registra o texto das solicitações e respostas neste PC
settings-error-save-failed = Não foi possível salvar { $key }. { $error }
settings-error-open-failed = Não foi possível abrir { $path }. { $error }
settings-error-number-range = Digite um número inteiro de { $min } a { $max }.
settings-error-invalid-endpoint = Digite um endereço HTTP ou HTTPS válido, sem credenciais nem consulta.
settings-error-folder-missing = Digite o caminho de uma pasta existente que contenha jogos.
settings-error-folder-duplicate = Esta pasta já está na biblioteca.

# Keychain warnings
translator-keychain-session-only = O chaveiro do sistema não está disponível. A chave de API fica guardada só durante esta sessão.
translator-keychain-read-failed = Não foi possível ler a chave de API do chaveiro do sistema. Digite-a de novo no Tradutor.
translator-keychain-deferred-migration = Não há chaveiro do sistema disponível, então a chave de API continua no config.json como antes. Ela vai para o chaveiro assim que houver um disponível.

# Licence notices and catalogue licence copy
translator-licence-notice = Licença: { $id }
translator-licence-notice-terms = Licença: { $id } · { $terms }
translator-licence-notice-url = Licença: { $id } · { $url }
translator-licence-notice-terms-url = Licença: { $id } · { $terms } · { $url }
translator-licence-terms-plamo = Gratuito para uso pessoal e não comercial; o uso comercial exige registro prévio com a Preferred Networks, e uma licença separada acima de 1 bilhão de JPY de receita anual
translator-licence-terms-cc-by-4 = Ao compartilhar o modelo, dê crédito aos autores do modelo original quickmt ja-en (huggingface.co/quickmt/quickmt-ja-en) e a Yokii2 pelo ajuste fino quickmt-ja-en-v2 (huggingface.co/Yokii2/quickmt-ja-en-v2).
translator-licence-reason-apache-weights = Os pesos originais e este GGUF são Apache-2.0, o que permite uso local e redistribuição conforme os termos da licença e do aviso.
translator-licence-reason-apache-both = Tanto os pesos originais quanto o GGUF fixado especificam Apache-2.0.
translator-licence-reason-plamo = Licença própria da Preferred Networks para os pesos originais e este GGUF oficial; o uso local é gratuito, com condições para uso comercial.
translator-licence-reason-cc-by-4 = O cartão do modelo licencia este ajuste fino da comunidade sob CC BY 4.0.

# Benchmark detail tooltips
translator-benchmark-summary = chrF2 { $chrf } · { $accepted }/{ $strings } aceitas · { $complete }/{ $strings } completas · { $codes_intact }/{ $code_checks } códigos intactos na primeira resposta · { $lpm } linhas/min
translator-benchmark-reference-complete = { $summary } · { $reference }/{ $strings } completas pela referência
translator-benchmark-calibrated-complete = { $summary } · { $percent }% completas (calibrado)
translator-benchmark-below = Abaixo de { $rating } · { $misses }
translator-benchmark-metric-chrf2 = chrF2 { $value } < { $minimum }
translator-benchmark-metric-acceptance = aceitação (%) { $value } < { $minimum }
translator-benchmark-metric-completeness = completude (%) { $value } < { $minimum }

# User model errors
translator-own-error-missing = { $path } não foi encontrado. Adicione-o de novo em Tradutor → Auto-hospedado → Seus modelos.
translator-own-error-changed = { $path } mudou depois de ser adicionado. Adicione-o de novo para que o RPGT possa verificá-lo.
translator-own-error-not-found = Nenhum modelo adicionado tem o ID { $id }
translator-own-error-removed = O modelo adicionado { $id } foi removido de Seus modelos. Escolha outro tradutor.
translator-own-error-not-a-file = { $path } não é um arquivo
translator-own-error-context-too-small =
    { $count ->
        [one] Este modelo tem um contexto de { $context } token. O RPGT precisa de pelo menos { $minimum }.
       *[other] Este modelo tem um contexto de { $context } tokens. O RPGT precisa de pelo menos { $minimum }.
    }
translator-own-error-cancelled = A adição do modelo foi cancelada
