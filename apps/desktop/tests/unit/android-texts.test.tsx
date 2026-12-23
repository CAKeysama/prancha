// Regra do celular: "só mostra o que o user quer ver". Explicações ficam atrás de um ⓘ, botões que dá para entender
// pelo ícone ficam só com o ícone, e emoji vindo das fontes vira ícone do app.
import { afterEach, describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Trash2, Inbox } from "lucide-react";
import { Button } from "../../src/components/Button";
import { EmptyState } from "../../src/components/Feedback";
import { Switch } from "../../src/components/Form";
import { SourceText } from "../../src/components/SourceText";

/** Simula a tela de celular (a mesma consulta de `useCompact`). */
function phone(on: boolean) {
  vi.spyOn(window, "matchMedia").mockImplementation(
    (query: string) =>
      ({
        matches: on && query.includes("max-width"),
        media: query,
        onchange: null,
        addEventListener: () => undefined,
        removeEventListener: () => undefined,
        addListener: () => undefined,
        removeListener: () => undefined,
        dispatchEvent: () => false,
      }) as unknown as MediaQueryList,
  );
}

afterEach(() => vi.restoreAllMocks());

describe("Explicações no celular", () => {
  it("ficam recolhidas atrás do ⓘ e abrem no toque", async () => {
    phone(true);
    render(<Switch label="Capítulos novos" description="De obras que você acompanha." checked onChange={() => undefined} />);
    expect(screen.getByText("De obras que você acompanha.")).not.toBeVisible();
    // O leitor de tela continua lendo a explicação junto com o controle.
    expect(screen.getByRole("switch", { name: "Capítulos novos" })).toHaveAccessibleDescription("De obras que você acompanha.");
    await userEvent.click(screen.getByRole("button", { name: "Sobre: Capítulos novos" }));
    expect(screen.getByText("De obras que você acompanha.")).toBeVisible();
  });

  it("no desktop continuam escritas, sem ⓘ", () => {
    phone(false);
    render(<Switch label="Capítulos novos" description="De obras que você acompanha." checked onChange={() => undefined} />);
    expect(screen.getByText("De obras que você acompanha.")).toBeVisible();
    expect(screen.queryByRole("button", { name: /Sobre/ })).toBeNull();
  });

  it("a tela vazia mostra só o título e as ações", () => {
    phone(true);
    render(
      <EmptyState icon={Inbox} title="Nenhum download" actions={<button type="button">Explorar</button>}>
        Os capítulos que você baixar entram na biblioteca.
      </EmptyState>,
    );
    expect(screen.getByText("Os capítulos que você baixar entram na biblioteca.")).not.toBeVisible();
    expect(screen.getByRole("button", { name: "Explorar" })).toBeVisible();
  });
});

describe("Botões só de ícone no celular", () => {
  it("o texto vira o nome do botão", async () => {
    phone(true);
    const onClick = vi.fn();
    render(
      <Button phoneIconOnly icon={Trash2} onClick={onClick}>
        Limpar miniaturas
      </Button>,
    );
    const button = screen.getByRole("button", { name: "Limpar miniaturas" });
    expect(button).not.toHaveTextContent("Limpar miniaturas");
    await userEvent.click(button);
    expect(onClick).toHaveBeenCalledOnce();
  });

  it("no desktop o texto continua", () => {
    phone(false);
    render(
      <Button phoneIconOnly icon={Trash2}>
        Limpar miniaturas
      </Button>,
    );
    expect(screen.getByRole("button", { name: "Limpar miniaturas" })).toHaveTextContent("Limpar miniaturas");
  });
});

describe("Emoji vindo das fontes", () => {
  it("o olho das visualizações vira o ícone, e os outros emoji saem", () => {
    const { container } = render(
      <p>
        <SourceText>{"Capítulo 12 👁️ 1,2 mil 🎉 © Editora"}</SourceText>
      </p>,
    );
    expect(screen.getByRole("img", { name: "Visualizações" }).querySelector("svg")).not.toBeNull();
    expect(container.textContent).toBe("Capítulo 12  1,2 mil  © Editora");
  });

  it("texto sem emoji passa como está", () => {
    const { container } = render(
      <p>
        <SourceText>{"Capítulo 3: O farol"}</SourceText>
      </p>,
    );
    expect(container.innerHTML).toBe("<p>Capítulo 3: O farol</p>");
  });

  it("emoji com tom de pele e junção sai inteiro", () => {
    const { container } = render(
      <p>
        <SourceText>{"Equipe 👍🏽 e 👨‍👩‍👧 juntos"}</SourceText>
      </p>,
    );
    expect(screen.getByRole("img", { name: "Curtidas" })).toBeInTheDocument();
    expect(container.textContent).toBe("Equipe  e  juntos");
  });
});
