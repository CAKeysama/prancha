// Telas de repositórios, extensões, Explorar, obra e downloads, com o backend simulado.
// O caminho de verdade, com extensão real e servidor local, é coberto por tests/e2e/extensions.spec.ts.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { App } from "../../src/app/App";
import { chapterFinished, chapterStream, missingBetween, missingChapters, missingLabel, extensionsNavLabel, updateAllSummary, groupByTitle, nextHistory, runLimited, sortedChapters, titleKey, type CatalogItem, type ChapterView, type DownloadView, type RecommendedList, type RepositoryInfo, type SeriesCard, type SourceSummary } from "@prancha/shared/domain/online";

const MIHON_MESSAGE = "Este repositório distribui extensões para Mihon e não possui pacotes compatíveis com o Prancha.";
const FINGERPRINT = "6660b9881c97baa88baa6554bd13968143242814febe85825bc8a69b736ff054";

function repository(overrides: Partial<RepositoryInfo> = {}): RepositoryInfo {
  return {
    id: "repo",
    url: "https://exemplo.test/prancha-repo.json",
    name: "Repositório de teste",
    description: null,
    website: null,
    publicKey: "chave",
    fingerprint: FINGERPRINT,
    pendingPublicKey: null,
    pendingFingerprint: null,
    enabled: true,
    status: "ok",
    lastError: null,
    lastSyncAt: 1,
    lastSuccessAt: 1,
    extensionCount: 1,
    addedAt: 1,
    ...overrides,
  };
}

function catalogItem(overrides: Partial<CatalogItem> = {}): CatalogItem {
  return {
    id: "ext",
    name: "Extensão de teste",
    version: "1.0.0",
    description: null,
    authors: ["Alguém"],
    languages: ["pt-BR"],
    icon: null,
    supportedKinds: ["comic"],
    contentRating: "general",
    runtime: "wasm-component",
    size: 1024,
    sources: [{ id: "a", name: "Fonte A", language: "pt-BR", contentRating: "general" }],
    capabilities: { network: true, storage: false, authentication: false, allowedHosts: ["exemplo.test"] },
    repositoryId: "repo",
    repositoryName: "Repositório de teste",
    installedVersion: null,
    installedHere: false,
    updateAvailable: false,
    incompatible: null,
    ...overrides,
  };
}

function source(id: string, name: string): SourceSummary {
  return {
    extensionId: "ext",
    extensionName: "Extensão",
    repositoryName: "Repositório",
    sourceId: id,
    name,
    language: "pt-BR",
    description: null,
    kinds: ["comic"],
    rating: "general",
    direction: "left-to-right",
    supportsLatest: true,
    supportsSearch: true,
  };
}

function card(id: number, title: string, overrides: Partial<SeriesCard> = {}): SeriesCard {
  return {
    id,
    extensionId: "ext",
    sourceId: "a",
    sourceName: "Fonte A",
    remoteId: String(id),
    title,
    hasCover: false,
    summary: null,
    author: null,
    genres: [],
    status: null,
    language: "pt-BR",
    following: false,
    chapterSort: "desc",
    lastCheckedAt: null,
    lastUpdateAt: null,
    favorite: false,
    newCount: 0,
    ...overrides,
  };
}

function chapter(id: number, title: string, overrides: Partial<ChapterView> = {}): ChapterView {
  return { id, remoteId: String(id), title, number: String(id), publishedAt: null, order: id, state: "available", comicId: null, progress: null, download: null, readState: "unread", isNew: false, firstSeenAt: null, completedAt: null, group: null, hidden: false, ...overrides };
}

let handlers: Record<string, (args: Record<string, unknown>) => unknown>;
let calls: Array<{ cmd: string; args: Record<string, unknown> }>;

function reject(code: string, message: string): never {
  throw { code, message };
}

beforeEach(() => {
  calls = [];
  handlers = {
    get_settings: () => ({ "plugins.online": true, onboarding: { status: "completed", step: 4, comicId: null } }),
    set_setting: () => null,
    get_home: () => ({ total: 0, continueReading: [], recentlyAdded: [], favorites: [], recentlyOpened: [] }),
    list_comics: () => [],
    list_collections: () => [],
    updates_snapshot: () => ({ currentVersion: "0.2.0", available: null, declinedVersion: null, failedVersion: null, welcome: null, updatedAt: null, lastCheckAt: null, needsAdmin: false }),
    repositories_list: () => [],
    repositories_recommended: () => ({ entries: [], origin: "bundled", fetchedAt: null, stale: false, error: null }),
    extension_catalog: () => [],
    extension_catalog_languages: () => [],
    extensions_list: () => [],
    sources_list: () => [],
    series_following: () => [],
    downloads_list: () => [],
  };
  mockWindows("main");
  mockIPC((cmd, args) => {
    calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
    const handler = handlers[cmd];
    return handler ? handler((args ?? {}) as Record<string, unknown>) : null;
  });
});

afterEach(() => {
  cleanup();
  clearMocks();
  vi.unstubAllGlobals();
});

async function open(section: string) {
  render(<App />);
  await userEvent.click(await screen.findByRole("button", { name: section }));
}

describe("Plugins", () => {
  const ONLINE = ["Explorar", "Downloads", "Extensões", "Repositórios"];

  it("sem o plugin o menu não tem nada das fontes, e instalar traz tudo de volta", async () => {
    handlers.get_settings = () => ({ onboarding: { status: "completed", step: 4, comicId: null } });
    await open("Plugins");
    for (const name of ONLINE) expect(screen.queryByRole("button", { name })).toBeNull();
    await userEvent.click(await screen.findByRole("button", { name: "Instalar" }));
    expect(await screen.findByRole("button", { name: "Explorar" })).toBeTruthy();
    expect(calls.find((c) => c.cmd === "set_setting" && c.args.key === "plugins.online")?.args.value).toBe(true);
  });

  it("a passagem automática da verificação anti-robô vem ligada e pode ser desligada", async () => {
    await open("Plugins");
    const toggle = await screen.findByRole("switch", { name: /Passar sozinho pela verificação anti-robô/ });
    expect(toggle).toHaveAttribute("aria-checked", "true");
    await userEvent.click(toggle);
    await waitFor(() => expect(calls.find((c) => c.cmd === "set_setting" && c.args.key === "sources.autoVerify")?.args.value).toBe(false));
  });

  it("o DNS dos sites das fontes começa no do sistema e pode passar a um provedor por HTTPS", async () => {
    await open("Plugins");
    const dns = await screen.findByRole("combobox", { name: "DNS sobre HTTPS" });
    expect(dns).toHaveValue("system");
    expect(within(dns).getAllByRole("option").map((o) => o.textContent)).toEqual(["DNS do sistema", "AdGuard (dns.adguard-dns.com)", "Cloudflare (1.1.1.1)", "Google (8.8.8.8)"]);
    await userEvent.selectOptions(dns, "adguard");
    await waitFor(() => expect(calls.find((c) => c.cmd === "set_setting" && c.args.key === "sources.dns")?.args.value).toBe("adguard"));
  });

  it("Configurações › Rede tem o DNS sobre HTTPS e a passagem automática, como no Mihon", async () => {
    await open("Configurações");
    const nav = await screen.findByRole("navigation", { name: "Categorias das configurações" });
    await userEvent.click(within(nav).getByRole("button", { name: "Rede" }));
    expect(await screen.findByRole("combobox", { name: "DNS sobre HTTPS" })).toHaveValue("system");
    expect(screen.getByRole("switch", { name: /Passar sozinho pela verificação anti-robô/ })).toHaveAttribute("aria-checked", "true");
    // Os cookies dos sites só ficam no aparelho no Android.
    expect(screen.queryByRole("button", { name: "Limpar" })).toBeNull();

    const search = screen.getByRole("searchbox", { name: "Pesquisar nas configurações" });
    await userEvent.type(search, "dns");
    const results = screen.getByRole("region", { name: "Resultados da pesquisa" });
    expect(within(results).getByRole("button", { name: /^DNS sobre HTTPS/ })).toBeTruthy();
    expect(within(results).queryByRole("button", { name: /^Limpar cookies/ })).toBeNull();
  });

  it("sem as Fontes de leitura, Configurações não tem Rede", async () => {
    handlers.get_settings = () => ({ onboarding: { status: "completed", step: 4, comicId: null } });
    await open("Configurações");
    const nav = await screen.findByRole("navigation", { name: "Categorias das configurações" });
    expect(within(nav).queryByRole("button", { name: "Rede" })).toBeNull();
  });

  it("remover pergunta antes, tira do menu e para o que estava rodando", async () => {
    handlers.online_stop = () => null;
    await open("Plugins");
    await userEvent.click(await screen.findByRole("button", { name: "Remover" }));
    expect(calls.some((c) => c.cmd === "online_stop")).toBe(false);
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(calls.some((c) => c.cmd === "online_stop")).toBe(true));
    for (const name of ONLINE) expect(screen.queryByRole("button", { name })).toBeNull();
    expect(calls.find((c) => c.cmd === "set_setting" && c.args.key === "plugins.online")?.args.value).toBe(false);
  });
});

const RECOMMENDED: RecommendedList = {
  entries: [
    { id: "keiyoushi", name: "Keiyoushi", description: "Extensões para o Mihon.", url: "https://github.com/keiyoushi/extensions/raw/repo/index.pb", note: "Roda pelo Suwayomi.", added: false },
    { id: "demo", name: "Demonstração do Prancha", description: "Obras de teste.", url: "https://exemplo.test/prancha-repo.json", note: null, added: true },
  ],
  origin: "cache",
  fetchedAt: 1,
  stale: false,
  error: null,
};

describe("Repositórios recomendados", () => {
  it("sem repositórios, mostra um só botão de adicionar", async () => {
    await open("Repositórios");
    expect(await screen.findByText("Nenhum repositório")).toBeTruthy();
    expect(screen.getAllByRole("button", { name: "Adicionar" })).toHaveLength(1);
  });

  it("oferece adicionar só o que ainda não está na lista", async () => {
    handlers.repositories_recommended = () => RECOMMENDED;
    await open("Repositórios");
    const section = await screen.findByRole("region", { name: "Recomendados" });
    const [keiyoushi, demo] = within(section).getAllByRole("listitem");
    expect(within(keiyoushi!).getByText("Roda pelo Suwayomi.")).toBeTruthy();
    expect(within(keiyoushi!).getByRole("button", { name: "Adicionar Keiyoushi" })).toBeTruthy();
    expect(within(demo!).getByText("Adicionado")).toBeTruthy();
    expect(within(demo!).queryByRole("button")).toBeNull();
  });

  it("adicionar um recomendado passa pela revisão da chave", async () => {
    handlers.repositories_recommended = () => RECOMMENDED;
    handlers.repository_preview = () => ({
      url: "https://github.com/keiyoushi/extensions/raw/repo/repo.json",
      id: "mihon-0123456789abcdef",
      name: "Keiyoushi",
      description: null,
      website: null,
      publicKey: "",
      fingerprint: FINGERPRINT,
      extensionCount: 10,
      alreadyAdded: false,
      external: true,
    });
    await open("Repositórios");
    await userEvent.click(await screen.findByRole("button", { name: "Adicionar Keiyoushi" }));
    const dialog = await screen.findByRole("dialog", { name: "Confiar neste repositório?" });
    expect(calls.find((c) => c.cmd === "repository_preview")?.args).toEqual({ address: RECOMMENDED.entries[0]!.url });
    expect(within(dialog).getByText(/sem o isolamento do Prancha/)).toBeTruthy();
    expect(calls.some((c) => c.cmd === "repository_add")).toBe(false);
  });

  it("um recomendado que falha na consulta deixa o endereço para corrigir", async () => {
    handlers.repositories_recommended = () => RECOMMENDED;
    handlers.repository_preview = () => reject("repo_network", "Não foi possível conectar ao repositório.");
    await open("Repositórios");
    await userEvent.click(await screen.findByRole("button", { name: "Adicionar Keiyoushi" }));
    expect(await screen.findByText("Não foi possível conectar ao repositório.")).toBeTruthy();
    expect((screen.getByLabelText("Endereço") as HTMLInputElement).value).toBe(RECOMMENDED.entries[0]!.url);
  });

  it("uma cópia antiga aparece na hora e é trocada pela publicada", async () => {
    handlers.repositories_recommended = ({ refresh }) => (refresh ? { ...RECOMMENDED, origin: "remote" } : { ...RECOMMENDED, entries: [RECOMMENDED.entries[1]!], stale: true });
    await open("Repositórios");
    expect(await screen.findByText("Keiyoushi")).toBeTruthy();
    expect(calls.filter((c) => c.cmd === "repositories_recommended").map((c) => c.args.refresh)).toEqual([false, true]);
  });

  it("sem rede, avisa e mostra a lista salva", async () => {
    handlers.repositories_recommended = () => ({ ...RECOMMENDED, error: "Não foi possível consultar a lista mais recente agora." });
    await open("Repositórios");
    expect(await screen.findByText(/Não foi possível consultar a lista mais recente agora\. Mostrando a lista salva em/)).toBeTruthy();
    expect(screen.getByText("Keiyoushi")).toBeTruthy();
  });
});

describe("Barra lateral", () => {
  it("deixa Downloads com os utilitários, depois das telas de leitura online", async () => {
    render(<App />);
    const nav = await screen.findByRole("navigation", { name: "Navegação principal" });
    const downloads = await within(nav).findByRole("button", { name: "Downloads" });
    const repositories = within(nav).getByRole("button", { name: "Repositórios" });
    const plugins = within(nav).getByRole("button", { name: "Plugins" });
    expect(repositories.compareDocumentPosition(downloads) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(downloads.compareDocumentPosition(plugins) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(downloads.closest("ul")).toBeNull();
  });
});

describe("Repositórios", () => {
  it("recusa um endereço Mihon, com o motivo, sem apagar o que foi digitado", async () => {
    handlers.repository_preview = () => reject("repo_mihon", MIHON_MESSAGE);
    await open("Repositórios");
    await userEvent.click((await screen.findAllByRole("button", { name: "Adicionar" }))[0]!);
    const field = await screen.findByLabelText("Endereço");
    await userEvent.type(field, "https://raw.githubusercontent.com/keiyoushi/extensions/repo/repo.json");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText(MIHON_MESSAGE)).toBeTruthy();
    expect((field as HTMLInputElement).value).toContain("keiyoushi");
    expect(calls.some((c) => c.cmd === "repository_add")).toBe(false);
  });

  it("só adiciona depois de mostrar a chave, e confirma a impressão digital revisada", async () => {
    handlers.repository_preview = () => ({
      url: "https://exemplo.test/prancha-repo.json",
      id: "repo",
      name: "Repositório de teste",
      description: null,
      website: "https://exemplo.test",
      publicKey: "CHAVEPUBLICA",
      fingerprint: FINGERPRINT,
      extensionCount: 3,
      alreadyAdded: false,
      external: false,
    });
    handlers.repository_add = () => repository();
    await open("Repositórios");
    await userEvent.click((await screen.findAllByRole("button", { name: "Adicionar" }))[0]!);
    await userEvent.type(await screen.findByLabelText("Endereço"), "https://exemplo.test/prancha-repo.json");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

    const dialog = await screen.findByRole("dialog", { name: "Confiar neste repositório?" });
    expect(within(dialog).getByText("CHAVEPUBLICA")).toBeTruthy();
    expect(within(dialog).getByTestId("fingerprint").textContent).toContain("6660 b988");
    expect(within(dialog).getByText(/código de terceiros/)).toBeTruthy();
    expect(calls.some((c) => c.cmd === "repository_add")).toBe(false);

    await userEvent.click(within(dialog).getByRole("button", { name: "Confiar e adicionar" }));
    await waitFor(() => expect(calls.find((c) => c.cmd === "repository_add")?.args.fingerprint).toBe(FINGERPRINT));
  });

  it("avisa que um repositório do Mihon roda sem isolamento antes de confiar", async () => {
    handlers.repository_preview = () => ({
      url: "https://exemplo.test/repo.json",
      id: "mihon-abc",
      name: "Keiyoushi",
      description: null,
      website: null,
      publicKey: FINGERPRINT,
      fingerprint: FINGERPRINT,
      extensionCount: 564,
      alreadyAdded: false,
      external: true,
    });
    await open("Repositórios");
    await userEvent.click((await screen.findAllByRole("button", { name: "Adicionar" }))[0]!);
    await userEvent.type(await screen.findByLabelText("Endereço"), "https://exemplo.test");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

    const dialog = await screen.findByRole("dialog", { name: "Confiar neste repositório?" });
    expect(within(dialog).getByText(/sem o isolamento do Prancha/)).toBeTruthy();
    expect(within(dialog).getByText(/340 MB/)).toBeTruthy();
    expect(within(dialog).queryByText("Chave pública")).toBeNull();
    expect(within(dialog).getByTestId("fingerprint").textContent).toContain("6660 b988");
  });

  it("avisa sobre a troca de chave e não aceita sozinho", async () => {
    handlers.repositories_list = () => [repository({ status: "key_changed", pendingFingerprint: "abcd".repeat(16), pendingPublicKey: "nova" })];
    await open("Repositórios");
    expect(await screen.findByRole("alert")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Revisar" }));
    const dialog = await screen.findByRole("dialog", { name: "A chave deste repositório mudou" });
    expect(within(dialog).getByText(/abcd abcd/)).toBeTruthy();
    await userEvent.click(within(dialog).getByRole("button", { name: "Manter a chave atual" }));
    expect(calls.some((c) => c.cmd === "repository_accept_key")).toBe(false);
  });

  it("explica o efeito antes de remover", async () => {
    handlers.repositories_list = () => [repository()];
    handlers.repository_remove = () => null;
    await open("Repositórios");
    await userEvent.click(await screen.findByRole("button", { name: "Ações de Repositório de teste" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(/extensões já instaladas continuam funcionando/)).toBeTruthy();
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(calls.find((c) => c.cmd === "repository_remove")?.args.id).toBe("repo"));
  });
});

describe("Extensões", () => {
  it("mostra as permissões antes de instalar", async () => {
    handlers.repositories_list = () => [repository()];
    handlers.extension_catalog = () => [catalogItem()];
    handlers.extension_install = () => null;
    await open("Extensões");
    await userEvent.click(await screen.findByRole("radio", { name: "Disponíveis" }));
    await userEvent.click(await screen.findByRole("button", { name: /Extensão de teste/ }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Acessar: exemplo.test")).toBeTruthy();
    expect(within(dialog).getByText(/código de terceiros/)).toBeTruthy();
    await userEvent.click(within(dialog).getByRole("button", { name: "Instalar" }));
    await waitFor(() => expect(calls.find((c) => c.cmd === "extension_install")?.args).toEqual({ repositoryId: "repo", extensionId: "ext" }));
  });

  it("uma extensão do Mihon diz que roda sem isolamento, e não promete o contrário", async () => {
    handlers.repositories_list = () => [repository()];
    handlers.extension_catalog = () => [catalogItem({ runtime: "suwayomi", size: 0, capabilities: { network: true, storage: false, authentication: false, allowedHosts: [] } })];
    await open("Extensões");
    await userEvent.click(await screen.findByRole("radio", { name: "Disponíveis" }));
    await userEvent.click(await screen.findByRole("button", { name: /Extensão de teste/ }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Sem isolamento: acesso aos seus arquivos e à internet")).toBeTruthy();
    expect(within(dialog).getByText(/Esta roda sem isolamento/)).toBeTruthy();
    expect(within(dialog).queryByText(/roda isolada/)).toBeNull();
    expect(within(dialog).queryByText("Tamanho")).toBeNull();
  });

  it("atualizar mostra as duas versões e o acesso novo antes de aplicar", async () => {
    const hosts = { network: true, storage: false, authentication: false };
    handlers.extensions_list = () => [
      {
        id: "ext",
        name: "Extensão de teste",
        version: "1.0.0",
        description: null,
        authors: [],
        icon: null,
        enabled: true,
        repositoryId: "repo",
        repositoryName: "Repositório de teste",
        fingerprint: FINGERPRINT,
        capabilities: { ...hosts, allowedHosts: ["exemplo.test"] },
        sources: [],
        loadError: null,
        availableVersion: "1.1.0",
        installedAt: 1,
        updatedAt: 1,
      },
    ];
    handlers.extension_catalog = () => [
      catalogItem({ version: "1.1.0", installedVersion: "1.0.0", installedHere: true, updateAvailable: true, capabilities: { ...hosts, allowedHosts: ["exemplo.test", "novo.test"] } }),
    ];
    handlers.extension_update = () => null;
    await open("Extensões");
    await userEvent.click(await screen.findByRole("button", { name: "Atualizar para 1.1.0" }));

    const dialog = await screen.findByRole("dialog", { name: "Extensão de teste" });
    expect(within(dialog).getByText("1.0.0 → 1.1.0")).toBeTruthy();
    expect(await within(dialog).findByText(/pede acesso novo: novo\.test\./)).toBeTruthy();
    expect(calls.some((c) => c.cmd === "extension_update")).toBe(false);

    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(calls.find((c) => c.cmd === "extension_update")?.args).toEqual({ id: "ext" }));
  });

  describe("versões novas das extensões", () => {
    const pendingUpdate = (id: string, name: string, newPermissions: string[] = []) => ({ id, name, version: "1.0.0", availableVersion: "1.1.0", newPermissions });
    const installed = (id: string, name: string) => ({
      id,
      name,
      version: "1.0.0",
      description: null,
      authors: [],
      icon: null,
      enabled: true,
      repositoryId: "repo",
      repositoryName: "Repositório de teste",
      fingerprint: FINGERPRINT,
      capabilities: { network: false, storage: false, authentication: false, allowedHosts: [] },
      sources: [],
      loadError: null,
      availableVersion: "1.1.0",
      installedAt: 1,
      updatedAt: 1,
    });

    it("o contador da navegação diz quantas e some sem nenhuma", async () => {
      expect(extensionsNavLabel(0)).toBe("Extensões");
      expect(extensionsNavLabel(1)).toBe("Extensões, 1 atualização disponível");
      expect(extensionsNavLabel(3)).toBe("Extensões, 3 atualizações disponíveis");
      handlers.extension_updates = () => [pendingUpdate("a", "Alfa"), pendingUpdate("b", "Beta")];
      render(<App />);
      const item = await screen.findByRole("button", { name: "Extensões, 2 atualizações disponíveis" });
      expect(within(item).getByTestId("extensions-badge")).toHaveTextContent("2");
    });

    it("Atualizar todas conta o que atualizou e deixa para revisão o que pede permissões novas", async () => {
      handlers.extensions_list = () => [installed("a", "Alfa"), installed("b", "Beta")];
      handlers.extension_updates = () => [pendingUpdate("a", "Alfa"), pendingUpdate("b", "Beta", ["novo.test"])];
      handlers.extensions_update_all = () => ({ updated: [{ id: "a", name: "Alfa", version: "1.1.0" }], failed: [], needsReview: [pendingUpdate("b", "Beta", ["novo.test"])] });
      await open("Extensões, 2 atualizações disponíveis");
      expect(await screen.findByText("2 extensões têm versão nova.")).toBeTruthy();
      await userEvent.click(screen.getByRole("button", { name: "Atualizar todas" }));
      expect(await screen.findByText("Alfa foi atualizada")).toBeTruthy();
      expect(await screen.findByText(/Beta pede permissões novas/)).toBeTruthy();
      expect(calls.filter((c) => c.cmd === "extensions_update_all")).toHaveLength(1);
      expect(calls.some((c) => c.cmd === "extension_update")).toBe(false);
    });

    it("o resumo de Atualizar todas separa sucesso, falha e revisão", () => {
      const none = { updated: [], failed: [], needsReview: [] };
      expect(updateAllSummary(none)).toEqual({ success: null, failure: null, review: null });
      const many = updateAllSummary({
        updated: [
          { id: "a", name: "Alfa", version: "2" },
          { id: "b", name: "Beta", version: "2" },
        ],
        failed: [
          { id: "c", name: "Gama", message: "A assinatura do pacote não confere." },
          { id: "d", name: "Delta", message: "x" },
        ],
        needsReview: [],
      });
      expect(many.success).toBe("2 extensões atualizadas");
      expect(many.failure).toBe("2 extensões não puderam ser atualizadas: Gama, Delta. As versões atuais continuam funcionando.");
      expect(updateAllSummary({ ...none, failed: [{ id: "c", name: "Gama", message: "A assinatura do pacote não confere." }] }).failure).toBe("Gama: A assinatura do pacote não confere.");
    });
  });

  it("o catálogo carrega aos poucos", async () => {
    handlers.repositories_list = () => [repository()];
    handlers.extension_catalog = (args) => {
      const { limit } = args.query as { limit: number };
      return Array.from({ length: Math.min(limit, 150) }, (_, i) => catalogItem({ id: `ext-${i}`, name: `Extensão ${i}` }));
    };
    await open("Extensões");
    await userEvent.click(await screen.findByRole("radio", { name: "Disponíveis" }));
    await screen.findByRole("button", { name: /Extensão 99/ });
    expect(screen.queryByRole("button", { name: /Extensão 100/ })).toBeNull();

    await userEvent.click(screen.getByRole("button", { name: "Carregar mais" }));
    await screen.findByRole("button", { name: /Extensão 149/ });
    expect(screen.queryByRole("button", { name: "Carregar mais" })).toBeNull();
  });

  it("não deixa instalar uma extensão incompatível e diz o motivo", async () => {
    handlers.repositories_list = () => [repository()];
    handlers.extension_catalog = () => [catalogItem({ incompatible: "Exige o Prancha 9.0.0 ou mais novo." })];
    await open("Extensões");
    await userEvent.click(await screen.findByRole("radio", { name: "Disponíveis" }));
    await userEvent.click(await screen.findByRole("button", { name: /Extensão de teste/ }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("Exige o Prancha 9.0.0 ou mais novo.")).toBeTruthy();
    expect((within(dialog).getByRole("button", { name: "Instalar" }) as HTMLButtonElement).disabled).toBe(true);
  });
});

describe("Explorar", () => {
  it("sem fontes, aponta para as extensões", async () => {
    await open("Explorar");
    expect(await screen.findByText("Nenhuma fonte instalada")).toBeTruthy();
  });

  async function searchFor(text: string) {
    const box = await screen.findByRole("searchbox", { name: "Pesquisar nas fontes" });
    await userEvent.clear(box);
    await userEvent.type(box, `${text}{Enter}`);
  }

  it("a pesquisa mostra cada obra com as fontes onde está, sem juntar título só parecido", async () => {
    handlers.sources_list = () => [source("a", "Fonte A"), source("b", "Fonte B"), source("c", "Fonte C")];
    handlers.source_popular = () => ({ results: [], hasMore: false });
    handlers.source_search = (args) => {
      if (args.sourceId === "c") reject("source_failed", "A fonte está em manutenção.");
      return { results: args.sourceId === "a" ? [card(1, "Aurora!"), card(2, "Aurora Boreal")] : [card(3, "aurora", { sourceId: "b", sourceName: null })], hasMore: false };
    };
    await open("Explorar");
    await searchFor("aurora");

    const whereToRead = await screen.findByRole("list", { name: "Onde ler Aurora!" });
    expect(within(whereToRead).getByRole("button", { name: "Abrir Aurora! em Fonte A" })).toBeTruthy();
    expect(await within(whereToRead).findByRole("button", { name: "Abrir aurora em Fonte B" })).toBeTruthy();
    expect(screen.getByText(/Mesmo título em 2 fontes/)).toBeTruthy();
    expect(within(screen.getByRole("list", { name: "Onde ler Aurora Boreal" })).getAllByRole("listitem")).toHaveLength(1);

    // Quem falhou não disse que a obra não está lá.
    expect(await screen.findByText("Fonte C não respondeu.")).toBeTruthy();
    expect(screen.getByText(/A obra pode estar nela/)).toBeTruthy();
    expect(await screen.findByText("2 de 3 fontes responderam")).toBeTruthy();
    expect(calls.filter((c) => c.cmd === "source_search").map((c) => c.args.query)).toEqual(["aurora", "aurora", "aurora"]);
    await waitFor(() => expect(calls.find((c) => c.cmd === "set_setting" && c.args.key === "online.searchHistory")?.args.value).toEqual(["aurora"]));
  });

  it("tentar de novo consulta só a fonte que falhou e mantém o resto na tela", async () => {
    let down = true;
    handlers.sources_list = () => [source("a", "Fonte A"), source("b", "Fonte B")];
    handlers.source_popular = () => ({ results: [], hasMore: false });
    handlers.source_search = (args) => {
      if (args.sourceId === "b" && down) reject("source_failed", "A fonte está em manutenção.");
      return { results: [card(args.sourceId === "a" ? 1 : 2, "Lume", { sourceId: String(args.sourceId) })], hasMore: false };
    };
    await open("Explorar");
    await searchFor("lume");
    await userEvent.click(await screen.findByText("Fonte B não respondeu."));
    expect(screen.getByRole("button", { name: "Abrir Lume em Fonte A" })).toBeTruthy();

    const before = calls.filter((c) => c.cmd === "source_search" && c.args.sourceId === "a").length;
    down = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("button", { name: "Abrir Lume em Fonte B" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Abrir Lume em Fonte A" })).toBeTruthy();
    expect(calls.filter((c) => c.cmd === "source_search" && c.args.sourceId === "a")).toHaveLength(before);
    expect(screen.queryByText(/não respondeu/)).toBeNull();
    expect(await screen.findByText("2 fontes consultadas")).toBeTruthy();
  });

  it("sem resultado, não afirma que a obra não existe enquanto faltar fonte", async () => {
    handlers.sources_list = () => [source("a", "Fonte A"), source("b", "Fonte B")];
    handlers.source_popular = () => ({ results: [], hasMore: false });
    handlers.source_search = (args) => (args.sourceId === "a" ? reject("source_failed", "Fora do ar.") : { results: [], hasMore: false });
    await open("Explorar");
    await searchFor("vazio");
    expect(await screen.findByText(/As fontes que não responderam podem ter/)).toBeTruthy();
  });

  it("mostra o que passou e oferece conferir de novo só a fonte que ficou sem resposta", async () => {
    handlers.sources_list = () => [source("a", "Fonte A"), source("b", "Fonte B")];
    const asked: string[] = [];
    let answered = false;
    handlers.source_popular = (args) => {
      asked.push(String(args.sourceId));
      if (args.sourceId === "b") return { results: [card(9, "Da outra")], hasMore: false, unverified: 0 };
      return answered ? { results: [card(1, "Conferida"), card(2, "Depois")], hasMore: false, unverified: 0 } : { results: [card(1, "Conferida")], hasMore: false, unverified: 1 };
    };
    handlers.source_search = handlers.source_popular;
    await open("Explorar");
    // A tela guarda a pesquisa do teste anterior.
    await searchFor("");
    const section = await screen.findByRole("region", { name: "Fonte A" });
    expect(await within(section).findByRole("button", { name: /Conferida/ })).toBeTruthy();
    expect(within(section).getByText(/Não deu para conferir os detalhes de 1 obra agora\./)).toBeTruthy();
    await screen.findByRole("button", { name: /Da outra/ });
    expect(screen.getAllByRole("button", { name: "Tentar de novo" })).toHaveLength(1);

    answered = true;
    asked.length = 0;
    await userEvent.click(within(section).getByRole("button", { name: "Tentar de novo" }));
    expect(await within(section).findByRole("button", { name: /Depois/ })).toBeTruthy();
    expect(within(section).queryByText(/Não deu para conferir/)).toBeNull();
    expect(asked).toEqual(["a"]);
  });

  it("com uma fonte só, a pesquisa continua na grade daquela fonte", async () => {
    handlers.sources_list = () => [source("a", "Fonte A")];
    handlers.source_popular = () => ({ results: [], hasMore: false });
    handlers.source_search = () => ({ results: [card(1, "Sozinha")], hasMore: false });
    await open("Explorar");
    await searchFor("sozinha");
    expect(await within(await screen.findByRole("region", { name: "Fonte A" })).findByRole("button", { name: /Sozinha/ })).toBeTruthy();
  });

  it("depois de o site liberar e recusar, o aviso é um só e dá o caminho", async () => {
    const protectedError = "Este site pede uma verificação anti-robô, que só você pode passar.";
    handlers.sources_list = () => [source("a", "Fonte A"), source("b", "Fonte B")];
    handlers.source_popular = (args) => (args.sourceId === "a" ? reject("source_protected", protectedError) : { results: [card(1, "Lista da B", { sourceId: "b" })], hasMore: false });
    handlers.source_search = () => ({ results: [], hasMore: false });
    handlers.source_verify = () => true;
    await open("Explorar");
    await userEvent.click(await screen.findByRole("button", { name: "Limpar pesquisa" }).catch(() => screen.findByRole("radio", { name: /Populares/ })));

    const blocked = await screen.findByRole("region", { name: "Fonte A" });
    expect(await within(blocked).findByText(protectedError)).toBeTruthy();
    await userEvent.click(within(blocked).getByRole("button", { name: "Verificar no site" }));

    expect(await within(blocked).findByText(/mesmo depois da verificação/)).toBeTruthy();
    await waitFor(() => expect(calls.filter((c) => c.cmd === "source_popular" && c.args.sourceId === "a").length).toBeGreaterThan(1));
    expect(await within(blocked).findByText(/mesmo depois da verificação/)).toBeTruthy();
    expect(within(blocked).queryByText(protectedError)).toBeNull();
    expect(within(blocked).queryByRole("button", { name: "Verificar no site" })).toBeNull();

    await userEvent.click(within(blocked).getByRole("button", { name: "Procurar em outras fontes" }));
    expect(document.activeElement).toBe(screen.getByRole("searchbox", { name: "Pesquisar nas fontes" }));
  });

  const obras = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, i) => card(from + i, `Obra ${from + i}`));
  const shownInSource = () => within(screen.getByRole("region", { name: "Fonte A" })).queryAllByRole("listitem").length;

  it("mostra de 10 em 10 e só pede outra página quando falta obra", async () => {
    handlers.sources_list = () => [source("a", "Fonte A")];
    handlers.source_popular = (args) => (args.page === 1 ? { results: obras(1, 15), hasMore: true } : { results: obras(15, 24), hasMore: false });
    handlers.source_search = () => ({ results: [], hasMore: false });
    await open("Explorar");
    await userEvent.click(await screen.findByRole("radio", { name: /Populares/ }));
    expect(await screen.findByRole("button", { name: /Obra 10$/ })).toBeTruthy();
    expect(shownInSource()).toBe(10);
    expect(calls.filter((c) => c.cmd === "source_popular")).toHaveLength(1);

    await userEvent.click(screen.getByRole("button", { name: "Mostrar mais" }));
    expect(await screen.findByRole("button", { name: /Obra 20$/ })).toBeTruthy();
    expect(shownInSource()).toBe(20);
    expect(screen.getAllByRole("button", { name: /Obra 15$/ })).toHaveLength(1);

    await userEvent.click(screen.getByRole("button", { name: "Mostrar mais" }));
    expect(await screen.findByRole("button", { name: /Obra 24$/ })).toBeTruthy();
    expect(shownInSource()).toBe(24);
    expect(screen.queryByRole("button", { name: "Mostrar mais" })).toBeNull();
  });

  it("completa a leva de 10 quando a fonte manda poucas obras por página", async () => {
    handlers.sources_list = () => [source("a", "Fonte A")];
    handlers.source_popular = (args) => {
      const page = Number(args.page);
      return { results: obras((page - 1) * 4 + 1, page * 4), hasMore: page < 3 };
    };
    handlers.source_search = () => ({ results: [], hasMore: false });
    await open("Explorar");
    await userEvent.click(await screen.findByRole("radio", { name: /Populares/ }));
    await screen.findByRole("button", { name: "Mostrar mais" });
    await waitFor(() => expect(shownInSource()).toBe(10));
    expect(calls.filter((c) => c.cmd === "source_popular")).toHaveLength(3);

    await userEvent.click(screen.getByRole("button", { name: "Mostrar mais" }));
    await waitFor(() => expect(shownInSource()).toBe(12));
    expect(screen.queryByRole("button", { name: "Mostrar mais" })).toBeNull();
  });
});

describe("Obra e capítulos", () => {
  const view = (chapters: ChapterView[], overrides = {}) => ({
    ...card(1, "Obra"),
    chapters,
    readStatus: "unread",
    chapterCount: chapters.length,
    chaptersRead: 0,
    resume: chapters[0] ? { chapterId: chapters[0].id, title: chapters[0].title, progress: null, state: "unread" } : null,
    collections: [],
    sourceError: null,
    sourceProtected: false,
    groups: [],
    ...overrides,
  });

  async function openSeries() {
    handlers.sources_list = () => [source("a", "Fonte A")];
    handlers.source_popular = () => ({ results: [card(1, "Obra")], hasMore: false });
    handlers.source_search = () => ({ results: [card(1, "Obra")], hasMore: false });
    await open("Explorar");
    await userEvent.click(await screen.findByRole("button", { name: /Obra/ }));
  }

  it("distingue os estados do capítulo e omite o que a fonte não informou", async () => {
    const chapters = [chapter(1, "Disponível"), chapter(2, "Baixado", { state: "downloaded" }), chapter(3, "Offline", { state: "offline", comicId: 9, progress: { pageIndex: 2, pageCount: 5 }, readState: "in_progress" }), chapter(4, "Visto", { progress: { pageIndex: 1, pageCount: 5 } })];
    handlers.series_stored = () => view(chapters);
    handlers.series_open = () => view(chapters);
    await openSeries();
    const rows = await screen.findAllByTestId("chapter");
    expect(rows).toHaveLength(4);
    const text = rows.map((row) => row.textContent ?? "").join("|");
    expect(text).toContain("Disponível online");
    expect(text).toContain("Baixado");
    expect(text).toContain("Na biblioteca");
    expect(text).toContain("Página 3 de 5");
    // Progresso de um capítulo não lido (só aberto, sem leitura efetiva) não aparece.
    expect(text).not.toContain("Página 2 de 5");
    expect(screen.queryByText("Autoria")).toBeNull();
    expect(screen.queryByText("Gêneros")).toBeNull();
  });

  it("grupos de tradução: mostra o grupo, esconde o escolhido e aponta capítulos faltando", async () => {
    const chapters = [
      chapter(1, "Início", { number: "1", group: "Alfa" }),
      chapter(2, "Início", { number: "1", group: "Beta" }),
      chapter(3, "Meio", { number: "2", group: "Alfa" }),
      chapter(4, "Depois", { number: "5", group: "Alfa" }),
    ];
    const groups = [
      { name: "Alfa", chapters: 3, hidden: false },
      { name: "Beta", chapters: 1, hidden: false },
    ];
    handlers.series_stored = () => view(chapters, { groups });
    handlers.series_open = () => view(chapters, { groups });
    handlers.series_set_hidden_groups = (args) =>
      view(
        chapters.map((c) => ({ ...c, hidden: (args.hidden as string[]).includes(c.group ?? "") })),
        { groups: groups.map((g) => ({ ...g, hidden: (args.hidden as string[]).includes(g.name) })) },
      );
    await openSeries();
    expect(await screen.findAllByTestId("chapter")).toHaveLength(4);
    expect(screen.getByTestId("missing-chapters").textContent).toBe("Faltam 2 capítulos (3–4)");
    const filter = screen.getByRole("group", { name: "Grupos de tradução" });
    const beta = within(filter).getByRole("button", { name: /Beta/ });
    expect(beta.getAttribute("aria-pressed")).toBe("true");
    expect(screen.getAllByTestId("chapter").filter((row) => row.textContent?.includes("Beta"))).toHaveLength(1);

    await userEvent.click(beta);
    await waitFor(() => expect(screen.getAllByTestId("chapter")).toHaveLength(3));
    expect(calls.find((c) => c.cmd === "series_set_hidden_groups")?.args).toEqual({ id: 1, hidden: ["Beta"] });
    expect(within(filter).getByRole("button", { name: /Beta/ }).getAttribute("aria-pressed")).toBe("false");
    // O último grupo à vista não pode ser escondido.
    expect(within(filter).getByRole("button", { name: /Alfa/ })).toBeDisabled();
  });

  it("obra parecida: avisa sem bloquear, abre a outra e some ao dispensar", async () => {
    const chapters = [chapter(1, "Um")];
    handlers.series_stored = () => view(chapters);
    handlers.series_open = () => view(chapters);
    handlers.series_similar = () => ({
      inLibrary: false,
      items: [
        { kind: "series", id: 7, title: "Obra", sourceName: "Fonte B", chaptersRead: 3, chapterCount: 10, byMal: false },
        { kind: "comics", series: "Obra", count: 2, firstId: 42 },
      ],
    });
    handlers.comic_details = () => null;
    await openSeries();
    const notice = await screen.findByTestId("similar-notice");
    expect(notice.textContent).toContain("Você já tem esta obra na biblioteca");
    expect(within(notice).getByRole("button", { name: "Obra em Fonte B, 3 de 10 capítulos lidos" })).toBeTruthy();
    expect(within(notice).getByRole("button", { name: "Obra, 2 arquivos locais" })).toBeTruthy();
    expect(calls.find((c) => c.cmd === "series_similar")?.args).toEqual({ id: 1 });
    // O aviso não tira nada do lugar: favoritar e ler continuam ali.
    expect(screen.getByTestId("series-favorite")).toBeTruthy();
    expect(screen.getAllByTestId("chapter")).toHaveLength(1);

    await userEvent.click(within(notice).getByRole("button", { name: "Dispensar aviso" }));
    expect(screen.queryByTestId("similar-notice")).toBeNull();
  });

  it("obra parecida: abrir a da outra fonte navega até ela", async () => {
    handlers.series_stored = (args) => (args.id === 7 ? { ...view([chapter(5, "Cinco")]), ...card(7, "Obra (outra)") } : view([chapter(1, "Um")]));
    handlers.series_open = handlers.series_stored;
    handlers.series_similar = (args) => (args.id === 1 ? { inLibrary: true, items: [{ kind: "series", id: 7, title: "Obra", sourceName: null, chaptersRead: 0, chapterCount: 0, byMal: true }] } : { inLibrary: true, items: [] });
    await openSeries();
    const notice = await screen.findByTestId("similar-notice");
    expect(notice.textContent).toContain("também está na biblioteca");
    expect(notice.textContent).toContain("mesma obra no MyAnimeList");
    await userEvent.click(within(notice).getByRole("button", { name: "Obra em fonte não instalada" }));
    expect(await screen.findByRole("heading", { name: "Obra (outra)" })).toBeTruthy();
    expect(screen.queryByTestId("similar-notice")).toBeNull();
  });

  it("trocar de fonte: lista as fontes com a obra, mostra o que passa e abre a nova", async () => {
    handlers.series_stored = (args) => (args.id === 8 ? { ...view([chapter(5, "Cinco")]), ...card(8, "Obra", { sourceName: "Fonte B" }) } : view([chapter(1, "Um")]));
    handlers.series_open = handlers.series_stored;
    handlers.series_similar = () => ({ inLibrary: true, items: [] });
    await openSeries();
    handlers.sources_list = () => [source("a", "Fonte A"), source("b", "Fonte B"), source("c", "Fonte C")];
    handlers.series_migration_candidates = (args) =>
      args.sourceId === "b" ? [{ ...card(8, "Obra", { sourceName: "Fonte B" }), score: 100 }] : args.sourceId === "c" ? [{ ...card(9, "Obra 2", { sourceName: "Fonte C" }), score: 70 }] : [];
    handlers.series_migration_preview = () => ({ chapterCount: 12, read: 5, carried: 4, downloads: 1 });
    handlers.series_migrate = () => ({ chapterCount: 12, read: 5, carried: 4, downloads: 1 });
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações para Obra" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: /Trocar de fonte/ }));
    const list = await screen.findByRole("list", { name: "Fontes com esta obra" });
    await waitFor(() => expect(within(list).getAllByRole("button")).toHaveLength(2));
    expect(within(list).getAllByRole("button")[0]!.textContent).toContain("Fonte B");
    expect(calls.filter((c) => c.cmd === "series_migration_candidates").map((c) => c.args.sourceId)).toEqual(["a", "b", "c"]);

    await userEvent.click(within(list).getAllByRole("button")[0]!);
    const plan = await screen.findByTestId("migration-plan");
    expect(plan.textContent).toContain("12 capítulos");
    expect(plan.textContent).toContain("4 de 5 lidos passam");
    expect(plan.textContent).toContain("1 baixado passa");
    expect(plan.textContent).toContain("1 lido não existe nesta fonte");
    expect(calls.find((c) => c.cmd === "series_migration_preview")?.args).toMatchObject({ from: 1, to: 8 });

    await userEvent.click(screen.getByRole("button", { name: "Trocar" }));
    expect(calls.find((c) => c.cmd === "series_migrate")?.args).toMatchObject({ from: 1, to: 8 });
    expect(await screen.findByRole("heading", { name: "Obra" })).toBeTruthy();
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(await screen.findByText("Cinco")).toBeTruthy();
  });

  it("com a fonte fora do ar, mostra o último conhecido e deixa ler o que é local", async () => {
    const chapters = [chapter(1, "Local", { state: "offline", comicId: 9 })];
    handlers.series_stored = () => view(chapters);
    handlers.series_open = () => view(chapters, { sourceError: "Não foi possível falar com a fonte." });
    await openSeries();
    expect(await screen.findByText("A fonte não respondeu")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Ler" })).toBeTruthy();
  });

  it("no celular o topo da obra fica só com o ⋮, e as ações vão para baixo da capa", async () => {
    const phone = window.matchMedia;
    window.matchMedia = (query: string) => ({ ...phone(query), matches: query.includes("max-width") || phone(query).matches }) as MediaQueryList;
    try {
      const chapters = [chapter(1, "Um", { order: 0 }), chapter(2, "Dois", { order: 1 })];
      const reading = { readStatus: "reading", chaptersRead: 1, resume: { chapterId: 2, title: "Dois", progress: null, state: "unread" } };
      handlers.series_stored = () => view(chapters, reading);
      handlers.series_open = () => view(chapters, reading);
      await openSeries();
      const header = (await screen.findByRole("heading", { name: "Obra" })).closest("header")!;
      expect(within(header).getAllByRole("button").map((b) => b.getAttribute("aria-label"))).toEqual(["Voltar", "Mais ações para Obra"]);
      const tiles = screen.getByRole("group", { name: "Ações para Obra" });
      expect(within(tiles).getAllByRole("button").map((b) => b.getAttribute("aria-label"))).toEqual(["Favoritar", "Coleções", "Acompanhar"]);
      // Só ícones, sem texto.
      expect(tiles.textContent).toBe("");
      await userEvent.click(within(tiles).getByTestId("series-favorite"));
      await waitFor(() => expect(calls.some((c) => c.cmd === "series_set_favorite")).toBe(true));
      expect(screen.getByRole("button", { name: "Continuar" })).toBeTruthy();
      await userEvent.click(within(header).getByRole("button", { name: "Mais ações para Obra" }));
      expect(await screen.findByRole("menuitem", { name: /Procurar em outras fontes/ })).toBeTruthy();
    } finally {
      window.matchMedia = phone;
    }
  });

  it("no celular o capítulo só mostra o nome: tocar lê, o toque longo traz as ações, e os dados da obra ficam em Ver mais", async () => {
    const phone = window.matchMedia;
    window.matchMedia = (query: string) => ({ ...phone(query), matches: query.includes("max-width") || phone(query).matches }) as MediaQueryList;
    try {
      const chapters = [chapter(1, "Um", { order: 0 }), chapter(2, "Dois", { order: 1 })];
      handlers.series_stored = () => view(chapters, { author: "Fulana", status: "ongoing" });
      handlers.series_open = handlers.series_stored;
      handlers.chapters_set_read = () => [{ id: 2, seriesId: 1, readState: "read", isNew: false, completedAt: 1 }];
      await openSeries();
      const rows = await screen.findAllByTestId("chapter");
      const dois = rows.find((row) => row.textContent?.includes("Dois"))!;
      // Só o botão do capítulo: sem Ler, sem caixa de seleção e sem os ícones de ação.
      expect(within(dois).getAllByRole("button").map((b) => b.getAttribute("aria-label"))).toEqual(["Ler 2 Dois"]);
      expect(within(dois).queryByRole("checkbox")).toBeNull();

      // Situação à vista; autoria só depois de Ver mais.
      expect(screen.getByTestId("series-status").textContent).toBe("Em publicação");
      expect(screen.getByText("Fulana")).not.toBeVisible();
      await userEvent.click(screen.getByRole("button", { name: "Ver mais" }));
      expect(screen.getByText("Fulana")).toBeVisible();

      fireEvent.contextMenu(dois);
      const sheet = await screen.findByRole("menu", { name: "Ações de 2 Dois" });
      expect(within(sheet).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Marcar como lido", "Marcar anteriores como lidos", "Baixar", "Selecionar"]);
      await userEvent.click(within(sheet).getByRole("menuitem", { name: "Marcar como lido" }));
      await waitFor(() => expect(calls.find((c) => c.cmd === "chapters_set_read")?.args).toEqual({ ids: [2], read: true }));

      // Selecionar mostra as caixas e o toque passa a marcar; o X limpa.
      await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
      fireEvent.contextMenu(screen.getAllByTestId("chapter").find((row) => row.textContent?.includes("Dois"))!);
      await userEvent.click(within(await screen.findByRole("menu")).getByRole("menuitem", { name: "Selecionar" }));
      expect(await screen.findByRole("heading", { name: "1 selecionado" })).toBeTruthy();
      const um = screen.getAllByTestId("chapter").find((row) => row.textContent?.includes("Um"))!;
      await userEvent.click(within(um).getByRole("button", { name: "Selecionar 1 Um" }));
      expect(screen.getByRole("heading", { name: "2 selecionados" })).toBeTruthy();
      await userEvent.click(screen.getByRole("button", { name: "Limpar seleção" }));
      expect(screen.getByRole("heading", { name: "Capítulos" })).toBeTruthy();
      expect(calls.some((c) => c.cmd === "chapter_open")).toBe(false);
    } finally {
      window.matchMedia = phone;
    }
  });

  it("todo capítulo tem Ler, sem precisar baixar, e a obra continua de onde parou", async () => {
    const chapters = [chapter(1, "Um", { order: 0, progress: { pageIndex: 4, pageCount: 5 }, readState: "read", completedAt: 1 }), chapter(2, "Dois", { order: 1 }), chapter(3, "Três", { order: 2 })];
    const reading = { readStatus: "reading", chaptersRead: 1, resume: { chapterId: 2, title: "Dois", progress: null, state: "unread" } };
    handlers.series_stored = () => view(chapters, reading);
    handlers.series_open = () => view(chapters, reading);
    handlers.chapter_open = () => reject("source_error", "Fora do ar.");
    await openSeries();
    const rows = await screen.findAllByTestId("chapter");
    for (const row of rows) expect(within(row).getByRole("button", { name: "Ler" })).toBeTruthy();
    const first = rows.find((row) => row.textContent?.includes("Um"))!;
    expect(first.textContent).toContain("Lido");
    expect(first.dataset.readState).toBe("read");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await waitFor(() => expect(calls.find((c) => c.cmd === "chapter_open")?.args.id).toBe(2));
    expect(calls.some((c) => c.cmd === "downloads_enqueue")).toBe(false);
    expect(await screen.findByText("Fora do ar.")).toBeTruthy();
  });

  it("o leitor avisa a página na tela, para ela passar na frente na fila da fonte", async () => {
    const chapters = [chapter(1, "Um", { order: 0 })];
    handlers.series_stored = () => view(chapters);
    handlers.series_open = () => view(chapters);
    handlers.chapter_open = () => ({ id: 1, seriesId: 1, seriesTitle: "Obra", title: "Um", pageCount: 12, start: { pageIndex: 3, pageCount: 12, scrollRatio: 0, updatedAt: 0 }, previousId: null, nextId: null, comicId: null, genres: [], readerMode: "single", readerDirection: "ltr" });
    const preloaded: string[] = [];
    class FakeImage {
      decoding = "auto";
      fetchPriority = "auto";
      onload: (() => void) | null = null;
      set src(url: string) {
        if (url) preloaded.push(url);
      }
    }
    vi.stubGlobal("Image", FakeImage);
    await openSeries();
    await userEvent.click(await screen.findByRole("button", { name: "Ler" }));
    await screen.findByRole("img", { name: "Página 4" });
    // Num capítulo online, quatro páginas à frente e uma atrás.
    await waitFor(() => expect(preloaded.map((url) => url.split("/online-page/1/")[1])).toEqual(["4", "5", "6", "7", "2"]));
    const focus = () => calls.filter((c) => c.cmd === "chapter_focus").map((c) => c.args);
    await waitFor(() => expect(focus().at(-1)).toEqual({ id: 1, index: 3 }));
    await userEvent.keyboard("{ArrowRight}");
    await waitFor(() => expect(focus().at(-1)).toEqual({ id: 1, index: 4 }));
  });

  it("baixa um capítulo, só os selecionados ou todos", async () => {
    const chapters = [chapter(1, "Um"), chapter(2, "Dois"), chapter(3, "Três")];
    handlers.series_stored = () => view(chapters);
    handlers.series_open = () => view(chapters);
    handlers.downloads_enqueue = () => [];
    await openSeries();
    await screen.findAllByTestId("chapter");
    await userEvent.click(screen.getByRole("button", { name: "Baixar todos os capítulos" }));
    await waitFor(() => expect(calls.filter((c) => c.cmd === "downloads_enqueue").at(-1)?.args.chapterIds).toEqual([3, 2, 1]));
    await userEvent.click(screen.getByLabelText("Selecionar Dois"));
    await userEvent.click(screen.getByRole("button", { name: "Baixar 1 capítulo selecionado" }));
    await waitFor(() => expect(calls.filter((c) => c.cmd === "downloads_enqueue").at(-1)?.args.chapterIds).toEqual([2]));
  });

  it("favoritar e guardar em pasta valem para a obra, como para uma HQ", async () => {
    const chapters = [chapter(1, "Um")];
    handlers.series_stored = () => view(chapters);
    handlers.series_open = () => view(chapters);
    handlers.series_set_favorite = () => null;
    handlers.list_collections = () => [{ id: 7, name: "Lendo agora", comicCount: 0, preview: [], createdAt: 1, updatedAt: 1 }];
    handlers.series_set_collections = () => null;
    await openSeries();
    await userEvent.click(await screen.findByRole("button", { name: "Favoritar" }));
    expect(calls.find((c) => c.cmd === "series_set_favorite")?.args).toEqual({ id: 1, favorite: true });
    expect(await screen.findByRole("button", { name: "Favorito" })).toBeTruthy();

    await userEvent.click(within(screen.getByRole("main")).getByRole("button", { name: "Coleções" }));
    await userEvent.click(await screen.findByRole("checkbox", { name: /Lendo agora/ }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar coleções" }));
    await waitFor(() => expect(calls.find((c) => c.cmd === "series_set_collections")?.args).toEqual({ id: 1, collectionIds: [7] }));
  });

  it("se o site liberar e recusar mesmo assim, para de oferecer a verificação e leva às outras fontes", async () => {
    const chapters = [chapter(1, "Um")];
    handlers.series_stored = () => view(chapters);
    handlers.series_open = () => view(chapters, { sourceError: "Este site pede uma verificação anti-robô, que só você pode passar.", sourceProtected: true });
    handlers.source_verify = () => true;
    await openSeries();
    await userEvent.click(await screen.findByRole("button", { name: "Verificar no site" }));
    expect(await screen.findByText(/mesmo depois da verificação/)).toBeTruthy();
    expect(screen.queryByText(/que só você pode passar/)).toBeNull();
    expect(screen.queryByRole("button", { name: "Verificar no site" })).toBeNull();

    const before = calls.filter((c) => c.cmd === "source_search").length;
    await userEvent.click(within(screen.getByRole("alert")).getByRole("button", { name: "Procurar em outras fontes" }));
    await waitFor(() => expect(calls.filter((c) => c.cmd === "source_search").length).toBeGreaterThan(before));
    expect(calls.filter((c) => c.cmd === "source_search").at(-1)?.args.query).toBe("Obra");
  });

  it("um site com verificação oferece abrir o site, e tenta de novo quando a janela fecha", async () => {
    const chapters = [chapter(1, "Um")];
    let protectedNow = true;
    handlers.series_stored = () => view(chapters);
    handlers.series_open = () => (protectedNow ? view(chapters, { sourceError: "Este site pede uma verificação anti-robô, que só você pode passar.", sourceProtected: true }) : view(chapters));
    handlers.source_verify = () => {
      protectedNow = false;
      return null;
    };
    await openSeries();
    await userEvent.click(await screen.findByRole("button", { name: "Verificar no site" }));
    await waitFor(() => expect(calls.find((c) => c.cmd === "source_verify")?.args).toEqual({ seriesId: 1 }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Verificar no site" })).toBeNull());
  });
});

describe("Downloads", () => {
  function download(overrides: Partial<DownloadView> = {}): DownloadView {
    return { id: 1, chapterId: 1, seriesId: 1, seriesTitle: "Obra", chapterTitle: "Capítulo 1", sourceName: "Fonte A", status: "running", pagesDone: 2, pagesTotal: 5, bytes: 2048, error: null, comicId: null, createdAt: 1, finishedAt: null, ...overrides };
  }

  it("mostra obra, capítulo, fonte, progresso e estado, com as ações de cada estado", async () => {
    handlers.downloads_list = () => [download(), download({ id: 2, chapterTitle: "Capítulo 2", status: "paused" }), download({ id: 3, chapterTitle: "Capítulo 3", status: "failed", error: "Página 2: o servidor respondeu 500." }), download({ id: 4, chapterTitle: "Capítulo 4", status: "completed", comicId: 7 })];
    handlers.download_pause = () => null;
    handlers.download_resume = () => null;
    handlers.download_retry = () => null;
    await open("Downloads");
    const rows = await screen.findAllByTestId("download");
    expect(rows[0]!.textContent).toContain("Obra");
    expect(rows[0]!.textContent).toContain("Fonte A");
    expect(rows[0]!.textContent).toContain("2 de 5 páginas");
    expect(within(rows[0]!).getByRole("progressbar").getAttribute("aria-valuenow")).toBe("40");
    expect(rows[2]!.textContent).toContain("o servidor respondeu 500");
    expect(rows[2]!.textContent).toContain("2 de 5 páginas já salvas");
    expect(rows[0]!.textContent).not.toContain("já salvas");
    expect(within(rows[3]!).getByRole("button", { name: "Ler" })).toBeTruthy();

    await userEvent.click(screen.getByRole("button", { name: "Pausar Capítulo 1" }));
    await userEvent.click(screen.getByRole("button", { name: "Retomar Capítulo 2" }));
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => {
      expect(calls.find((c) => c.cmd === "download_pause")?.args.id).toBe(1);
      expect(calls.find((c) => c.cmd === "download_resume")?.args.id).toBe(2);
      expect(calls.find((c) => c.cmd === "download_retry")?.args.id).toBe(3);
    });
  });

  it("pausa, retoma e cancela todos de uma vez, e põe um na frente", async () => {
    let list = [download(), download({ id: 2, chapterTitle: "Capítulo 2", status: "queued" }), download({ id: 3, chapterTitle: "Capítulo 3", status: "queued" })];
    const all = (status: DownloadView["status"]) => () => {
      list = list.map((item) => ({ ...item, status }));
      return null;
    };
    handlers.downloads_list = () => list;
    handlers.download_now = () => null;
    handlers.downloads_pause_all = all("paused");
    handlers.downloads_resume_all = all("queued");
    handlers.downloads_cancel_all = all("cancelled");
    await open("Downloads");
    await screen.findAllByTestId("download");

    expect(screen.queryByRole("button", { name: "Baixar Capítulo 1 agora" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Baixar Capítulo 3 agora" }));
    await waitFor(() => expect(calls.find((c) => c.cmd === "download_now")?.args.id).toBe(3));

    await userEvent.click(screen.getByRole("button", { name: "Pausar todos" }));
    await userEvent.click(await screen.findByRole("button", { name: "Retomar todos" }));
    expect(await screen.findByRole("button", { name: "Pausar todos" })).toBeTruthy();

    await userEvent.click(screen.getByRole("button", { name: "Cancelar todos" }));
    expect(calls.some((c) => c.cmd === "downloads_cancel_all")).toBe(false);
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Cancelar todos" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Pausar todos" })).toBeNull());
    expect(calls.some((c) => c.cmd === "downloads_cancel_all")).toBe(true);
  });

  it("com um download só, não mostra as ações em massa", async () => {
    handlers.downloads_list = () => [download()];
    await open("Downloads");
    await screen.findAllByTestId("download");
    expect(screen.queryByRole("button", { name: "Pausar todos" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Cancelar todos" })).toBeNull();
  });
});

describe("regras puras", () => {
  it("histórico: mais nova primeiro, sem repetir e com limite", () => {
    expect(nextHistory(["Aurora"], "  aurora ")).toEqual(["aurora"]);
    expect(nextHistory(["a"], "   ")).toEqual(["a"]);
    expect(nextHistory(Array.from({ length: 8 }, (_, i) => `q${i}`), "nova")).toHaveLength(8);
  });

  it("títulos: junta só os iguais, sem contar caixa, acento e pontuação", () => {
    expect(titleKey("Ação: Total!")).toBe(titleKey("acao  total"));
    expect(titleKey("Aurora")).not.toBe(titleKey("Aurora Boreal"));
    expect(titleKey("Aurora (Novel)")).not.toBe(titleKey("Aurora"));
    expect(titleKey("がく")).not.toBe(titleKey("かく"));
    expect(titleKey("!!!")).toBe("!!!");
  });

  it("títulos: o pesquisado vem primeiro, e a ordem não muda com mais uma fonte", () => {
    const ids = (cards: SeriesCard[], query: string) => groupByTitle(cards, query).map((group) => group.entries.map((entry) => entry.id));
    const some = [card(1, "A Volta de Lume"), card(2, "Lume Dourado"), card(3, "Lume")];
    expect(ids(some, "lume")).toEqual([[3], [2], [1]]);
    expect(ids([...some, card(4, "LUME!"), card(5, "A volta de lume")], "lume")).toEqual([[3, 4], [2], [1, 5]]);
    expect(groupByTitle(some, "lume")[0]?.title).toBe("Lume");
  });

  it("ordena os capítulos pela posição informada pela fonte", () => {
    const chapters = [chapter(2, "b", { order: 1 }), chapter(1, "a", { order: 0 }), chapter(3, "c", { order: 2 })];
    expect(sortedChapters(chapters, "asc").map((c) => c.title)).toEqual(["a", "b", "c"]);
    expect(sortedChapters(chapters, "desc").map((c) => c.title)).toEqual(["c", "b", "a"]);
  });

  it("capítulos em sequência começam onde o anterior termina", () => {
    const session = (id: number, pageCount: number, comicId: number | null = null) => ({ id, seriesId: 1, seriesTitle: "Obra", title: `Cap ${id}`, pageCount, start: { pageIndex: 0, pageCount, scrollRatio: 0, updatedAt: 0 }, previousId: null, nextId: null, number: String(id), nextNumber: null, comicId, genres: [], readerMode: null, readerDirection: null });
    expect(chapterStream([session(7, 6), session(8, 5, 3), session(9, 2)])).toEqual([
      { id: 7, title: "Cap 7", first: 0, count: 6, guidedComicId: null, gap: null, bookmark: { kind: "chapter", id: 7 } },
      { id: 8, title: "Cap 8", first: 6, count: 5, guidedComicId: 3, gap: null, bookmark: { kind: "chapter", id: 8 } },
      { id: 9, title: "Cap 9", first: 11, count: 2, guidedComicId: null, gap: null, bookmark: { kind: "chapter", id: 9 } },
    ]);
    // Do 9 para o 12, faltam o 10 e o 11; o 12.5 não abre buraco.
    const [, twelve, half] = chapterStream([session(9, 2), { ...session(12, 3), number: "12" }, { ...session(13, 1), number: "12.5" }]);
    expect(twelve!.gap).toBe("Faltam 2 capítulos (10–11)");
    expect(half!.gap).toBeNull();
  });

  it("capítulos faltando contam pela parte inteira e ignoram o que não é número", () => {
    expect(missingChapters(["1", "2", "5", "5.5", "Extra", null, "7"])).toEqual({ count: 3, ranges: [{ from: 3, to: 4 }, { from: 6, to: 6 }] });
    expect(missingChapters(["16", "16.5", "17"]).count).toBe(0);
    expect(missingChapters(["5", "6"]).count).toBe(0);
    expect(missingChapters(["1", "500"]).count).toBe(0);
    expect(missingChapters([]).count).toBe(0);
    expect(missingLabel(missingChapters(["1", "3"]))).toBe("Falta 1 capítulo (2)");
    expect(missingLabel(missingChapters(["1", "4", "6"]))).toBe("Faltam 3 capítulos (2–3, 5)");
    expect(missingBetween("4", "4.5")).toBeNull();
    expect(missingBetween("Extra", "9")).toBeNull();
    expect(missingBetween("3", "6")).toEqual({ from: 4, to: 5 });
  });

  it("um capítulo só termina quando está marcado como lido, não pela página guardada", () => {
    const atLast = { progress: { pageIndex: 4, pageCount: 5 } };
    expect(chapterFinished(chapter(1, "a", { readState: "read" }))).toBe(true);
    expect(chapterFinished(chapter(1, "a", atLast))).toBe(false);
    expect(chapterFinished(chapter(1, "a", { ...atLast, readState: "in_progress" }))).toBe(false);
    expect(chapterFinished(chapter(1, "a", { readState: "reading" }))).toBe(false);
    expect(chapterFinished(chapter(1, "a"))).toBe(false);
  });

  it("limita as tarefas simultâneas e continua depois de uma falha", async () => {
    let running = 0;
    let peak = 0;
    let finished = 0;
    const task = (fail: boolean) => async () => {
      running++;
      peak = Math.max(peak, running);
      await new Promise((resolve) => setTimeout(resolve, 1));
      running--;
      if (fail) throw new Error("falha");
      finished++;
    };
    await runLimited([task(true), task(false), task(false), task(false), task(false)], 2);
    expect(peak).toBe(2);
    expect(finished).toBe(4);
  });
});
