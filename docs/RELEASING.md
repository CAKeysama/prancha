# Como publicar uma versão

## Canais

O código passa por três branches, um depois do outro:

| Branch | Para quê | O que publica |
|---|---|---|
| `main` | Onde o código é montado. Todo PR entra aqui, com a versão e as notas | Nada |
| `early-access` | Prévia para testar antes de todo mundo | Pré-lançamento `vX.Y.Z-ea.N`, que chega sozinho a quem ligou o **Early Access** nas configurações do aplicativo |
| `live` | A versão oficial | Release `vX.Y.Z`, que os aplicativos instalados baixam sozinhos, a página de downloads e o site |

O código anda de um branch para o seguinte pelo workflow **Promover** (aba Actions → Promover → Run workflow), escolhendo o destino:

- **early-access** recebe o commit atual da `main` e publica a prévia `vX.Y.Z-ea.N`, com X.Y.Z a versão da `main` e N o número da prévia dessa versão (1, 2, 3...).
- **live** recebe o commit atual do `early-access` e publica a versão oficial `vX.Y.Z`.

Promover é um avanço rápido (fast-forward): o destino passa a apontar para o mesmo commit da origem, sem commit de merge. Só vai adiante um commit que já passou nas verificações, e por isso a publicação não as repete. Pela linha de comando, o mesmo é `git push origin main:early-access` ou `git push origin early-access:live`.

## Numeração

Todo PR que entra na `main` traz uma versão nova, que sai como prévia no `early-access` e como oficial no `live`. O Prancha segue o [versionamento semântico](https://semver.org/lang/pt-BR/), no formato `vMAJOR.MINOR.PATCH`, e quem decide qual parte sobe são os rótulos dos commits:

| Parte | Quando sobe | Rótulo do commit | Exemplo |
|---|---|---|---|
| `MAJOR` | Mudanças incompatíveis: o que já existia deixa de funcionar ou muda muito, e a pessoa precisa se adaptar | `!` depois do tipo (`feat!:`, `refactor!:`) ou uma linha `BREAKING CHANGE: ...` no corpo | uma biblioteca que não abre mais na versão antiga: 2.5.1 → 3.0.0 |
| `MINOR` | Funcionalidades novas, com tudo o que já existia funcionando igual | `feat:` | um novo modo de leitura: 2.4.1 → 2.5.0 |
| `PATCH` | Correções, ajustes internos e de segurança, sem recurso novo e sem quebrar nada | `fix:`, `perf:`, `refactor:`, `style:`, `test:`, `docs:`, `build:`, `ci:`, `chore:`, `revert:`, `site:` | índice de páginas que perdia a rolagem: 2.5.0 → 2.5.1 |

Vale o maior rótulo entre os commits do PR: um PR com um `feat:` e três `fix:` é uma `MINOR`.

### Como rotular um commit

A primeira linha é `tipo: descrição` ou `tipo(área): descrição`, em minúsculas, com espaço depois dos dois-pontos:

```text
feat(leitura): marca capítulos novos na biblioteca
fix: o filtro +18 escondia obras livres
refactor!: guarda o progresso numa tabela nova

BREAKING CHANGE: a biblioteca da 2.x precisa ser importada de novo.
```

Escolha pelo que muda para quem usa o Prancha: um recurso novo é `feat`, mesmo que também corrija algo; mexer só por dentro, sem mudar o que a pessoa vê, é `refactor` ou `chore`. O título do PR segue o mesmo formato. Commits de merge não contam.

O workflow `versao.yml` confere tudo isso em cada PR e não deixa uma `MINOR` sair como `PATCH`.

## Passo a passo

Todo PR traz a própria versão. Com os commits já feitos e a `main` trazida para o branch:

1. **Suba a versão** com `npm run version:bump`. O script lê os commits desde a `main`, calcula a versão e a troca nos cinco arquivos que a guardam (`package.json`, `package-lock.json`, `apps/desktop/src-tauri/tauri.conf.json`, `Cargo.toml` e `Cargo.lock`), e abre a entrada no `CHANGELOG.md`. Faça o commit como `chore(release): versão X.Y.Z`. Se as dependências mudaram, rode `npm run licenses`, porque a tela de licenças do app sai desse arquivo.
2. **Escreva as notas** na entrada aberta no topo do `CHANGELOG.md`, no formato `## [X.Y.Z] - AAAA-MM-DD`, com um resumo e as seções `Novidades`, `Melhorias`, `Correções` e `Observações` (só as que tiverem conteúdo, apague as vazias). Cada item ocupa uma linha. `npm run version:check` confere tudo antes do push.
3. **Rode localmente** o que precisa de páginas reais e da janela do app:

   ```bash
   npm run e2e:build
   npm run test:e2e
   cargo test --release -p prancha-core --test guided -- --test-threads=1
   npm run test:update -- --build
   ```

4. **Abra o pull request com a mudança, a versão e as notas**, para a `main`.
5. **Traga a `main` para o branch logo antes do merge.** Se outro PR entrou antes e já usou a versão, a verificação fica vermelha: rode `npm run version:bump` de novo, que passa as notas para a versão seguinte.
6. **Promova** para o `early-access` quando quiser uma prévia, e para o `live` quando a prévia estiver boa.

Várias versões podem entrar na `main` entre duas versões oficiais (0.15.0, 0.15.1, 0.16.0...). O `live` publica a mais nova, e as notas dela reúnem as das versões que ficaram no meio, que não saíram sozinhas. As notas de uma prévia mostram o que ela traz em relação à última versão oficial.

### Correção urgente

O caminho normal é o mesmo: PR na `main`, promover para o `early-access` e logo para o `live`. A promoção para o `live` não precisa esperar a prévia terminar de publicar.

Se a `main` tiver coisas que ainda não podem sair, abra o PR da correção direto para o `live` (com a versão e as notas). O merge publica, e as verificações rodam de novo na publicação, porque esse commit não passou pela `main`. Depois, leve o `live` para a `main` num PR: até isso acontecer, o **Promover** recusa avançar o `live`, porque ele tem um commit que a `main` não tem.

## O que acontece sozinho

| Workflow | Quando roda | O que faz |
|---|---|---|
| `ci.yml` | Push na `main` e pull requests | Tipos, lint, build do frontend, testes de interface e do backend |
| `versao.yml` | Pull requests e push na `main` | No PR, confere o título, o rótulo de cada commit, se a versão é a que os rótulos pedem nos cinco arquivos e se a entrada do changelog está preenchida. Na `main`, fica vermelho se algo entrou sem versão nova |
| `promover.yml` | À mão, na aba Actions | Confere que o commit passou nas verificações e avança o `early-access` (da `main`) ou o `live` (do `early-access`) |
| `release.yml` | Push no `early-access` ou no `live` | Decide o número (prévia ou oficial), repete as verificações só se o commit não passou por elas, gera e assina os instaladores e o APK do Android, calcula os SHA-256, gera o `latest.json`, cria a tag e publica a release com as notas do changelog |
| `pages.yml` | Fim do `release.yml` no `live`, ou mudança no site ou nos scripts das páginas | Regenera e publica a página de downloads no GitHub Pages e o site oficial na Vercel, com a versão, os links e os SHA-256 da release mais recente |

Se qualquer verificação ou build falhar, nada é publicado e o site continua na versão anterior. Corrija na `main` e promova de novo: como a tag só nasce junto com a release, a mesma versão é tentada de novo. Para tentar outra vez o mesmo commit (uma falha do GitHub, por exemplo), use **Re-run all jobs** na execução do **Publicar versão**.

### Promoções seguidas

Cada promoção publica a sua versão por conta própria, mesmo com outra ainda saindo: o `release.yml` tem uma fila por commit, e nenhuma execução cancela a de outra. As publicações correm em paralelo e podem terminar fora de ordem, por isso a release marcada como a mais recente, que é a que os aplicativos instalados baixam, é sempre a maior versão oficial publicada, conferida no fim de cada publicação. Uma prévia nunca é marcada como a mais recente.

O que impede duas mudanças de usarem a mesma versão é o PR: a verificação **Versão** recusa uma versão já publicada ou menor que a última publicada, e dois PRs que mudam a versão dão conflito nos mesmos arquivos. Se o `live` receber uma versão que já tem tag em outro commit, o `release.yml` fica vermelho em vez de pular em silêncio: suba a versão na `main` com `npm run version:bump` e promova de novo. O `early-access` também recusa uma versão que já saiu como oficial.

A página de downloads pode ser publicada duas vezes seguidas, por um merge que muda o site e pelo fim do `release.yml`. O GitHub recusa uma publicação enquanto a anterior ainda termina, então o `pages.yml` espera e tenta de novo, até três vezes, antes de ficar vermelho. Se ainda assim falhar, rode o workflow de novo com `gh workflow run pages.yml --ref main`, e não com **Re-run failed jobs**: a nova tentativa sobe um segundo artefato `github-pages` na mesma execução, e o `deploy-pages` recusa.

Depois de editar uma release à mão, atualize as páginas com `gh workflow run pages.yml --ref main`.

Para ensaiar sem publicar nada, rode o `release.yml` à mão, sem marcar **publicar**, em qualquer branch: na aba Actions ou com `gh workflow run release.yml --ref <branch>`. Os instaladores ficam guardados como artefato da execução.

#### O instalador do Windows

A janela do instalador e do desinstalador é do Prancha, não a do NSIS. Ela fica em `apps/desktop/src-tauri/installer/`:

- `installer.nsi` é o modelo do Tauri com as páginas trocadas. O que instala, registra e remove continua igual ao original. Ao atualizar o `@tauri-apps/cli`, leve para cá o que mudou no original: um teste falha enquanto o número da versão no topo do arquivo for outro.
- `ui.nsh` desenha as telas com o GDI+ do Windows, sem imagens prontas: servem para qualquer escala de tela e seguem o tema claro ou escuro do Windows. As cores repetem as de `apps/desktop/src/styles/index.css`.
- `Regular.ttf` e `SemiBold.ttf` são a Hanken Grotesk do aplicativo em dois pesos fixos, porque o GDI+ não lê WOFF2 nem fontes variáveis.

O atualizador do aplicativo usa o mesmo instalador sem perguntas: mostra só o progresso. Se algo falha, a última tela diz o motivo e oferece tentar de novo. O `scripts/installer-smoke.ps1` instala, atualiza e desinstala no CI, e guarda as capturas no artefato `instalador-telas`.

O ícone do instalador do Windows é o do Prancha com o símbolo de download. Os desenhos são `assets/installer-icon.svg` e `assets/installer-icon-small.svg` (16 e 24 px): mudou um deles, rode `node scripts/installer-icon.mjs` para refazer o `installer.ico`. O desinstalador usa o ícone do aplicativo. O `.msi` mostra sempre o ícone do Windows Installer, que o Windows não deixa trocar.

### Uma prévia instalada

A prévia é um pré-lançamento: o GitHub não a considera a mais recente, então quem não pediu não a recebe. Para receber, a pessoa liga **Configurações → Atualizações → Early Access**, no PC ou no Android. A opção vale para aquele aparelho, e o aplicativo passa a oferecer a versão mais nova entre as prévias e as oficiais. Também dá para baixar o instalador ou o APK na página da release e instalar por cima.

O aplicativo e o instalador mostram o número da prévia (0.15.0-ea.2); o MSI, que só aceita números, mostra 0.15.0.2. Quando a versão oficial sair, quem está na prévia recebe a atualização normalmente, porque 0.15.0 é maior que 0.15.0-ea.2. Quem desliga o Early Access continua na prévia instalada até sair uma versão oficial mais nova: o Prancha não volta para uma versão anterior.

## Proteção dos branches

`main`, `early-access` e `live` exigem a verificação **Tipos, lint, testes e backend** e não aceitam push forçado nem exclusão (Settings → Branches). Assim, nada chega a um canal sem ter passado nos testes, e o histórico publicado não é reescrito.

## Tempo de espera

O que deixa as actions rápidas, para não perder sem querer:

- **Windows num Dev Drive.** Os jobs no Windows copiam o código para um Dev Drive (ReFS, com o antivírus em modo de desempenho) e compilam lá.
- **O job do Rust não instala o `node_modules`.** O frontend de produção é gerado e conferido no Linux; o Tauri só precisa que a pasta `dist` exista para compilar os testes.
- **Linux.** Os testes do backend e os pacotes de teste (AppImage e `.deb`) saem em jobs próprios no Ubuntu 22.04, em paralelo com os do Windows. Os pacotes ficam no artefato `prancha-linux` e não são publicados.
- **Caches.** O `node_modules` inteiro (pela versão exata do `package-lock.json`), as dependências do Rust (só na `main`, que os PRs leem) e o target das extensões de exemplo, com o código delas, que quase nunca muda.
- **Sem rede no cargo.** O índice do crates.io vem do cache; só baixa quando uma dependência muda.
- **Testes em paralelo.** Compila uma vez e roda os três conjuntos de testes do backend ao mesmo tempo, ligados pelo `rust-lld`.
- **LTO thin no instalador.** O `profile.release` usa `lto = "thin"` com as 16 unidades de compilação padrão: o build usa todos os núcleos. O LTO completo com uma unidade só levava uns 12 min.
- **Sem repetir o que já passou.** A publicação não refaz as verificações de um commit que já passou por elas, e a página de downloads só é gerada quando sai uma versão oficial ou o site muda.

## Configuração feita uma vez

Ficam em **Settings → Secrets and variables → Actions** do repositório. Nada disso vai para arquivos do projeto.

| Nome | Tipo | Para quê |
|---|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` e `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Segredo | Assinar as atualizações. Ver abaixo. |
| `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` e `ANDROID_KEY_PASSWORD` | Segredo | Assinar o APK do Android. Ver [Chave do APK do Android](#chave-do-apk-do-android). Sem eles, a versão sai só para o Windows, com um aviso na execução. |
| `RELEASE_TOKEN` | Segredo | Publicar a release e a tag na conta CAKeysama e avançar os branches no **Promover**. É um [token fine-grained](https://github.com/settings/personal-access-tokens/new) só deste repositório, com **Contents: Read and write** e **Workflows: Read and write** (o GitHub exige a segunda para um push que muda arquivos de `.github/workflows`). Sem ele, ou vencido, a release sai como `github-actions[bot]`, com um aviso na execução, e o **Promover** só consegue avançar promoções que não mudam workflows. |
| `VERCEL_TOKEN` | Segredo | Publicar o site oficial. É um [token da Vercel](https://vercel.com/account/tokens) com acesso ao projeto `prancha`. |
| `MAL_CLIENT_ID` | Variável | O identificador do aplicativo no [MyAnimeList](MYANIMELIST.md#configuração-feita-uma-vez). É público (aparece no endereço de autorização) e entra nos instaladores na compilação. Sem ele (ou fora do formato), a publicação falha antes de compilar; o ensaio manual compila mesmo assim, com a integração escondida. |
| `VERCEL_ORG_ID` e `VERCEL_PROJECT_ID` | Variável | Qual projeto da Vercel recebe o site: são o `orgId` e o `projectId` de `site/.vercel/project.json`. Sem elas, o job do site fica de fora. |

Na Vercel, em **Settings → Environment Variables** do projeto `prancha`, fica uma variável opcional:

| Nome | Para quê |
|---|---|
| `GITHUB_TOKEN` | Consultas da página [Visão geral](METRICAS_DO_PROJETO.md) à API do GitHub. É um token fine-grained só deste repositório, com **Actions: Read-only**. Sem ele, a página funciona com o limite público e sem separar a espera da execução do CI. Nunca vai para o navegador nem para o app. |

Para cadastrar um segredo, rode `gh secret set NOME --repo CAKeysama/prancha` e cole o valor quando ele pedir.

## Chave de assinatura das atualizações

O aplicativo só instala um pacote assinado com esta chave. A parte pública está em `apps/desktop/src-tauri/tauri.conf.json`. A parte privada e a senha ficam fora do repositório, em `%USERPROFILE%\.tauri\`, e no GitHub como os segredos `TAURI_SIGNING_PRIVATE_KEY` e `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.

Guarde uma cópia da chave e da senha em lugar seguro. **Sem elas, quem já instalou o Prancha nunca mais recebe atualizações** e precisa instalar a versão nova à mão, porque o aplicativo recusa qualquer outra chave.

Sem os segredos, o `release.yml` falha na compilação e nada é publicado. Para gerar os instaladores no seu computador, defina as duas variáveis no terminal antes de `npm run tauri build`.

## Chave do APK do Android

O Android só instala uma atualização assinada com a mesma chave do app que já está no celular. Por isso a chave do APK é
uma só, para sempre: **sem ela, quem instalou o Prancha no Android precisa desinstalar (perdendo a biblioteca do app) para
instalar uma versão assinada com outra chave.** Guarde o arquivo e as senhas em lugar seguro, fora do repositório.

Para criar a chave uma vez (o `keytool` vem com o JDK do Android Studio):

```bash
keytool -genkeypair -v -keystore prancha-android.jks -alias prancha -keyalg RSA -keysize 4096 -validity 36500
```

Depois, cadastre os quatro segredos (no PowerShell, `[Convert]::ToBase64String([IO.File]::ReadAllBytes("prancha-android.jks"))` gera o texto do primeiro):

```bash
base64 -w0 prancha-android.jks | gh secret set ANDROID_KEYSTORE_BASE64 --repo CAKeysama/prancha
gh secret set ANDROID_KEYSTORE_PASSWORD --repo CAKeysama/prancha
gh secret set ANDROID_KEY_ALIAS --repo CAKeysama/prancha
gh secret set ANDROID_KEY_PASSWORD --repo CAKeysama/prancha
```

O job **Gerar o APK do Android** do `release.yml` monta a chave numa pasta temporária, gera o APK de release só para ARM de
64 bits (`Prancha_X.Y.Z_android-arm64.apk`), confere a assinatura com o `apksigner` e assina o APK também com a chave
das atualizações acima (`tauri signer sign --app-version`). O job de publicação acrescenta a entrada `android-aarch64` ao
`latest.json` e o SHA-256 do APK ao `SHA256SUMS.txt`. O app Android lê essa entrada e confere as duas assinaturas e o SHA-256
antes de abrir o instalador do sistema (ver [ARCHITECTURE.md](ARCHITECTURE.md#atualizações)).

## O que não roda no GitHub

- **E2E, detecção em páginas reais e atualização real:** usam quadrinhos do seu disco e o gabarito em `tests/real/`, que não vão para o git, e instalam o aplicativo de verdade. Por isso o passo 3 é local.
- **Assinatura digital do Windows:** é outra assinatura, diferente da chave acima. Os instaladores não têm essa, então o Windows SmartScreen pode pedir confirmação.

## Página de downloads

A página fica em <https://cakeysama.github.io/prancha/> e o site oficial traz a mesma página em `/downloads`. Ela é um arquivo estático gerado por `scripts/build-downloads.mjs`, a partir de `scripts/downloads.template.html`, do `CHANGELOG.md` e das releases publicadas. O mesmo script gera o manifesto `releases.json`.

Uma versão só aparece na página depois de publicada como release, e uma release sem entrada no changelog faz a geração falhar.

## Site oficial

O site em <https://prancha-beta.vercel.app> sai da pasta `site/`. O `pages.yml` roda `scripts/build-site.mjs`, que põe no `site/index.html` a versão, os links, os tamanhos e os SHA-256 da release mais recente, e publica a pasta na Vercel. As marcas ficam nos próprios elementos (`data-download`, `data-size`, `data-sha`, `data-fill`). O que tem `data-android` só aparece quando essa release traz o APK, então o site nunca oferece um download do Android que ainda não existe. O `site/index.html` do git não é alterado: os números certos só existem no site no ar.

A pasta também leva a página `visao-geral.html` e a função `api/github-metrics.mjs`, que a Vercel publica junto, sem configuração extra. Elas buscam os números no GitHub enquanto o site está no ar, com cache de 15 minutos. Detalhes em [METRICAS_DO_PROJETO.md](METRICAS_DO_PROJETO.md).

O site é uma página de divulgação com o design system do aplicativo, não uma cópia da interface dele. `site/site.css` repete os tokens de `apps/desktop/src/styles/index.css` (cores, fonte, cantos) e os botões e cartões, e traz o topo e o rodapé do site. `site/icons.svg` tem os mesmos ícones do aplicativo. A página inicial, Versões e a Visão geral usam os dois arquivos. Mudou uma cor no aplicativo, mude ali também. Os recortes de captura na página inicial dependem de onde as capas estão em cada imagem: ao trocar uma captura, confira os recortes.

As capturas do site mostram obras de terceiros, então ficam fora do git, em `site/assets/telas`. O workflow baixa do próprio site no ar as que o `site/index.html` usa. Uma captura nova ainda não está lá, e o workflow falha avisando qual falta. Nesse caso, publique uma vez à mão, de dentro da pasta `site`, nunca da raiz, porque da raiz a Vercel publica o aplicativo e arquivos ignorados pelo git:

```bash
npm run site:build
cd site
vercel deploy --prod
```

Uma captura refeita com o mesmo nome também só muda no site com esse deploy à mão. Para refazer, abra o app no navegador com o backend simulado (o mesmo jeito das prévias de interface), nas larguras de 1280 px (PC) e 412 px (Android), em tema claro e escuro, e salve em WebP: 1280 e 2560 px de largura para as do PC, 824 px para as do celular.
