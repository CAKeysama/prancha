import { describe, expect, it } from "vitest";
// @ts-expect-error script em JS puro, sem tipos
import { combineEntries, entriesFor, longDate, parseArgs, parseChangelog, parseSums, releaseEntry, releaseNotes } from "../../scripts/changelog.mjs";
import changelog from "../../CHANGELOG.md?raw";
import cargo from "../../src-tauri/Cargo.toml?raw";
import lock from "../../package-lock.json";
import pkg from "../../package.json";
import tauri from "../../src-tauri/tauri.conf.json";

describe("versão do projeto", () => {
  it("é a mesma em todos os arquivos que a guardam e está no changelog", () => {
    expect(tauri.version).toBe(pkg.version);
    expect(lock.version).toBe(pkg.version);
    expect(/^version = "(.+)"/m.exec(cargo)?.[1]).toBe(pkg.version);
    expect(parseChangelog(changelog)[0].version).toBe(pkg.version);
  });
});

describe("atualizador", () => {
  it("a configuração publicada só aceita pacote assinado, por HTTPS, das releases oficiais", () => {
    const updater = tauri.plugins.updater;
    expect(updater.endpoints).toEqual(["https://github.com/CAKeysama/prancha/releases/latest/download/latest.json"]);
    expect(updater.requireSignedVersion).toBe(true);
    expect(updater).not.toHaveProperty("dangerousInsecureTransportProtocol");
    expect(updater).not.toHaveProperty("allowDowngrades");
    expect(tauri.bundle.createUpdaterArtifacts).toBe(true);
  });

  it("a interface não fala com a internet: a CSP não libera endereços externos", () => {
    expect(tauri.app.security.csp["connect-src"]).not.toMatch(/https:|github/);
  });
});

describe("changelog", () => {
  const sample = `# Histórico

texto que não é de nenhuma versão

## [1.2.0] - 2026-03-04

Resumo em
duas linhas.

### Novidades

- **Item** um
- Item dois

### Correções

- Item três

## [1.1.0] - 2026-01-02

Outra versão.
`;

  it("separa versões, datas, resumo e seções", () => {
    const [newest, older] = parseChangelog(sample);
    expect(newest).toEqual({
      version: "1.2.0",
      date: "2026-03-04",
      summary: "Resumo em duas linhas.",
      sections: [
        { title: "Novidades", items: ["**Item** um", "Item dois"] },
        { title: "Correções", items: ["Item três"] },
      ],
    });
    expect(older).toEqual({ version: "1.1.0", date: "2026-01-02", summary: "Outra versão.", sections: [] });
  });

  it("toda versão real tem resumo e pelo menos uma seção com itens", () => {
    for (const entry of parseChangelog(changelog)) {
      expect(entry.summary).not.toBe("");
      expect(entry.sections.length).toBeGreaterThan(0);
      for (const section of entry.sections) expect(section.items.length).toBeGreaterThan(0);
    }
  });

  it("escreve as notas da release com a data por extenso e os arquivos", () => {
    const hash = "a".repeat(64);
    const files = parseSums(`${hash} *Prancha_1.2.0_x64-setup.exe\r\n`);
    expect(files).toEqual([{ name: "Prancha_1.2.0_x64-setup.exe", sha256: hash }]);
    const notes = releaseNotes(parseChangelog(sample)[0], files);
    expect(notes).toContain("Lançada em 4 de março de 2026.");
    expect(notes).toContain("## Correções\n\n- Item três");
    expect(notes).toContain(`| Instalador para Windows (recomendado) | \`Prancha_1.2.0_x64-setup.exe\` | \`${hash}\` |`);
    expect(longDate("2026-11-01")).toBe("1 de novembro de 2026");
  });

  describe("publicação por canal", () => {
    const history = parseChangelog(`# Histórico

## [1.4.0] - 2026-05-01

Quatro.

### Novidades

- Recurso quatro

## [1.3.1] - 2026-04-20

Três e um.

### Correções

- Correção três e um

## [1.3.0-ea.1] - 2026-04-10

Prévia antiga, commitada à mão.

### Novidades

- Não entra

## [1.3.0] - 2026-04-01

Três.

### Novidades

- Recurso três

### Observações

- Observação três

## [1.2.0] - 2026-03-04

Dois.

### Novidades

- Recurso dois
`);

    it("sem --desde, leva só a entrada da versão", () => {
      expect(entriesFor(history, "1.4.0").map((e: { version: string }) => e.version)).toEqual(["1.4.0"]);
    });

    it("reúne as versões da main que não saíram no live desde a última oficial, sem as prévias commitadas", () => {
      expect(entriesFor(history, "1.4.0", "1.2.0").map((e: { version: string }) => e.version)).toEqual(["1.4.0", "1.3.1", "1.3.0"]);
      const merged = combineEntries(entriesFor(history, "1.4.0", "1.2.0"));
      expect(merged.version).toBe("1.4.0");
      expect(merged.summary).toBe("Quatro. Traz também o que entrou nas versões 1.3.1 e 1.3.0, que não saíram sozinhas.");
      expect(merged.sections).toEqual([
        { title: "Novidades", items: ["Recurso quatro", "Recurso três"] },
        { title: "Correções", items: ["Correção três e um"] },
        { title: "Observações", items: ["Observação três"] },
      ]);
    });

    it("uma prévia usa a entrada da versão base, avisa que é prévia e leva a data do dia", () => {
      const entry = releaseEntry(history, "1.4.0-ea.2", "1.3.1", "2026-05-03");
      expect(entry.version).toBe("1.4.0-ea.2");
      expect(entry.date).toBe("2026-05-03");
      expect(entry.summary).toMatch(/^Prévia \(acesso antecipado\) da 1\.4\.0, para teste\. Não chega como atualização automática/);
      expect(entry.summary).not.toContain("1.3.0");
      expect(releaseNotes(entry)).toContain("Lançada em 3 de maio de 2026.");
    });

    it("recusa uma versão que não está no changelog", () => {
      expect(() => releaseEntry(history, "9.9.9", undefined)).toThrow("A versão 9.9.9 não está no CHANGELOG.md.");
    });

    it("lê o --desde em qualquer posição e ignora um valor vazio", () => {
      expect(parseArgs(["1.4.0", "--desde", "1.2.0", "sums.txt"])).toEqual({ positional: ["1.4.0", "sums.txt"], since: "1.2.0" });
      expect(parseArgs(["1.4.0"])).toEqual({ positional: ["1.4.0"], since: undefined });
    });
  });
});
