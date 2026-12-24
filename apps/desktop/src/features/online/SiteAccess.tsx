import { useState, type ReactNode } from "react";
import { TitledHint } from "../../components/Hint";
import { Cookie } from "lucide-react";
import { useSettings } from "../../app/settings-context";
import { IS_ANDROID, IS_LINUX } from "../../app/platform";
import { Button } from "../../components/Button";
import { ConfirmDialog } from "../../components/Dialog";
import { Select, Switch } from "../../components/Form";
import { useToast } from "../../components/Toast";
import type { SourcesDns } from "@prancha/shared/domain/settings";
import { api, errorMessage } from "@prancha/shared/services/api";

export const DNS_LABELS: Record<SourcesDns, string> = {
  system: "DNS do sistema",
  adguard: "AdGuard (dns.adguard-dns.com)",
  cloudflare: "Cloudflare (1.1.1.1)",
  google: "Google (8.8.8.8)",
};

const AUTO_VERIFY_HINT = IS_ANDROID
  ? "Quando o site de uma fonte pede a verificação (Cloudflare), o Prancha abre o site escondido no navegador do celular e espera ele liberar, como o Mihon. Se o site pedir um clique, aparece “Verificar no site”."
  : "Quando o site de uma fonte pede a verificação (Cloudflare), o Prancha abre o site numa janela fora da tela e espera ele liberar, sem você precisar fazer nada. Se o site pedir um clique, aparece “Verificar no site”, como antes.";

/**
 * Como as fontes chegam aos sites: a passagem automática da verificação anti-robô, o DNS sobre HTTPS e, no Android,
 * limpar os cookies dos sites. No Linux a verificação é sempre pela janela do site, então a primeira opção não aparece. Fica em Plugins e em Configurações › Rede, onde o Mihon põe as mesmas opções.
 * `anchor` marca cada opção para a pesquisa das configurações levar até ela.
 */
export function SiteAccessSettings({ anchor = (_id, children) => children }: { anchor?: (id: string, children: ReactNode) => ReactNode }) {
  const toast = useToast();
  const { settings, update } = useSettings();
  const [clearing, setClearing] = useState(false);
  const [confirming, setConfirming] = useState(false);

  const clearCookies = async () => {
    setConfirming(false);
    setClearing(true);
    try {
      await api.sourcesClearCookies();
      toast.success("Cookies apagados", "Na próxima vez, cada site pode pedir a verificação de novo.");
    } catch (e) {
      toast.error("Não foi possível apagar os cookies", errorMessage(e));
    } finally {
      setClearing(false);
    }
  };

  return (
    <div className="flex flex-col gap-4 rounded-lg border border-border bg-surface p-4">
      {!IS_LINUX &&
        anchor(
          "verificacao-automatica",
          <Switch
            label="Passar sozinho pela verificação anti-robô"
            description={AUTO_VERIFY_HINT}
            checked={settings["sources.autoVerify"]}
            onChange={(value) => void update("sources.autoVerify", value)}
          />,
        )}
      {anchor(
        "dns",
        <Select
          label="DNS sobre HTTPS"
          hint="Se a sua internet bloqueia ou desvia o endereço de um site de leitura, escolha um provedor público: os nomes passam a ser resolvidos por HTTPS, e a sua operadora não vê quais sites você abre. Se o provedor não responder, o Prancha usa o DNS do sistema."
          className={IS_LINUX ? undefined : "border-t border-border pt-4"}
          value={settings["sources.dns"]}
          onChange={(e) => void update("sources.dns", e.target.value as SourcesDns)}
        >
          {(Object.keys(DNS_LABELS) as SourcesDns[]).map((dns) => (
            <option key={dns} value={dns}>
              {DNS_LABELS[dns]}
            </option>
          ))}
        </Select>,
      )}
      {IS_ANDROID &&
        anchor(
          "cookies",
          <div className="flex flex-wrap items-center justify-between gap-3 border-t border-border pt-4">
            <div className="min-w-0 flex-1">
              <TitledHint title="Limpar cookies dos sites" className="mt-0.5 text-sm text-muted">
                Se um site continua pedindo a verificação mesmo depois de você passar por ela. Não sai da sua conta do Prancha.
              </TitledHint>
            </div>
            <Button phoneIconOnly icon={Cookie} loading={clearing} onClick={() => setConfirming(true)}>
              Limpar
            </Button>
          </div>,
        )}
      <ConfirmDialog open={confirming} title="Limpar cookies dos sites?" confirmLabel="Limpar" onCancel={() => setConfirming(false)} onConfirm={() => void clearCookies()}>
        Os sites das fontes esquecem este celular: logins feitos neles saem, e cada um pode pedir a verificação anti-robô de novo.
      </ConfirmDialog>
    </div>
  );
}
