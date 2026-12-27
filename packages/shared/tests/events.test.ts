import { expect, it } from "vitest";
import { cancellable } from "../src/services/events";

it("desligar um ouvinte que o Tauri já esqueceu não deixa erro solto, antes ou depois de ele ficar pronto", async () => {
  // Sem `vi.fn`: ele acompanha a promessa que a função devolve, e a rejeição deixaria de ser solta.
  let calls = 0;
  const off = async () => {
    calls++;
    throw new TypeError("unregisterListener is not a function");
  };
  cancellable(() => Promise.resolve(off))();
  const ready = cancellable(() => Promise.resolve(off));
  await Promise.resolve();
  ready();
  // Uma rejeição solta reprova a execução inteira do Vitest.
  await new Promise((done) => setTimeout(done, 0));
  expect(calls).toBe(2);
});
