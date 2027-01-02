// As telas do Recap com o backend simulado. As contas têm os próprios testes (packages/shared/tests/recap.test.ts).
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { buildRecap, type RecapHistory } from "@prancha/shared/domain/recap";
import { NavigationProvider, useNav } from "../../src/app/navigation";
import RecapScreen from "../../src/features/recap/RecapScreen";
import { buildScenes } from "../../src/features/recap/scenes";
import { markRecapSeen, useRecapInvite } from "../../src/features/recap/season";

vi.mock("../../src/features/recap/covers", () => ({ loadImages: () => Promise.resolve({ cover: () => "blob:capa", pages: [], release: () => undefined }) }));

const DAY = 86_400_000;
const START = new Date(2026, 10, 10, 20).getTime();

/** `count` capítulos, um por dia. Sem tempo, como as leituras de antes de o histórico existir. */
function history(count: number, { start = START, timed = false, title = "Farol de Papel" } = {}): RecapHistory {
  const ms = timed ? 600_000 : null;
  return {
    works: [{ kind: "series", title, author: "Ana <b>Souza</b>", genres: [{ key: "acao", name: "Ação" }], seriesId: 1, ended: false, unread: 2 }],
    items: Array.from({ length: count }, (_, i) => ({ title: `Capítulo ${i + 1}`, number: String(i + 1), local: null })),
    readings: Array.from({ length: count }, (_, i) => [0, i, start + i * DAY, start + i * DAY + 600_000, ms, timed ? 20 : null, true, null]),
  };
}

let stored: RecapHistory;
let now: ReturnType<typeof vi.spyOn>;
beforeEach(() => {
  localStorage.clear();
  stored = history(12);
  now = vi.spyOn(Date, "now").mockReturnValue(new Date(2027, 0, 1, 12).getTime());
  mockWindows("main");
  mockIPC((cmd) => (cmd === "recap_history" ? stored : null));
});
afterEach(() => {
  now.mockRestore();
  clearMocks();
});

function Current() {
  const { route, navigate } = useNav();
  return route.name === "recap" ? <RecapScreen /> : <button onClick={() => navigate({ name: "recap" })}>Abrir</button>;
}
const open = async () => {
  render(
    <NavigationProvider>
      <Current />
    </NavigationProvider>,
  );
  await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
};
const shadow = () => screen.getByTestId("recap").shadowRoot!;
const scenes = (data: RecapHistory, year: number, at: number) =>
  buildScenes({ recap: buildRecap(data, year, at), history: data, images: { cover: () => "blob:capa", pages: [], release: () => undefined }, years: [], shares: false });

it("monta o ano que acabou, em capítulos quando não há tempo medido, e Esc sai", async () => {
  await open();
  await waitFor(() => expect(shadow().querySelector(".capa")).not.toBeNull());
  expect(shadow().querySelector(".brand")!.textContent).toContain("10 de novembro a 31 de dezembro");
  expect(shadow().querySelector(".horas")!.textContent).toContain("dias com leitura");
  act(() => void window.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight" })));
  expect(shadow().querySelectorAll(".bar [aria-current]")[0]).toBe(shadow().querySelectorAll(".bar button")[1]);
  act(() => void window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" })));
  expect(await screen.findByRole("button", { name: "Abrir" })).toBeVisible();
});

it("avisa quando ainda não há leituras suficientes", async () => {
  stored = history(3);
  await open();
  expect(await screen.findByText("Seu Recap ainda está vazio")).toBeVisible();
});

it("pula as telas sem dados e não deixa buracos no texto", () => {
  const at = new Date(2027, 11, 31, 23).getTime();
  const poor = scenes(stored, 2026, Date.now());
  const rich = scenes(history(300, { start: new Date(2027, 0, 2, 20).getTime(), timed: true }), 2027, at);
  const ids = (list: typeof poor) => list.map((scene) => scene.id);
  expect(ids(poor)).not.toContain("mes");
  expect(ids(poor)).not.toContain("cinco");
  expect(ids(rich)).toContain("mes");
  for (const scene of [...poor, ...rich]) for (const land of [true, false]) expect(scene.html(land, 800, 600), scene.id).not.toMatch(/undefined|NaN|\[object|null/);
});

it("trata o título e o autor vindos da fonte como texto", () => {
  const data = history(20, { title: `<img src=x onerror="alert(1)">"><script>1</script>` });
  // A tela de autores pede três deles.
  data.works.push({ ...data.works[0]!, author: "Outra pessoa" }, { ...data.works[0]!, author: "Mais uma" });
  for (let i = 0; i < 6; i++) data.readings[i]![0] = 1 + (i % 2);
  const box = document.createElement("div");
  box.innerHTML = scenes(data, 2026, Date.now())
    .map((scene) => scene.html(true, 800, 600))
    .join("");
  expect(box.querySelector("script,[onerror],b b,h2 b")).toBeNull();
  expect(box.textContent).toContain("<b>Souza</b>");
});

it("convida no Início em janeiro, até a pessoa abrir", async () => {
  const Invite = () => <p>{useRecapInvite() ?? "sem convite"}</p>;
  const first = render(<Invite />);
  expect(await screen.findByText("2026")).toBeVisible();
  first.unmount();
  markRecapSeen(2026);
  render(<Invite />);
  await act(() => new Promise((done) => setTimeout(done, 20)));
  expect(screen.getByText("sem convite")).toBeVisible();
});
