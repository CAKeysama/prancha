# X02. DNS sobre HTTPS para as fontes

| | |
|---|---|
| Identificador | X02 (fora do plano original) |
| Status | `TESTING` (versão 0.14.0) |
| Prioridade | P1 (pedido do mantenedor) |
| Complexidade | M |
| Depende de | X01 (mesma tela de opções; as janelas de verificação passam a usar o túnel) |
| Tipo de mudança | `feat` |
| Origem | Decisão de 16/12/2026, junto com o X01, para os problemas de acesso e de verificação anti-robô das fontes |

## 1. Problema

Alguns provedores de internet bloqueiam ou desviam no DNS deles os nomes de sites de leitura. O site então não abre, ou abre uma página do provedor, e a fonte falha com erro de conexão ou com uma "verificação" que nunca libera. O Mihon oferece DNS sobre HTTPS para isso; o Prancha só usava o DNS do sistema. O mantenedor usa o AdGuard DNS, que a comunidade do Mihon recomenda por também barrar domínios de anúncio.

## 2. O que já existe e deve ser preservado

- As regras de `net.rs`: só HTTPS na porta 443, só endereços públicos, conferidos a cada redirecionamento.
- O padrão continua o DNS do sistema. Nada muda para quem não escolher outro.
- A atualização do app, o MyAnimeList, a sincronização e a telemetria seguem com o DNS do sistema.
- A passagem automática e a manual da verificação (X01).

## 3. Como o Mihon resolve (referência)

O Mihon troca o resolvedor do cliente HTTP por um de DNS sobre HTTPS, com uma lista de provedores e os IPs de cada um para começar. Nada foi copiado: o Prancha segue o padrão público (RFC 8484).

## 4. Desenho

- **Resolvedor** (`extensions/doh.rs`): provedores AdGuard (`dns.adguard-dns.com`, o nome atual do antigo `dns.adguard.com`; 94.140.14.14 e 94.140.15.15), Cloudflare (`cloudflare-dns.com`; 1.1.1.1 e 1.0.0.1) e Google (`dns.google`; 8.8.8.8 e 8.8.4.4). A pergunta vai no formato do DNS por POST `application/dns-message` em `/dns-query`, o formato padrão que os três atendem. O nome do provedor vai direto aos IPs fixos (sem DNS para achar o DNS) e o certificado é conferido por esse nome. Consulta A e AAAA em paralelo, 5 s de limite, cache pelo TTL (de 60 s a 1 h, até 512 nomes). "Não existe" (código 3) é resposta final; provedor fora do ar ou resposta estranha cai no DNS do sistema, para a leitura não parar.
- **Extensões próprias e repositórios** (`net.rs`): `PublicResolver` passa a perguntar ao `Doh` antes do sistema (`resolve_public`), e o filtro de endereços públicos continua depois.
- **Servidor das fontes do Mihon**: é um programa Java que resolve os nomes sozinho. Com a opção ligada, o Prancha abre um túnel local (`extensions/dns_proxy.rs`) e inicia o servidor com `-Dhttps.proxyHost=127.0.0.1 -Dhttps.proxyPort=<porta>`. O Java pede `CONNECT site:443`, o túnel resolve o nome pelo provedor escolhido e repassa os bytes cifrados sem lê-los. O túnel só aceita 127.0.0.1, só `CONNECT`, só a porta 443 e só endereços públicos, até 128 túneis ao mesmo tempo.
- **Janelas de verificação** (manual e automática): com a opção ligada, também passam pelo túnel (`proxy_url`). Sem isso, um site bloqueado no DNS não abriria na janela e a liberação nunca chegaria. O WebView2 só aceita outro proxy num perfil próprio, então essas janelas usam a pasta `verificacao-dns` nos dados locais do app.
- **Opção**: Plugins › Acesso aos sites › "DNS dos sites das fontes" (`sources.dns`: `system`, `adguard`, `cloudflare` ou `google`; padrão `system`). Vale na hora para as extensões próprias; o servidor das fontes do Mihon é parado e volta com a escolha nova no próximo uso.

## 5. Arquivos

`src-tauri/src/extensions/doh.rs` e `dns_proxy.rs` (novos), `extensions/mod.rs`, `extensions/net.rs` (`resolve_public`, campo `doh`), `extensions/suwayomi.rs` (`dns_tunnel_port`, `proxy_settings`), `core.rs` (lê a opção na abertura), `commands.rs` (`set_setting` aplica a escolha; `through_dns_tunnel` nas janelas); `src/domain/settings.ts`, `src/features/online/PluginsScreen.tsx`.

Sem dependência nova (reqwest, serde_json e url já estavam no projeto) e sem migração.

## 6. Critérios de aceitação

1. Com AdGuard, Cloudflare ou Google escolhido, um site bloqueado no DNS do provedor de internet abre pelas fontes do Mihon e pelas extensões próprias.
2. Com o DNS do sistema (padrão), nada muda: o servidor das fontes inicia sem proxy e o resolvedor não consulta ninguém.
3. Um nome que aponta para a rede local continua bloqueado, pelo provedor ou pelo sistema.
4. A janela de verificação abre o site mesmo com o DNS do provedor de internet bloqueando o nome.
5. Se o provedor de DNS sobre HTTPS cair, a leitura segue pelo DNS do sistema.

## 7. Testes

Rust: montagem da pergunta no formato do DNS (nomes inválidos recusados), leitura da resposta (nomes comprimidos, CNAME ignorado, só o tipo pedido, endereço repetido, nome inexistente, erro do provedor, resposta cortada ou que não é DNS), escolha do provedor pela configuração e IPs fixos públicos; túnel recusando outros métodos (405), outras portas, endereços locais e nomes inválidos (403), nome que não resolve (502), e levando bytes nos dois sentidos, incluindo o começo do TLS que chega junto com o pedido; propriedades do Java com e sem o túnel. Vitest: a opção começa no DNS do sistema e grava a escolha.

Faltam: conferir no Windows que o Java do servidor das fontes usa o túnel (`https.proxyHost`) e que a janela do WebView2 abre com o proxy e a pasta própria. Daqui não há como alcançar os provedores de DNS nem rodar o app: a resposta real de cada provedor também precisa ser conferida no Windows.

## 8. Riscos e desvios

- Endereços `http://` sem TLS não passam pelo túnel (ele só atende `CONNECT`). No servidor das fontes ficam com o DNS do sistema; na janela de verificação, um endereço `http://` falha com a opção ligada. Os sites das fontes usam HTTPS.
- O AdGuard barra domínios de anúncio e rastreamento: uma fonte que dependa de um desses domínios para mostrar as páginas pode falhar com ele e funcionar com os outros.
- Os provedores de DNS escolhidos veem os nomes consultados. O texto da opção diz que a operadora deixa de ver; não promete anonimato.
- A detecção de desafio do Cloudflare nas extensões próprias (WebAssembly), com mensagem própria, ficou de fora: muda o comportamento de extensões que já tratam o código 403 e não é o caso das fontes que estão falhando.
