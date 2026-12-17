import { useEffect, useState } from "react";
import { api } from "@prancha/shared/services/api";
import { onExtensionUpdates } from "@prancha/shared/services/events";

/**
 * Quantas extensões instaladas podem ser atualizadas. Pergunta ao abrir e segue o aviso do backend, que vem a
 * cada sincronização de repositório, instalação, atualização ou remoção. Desligado (sem a leitura online), zero.
 */
export function useExtensionUpdates(enabled: boolean): number {
  const [count, setCount] = useState(0);
  useEffect(() => {
    if (!enabled) return;
    let alive = true;
    api
      .extensionUpdates()
      .then((list) => {
        if (alive) setCount(list.length);
      })
      .catch(() => undefined);
    const off = onExtensionUpdates((e) => {
      if (alive) setCount(e.count);
    });
    return () => {
      alive = false;
      off();
    };
  }, [enabled]);
  return enabled ? count : 0;
}
