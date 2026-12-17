# Compatibilidade com o Mihon

**Repositórios do Mihon no formato do Keiyoushi funcionam, sem o isolamento do Prancha.** Cole o endereço em **Repositórios** e siga o mesmo caminho de qualquer outro repositório:

```text
https://github.com/keiyoushi/extensions/raw/repo/index.pb
```

Também vale a pasta (`https://raw.githubusercontent.com/keiyoushi/extensions/repo`). Endereços antigos que terminam em `repo.json` ou `index.min.json` levam à loja `index.pb` da mesma pasta, desde que ela anuncie a mesma chave.

A decisão e as alternativas estão na [ADR 0002](../adr/0002-repositorios-do-mihon-pelo-suwayomi.md).

## O que acontece por baixo

1. O Prancha lê a loja (`index.pb`) e mostra o nome, a quantidade de extensões e a impressão digital.
2. Na primeira instalação, ele baixa o [Suwayomi-Server](https://github.com/Suwayomi/Suwayomi-Server), um programa de terceiros com o próprio Java, de 343 MB. Depois de conferir o SHA-256, guarda só o que usa: 229 MB, em `suwayomi/` dentro da pasta de dados.
3. O Suwayomi instala e executa a extensão em um processo separado, só em `127.0.0.1`, com porta e senha novas a cada início. Ele fecha junto com o Prancha.
4. As fontes aparecem em Explorar, e os capítulos abrem direto, sem baixar. O que você baixar vira CBZ na biblioteca, como nas outras extensões, e abre sem internet e sem o Suwayomi.
5. Remover o plugin **Fontes de leitura** para o Suwayomi na hora, mas não apaga os 229 MB nem as extensões, para que tudo volte igual se você instalar de novo.

## No Android

No celular não há Suwayomi: as extensões do Mihon são APKs do Android, e o próprio Prancha as carrega, como o Mihon faz.

1. O Prancha baixa o APK que o `index.json` anuncia (`apkUrl`) e confere, antes de rodar qualquer código dele, que é uma extensão do Mihon com o nome do índice, numa versão da API que o app tem (1.4 a 1.6) e assinada pelo certificado cuja impressão digital o repositório anuncia.
2. O APK fica na pasta do app, só para leitura, e roda dentro do Prancha sobre a mesma API que o Mihon oferece. O código dessa API foi copiado do Mihon e está em `apps/android/src-tauri/gen/android/app/src/main/java/eu/kanade/tachiyomi`, com o que mudou anotado ali.
3. Sem isolamento, como no Windows: a extensão tem acesso aos dados do app e à internet.
4. As obras, os capítulos e as imagens guardam o endereço que a extensão deu, com o número da fonte na frente (`<fonte>:<endereço>`), e não o identificador interno do Suwayomi.
5. **Verificar no site** abre o site numa tela do app, com o navegador do sistema que as extensões usam. A tela fecha sozinha quando o site libera, ou com **Pronto**, e não há cookies para entregar a ninguém depois.

## O que muda em relação às extensões do Prancha

| | Extensão do Prancha | Extensão do Mihon |
|---|---|---|
| Pacote | Componente WebAssembly | `.jar` executado pelo Suwayomi |
| Acesso | Só as funções do [contrato](EXTENSION_API.md) | **Sem isolamento:** seus arquivos e a internet, como qualquer programa |
| Rede | Só os hosts declarados, pelo Prancha | Livre, feita pela própria extensão |
| Assinatura | Ed25519 do índice e de cada pacote, conferida pelo Prancha | **Nenhuma conferência de pacote.** O Prancha só garante que o repositório continua anunciando a chave aprovada |
| Conteúdo adulto | Declarado por quem publica, só como informação | Também declarado por quem publica, só como informação |
| Memória | Pequena, por chamada | Cerca de 500 MB enquanto o Prancha estiver aberto, depois do primeiro uso |

Por isso, só instale uma extensão do Mihon se confiar em quem a publica. O Prancha avisa antes de adicionar o repositório e antes de instalar.

## Formatos de página

Páginas em JPEG, PNG, WebP, GIF, BMP e AVIF abrem no leitor e entram nos downloads. O Prancha confere cada imagem antes de mostrar ou guardar. AVIF é conferido pelas dimensões que o próprio arquivo declara, sem decodificar, porque quem exibe é o WebView2. Um capítulo baixado com páginas AVIF vira um CBZ com arquivos `.avif`: abre no Prancha, mas leitores externos antigos podem não abrir. Como o Prancha não decodifica AVIF, a capa desses capítulos na biblioteca é a substituta.

## Funções do Android que o Suwayomi não tem

O Suwayomi imita no computador só uma parte das bibliotecas do Android. O resto vem como "casca": um método que, chamado, lança `RuntimeException("Stub!")`. Uma extensão que usa uma dessas funções falha com a mensagem "Esta extensão usa uma função do Android que o componente das extensões não tem no computador (…). O erro do componente foi: Stub!".

O Prancha completa as que já fizeram falta, num jar pequeno colocado antes do Suwayomi no classpath (`prancha-compat.jar`, na pasta do componente):

| Classe | Por quê | Desde |
|---|---|---|
| `android.os.LocaleList` | A ToonLivre 1.6.91 chama `LocaleList.getDefault()` para montar o cabeçalho `Accept-Language` de cada pedido. A lista vem do idioma do sistema. | 0.14.2 |

O código está em `src-tauri/suwayomi-compat/src`, escrito para o Prancha com a mesma API pública da casca. `node scripts/build-suwayomi-compat.mjs` gera o jar de novo (precisa de um JDK 17 ou mais novo); o mesmo código gera sempre o mesmo arquivo.

## O que não funciona

- **Fontes que dependem de um navegador embutido** falham com um erro.
- **Login:** o Prancha não oferece onde informar conta nem preferências da extensão.
- **Repositórios antigos sem loja v2** (só `index.min.json`, ou um `repo.json` sem `index_v2`) e sem chave válida continuam recebendo a mensagem abaixo, e endereços de `.apk` também:

> Este repositório distribui extensões para Mihon e não possui pacotes compatíveis com o Prancha.

## Sites com verificação anti-robô

Alguns sites respondem com uma verificação (Cloudflare, por exemplo). O Prancha não responde a ela por ninguém. O erro vem com o botão **Verificar no site**, que abre o próprio site em uma janela:

1. Você passa pela verificação, se ela aparecer.
2. A janela fecha sozinha quando o site libera, ou quando você fecha.
3. O Prancha entrega ao servidor das fontes os cookies que o site deu e tenta de novo.

A janela é anônima e não alcança nada do Prancha. Ela se apresenta com o mesmo navegador que o servidor declara, porque a liberação de um site vale só para o navegador que passou por ela.

A liberação expira, e aí é só verificar de novo. O site também pode recusar mesmo depois de liberar, porque nem tudo que ele confere é igual entre a janela e o servidor. Em 2026-11-03 foi o que aconteceu com a Lycan Toons, e o Prancha avisa quando isso acontece. A passagem reinicia o servidor, então um download em andamento pode falhar e pedir nova tentativa.

- **No Windows, APKs não são executados.** O que roda é o `.jar` publicado na loja (`jarUrl`, campo 501 do Suwayomi). No Android, o app carrega o `.apk` (`apkUrl`) da mesma loja.

## Formato de um repositório Keiyoushi

Verificado em 2026-12-17, no branch `repo` de `keiyoushi/extensions`. Em 16/12/2026 o Keiyoushi apagou o `repo.json` (commit 37b9fa6) e o `index.min.json` (commit a52583d). Ficaram:

- `index.pb`: a "loja de extensões" v2 do Mihon, em protobuf comprimido com gzip (cerca de 128 KB, 873 KB descomprimido, 1731 extensões).
- `index.json`: a mesma loja em JSON (cerca de 1,8 MB).

Campos da loja (`NetworkExtensionStore` do Mihon): `name` (1), `badgeLabel` (2), `signingKey` (3), `contact` (4), `iconUrl` (5) e a lista, que vem dentro (`extensionList`, 101) ou em outro arquivo (`extensionListUrl`, 102). Cada extensão tem `name`, `packageName`, `resources` (`apkUrl`, `iconUrl` e o `jarUrl`, 501, do Suwayomi), `extensionLib`, `versionCode`, `versionName`, `contentWarning` e `sources` (`id`, `name`, `language`, `homeUrl`).

Como o Mihon, o Prancha decide o formato pelo primeiro byte depois de descomprimir: `{` é JSON, o resto é protobuf. O limite de 8 MiB vale para o arquivo baixado e de novo para o descomprimido. Um `repo.json` legado que ainda exista é seguido até a loja que ele aponta em `index_v2`.

| | Keiyoushi | Prancha |
|---|---|---|
| Manifesto | A própria loja (`index.pb`) | `prancha-repo.json` |
| Índice | Lista dentro da loja | `prancha-index.json` |
| Pacote | `.jar` e `.apk` | `.wasm`, com `.sig` |
| Identificador | `packageName` | `id` |
| Classificação | `contentWarning` | `contentRating` e, por fonte, `rating` |
| Capacidades declaradas | Não há | `capabilities`, com `allowedHosts` |
| Chave | Impressão digital da chave que assina os APKs (`signingKey`) | Chave pública Ed25519 no manifesto |

### Como o endereço é reconhecido

O endereço é tratado como Mihon quando termina em `.apk`, `/index.pb`, `/repo.json` ou `/index.min.json`, quando o conteúdo é gzip ou uma loja (`signingKey` com a lista, sem `schemaVersion`), quando o JSON tem `meta.name` sem `schemaVersion`, ou quando é uma lista com `pkg` e `apk`. Um endereço-base sem `prancha-repo.json` é testado com `index.pb` e depois `repo.json`.

### Endereço guardado por versões antigas

O Prancha até a 0.14.0 guardava o endereço do `repo.json`. Depois que ele foi apagado, o GitHub responde HTTP 404 com uma página HTML de uns 220 KB, e o Prancha mostrava "O arquivo é maior que o limite permitido." no lugar do 404. Na instalação, o Suwayomi recebia o mesmo endereço e respondia "HTTP error 404".

Agora, na sincronização, um `repo.json` ou `index.min.json` que responda 404 leva à loja `index.pb` da mesma pasta. A chave fixada é conferida antes: se for outra, nada muda até a revisão da pessoa. Com tudo certo, o endereço guardado passa a ser o da loja. A instalação de uma extensão do Mihon sincroniza antes quando o endereço ainda é o antigo ou a última sincronização falhou, e registra a versão que o Suwayomi de fato instalou.

## Portar uma fonte

Uma fonte do Mihon também pode ser reescrita como extensão do Prancha e ganhar o isolamento, já que a lógica de "como consultar este site" é parecida:

| Mihon | Prancha |
|---|---|
| `getPopularManga` | `popular` |
| `getLatestUpdates` | `latest` |
| `getSearchManga` | `search` |
| `getMangaDetails` | `details` |
| `getChapterList` | `chapters` |
| `getPageList` | `pages` |

Verifique a licença do código original e se o site permite esse acesso. Fontes que dependem de login, cookies de sessão ou execução de JavaScript no navegador não funcionam: a API 1 não tem esses recursos.
