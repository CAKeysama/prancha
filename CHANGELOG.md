# Histórico de versões

Tudo o que mudou em cada versão do Prancha. O projeto segue o [versionamento semântico](https://semver.org/lang/pt-BR/),
e as notas das releases e a [página de downloads](https://cakeysama.github.io/prancha/) são geradas a partir deste arquivo.

## [0.26.0] - 2027-01-01

O Recap do ano chegou, no PC e no Android.

### Novidades

- **Recap do ano**: seu ano de leitura em telas animadas, com os seus números e as capas do que você leu: a obra do ano, as mais lidas, autores, gêneros, o horário em que você mais lê, a maior sequência de dias e o seu perfil de leitor, entre onze. No Início até o fim de janeiro, e sempre no menu (no celular, em **Mais**).
- **Imagem para compartilhar**: a última tela do Recap vira uma imagem. No PC, salve ou copie. No Android, ela vai para a galeria ou direto para outro app.
- **Recap de 2026**: o Prancha guarda as leituras desde novembro, sem o tempo de cada uma. Por isso esse Recap conta capítulos, e o de 2027 já conta horas.
- **Uma conta, um Recap**: com a conta do Prancha, as leituras do PC e do celular se juntam, e o Recap é o mesmo nos dois. Para isso, vão para a sua conta a obra, o capítulo, a hora e o tempo de cada leitura, inclusive o título das suas HQs. Arquivos e páginas nunca sobem. Dá para desligar em Configurações › Conta, e sem conta tudo fica só no aparelho.

## [0.25.1] - 2027-01-01

As notificações do Prancha no Android trazem a logo do app.

### Correções

- **Ícone das notificações (Android)**: capítulos novos, downloads e os outros avisos apareciam com um ícone genérico do sistema. Agora todos mostram a logo do Prancha, na barra de status e na lista de notificações.
- **Notificação de teste (Android)**: com as notificações já permitidas, o botão em Configurações › Notificações ficava carregando para sempre. Agora ele envia o aviso.

## [0.25.0] - 2027-01-01

O instalador do Windows agora tem a cara do Prancha: uma janela só, com um botão.

### Novidades

- **Instalador novo (Windows)**: a janela usa as cores, a fonte e os botões do Prancha, e segue o tema claro ou escuro do Windows. Instalar é um clique. O atalho na área de trabalho e a pasta ficam na mesma tela.

### Melhorias

- **Atualizar e reinstalar (Windows)**: quem já tem o Prancha vê de qual versão para qual está indo e atualiza por cima, sem a pergunta sobre desinstalar antes.
- **Prancha aberto (Windows)**: o instalador avisa na própria janela, e o mesmo botão fecha o aplicativo e continua.
- **Quando algo falha (Windows)**: a janela diz o motivo e oferece tentar de novo.
- **Desinstalar (Windows)**: o desinstalador tem o mesmo visual. Apagar a biblioteca, os downloads e o progresso continua sendo uma escolha, desmarcada.

## [0.24.1] - 2027-01-01

O aviso "Não foi possível verificar novidades" deixa de aparecer sem motivo: no Android, a verificação com o app fechado agora funciona.

### Correções

- **Novidades com o app fechado (Android)**: o Android acordava o Prancha sem as extensões do Mihon, e todas as obras dessas fontes contavam como falha. Agora as extensões funcionam também sem o app aberto, e os capítulos novos chegam.
- **Verificação interrompida (Android)**: quando o Android para a verificação no meio, por falta de rede ou de tempo, o resto continua na próxima vez, em vez de virar aviso de falha.
- **Falhas que passam sozinhas**: se o site engasga, o Prancha pergunta de novo antes de avisar, no PC e no Android. Com o app fechado, são até três tentativas, com dez minutos entre elas.
- **Aviso com o motivo**: quando uma obra realmente não pode ser verificada, o aviso diz por quê. Antes, dizia sempre que a fonte não respondeu.

### Melhorias

- **Verificar em Acompanhando**: até cinco fontes são consultadas ao mesmo tempo, e uma fonte lenta não segura as outras.

## [0.24.0] - 2027-01-01

O Prancha começa a guardar, só no seu aparelho, o que você lê em 2027, para o Recap do fim do ano.

### Novidades

- **Histórico de leitura para o Recap**: cada leitura fica registrada com o tempo lendo, as páginas vistas e o modo, nas obras das fontes e também nas suas HQs (PDF, CBZ e capítulos baixados). O tempo para de contar quando você sai de perto ou esconde a janela. As telas do Recap vêm depois.
- **Histórico que não se perde**: as leituras não somem mais depois de 180 dias, nem quando você tira a obra da biblioteca ou troca de fonte. O que já estava registrado foi aproveitado.
- **Apagar histórico de leitura**: em Configurações › Armazenamento, sem mexer no progresso nem nos capítulos lidos. Nada do histórico é enviado: nem pela telemetria, nem pela sincronização.

## [0.23.3] - 2027-01-01

O instalador do Windows agora tem o ícone do Prancha, com o símbolo de download.

### Melhorias

- **Ícone do instalador (Windows)**: o arquivo que você baixa mostra o ícone do Prancha com uma seta de download, em vez do ícone genérico. O desinstalador também ganhou o ícone do Prancha.

## [0.23.2] - 2026-12-28

Nada muda no aplicativo: correções no painel interno da telemetria.

### Correções

- **Versões oficiais**: o painel chamava todas as versões de prévia quando a consulta ao GitHub demorava. Agora ela é bem mais rápida, e o painel avisa se o GitHub não responder.
- **Fechamentos inesperados**: a primeira abertura depois de atualizar o app, que versões antigas marcavam como fechamento inesperado, não gera mais alarme. O mesmo vale para o Android encerrando o app parado, antes da 0.22.3.
- **Texto copiado**: inclui os dias em que o app já estava aberto e a plataforma de cada falha, e explica o que os tempos e os erros das fontes contam.

## [0.23.1] - 2026-12-28

No Android, os downloads continuam quando você tira o Prancha dos recentes.

### Correções

- **Downloads com o app fechado (Android)**: tirar o Prancha dos recentes com capítulos baixando derrubava o app, e a fila parava até você abrir de novo. Agora ela segue até o fim, como a notificação já dizia.

## [0.23.0] - 2026-12-28

O Explorar mostra as obras assim que elas chegam, já abre com a lista da última vez, e o que você abre passa na frente do que roda em segundo plano. Quando uma fonte falha, o Prancha tenta de novo e diz o motivo.

### Novidades

- **Explorar aos poucos**: cada obra aparece assim que fica pronta, com o lugar das outras guardado na tela. Antes, a fonte inteira esperava pela última.
- **Explorar pronto ao abrir o app**: a lista da última vez aparece na hora e é atualizada em segundo plano. As extensões do Mihon também são preparadas logo depois da abertura, sem esperar a primeira consulta.

### Melhorias

- **Abrir uma obra**: os detalhes e os capítulos vêm num pedido só, e a obra que você abriu passa na frente das listas e da verificação da biblioteca.
- **Fontes lentas**: uma fonte que demora não segura mais a fila das outras.
- **Falhas passageiras**: quando o site engasga ou a conexão cai, o Prancha tenta mais uma vez antes de mostrar o erro.
- **Motivo da falha**: a mensagem diz se o site está com problema, recusou o acesso, demorou demais ou não foi encontrado.
- **Menos memória (Windows)**: o componente que roda as extensões do Mihon abre mais rápido e ocupa cerca de um quarto a menos.
- **Telemetria**: para quem a ligou, as falhas das fontes levam o código da resposta do site. Continua sem nomes, títulos ou endereços.

### Correções

- **Verificação anti-robô (Windows)**: um site que não libera sozinho não abre mais uma tentativa atrás da outra, cada uma com até 25 segundos de espera.

## [0.22.3] - 2026-12-28

No Android, o aviso de que o Prancha fechou de forma inesperada só aparece quando ele caiu de verdade.

### Correções

- **Aviso de fechamento inesperado (Android)**: aparecia também quando o próprio Android encerrava o app parado para liberar memória. Agora o Prancha usa o motivo que o Android guarda de cada encerramento e avisa só se houve um erro, se o app parou de responder ou se sumiu com a tela aberta.
- **Relatório de diagnóstico (Android)**: depois de uma queda, diz o motivo e, quando o Android ou o app conseguem guardar, onde foi.

## [0.22.2] - 2026-12-28

Nada muda no aplicativo: o painel interno da telemetria foi refeito.

### Melhorias

- **Painel da telemetria**: numa página só, mostra o que precisa de atenção, compara as versões lado a lado e avisa quando os dados de uma plataforma não estão chegando. Continua mostrando só totais, nunca uma instalação.

## [0.22.1] - 2026-12-27

Nada muda no aplicativo: acertos na verificação automática do Android.

### Correções

- **Verificação dos widgets no emulador**: o teste toca no widget antes de mudar a resolução da tela, porque essa mudança às vezes faz a tela inicial do emulador voltar ao arranjo padrão.
- **Google Play Services no emulador**: fica desligado durante os testes. Ele se atualizava sozinho no meio deles, e o Android fechava o app junto.

## [0.22.0] - 2026-12-27

O Prancha chega à tela inicial do Android: onze widgets para continuar lendo, ver o que saiu de novo e escolher a próxima leitura.

### Novidades

- **Widgets (Android)**: segure um espaço vazio da tela inicial do celular, toque em **Widgets** e procure o Prancha. Todos mudam de desenho conforme o tamanho que você der a eles.
- **Para continuar lendo**: Capa, Faixa, Quadro (a cena onde você parou) e Cápsula abrem a leitura na página em que você parou.
- **Para ver o que há**: Capítulos novos, Prancha (as suas obras nos quadros de uma página) e Estante.
- **Para escolher a próxima**: Recomendado, com um botão para acompanhar a obra e outro para ver a seguinte, e Sorteio, que escolhe uma obra da sua biblioteca.
- **Para o dia a dia**: Semana, com a capa do que você leu em cada dia, e Relógio.

### Observações

- Os widgets seguem o tema escolhido nas configurações do Prancha e se atualizam quando você sai do app. Os capítulos novos chegam a eles pela verificação das obras acompanhadas, mesmo com o app fechado.
- A Semana conta todas as leituras das obras das fontes. Dos arquivos do aparelho, só a última leitura de cada um.
- As horas do Relógio usam a fonte do celular.

## [0.21.1] - 2026-12-27

As ações em massa dos downloads e a correção do aviso falso da 0.19.3 chegam também a quem está no Early Access.

### Correções

- **Aviso falso ao trocar o ícone no Android**: com o aplicativo aberto, trocar o ícone pelo toque longo fazia a abertura seguinte dizer que o Prancha tinha fechado de forma inesperada.

## [0.21.0] - 2026-12-27

No Android, segurar o ícone do Prancha mostra atalhos, inclusive para trocar o próprio ícone entre azul, claro e escuro.

### Novidades

- **Atalhos no ícone (Android)**: segure o ícone do Prancha na tela inicial do celular. **Continuar lendo** abre a sua leitura mais recente na página em que parou, e **Buscar obra** abre a pesquisa nas fontes, pronta para digitar.
- **Ícone azul, claro ou escuro (Android)**: no mesmo menu, escolha um dos outros dois ícones.
- **Ícones temáticos (Android 13 ou mais novo)**: com essa opção ligada no celular, o ícone do Prancha segue as cores do papel de parede, como os outros.

### Observações

- A tela inicial do celular pode levar alguns segundos para mostrar o ícone novo. Se o Prancha estiver aberto em segundo plano, a troca o fecha: a leitura fica salva, e os downloads continuam quando você abrir de novo.
- Com os ícones temáticos ligados, as três versões do ícone ficam iguais, porque quem escolhe as cores é o celular.

## [0.20.0] - 2026-12-26

O Início passa a recomendar obras das suas fontes pelo que você lê, com a conta feita no aparelho.

### Novidades

- **Recomendados no Início**: uma prateleira com obras das suas fontes que combinam com a sua biblioteca, renovada uma vez por dia. Aparece quando há pelo menos três obras das fontes na biblioteca. **Ver tudo** mostra a lista inteira. Nas ações de cada obra (o botão no PC, o toque longo no celular) ficam o motivo da recomendação e **Não me interessa**, que tira a obra da lista e pode ser desfeito na hora.

### Observações

- As recomendações usam os gêneros que a fonte informa. Uma fonte que não informa gêneros não entra na lista.
- Uma vez por dia, com o app aberto, o Prancha pede as listas de populares e recentes a até três fontes, primeiro as que você mais usa. O que você lê não sai do aparelho.

## [0.19.3] - 2026-12-27

O Prancha não avisa mais que fechou de forma inesperada depois de uma atualização, e a tela Downloads ganha ações para a fila inteira.

### Novidades

- **Pausar todos e Cancelar todos**: no topo da tela Downloads, no PC e no Android, quando há mais de um download em aberto. Com todos pausados, o botão vira **Retomar todos**.
- **Baixar agora**: em cada download na fila ou pausado, um botão põe aquele capítulo na frente. Se a fonte já estiver baixando outro, ele espera e depois continua de onde parou.

### Correções

- **Aviso falso depois de atualizar**: o Prancha dizia que tinha fechado de forma inesperada na primeira abertura depois de cada atualização. O aviso agora só aparece quando o aplicativo fecha sozinho de verdade.

## [0.19.2] - 2026-12-26

Dá para receber as versões novas antes de todo mundo, direto no aplicativo: ligue o Early Access nas configurações.

### Novidades

- **Early Access**: em Configurações → Atualizações, no PC e no Android, uma opção faz o Prancha oferecer também as prévias, assim que saem. Começa desligada e vale só para aquele aparelho. Ao desligar, você continua na versão instalada até sair uma versão oficial mais nova.

### Correções

- O aplicativo Android de uma prévia mostrava o número da versão oficial e, por isso, não receberia nem a prévia seguinte nem a oficial. Agora ele mostra o número da prévia.

## [0.19.1] - 2026-12-26

O ícone do Prancha no Android fica do tamanho certo. No Windows nada muda.

### Correções

- **Ícone no Android**: a logo ocupava o ícone quase inteiro e tinha os cantos cortados. Agora ela aparece completa, com a mesma margem dos outros aplicativos.

## [0.19.0] - 2026-12-24

O Prancha passa a abrir no Linux, ainda em teste: os pacotes ficam no GitHub Actions e não saem nas releases. No Windows e no Android nada muda no uso.

### Novidades

- **Prancha no Linux, em teste**: um AppImage e um `.deb` com a biblioteca, o leitor, PDF, CBZ, CBR, CB7 e CBT, a Leitura Guiada e as fontes, inclusive as do Mihon. O login das contas fica protegido pelo chaveiro do sistema (GNOME Keyring, KWallet ou KeePassXC). Nos sites com verificação, use "Verificar no site", porque a verificação automática não funciona no Linux.

## [0.18.3] - 2026-12-24

O site deixa de imitar a interface do aplicativo e vira uma página de apresentação, com a mesma identidade visual. Nada muda no aplicativo.

### Melhorias

- **Site mais claro**: menu simples no topo, o que o Prancha faz e os botões de baixar logo de cara, telas do aplicativo no PC e no celular, perguntas frequentes e o download no fim, com o Linux marcado como "Em breve". As cores, a fonte, os botões e os ícones são os do Prancha. Versões e a Visão geral seguem o mesmo visual.

## [0.18.2] - 2026-12-24

Só testes e notas de versão. Nada muda no aplicativo.

### Correções

- A nota da 0.18.0 dizia que o app Android não fechava mais junto com uma atualização do Google Play Services. Isso ficou mais raro, mas ainda pode acontecer, e a nota agora diz isso.

## [0.18.1] - 2026-12-24

O site ganha a mesma aparência do aplicativo. Nada muda no aplicativo.

### Melhorias

- **Site com a cara do app**: a página inicial, Versões e a Visão geral passam a ter a barra lateral, o cabeçalho das telas, os botões, os cartões, os ícones e as cores do Prancha no PC. No celular, a navegação fica embaixo, como no app do Android. Cada parte da página inicial é uma tela do app: Início, Leitor, Minha biblioteca, Explorar, No celular, Mais recursos e Baixar.

## [0.18.0] - 2026-12-24

Você escolhe se as fontes da conta entram sozinhas em cada aparelho.

### Novidades

- **Instalar as fontes da conta**: em Configurações › Conta, desligue para que os repositórios e as extensões dos seus outros aparelhos não entrem sozinhos neste. Vem ligada, e desligar não remove o que já está instalado.

### Correções

- No Android, o Prancha deixa de pedir ao Google Play Services fontes de emoji que não usa. Fica mais raro o app fechar sozinho quando o Play Services se atualiza, o que ainda pode acontecer por causa do WebView do sistema.

## [0.17.0] - 2026-12-24

Os repositórios e as fontes da conta passam a ir junto na sincronização, inclusive os do Mihon, e as obras chegam ao outro aparelho com capa.

### Novidades

- **Repositórios e fontes na sincronização**: com a conta do Prancha, as extensões que você instalou em um aparelho são instaladas sozinhas nos outros, também as do Mihon, que antes você instalava em cada um. Um repositório só entra com a chave em que você já confiou, e o que você remove de um aparelho não volta sozinho para ele. No Windows, a primeira extensão do Mihon baixa o componente que as executa, como na instalação manual.

### Correções

- **Capas que não apareciam**: uma obra que chega de outro aparelho sem capa é buscada logo na fonte, e a biblioteca mostra a capa assim que ela chega. A capa encontrada também vai para os outros aparelhos.
- Um repositório ou uma extensão que não pôde ser instalado pela sincronização, por exemplo sem internet, é tentado de novo sozinho. **Sincronizar agora** tenta na hora.
- Explorar e a biblioteca online aparecem assim que a conta traz as fontes, sem reabrir o app.

## [0.16.0] - 2026-12-24

As obras das fontes do Mihon passam a sincronizar entre o PC e o celular, e um backup restaurado em outro PC encontra as obras certas.

### Novidades

- **Obras do Mihon na sincronização**: com a conta do Prancha, as obras das extensões do Mihon que estão na biblioteca, os capítulos lidos, a página em que você parou, as pastas e as associações feitas à mão com o MyAnimeList passam entre o PC e o celular, como já acontecia com as fontes do Prancha. A extensão você instala em cada aparelho.

### Correções

- **Backup restaurado em outro PC**: no Windows, cada obra do Mihon era guardada por um número que só valia naquele computador, e em outro PC o mesmo número podia ser de outra obra. Agora vale o endereço da obra na fonte. Um backup antigo também serve: ao abrir ou verificar a obra, o Prancha a procura na fonte pelo título e pelos capítulos. Se não achar uma só, nada muda, e a página da obra avisa.
- A biblioteca que já está no PC é convertida sozinha, depois da atualização, sem consultar os sites. Progresso, coleções, marcadores, capítulos baixados e associações com o MyAnimeList continuam onde estavam.

### Observações

- Atualize o Prancha nos dois aparelhos: a versão 0.15 no PC não abre uma obra do Mihon que veio do celular.
- Bloqueios antigos de obras do Mihon feitos pelo número são refeitos quando a obra aparecer de novo.

## [0.15.0] - 2026-12-24

O Prancha chega ao Android, com o APK nas releases: tudo o que a versão 0.14 trouxe para o Windows, menus compactos e telas que mostram só o que importa. A conta do Prancha sincroniza a leitura online entre o PC e o celular, e uma obra pode trocar de fonte sem perder o que já foi lido, no PC e no Android.

### Novidades

- O núcleo do Prancha compila para o Android: no celular, a Lixeira fica desligada (apagar o arquivo original avisa que ainda não dá), e as conexões HTTPS usam os certificados do sistema do Android.
- O app Android ganha um projeto próprio em `apps/android` (identificador `app.prancha`). Ele escolhe arquivos e pastas pelo seletor do sistema e guarda a permissão de leitura, então a biblioteca continua abrindo depois de reiniciar o celular. CBZ, CBR, CB7, CBT, PDF e pastas de imagens são lidos direto pelo endereço que o Android entrega, sem copiar o arquivo.
- No Android, abrir um CBZ, CBR, CB7, CBT ou PDF pelo gerenciador de arquivos põe a HQ na biblioteca e abre o leitor. Quando o outro app só dá acesso enquanto o Prancha está aberto, a HQ é copiada para a pasta do app, para não sumir da biblioteca depois.
- **Interface de toque no Android**: barra de navegação embaixo (Início, Biblioteca, Explorar quando as fontes de leitura estão ligadas, e Mais), seções da biblioteca em abas, menus que viram folhas subindo da borda, toque longo numa HQ para as ações e botões maiores para o dedo. O botão Voltar do sistema fecha o que estiver aberto, volta uma tela, volta ao Início e, só no segundo toque, sai. O conteúdo fica entre as barras do sistema, que acompanham o tema do app.
- **Leitor no Android**: toque nas bordas vira a página (invertido na leitura da direita para a esquerda), arrastar para o lado também, pinça amplia no ponto tocado, dois toques ampliam 2,5× e o meio mostra ou esconde os controles. A leitura é sempre em tela cheia, e as páginas vêm reduzidas à largura da tela (e de novo maiores ao ampliar), para o WebView gastar menos memória. Opções que só fazem sentido com mouse e teclado (roda do mouse, atalhos de teclado, abrir a pasta de dados, mandar para a Lixeira) não aparecem no celular.
- **Fontes de leitura no Android**: as extensões ficam guardadas já compiladas, então abrir uma fonte depois de reiniciar o app não espera a compilação de novo. Os downloads continuam com o app fora da tela, com um aviso fixo "Baixando capítulos" enquanto houver fila. A cada 6 horas, com internet e bateria boa, o Prancha verifica as obras acompanhadas mesmo fechado e avisa dos capítulos novos. A permissão de notificações do Android 13 ou mais novo é pedida no primeiro aviso, não ao abrir o app. Repositórios do Mihon, como o Keiyoushi, também funcionam no celular: lá as extensões são carregadas pelo próprio app, como o Mihon faz, depois de conferir a assinatura do repositório, e o botão **Verificar no site** abre o site numa tela do app.
- **MyAnimeList no Android**: o acesso à conta fica cifrado por uma chave do próprio celular, no Android Keystore, como o Windows faz no computador. A telemetria opcional passa a identificar o app Android (sistema Android, instalação pelo APK).
- **Atualizações no Android**: as releases passam a trazer o APK do Android (ARM de 64 bits), e o app avisa da versão nova como no Windows. O APK é baixado direto para o celular e só vai para o instalador do Android depois de conferir a assinatura do Prancha, a versão assinada e o SHA-256 publicado; o Android pede a confirmação. A página de downloads ganha o botão **Baixar para Android** quando a versão tem APK.
- **Novidades da 0.14 no Android**: cópias de segurança, marcadores, seleção múltipla na biblioteca, filtros e pesquisa por campo, ajustes de leitura (fundo, escurecer, tons de cinza, inverter), cache das páginas online, fila de páginas por distância, aviso de atualização de extensões e o feed de capítulos novos também funcionam no celular. As pastas monitoradas e as zonas de clique do mouse continuam só no Windows.
- **Cópias de segurança no Android**: **Salvar cópia** abre o seletor do sistema para escolher onde guardar o arquivo, e **Restaurar** escolhe o arquivo pelo mesmo seletor. Depois de restaurar, o app reinicia sozinho.
- **Grupos de tradução nas extensões do Mihon no Android**: o grupo (scanlator) de cada capítulo passa a vir da extensão, então os chips para esconder grupos aparecem também nas obras das extensões do Mihon carregadas pelo app.
- **DNS sobre HTTPS no Android**: a opção de DNS das fontes (AdGuard, Cloudflare ou Google) vale também para as extensões do Mihon carregadas pelo app, como o Mihon faz. Se o provedor não responder, o celular usa o DNS do sistema.
- **Passagem automática da verificação no Android**: quando o site de uma fonte do Mihon pede a verificação (Cloudflare), o Prancha abre o site escondido no navegador do celular, espera ele liberar e segue, como o Mihon faz. Se o site pedir um clique, aparece **Verificar no site**, como antes. A opção **Passar sozinho pela verificação anti-robô**, que era só do Windows, passa a valer também no celular.
- **Configurações › Rede**: o DNS sobre HTTPS e a passagem automática da verificação ficam também nas Configurações, onde o Mihon põe as mesmas opções, e a pesquisa das configurações acha os dois (por "dns", "doh", "cloudflare"). Rede só aparece com as Fontes de leitura instaladas; as opções continuam em Plugins.
- **Limpar cookies dos sites no Android**: em Configurações › Rede, para um site que continua pedindo a verificação mesmo depois de você passar por ela. A conta do Prancha não sai.
- **Conta do Prancha**: em Configurações › Conta, entre com o Google ou o Discord. O login acontece no site do provedor, o Prancha não vê a senha, e o acesso fica cifrado pelo cofre do sistema (DPAPI no Windows, Keystore no Android), como o do MyAnimeList.
- **Sincronização entre aparelhos**: com a conta, o que você lê online no PC continua no celular e o contrário. Sobem as obras das fontes do Prancha que estão na biblioteca (favorita, acompanhando, ordem dos capítulos, modo de leitura), o estado de cada capítulo (iniciado, lido ou não lido, novidade vista), a página em que você parou, as pastas, as associações feitas à mão com o MyAnimeList, e os repositórios e extensões instalados. No outro aparelho, os repositórios são adicionados e as extensões do Prancha instaladas sozinhos, e o estado de cada capítulo entra assim que a lista de capítulos chega da fonte.
- Cada mudança tem a própria data: mexer no favorito no celular e na ordem dos capítulos no PC não se apagam, e entre duas mudanças no mesmo campo a mais nova vence. Tirar uma obra da biblioteca num aparelho tira dos outros.
- A tela Conta mostra a última sincronização e o que está esperando para subir, sincroniza na hora, lista os aparelhos da conta (e remove um), baixa tudo o que a conta guarda num arquivo JSON (no computador) e apaga a conta com os dados da nuvem.
- **Trocar de fonte**: no menu da obra, **Trocar de fonte** procura a mesma obra em todas as fontes e lista as que têm, com capa, título e idioma, da mais parecida para a menos. Escolhida uma, o Prancha abre a obra nessa fonte e mostra quantos capítulos ela tem, quantos lidos passam, quantos baixados passam e, se for o caso, quantos lidos não existem nela; nada muda antes de tocar em **Trocar**. Lidos, em andamento, posição, marcadores e capítulos baixados passam pelo número do capítulo (2 e 2.0 são o mesmo, 2.5 é outro) ou, sem número, pelo título. Favorito, acompanhamento, coleções, ordem dos capítulos, modo e direção do leitor e o vínculo com o MyAnimeList também vão junto, e a troca não envia nada ao MAL. Tudo acontece de uma vez: uma falha no meio não deixa as duas obras pela metade. A obra antiga sai da biblioteca, e um capítulo baixado que não existe na nova continua na biblioteca como arquivo. Com downloads da obra na fila, a troca espera eles terminarem.

### Melhorias

- O código foi reorganizado em um monorepo: o aplicativo do Windows em `apps/desktop`, o núcleo em Rust em `crates/prancha-core` (sem depender do Tauri), os comandos do app em `crates/prancha-app` e o código da interface que não depende de tela em `packages/shared`. As verificações do GitHub geram também um APK de teste do Android, que fica nos artefatos da execução.
- **Menus e filtros compactos no Android**, como no design aprovado: as ações do topo de Explorar, Repositórios, Notificações e Biblioteca viram ícones (o que não cabe vai para o **⋮**), e os filtros ficam numa linha só de chips que rola de lado, no lugar das caixas de seleção e dos botões empilhados. Um chip com seta abre as opções numa folha que sobe da borda. Na Biblioteca, a pesquisa abre pela lupa e a ordem, a exibição e os filtros ficam juntos na folha **Ordenar e filtrar**. Configurações vira uma lista de categorias, cada uma na própria tela, com a pesquisa no topo. No Windows nada muda.
- **Seleção múltipla no Android**: toque longo numa HQ começa a seleção, um toque marca ou desmarca, e as ações ficam numa barra de ícones embaixo. O botão Voltar do sistema primeiro limpa a seleção.
- **Aviso de extensões no Android**: quando há extensões para atualizar, a aba **Mais** e a linha **Extensões** mostram um ponto.
- **Ações da obra compactas no Android**: o topo da obra fica só com a seta, o título e o **⋮**, numa linha. **Favoritar**, **Coleções** e **Acompanhar** viram três botões só com o ícone embaixo da capa (favorito e acompanhando aparecem com o ícone preenchido), e **Continuar** ocupa a largura toda logo abaixo. Antes os quatro botões ocupavam duas linhas da barra fixa e tiravam espaço da lista de capítulos. No Windows nada muda.
- **Capítulos só com o nome no Android**: tocar no capítulo abre a leitura, e marcar como lido, marcar os anteriores, baixar e selecionar ficam no toque longo, numa folha. Com algum capítulo selecionado, as caixas aparecem e o toque marca ou desmarca; o **X** ou o Voltar limpa a seleção. "Disponível online" deixa de aparecer em toda linha, e só "Baixado" e "Na biblioteca" ficam à vista. A ordem dos capítulos vira só o ícone.
- **Dados da obra em Ver mais no Android**: a situação (em publicação, concluída…) fica à vista em cima dos botões, a sinopse mostra três linhas, e autoria, gêneros, fonte, idioma, última consulta e MyAnimeList abrem em **Ver mais**.
- **Explicações num ⓘ no Android**: as explicações das Configurações (cada opção e cada seção), da Conta, do MyAnimeList, das cópias de segurança, de Plugins, dos filtros da Biblioteca e das telas vazias ficam recolhidas atrás de um ⓘ ao lado do título, e abrem com um toque. O que é estado atual, como "Silenciadas até…", a versão instalada ou a última sincronização, continua sempre à vista. A lista das Configurações mostra embaixo de cada categoria só o que está escolhido (tema e fonte, modo de leitura, versão, DNS). No Windows tudo continua escrito.
- **Botões só com o ícone no Android**: limpar caches, exportar e restaurar backup, verificar arquivos, recriar capas, sincronizar, testar notificações, copiar relatório, atualizar extensões, ler e tentar de novo nos Downloads, as ações das notificações selecionadas e os filtros de categoria das Notificações viram botões de ícone. O nome continua para o leitor de tela.
- **Início no Android**: o cartão de continuar mostra a obra, onde você parou e um botão de ler; tocar na capa abre a obra, no lugar do botão **Detalhes**. As seções têm só a seta no lugar de **Ver tudo**.
- **Biblioteca no Android**: os cartões mostram a barra de onde você parou ou o ✓ de lida, sem "Parou na página…" e "Não iniciado" escritos, e o topo não repete a contagem de HQs. Grade e Lista ficam só com os ícones.
- **Menos repetição no Android**: as Notificações não repetem "2 não lidas" no topo nem a categoria em cada aviso (o ícone já diz), e Repositórios deixa o endereço de cada um em Detalhes, no ⋮.
- **Site repaginado**: a página inicial apresenta o Prancha no Windows e no Android, com capturas novas do app em tema claro e escuro, e mostra os recursos de agora numa prancha de quadros: o leitor, a biblioteca com arquivos e séries juntos, as fontes (extensões do Prancha e repositórios do Mihon), o app do Android, a sincronização entre aparelhos, trocar de fonte, o MyAnimeList, as cópias de segurança e o aviso de capítulo novo. A seção **Baixe o Prancha** reúne o Windows e o Android.
- **Download do Android só quando existir**: o botão **Baixar para Android** e os dados do APK só aparecem no site quando a versão publicada traz o APK. No celular Android, ele vem primeiro.
- **Página de versões**: fala do Windows e do Android, ganha os requisitos e a instalação do Android quando a versão traz o APK, e perde o que não vale mais ("sem conta", o aviso das versões anteriores à 0.2.0).
- O site, a página de versões e a visão geral passam a usar a Hanken Grotesk, a mesma fonte do aplicativo. A visão geral conta também os downloads do APK.

### Correções

- **Capas das extensões do Mihon no Android**: as obras das fontes do Mihon apareciam só com a capa substituta, com o nome. O app descartava o endereço da capa ao guardar a obra, porque esperava o formato do computador. Agora a capa vem pela própria fonte, como no Mihon, e as obras que já estavam na biblioteca ganham a capa na próxima vez que a lista ou a obra for aberta.
- A compilação para o Android a partir do Windows escolhia as bibliotecas do sistema pelo computador que compila, e não pelo celular; e a leitura de CBR não compilava para o Android (a função `lutimes` não existe nas versões mais antigas que o app aceita). Uma cópia corrigida do `unrar_sys` fica em `vendor/` até a correção sair no pacote.
- No Android, um CBR escolhido pelo seletor do sistema não abria ("O arquivo não foi encontrado"): o leitor de RAR reabria o arquivo pelo caminho `/proc/self/fd/…`, que não aponta para um arquivo de verdade. A cópia do `unrar_sys` em `vendor/` passa a usar o descritor que o app já tem aberto.
- PDFs não abriam nos celulares com o WebView anterior à versão 140 ("a.toHex is not a function"): o leitor de PDF passa a usar a versão do PDF.js compatível com navegadores mais antigos.
- No Android, trocar para o tema claro com o app aberto deixava a faixa atrás das barras do sistema escura, com os ícones escuros por cima; ao abrir já no tema claro, a faixa ficava lilás. Voltar de uma tela aberta por um botão de outra (como Repositórios, aberta em Extensões) voltava ao Início em vez da tela anterior.
- **Verificação anti-robô no Android**: a tela do site abre o endereço que o Cloudflare barrou, e não a página inicial, com o mesmo navegador do pedido. Antes, o site abria sem pedir verificação nenhuma, e tocar em **Pronto** não mudava nada no app. As fontes do Mihon se apresentavam com o identificador do próprio navegador do app ("; wv"), que o Cloudflare e muitos sites tratam como app embutido e barram mesmo depois da verificação, e a tela do site anunciava outra versão do navegador nas dicas de cliente (`Sec-CH-UA`). Agora o identificador é o do Chrome do Android na versão do navegador instalado, as dicas de cliente da tela combinam com ele, e a liberação antiga do site é apagada antes de abrir a tela (com ela no lugar, o site não mostrava o desafio que daria uma nova). A tela também abre o site com os mesmos cabeçalhos do pedido barrado.
- **Extensões novas do Keiyoushi no Android**: as fontes que usam a biblioteca nova do Keiyoushi (como Astratoons e Sagrado Império da Britannia) falhavam em Explorar, nos detalhes e nos capítulos com "lateinit property title has not been initialized". O Mihon entrega às extensões a obra com o título que ele guardou, e o Prancha entregava só o endereço. Agora o app guarda o título que a lista trouxe e o entrega junto.
- **Dica dos controles do leitor no Android**: o cartão "Controles do leitor", que aparecia na primeira leitura depois da configuração inicial, só falava de teclas e do mouse, que o celular não tem. No Android ele não aparece mais, nem para quem ficou com ele pendente. No Windows nada muda.
- **Capítulos das extensões do Keiyoushi no Android**: abrir um capítulo de algumas fontes falhava com "No interface method getJavaScriptWorld". As extensões trazem a própria ponte com o navegador do sistema, feita para a versão do Mihon, mas o Prancha entregava a dele, mais antiga. Agora a extensão usa as próprias classes antes das do app, como no Mihon.
- Emoji que vem do texto das fontes, como o olho das visualizações, vira o ícone do app que diz a mesma coisa (olho, estrela, coração, calendário…), e os outros emoji saem do texto. Vale para a página da obra (sinopse, autoria, gêneros, nomes de capítulo e grupos), as sinopses das HQs baixadas, notificações, Downloads e o leitor, no Android e no Windows.
- **APK de release do Android**: a versão otimizada que vai para as releases fechava ao abrir, e caía em respostas comprimidas com zstd e ao pesquisar em metade das extensões do Keiyoushi: a otimização do Android removia ou renomeava classes que as extensões do Mihon e a ponte com o Rust chamam pelo nome. O APK de teste, que não passa por essa otimização, nunca mostrava o problema. As regras que faltavam são as mesmas do Mihon, e as verificações do GitHub passam a abrir o APK de release no emulador do Android a cada mudança.
- **Fontes sem https no Android**: no APK de release, as fontes que ainda usam http e as de servidor próprio na rede de casa (Komga, LANraragi, Jellyfin) não abriam, porque o Android recusava conexões sem criptografia. Agora elas abrem, como no Mihon.

### Observações

- O DNS sobre HTTPS vale para as fontes, não para a tela do site: ela usa o DNS do celular, como no Mihon.
- O nome da opção de DNS passa de "DNS dos sites das fontes" para **DNS sobre HTTPS**, como no Mihon.
- Nunca sobem HQs locais (PDF, CBZ, CBR, pastas) nem o progresso delas, capítulos baixados, imagens, dados que as extensões guardam (que podem ter logins de sites), os tokens do MyAnimeList nem a telemetria. A conta não é ligada ao identificador da telemetria.
- Obras de extensões do Mihon ainda não sincronizam: no Windows, o Suwayomi identifica cada obra por um número que só vale naquele computador.
- Uma pasta apagada em outro aparelho que tem HQs deste aparelho continua aqui; só as obras das fontes saem dela. Uma conclusão que chega pela sincronização não entra na fila do MyAnimeList: só o aparelho onde o capítulo foi lido avisa o MAL.
- A migração do banco da sincronização passa a ser a de número 16, depois das que a 0.14 trouxe.
- O APK das releases é assinado com a chave do Prancha, diferente da dos APKs de teste das verificações do GitHub: quem usa um APK de teste precisa desinstalá-lo uma vez antes de instalar o da release. Daí em diante, as atualizações instalam por cima.
- As capturas mostram mangás e manhwas atuais, que pertencem a seus autores e editoras. Por isso ficam fora do git, em `site/assets/telas`, e o workflow as traz do site no ar.

## [0.14.3] - 2026-12-17

Novo caminho das versões: o código é montado na `main`, sai primeiro como prévia (acesso antecipado) e depois como versão oficial. Nada muda no aplicativo.

### Melhorias

- **Prévias e versão oficial**: as versões passam por dois canais. A prévia (acesso antecipado, `0.15.0-ea.1`) sai antes para teste e não chega como atualização automática; a versão oficial sai depois e chega aos aplicativos instalados como sempre. Quem instala uma prévia recebe a versão oficial normalmente quando ela sair.
- **Notas de versão completas**: quando uma versão oficial reúne mudanças de várias versões montadas no meio do caminho, as notas da release e a página de downloads trazem todas elas.

### Observações

- As verificações e a publicação ficaram mais rápidas: os testes do Windows rodam num Dev Drive, em paralelo e sem instalar o que não usam, e a publicação não repete as verificações de um código que já passou por elas.
- O instalador passa a ser compilado com LTO thin, o que encurta bastante a publicação. O executável pode ficar um pouco maior, sem diferença perceptível de velocidade.

## [0.14.2] - 2026-12-17

Correção para extensões do Mihon que usam funções do Android que o componente das extensões não tem no computador, como a ToonLivre.

### Correções

- **ToonLivre e o erro "Stub!"**: a extensão ToonLivre (Keiyoushi) falhava em populares, recentes e busca com "A fonte respondeu com erro: Stub!". Ela usa uma função do Android para escolher o idioma dos pedidos, e o componente das extensões só tinha uma casca vazia dessa função. O Prancha agora traz essa função, e a extensão volta a falar com o site.
- **Erro de rede confundido com verificação anti-robô**: falhas de conexão com o site de uma fonte apareciam como "Este site pede uma verificação anti-robô". Agora a mensagem só aparece quando o site de fato pediu a verificação; nos outros casos, o erro real é mostrado.
- **Mensagem para funções do Android que faltam**: quando uma extensão usar outra função do Android que o componente não tem, a mensagem diz isso e qual função foi, em vez de só "Stub!".

## [0.14.1] - 2026-12-17

Correção para o repositório Keiyoushi, que mudou de formato em 16/12/2026: o catálogo volta a atualizar e as extensões voltam a instalar.

### Correções

- **Catálogo do Keiyoushi**: o Keiyoushi apagou o `repo.json`, e o Prancha mostrava "O arquivo é maior que o limite permitido." com o catálogo parado na última atualização. O Prancha agora lê a loja de extensões do Mihon (`index.pb`, também em JSON), e quem tinha o endereço antigo passa para o novo sozinho na próxima atualização, desde que a chave do repositório seja a mesma.
- **Instalar extensões do Mihon**: a instalação falhava com "A fonte respondeu com erro: HTTP error 404" porque o componente das extensões recebia o endereço apagado. Agora o repositório é atualizado antes, quando precisa, e o Prancha registra a versão que foi de fato instalada.
- **Mensagens de erro**: um 404 do repositório aparece como 404, com o endereço, em vez de "arquivo maior que o limite". Na instalação, a mensagem diz se o problema foi ler o repositório ou baixar o pacote da extensão.

## [0.14.0] - 2026-12-16

A maior atualização do Prancha até aqui: cópias de segurança, pastas monitoradas, marcadores, seleção múltipla, filtros e pesquisa por campo, ajustes de leitura, leitura online mais rápida e resistente, e passagem automática pela verificação anti-robô das fontes, com DNS sobre HTTPS.

### Novidades

- **Tela de falha**: se uma tela do app tiver um problema, só ela é trocada por um aviso com "Tentar de novo", "Voltar" e "Copiar relatório"; a barra lateral continua funcionando. No leitor, a falha tem tela própria e a posição de leitura até ali fica salva. Se o problema for no app inteiro, aparece a opção de recarregar.
- **Relatório de diagnóstico**: em Configurações › Geral › Diagnóstico, "Copiar relatório" põe na área de transferência a versão do app e do sistema, contagens da biblioteca, as extensões instaladas e as últimas linhas do registro. Sem títulos, nomes de arquivos, caminhos, coleções nem e-mails. Você lê e decide onde colar.
- **Aviso de fechamento inesperado**: se o Prancha fechou sem querer da última vez, um aviso discreto aparece na abertura seguinte, com o atalho para copiar o relatório.
- **Backup em arquivo**: em Configurações › Armazenamento › Cópias de segurança, "Exportar backup…" gera um arquivo `.prancha-backup` com a biblioteca, o progresso, os estados de leitura, as coleções, a Leitura Guiada, as obras online, os repositórios e a lista de extensões. Arquivos de HQ e capítulos baixados não entram: guarde essas pastas à parte.
- **Restaurar**: "Restaurar de arquivo…" (ou soltar o `.prancha-backup` na janela) confere o backup sem mexer em nada e mostra o que ele traz, inclusive as extensões que vão precisar ser instaladas de novo. Confirmado, o Prancha reinicia com os dados do backup, e os dados de antes ficam numa cópia automática. Backup de uma versão mais nova ou arquivo estragado é recusado sem alterar nada.
- **Cópias automáticas**: uma por dia (ficam as quatro mais novas), uma antes de cada atualização que muda o banco de dados (ficam duas) e uma antes de cada restauração. Todas aparecem na mesma tela, com "Restaurar".
- **Novas tentativas automáticas**: quando uma página falha por rede instável, demora ou erro passageiro do site (como 429 e 5xx), o Prancha pede de novo até três vezes, esperando 2, 4 e 8 segundos (ou o tempo que o site pedir, até um minuto). O intervalo entre pedidos de cada fonte continua valendo. Página inexistente ou arquivo que não é imagem falham na hora, sem espera.
- **Páginas guardadas na falha**: se o capítulo falhar mesmo assim, as páginas já baixadas ficam guardadas, também depois de fechar e abrir o app, e "Tentar de novo" continua da primeira que faltou. A tela Downloads mostra quantas páginas já estão salvas. "Limpar histórico" apaga essas páginas.
- **Espaço em disco**: antes de começar um capítulo e antes de montar o arquivo, o Prancha confere se há espaço livre na unidade dos downloads e, se não houver, avisa em vez de deixar um arquivo pela metade.
- **Páginas AVIF**: capítulos online com páginas em AVIF abrem no leitor e, baixados, viram um CBZ na biblioteca que abre sem internet. Antes, essas páginas eram recusadas como "não é uma imagem".
- **Modo e direção por HQ**: trocar o modo de página ou a direção de leitura no leitor (inclusive pelo atalho D) agora vale só para a HQ aberta, e ela abre assim da próxima vez. Nas obras das fontes, a direção passa a ser guardada por obra, como o modo já era. As outras HQs continuam com o padrão das configurações.
- **Usar como padrão**: no painel de configurações do leitor, ao lado de "Só nesta HQ", leva o modo e a direção que estão na tela para todas as leituras, sem mexer no que cada HQ já tem.
- **Mangá pelo ComicInfo**: um CBZ cujo `ComicInfo.xml` diz `Manga=YesAndRightToLeft` já abre da direita para a esquerda ao ser adicionado. Uma escolha sua vale mais.
- **Detalhes da HQ**: quando a HQ tem modo ou direção próprios, os detalhes mostram, por exemplo, "Leitura: Da direita para a esquerda, página dupla", com "Voltar ao padrão".
- **Clique nas laterais**: em Configurações › Leitura ou no painel do leitor, a opção "Clique nas laterais" faz o clique na esquerda ou na direita da página virar a página, no sentido da direção de leitura (na rolagem contínua, rola uma tela). O centro mostra ou esconde os controles. Ao ligar, as três áreas aparecem desenhadas por um instante. Vem desligada, para nada mudar para quem já lê pelo teclado ou pelos botões.
- **Duplo clique para aproximar**: com a opção ligada, em página única ou dupla, o duplo clique no centro aproxima a 200% no ponto clicado; outro duplo clique volta ao ajuste.
- **Arrastar com zoom**: quando a página passa do tamanho da janela, arrastar com o botão esquerdo do mouse move a página, com a mão aberta no cursor. Vale mesmo com a opção desligada, e soltar depois de arrastar nunca vira a página.
- **Aviso de versões novas**: quando extensões instaladas ganham versão nova no repositório de onde vieram, a central de notificações mostra um aviso só, com os nomes ("3 extensões com versão nova"), que abre Extensões. Cada versão é anunciada uma vez. Dá para desligar em Configurações › Notificações › Versões novas das extensões.
- **Contador em Extensões**: o item Extensões da barra lateral mostra quantas podem ser atualizadas.
- **Atualizar todas**: na aba Instaladas, um botão atualiza de uma vez as extensões com versão nova. Cada uma passa pelas mesmas conferências de sempre (assinatura e SHA-256), e uma que falhar não atrapalha as outras nem perde a versão que funcionava.
- **Filtros de três estados**: em Filtrar, cada estado de leitura e tipo de arquivo alterna entre ignorar, mostrar só esses (✓) e esconder (⊘). Dá para pedir "tudo menos os concluídos" ou "sem PDF". Favoritos ganham "Só favoritos" e "Sem favoritos". Os filtros que escondem aparecem como "Exceto …" abaixo da pesquisa.
- **Pesquisa por campo**: `autor:kenji`, `serie:`, `editora:`, `tag:"slice of life"` e `estado:lendo` procuram só naquele campo; `-palavra` ou `-tag:terror` escondem. Frases entre aspas são procuradas inteiras. Um campo que não existe vira texto comum (`re:zero` continua achando Re:Zero).
- **Páginas lidas online ficam no disco por 24 horas**: reabrir um capítulo ou voltar páginas não busca nada de novo na fonte, e baixar um capítulo que você acabou de ler copia as páginas que já estão no computador. Se a fonte sair do ar, uma página lida há mais tempo ainda abre.
- **Páginas lidas online em Armazenamento**: Configurações › Armazenamento mostra quanto o cache ocupa (até 1 GB; os capítulos mais antigos saem primeiro) e tem "Limpar páginas online". Capítulos baixados e o progresso não mudam.
- **Pastas monitoradas**: em Configurações › Biblioteca, adicione as pastas onde ficam suas HQs. O Prancha procura nelas ao abrir e, com o app aberto, os arquivos que chegam entram sozinhos, só depois de terminarem de ser copiados. Um aviso na central junta as HQs novas.
- **HQ movida continua com o progresso**: mover ou renomear um arquivo dentro das pastas monitoradas mantém a página, os favoritos e as coleções. Um arquivo apagado fica como ausente.
- **Pasta de rede ou disco externo desconectado**: as HQs dessa pasta não são marcadas como ausentes; quando a pasta volta, ela é procurada de novo.
- **OneDrive**: arquivos que estão só na nuvem não são baixados à força. A pasta mostra quantos são, e eles entram quando ficam no computador.
- **Grupos de tradução**: nas obras do Mihon em que o mesmo capítulo vem de vários grupos, cada capítulo mostra o grupo, e a linha "Grupos" na página da obra esconde os que você não quer. Os capítulos escondidos saem da lista, das contagens, do "Continuar", das novidades e do próximo capítulo no leitor. Nada é apagado: o progresso volta junto quando você mostra o grupo de novo.
- **Capítulos faltando**: a página da obra avisa "Faltam 2 capítulos (13–14)" quando a numeração pula, e o leitor diz o mesmo no começo do capítulo seguinte. Capítulos como o 16.5 não contam como falta.
- **Obra parecida**: ao abrir uma obra online, um aviso mostra se ela já está guardada por outra fonte (mesmo título, sem contar maiúsculas, acentos e pontuação, ou o mesmo vínculo no MyAnimeList) ou como HQs locais da mesma série, com o progresso de cada uma e um link para abri-la. O aviso só informa: guardar, ler e baixar continuam iguais, e o X o dispensa.
- **Seleção múltipla na biblioteca**: Ctrl+clique seleciona um item sem abrir, Shift+clique seleciona um intervalo, Ctrl+A seleciona tudo o que está à vista e Esc limpa. Cada cartão também tem uma caixa de seleção, que aparece ao passar o mouse.
- **Ações em lote**: com itens selecionados, uma barra permite favoritar, marcar como concluída ou não lida, adicionar a uma coleção, baixar os capítulos das obras online e remover da biblioteca, com confirmação. Se algum item não puder ser alterado, nada muda. Remover tira do catálogo e mantém os arquivos no computador, e marcar como lida em lote não atualiza o MyAnimeList.
- **Novidades em Notificações**: o filtro "Capítulos novos" da central mostra os capítulos que chegaram nas obras da biblioteca, agrupados por dia ("Hoje", "Ontem", …). Cada linha tem Ler, marcar como lido e baixar. "Não lidos" deixa só o que falta ler, e o capítulo marcado como lido sai da lista. As teclas J e K andam pela lista. Os avisos de capítulos novos continuam em "Todas as categorias", e marcar como lido aqui não atualiza o MyAnimeList.
- **Ajustes de imagem no leitor**: em Configurações de leitura › Imagem, escolha o fundo (do tema, preto ou branco), escureça as páginas até 80%, use tons de cinza ou inverta as cores. Os ajustes valem para todas as leituras e só mudam a exibição: o arquivo, as capas, as miniaturas do índice e a Leitura Guiada ficam como são. "Restaurar" volta ao normal.
- **Marcadores de página**: no leitor, a tecla B (ou o botão na barra de cima) marca ou desmarca a página. O índice de páginas mostra as marcadas e leva direto a elas, e os detalhes da HQ e a página da obra listam os marcadores, que abrem a leitura naquela página. O marcador de um capítulo continua lá depois de baixá-lo ou de apagar o arquivo baixado, e o de uma HQ continua depois de religar o arquivo movido. Marcar não muda o progresso nem o estado de leitura.
- **Passagem automática da verificação anti-robô**: quando o site de uma fonte do Mihon pede a verificação do Cloudflare, o Prancha abre o site no navegador do sistema, numa janela fora da tela, e espera ele liberar, sem você precisar fazer nada. Se o site pedir um clique, aparece "Verificar no site", como antes. A opção fica em Plugins › Acesso aos sites e vem ligada.
- **DNS sobre HTTPS para as fontes**: em Plugins › Acesso aos sites, escolha AdGuard, Cloudflare ou Google em "DNS dos sites das fontes". Os nomes dos sites passam a ser resolvidos por HTTPS, nas extensões, nas fontes do Mihon e nas janelas de verificação do site, e a sua operadora não consegue bloquear ou desviar esses endereços pelo DNS dela. Se o provedor não responder, o Prancha usa o DNS do sistema. O padrão continua o DNS do sistema.

### Melhorias

- **Registro de falhas no computador**: avisos e erros do app, da interface e das páginas que não carregaram ficam em `logs/prancha.log`, na pasta de dados, em até cinco arquivos de 2 MB. Antes de gravar, caminhos da pasta pessoal, endereços completos, tokens e e-mails são tirados. Em Configurações › Geral › Diagnóstico ficam o botão "Abrir pasta de registros" e a opção "Registro detalhado", que grava mais detalhes a partir da próxima abertura.
- **Filtros lembrados**: os filtros de cada lista (biblioteca, Continuar lendo, Recentes, Favoritos e cada coleção) e a ordenação das listas que não usam a da biblioteca ficam salvos e voltam ao reabrir o app. O texto da pesquisa continua só enquanto o app está aberto.
- **Tipo de arquivo**: virou chips, então dá para escolher mais de um tipo de uma vez.
- **A página na tela passa na frente**: nos capítulos online, a página aberta e as seguintes são buscadas antes das outras. Ao pular da página 3 para a 40, as páginas perto da 3 que ainda esperavam a vez desistem, e a 40 não fica atrás delas.
- **Mais páginas prontas à frente**: o leitor de capítulos online deixa 4 páginas à frente carregando, em vez de 2, sem atrasar a página na tela.
- **Página que falhou uma vez**: quando uma imagem não aparece mas o app consegue entregá-la logo depois, ela é pedida de novo sozinha antes de mostrar "Página indisponível".

### Observações

- O registro e o relatório são só locais e independentes da telemetria: continuam desligada a telemetria ou não, e nada deles sai do computador. Detalhes em `docs/PRIVACIDADE.md`.
- O repositório ganha a auditoria comparativa com o Mihon e o plano de evolução do Prancha (`docs/audits/` e `docs/roadmap/`). Esta é a primeira entrega do plano.
- O backup em arquivo não leva o acesso ao MyAnimeList (é preciso conectar de novo), a telemetria (o convite aparece de novo no outro computador), o registro de diagnóstico nem os dados guardados pelas extensões. Ele tem os títulos e os caminhos das suas HQs: guarde-o como guardaria a pasta de dados. Detalhes em `docs/PRIVACIDADE.md`.
- Se não houver espaço no disco para a cópia antes de uma atualização do banco, o Prancha não atualiza o banco e avisa ao abrir, em vez de seguir sem cópia.
- Depois de restaurar, as capas são recriadas, e HQs cujo arquivo está em outro lugar aparecem como ausentes e podem ser localizadas de novo.
- Uma página com problema pode ocupar a fonte dela por até cerca de 15 segundos antes de o capítulo falhar; downloads de outras fontes continuam enquanto isso.
- O Prancha confere uma página AVIF pelas dimensões que o próprio arquivo declara; arquivo cortado ou sem essas informações é recusado como imagem inválida.
- Capítulos baixados com páginas AVIF aparecem na biblioteca com a capa substituta, e leitores externos antigos podem não abrir esses CBZ.
- Antes, trocar o modo dentro de uma HQ mudava o padrão de todas. Para mudar o padrão, use "Usar como padrão" no leitor ou Configurações › Leitura.
- HQs que já estavam na biblioteca começam sem escolha própria e seguem o padrão.
- Na Leitura Guiada, no editor de regiões e com um painel do leitor aberto, o clique na página não faz nada disso. Os botões laterais e os atalhos de teclado continuam como estavam.
- Uma versão que pede permissões novas (outro site, acesso à internet ou guardar dados) não entra em "Atualizar todas": ela continua com o botão "Atualizar para", que mostra o que mudou antes de confirmar.
- Com a leitura online ligada e alguma extensão instalada, o Prancha consulta na abertura os repositórios que não foram consultados no último dia. Antes, isso só acontecia ao sincronizar na tela Repositórios.

## [0.13.0] - 2026-11-29

Os capítulos novos chegam sozinhos: ao abrir o Prancha, as obras online da biblioteca são verificadas em segundo plano.

### Novidades

- **Verificação ao abrir o app**: alguns segundos depois de o Prancha abrir, cada obra online da biblioteca é consultada na fonte, como se a página dela tivesse sido aberta. Os capítulos novos das obras acompanhadas aparecem com a marca de novo e na central de notificações, e as outras obras guardadas ficam com a lista de capítulos em dia. Não é preciso abrir obra por obra.

### Observações

- A verificação é leve de propósito: no máximo duas fontes ao mesmo tempo, uma obra de cada vez em cada fonte, com pelo menos 1,5 s entre elas, começando pelas acompanhadas. Obras consultadas nos últimos 15 minutos ficam como estão, uma fonte que falha três vezes seguidas fica para a próxima abertura, e nada é consultado com a leitura online desligada.

## [0.12.2] - 2026-11-15

Prepara o banco na nuvem da sincronização entre PC e celular. O app não muda.

### Observações

- O Supabase do projeto ganha o schema `sync`, com as tabelas e as funções que vão guardar o estado da leitura online (repositórios, extensões, obras, capítulos lidos e a posição em cada um) de quem entrar com uma conta. Nenhum arquivo, imagem ou HQ local sobe. O app passa a usar isso numa versão seguinte; detalhes em `docs/SINCRONIZACAO.md`.

## [0.12.1] - 2026-11-14

O site oficial volta a mostrar a versão mais recente. O app não muda.

### Correções

- O site oficial não era atualizado na 0.12.0: a montagem do site ainda procurava a fonte antiga da interface, que saiu do app nessa versão. As fontes do site já estão no repositório e passam a ser usadas direto.

## [0.12.0] - 2026-11-14

Uma revisão inteira da interface: configuração inicial nova, sons próprios, fonte escolhível, textos mais curtos e um leitor mais leve.

### Novidades

- **Configuração inicial**: na primeira abertura, o Prancha ocupa a janela com seis etapas curtas (boas-vindas, aparência, fonte, sons, leitura e primeiros arquivos). Cada escolha aparece na hora numa prévia do app ou do leitor, fica salva a cada passo e continua de onde parou se o app fechar. Dá para voltar, pular a qualquer momento e refazer em Configurações › Geral › Configuração inicial, sem perder o que já foi escolhido. Quem já tinha concluído ou pulado o tutorial antigo não vê nada de novo.
- **Sons**: sons curtos e discretos, criados no próprio app, sem arquivos nem internet, para adicionar e remover itens, favoritar, concluir uma leitura, trocar de capítulo, notificações novas e o fim da configuração inicial. Ficam em Configurações › Sons, com volume, exemplos para ouvir e "Restaurar padrão". Começam desligados para quem atualiza; durante a leitura, só os do leitor tocam, e nada toca com a janela minimizada.
- **Fonte da interface**: Hanken Grotesk passa a ser a padrão, e Configurações › Aparência oferece também Atkinson Hyperlegible (letras bem distintas, para baixa visão), IBM Plex Sans (a de antes) e a do sistema. Todas vêm com o app, e as páginas das obras não mudam.

### Melhorias

- Trocar o tema faz uma transição suave, e tema e fonte são aplicados antes da primeira pintura, sem piscar.
- Textos mais curtos e diretos na biblioteca, nas coleções, nas notificações, nas configurações e em Explorar; contagens dizem "HQs", "obras" ou "itens" conforme o que está na lista.
- Ações que apareciam duas vezes (adicionar na biblioteca vazia, adicionar à coleção, mostrar na pasta, a ação principal das notificações) aparecem uma vez só.
- Estados vazios mais leves, e "Tentar de novo" nos erros dos detalhes da HQ, das notificações, de Explorar e da página da obra.
- Leitor: mover o mouse não redesenha mais a tela inteira, o pré-carregamento não recomeça a cada virada, o indicador de carregamento só aparece se a página demorar e a Leitura Guiada em PDF não reinicia o desenho.
- Leitor: as barras não somem com o cursor em cima, o foco volta ao lugar certo ao fechar painéis e o Tab não cai em botões escondidos.
- A primeira leitura depois da configuração mostra uma dica curta dos controles.
- Extensões usam "Desinstalar"; confirmações destrutivas começam com o foco em Cancelar.

### Correções

- Na rolagem contínua, diminuir o zoom ou trocar o ajuste deixava espaços vazios até rolar.
- Uma resposta atrasada de uma página que falhou podia mostrar erro sobre a nova tentativa.
- O aviso do próximo capítulo ficava ilegível sobre a arte no modo paginado.
- Criar uma coleção pelo diálogo não atualizava a tela Coleções, e o nome vazio chegava a ser enviado.
- Remover notificações selecionadas limpava a seleção mesmo quando falhava.
- O título de capas substitutas pequenas quebrava no meio da palavra.

## [0.11.3] - 2026-11-10

O botão de baixar um capítulo vira o de cancelar no mesmo clique.

### Correções

- Ao baixar um capítulo pela página da obra, o botão vira **Cancelar download** na hora, sem esperar a fila responder. Cancelar nesse instante também funciona: o download é cancelado assim que entra na fila.

## [0.11.2] - 2026-11-09

O login do MyAnimeList passa a usar uma porta que raramente está ocupada.

### Correções

- A volta do login do MyAnimeList usava a porta 8080, comum em outros programas: com ela ocupada, não dava para conectar. Agora a volta é em `http://localhost:3641/callback`.

## [0.11.1] - 2026-11-09

A conexão com o MyAnimeList passa a funcionar: o Prancha espera a volta do login no endereço cadastrado no aplicativo do MAL.

### Melhorias

- Depois de autorizar no navegador, a janela do Prancha volta para a frente, já com a conta conectada.
- A publicação confere o identificador do aplicativo no MyAnimeList antes de compilar e dentro do executável, e as verificações o testam contra a API real do MAL: nenhuma versão sai com a integração escondida.

### Correções

- O login do MyAnimeList voltava para um endereço diferente do cadastrado, e o MAL recusaria a autorização. Agora a volta é em `http://localhost:8080/callback`, só neste computador e só enquanto a conexão está em andamento.

## [0.11.0] - 2026-11-09

Integração com o MyAnimeList: conecte a conta e o Prancha associa as obras das fontes ao catálogo do MAL e atualiza os capítulos lidos quando você termina um capítulo. O menu do botão direito do navegador saiu do app.

### Novidades

- Configurações › Integrações: conecte e desconecte a conta do MyAnimeList pelo site do MAL, sem digitar a senha no Prancha, e veja o estado da conta e da sincronização.
- Ao abrir uma obra das fontes, o Prancha procura a obra correspondente no MAL pelos títulos alternativos, pelo tipo, pelo autor e pela quantidade de capítulos, e associa sozinho só quando não há dúvida.
- Na página da obra, a linha MyAnimeList mostra a obra associada e a sincronização, e Corrigir abre a pesquisa para escolher outra ou marcar que a obra não está no MAL.
- Concluir um capítulo no leitor atualiza os capítulos lidos no MAL em segundo plano, sem segurar a leitura.

### Melhorias

- A sincronização nunca diminui um progresso mais adiantado no MAL, não marca a obra como concluída e não envia nada ao abrir uma obra ou um capítulo.
- Atualizações que falham ficam numa fila guardada no computador e são tentadas de novo com espera crescente, inclusive depois de fechar e abrir o app.
- O acesso ao MAL fica cifrado pelo Windows e é renovado sozinho; se expirar, o app avisa e nada pendente se perde.
- O menu do botão direito do navegador (Voltar, Atualizar, Imprimir…) não aparece mais em nenhuma tela; nos campos de texto, o menu de copiar e colar continua.

## [0.10.0] - 2026-11-09

O projeto ganhou uma página de visão geral, com as versões publicadas, os downloads dos instaladores e as verificações automáticas, tudo com dados públicos do GitHub.

### Novidades

- **Visão geral do projeto:** a nova página **Visão geral** do site oficial (`prancha-beta.vercel.app/visao-geral`) mostra a versão atual, o histórico de versões com notas e instaladores, os downloads por versão e como andam as verificações automáticas: quantas passam, quanto tempo levam e as execuções recentes.
- **Configurações › Geral:** a opção **Visão geral do projeto** abre essa página no navegador.

### Observações

- Os números vêm só do GitHub e são atualizados a cada 15 minutos. A página não usa a telemetria nem nenhum dado de quem usa o Prancha, e o app não faz nenhuma consulta nova para mostrá-la.
- Downloads contam os instaladores baixados, inclusive pelas atualizações automáticas. Não são o número de pessoas que usam o Prancha.

## [0.9.0] - 2026-11-09

Estatísticas de uso opcionais: com a sua permissão, o Prancha passa a contar quais versões e fontes estão em uso e onde ele falha, sem nada do que você lê. Começam desligadas.

### Novidades

- **Configurações › Privacidade:** liga e desliga as estatísticas de uso, mostra o que é enviado e o que nunca é, a data da sua escolha, o identificador da instalação, **Gerar outro** e **Apagar dados**, que pede ao servidor que apague o que já foi enviado.
- **Convite:** depois do tutorial, uma única vez e nunca sobre o leitor, o Prancha pergunta se você quer ajudar. **Agora não** vale como resposta e não pergunta de novo.
- **Aviso de privacidade** novo, em [docs/PRIVACIDADE.md](https://github.com/CAKeysama/prancha/blob/main/docs/PRIVACIDADE.md).

### Observações

- Só sai algo depois que você aceita. Vão somas por dia: versão, sistema, aberturas do app, uso de cada fonte pelo identificador técnico, códigos de falha e tempos de carregamento. Títulos, buscas, páginas, caminhos, mensagens de erro e dados pessoais nunca saem.
- Desligar para os envios na hora e descarta o que ainda não tinha saído. Sem internet ou com o servidor fora do ar, nada muda no uso do app.

## [0.8.0] - 2026-11-09

Navegar ficou mais rápido: as telas guardam o que já carregaram, e a guia Explorar só consulta as fontes quando a lista venceu ou quando você pede.

### Melhorias

- **Explorar:** sair e voltar mostra os resultados na hora, sem consultar as fontes de novo. Depois de 15 minutos, a lista é atualizada em segundo plano e a anterior fica na tela até a nova chegar. O botão **Atualizar** consulta tudo de novo quando você quiser.
- **Explorar:** um download que termina, ou outra mudança na biblioteca, não recomeça mais a guia inteira.
- **Explorar:** se uma atualização falhar, a lista anterior continua, com um aviso discreto. Uma fonte fora do ar não é consultada a cada volta, só depois de um minuto ou pelo **Tentar de novo**.
- **Obra:** uma obra aberta há menos de 5 minutos volta direto, com o que está gravado, sem consultar a fonte outra vez.
- **Em todo o app:** Início, biblioteca, coleções, extensões, repositórios e notificações mostram na hora o que já tinham e conferem em segundo plano. A posição da rolagem, a pesquisa e os filtros continuam ao sair e voltar.

### Observações

- O que fica guardado vale enquanto o Prancha está aberto. As obras continuam gravadas no banco do aplicativo, como antes; a primeira visita depois de abrir o Prancha consulta as fontes normalmente.

## [0.7.3] - 2026-11-09

Outra versão de bastidores: a página de downloads não fica mais para trás quando duas publicações chegam juntas.

### Correções

- A página de downloads espera a publicação anterior terminar e tenta de novo, em vez de falhar quando duas versões saem uma logo depois da outra.

## [0.7.2] - 2026-11-09

Uma versão de bastidores: mudanças que entram uma logo depois da outra agora saem cada uma como a sua versão, sem uma cancelar a outra.

### Correções

- Um aviso que ainda ia sumir da tela não tenta mais se atualizar depois que a janela foi fechada.

### Observações

- Nada muda no uso do aplicativo. A 0.7.1 tinha ficado sem publicar porque a fila de publicação descartou ela enquanto a 0.7.0 terminava. Agora cada versão tem a sua própria fila, as publicações podem correr ao mesmo tempo, e a atualização oferecida aos aplicativos instalados é sempre a maior versão publicada.

## [0.7.1] - 2026-11-09

O filtro +18 saiu do Prancha: ele decidia de forma ambígua o que aparecia, e agora todas as obras, fontes e extensões aparecem.

### Melhorias

- **Sem filtro +18:** a opção **Esconder conteúdo +18** saiu de Plugins, junto com a escolha das obras suspeitas, o selo na capa e o **Ver motivo ou corrigir** na página da obra. Explorar, biblioteca, coleções, catálogo de extensões e notificações mostram tudo, e as notificações do sistema voltam a dizer o nome da obra.
- **Recomendados:** a demonstração do Prancha saiu da lista de repositórios recomendados. Ela continua disponível pelo endereço, no [guia de extensões](https://github.com/CAKeysama/prancha/blob/main/docs/extensions/README.md#repositório-de-demonstração).

### Observações

- Obras com título ou gênero que indique sexualização de menores continuam bloqueadas, como antes.
- Ao atualizar, o Prancha apaga a classificação +18 guardada, as correções feitas à mão e as preferências do filtro. Nada da biblioteca é apagado.

## [0.7.0] - 2026-11-09

Agora dá para ir mais fundo no catálogo do Explorar: cada fonte mostra 10 obras por vez, e o botão "Mostrar mais" traz as próximas 10.

### Novidades

- **Mostrar mais no Explorar:** em Populares, Recentes e nas pesquisas, cada fonte começa com 10 obras e o botão "Mostrar mais" traz mais 10 por clique, sem repetir obra. Na pesquisa em várias fontes, a leva é de 10 títulos. O Prancha só pede outra página à fonte quando falta obra para completar a leva.

## [0.6.2] - 2026-11-09

Uma versão de bastidores: as verificações e a publicação de cada versão ficaram bem mais rápidas, para as correções e novidades chegarem antes.

### Observações

- Nada muda no aplicativo. As verificações automáticas de cada mudança passaram de 7 a 19 minutos para cerca de 4 minutos, sem deixar nenhum teste de fora, e os instaladores passam a ser gerados ao mesmo tempo que as verificações.

## [0.6.1] - 2026-11-09

Uma versão de organização: daqui em diante, toda mudança no Prancha sai como versão nova, com o número que ela pede.

### Observações

- Nada muda no aplicativo. A partir desta versão, cada correção, melhoria ou novidade chega como atualização assim que fica pronta, numerada pelo [versionamento semântico](https://semver.org/lang/pt-BR/): novidades sobem o número do meio, correções sobem o último.

## [0.6.0] - 2026-11-09

Agora o Prancha avisa o que mudou e lembra onde você está em cada capítulo. Há uma central de notificações, cada capítulo mostra se foi lido, está em andamento ou é novo, e o filtro +18 explica o que decidiu e aceita correção.

### Novidades

- **Central de notificações:** um sino no menu lateral mostra as recentes, e a tela Notificações guarda o histórico, com filtros e seleção de várias. Avisa capítulos novos de obras acompanhadas, fontes que falharam ao sincronizar, versão nova do Prancha, downloads concluídos ou com falha, importações com arquivos recusados e HQs com arquivo ausente.
- **Notificações do Windows:** os avisos importantes também aparecem no sistema quando o Prancha está em segundo plano, e clicar neles leva direto ao que mudou. Em Configurações, na categoria Notificações, você escolhe os tipos, desliga os avisos do sistema ou silencia tudo.
- **Progresso por capítulo:** cada capítulo fica Não lido, Lendo, Em andamento ou Lido, sozinho, conforme você lê. Chegar ao fim da última página conclui o capítulo, e sair no meio guarda onde parou.
- **Capítulos novos:** obras acompanhadas mostram quantos capítulos novos chegaram, na biblioteca e em Acompanhando, e cada um tem a marca Novo. O botão **Procurar capítulos novos** em Acompanhando confere todas de uma vez.
- **Classificação +18 com motivo:** cada obra pode ficar como +18, suspeita, livre ou sem informação suficiente, com um selo discreto na capa. Na obra, **Ver motivo ou corrigir** mostra por que ela foi classificada assim e deixa marcar como +18, como livre ou voltar ao automático.
- **Obras suspeitas:** em Plugins, você escolhe se as obras suspeitas ficam escondidas, aparecem com marca ou aparecem normalmente, separado do filtro das confirmadas.

### Melhorias

- Na lista de capítulos, ícones marcam como lido, como não lido ou todos os anteriores como lidos. A dica de cada ícone aparece depois de 2 segundos, com o mouse ou pelo teclado.
- A biblioteca mostra o capítulo e o estado, como "Capítulo 42 · Em andamento", e clicar abre o capítulo no ponto salvo.
- A estrela de Favoritar e o sino de Acompanhar ficam amarelos quando ligados.

### Correções

- **Filtro +18:** gêneros como "Young Adult", "Ecchi" e "Mature" faziam obras livres sumirem como +18, e uma obra marcada como adulta nunca voltava. Agora o título, os títulos alternativos e a descrição também contam, e uma obra sem informação suficiente não passa como livre.

### Observações

- O banco de dados se atualiza sozinho na primeira abertura, e a biblioteca e o progresso são mantidos. O progresso que já existia vira o estado do capítulo, e nenhum capítulo antigo aparece como novo.
- Os capítulos novos chegam ao abrir a obra ou pelo botão em Acompanhando: o Prancha ainda não procura sozinho em segundo plano. A primeira sincronização de uma obra serve de referência e não gera aviso.
- Na primeira abertura, as obras já guardadas são reclassificadas aos poucos, sem travar o app. Até lá, elas seguem a regra do filtro anterior.
- O filtro +18 lê o título, os gêneros e a descrição, não as imagens. A classificação continua sendo a declarada por terceiros e não é garantia.
- As notificações do sistema nunca mostram o nome de uma obra +18.
- Requer Windows 10 ou 11 de 64 bits. Os instaladores não têm assinatura digital, então o Windows SmartScreen pode pedir confirmação.

## [0.5.0] - 2026-11-08

Ficou mais fácil saber onde ler uma obra e achar uma opção. A pesquisa mostra em quais fontes cada obra está, o filtro +18 confere as obras antes de mostrar, e as configurações ganharam categorias e pesquisa.

### Novidades

- **Em quais fontes a obra está:** pesquisando em mais de uma fonte, cada obra aparece uma vez, com as fontes onde ela está, cada uma com a sua capa. Só títulos iguais ficam juntos, e a fonte que falhou aparece como "não respondeu", sem contar como se a obra não estivesse lá.
- **Repositórios recomendados:** Repositórios mostra uma lista curta mantida pelo projeto, só com o que o Prancha adiciona e usa: a demonstração e o Keiyoushi. Adicionar um deles mostra a chave antes de você confiar, como um endereço digitado.
- **Pesquisa nas configurações:** procure pelo que a opção faz, como tema, idioma, atualização ou atalhos, e vá direto até ela.
- **Sugerir melhoria:** em Configurações, na categoria Geral, escreva a ideia no próprio app. O Prancha abre o formulário do GitHub com o texto preenchido, e você confere e envia por lá.

### Melhorias

- As configurações agora são separadas por categoria: Aparência, Leitura, Biblioteca, Armazenamento, Atualizações e Geral.
- Downloads saiu do grupo principal do menu e fica embaixo, antes de Plugins.
- O aviso de verificação anti-robô tem uma mensagem só. Se o site liberar e continuar recusando, **Procurar em outras fontes** vira o caminho principal.

### Correções

- **Filtro +18 nas listas:** nas fontes do Keiyoushi, obras e capas adultas podiam aparecer em populares, recentes e na pesquisa, porque a lista vem sem gêneros. Agora o Prancha consulta os detalhes da obra antes de mostrar e guarda a resposta.
- Nas configurações, a janela inteira rolava e a barra lateral saía do lugar.
- A tela vazia de Repositórios tinha dois botões Adicionar.

### Observações

- Com o filtro +18 ligado, a primeira visita a uma lista do Keiyoushi demora mais, porque cada obra é conferida, e num site lento pode passar de um minuto. As seguintes usam a resposta guardada. Uma fonte que nunca informa gêneros fica vazia com o filtro ligado.
- Título ou gênero que indique sexualização de menores nunca aparece, com o filtro ligado ou desligado. Nada disso é garantia: a classificação é a declarada por terceiros, e o Prancha lê o título e os gêneros, não as imagens.
- Para enviar uma sugestão, é preciso ter uma conta no GitHub. Nada é enviado antes de você confirmar na página.
- O banco de dados se atualiza sozinho na primeira abertura, e a biblioteca e o progresso são mantidos.
- Requer Windows 10 ou 11 de 64 bits. Os instaladores não têm assinatura digital, então o Windows SmartScreen pode pedir confirmação.

## [0.4.0] - 2026-11-03

Agora é clicar e ler, de um capítulo para o outro, sem baixar nada e sem botão de próximo. As obras das fontes entram na biblioteca como as HQs, as fontes viraram um plugin opcional, e obras em tiras têm um modo próprio.

### Novidades

- **Plugins:** uma aba nova, onde você instala as fontes de leitura. Sem o plugin, o menu fica só com o leitor e a biblioteca. Quem já usava extensões continua com ele instalado.
- **Ler sem baixar:** todo capítulo tem o botão Ler. Nada vai para a biblioteca nem para os Downloads, e a obra guarda onde você parou.
- **Um capítulo emenda no outro:** no fim do capítulo, é só continuar rolando ou virando a página. Uma barrinha marca onde começa o seguinte.
- **Modo webtoon:** coluna estreita e contínua, sem espaço entre as imagens. O Prancha reconhece obras em tiras e continua assim nos capítulos seguintes. O modo também pode ser escolhido nas configurações do leitor.
- **Obras na biblioteca:** favorite um mangá, manhwa ou webtoon, ou guarde em uma coleção. Ele aparece no Início, em Minha biblioteca, em Favoritos e em Continuar lendo, mostrando onde você parou, com o mesmo menu das HQs.
- **Repositórios do Keiyoushi:** cole o link em Repositórios e instale as extensões. Elas rodam pelo Suwayomi-Server, baixado na primeira instalação.
- **Filtro +18:** fica em Plugins e começa ligado. Com ele, obras, fontes e extensões adultas ou sem classificação não aparecem em tela nenhuma, e as obras do Keiyoushi são conferidas pelos gêneros que a fonte informa. Para desligar, você confirma ter 18 anos.
- **Sites com verificação anti-robô:** o botão Verificar no site abre uma janela do próprio site. Você passa pela verificação, a janela fecha, e o Prancha tenta de novo.

### Melhorias

- Na rolagem vertical, as setas e o espaço já funcionam sem clicar na página antes, e chegar ao fim da rolagem conta como ter lido a última página.

### Observações

- As extensões do Keiyoushi rodam **sem o isolamento do Prancha**: têm acesso aos seus arquivos e à internet, como qualquer programa, e a assinatura de cada pacote não é conferida. O Prancha avisa antes de adicionar o repositório e antes de instalar. Só instale as de quem você confia.
- A primeira instalação de uma dessas extensões baixa 343 MB e ocupa 229 MB no disco. Depois do primeiro uso, são cerca de 500 MB de memória enquanto o Prancha estiver aberto. Remover o plugin para o programa, mas mantém os arquivos.
- Fontes que dependem de um navegador embutido ou de login mostram um erro.
- Quem passa pela verificação anti-robô é você: o Prancha não responde por ninguém. O site pode recusar mesmo assim, e a passagem reinicia o servidor das fontes, então um download em andamento pode falhar e pedir nova tentativa.
- A classificação +18 é a que cada repositório informa, e pode falhar. O que mistura conteúdo ou não informa conta como +18: com o filtro ligado, do Keiyoushi aparecem 564 das 1448 extensões em 2026-11-02. Numa fonte marcada como segura, a obra só é reconhecida como +18 pelos gêneros, que nem sempre vêm na lista: ela pode aparecer em Explorar até ser aberta. A confirmação de idade é só uma declaração. Capítulos já baixados de uma fonte +18 continuam na biblioteca, como qualquer arquivo.
- Só o formato do Keiyoushi, com `repo.json` e `index.json`, é aceito. Outros repositórios do Mihon continuam recebendo a mensagem de incompatibilidade.
- Reconhecer uma obra em tiras é uma estimativa. Se errar, troque o modo no leitor, e a escolha fica guardada para a obra.
- Quem está na 0.1.x precisa instalar esta versão por cima uma vez. Da 0.2.0 em diante, o Prancha avisa ao abrir. A biblioteca e o progresso são mantidos, e o banco de dados se atualiza sozinho na primeira abertura.
- Requer Windows 10 ou 11 de 64 bits. Os instaladores não têm assinatura digital, então o Windows SmartScreen pode pedir confirmação.

## [0.3.0] - 2026-11-02

Chegam as extensões: você adiciona os repositórios em que confia, pesquisa em Explorar e baixa capítulos direto para a biblioteca.

### Novidades

- **Repositórios:** adicione um repositório pelo endereço e confira a chave antes de confiar. O catálogo é assinado, e uma troca de chave nunca é aceita sem a sua confirmação.
- **Extensões:** veja as permissões antes de instalar. Cada extensão roda em WebAssembly isolado e só acessa os endereços que declarou, sem tocar nos seus arquivos nem nos outros dados do aplicativo.
- **Explorar:** pesquise em todas as fontes ao mesmo tempo e veja populares e recentes. Uma fonte lenta ou fora do ar mostra o próprio erro sem atrapalhar as outras.
- **Downloads:** baixe um capítulo, os selecionados ou todos, com pausa, retomada, cancelamento e nova tentativa.
- **Na mesma biblioteca:** o capítulo baixado vira um CBZ comum, com capa, progresso e coleções, e abre no leitor de sempre, mesmo sem internet.
- **Acompanhar:** guarde uma obra em Explorar sem baixar nada. Com a fonte fora do ar, a página da obra mostra o último conhecido.

### Correções

- Ao trocar o arquivo de um PDF, os Detalhes não mostram mais 0 páginas enquanto o número é desconhecido: o campo fica vazio.
- O menu das configurações agora acompanha a rolagem. Antes, o destaque só mudava ao clicar nele.

### Observações

- O Prancha não vem com nenhuma fonte de leitura. Por enquanto, o projeto só publica a extensão de demonstração, com obras originais criadas para testar o fluxo. O endereço está em `docs/extensions/README.md`, no repositório do projeto.
- Até aqui, o fluxo foi testado só com essa demonstração: nenhuma extensão foi testada ainda com um site de terceiros.
- Extensões são código de terceiros, e o conteúdo que mostram é responsabilidade de quem as publica. Só adicione repositórios em que você confia.
- Conteúdo adulto não aparece: fontes adultas ou sem classificação ficam desabilitadas. A classificação é a declarada por quem publica.
- Repositórios do Mihon são reconhecidos e recusados, porque o Prancha não executa APKs.
- Quem está na 0.1.x precisa instalar esta versão por cima uma vez. Da 0.2.0 em diante, o Prancha avisa ao abrir. A biblioteca e o progresso são mantidos, e o banco de dados se atualiza sozinho na primeira abertura.
- Requer Windows 10 ou 11 de 64 bits. Os instaladores não têm assinatura digital, então o Windows SmartScreen pode pedir confirmação.

## [0.2.0] - 2026-11-02

O Prancha agora avisa quando há versão nova e se atualiza sem sair do aplicativo, sempre com a sua confirmação.

### Novidades

- **Atualização automática:** ao abrir, o Prancha procura uma versão nova em segundo plano, sem atrapalhar o uso. Se houver, ele pergunta antes: "Atualizar agora" ou "Depois".
- **Indicador discreto:** quem escolhe "Depois" continua usando normalmente e vê a versão disponível no menu lateral. Um clique reabre a janela.
- **Instalação conferida:** o pacote só é instalado depois de confirmar a assinatura, o SHA-256 e a origem nas releases oficiais. O aplicativo fecha e abre de novo sozinho.
- **Novidades depois de atualizar:** uma janela mostra o que mudou na versão instalada, uma vez só e mesmo sem internet.
- **Seção Atualizações nas configurações:** versão instalada, data da última atualização, verificação manual e notas das versões anteriores.

### Observações

- Esta é a primeira versão com atualizador: quem está na 0.1.x precisa instalar a 0.2.0 por cima uma vez. A biblioteca e o progresso são mantidos.
- Ao abrir, o Prancha consulta as releases no GitHub. Sem internet, ele abre e funciona normalmente.
- Requer Windows 10 ou 11 de 64 bits. Os instaladores não têm assinatura digital, então o Windows SmartScreen pode pedir confirmação.

## [0.1.2] - 2026-11-01

Chega a Leitura Guiada: a página fica inteira na tela e cada balão salta para fora, maior, na ordem de leitura.

### Novidades

- **Leitura Guiada:** abra pelo botão na barra do leitor ou pela tecla `G`. A página fica parada e inteira, e cada balão sai dela maior e com o formato real, sem zoom na arte.
- **Detecção no próprio computador:** balões, legendas e caixas de narração são encontrados sem internet e sem serviço externo. Páginas sem texto são reconhecidas e seguem normalmente.
- **Ordem de leitura:** segue os quadros da página e respeita a direção escolhida no leitor, esquerda→direita ou direita→esquerda.
- **Navegação:** botões Anterior e Próximo, setas, `Espaço` e `Enter` para avançar, `Esc` para sair, e também toque e mouse. No último balão, a página mostra a conclusão e oferece seguir para a próxima ou rever o balão.
- **Correção manual:** em "Corrigir regiões" dá para adicionar, redimensionar e apagar regiões, mudar o tipo e a ordem. As correções ficam guardadas à parte e podem ser desfeitas para voltar à detecção automática.

### Melhorias

- A análise de cada página fica guardada: ao voltar a uma página, os balões aparecem na hora, e a próxima página já fica preparada.
- Ao sair da Leitura Guiada, o leitor comum continua na mesma página.

### Observações

- Ao atualizar de uma versão anterior, a biblioteca e o progresso são mantidos. O banco de dados se atualiza sozinho na primeira abertura.
- Limites conhecidos da detecção: texto branco direto sobre a arte, sem balão, pode não ser encontrado; balões ligados por uma emenda larga podem virar uma região só; o tipo do balão às vezes vem errado; e o balão ampliado cobre os vizinhos enquanto está ativo.
- A detecção foi testada com páginas reais de quadrinhos ocidentais. Mangás reais ainda não foram testados: a leitura da direita para a esquerda só foi conferida com páginas ocidentais espelhadas.
- Requer Windows 10 ou 11 de 64 bits. Os instaladores não têm assinatura digital, então o Windows SmartScreen pode pedir confirmação.

## [0.1.1] - 2026-10-20

Ajustes no leitor pedidos depois do primeiro uso: configurações mais simples e um índice de páginas que respeita a rolagem.

### Melhorias

- Nas configurações de leitura, "Modo de página" e "Direção de leitura" agora são menus: só a escolha atual fica visível.

### Correções

- A rolagem do índice de páginas não é mais puxada de volta para a página atual a cada movimento do mouse.

### Observações

- Ao atualizar da 0.1.0, a biblioteca e o progresso são mantidos.
- Requer Windows 10 ou 11 de 64 bits. Os instaladores não têm assinatura digital, então o Windows SmartScreen pode pedir confirmação.

## [0.1.0] - 2026-10-20

Primeira versão do Prancha: leitor e organizador local de quadrinhos, mangás e graphic novels, sem conta, sem internet e sem assinatura.

### Novidades

- **Formatos:** CBZ, CBR, CB7, CBT, PDF e pastas com imagens.
- **Biblioteca:** capas automáticas, pesquisa sem acentos, filtros, ordenação, grade ou lista, favoritos e coleções.
- **Leitor:** página única, dupla e rolagem vertical; ajuste à página, à largura e à altura; zoom; direita→esquerda; tela cheia; índice de páginas e atalhos configuráveis.
- **Progresso:** salvo automaticamente, para retomar de onde parou.
- **Tutorial** de primeira execução, com importação real de uma HQ.
- **Temas** claro e escuro, com a interface em português do Brasil.

### Observações

- Requer Windows 10 ou 11 de 64 bits. Os instaladores não têm assinatura digital, então o Windows SmartScreen pode pedir confirmação.
