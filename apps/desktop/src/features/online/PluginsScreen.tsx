import { useState } from "react";
import { Compass } from "lucide-react";
import { useNav } from "../../app/navigation";
import { useSettings } from "../../app/settings-context";
import { IS_ANDROID } from "../../app/platform";
import { cn } from "../../components/cn";
import { Button } from "../../components/Button";
import { ConfirmDialog } from "../../components/Dialog";
import { Select, Switch } from "../../components/Form";
import { PageHeader } from "../../components/PageHeader";
import { useToast } from "../../components/Toast";
import type { SourcesDns } from "@prancha/shared/domain/settings";
import { api, errorMessage } from "@prancha/shared/services/api";

const DNS_LABELS: Record<SourcesDns, string> = {
  system: "DNS do sistema",
  adguard: "AdGuard (dns.adguard-dns.com)",
  cloudflare: "Cloudflare (1.1.1.1)",
  google: "Google (8.8.8.8)",
};

/** O que não é o leitor e a biblioteca fica aqui, para quem quiser. */
export function PluginsScreen() {
  const nav = useNav();
  const toast = useToast();
  const { settings, update } = useSettings();
  const installed = settings["plugins.online"];
  const [removing, setRemoving] = useState(false);

  const install = async () => {
    await update("plugins.online", true);
    nav.navigate({ name: "explore" });
  };
  const remove = async () => {
    setRemoving(false);
    await update("plugins.online", false);
    await api.onlineStop().catch((e: unknown) => toast.error("Não foi possível parar as fontes", errorMessage(e)));
  };

  return (
    <div className="h-full overflow-y-auto">
      <PageHeader title="Plugins" />
      <div className="mx-auto max-w-3xl px-6 py-6 max-desk:px-4">
        <section aria-label="Fontes de leitura" className="flex items-start gap-4 rounded-lg border border-border bg-surface p-4">
          <Compass size={24} className="mt-0.5 shrink-0 text-muted" aria-hidden />
          <div className="min-w-0 flex-1">
            <h2 className="font-semibold">Fontes de leitura</h2>
            <p className="mt-0.5 text-sm text-muted">Procure obras em repositórios de extensões e leia capítulo por capítulo, sem baixar. Extensões são código de terceiros.</p>
          </div>
          {installed ? (
            <Button onClick={() => setRemoving(true)}>Remover</Button>
          ) : (
            <Button variant="primary" onClick={() => void install()}>
              Instalar
            </Button>
          )}
        </section>
        {installed && (
          <section aria-labelledby="plugins-rede" className="mt-6">
            <h2 id="plugins-rede" className="mb-2 font-semibold">
              Acesso aos sites
            </h2>
            <div className="rounded-lg border border-border bg-surface p-4">
              {/* No Android a verificação abre numa tela do app, com o navegador do sistema, e quem passa é a pessoa. */}
              {!IS_ANDROID && (
                <Switch
                  label="Passar sozinho pela verificação anti-robô"
                  description="Quando o site de uma fonte pede a verificação (Cloudflare), o Prancha abre o site numa janela fora da tela e espera ele liberar, sem você precisar fazer nada. Se o site pedir um clique, aparece “Verificar no site”, como antes."
                  checked={settings["sources.autoVerify"]}
                  onChange={(value) => void update("sources.autoVerify", value)}
                />
              )}
              <Select
                label="DNS dos sites das fontes"
                hint="Se a sua internet bloqueia ou desvia o endereço de um site de leitura, escolha um provedor público: os nomes passam a ser resolvidos por HTTPS, e a sua operadora não vê quais sites você abre. Se o provedor não responder, o Prancha usa o DNS do sistema."
                className={cn(!IS_ANDROID && "mt-4 border-t border-border pt-4")}
                value={settings["sources.dns"]}
                onChange={(e) => void update("sources.dns", e.target.value as SourcesDns)}
              >
                {(Object.keys(DNS_LABELS) as SourcesDns[]).map((dns) => (
                  <option key={dns} value={dns}>
                    {DNS_LABELS[dns]}
                  </option>
                ))}
              </Select>
            </div>
          </section>
        )}
      </div>
      <ConfirmDialog open={removing} title="Remover Fontes de leitura?" confirmLabel="Remover" destructive onCancel={() => setRemoving(false)} onConfirm={() => void remove()}>
        Explorar, Downloads, Extensões e Repositórios saem do menu. O que está na biblioteca, as extensões e o progresso ficam guardados e voltam se você instalar de novo.
      </ConfirmDialog>
    </div>
  );
}
