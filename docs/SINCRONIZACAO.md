# Sincronização entre aparelhos

**Estado:** no ar desde a 0.14.0. O banco está em [`supabase/migrations/20261115220000_sync.sql`](../supabase/migrations/20261115220000_sync.sql); o login em [`crates/prancha-core/src/account/`](../crates/prancha-core/src/account/) e a sincronização em [`crates/prancha-core/src/sync/`](../crates/prancha-core/src/sync/).

A sincronização deixa a pessoa ler um capítulo online no PC e continuar no celular de onde parou. É opcional e só funciona com conta (Google ou Discord). Vai para a nuvem só o que é preciso para continuar a leitura online e para o Recap do ano ser o mesmo em todos os aparelhos:

| Sobe | Não sobe |
|---|---|
| Repositórios (endereço e a chave confiada) | HQs locais (PDF, CBZ, CBR, pastas) e o progresso delas |
| Extensões instaladas (id, versão, ativa) | Imagens, capas baixadas, capítulos baixados |
| Obras das fontes na biblioteca: acompanhando, favorita, ordem, modo de leitura, título e endereço da capa | Lista de capítulos, sinopse e gêneros (cada aparelho busca na fonte) |
| Estado de cada capítulo: iniciado, lido ou não lido, novidade vista | Dados que as extensões guardam (`extension_storage`), que podem ter logins de sites |
| Posição no capítulo (página, total, rolagem) | Tokens do MyAnimeList |
| Pastas da biblioteca e associações manuais com o MyAnimeList | Sessões do leitor, preferências globais, telemetria |
| Histórico de leitura do Recap, inclusive o título, o autor e os gêneros das HQs locais | Arquivos, páginas, capas e pastas das HQs locais |

## Identidade das obras e dos capítulos

O banco local identifica tudo por números que só valem naquele aparelho. Na nuvem, cada obra e cada capítulo são identificados por uma chave portátil:

- **Extensão do Prancha:** o `remote_id` que a extensão devolve, que já precisa ser estável ([DEVELOPMENT.md](extensions/DEVELOPMENT.md)).
- **Extensão do Mihon:** o `remote_id` é `<fonte>:<endereço>`, com o endereço (`url`) da obra e do capítulo na fonte, igual no Windows e no Android ([`address.rs`](../crates/prancha-core/src/extensions/address.rs)). Até a 0.15, o Windows guardava o número da obra no banco do Suwayomi daquele PC. Uma obra que ainda tem o número não sobe, e a mesma obra que chega da nuvem espera no espelho até a troca pelo endereço ([ARCHITECTURE.md](ARCHITECTURE.md), "Endereço das obras do Mihon"). A capa que o Windows guarda não serve em outro aparelho, então ele não a envia e mantém a que o Android mandou. Sem nenhuma, o outro aparelho a busca na fonte.

`series_key` é o BLAKE3 de `extension_id`, `source_id` e a chave portátil da obra, separados por um byte zero, cortado em 16 bytes e escrito em hexadecimal minúsculo (32 caracteres). `chapter_key` é o BLAKE3 de `series_key`, um byte zero e o `remote_id` do capítulo, cortado do mesmo jeito. A obra sobe também com as três partes legíveis, porque o outro aparelho precisa delas para abri-la na fonte; o capítulo sobe só com o hash, e o outro aparelho o reconhece calculando o mesmo hash sobre a lista de capítulos que a fonte devolve.

## Protocolo

O app fala direto com o Supabase, com a chave pública (anon) e o token da pessoa, por `POST /rest/v1/rpc/<função>`. Não há `service_role` no app nem função na Vercel.

| Função | Entrada | Saída |
|---|---|---|
| `sync_push` | `p_device` `{id, name, platform, version}` e `p_changes` (lista de até 500 mudanças, 256 KB) | `{applied, skipped, cursor}` |
| `sync_pull` | `p_since` (cursor) e `p_limit` (até 1000) | `{changes, next, more, reset, server_time}` |
| `sync_devices` / `sync_remove_device` | / `p_id` | lista de aparelhos / `true` se removeu |
| `sync_history_push` | `p_changes` (até 500 mudanças, 256 KB) | `{applied, skipped}` |
| `sync_history_pull` | `p_since` e `p_limit` (até 1000) | `{changes, next, more}` |
| `sync_export` | | `{exported_at, devices, items}` |
| `sync_forget_me` | | apaga os dados e a conta de login |

Uma mudança é um objeto com `t` e os campos daquele tipo. Datas são milissegundos Unix; uma data no futuro vira a hora do servidor. Campos ausentes não mudam nada.

| `t` | Chave | Campos |
|---|---|---|
| `repository` | `url` | `fingerprint`, `public_key`, `enabled`, `removed`, `at` |
| `extension` | `id` | `runtime` (`prancha` ou `mihon`), `repository_url`, `version`, `enabled`, `removed`, `at` |
| `series` | `key` | `extension_id`, `source_id`, `item_key` (sempre); `title` + `cover_url` + `meta_at`; `following` + `following_at`; `favorite` + `favorite_at`; `chapter_sort` + `chapter_sort_at`; `reader_mode` + `reader_mode_at`; `removed` + `removed_at` |
| `chapter` | `series`, `key` | `started_at`; `read` + `read_at` (+ `completed_at`); `acknowledged_at`; `page_index` + `page_count` + `scroll_ratio` + `position_at` |
| `collection` | `id` (uuid gerado no aparelho) | `name`, `removed`, `at` |
| `series_collection` | `series`, `collection` | `member`, `at` |
| `mal_link` | `series` | `origin` (`manual` ou `none`), `mal_id`, `mal_title`, `at` |

As mudanças são aplicadas em ordem, então a obra vai antes dos capítulos dela. Uma mudança que não pode entrar (capítulo de obra desconhecida ou removida, pasta inexistente) é pulada e contada em `skipped`; uma mudança inválida recusa o envio inteiro.

O pull devolve as mudanças de todas as tabelas em ordem de `seq`. O app guarda `next` e pede de novo enquanto `more` for verdadeiro. `reset` verdadeiro quer dizer que o cursor é mais antigo que a última limpeza de remoções (90 dias): o app puxa tudo de novo a partir de 0 e remove o que não voltar. Cada envio trava a conta, então o pull nunca pula uma mudança que ainda estava sendo gravada.

## Regras de conflito

O banco aplica as regras ao receber, e o app aplica as mesmas ao puxar, então dois aparelhos chegam ao mesmo resultado em qualquer ordem.

| Campo | Regra |
|---|---|
| `read` / `read_at` / `completed_at` | O último "lido" ou "não lido" vence. Dois "lido" seguidos ficam com a conclusão mais antiga. |
| `started_at`, `acknowledged_at` | A data mais antiga. |
| Posição | A de `position_at` mais recente; empate exato decide pelo id do aparelho. |
| Campos da obra | Cada um com a própria data; o mais recente vence, campo a campo. |
| Repositório, extensão, pasta, obra na pasta, associação com o MAL | A linha inteira; a de `at` mais recente vence. |
| Remoção da obra | Apaga o estado dos capítulos e as pastas dela; capítulos que chegam depois são pulados até a obra ser adicionada de novo com `removed_at` mais novo. |

Uma conclusão que chega pela sincronização não entra na fila do MyAnimeList: só o aparelho onde o capítulo foi concluído no leitor avisa o MAL.

## No app

- **Gatilhos** (migração `0016_sync.sql`) anotam, a cada mudança da pessoa, quando cada campo mudou (`sync_*_meta`) e qual obra precisa subir (`sync_dirty`). Quando o app aplica o que veio da nuvem, liga `sync_state.applying` e os gatilhos ficam quietos, então nada volta para a fila.
- **Ciclo** (`sync::run`): puxa desde o cursor guardado para o espelho (`sync_remote_*`), aplica no aparelho pelas datas e sobe a fila em lotes de até 500 mudanças e 200 KB. A fila sai do banco antes do envio e volta inteira se ele falhar.
- **Fontes** (`sync::complete`, em outra linha de execução, para não segurar o ciclo): adiciona os repositórios da conta que faltam, instala as extensões deles, do Prancha e do Mihon, e busca nas fontes o que falta às obras. Vale o seguinte:
  - Um repositório só entra com a chave em que a pessoa confiou no outro aparelho. A extensão passa pelas mesmas conferências da instalação manual.
  - As extensões do Mihon são código sem isolamento ([SECURITY.md](extensions/SECURITY.md)): quem entra na conta consegue instalar uma nos outros aparelhos dela.
  - Só acrescenta. Uma remoção em outro aparelho não desinstala nada aqui, e o que a pessoa removeu deste aparelho não volta sozinho. Com o plugin **Fontes de leitura** removido, ou com **Instalar as fontes da conta** desligado em Configurações › Conta (`sync.installSources`, uma escolha de cada aparelho), nada é instalado.
  - No Windows, a primeira extensão do Mihon baixa o componente que as executa, como na instalação manual.
- **Obras incompletas:** a fonte é consultada para as que chegaram sem capa e para as que têm leitura de outro aparelho esperando a lista de capítulos, com o mesmo ritmo da verificação da biblioteca (`sources::check_works`). A capa descoberta sobe para os outros aparelhos.
- **Quando:** a cada 20 segundos, se houver algo na fila; sem mudança local, consulta a nuvem a cada 2 minutos; logo ao entrar na conta e em **Sincronizar agora**. Depois de uma falha, espera de 1 a 10 minutos. Um repositório, uma extensão ou uma obra que falhou espera 10 minutos, e o dobro a cada nova falha, até 6 horas; **Sincronizar agora** tenta de novo na hora. Nada roda sem conta.
- **Primeira vez** (entrar na conta, ou trocar de conta): o espelho começa vazio, puxa tudo, e sobe tudo o que está na biblioteca. Um valor escolhido antes de a sincronização existir sobe com a data em que a obra entrou no aparelho, e um valor padrão nunca apaga o de outro aparelho.
- **Capítulos que ainda não estão na lista:** o estado fica no espelho e entra quando a lista chega da fonte (`sources::store_chapters` chama `sync::chapters_listed`).
- **Obras do Mihon:** a migração `0017_mihon_address.sql` pede um envio completo, para subir as que já estavam na biblioteca antes de elas sincronizarem.
- **Remoção:** tirar a obra da biblioteca sobe `removed`, e no outro aparelho ela sai da biblioteca (como "Remover da biblioteca") se a remoção for mais nova que tudo o que foi feito com ela lá.
- **Pastas:** uma pasta que chega com o mesmo nome de uma pasta local que nunca subiu vira a mesma pasta. Uma pasta apagada em outro aparelho que tem HQs deste aparelho fica, sem as obras das fontes.

## Histórico de leitura (Recap)

Uma conta tem um Recap só. O histórico tem tabelas, funções e cursor próprios ([`20270101235000_history.sql`](../supabase/migrations/20270101235000_history.sql), [`history.rs`](../crates/prancha-core/src/sync/history.rs), migração local 0019), e roda depois do ciclo da biblioteca.

| `t` | Chave | Campos |
|---|---|---|
| `work` | `key` | `kind` (`series` ou `comic`), `address`, `title`, `author`, `genres`, `cover_url`, `at` |
| `reading` | `uid` | `work`, `item`, `title`, `number`, `started_at`, `ended_at`, `active_ms`, `pages`, `page_count`, `finished`, `mode`, `platform`, `utc_offset`, `moved_at` |
| `gone` | `work` (ou 32 zeros: tudo) | `at` |

- **Nada conta duas vezes:** a leitura tem um `uid` do aparelho onde aconteceu, e recebê-la de novo atualiza a mesma linha de `reading_log`. Fim, tempo e páginas ficam com o maior valor. Obra e capítulo mudam só ao trocar de fonte, e vale o `moved_at` mais novo.
- **Mesma obra, mesma ficha:** `key` é o BLAKE3 de `address` (`reading_works.work_key`), cortado em 16 bytes. Uma HQ local se reconhece pela impressão digital do arquivo; uma obra do Mihon ainda com o número antigo espera a troca pelo endereço.
- **Envio:** uma leitura sobe quando termina ou depois de 2 minutos parada (`reading_log.unsent`). Uma leitura que chega antes da ficha da obra espera em `sync_history_waiting`.
- **Apagar:** apagar o histórico, ou tirar dele uma obra bloqueada, sobe `gone`, que apaga as leituras começadas até ali em todos os aparelhos e impede que voltem de um que estava sem internet.
- **Desligado** (`sync.history`, uma escolha de cada aparelho): nada sobe nem chega, e apagar vale só para o aparelho. Ligar de novo confere tudo desde o começo.
- **Nuvem sem as funções:** o app segue só com o histórico do aparelho, sem erro, e envia quando elas existirem.

## Limites

Por conta: 120 chamadas por minuto, 20 aparelhos, 5.000 obras, 50.000 capítulos, 200 repositórios, 1.000 extensões, 500 pastas, 100.000 leituras e 10.000 obras no histórico. Passar de um limite recusa o envio com uma mensagem para a pessoa.

## Privacidade

Estes dados são pessoais e ligados a uma conta, ao contrário da telemetria. As tabelas ficam no schema `sync`, fora da API, com RLS ligada; as funções só enxergam as linhas de `auth.uid()`. Nenhuma tabela liga a instalação da telemetria à conta, e o painel admin não lê o schema `sync`. A pessoa baixa tudo (`sync_export` e o histórico, por `sync_history_pull`) e apaga a conta (`sync_forget_me`) pelo app. Ver [PRIVACIDADE.md](PRIVACIDADE.md).

## Testes

`bash supabase/tests/run.sh` sobe um Postgres vazio, aplica as migrações e roda [`supabase/tests/sync.test.sql`](../supabase/tests/sync.test.sql): permissões, isolamento entre contas, cada regra de conflito, remoções, páginas do pull, limpeza com `reset`, limites, exportação e exclusão; e [`history.test.sql`](../supabase/tests/history.test.sql), para o histórico. O CI roda o mesmo script.

## Configurar o login (uma vez, no painel)

Feito por quem administra o projeto. Os segredos ficam só no Supabase; nada disto vai para o repositório. O endereço de retorno do Supabase, usado nos dois provedores, é:

```text
https://irbyfncttguwcoznfiii.supabase.co/auth/v1/callback
```

### Google

1. Em [console.cloud.google.com/auth](https://console.cloud.google.com/auth), escolha ou crie um projeto (por exemplo, "Prancha").
2. **Branding:** nome "Prancha", e-mail de suporte e logo. Em domínios autorizados, `supabase.co`.
3. **Audience:** tipo "Externo". Publique o app ("Em produção"): em teste, só os e-mails da lista de testadores conseguem entrar.
4. **Data Access:** deixe só `openid`, `.../auth/userinfo.email` e `.../auth/userinfo.profile`. Nada além disso, para o Google não pedir verificação demorada.
5. **Clients › Create client › Web application:** nome "Prancha (Supabase)". Origens JavaScript: nenhuma. URIs de redirecionamento: o endereço de retorno acima. Guarde o Client ID e o Client Secret.
6. **Clients › Create client › Android** (só quando o app Android for assinar o login): pacote `app.prancha` e o SHA-1 do certificado que assina o APK (o de depuração e o de lançamento, um cliente para cada).
7. No Supabase, **Authentication › Sign In / Providers › Google**: ligue, cole o Client Secret e, em Client IDs, os ids separados por vírgula, **o da Web primeiro**. Deixe "Skip nonce check" desligado.

### Discord

1. Em [discord.com/developers/applications](https://discord.com/developers/applications), **New Application**, nome "Prancha".
2. **OAuth2 › Redirects › Add Redirect:** o endereço de retorno acima. **Save Changes**.
3. Copie o Client ID e o Client Secret (em "Client information"; o segredo aparece ao clicar em "Reset Secret").
4. No Supabase, **Authentication › Sign In / Providers › Discord**: ligue, cole os dois e salve.

### Endereços de retorno do app

No Supabase, **Authentication › URL Configuration › Redirect URLs**, adicione exatamente:

```text
http://localhost:3642/auth
app.prancha://auth
```

O primeiro é o do PC (o app escuta só durante o login, como no MyAnimeList, que usa a 3641). O segundo é o do Android, para o Discord. Não mude o Site URL, que é o do painel da telemetria.
