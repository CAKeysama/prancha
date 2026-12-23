// No Android, a dica dos controles do leitor (teclado e mouse) não aparece: o celular não tem nenhum dos dois.
import { describe, expect, it, vi } from "vitest";
import { act, renderHook } from "@testing-library/react";
import type { ReactNode } from "react";
import type { OnboardingState } from "@prancha/shared/domain/settings";
import { OnboardingProvider, useOnboarding } from "../../src/features/onboarding/onboarding-context";

vi.mock("../../src/app/platform", async (original) => ({ ...(await original<object>()), IS_ANDROID: true }));

const settings: { onboarding: OnboardingState } = { onboarding: { status: "completed", step: 5, readerTip: true, flow: 2 } };
const update = vi.fn((key: string, value: unknown) => {
  if (key === "onboarding") settings.onboarding = value as OnboardingState;
  return Promise.resolve();
});
vi.mock("../../src/app/settings-context", () => ({ useSettings: () => ({ settings, update, loaded: true }) }));

const wrapper = ({ children }: { children: ReactNode }) => <OnboardingProvider>{children}</OnboardingProvider>;

describe("Dica dos controles do leitor no Android", () => {
  it("não aparece, nem para quem ficou com ela pendente de uma versão anterior", () => {
    const { result } = renderHook(() => useOnboarding(), { wrapper });
    expect(result.current.readerTipVisible).toBe(false);
  });

  it("concluir a configuração inicial não deixa a dica pendente", () => {
    settings.onboarding = { status: "active", step: 5, readerTip: false, flow: 2 };
    const { result } = renderHook(() => useOnboarding(), { wrapper });
    act(() => result.current.complete());
    expect(update).toHaveBeenLastCalledWith("onboarding", { status: "completed", step: 5, readerTip: false, flow: 2 });
  });
});
