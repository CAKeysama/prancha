// As pinturas do Recap: David Revoy, Pepper&Carrot (https://www.peppercarrot.com), CC BY 4.0, recortadas em camadas.
// O crédito aparece na última tela e em docs/ARCHITECTURE.md.
import type { ProfileId } from "@prancha/shared/domain/recap";

const files = import.meta.glob<string>("./art/*.webp", { eager: true, query: "?url", import: "default" });
export const art = (name: string) => files[`./art/${name}.webp`]!;

/** A pintura de cada perfil na carta: `z` é a altura em % da carta, `focus` o ponto que fica no centro, `down` quanto desce. */
export interface ProfileArt {
  back: string;
  front: string | null;
  ratio: number;
  z: number;
  backZ?: number;
  focus: number;
  down?: number;
  sky: string;
  dark?: boolean;
  /** Tamanho do nome, quando o calculado pelas letras não cabe. */
  name?: number;
}

export const PROFILE_ART: Record<ProfileId, ProfileArt> = {
  coruja: { back: "perfil-coruja-b", front: "perfil-coruja-f", ratio: 0.985, z: 84, backZ: 100, focus: 0.465, sky: "#3d9be0" },
  madrugador: { back: "perfil-madr", front: "perfil-madr-f", ratio: 1.193, z: 80, focus: 0.655, sky: "#8b8d90" },
  maratonista: { back: "perfil-mara", front: "perfil-mara-f", ratio: 0.893, z: 100, focus: 0.5, sky: "#6fae6a" },
  constante: { back: "perfil-cons", front: "perfil-cons-f", ratio: 0.951, z: 92, focus: 0.5, sky: "#dcead9", dark: true },
  fds: { back: "perfil-fds", front: "perfil-fds-f", ratio: 1, z: 76, focus: 0.465, sky: "#b3924a", name: 0.18 },
  explorador: { back: "perfil-expl", front: "perfil-expl-f", ratio: 0.692, z: 104, focus: 0.5, down: -4, sky: "#2f9fe0" },
  fiel: { back: "perfil-fiel", front: "perfil-fiel-f", ratio: 1, z: 78, focus: 0.55, sky: "#a9cdb4" },
  nostalgico: { back: "perfil-nost", front: "perfil-nost-f", ratio: 1.208, z: 86, focus: 0.56, sky: "#2f6b60" },
  colecionador: { back: "perfil-fina", front: "perfil-fina-f", ratio: 0.639, z: 112, focus: 0.5, down: -22, sky: "#7c2a26" },
  especialista: { back: "perfil-espe", front: "perfil-espe-f", ratio: 1, z: 108, focus: 0.5, down: -14, sky: "#3a3c3c" },
  livre: { back: "perfil-livr", front: null, ratio: 0.841, z: 100, focus: 0.44, sky: "#a8242c" },
};

/** Pintura e enquadramento dos gêneros que têm uma. Os outros mostram a capa da obra mais lida dele. */
export const GENRE_ART: Record<string, [name: string, position: string]> = {
  acao: ["genero-acao", "50% 22%"],
  superpoderes: ["genero-acao", "50% 22%"],
  fantasia: ["genero-fant", "75% 60%"],
  monstros: ["genero-fant", "75% 60%"],
  aventura: ["genero-aven", "18% 62%"],
  sobrenatural: ["genero-sobr", "62% 45%"],
  misterio: ["genero-sobr", "62% 45%"],
  horror: ["genero-sobr", "62% 45%"],
  terror: ["genero-sobr", "62% 45%"],
  comedia: ["genero-come", "34% 40%"],
  romance: ["perfil-livr", "40% 30%"],
  drama: ["perfil-cons", "50% 30%"],
  "slice of life": ["perfil-fds", "40% 35%"],
  isekai: ["perfil-expl", "50% 60%"],
  magia: ["perfil-espe", "50% 40%"],
  historico: ["perfil-fina", "50% 22%"],
};

/** O fundo do mês do ano, pela estação no Brasil. */
export const SEASONS = [
  { name: "verao", image: "genero-aven", position: "20% 60%", fx: "poeira" },
  { name: "outono", image: "perfil-nost", position: "70% 50%", fx: "brasa" },
  { name: "inverno", image: "inverno", position: "72% 50%", fx: "neve" },
  { name: "primavera", image: "perfil-fds", position: "50% 30%", fx: "poeira" },
] as const;
export const seasonOf = (month: number) => SEASONS[Math.floor(((month + 1) % 12) / 3)]!;
