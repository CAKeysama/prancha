import { describe, expect, it } from "vitest";
// @ts-expect-error script em JS puro, sem tipos
import { fillSite } from "../scripts/build-site.mjs";
import html from "../site/index.html?raw";

const asset = (name: string, size: number, sha: string) => ({ name, size, sha256: sha.repeat(64), url: `https://github.com/CAKeysama/prancha/releases/download/v9.9.9/${name}` });
const exe = asset("Prancha_9.9.9_x64-setup.exe", 13_000_000, "a");
const msi = asset("Prancha_9.9.9_x64_pt-BR.msi", 17_000_000, "b");
const windows = [exe, msi];
const apk = asset("Prancha_9.9.9_android-arm64.apk", 40_000_000, "c");
const release = (assets: typeof windows) => ({ tag: "v9.9.9", version: "9.9.9", assets });
const count = (text: string, pattern: string) => text.split(pattern).length - 1;

describe("site oficial preenchido com a release", () => {
  it("põe os links, o tamanho, a versão e os SHA-256 do Windows", () => {
    const out = fillSite(html, release(windows));
    expect(count(out, exe.url)).toBe(count(html, 'data-download="exe"'));
    expect(count(out, msi.url)).toBe(count(html, 'data-download="msi"'));
    expect(out).toContain('data-size="exe">12,4 MB');
    expect(out).toContain('data-fill="version">9.9.9');
    expect(out).toContain("a".repeat(64));
    expect(out).toContain("b".repeat(64));
  });

  it("sem APK na release, não oferece o Android", () => {
    const out = fillSite(html, release(windows));
    const marked = out.match(/<[a-z]+\b[^>]*\sdata-android\b[^>]*>/g) ?? [];
    expect(marked.length).toBeGreaterThan(0);
    for (const tag of marked) expect(tag).toMatch(/\shidden\b/);
    expect(out).not.toContain(".apk");
  });

  it("com APK na release, mostra o Android com o link e o SHA-256 dele", () => {
    const out = fillSite(html, release([...windows, apk]));
    expect(out.match(/<[a-z]+\b[^>]*\sdata-android\b[^>]*\shidden\b[^>]*>/g)).toBeNull();
    expect(count(out, apk.url)).toBe(count(html, 'data-download="apk"'));
    expect(out).toContain('data-size="apk">38,1 MB');
    expect(out).toContain("c".repeat(64));
  });

  it("recusa uma release sem os instaladores do Windows", () => {
    expect(() => fillSite(html, release([apk]))).toThrow(/sem instaladores/);
  });
});
