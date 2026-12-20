# Prancha

- Três branches: `main` (código em montagem, não publica), `early-access` (prévias `vX.Y.Z-ea.N`) e `live` (versão oficial). O código avança pelo workflow **Promover** (main → early-access → live), e cada promoção publica. Ver [docs/RELEASING.md](docs/RELEASING.md).
- Todo PR para a `main` traz uma versão nova. Siga [CONTRIBUTING.md](CONTRIBUTING.md): commits e título do PR no formato `tipo: descrição` (`feat` sobe a minor, `!`/`BREAKING CHANGE:` sobe a major, o resto sobe a patch), `npm run version:bump`, notas no `CHANGELOG.md` e `npm run version:check` antes do push.
- Antes do merge, traga a `main` para o branch e confira de novo a verificação **Versão**: outro PR pode ter usado a mesma versão.
- Textos, commits, notas e documentação em português do Brasil.
