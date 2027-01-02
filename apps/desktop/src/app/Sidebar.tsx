import { useEffect, useState } from "react";
import { Blocks, BookOpen, Boxes, Compass, Download, FolderHeart, History, House, Library, Puzzle, Settings, Sparkles, Star } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { cn } from "../components/cn";
import { Logo } from "../components/Logo";
import { Tooltip } from "../components/Tooltip";
import { NotificationBell } from "../features/notifications/NotificationBell";
import { UpdateIndicator } from "../features/updates/UpdateIndicator";
import { useExtensionUpdates } from "../features/online/useExtensionUpdates";
import { badgeLabel } from "@prancha/shared/domain/notifications";
import { extensionsNavLabel } from "@prancha/shared/domain/online";
import { APP_NAME } from "./config";
import { useNav, type Route } from "./navigation";
import { useSettings } from "./settings-context";

const ITEMS: Array<{ route: Route; label: string; icon: LucideIcon }> = [
  { route: { name: "home" }, label: "Início", icon: House },
  { route: { name: "library" }, label: "Minha biblioteca", icon: Library },
  { route: { name: "continue" }, label: "Continuar lendo", icon: BookOpen },
  { route: { name: "recent" }, label: "Recentes", icon: History },
  { route: { name: "favorites" }, label: "Favoritos", icon: Star },
  { route: { name: "collections" }, label: "Coleções", icon: FolderHeart },
];

const ONLINE_ITEMS: Array<{ route: Route; label: string; icon: LucideIcon }> = [
  { route: { name: "explore" }, label: "Explorar", icon: Compass },
  { route: { name: "extensions" }, label: "Extensões", icon: Puzzle },
  { route: { name: "repositories" }, label: "Repositórios", icon: Boxes },
];

function useNarrow(breakpoint = 960): boolean {
  const [narrow, setNarrow] = useState(() => window.innerWidth < breakpoint);
  useEffect(() => {
    const on = () => setNarrow(window.innerWidth < breakpoint);
    window.addEventListener("resize", on);
    return () => window.removeEventListener("resize", on);
  }, [breakpoint]);
  return narrow;
}

export function Sidebar({ current }: { current: Route["name"] }) {
  const nav = useNav();
  const { settings } = useSettings();
  const narrow = useNarrow();
  const extensionUpdates = useExtensionUpdates(settings["plugins.online"]);
  const item = (r: Route, label: string, Icon: LucideIcon) => {
    const selected = current === r.name;
    // Versões novas das extensões: um número ao lado do item, e o nome acessível diz o que ele conta.
    const count = r.name === "extensions" ? badgeLabel(extensionUpdates) : null;
    const accessible = r.name === "extensions" && count ? extensionsNavLabel(extensionUpdates) : narrow ? label : undefined;
    const button = (
      <button
        type="button"
        onClick={() => nav.navigate(r)}
        aria-current={selected ? "page" : undefined}
        aria-label={accessible}
        className={cn(
          "relative flex h-9 w-full items-center gap-3 rounded-md px-3 text-left text-base transition-colors",
          selected ? "bg-elevated font-semibold text-fg" : "text-muted hover:bg-hover hover:text-fg",
          narrow && "justify-center px-0",
        )}
      >
        {/* Barra lateral de seleção: o estado não depende só da cor. */}
        <span className={cn("absolute top-1.5 bottom-1.5 -left-2 w-1 rounded-full", selected ? "bg-accent" : "bg-transparent")} aria-hidden />
        <Icon size={18} aria-hidden className={selected ? "text-fg" : undefined} />
        {!narrow && <span className="min-w-0 flex-1 truncate">{label}</span>}
        {count && (
          <span
            aria-hidden
            data-testid="extensions-badge"
            className={cn(
              "inline-flex h-4 min-w-4 items-center justify-center rounded-full bg-accent-emphasis px-1 text-[10px] leading-none font-semibold text-on-emphasis tabular-nums",
              narrow && "absolute top-0.5 right-1.5 border border-surface",
            )}
          >
            {count}
          </span>
        )}
      </button>
    );
    return narrow ? (
      <Tooltip content={label} side="bottom" className="flex w-full">
        {button}
      </Tooltip>
    ) : (
      button
    );
  };
  return (
    <nav aria-label="Navegação principal" className={cn("flex h-full shrink-0 flex-col border-r border-border bg-surface px-3 py-3", narrow ? "w-16" : "w-60")}>
      <div className={cn("mb-4 flex items-center gap-2.5 px-2", narrow && "flex-col gap-2 px-0")}>
        <Logo />
        {!narrow && <span className="min-w-0 flex-1 truncate text-lg font-semibold tracking-tight">{APP_NAME}</span>}
        <NotificationBell narrow={narrow} current={current === "notifications"} />
      </div>
      {/* A lista rola em janelas baixas: os dois blocos continuam alcançáveis. */}
      <div className="-mx-3 min-h-0 flex-1 overflow-y-auto px-3">
        <ul className="flex flex-col gap-0.5">
          {ITEMS.map((i) => (
            <li key={i.route.name}>{item(i.route, i.label, i.icon)}</li>
          ))}
        </ul>
        {settings["plugins.online"] && (
          <ul className="mt-3 flex flex-col gap-0.5 border-t border-border pt-3">
            {ONLINE_ITEMS.map((i) => (
              <li key={i.route.name}>{item(i.route, i.label, i.icon)}</li>
            ))}
          </ul>
        )}
      </div>
      <div className="mt-3 border-t border-border pt-3">
        <UpdateIndicator narrow={narrow} />
        {/* Fica com os utilitários: continua à mão sem disputar atenção com a leitura. */}
        {settings["plugins.online"] && item({ name: "downloads" }, "Downloads", Download)}
        {item({ name: "recap" }, "Recap", Sparkles)}
        {item({ name: "plugins" }, "Plugins", Blocks)}
        {item({ name: "settings" }, "Configurações", Settings)}
      </div>
    </nav>
  );
}
