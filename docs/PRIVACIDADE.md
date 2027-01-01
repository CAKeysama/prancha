# Aviso de privacidade do Prancha

O Prancha funciona no seu computador sem conta. Suas HQs, o progresso, os favoritos, as coleções e as obras que você acompanha ficam só na pasta de dados do aplicativo, a menos que você entre na conta do Prancha para sincronizar a leitura online entre aparelhos.

## Quando o Prancha usa a internet

- **Atualizações:** para saber se há uma versão nova, o Prancha consulta as releases do projeto no GitHub.
- **Fontes de leitura (plugin opcional):** quando você usa repositórios e extensões, o Prancha fala com os sites dessas fontes para buscar obras, capas e páginas. Se você escolher um DNS sobre HTTPS (Plugins › Acesso aos sites), os nomes desses sites são consultados no provedor escolhido (AdGuard, Cloudflare ou Google), que passa a vê-los no lugar da sua operadora; o padrão é o DNS do sistema.
- **Listas de Explorar (só com as fontes de leitura):** se você já usa Explorar, o Prancha atualiza a lista de populares das fontes que você abriu por último alguns segundos depois de iniciar, com os mesmos pedidos que faria quando você abrisse a tela.
- **Recomendados (só com as fontes de leitura):** uma vez por dia, o Prancha pede às fontes que você mais usa as listas de obras populares e recentes, como quando você abre Explorar. A escolha do que combina com você é feita no aparelho: seu gosto, suas leituras e o que você marca como "Não me interessa" não são enviados a ninguém.
- **Telemetria (opcional, desligada até você aceitar):** estatísticas de uso enviadas ao servidor do projeto. Detalhes abaixo.
- **MyAnimeList (opcional, só com a conta conectada):** o Prancha procura no catálogo do MAL o título, o autor e o número de capítulos das obras das fontes que você abre, e atualiza os capítulos lidos na sua lista quando você termina um capítulo. Você entra pelo site do MAL, e o Prancha não vê sua senha; o acesso fica cifrado pelo Windows neste computador (no Android, por uma chave do próprio celular, no Android Keystore). Desconectar apaga esse acesso. Detalhes em [MYANIMELIST.md](MYANIMELIST.md).
- **Conta do Prancha (opcional, só se você entrar):** com o Google ou o Discord, para continuar a leitura online em outro aparelho. Ficam na nuvem do projeto (Supabase), ligados à sua conta, o seu e-mail e nome como o provedor informa, os aparelhos (nome, sistema e versão do app), e o que a sincronização precisa: repositórios e extensões instalados, as obras das fontes que estão na biblioteca (título, endereço da capa, favorita, acompanhando, ordem e modo de leitura), o estado e a posição de cada capítulo, as pastas as associações feitas à mão com o MyAnimeList e o histórico de leitura do Recap (abaixo). Os arquivos das suas HQs, capítulos baixados, imagens, logins de sites e os tokens do MyAnimeList nunca sobem. A conta não é ligada à telemetria. Em Configurações › Conta, você baixa tudo o que a conta guarda e apaga a conta com os dados. Detalhes em [SINCRONIZACAO.md](SINCRONIZACAO.md).

## Histórico de leitura

Para o Recap do ano, o Prancha guarda no aparelho o que você leu: a obra (título, autor, gêneros, fonte e endereço da capa), o capítulo ou a HQ, quando começou e terminou, o tempo lendo, quantas páginas passaram pela tela, o modo de leitura, o sistema do aparelho e o fuso. Nada disso vai para a telemetria nem para o MyAnimeList. As telas do Recap são montadas no próprio aparelho, e a imagem só sai dele se você salvar, copiar ou compartilhar.

**Sem a conta do Prancha,** o histórico fica só no aparelho. **Com a conta,** ele vai para ela, para o Recap ser o mesmo em todos os seus aparelhos, com tudo o que está na lista acima, inclusive o título, o autor e os gêneros das HQs do seu computador ou celular e o que foi lido antes de você entrar. Os arquivos, as páginas, as capas e os nomes das pastas delas não vão. Só a sua conta lê esses dados. Para não enviar, desligue **Um Recap para a conta** em Configurações › Conta, em cada aparelho: o que já está na conta continua lá até você apagar o histórico ou a conta.

O histórico continua depois de você tirar a obra da biblioteca ou apagar o arquivo. Para apagá-lo, use **Configurações › Armazenamento › Apagar histórico de leitura**: o progresso e os capítulos lidos não mudam. Com a conta, ele sai também dela e dos outros aparelhos, na próxima vez que sincronizarem; com **Um Recap para a conta** desligado, só deste aparelho. As cópias de segurança que já existem continuam com ele.

## Cópias de segurança

O Prancha faz cópias do banco de dados **só no seu computador**, em `backups/auto/` na pasta de dados: uma por dia (as quatro mais novas ficam), uma antes de cada atualização que muda o banco (ficam duas) e uma antes de cada restauração (ficam duas). Elas são cópias completas, como o próprio banco.

O **backup em arquivo** (Configurações › Armazenamento › Cópias de segurança › Exportar backup) é um arquivo `.prancha-backup` que você guarda onde quiser. Ele leva a biblioteca, o progresso, os estados de leitura, o histórico de leitura, as coleções, a Leitura Guiada, as obras online, os repositórios e a lista de extensões. Ficam de fora: o acesso ao MyAnimeList, o identificador e o consentimento da telemetria, o registro de diagnóstico, os dados que as extensões guardam (que podem incluir cookies das fontes) e o histórico de importações. O que é tirado não fica nem nas páginas livres do arquivo. Arquivos de HQ, capítulos baixados e caches também não entram.

O arquivo de backup tem os títulos e os caminhos das suas HQs: trate-o como trataria a pasta de dados. Restaure só backups feitos por você: restaurar substitui os dados atuais (com uma cópia deles antes) e confia nos repositórios e extensões que vêm no arquivo.

## Registro de diagnóstico (local)

Para ajudar a encontrar a causa de um problema, o Prancha grava um registro técnico de falhas **só no seu computador**, na pasta de dados (`logs/prancha.log`). Ele nunca é enviado: nem com a telemetria ligada.

- **O que entra:** avisos e erros do aplicativo (por exemplo, uma fonte que não respondeu ou uma página que não carregou, só com o código da falha), falhas da interface e a abertura e o fechamento do app.
- **O que é tirado antes de gravar:** caminhos da sua pasta pessoal e da pasta de dados (viram `~` e `<dados>`), a parte de endereços depois do `?` ou `#`, tokens, senhas e cabeçalhos de autorização (viram `***`) e e-mails (ficam só com a primeira letra). Linhas longas são cortadas.
- **Tamanho:** até cinco arquivos de 2 MB. Os mais antigos são apagados sozinhos.
- **Registro detalhado:** desligado por padrão. Em **Configurações › Geral › Diagnóstico**, grava mais detalhes técnicos a partir da próxima abertura, com os mesmos filtros.
- **Relatório de diagnóstico:** em **Configurações › Geral › Diagnóstico** ou no aviso de que o Prancha fechou de forma inesperada, o botão "Copiar relatório" põe na área de transferência a versão do app, do sistema e do WebView2, contagens (quantas HQs, obras e downloads), as extensões instaladas e as últimas linhas do registro, já filtradas. Não leva títulos, nomes de arquivos, coleções nem o identificador da telemetria. Você lê o texto e decide se cola num relato de problema; o Prancha não envia nada.

Mensagens de erro de terceiros (o WebView2, uma extensão) podem trazer algo que o filtro não reconhece. Por isso, revise o relatório antes de colar em um lugar público.

## Telemetria

**Para que serve.** Saber quais versões estão em uso, quais fontes são mais usadas ou falham e onde o Prancha trava ou fica lento, para decidir o que corrigir primeiro.

**É opcional.** Fica desligada até você aceitar, no convite que aparece uma vez depois do tutorial ou em **Configurações › Privacidade**. O Prancha funciona igual sem ela. Você pode desligar quando quiser, e ela nunca volta a ligar sozinha.

### O que é enviado

- Versão do Prancha, sistema (Windows, macOS, Linux ou Android), arquitetura e tipo de instalador (ou APK, no Android).
- Quantas vezes o app abriu por dia e se a vez anterior fechou de forma inesperada.
- Por fonte de leitura, só o identificador técnico da extensão e da fonte: quantas buscas, obras e capítulos foram abertos e quantos erros houve.
- Falhas por categoria, componente e código técnico (por exemplo, "network / sources / timeout"), somadas por hora.
- Tempos de abertura do app, das listas de Explorar, de obras e de capítulos.
- Um identificador aleatório desta instalação, criado quando você aceita, que serve só para contar instalações.

Tudo é somado por dia no seu computador antes de sair.

### O que nunca é enviado

- Títulos, capas, buscas, páginas ou qualquer conteúdo que você lê ou importa.
- Histórico de leitura, progresso, favoritos ou coleções.
- Nomes de arquivos e pastas, caminhos do computador, mensagens de erro em texto.
- Nome, e-mail, contas, senhas, tokens, cookies ou endereços de sites.
- Endereço IP: o servidor não o grava junto com os dados.

### Anônimo até onde?

O identificador é aleatório e não tem relação com você, com sua conta em qualquer serviço ou com o seu computador. Mas ele é o mesmo em todos os envios desta instalação até você trocá-lo ou desligar a telemetria. Por isso, os dados são **pseudônimos**, não anônimos no sentido absoluto: dá para saber que uma mesma instalação abriu o app em dias diferentes, sem saber de quem é.

Como qualquer conexão com a internet, o servidor vê o endereço IP de quem envia. Ele não é gravado com os dados de telemetria, mas o provedor de hospedagem (Vercel) mantém registros de acesso por um tempo limitado.

### Onde ficam e por quanto tempo

Os dados vão para uma função na Vercel, que confere cada envio, e são guardados num banco Supabase do projeto, em São Paulo. Ficam 180 dias e depois são apagados automaticamente. Só os administradores do Prancha veem os totais, num painel protegido por login que não mostra instalações individuais. O aplicativo só envia: nem ele consegue ler de volta o que foi guardado. O acesso direto ao banco fica restrito a quem administra o projeto.

### Seus controles

Em **Configurações › Privacidade**:

- **Desligar:** para os envios na hora, descarta o que ainda não tinha saído e apaga o identificador do seu computador.
- **Gerar outro:** troca o identificador. O que foi enviado antes deixa de estar ligado ao que vier depois.
- **Apagar dados:** desliga a telemetria e pede ao servidor que apague tudo que esta instalação enviou. Se o servidor não responder, o pedido fica guardado para você tentar de novo.

Os detalhes técnicos estão em [TELEMETRY.md](TELEMETRY.md). Dúvidas ou pedidos: abra uma [issue no GitHub](https://github.com/CAKeysama/prancha/issues).
